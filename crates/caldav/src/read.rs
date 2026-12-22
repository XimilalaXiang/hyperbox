//! The engine's read of one calendar (docs/adr/0016 D5), page by page:
//!
//! - Snapshot (no cursor, or the engine's window moved): `sync-collection` with an empty token
//!   for the token first, then a `calendar-query` of the window for the hrefs, then their bodies
//!   with `calendar-multiget` in pages. The pages are a `Window` set: the engine removes the
//!   synced rows of the window that the set did not name, unless the set skipped an object. A
//!   change between the token and the query is in the next delta too, so nothing falls between
//!   them. When the window moved and the token is still good, the delta since the token comes
//!   first (its removals, and its changed objects with the window's), so a deletion outside
//!   the new window (a series that began before it) still lands.
//! - Delta: `sync-collection` with the token (a 507 loops inside it), then a multiget of every
//!   changed href in pages. A removal comes only from the server: a 404 in the listing or in a
//!   multiget. An expired token is `CursorExpired`; the engine then reads a snapshot.
//! - A collection without `sync-collection` falls back as D5 says: its ctag (unchanged:
//!   nothing to read), then a PROPFIND listing of every object, whose bodies come in pages as a
//!   `Collection` set: the engine removes the synced rows of the calendar that the set did not
//!   name, unless the set skipped an object. Without a ctag, the listing runs each round. A
//!   server that refuses the listing, cuts it short, names no object in it, or fails it with
//!   an error that is not `Auth` or `Offline` gets the window snapshot.
//! - A server that may leave deletions out of `sync-collection` (old Nextcloud,
//!   [`Quirks::may_miss_deletions`](crate::Quirks)) gets the same `Collection` set on its first
//!   fill and then once a day, after the delta: the deletions the deltas missed go then. The
//!   listing is an extra: when it fails, the delta (or the window snapshot) still lands, and
//!   the listing is tried again after an hour (`Server`: a 5xx, a busy server) or a day.
//!
//! The engine keeps no href. The cursor carries what a removal needs: the uid and the
//! RECURRENCE-IDs of each object whose items the href alone does not name (its file name is
//! not `<uid>.ics`, or it has overrides). A `more` cursor also carries the hrefs still to fetch,
//! so a restart reads the next page, not the listing again. Hrefs the server lists but does not
//! give are kept and asked for again after an hour, then once a day.

use std::collections::{BTreeMap, HashSet};

use hyperbox_core::contract::calendar::{
    CalendarCursor, CalendarItem, CalendarPage, CalendarRange, ConferenceKind, ConferenceState,
    Coverage, Details, Event, Guest, GuestStatus, ItemKey, ItemKind, ObjectInfo, Occurrence,
    Recurrence, Role, RoomState, Rsvp,
};
use hyperbox_core::contract::{Error, Result};
use reqwest::Url;
use serde::{Deserialize, Serialize};

use crate::dav;
use crate::href::key;
use crate::sync::{Entry, Fetch, Object};
use crate::{CalDav, Href};

/// The cursor's version. Another one is `CursorExpired`.
const PREFIX: &str = "caldav1:";
/// The first wait before a skipped href is asked for again, and every later one.
const FIRST_RETRY_MS: i64 = 3_600_000;
const LATER_RETRY_MS: i64 = 86_400_000;
/// How often a server that may miss deletions lists every object.
const LISTING_EVERY_MS: i64 = 86_400_000;
/// The wait before a listing that failed with a `Server` error is tried again.
const LISTING_RETRY_MS: i64 = 3_600_000;

/// What the cursor holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    /// The window (start, end ms) the last snapshot read.
    window: (i64, i64),
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    /// For a collection without `sync-collection`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ctag: Option<String>,
    /// The last snapshot listed every object, so a window move needs no new one while the
    /// ctag stays the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    collection: bool,
    /// When the last listing of every object began (ms). A failed one sets it back so that the
    /// next try comes after its wait.
    #[serde(default, skip_serializing_if = "is_zero")]
    listed_at: i64,
    /// By href key: the objects whose items the href does not name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    objects: BTreeMap<String, Known>,
    /// By href key: the hrefs the server did not give, with when to ask again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    skipped: BTreeMap<String, Retry>,
    /// The page set in progress (a `more` cursor only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    set: Option<Set>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    uid: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    overrides: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Retry {
    href: String,
    at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Set {
    snapshot: bool,
    /// The snapshot lists every object of the calendar (`Coverage::Collection`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    collection: bool,
    /// Hrefs as the server spells them, with the etag the listing gave.
    fetch: Vec<(String, Option<String>)>,
}

