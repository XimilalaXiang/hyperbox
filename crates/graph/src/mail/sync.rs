//! The read sync: `messages/delta` per folder (Microsoft: "delta query is a per-folder
//! operation"), headers only, immutable ids.
//!
//! The cursor holds every folder's link and is saved with each page:
//!
//! - A round gives each folder's changes since its delta link. A folder with no link yet (the
//!   first sync, a new folder) starts with all its mail, newest first. At the start of a round
//!   the folder list is read again: a new folder joins, a gone folder leaves the cursor. A
//!   folder deleted during a round (a 404 on its delta page, and Graph's `ErrorItemNotFound`
//!   for the folder itself) leaves the cursor at once, and the call ends with no changes. A
//!   404 on the page of a folder that is still there is a fault: the page comes again.
//! - One call gives one page of one folder, at most `limit` messages; the folders take turns,
//!   the Inbox first, so a first sync shows new mail in every folder early. `more` is true
//!   until every folder of the round has its delta link.
//! - A cut-off sync starts again from the saved page link: no page is lost or given twice.
//! - An expired link (`syncStateNotFound`, 410) is `CursorExpired`: the engine syncs from the
//!   start and sweeps. A cursor this crate did not make, or with a link off its folder's
//!   delta, is the same.
//! - `@removed` means "deleted *or moved out of this folder*" (Microsoft). The sync asks Graph
//!   for that message: a 404 `ErrorItemNotFound` is `Deleted`, a message in another folder is
//!   `Folders`, and any other answer is an error (the page comes again). A removal
//!   is never a blind delete: a move that one folder's page gives before the other's would
//!   otherwise lose the message.
//! - A later round gives a changed message "with at least the updated properties" (Microsoft),
//!   so an entry can hold the read mark alone. The sync then reads the whole message: a summary
//!   made from the entry would empty the stored sender, subject and date.
//! - With a sync window (`GraphMail::with_window`), a folder's first request asks
//!   only for mail received on or after the window edge (`$filter=receivedDateTime ge …`, the
//!   one filter Microsoft documents for message delta), and its delta link keeps that filter.
//!   The cursor keeps the window's days: a cursor made with other days (or none) is
//!   `CursorExpired`, so the engine syncs the new window from the start and sweeps only inside
//!   it. Older mail comes from `older`: `GET /me/messages` before the edge, newest first, in
//!   the listed folders only.
//! - The first request of a folder asks for `internetMessageHeaders` (the automated-mail rule
//!   needs them), which Microsoft does not say delta supports. A 400 to it that is not an
//!   expiry asks once more without the field, and the cursor keeps "without" for every folder,
//!   also after a restart: list mail is then not marked automated, but mail syncs. A full sync
//!   from a new cursor tries the field again.

use std::collections::{HashMap, HashSet};

use hyperbox_core::contract;
use hyperbox_core::contract::source::{Change, Changes, SyncCursor};
use hyperbox_net::Lane;
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::GraphMail;
use super::message::{self, Message};
use crate::api::{self, Request};
use crate::error::{self, Asked, Result};

/// Messages per delta page. Headers only, about 2 KB each. ASSUMPTION: Graph documents no
/// highest `odata.maxpagesize` for `messages/delta`; it sends 10 when asked for none.
const PAGE_SIZE: u32 = 100;
const CURSOR_TAG: &str = "graph-mail1";
const OLDER_TAG: &str = "graph-older1";
const FOLDER_PAGE_TAG: &str = "graph-folder1";
const DAY: i64 = 86_400;

/// The cursor as JSON in [`SyncCursor`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    tag: String,
    folders: Vec<FolderState>,
    /// The index of the folder whose turn is next.
    turn: usize,
    /// Graph refused `internetMessageHeaders` on a delta: no folder asks for it again.
    #[serde(default)]
    no_headers: bool,
    /// The sync window in days the cursor was made with; `None`: all mail.
    #[serde(default)]
    days: Option<u32>,
}

