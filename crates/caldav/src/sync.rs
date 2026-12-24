//! The read sync of one whole calendar (docs/adr/0016 D5), as Evolution's
//! `ecb_caldav_get_changes_sync` and Thunderbird's `CalDavCalendar` do it:
//!
//! 1. A listing. RFC 6578 `sync-collection` (an empty token lists every object; a stored one
//!    lists the changes; a truncated answer, 507, loops with the new token). A server whose
//!    REPORT does not work falls back to `getctag` (unchanged: nothing to do), then to a
//!    PROPFIND Depth 1 of every href and etag. A server that refuses that listing too gets a
//!    `calendar-query` for a year back and two years ahead ([`Coverage::TimeRange`]).
//! 2. The objects whose etag the caller does not have, in pages of 100: `calendar-multiget`, or
//!    one GET at a time where the server's multiget cannot be trusted (iCloud).
//!
//! Nothing is removed blindly. A removal is an href the server named as gone: a 404 in a
//! sync-collection or a multiget, a 404 to a PROPFIND of the object itself, or a known href
//! that a *complete* whole listing does not name. An href a multiget leaves out is checked
//! with its own PROPFIND, or skipped without a check on a Cyrus server
//! ([`Quirks::multiget_omits_missing`](crate::Quirks)). A whole listing is complete only when it
//! came in one answer, or a PROPFIND listing confirmed it; an href on another host fails the
//! run instead of being dropped. An expired token is `CursorExpired`: the caller starts again
//! without a cursor, which is a whole listing. An object the server will not give is skipped
//! and reported, never removed.
//!
//! Every href comes back in the caller's spelling when the caller knows the object (`%40` and
//! `@` are the same href).
//!
//! The cursor comes only with the last page, and any error ends the run without one. A run
//! cut between pages leaves the caller's old cursor, so the next run lists again from the
//! start and still sees every change.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use hyperbox_core::contract::{Error, Result};
use reqwest::header::ETAG;
use reqwest::{Method, StatusCode, Url};

use crate::dav::{self, Ask, Depth};
use crate::href::{Href, key};
use crate::xml::{self, Element, Ns};
use crate::{CalDav, Calendar, error};

/// Objects per `calendar-multiget` (Thunderbird's `calendar.caldav.multigetBatchSize`).
pub(crate) const BATCH: usize = 100;
/// Truncated sync-collection answers in one listing before the server is called broken.
const MAX_ROUNDS: usize = 1000;
/// Truncated answers in a row that name no new href before the server is called broken.
const MAX_EMPTY_ROUNDS: usize = 3;
/// 5xx answers in a row to one-at-a-time GETs before the server is called down.
const MAX_FAULTS_IN_A_ROW: usize = 3;
/// The time range of the fallback query (ADR 0011: a year back, two ahead).
const BACK_MS: i64 = 365 * 86_400_000;
const AHEAD_MS: i64 = 2 * 365 * 86_400_000;

/// Where the next run starts. Opaque to the caller, who saves it with the last page only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor(pub String);

/// One calendar object resource: the raw iCalendar text and its revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// The object's path on the home host, in the caller's spelling when the caller knows it.
    pub href: Href,
    pub etag: String,
    pub ics: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub objects: Vec<Object>,
    /// Hrefs the server says are gone.
    pub removed: Vec<Href>,
    /// Hrefs the server lists but does not give (a 403, an object too large): not removed. The
    /// cursor still moves on, so the caller keeps them and asks for them again with
    /// [`CalDav::fetch`] on its next run.
    pub skipped: Vec<Href>,
    /// On the last page only: save it in the same transaction as this page.
    pub cursor: Option<Cursor>,
}

/// What a run covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// The changes since the cursor.
    Changes,
    /// Every object of the calendar: a known href it does not name is in `removed`.
    Whole,
    /// Only the objects from a year back to two years ahead, because the server refused a
    /// listing. Nothing is removed for being absent, and the cursor is never a ctag, so the
    /// next run lists again.
    TimeRange,
    /// Every object a truncated sync-collection named, but the server refused the PROPFIND
    /// listing that checks it. Nothing is removed for being absent.
    Unconfirmed,
}

/// One run of the read sync: the listing is done, the pages fetch the objects.
pub struct Run<'a> {
    caldav: &'a CalDav,
    collection: Url,
    coverage: Coverage,
    fetch: VecDeque<Fetch>,
    /// Removals from the listing; they go with the last page.
    removed: Vec<Href>,
    /// `None` after the last page and after an error.
    cursor: Option<Cursor>,
    /// The last page was given.
    finished: bool,
}

/// An object to fetch.
#[derive(Debug, Clone)]
pub(crate) struct Fetch {
    /// As the server spells it.
    href: String,
    /// As the caller spells it.
    out: Href,
    /// What the listing said.
    etag: Option<String>,
}