impl CalDav {
    /// One page of `calendar`'s read for the engine (contract v15, [`CalendarSource`]).
    ///
    /// [`CalendarSource`]: hyperbox_core::contract::calendar::CalendarSource
    pub(crate) async fn read(
        &self,
        calendar: &str,
        window: &CalendarRange,
        cursor: Option<&CalendarCursor>,
    ) -> Result<CalendarPage> {
        let collection = dav::same_origin(&self.home, calendar)?;
        let bounds = (window.start_ms, window.end_ms);
        let mut state = match cursor {
            None => State::default(),
            Some(cursor) => decode(cursor)?,
        };
        let mut removed = Vec::new();
        if state.set.is_none() {
            let now = jiff::Timestamp::now().as_millisecond();
            // A token or a window query covers its window; a listing of every object covers
            // them all.
            let covered = state.window == bounds || (state.token.is_none() && state.collection);
            if covered
                && self
                    .delta(&collection, &mut state, &mut removed, now)
                    .await?
            {
                state.window = bounds;
                if state.token.is_some() && self.listing_due(&state, now) {
                    self.try_list_all(&collection, &mut state, now).await?;
                }
                return self.page(&collection, state, removed).await;
            }
            // A snapshot; the objects outside it keep what the cursor knew.
            state.window = bounds;
            let changed = self
                .moved(&collection, &mut state, &mut removed, now)
                .await?;
            self.snapshot(&collection, &mut state, changed, now).await?;
        }
        self.page(&collection, state, removed).await
    }

    /// Lists the changes since the token into `state.set`. False: read a snapshot instead.
    async fn delta(
        &self,
        collection: &Url,
        state: &mut State,
        removed: &mut Vec<ItemKey>,
        now: i64,
    ) -> Result<bool> {
        let Some(token) = state.token.clone() else {
            let Some(old) = &state.ctag else {
                return Ok(false);
            };
            if self.ctag(collection).await?.as_ref() != Some(old) {
                return Ok(false);
            }
            let mut fetch = Vec::new();
            state.retries(&mut fetch, now);
            state.set = Some(Set {
                snapshot: false,
                collection: false,
                fetch,
            });
            return Ok(true);
        };
        let Some(listing) = self.sync_collection(collection, &token, false).await? else {
            return Err(Error::CursorExpired(
                "the CalDAV server no longer lists changes".into(),
            ));
        };
        state.token = Some(sync_token(&listing.cursor.0)?);
        let mut fetch = Vec::new();
        for (k, listed) in listing.entries {
            match listed.entry {
                Entry::Gone => {
                    state.skipped.remove(&k);
                    removed.extend(state.forget(&k));
                }
                Entry::Present(etag) => fetch.push((listed.href, etag)),
            }
        }
        state.retries(&mut fetch, now);
        state.set = Some(Set {
            snapshot: false,
            collection: false,
            fetch,
        });
        Ok(true)
    }

    /// A server that may miss deletions lists every object on its first fill and then daily. A
    /// listing time ahead of the clock (the clock was ahead once) makes it due too.
    fn listing_due(&self, state: &State, now: i64) -> bool {
        self.quirks.may_miss_deletions
            && (now >= state.listed_at.saturating_add(LISTING_EVERY_MS) || now < state.listed_at)
    }

    /// [`Self::list_all`] where the listing is an extra on top of another read: an error that
    /// is not `Auth` or `Offline` keeps `state.set`, and the next try waits an hour (`Server`)
    /// or a day (refused, cut, empty, or `Rejected`: the same answer is likely again).
    async fn try_list_all(&self, collection: &Url, state: &mut State, now: i64) -> Result<bool> {
        let wait = match self.list_all(collection, state, now).await {
            Ok(true) => return Ok(true),
            Err(e @ (Error::Auth(_) | Error::Offline(_))) => return Err(e),
            Err(Error::Server { .. }) => LISTING_RETRY_MS,
            Ok(false) | Err(_) => LISTING_EVERY_MS,
        };
        state.listed_at = now.saturating_sub(LISTING_EVERY_MS).saturating_add(wait);
        Ok(false)
    }