/// The cursor of `older` as JSON: the window edge in Unix seconds, and Graph's next link.
#[derive(Debug, Serialize, Deserialize)]
struct OlderState {
    tag: String,
    before: i64,
    next: Option<String>,
}

/// The cursor of `folder_page` as JSON: the caller's folder key, the resolved Graph folder id,
/// and Graph's next link.
#[derive(Debug, Serialize, Deserialize)]
struct FolderPageState {
    tag: String,
    folder: String,
    target: String,
    next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FolderState {
    id: String,
    inbox: bool,
    /// The page to read next, or the delta link of the last round. `None`: start.
    link: Option<String>,
    /// The folder still has pages in this round.
    pending: bool,
    /// The folder finished a round: what comes now is a change.
    synced: bool,
    /// The newest received time seen in the folder: a later message in a delta of the Inbox
    /// is new mail (`RemoteSummary::arrived`).
    newest: Option<i64>,
}

impl State {
    fn read(cursor: &SyncCursor) -> Result<Self> {
        let state: State = serde_json::from_str(&cursor.0).map_err(|_| expired())?;
        let links_ok = state
            .folders
            .iter()
            .all(|f| f.link.as_deref().is_none_or(|l| f.page(l).is_some()));
        if state.tag != CURSOR_TAG || !links_ok {
            return Err(expired());
        }
        Ok(state)
    }

    fn cursor(&self) -> SyncCursor {
        SyncCursor(serde_json::to_string(self).expect("the cursor is plain JSON"))
    }

    /// The pending folder whose turn it is.
    fn next(&self) -> Option<usize> {
        let n = self.folders.len();
        (0..n)
            .map(|k| (self.turn + k) % n)
            .find(|&i| self.folders[i].pending)
    }
}

impl FolderState {
    /// `link` when it is a delta page of this folder.
    fn page(&self, link: &str) -> Option<Url> {
        api::mail_delta_link(link)
            .filter(|(_, folder)| *folder == self.id)
            .map(|(url, _)| url)
    }
}

fn expired() -> error::Error {
    contract::Error::CursorExpired("this mail cursor cannot be used: sync from the start".into())
}

/// What Graph said last of one id in a page.
enum Said {
    Live(Box<Message>),
    Removed,
}

impl GraphMail {
    pub(crate) async fn changes(
        &self,
        since: Option<&SyncCursor>,
        limit: usize,
    ) -> Result<Changes> {
        let mut state = match since {
            Some(cursor) => State::read(cursor)?,
            None => State {
                days: self.window,
                ..State::default()
            },
        };
        // A window of other days needs a full sync of the new window.
        if state.days != self.window {
            return Err(expired());
        }
        if state.next().is_none() {
            self.start_round(&mut state).await?;
        }
        let Some(i) = state.next() else {
            return Ok(Changes {
                changes: Vec::new(),
                cursor: state.cursor(),
                more: false,
            });
        };
        let mut page_size = PAGE_SIZE
            .min(u32::try_from(limit).unwrap_or(u32::MAX))
            .max(1);
        let folder = &state.folders[i];
        let url = match &folder.link {
            Some(link) => folder.page(link).ok_or_else(expired)?,
            None => self.first_link(&folder.id, !state.no_headers),
        };
        let (url, body) = self.page(&mut state, i, url, &mut page_size).await;
        let folder = &state.folders[i];
        let body = match body {
            // The folder was deleted after the round listed it: it leaves the cursor, and the
            // engine's next folder refresh removes it from the store. The next round lists
            // the folders again. A 404 on a folder that is still there (a fault of Graph)
            // keeps its link: the page comes again.
            Err(contract::Error::NotFound(_)) if self.folder_gone(&folder.id).await? => {
                state.folders.remove(i);
                state.turn = i;
                return Ok(Changes {
                    changes: Vec::new(),
                    more: state.next().is_some(),
                    cursor: state.cursor(),
                });
            }
            body => body?,
        };
        let link = link(folder, &body)?;
        if matches!(&link, Link::Next(next) if *next == url) {
            return Err(error::link_loop());
        }
        let said = said(&body)?;

        let headers = !state.no_headers;
        let folder = &mut state.folders[i];
        let mut changes = Vec::new();
        let mut removed = Vec::new();
        for (id, what) in said {
            match what {
                Said::Live(message) => {
                    let message = if message.is_whole() {
                        *message
                    } else if let Some(message) = self.whole(&id, headers).await? {
                        message
                    } else {
                        changes.push(Change::Deleted { remote_id: id });
                        continue;
                    };
                    let received = message.received();
                    let arrived = folder.synced
                        && folder.inbox
                        && received.is_some_and(|r| folder.newest.is_none_or(|n| r > n));
                    folder.newest = folder.newest.max(received);
                    changes.push(Change::Summary(message.summary(arrived)));
                }
                Said::Removed => removed.push(id),
            }
        }
        for id in removed {
            changes.push(self.removal(&id).await?);
        }
        match link {
            Link::Next(next) => folder.link = Some(next.to_string()),
            Link::Delta(delta) => {
                folder.link = Some(delta.to_string());
                folder.pending = false;
                folder.synced = true;
            }
        }
        state.turn = i + 1;
        Ok(Changes {
            changes,
            more: state.next().is_some(),
            cursor: state.cursor(),
        })
    }