impl Fetch {
    /// One href, spelled the same for the server and the caller, with no listed etag.
    pub(crate) fn one(href: &str) -> Self {
        Self::listed(href.to_owned(), None)
    }

    /// One href as a listing named it, with its etag.
    pub(crate) fn listed(href: String, etag: Option<String>) -> Self {
        Self {
            out: Href::new(href.as_str()),
            href,
            etag,
        }
    }
}

/// What a fetch by href gave ([`CalDav::fetch`]), and what one page fetched.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    pub objects: Vec<Object>,
    /// Hrefs the server says are gone.
    pub removed: Vec<Href>,
    /// Hrefs the server still does not give: ask again on a later run.
    pub skipped: Vec<Href>,
}

impl Fetched {
    fn append(&mut self, mut other: Fetched) {
        self.objects.append(&mut other.objects);
        self.removed.append(&mut other.removed);
        self.skipped.append(&mut other.skipped);
    }
}

/// What the caller's cursor says. A listing cursor holds nothing.
enum Previous {
    Token(String),
    Ctag(String),
}

/// One href in a listing, by the latest answer.
pub(crate) enum Entry {
    Present(Option<String>),
    Gone,
}

pub(crate) struct Listed {
    /// As the server spells it.
    pub(crate) href: String,
    pub(crate) entry: Entry,
}

/// What the server listed, by [`key`].
pub(crate) struct Listing {
    pub(crate) entries: BTreeMap<String, Listed>,
    coverage: Coverage,
    pub(crate) cursor: Cursor,
}