    /// Lists every object of the calendar into `state.set`: a `Collection` set, so the engine
    /// removes the synced rows the server no longer lists (unless the set skips one). False,
    /// with `state.set` as it was, when the server refuses the listing, cuts it short, or names
    /// no object: a calendar is rarely empty, and a server that reads Depth 1 as Depth 0 would
    /// otherwise sweep every row.
    async fn list_all(&self, collection: &Url, state: &mut State, now: i64) -> Result<bool> {
        let Some(listing) = self.listing(collection).await? else {
            return Ok(false);
        };
        let fetch: Vec<(String, Option<String>)> = listing
            .entries
            .into_values()
            .filter_map(|listed| match listed.entry {
                Entry::Present(etag) => Some((listed.href, etag)),
                Entry::Gone => None,
            })
            .collect();
        if fetch.is_empty() {
            return Ok(false);
        }
        // What the server no longer lists goes with the sweep. The cursor forgets it, or a
        // new object at its href would remove the keys of the old one.
        let listed: HashSet<String> = fetch.iter().map(|(href, _)| key(href)).collect();
        state.objects.retain(|k, _| listed.contains(k));
        state.skipped.retain(|k, _| listed.contains(k));
        state.listed_at = now;
        state.collection = true;
        state.set = Some(Set {
            snapshot: true,
            collection: true,
            fetch,
        });
        Ok(true)
    }