    /// The page at `url` of folder `i`, and the URL it came from. On the folder's first
    /// request a 400 that is not an expiry asks again without the header list, and `state`
    /// keeps that.
    async fn page(
        &self,
        state: &mut State,
        i: usize,
        url: Url,
        page_size: &mut u32,
    ) -> (Url, Result<Value>) {
        if state.folders[i].link.is_some() || state.no_headers {
            let body = self.api.delta_body(&url, page_size).await;
            return (url, body);
        }
        let answer = match self.api.delta_page(&url, page_size).await {
            Ok(Ok(body)) => return (url, Ok(body)),
            Ok(Err(answer)) => answer,
            Err(err) => return (url, Err(err)),
        };
        let err = self.api.failure(&answer, Asked::Delta).await;
        let refused = answer.status == reqwest::StatusCode::BAD_REQUEST
            && matches!(err, contract::Error::Rejected(_));
        if !refused {
            return (url, Err(err));
        }
        log::warn!(
            "Microsoft Graph refused the header list on a mail delta: \
             mail syncs without it, and list mail is not marked automated"
        );
        state.no_headers = true;
        let url = self.first_link(&state.folders[i].id, false);
        let body = self.api.delta_body(&url, page_size).await;
        (url, body)
    }

    /// A new round: the folder list again, every folder pending, the Inbox first.
    async fn start_round(&self, state: &mut State) -> Result<()> {
        let listed = self.list_folders().await?;
        let mut old: HashMap<String, FolderState> =
            state.folders.drain(..).map(|f| (f.id.clone(), f)).collect();
        state.tag = CURSOR_TAG.into();
        state.turn = 0;
        state.folders = listed
            .into_iter()
            .map(|f| {
                let inbox = f.role == Some(contract::model::FolderRole::Inbox);
                let mut folder = old.remove(&f.remote_id).unwrap_or(FolderState {
                    id: f.remote_id,
                    inbox,
                    link: None,
                    pending: true,
                    synced: false,
                    newest: None,
                });
                folder.inbox = inbox;
                folder.pending = true;
                folder
            })
            .collect();
        Ok(())
    }