impl CalDav {
    /// Lists what changed in `calendar` since `cursor` and returns the run that fetches it.
    /// `known` holds the caller's objects of this calendar (href to etag): an object with the
    /// same etag is not fetched again, and a complete whole listing removes the known hrefs it
    /// does not name.
    pub async fn changes(
        &self,
        calendar: &Calendar,
        cursor: Option<&Cursor>,
        known: &HashMap<Href, String>,
    ) -> Result<Run<'_>> {
        let collection = dav::same_origin(&self.home, &calendar.href)?;
        let previous = cursor.map(previous).transpose()?.flatten();
        let listing = self.list(&collection, calendar, previous).await?;
        // The caller's objects by key. Two spellings of one href are one object: the first
        // stands for it, and the others are stale copies that are removed.
        let mut caller: BTreeMap<String, Vec<(&Href, &String)>> = BTreeMap::new();
        for (href, etag) in known {
            caller.entry(href.key()).or_default().push((href, etag));
        }
        let mut fetch = VecDeque::new();
        let mut removed = Vec::new();
        for spellings in caller.values_mut() {
            spellings.sort();
            removed.extend(spellings[1..].iter().map(|(href, _)| (*href).clone()));
        }
        for (k, listed) in &listing.entries {
            let mine = caller.get(k).map(|spellings| spellings[0]);
            let out = mine.map_or_else(|| Href::new(&listed.href), |(href, _)| href.clone());
            match &listed.entry {
                Entry::Gone => removed.push(out),
                Entry::Present(etag) => {
                    let same = etag.is_some() && mine.map(|(_, e)| e) == etag.as_ref();
                    // The copy that stays may be the stale one: fetch it again.
                    let duplicate = caller.get(k).is_some_and(|s| s.len() > 1);
                    if !same || duplicate {
                        fetch.push_back(Fetch {
                            href: listed.href.clone(),
                            out,
                            etag: etag.clone(),
                        });
                    }
                }
            }
        }
        if listing.coverage == Coverage::Whole {
            removed.extend(
                caller
                    .iter()
                    .filter(|(k, _)| !listing.entries.contains_key(*k))
                    .map(|(_, spellings)| spellings[0].0.clone()),
            );
        } else {
            // A duplicate that a delta does not name: fetch it too.
            for (k, spellings) in &caller {
                if spellings.len() > 1 && !listing.entries.contains_key(k) {
                    let href = spellings[0].0.clone();
                    fetch.push_back(Fetch {
                        href: href.as_str().to_owned(),
                        out: href,
                        etag: None,
                    });
                }
            }
        }
        Ok(Run {
            caldav: self,
            collection,
            coverage: listing.coverage,
            fetch,
            removed,
            cursor: Some(listing.cursor),
            finished: false,
        })
    }

    /// Fetches these hrefs of `calendar` again, without a listing: the caller's skipped hrefs
    /// from earlier runs. Same pages, splits and removal rules as a run; hrefs come back as
    /// given. An href on another host is `Rejected`.
    pub async fn fetch(&self, calendar: &Calendar, hrefs: &[Href]) -> Result<Fetched> {
        let collection = dav::same_origin(&self.home, &calendar.href)?;
        let wanted = hrefs
            .iter()
            .map(|href| {
                dav::same_origin(&collection, href.as_str())?;
                Ok(Fetch {
                    href: href.as_str().to_owned(),
                    out: href.clone(),
                    etag: None,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mut fetched = Fetched::default();
        for batch in wanted.chunks(BATCH) {
            fetched.append(self.fetch_page(&collection, batch).await?);
        }
        Ok(fetched)
    }

    async fn list(
        &self,
        collection: &Url,
        calendar: &Calendar,
        previous: Option<Previous>,
    ) -> Result<Listing> {
        if calendar.sync.collection {
            let token = match &previous {
                Some(Previous::Token(token)) => token.as_str(),
                _ => "",
            };
            if let Some(listing) = self.sync_collection(collection, token, true).await? {
                return Ok(listing);
            }
        }
        if calendar.sync.ctag
            && let Some(ctag) = self.ctag(collection).await?
        {
            let cursor = Cursor(format!("ctag:{ctag}"));
            if matches!(&previous, Some(Previous::Ctag(old)) if *old == ctag) {
                return Ok(Listing {
                    entries: BTreeMap::new(),
                    coverage: Coverage::Changes,
                    cursor,
                });
            }
            // The ctag is read before the listing: a change during the listing gives a new
            // ctag, so the next run lists again (Evolution keeps the same order).
            let listing = self.whole(collection).await?;
            // A time-range listing does not cover the calendar: a ctag cursor would keep the
            // rest out until the ctag changes.
            if listing.coverage == Coverage::TimeRange {
                return Ok(listing);
            }
            return Ok(Listing { cursor, ..listing });
        }
        self.whole(collection).await
    }

    /// `None`: the server does not do this REPORT; the caller falls back. A truncated whole
    /// listing is checked with a PROPFIND listing when `confirm` is set.
    pub(crate) async fn sync_collection(
        &self,
        collection: &Url,
        token: &str,
        confirm: bool,
    ) -> Result<Option<Listing>> {
        let whole = token.is_empty();
        let mut token = token.to_owned();
        let mut seen = HashSet::new();
        let mut entries = BTreeMap::new();
        let mut empty_rounds = 0;
        for round in 0..MAX_ROUNDS {
            let body = format!(
                r#"<?xml version="1.0" encoding="utf-8"?><d:sync-collection xmlns:d="DAV:"><d:sync-token>{}</d:sync-token><d:sync-level>1</d:sync-level><d:prop><d:getetag/></d:prop></d:sync-collection>"#,
                dav::escape(&token)
            );
            let answer = self.report(collection, body).await?;
            if !answer.is_success() {
                if !token.is_empty() && expired(&answer, round) {
                    return Err(Error::CursorExpired(
                        "the calendar's sync token expired".into(),
                    ));
                }
                if round == 0
                    && (unsupported(answer.status) || (whole && unsupported_initial(answer.status)))
                {
                    return Ok(None);
                }
                return Err(dav::failure(&answer));
            }
            let known = entries.len();
            // Servers without RFC 6578 (for example cPanel) can answer an initial empty-token
            // `sync-collection` with a 2xx body that is not WebDAV multistatus XML or carries
            // no `DAV:sync-token`. Fall back to ctag/PROPFIND/calendar-query on that initial
            // probe only; a delta or continuation error, or a foreign href (`Rejected`), still
            // fails the run.
            let multistatus = match dav::multistatus(&answer) {
                Ok(multistatus) => multistatus,
                Err(Error::Server { .. }) if whole && round == 0 => return Ok(None),
                Err(e) => return Err(e),
            };
            let (truncated, next) = match read_sync(collection, &multistatus, &mut entries) {
                Ok(parsed) => parsed,
                Err(Error::Server { .. }) if whole && round == 0 => return Ok(None),
                Err(e) => return Err(e),
            };
            if !truncated {
                let coverage = if !whole {
                    Coverage::Changes
                } else if round == 0 {
                    Coverage::Whole
                } else if !confirm {
                    Coverage::Unconfirmed
                } else {
                    // A truncated first listing can leave objects out (Nextcloud): only a
                    // PROPFIND listing says which known objects are really gone.
                    self.confirm(collection, &mut entries).await?
                };
                return Ok(Some(Listing {
                    entries,
                    coverage,
                    cursor: Cursor(format!("sync:{next}")),
                }));
            }
            if next == token || !seen.insert(next.clone()) {
                return Err(Error::Server {
                    message: "the CalDAV server repeats its sync token".into(),
                    retry_after: None,
                });
            }
            // A new token with nothing new each time never ends, and makes a request each time.
            empty_rounds = if entries.len() == known {
                empty_rounds + 1
            } else {
                0
            };
            if empty_rounds == MAX_EMPTY_ROUNDS {
                break;
            }
            token = next;
        }
        Err(Error::Server {
            message: "the CalDAV server truncates its changes without end".into(),
            retry_after: None,
        })
    }

    /// Adds a PROPFIND listing to a truncated whole sync listing. `Unconfirmed` when the server
    /// refuses it.
    async fn confirm(
        &self,
        collection: &Url,
        entries: &mut BTreeMap<String, Listed>,
    ) -> Result<Coverage> {
        let Some(listing) = self.listing(collection).await? else {
            return Ok(Coverage::Unconfirmed);
        };
        for (k, listed) in listing.entries {
            entries.entry(k).or_insert(listed);
        }
        Ok(Coverage::Whole)
    }

    /// The collection's `getctag`; `None` when the server does not send one.
    pub(crate) async fn ctag(&self, collection: &Url) -> Result<Option<String>> {
        let answer = self
            .dav
            .propfind(collection, Depth::Zero, "<cs:getctag/>", Ask::SMALL)
            .await?;
        let multistatus = dav::multistatus(&answer)?;
        Ok(dav::responses(&multistatus)
            .find_map(|r| dav::prop(r, Ns::CalendarServer, "getctag"))
            .map(Element::text)
            .filter(|c| !c.is_empty())
            .map(str::to_owned))
    }

    /// Every object with its etag; the time-range query when the server refuses the listing.
    async fn whole(&self, collection: &Url) -> Result<Listing> {
        match self.listing(collection).await? {
            Some(listing) => Ok(listing),
            None => self.query(collection).await,
        }
    }

    /// Every object of the collection with its etag (PROPFIND Depth 1). `None` when the server
    /// refuses the listing or cuts it short.
    pub(crate) async fn listing(&self, collection: &Url) -> Result<Option<Listing>> {
        let answer = self
            .dav
            .propfind(
                collection,
                Depth::One,
                "<d:resourcetype/><d:getetag/>",
                Ask::LARGE,
            )
            .await?;
        if !answer.is_success() && !answer.too_large && refused(answer.status) {
            return Ok(None);
        }
        let multistatus = dav::multistatus(&answer)?;
        if cut_short(&multistatus) {
            return Ok(None);
        }
        Ok(Some(Listing {
            entries: members(collection, &multistatus)?,
            coverage: Coverage::Whole,
            cursor: Cursor("listing".into()),
        }))
    }

    /// The objects from a year back to two years ahead (`calendar-query`).
    async fn query(&self, collection: &Url) -> Result<Listing> {
        let now = jiff::Timestamp::now().as_millisecond();
        self.query_range(collection, now - BACK_MS, now + AHEAD_MS)
            .await
    }

    /// The objects that touch `start_ms..end_ms` (`calendar-query`), with their etags.
    pub(crate) async fn query_range(
        &self,
        collection: &Url,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Listing> {
        let body = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#,
            utc(start_ms)?,
            utc(end_ms)?
        );
        let answer = self.report(collection, body).await?;
        let multistatus = dav::multistatus(&answer)?;
        if cut_short(&multistatus) {
            return Err(error::cut_short());
        }
        Ok(Listing {
            entries: members(collection, &multistatus)?,
            coverage: Coverage::TimeRange,
            cursor: Cursor("listing".into()),
        })
    }

    /// The hrefs a `calendar-query` with this body names; `None` when the server does not do
    /// this query (iCloud answers every `text-match` with 412).
    pub(crate) async fn query_hrefs(
        &self,
        collection: &Url,
        body: String,
    ) -> Result<Option<Vec<String>>> {
        let answer = self.report(collection, body).await?;
        if answer.status == StatusCode::PRECONDITION_FAILED || unsupported(answer.status) {
            return Ok(None);
        }
        if !answer.is_success() {
            return Err(dav::failure(&answer));
        }
        let multistatus = dav::multistatus(&answer)?;
        if cut_short(&multistatus) {
            return Err(error::cut_short());
        }
        Ok(Some(
            members(collection, &multistatus)?
                .into_values()
                .map(|l| l.href)
                .collect(),
        ))
    }

    pub(crate) async fn report(
        &self,
        collection: &Url,
        body: String,
    ) -> Result<hyperbox_net::Answer> {
        self.dav
            .send(
                dav::method("REPORT"),
                collection,
                Some(Depth::One),
                Some(body),
                Ask::LARGE,
            )
            .await
    }

    /// One page of objects with `calendar-multiget`.
    /// `None` when the answer is larger than this crate reads.
    async fn multiget(&self, collection: &Url, batch: &[Fetch]) -> Result<Option<Fetched>> {
        let answer = self.report(collection, multiget_body(batch)).await?;
        if answer.too_large {
            return Ok(None);
        }
        let (mut fetched, omitted) = read_multiget(collection, &dav::multistatus(&answer)?, batch)?;
        for f in omitted {
            // RFC 4791 wants a 404 for a missing href, but a short answer leaves out real
            // objects too, so an omission alone never removes. Cyrus omits a missing href: the
            // quirk only saves the check, and the next listing names a real deletion.
            let gone = !self.quirks.multiget_omits_missing
                && self.gone(&dav::same_origin(collection, &f.href)?).await?;
            if gone {
                fetched.removed.push(f.out.clone());
            } else {
                fetched.skipped.push(f.out.clone());
            }
        }
        Ok(Some(fetched))
    }

    /// One page of objects. A multiget answer larger than this crate reads (inline
    /// attachments) is asked again in halves, down to one href; one object that is still too
    /// large is skipped, so it never stops the calendar.
    pub(crate) async fn fetch_page(&self, collection: &Url, batch: &[Fetch]) -> Result<Fetched> {
        if self.quirks.one_get_at_a_time {
            return self.get_each(collection, batch).await;
        }
        let mut fetched = Fetched::default();
        let mut parts = vec![batch];
        while let Some(part) = parts.pop() {
            match self.multiget(collection, part).await? {
                Some(answer) => fetched.append(answer),
                None if part.len() > 1 => {
                    let (first, second) = part.split_at(part.len() / 2);
                    parts.push(second);
                    parts.push(first);
                }
                None => fetched.skipped.extend(part.iter().map(|f| f.out.clone())),
            }
        }
        Ok(fetched)
    }

    /// One page of objects with one GET at a time.
    async fn get_each(&self, collection: &Url, batch: &[Fetch]) -> Result<Fetched> {
        let mut fetched = Fetched::default();
        // A 5xx with no `Retry-After` is a skip of its object (one object that always fails
        // must not stop its calendar) only while the server answers the others: with no other
        // answer in the page, or after three in a row, it is an outage, and the page fails.
        let mut answered = false;
        let mut in_a_row = 0;
        let mut fault = None;
        // An auth error removes its object only while the calendar is served: another GET of the
        // page gave its object, or the calendar answers a PROPFIND of itself. Else the whole
        // calendar is refused, not one object gone.
        let mut got = false;
        let mut denied = Vec::new();
        for f in batch {
            let url = dav::same_origin(collection, &f.href)?;
            let answer = self
                .dav
                .send(Method::GET, &url, None, None, Ask::LARGE)
                .await?;
            if answer.too_large {
                fetched.skipped.push(f.out.clone());
                continue;
            }
            if answer.status.is_server_error() && answer.busy.is_none() {
                in_a_row += 1;
                if in_a_row == MAX_FAULTS_IN_A_ROW {
                    return Err(dav::failure(&answer));
                }
                fault = Some(dav::failure(&answer));
                fetched.skipped.push(f.out.clone());
                continue;
            }
            answered = true;
            in_a_row = 0;
            if answer.is_success() {
                got = true;
                let etag = answer
                    .headers
                    .get(ETAG)
                    .and_then(|e| e.to_str().ok())
                    .map(str::to_owned)
                    .or_else(|| f.etag.clone())
                    .unwrap_or_default();
                fetched.objects.push(Object {
                    href: f.out.clone(),
                    etag,
                    ics: String::from_utf8_lossy(&answer.body).into_owned(),
                });
                continue;
            }
            match answer.status {
                StatusCode::NOT_FOUND | StatusCode::GONE => fetched.removed.push(f.out.clone()),
                // iCloud answers an auth error for an object that is gone, and also for one
                // it will not give. Only the object's own PROPFIND tells them apart.
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
                    if self.quirks.auth_error_for_missing =>
                {
                    if self.gone(&url).await? {
                        denied.push(f.out.clone());
                    } else {
                        fetched.skipped.push(f.out.clone());
                    }
                }
                _ => return Err(dav::failure(&answer)),
            }
        }
        if let Some(e) = fault.filter(|_| !answered) {
            return Err(e);
        }
        if !denied.is_empty() {
            if got || self.serves(collection).await? {
                fetched.removed.append(&mut denied);
            } else {
                fetched.skipped.append(&mut denied);
            }
        }
        Ok(fetched)
    }

    /// The collection answers a PROPFIND of itself.
    async fn serves(&self, collection: &Url) -> Result<bool> {
        let answer = self
            .dav
            .propfind(collection, Depth::Zero, "<d:resourcetype/>", Ask::SMALL)
            .await?;
        Ok(answer.is_success())
    }

    /// A PROPFIND Depth 0 of one object: `true` on a 404 or 410, `false` when it is there or
    /// the server refuses to show it (403). Any other answer is its error (a 401 is `Auth`).
    pub(crate) async fn gone(&self, object: &Url) -> Result<bool> {
        let answer = self
            .dav
            .propfind(object, Depth::Zero, "<d:getetag/>", Ask::SMALL)
            .await?;
        match answer.status {
            StatusCode::NOT_FOUND | StatusCode::GONE => return Ok(true),
            // The server will not show it (iCloud: an event with no DTEND): a skip, not a
            // reason to stop the calendar. A 401 stays `Auth`.
            StatusCode::FORBIDDEN => return Ok(false),
            _ => {}
        }
        let multistatus = dav::multistatus(&answer)?;
        Ok(dav::responses(&multistatus).any(|r| matches!(entry(r), Entry::Gone)))
    }
}

impl Run<'_> {
    pub fn coverage(&self) -> Coverage {
        self.coverage
    }

    /// The run gave its last page (with the cursor). False while pages remain and after an
    /// error, so a caller can tell a finished run from a failed one once `next` gives `None`.
    pub fn finished_cleanly(&self) -> bool {
        self.finished
    }

    /// The next page; `None` after the last one. An error comes once, and then the run is
    /// over: `next` gives `None` and no cursor. The pages already applied are safe; start a
    /// new run.
    pub async fn next(&mut self) -> Result<Option<Page>> {
        if self.cursor.is_none() {
            return Ok(None);
        }
        let take = self.fetch.len().min(BATCH);
        let batch: Vec<Fetch> = self.fetch.iter().take(take).cloned().collect();
        let result = if batch.is_empty() {
            Ok(Fetched::default())
        } else {
            self.caldav.fetch_page(&self.collection, &batch).await
        };
        let mut fetched = match result {
            Ok(fetched) => fetched,
            Err(e) => {
                self.cursor = None;
                self.fetch.clear();
                self.removed.clear();
                return Err(e);
            }
        };
        self.fetch.drain(..take);
        let cursor = if self.fetch.is_empty() {
            fetched.removed.append(&mut self.removed);
            self.finished = true;
            self.cursor.take()
        } else {
            None
        };
        Ok(Some(Page {
            objects: fetched.objects,
            removed: fetched.removed,
            skipped: fetched.skipped,
            cursor,
        }))
    }
}

/// One sync-collection answer into `entries`. Gives whether it was truncated (a 507) and the
/// new token. An href on another host fails it.
fn read_sync(
    collection: &Url,
    multistatus: &Element,
    entries: &mut BTreeMap<String, Listed>,
) -> Result<(bool, String)> {
    let mut truncated = false;
    for response in dav::responses(multistatus) {
        if dav::status(response) == Some(StatusCode::INSUFFICIENT_STORAGE) {
            truncated = true;
            continue;
        }
        let url = resolve(collection, response)?;
        if same_path(&url, collection) {
            continue;
        }
        // A later round says what is true now (an object deleted and made again).
        entries.insert(
            key(url.path()),
            Listed {
                href: url.path().to_owned(),
                entry: entry(response),
            },
        );
    }
    let next = multistatus
        .child(Ns::Dav, "sync-token")
        .map(Element::text)
        .filter(|t| !t.is_empty())
        .ok_or_else(error::unreadable)?;
    Ok((truncated, next.to_owned()))
}

/// A `calendar-multiget` of the batch's hrefs, with etag and data.
pub(crate) fn multiget_body(batch: &[Fetch]) -> String {
    let hrefs: String = batch
        .iter()
        .map(|f| format!("<d:href>{}</d:href>", dav::escape(&f.href)))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-multiget xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/><c:calendar-data/></d:prop>{hrefs}</c:calendar-multiget>"#
    )
}

/// The objects, removals and skips of a multiget answer, and the requested hrefs it left
/// out. An answer cut short (a 507) or naming another host fails.
pub(crate) fn read_multiget<'b>(
    collection: &Url,
    multistatus: &Element,
    batch: &'b [Fetch],
) -> Result<(Fetched, Vec<&'b Fetch>)> {
    if cut_short(multistatus) {
        return Err(error::cut_short());
    }
    let mut answered: HashMap<String, &Element> = HashMap::new();
    for response in dav::responses(multistatus) {
        answered.insert(key(resolve(collection, response)?.path()), response);
    }
    let mut fetched = Fetched::default();
    let mut omitted = Vec::new();
    for f in batch {
        let Some(response) = answered.get(&key(&f.href)) else {
            omitted.push(f);
            continue;
        };
        if matches!(entry(response), Entry::Gone) {
            fetched.removed.push(f.out.clone());
            continue;
        }
        let data = dav::prop(response, Ns::CalDav, "calendar-data")
            .map(Element::raw_text)
            .filter(|d| !d.trim().is_empty());
        match data {
            Some(ics) => fetched.objects.push(Object {
                href: f.out.clone(),
                etag: dav::prop(response, Ns::Dav, "getetag")
                    .map(|e| e.text().to_owned())
                    .or_else(|| f.etag.clone())
                    .unwrap_or_default(),
                ics: ics.to_owned(),
            }),
            // Fastmail answers 403 for an event with PARTICIPANT components.
            None => fetched.skipped.push(f.out.clone()),
        }
    }
    Ok((fetched, omitted))
}