    /// The window moved: the changes since the token, so a deletion outside the new window (a
    /// series that began before it) still lands. `None`: no token, or it expired; the snapshot
    /// then infers nothing outside the window.
    async fn moved(
        &self,
        collection: &Url,
        state: &mut State,
        removed: &mut Vec<ItemKey>,
        now: i64,
    ) -> Result<Option<Vec<(String, Option<String>)>>> {
        if state.token.is_none() {
            return Ok(None);
        }
        match self.delta(collection, state, removed, now).await {
            Ok(_) => Ok(state.set.take().map(|set| set.fetch)),
            Err(Error::CursorExpired(_)) => {
                state.token = None;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Lists a snapshot into `state.set`: the token first, then every object (no token, or a
    /// listing is due) or the objects that touch the window. `changed`: the delta just read
    /// with the token, whose objects are fetched too.
    async fn snapshot(
        &self,
        collection: &Url,
        state: &mut State,
        changed: Option<Vec<(String, Option<String>)>>,
        now: i64,
    ) -> Result<()> {
        if changed.is_none() {
            state.token = if self.knows_no_sync_collection(collection) {
                None
            } else {
                match self.sync_collection(collection, "", false).await? {
                    Some(listing) => Some(sync_token(&listing.cursor.0)?),
                    None => None,
                }
            };
        }
        // The ctag comes before the listing: a change during the listing gives a new ctag, so
        // the next round lists again (Evolution keeps the same order).
        state.ctag = match state.token {
            Some(_) => None,
            None => self.ctag(collection).await?,
        };
        let whole = state.token.is_none() || self.listing_due(state, now);
        if whole && self.try_list_all(collection, state, now).await? {
            // An object the delta changed and the listing no longer names is gone.
            return Ok(());
        }
        state.collection = false;
        let listing = self
            .query_range(collection, state.window.0, state.window.1)
            .await?;
        let extra: Vec<_> = changed
            .unwrap_or_default()
            .into_iter()
            .filter(|(href, _)| !listing.entries.contains_key(&key(href)))
            .collect();
        let fetch = listing
            .entries
            .into_values()
            .filter_map(|listed| match listed.entry {
                Entry::Present(etag) => Some((listed.href, etag)),
                Entry::Gone => None,
            })
            .chain(extra)
            .collect();
        state.set = Some(Set {
            snapshot: true,
            collection: false,
            fetch,
        });
        Ok(())
    }

    /// Fetches the next objects of `state.set` and gives them as a page.
    async fn page(
        &self,
        collection: &Url,
        mut state: State,
        mut removed: Vec<ItemKey>,
    ) -> Result<CalendarPage> {
        let set = state.set.take().unwrap_or(Set {
            snapshot: false,
            collection: false,
            fetch: Vec::new(),
        });
        let take = set.fetch.len().min(self.page_size);
        let batch: Vec<Fetch> = set.fetch[..take]
            .iter()
            .map(|(href, etag)| Fetch::listed(href.clone(), etag.clone()))
            .collect();
        let fetched = if batch.is_empty() {
            Default::default()
        } else {
            self.fetch_page(collection, &batch).await?
        };
        let mut page = CalendarPage {
            objects: Vec::new(),
            items: Vec::new(),
            removed: Vec::new(),
            cursor: CalendarCursor(String::new()),
            more: take < set.fetch.len(),
            coverage: match (set.snapshot, set.collection) {
                (true, true) => Coverage::Collection,
                (true, false) => Coverage::Window,
                (false, _) => Coverage::Delta,
            },
            skipped: 0,
        };
        for href in &fetched.removed {
            let k = href.key();
            state.skipped.remove(&k);
            removed.extend(state.forget(&k));
        }
        let now = jiff::Timestamp::now().as_millisecond();
        for href in &fetched.skipped {
            state.skip(href, now);
            page.skipped += 1;
        }
        for object in fetched.objects {
            match items(&object, &self.me()) {
                Some((info, items)) => {
                    state.skipped.remove(&object.href.key());
                    removed.extend(state.remember(&object.href, &info.uid, &items));
                    page.objects.push(info);
                    page.items.extend(items);
                }
                // A later edit can make it readable: ask for it again as for a skipped href.
                None => {
                    state.skip(&object.href, now);
                    page.skipped += 1;
                }
            }
        }
        page.removed = removed;
        if page.more {
            state.set = Some(Set {
                fetch: set.fetch[take..].to_vec(),
                ..set
            });
        }
        page.cursor = encode(&state)?;
        Ok(page)
    }
}

impl State {
    /// The keys of the object at `k` as this cursor knows it, and forgets it. An href that the
    /// cursor does not hold names `<uid>.ics`, unless another object holds that uid (RFC 4791
    /// 5.3.2.1: one uid per collection). A cursor lost to an expired token knows only the
    /// window's objects again; an object outside it that was saved under another file name
    /// then stays until a window snapshot holds it.
    fn forget(&mut self, k: &str) -> Vec<ItemKey> {
        let (uid, overrides) = match self.objects.remove(k) {
            Some(known) => (known.uid, known.overrides),
            None => match stem(k) {
                Some(uid) if !self.objects.values().any(|o| o.uid == uid) => (uid, Vec::new()),
                _ => return Vec::new(),
            },
        };
        keys(&uid, overrides)
    }

    /// Keeps what a later removal of `href` needs, and gives the keys the object no longer
    /// has: an override it dropped, or every key of the uid it had before. Only what the
    /// cursor holds counts here: a file name says nothing of an object never read.
    fn remember(&mut self, href: &Href, uid: &str, items: &[CalendarItem]) -> Vec<ItemKey> {
        let k = href.key();
        let overrides: Vec<String> = items
            .iter()
            .filter_map(|item| item.key.recurrence_id.clone())
            .collect();
        let gone = self
            .objects
            .remove(&k)
            .map(|known| keys(&known.uid, known.overrides))
            .unwrap_or_default()
            .into_iter()
            .filter(|old| !items.iter().any(|item| item.key == *old))
            .collect();
        if stem(&k).as_deref() != Some(uid) || !overrides.is_empty() {
            self.objects.insert(
                k,
                Known {
                    uid: uid.to_owned(),
                    overrides,
                },
            );
        }
        gone
    }

    /// Adds the skipped hrefs whose wait is over to `fetch`.
    fn retries(&self, fetch: &mut Vec<(String, Option<String>)>, now: i64) {
        for (k, retry) in &self.skipped {
            if retry.at <= now && !fetch.iter().any(|(href, _)| key(href) == *k) {
                fetch.push((retry.href.clone(), None));
            }
        }
    }

    fn skip(&mut self, href: &Href, now: i64) {
        let wait = if self.skipped.contains_key(&href.key()) {
            LATER_RETRY_MS
        } else {
            FIRST_RETRY_MS
        };
        self.skipped.insert(
            href.key(),
            Retry {
                href: href.as_str().to_owned(),
                at: now + wait,
            },
        );
    }
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn keys(uid: &str, overrides: Vec<String>) -> Vec<ItemKey> {
    std::iter::once(None)
        .chain(overrides.into_iter().map(Some))
        .map(|recurrence_id| ItemKey {
            uid: uid.to_owned(),
            recurrence_id,
        })
        .collect()
}

/// The uid an href names when it is `<uid>.ics`.
fn stem(k: &str) -> Option<String> {
    k.rsplit('/')
        .next()
        .and_then(|name| name.strip_suffix(".ics"))
        .filter(|uid| !uid.is_empty())
        .map(str::to_owned)
}

fn sync_token(cursor: &str) -> Result<String> {
    cursor
        .strip_prefix("sync:")
        .map(str::to_owned)
        .ok_or_else(crate::error::unreadable)
}

fn encode(state: &State) -> Result<CalendarCursor> {
    let json = serde_json::to_string(state).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(CalendarCursor(format!("{PREFIX}{json}")))
}

fn decode(cursor: &CalendarCursor) -> Result<State> {
    cursor
        .0
        .strip_prefix(PREFIX)
        .and_then(|json| serde_json::from_str(json).ok())
        .ok_or_else(|| {
            Error::CursorExpired("the calendar cursor is not one this version reads".into())
        })
}

/// The object's info and items: one uid per resource (RFC 4791 4.1). `None`: the text holds
/// no event this crate can read, or events of several uids. `me` names the account: its user
/// name and its address.
pub(crate) fn items(object: &Object, me: &[&str]) -> Option<(ObjectInfo, Vec<CalendarItem>)> {
    let floating = jiff::tz::TimeZone::system()
        .iana_name()
        .unwrap_or("UTC")
        .to_owned();
    let parsed = hyperbox_ical::parse(object.ics.as_bytes(), &floating).ok()?;
    let [parsed] = <[hyperbox_ical::Object; 1]>::try_from(parsed.objects).ok()?;
    let mut items = Vec::new();
    if let Some(master) = &parsed.master {
        let kind = match &master.recurrence {
            Some(rules) => ItemKind::Master {
                recurrence: Recurrence::Rule {
                    rrule: rules.rrule.clone(),
                    rdate: rules.rdate.clone(),
                    exdate: rules.exdate.clone(),
                },
            },
            None => ItemKind::Single,
        };
        items.push(CalendarItem {
            key: ItemKey {
                uid: parsed.uid.clone(),
                recurrence_id: None,
            },
            kind,
            instance: None,
            event: event(master, &object.etag, None, me),
        });
    }
    for exception in &parsed.overrides {
        let Some(rid) = &exception.recurrence_id else {
            continue;
        };
        items.push(CalendarItem {
            key: ItemKey {
                uid: parsed.uid.clone(),
                recurrence_id: Some(rid.clone()),
            },
            kind: ItemKind::Exception,
            instance: None,
            event: event(exception, &object.etag, Some(rid), me),
        });
    }
    if items.is_empty() {
        return None;
    }
    let info = ObjectInfo {
        uid: parsed.uid,
        revision: Some(object.etag.clone()).filter(|e| !e.is_empty()),
        handle: object.href.as_str().to_owned(),
        raw: Some(object.ics.clone()),
    };
    Some((info, items))
}

/// An event's values. The account organizes an event without an organizer (its own) and one
/// whose organizer is the account's user name or address (a create names the address). It is
/// a guest of another organizer's event that names it as an ATTENDEE: it can answer it. Any
/// other event is read only here.
fn event(e: &hyperbox_ical::Event, etag: &str, rid: Option<&str>, me: &[&str]) -> Event {
    let is_me = |email: &str| (me.iter()).any(|m| email.trim().eq_ignore_ascii_case(m.trim()));
    let organizer = e.organizer.as_ref();
    let is_organizer = |email: &str| organizer.is_some_and(|o| o.email.eq_ignore_ascii_case(email));
    let own =
        (e.attendees.iter()).find(|a| !is_organizer(&a.person.email) && is_me(&a.person.email));
    let role = match organizer {
        None => Role::Organizer,
        Some(o) if is_me(&o.email) => Role::Organizer,
        Some(_) if own.is_some() => Role::Guest,
        Some(_) => Role::Viewer,
    };
    let guest = role == Role::Guest;
    let guests = organizer
        .map(|o| Guest {
            email: o.email.clone(),
            name: o.name.clone(),
            status: GuestStatus::Organizer,
            is_self: false,
        })
        .into_iter()
        .chain(
            e.attendees
                .iter()
                .filter(|a| !is_organizer(&a.person.email))
                .map(|a| Guest {
                    email: a.person.email.clone(),
                    name: a.person.name.clone(),
                    status: status(a.status),
                    is_self: guest && is_me(&a.person.email),
                }),
        )
        .collect();
    let response = own.filter(|_| guest).map(|a| match status(a.status) {
        GuestStatus::Yes => Rsvp::Yes,
        GuestStatus::Maybe => Rsvp::Maybe,
        GuestStatus::No => Rsvp::No,
        GuestStatus::Unanswered | GuestStatus::Organizer => Rsvp::Unanswered,
    });
    Event {
        title: e.title.clone(),
        when: e.when.clone(),
        details: Details {
            occurrence: if rid.is_some() {
                Occurrence::Instance
            } else {
                Occurrence::Single
            },
            series_id: rid.map(|_| e.uid.clone()).unwrap_or_default(),
            original_start_ms: rid.and_then(original_start),
            own_guest_copy: guest,
            web_url: e.url.clone(),
            etag: etag.to_owned(),
            conference: e.conference().map(|url| ConferenceState {
                kind: ConferenceKind::Other,
                state: RoomState::Ready(url.to_owned()),
            }),
            location: e.location.clone(),
            notes: e.notes.clone(),
            role,
            response,
            cancelled: e.status == hyperbox_ical::Status::Cancelled,
            pending: false,
            guests,
        },
    }
}

fn status(partstat: hyperbox_ical::PartStat) -> GuestStatus {
    match partstat {
        hyperbox_ical::PartStat::Accepted => GuestStatus::Yes,
        hyperbox_ical::PartStat::Tentative => GuestStatus::Maybe,
        hyperbox_ical::PartStat::Declined => GuestStatus::No,
        hyperbox_ical::PartStat::NeedsAction | hyperbox_ical::PartStat::Delegated => {
            GuestStatus::Unanswered
        }
    }
}

/// A RECURRENCE-ID key (`YYYYMMDD` or `YYYYMMDDTHHMMSSZ`) in milliseconds, UTC midnight for a
/// date.
fn original_start(rid: &str) -> Option<i64> {
    let at = match rid.len() {
        8 => jiff::civil::Date::strptime("%Y%m%d", rid)
            .ok()?
            .at(0, 0, 0, 0),
        16 => jiff::civil::DateTime::strptime("%Y%m%dT%H%M%SZ", rid).ok()?,
        _ => return None,
    };
    Some(
        at.to_zoned(jiff::tz::TimeZone::UTC)
            .ok()?
            .timestamp()
            .as_millisecond(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERIES: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:s1\r\n\
DTSTART:20261102T090000Z\r\nDTEND:20261102T093000Z\r\nRRULE:FREQ=WEEKLY;COUNT=5\r\n\
EXDATE:20261116T090000Z\r\nSUMMARY:Standup\r\nORGANIZER;CN=Ana:mailto:ana@example.com\r\n\
ATTENDEE;PARTSTAT=ACCEPTED:mailto:ana@example.com\r\n\
ATTENDEE;PARTSTAT=TENTATIVE;CN=Bo:mailto:bo@example.com\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:s1\r\nRECURRENCE-ID:20261109T090000Z\r\nDTSTART:20261109T100000Z\r\n\
DTEND:20261109T103000Z\r\nSUMMARY:Standup (moved)\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    const ME: &str = "lina@example.com";

    fn object(href: &str, ics: &str) -> Object {
        Object {
            href: Href::new(href),
            etag: "\"1\"".into(),
            ics: ics.into(),
        }
    }

    fn key_of(uid: &str, rid: Option<&str>) -> ItemKey {
        ItemKey {
            uid: uid.into(),
            recurrence_id: rid.map(str::to_owned),
        }
    }

    #[test]
    fn a_series_is_a_master_and_its_overrides() {
        let (info, items) = items(&object("/cal/s1.ics", SERIES), &[ME]).unwrap();
        assert_eq!(info.uid, "s1");
        assert_eq!(info.handle, "/cal/s1.ics");
        assert_eq!(info.revision.as_deref(), Some("\"1\""));
        assert!(info.raw.is_some());
        assert_eq!(items.len(), 2);
        let master = &items[0];
        assert_eq!(master.key, key_of("s1", None));
        assert_eq!(master.instance, None);
        let ItemKind::Master {
            recurrence: Recurrence::Rule { rrule, exdate, .. },
        } = &master.kind
        else {
            panic!("{:?}", master.kind);
        };
        assert_eq!(rrule, &["FREQ=WEEKLY;COUNT=5"]);
        assert_eq!(exdate, &["20261116T090000Z"]);
        let guests = &master.event.details.guests;
        assert_eq!(guests.len(), 2, "{guests:?}");
        assert_eq!(guests[0].status, GuestStatus::Organizer);
        assert_eq!(guests[1].status, GuestStatus::Maybe);
        assert_eq!(master.event.details.role, Role::Viewer);
        // The organizer's own copy, and an event without an organizer, are the account's.
        let (_, own) = super::items(&object("/cal/s1.ics", SERIES), &["Ana@Example.com"]).unwrap();
        assert_eq!(own[0].event.details.role, Role::Organizer);
        let mine = SERIES.replace("ORGANIZER;CN=Ana:mailto:ana@example.com\r\n", "");
        let (_, mine) = super::items(&object("/cal/s1.ics", &mine), &[ME]).unwrap();
        assert_eq!(mine[0].event.details.role, Role::Organizer);
        let moved = &items[1];
        assert_eq!(moved.key, key_of("s1", Some("20261109T090000Z")));
        assert_eq!(moved.kind, ItemKind::Exception);
        assert_eq!(moved.event.title, "Standup (moved)");
        assert_eq!(moved.event.details.series_id, "s1");
        assert_eq!(moved.event.details.occurrence, Occurrence::Instance);
        assert_eq!(
            moved.event.details.original_start_ms,
            Some(1_794_214_800_000)
        );
    }

    /// A create names the account's address as ORGANIZER, and the account can sign in with
    /// another user name (Nextcloud, an alias): the event stays the account's own.
    #[test]
    fn an_event_organized_by_the_accounts_address_is_its_own() {
        let series = object("/cal/s1.ics", SERIES);
        let (_, own) = items(&series, &["ana", "ana@example.com"]).unwrap();
        assert_eq!(own[0].event.details.role, Role::Organizer);
        let (_, other) = items(&series, &["ana", "lina@example.com"]).unwrap();
        assert_eq!(other[0].event.details.role, Role::Viewer);
    }

    /// An event of another organizer that names the account as an ATTENDEE is an invitation:
    /// the account answers it with its own entry.
    #[test]
    fn an_invitation_to_the_account_can_be_answered() {
        let (_, items) = items(&object("/cal/s1.ics", SERIES), &["bo", "Bo@Example.com"]).unwrap();
        let details = &items[0].event.details;
        assert_eq!(details.role, Role::Guest);
        assert!(details.own_guest_copy);
        assert_eq!(details.response, Some(Rsvp::Maybe));
        let own: Vec<_> = (details.guests.iter()).filter(|g| g.is_self).collect();
        assert_eq!(own.len(), 1, "{:?}", details.guests);
        assert_eq!(own[0].email, "bo@example.com");
        // Another person's invitation stays read only, and so does an organizer's own line.
        let (_, other) = super::items(&object("/cal/s1.ics", SERIES), &[ME]).unwrap();
        assert_eq!(other[0].event.details.response, None);
        assert!(!other[0].event.details.own_guest_copy);
        assert!(other[0].event.details.guests.iter().all(|g| !g.is_self));
    }

    #[test]
    fn a_resource_with_two_uids_or_no_event_is_not_read() {
        let two = SERIES.replace("UID:s1\r\nRECURRENCE-ID", "UID:other\r\nRECURRENCE-ID");
        assert!(items(&object("/cal/s1.ics", &two), &[ME]).is_none());
        let todo = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:t\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
        assert!(items(&object("/cal/t.ics", todo), &[ME]).is_none());
        assert!(items(&object("/cal/x.ics", "<html>"), &[ME]).is_none());
    }

    #[test]
    fn a_removed_href_names_the_keys_the_cursor_knows_or_its_file_name() {
        let mut state = State::default();
        // `<uid>.ics` without overrides: nothing to keep.
        let (_, plain) = items(&object("/cal/a.ics", &SERIES.replace("s1", "a")), &[ME]).unwrap();
        let single: Vec<_> = plain.into_iter().take(1).collect();
        assert!(
            state
                .remember(&Href::new("/cal/a.ics"), "a", &single)
                .is_empty()
        );
        assert!(state.objects.is_empty());
        // Another file name, with an override: kept.
        let (_, series) = items(&object("/cal/Event%201.ics", SERIES), &[ME]).unwrap();
        assert!(
            state
                .remember(&Href::new("/cal/Event%201.ics"), "s1", &series)
                .is_empty()
        );
        assert_eq!(state.objects.len(), 1);
        assert_eq!(
            state.forget("/cal/Event 1.ics"),
            [key_of("s1", None), key_of("s1", Some("20261109T090000Z"))]
        );
        assert_eq!(state.forget("/cal/a.ics"), [key_of("a", None)]);
        // A file name whose uid another object holds removes nothing.
        state.remember(&Href::new("/cal/x.ics"), "b", &single);
        assert!(state.forget("/cal/b.ics").is_empty());
        assert!(state.forget("/cal/.ics").is_empty());
    }

    #[test]
    fn an_object_that_drops_an_override_or_changes_its_uid_removes_the_old_keys() {
        let mut state = State::default();
        let href = Href::new("/cal/s1.ics");
        let (_, series) = items(&object("/cal/s1.ics", SERIES), &[ME]).unwrap();
        state.remember(&href, "s1", &series);
        let mut renamed = series[..1].to_vec();
        renamed[0].key.uid = "s2".into();
        assert_eq!(
            state.remember(&href, "s2", &renamed),
            [key_of("s1", None), key_of("s1", Some("20261109T090000Z"))]
        );
        assert_eq!(state.objects["/cal/s1.ics"].uid, "s2");
        state.remember(&href, "s1", &series);
        assert_eq!(
            state.remember(&href, "s1", &series[..1]),
            [key_of("s1", Some("20261109T090000Z"))]
        );
        assert!(state.objects.is_empty());
        // A file name alone never removes: the object may be new.
        assert!(state.remember(&href, "s2", &renamed).is_empty());
    }

    #[test]
    fn a_cursor_reads_back_and_another_version_is_expired() {
        let state = State {
            window: (1, 2),
            token: Some("https://example.com/ns/sync/4".into()),
            set: Some(Set {
                snapshot: true,
                collection: false,
                fetch: vec![("/cal/a.ics".into(), Some("\"1\"".into()))],
            }),
            ..State::default()
        };
        assert_eq!(decode(&encode(&state).unwrap()).unwrap(), state);
        let listed = State {
            ctag: Some("ctag-7".into()),
            collection: true,
            listed_at: 1_794_000_000_000,
            set: Some(Set {
                snapshot: true,
                collection: true,
                fetch: Vec::new(),
            }),
            ..State::default()
        };
        assert_eq!(decode(&encode(&listed).unwrap()).unwrap(), listed);
        // A cursor of the build before the listings reads as one that never listed.
        let old = r#"caldav1:{"window":[1,2],"ctag":"c","set":{"snapshot":true,"fetch":[]}}"#;
        let old = decode(&CalendarCursor(old.into())).unwrap();
        assert!(!old.collection && old.listed_at == 0 && !old.set.unwrap().collection);
        for old in ["sync:https://x/1", "caldav1:{", "caldav2:{}", ""] {
            assert!(matches!(
                decode(&CalendarCursor(old.into())),
                Err(Error::CursorExpired(_))
            ));
        }
    }

    #[test]
    fn hostile_objects_and_cursors_never_panic() {
        for body in crate::xml::tests::broken(SERIES, 5_000) {
            let ics = String::from_utf8_lossy(&body).into_owned();
            let _ = items(&object("/cal/s1.ics", &ics), &[ME]);
        }
        let cursor = encode(&State {
            window: (1, 2),
            collection: true,
            listed_at: 1_794_000_000_000,
            objects: BTreeMap::from([(
                "/cal/x.ics".into(),
                Known {
                    uid: "s1".into(),
                    overrides: vec!["20261109T090000Z".into()],
                },
            )]),
            ..State::default()
        })
        .unwrap();
        for body in crate::xml::tests::broken(&cursor.0, 5_000) {
            let _ = decode(&CalendarCursor(String::from_utf8_lossy(&body).into_owned()));
        }
        for rid in ["", "2026", "20261309", "20261109T250000Z", "2026110９"] {
            let _ = original_start(rid);
        }
    }
}