    /// The first request of a folder's first round: all its mail in the window, newest first;
    /// with `headers`, also the header list.
    fn first_link(&self, folder: &str, headers: bool) -> Url {
        let mut url = self
            .api
            .url(&["me", "mailFolders", folder, "messages", "delta"]);
        url.query_pairs_mut()
            .append_pair("$select", &select(headers))
            .append_pair("$orderby", "receivedDateTime desc");
        if let Some(days) = self.window {
            let edge = format!("receivedDateTime ge {}", timestamp(window_edge(days)));
            url.query_pairs_mut().append_pair("$filter", &edge);
        }
        url
    }

    /// One page of the mail received before the window edge, newest first, at most `limit`
    /// (`MailSource::older`). Messages in a folder the sync does not list (the hidden folder of
    /// outgoing drafts) are left out. Without a window there is no older mail.
    pub(crate) async fn older_page(
        &self,
        from: Option<&SyncCursor>,
        limit: usize,
    ) -> Result<Changes> {
        let Some(days) = self.window else {
            return Ok(Changes {
                changes: Vec::new(),
                cursor: from.cloned().unwrap_or(SyncCursor(String::new())),
                more: false,
            });
        };
        let first = |before: i64| {
            let mut url = self.api.url(&["me", "messages"]);
            let top = limit.clamp(1, PAGE_SIZE as usize).to_string();
            url.query_pairs_mut()
                .append_pair(
                    "$select",
                    &format!("{},{}", message::SELECT, message::HEADERS),
                )
                .append_pair(
                    "$filter",
                    &format!("receivedDateTime lt {}", timestamp(before)),
                )
                .append_pair("$orderby", "receivedDateTime desc")
                .append_pair("$top", &top);
            url
        };
        let (before, url) = match from {
            None => {
                let before = window_edge(days);
                (before, first(before))
            }
            Some(cursor) => {
                let state: OlderState = serde_json::from_str(&cursor.0).map_err(|_| expired())?;
                if state.tag != OLDER_TAG {
                    return Err(expired());
                }
                let url = match &state.next {
                    Some(link) => api::graph_link(link)
                        .filter(|url| url.path().eq_ignore_ascii_case("/v1.0/me/messages"))
                        .ok_or_else(expired)?,
                    None => first(state.before),
                };
                (state.before, url)
            }
        };
        let body = self.api.json(&Request::get(url, Asked::Read)).await?;
        let listed: HashSet<String> = self
            .list_folders()
            .await?
            .into_iter()
            .map(|f| f.remote_id)
            .collect();
        let mut changes = Vec::new();
        for (_, what) in said(&body)? {
            if let Said::Live(message) = what
                && message
                    .parent_folder_id
                    .as_ref()
                    .is_some_and(|f| listed.contains(f))
            {
                changes.push(Change::Summary(message.summary(false)));
            }
        }
        let next = match body.get("@odata.nextLink") {
            Some(link) => Some(link.as_str().ok_or_else(error::unreadable)?.to_owned()),
            None => None,
        };
        let more = next.is_some();
        let state = OlderState {
            tag: OLDER_TAG.into(),
            before,
            next,
        };
        Ok(Changes {
            changes,
            cursor: SyncCursor(serde_json::to_string(&state).expect("the cursor is plain JSON")),
            more,
        })
    }