fn previous(cursor: &Cursor) -> Result<Option<Previous>> {
    let text = cursor.0.as_str();
    if let Some(token) = text.strip_prefix("sync:") {
        Ok(Some(Previous::Token(token.to_owned())))
    } else if let Some(ctag) = text.strip_prefix("ctag:") {
        Ok(Some(Previous::Ctag(ctag.to_owned())))
    } else if text == "listing" {
        Ok(None)
    } else {
        Err(Error::CursorExpired(
            "the calendar cursor is not one this version reads".into(),
        ))
    }
}

/// A response's entry: gone on a 404 or 410 status, else present with its etag.
fn entry(response: &Element) -> Entry {
    match dav::status(response) {
        Some(StatusCode::NOT_FOUND | StatusCode::GONE) => Entry::Gone,
        _ => Entry::Present(dav::prop(response, Ns::Dav, "getetag").map(|e| e.text().to_owned())),
    }
}

/// The URL of a response's href on the collection's origin. A missing href is unreadable; one
/// on another host fails the run, because dropping it would make the object look deleted.
fn resolve(collection: &Url, response: &Element) -> Result<Url> {
    let href = dav::href(response).ok_or_else(error::unreadable)?;
    let url = collection.join(href).map_err(|_| error::unreadable())?;
    if url.origin() != collection.origin() {
        return Err(error::foreign_href());
    }
    Ok(url)
}

/// The objects of a listing or a query, by [`key`]: not the collection itself, not a
/// collection inside it.
fn members(collection: &Url, multistatus: &Element) -> Result<BTreeMap<String, Listed>> {
    let mut entries = BTreeMap::new();
    for response in dav::responses(multistatus) {
        let url = resolve(collection, response)?;
        let folder = dav::prop(response, Ns::Dav, "resourcetype")
            .is_some_and(|t| t.child(Ns::Dav, "collection").is_some());
        if same_path(&url, collection) || folder {
            continue;
        }
        entries.insert(
            key(url.path()),
            Listed {
                href: url.path().to_owned(),
                entry: entry(response),
            },
        );
    }
    Ok(entries)
}

/// A response with a 507: the server cut the answer short.
fn cut_short(multistatus: &Element) -> bool {
    dav::responses(multistatus).any(|r| dav::status(r) == Some(StatusCode::INSUFFICIENT_STORAGE))
}

/// A REPORT that the server does not do: a 501, or a 4xx that refuses the method or body.
fn unsupported(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::BAD_REQUEST
            | StatusCode::FORBIDDEN
            | StatusCode::METHOD_NOT_ALLOWED
            | StatusCode::UNSUPPORTED_MEDIA_TYPE
            | StatusCode::NOT_IMPLEMENTED
    )
}