    /// One read-only page of `folder`, newest first, at most `limit` (`MailSource::folder_page`).
    /// Runs in `Lane::Now` because the open folder waits on it. Never advances the account delta
    /// cursor.
    pub(crate) async fn read_folder_page(
        &self,
        folder: &str,
        from: Option<&SyncCursor>,
        limit: usize,
    ) -> Result<Changes> {
        let (target, url, is_first) = match from {
            None => {
                let target = self.resolve_folder(folder).await?;
                let url = self.folder_messages_link(&target, limit, true);
                (target, url, true)
            }
            Some(cursor) => {
                let state: FolderPageState =
                    serde_json::from_str(&cursor.0).map_err(|_| expired())?;
                if state.tag != FOLDER_PAGE_TAG || state.folder != folder {
                    return Err(expired());
                }
                let Some(link) = state.next.as_deref() else {
                    return Err(expired());
                };
                let (url, link_folder) = api::mail_messages_link(link).ok_or_else(expired)?;
                if link_folder != state.target {
                    return Err(expired());
                }
                (state.target, url, false)
            }
        };
        let (url, body) = self
            .fetch_folder_page(&target, limit, url, is_first)
            .await?;
        let next = folder_next_link(&target, &url, &body)?;
        let items = body
            .get("value")
            .and_then(Value::as_array)
            .ok_or_else(error::unreadable)?;
        let mut messages: Vec<Message> = Vec::with_capacity(items.len());
        let mut seen = HashSet::new();
        for item in items {
            let mut message = Message::deserialize(item).map_err(|_| error::unreadable())?;
            if message.parent_folder_id.is_none() {
                message.parent_folder_id = Some(target.clone());
            }
            if !seen.insert(message.id.clone()) {
                messages.retain(|m| m.id != message.id);
            }
            messages.push(message);
        }
        let changes = messages
            .into_iter()
            .map(|m| Change::Summary(m.summary(false)))
            .collect();
        let more = next.is_some();
        let state = FolderPageState {
            tag: FOLDER_PAGE_TAG.into(),
            folder: folder.to_owned(),
            target,
            next,
        };
        Ok(Changes {
            changes,
            cursor: SyncCursor(serde_json::to_string(&state).expect("the cursor is plain JSON")),
            more,
        })
    }

    fn folder_messages_link(&self, target: &str, limit: usize, headers: bool) -> Url {
        let mut url = self.api.url(&["me", "mailFolders", target, "messages"]);
        let select = if headers {
            format!("{},{}", message::SELECT, message::HEADERS)
        } else {
            message::SELECT.to_owned()
        };
        let top = limit.clamp(1, PAGE_SIZE as usize).to_string();
        url.query_pairs_mut()
            .append_pair("$select", &select)
            .append_pair("$orderby", "receivedDateTime desc")
            .append_pair("$top", &top);
        url
    }

    /// Reads one folder page. On the first page, a 400 refusal asks once more without
    /// `internetMessageHeaders`, matching `sync`.
    async fn fetch_folder_page(
        &self,
        target: &str,
        limit: usize,
        url: Url,
        is_first: bool,
    ) -> Result<(Url, Value)> {
        let send = |url: Url| async move {
            let request = Request {
                lane: Lane::Now,
                ..Request::get(url, Asked::Read)
            };
            self.api.send(&request).await
        };
        let answer = send(url.clone()).await?;
        if answer.is_success() {
            let body = serde_json::from_slice(&answer.body).map_err(|_| error::unreadable())?;
            return Ok((url, body));
        }
        if is_first && answer.status == StatusCode::BAD_REQUEST {
            let err = self.api.failure(&answer, Asked::Read).await;
            if matches!(err, contract::Error::Rejected(_)) {
                log::warn!(
                    "Microsoft Graph refused the header list on a folder page: \
                     loading without it"
                );
                let retry_url = self.folder_messages_link(target, limit, false);
                let retry = send(retry_url.clone()).await?;
                if retry.is_success() {
                    let body =
                        serde_json::from_slice(&retry.body).map_err(|_| error::unreadable())?;
                    return Ok((retry_url, body));
                }
                return Err(self.folder_page_error(&retry).await);
            }
            return Err(err);
        }
        Err(self.folder_page_error(&answer).await)
    }

    async fn folder_page_error(&self, answer: &hyperbox_net::Answer) -> error::Error {
        if answer.status == StatusCode::NOT_FOUND
            && !error::is_item_not_found(answer.status, &answer.body)
        {
            return error::folder_page_missing();
        }
        self.api.failure(answer, Asked::Read).await
    }