/// Additional client statuses that refuse an initial empty-token `sync-collection` REPORT
/// (when a token is present, 412 is handled as `CursorExpired` first, and 404 still fails
/// as `NotFound` for a deleted or renamed collection).
fn unsupported_initial(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::NOT_FOUND | StatusCode::PRECONDITION_FAILED | StatusCode::UNPROCESSABLE_ENTITY
    )
}

/// A Depth 1 listing the server will not give.
fn refused(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::FORBIDDEN
            | StatusCode::METHOD_NOT_ALLOWED
            | StatusCode::NOT_IMPLEMENTED
            | StatusCode::INSUFFICIENT_STORAGE
    )
}

/// The stored token is too old: RFC 6578's `DAV:valid-sync-token` error body, or (as
/// Evolution reads it) a 409, 410 or 412 to the first request, whatever its body (a proxy
/// sends an HTML error page).
fn expired(answer: &hyperbox_net::Answer, round: usize) -> bool {
    if !answer.status.is_client_error() {
        return false;
    }
    let first = round == 0
        && matches!(
            answer.status,
            StatusCode::CONFLICT | StatusCode::GONE | StatusCode::PRECONDITION_FAILED
        );
    first || invalid_token(&answer.body)
}

/// The body is `<DAV:error><DAV:valid-sync-token/></DAV:error>`.
fn invalid_token(body: &[u8]) -> bool {
    xml::parse(body)
        .is_ok_and(|e| e.is(Ns::Dav, "error") && e.child(Ns::Dav, "valid-sync-token").is_some())
}