    /// Confirms the current state of cached messages missing from the newest folder page
    /// (`MailSource::recheck_members`). Stops at the first error.
    pub(crate) async fn recheck(&self, ids: &[String]) -> Result<Vec<Change>> {
        let mut changes = Vec::new();
        for id in ids {
            let mut url = self.api.url(&["me", "messages", id]);
            url.query_pairs_mut()
                .append_pair("$select", "id,parentFolderId,isRead,isDraft,flag");
            let request = Request {
                lane: Lane::Now,
                ..Request::get(url, Asked::Read)
            };
            let answer = self.api.send(&request).await?;
            if error::is_item_not_found(answer.status, &answer.body) {
                changes.push(Change::Deleted {
                    remote_id: id.clone(),
                });
                continue;
            }
            if answer.status == StatusCode::NOT_FOUND {
                return Err(error::message_missing());
            }
            if !answer.is_success() {
                return Err(self.api.failure(&answer, Asked::Read).await);
            }
            let message: Message =
                serde_json::from_slice(&answer.body).map_err(|_| error::unreadable())?;
            let folder = message
                .parent_folder_id
                .as_deref()
                .ok_or_else(error::unreadable)?
                .to_owned();
            changes.push(Change::Flags {
                remote_id: id.clone(),
                flags: message.flags(),
            });
            changes.push(Change::Folders {
                remote_id: id.clone(),
                folders: vec![folder],
            });
        }
        Ok(changes)
    }

    /// Graph has the folder `id` no more: a 404 `ErrorItemNotFound` on the folder itself.
    async fn folder_gone(&self, id: &str) -> Result<bool> {
        let mut url = self.api.url(&["me", "mailFolders", id]);
        url.query_pairs_mut().append_pair("$select", "id");
        let answer = self.api.send(&Request::get(url, Asked::Item)).await?;
        if error::is_item_not_found(answer.status, &answer.body) {
            return Ok(true);
        }
        if !answer.is_success() {
            return Err(self.api.failure(&answer, Asked::Item).await);
        }
        Err(error::folder_page_missing())
    }

    /// The whole message `id`; `None` when Graph has it no more.
    async fn whole(&self, id: &str, headers: bool) -> Result<Option<Message>> {
        let mut url = self.api.url(&["me", "messages", id]);
        url.query_pairs_mut()
            .append_pair("$select", &select(headers));
        let answer = self.api.send(&Request::get(url, Asked::Item)).await?;
        if error::is_item_not_found(answer.status, &answer.body) {
            return Ok(None);
        }
        if !answer.is_success() {
            return Err(self.api.failure(&answer, Asked::Item).await);
        }
        let message: Message =
            serde_json::from_slice(&answer.body).map_err(|_| error::unreadable())?;
        if message.parent_folder_id.is_none() {
            return Err(error::unreadable());
        }
        Ok(Some(message))
    }