fn same_path(a: &Url, b: &Url) -> bool {
    key(a.path()).trim_end_matches('/') == key(b.path()).trim_end_matches('/')
}

/// RFC 5545 UTC date-time (`20261118T000000Z`).
fn utc(ms: i64) -> Result<String> {
    let at = jiff::Timestamp::from_millisecond(ms)
        .map_err(|_| Error::Invalid("the calendar time range is out of range".into()))?;
    Ok(at.strftime("%Y%m%dT%H%M%SZ").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::tests::broken;

    const SYNC: &str = r#"<d:multistatus xmlns:d="DAV:">
<d:response><d:href>/cal/a.ics</d:href><d:propstat><d:prop><d:getetag>"1"</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/b%40x.ics</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>
<d:response><d:href>/cal/</d:href><d:status>HTTP/1.1 507 Insufficient Storage</d:status></d:response>
<d:sync-token>https://example.com/s/2</d:sync-token></d:multistatus>"#;

    const MULTIGET: &str = r#"<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
<d:response><d:href>/cal/a.ics</d:href><d:propstat><d:prop><d:getetag>"2"</d:getetag><c:calendar-data>BEGIN:VCALENDAR&#13;
END:VCALENDAR&#13;
</c:calendar-data></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
<d:response><d:href>/cal/b@x.ics</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>
<d:response><d:href>/cal/d.ics</d:href><d:propstat><d:prop><d:getetag>"4"</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><c:calendar-data/></d:prop><d:status>HTTP/1.1 403 Forbidden</d:status></d:propstat></d:response>
</d:multistatus>"#;

    fn collection() -> Url {
        Url::parse("https://dav.example.com/cal/").unwrap()
    }

    fn batch() -> Vec<Fetch> {
        ["/cal/a.ics", "/cal/b%40x.ics", "/cal/c.ics", "/cal/d.ics"]
            .iter()
            .map(|h| Fetch {
                href: h.to_string(),
                out: Href::new(format!("caller:{h}")),
                etag: None,
            })
            .collect()
    }

    #[test]
    fn reads_a_truncated_sync_answer() {
        let mut entries = BTreeMap::new();
        let root = xml::parse(SYNC.as_bytes()).unwrap();
        let (truncated, next) = read_sync(&collection(), &root, &mut entries).unwrap();
        assert!(truncated);
        assert_eq!(next, "https://example.com/s/2");
        assert!(matches!(&entries["/cal/a.ics"].entry, Entry::Present(Some(e)) if e == "\"1\""));
        assert!(matches!(entries["/cal/b@x.ics"].entry, Entry::Gone));
        assert_eq!(entries["/cal/b@x.ics"].href, "/cal/b%40x.ics");
    }

    #[test]
    fn reads_a_multiget_answer_its_gaps_and_its_refusals() {
        let root = xml::parse(MULTIGET.as_bytes()).unwrap();
        let batch = batch();
        let (fetched, omitted) = read_multiget(&collection(), &root, &batch).unwrap();
        assert_eq!(fetched.objects.len(), 1);
        assert_eq!(fetched.objects[0].href.as_str(), "caller:/cal/a.ics");
        assert_eq!(fetched.objects[0].etag, "\"2\"");
        assert_eq!(
            fetched.objects[0].ics,
            "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n"
        );
        // b is answered 404 under another spelling; c is left out; d is refused.
        assert_eq!(fetched.removed, [Href::from("caller:/cal/b%40x.ics")]);
        assert_eq!(fetched.skipped, [Href::from("caller:/cal/d.ics")]);
        assert_eq!(omitted.len(), 1);
        assert_eq!(omitted[0].href, "/cal/c.ics");
    }

    #[test]
    fn a_multiget_cut_short_or_naming_another_host_fails() {
        let batch = batch();
        let cut = MULTIGET.replace(
            "</d:multistatus>",
            "<d:response><d:href>/cal/</d:href><d:status>HTTP/1.1 507 Insufficient Storage</d:status></d:response></d:multistatus>",
        );
        let root = xml::parse(cut.as_bytes()).unwrap();
        assert!(read_multiget(&collection(), &root, &batch).is_err());
        let foreign = MULTIGET.replace(
            "<d:href>/cal/a.ics</d:href>",
            "<d:href>http://dav.example.com/cal/a.ics</d:href>",
        );
        let root = xml::parse(foreign.as_bytes()).unwrap();
        assert!(read_multiget(&collection(), &root, &batch).is_err());
    }

    #[test]
    fn broken_sync_and_multiget_answers_never_panic() {
        let batch = batch();
        for body in broken(SYNC, 10_000) {
            if let Ok(root) = xml::parse(&body) {
                let _ = read_sync(&collection(), &root, &mut BTreeMap::new());
                let _ = members(&collection(), &root);
            }
        }
        for body in broken(MULTIGET, 10_000) {
            if let Ok(root) = xml::parse(&body) {
                let _ = read_multiget(&collection(), &root, &batch);
            }
        }
    }

    #[test]
    fn a_time_bound_is_an_rfc_5545_utc_time() {
        assert_eq!(utc(0).unwrap(), "19700101T000000Z");
        assert_eq!(utc(1_794_960_000_000).unwrap(), "20261118T000000Z");
        assert!(utc(i64::MAX).is_err());
    }

    #[test]
    fn an_unknown_cursor_is_expired() {
        assert!(matches!(
            previous(&Cursor("v2:x".into())),
            Err(Error::CursorExpired(_))
        ));
        assert!(matches!(
            previous(&Cursor("sync:https://x/1".into())),
            Ok(Some(Previous::Token(t))) if t == "https://x/1"
        ));
    }

    #[test]
    fn only_a_valid_sync_token_error_body_is_an_expired_token() {
        assert!(invalid_token(
            br#"<d:error xmlns:d="DAV:"><d:valid-sync-token/></d:error>"#
        ));
        assert!(!invalid_token(
            br#"<d:error xmlns:d="DAV:"><d:number-of-matches-within-limits/></d:error>"#
        ));
        assert!(!invalid_token(b"valid-sync-token"));
        assert!(!invalid_token(b""));
    }
}