    /// What became of a message that left a folder: `Deleted` when Graph has it no more, else
    /// the folder it is in now.
    async fn removal(&self, id: &str) -> Result<Change> {
        let mut url = self.api.url(&["me", "messages", id]);
        url.query_pairs_mut()
            .append_pair("$select", "id,parentFolderId");
        let request = Request::get(url, Asked::Item);
        let answer = self.api.send(&request).await?;
        // Only Graph's "no such item" is a delete: another 404 (a mailbox off REST, a wrong
        // path) gives the page again, so a moved message is never deleted.
        if error::is_item_not_found(answer.status, &answer.body) {
            return Ok(Change::Deleted {
                remote_id: id.into(),
            });
        }
        if !answer.is_success() {
            return Err(self.api.failure(&answer, Asked::Item).await);
        }
        let body: Value = serde_json::from_slice(&answer.body).map_err(|_| error::unreadable())?;
        let folder = body.get("parentFolderId").and_then(Value::as_str);
        Ok(Change::Folders {
            remote_id: id.into(),
            folders: vec![folder.ok_or_else(error::unreadable)?.to_owned()],
        })
    }
}

/// The fields asked of a message; with `headers`, also the header list.
fn select(headers: bool) -> String {
    if headers {
        format!("{},{}", message::SELECT, message::HEADERS)
    } else {
        message::SELECT.to_owned()
    }
}

/// The window edge of `days`, in Unix seconds.
fn window_edge(days: u32) -> i64 {
    (jiff::Timestamp::now().as_second() - i64::from(days) * DAY).max(0)
}

/// Unix seconds as Graph's UTC date and time (`2026-11-20T08:00:00Z`).
fn timestamp(seconds: i64) -> String {
    jiff::Timestamp::from_second(seconds)
        .map(|t| t.to_string())
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

/// Where a folder's round goes after a page.
enum Link {
    /// More pages in this round.
    Next(Url),
    /// The round is done: the first link of the next one.
    Delta(Url),
}

/// The page's next link or its delta link: exactly one, on the delta of the folder read.
fn link(folder: &FolderState, body: &Value) -> Result<Link> {
    let get = |key: &str| body.get(key).and_then(Value::as_str);
    let checked = |link: &str| folder.page(link).ok_or_else(error::foreign_link);
    match (get("@odata.nextLink"), get("@odata.deltaLink")) {
        (Some(next), None) => Ok(Link::Next(checked(next)?)),
        (None, Some(delta)) => Ok(Link::Delta(checked(delta)?)),
        _ => Err(error::unreadable()),
    }
}

/// The optional next link of a folder page: on the same folder's `messages` list and not a loop.
fn folder_next_link(target: &str, current: &Url, body: &Value) -> Result<Option<String>> {
    let Some(raw) = body.get("@odata.nextLink") else {
        return Ok(None);
    };
    let link = raw.as_str().ok_or_else(error::unreadable)?;
    let (next_url, link_folder) = api::mail_messages_link(link).ok_or_else(error::foreign_link)?;
    if link_folder != target {
        return Err(error::foreign_link());
    }
    if next_url == *current {
        return Err(error::link_loop());
    }
    Ok(Some(next_url.to_string()))
}

/// The last thing the page said of each id, in page order.
fn said(body: &Value) -> Result<Vec<(String, Said)>> {
    let items = body.get("value").and_then(Value::as_array);
    let mut said: Vec<(String, Said)> = Vec::new();
    let mut ids = HashSet::new();
    for item in items.ok_or_else(error::unreadable)? {
        let entry = if item.get("@removed").is_some() {
            let id = item.get("id").and_then(Value::as_str);
            (id.ok_or_else(error::unreadable)?.to_owned(), Said::Removed)
        } else {
            let message = Message::deserialize(item).map_err(|_| error::unreadable())?;
            (message.id.clone(), Said::Live(Box::new(message)))
        };
        if !ids.insert(entry.0.clone()) {
            said.retain(|(id, _)| *id != entry.0);
        }
        said.push(entry);
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_with_a_link_off_a_mail_delta_is_expired() {
        let state = State {
            tag: CURSOR_TAG.into(),
            folders: vec![FolderState {
                id: "f".into(),
                inbox: true,
                link: Some(
                    "https://graph.microsoft.com/v1.0/me/mailFolders/f/messages/delta?$deltatoken=x"
                        .into(),
                ),
                pending: false,
                synced: true,
                newest: None,
            }],
            turn: 0,
            no_headers: false,
            days: None,
        };
        assert_eq!(State::read(&state.cursor()).unwrap(), state);
        let mut moved = state.clone();
        moved.folders[0].link =
            Some("https://example.com/v1.0/me/mailFolders/f/messages/delta".into());
        let mut other = state.clone();
        other.tag = "graph1".into();
        let mut another_folder = state.clone();
        another_folder.folders[0].link = Some(
            "https://graph.microsoft.com/v1.0/me/mailfolders('g')/messages/delta?$deltatoken=x"
                .into(),
        );
        for bad in [
            moved.cursor(),
            another_folder.cursor(),
            other.cursor(),
            SyncCursor("123456".into()),
            SyncCursor("{}".into()),
        ] {
            assert!(
                matches!(State::read(&bad), Err(contract::Error::CursorExpired(_))),
                "{bad:?}"
            );
        }
    }

    /// Fuzz-style: random bytes and mangled Graph pages never panic; they are an error or a
    /// page.
    #[test]
    fn untrusted_pages_never_panic() {
        let good = serde_json::json!({
            "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/mailFolders/f/messages/delta?$skiptoken=a",
            "value": [
                { "id": "m1", "subject": "Hi", "from": { "emailAddress": { "name": "A", "address": "a@example.com" } },
                  "toRecipients": [ { "emailAddress": { "address": "b@example.com" } } ],
                  "receivedDateTime": "2026-11-20T09:00:00Z", "isRead": true, "flag": { "flagStatus": "flagged" },
                  "internetMessageHeaders": [ { "name": "List-Id", "value": "<l.example.com>" }, { "name": "References", "value": "<r@example.com>" } ] },
                { "id": "m2", "@removed": { "reason": "deleted" } }
            ]
        })
        .to_string()
        .into_bytes();
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let folder = FolderState {
            id: "f".into(),
            inbox: true,
            link: None,
            pending: true,
            synced: false,
            newest: None,
        };
        let noise = b"{}[]\",:0nul\\\x00\xff\xc3 trueidvalue@removed";
        for round in 0..20_000 {
            let mut bytes = good.clone();
            for _ in 0..(random() % 8 + 1) {
                let at = (random() as usize) % bytes.len();
                match random() % 3 {
                    0 => bytes[at] = noise[(random() as usize) % noise.len()],
                    1 => {
                        bytes.remove(at);
                    }
                    _ => bytes.insert(at, noise[(random() as usize) % noise.len()]),
                }
            }
            if round % 7 == 0 {
                bytes.truncate((random() as usize) % bytes.len());
            }
            let Ok(body) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let _ = link(&folder, &body);
            if let Ok(said) = said(&body) {
                for (_, what) in said {
                    if let Said::Live(message) = what {
                        let summary = message.summary(true);
                        let headers = String::from_utf8(summary.headers).unwrap();
                        assert!(
                            headers.ends_with("\r\n\r\n") || headers == "\r\n",
                            "{headers:?}"
                        );
                        assert_eq!(
                            headers.matches("\r\n\r\n").count(),
                            usize::from(headers != "\r\n")
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn folder_next_link_rejects_foreign_wrong_folder_and_loop_links() {
        let current =
            Url::parse("https://graph.microsoft.com/v1.0/me/mailFolders/f/messages?$skip=0")
                .unwrap();
        let next = "https://graph.microsoft.com/v1.0/me/mailFolders/f/messages?$skip=2";
        assert_eq!(
            folder_next_link(
                "f",
                &current,
                &serde_json::json!({ "@odata.nextLink": next })
            )
            .unwrap()
            .as_deref(),
            Some(next)
        );
        assert_eq!(
            folder_next_link("f", &current, &serde_json::json!({ "value": [] })).unwrap(),
            None
        );
        for bad in [
            serde_json::json!({ "@odata.nextLink": 42 }),
            serde_json::json!({ "@odata.nextLink": "https://evil.example.com/v1.0/me/mailFolders/f/messages?$skip=2" }),
            serde_json::json!({ "@odata.nextLink": "https://graph.microsoft.com/v1.0/me/mailFolders/other/messages?$skip=2" }),
            serde_json::json!({ "@odata.nextLink": current.as_str() }),
        ] {
            assert!(
                matches!(
                    folder_next_link("f", &current, &bad),
                    Err(contract::Error::Server { .. })
                ),
                "{bad}"
            );
        }
    }
}
