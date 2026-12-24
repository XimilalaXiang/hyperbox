//! `ThreadListModel`: a mailbox (a View) or a search from the store, as a Qt list model
//! for `ListPane`. Its counts come from the store's count call (contract v9), not from the rows.
//! Pages load off the GUI thread (`fetchMore`) on the app's own read connection (docs/adr/0008).
//! When the engine reports changed Threads, the loaded rows reload (at most a few times a second
//! during a sync) and change in place by Thread id (insert, remove, move, data changed), so the
//! scroll position and the current row stay. Archive and trash take a row out at once.
//! Roles have `ThreadRow`'s property names.
//!
//! Views read local rows first. Provider-backed folders refresh on open and page from their
//! own server cursors. IMAP virtual Starred and Archive are local searches over synced mail.

mod display;
mod paging;
mod rows;
mod selection;
mod server_search;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        #[qproperty(
            QString,
            draft_headers_json,
            READ,
            NOTIFY,
            cxx_name = "draftHeadersJson"
        )]
        #[qproperty(i32, unread_count, READ, NOTIFY, cxx_name = "unreadCount")]
        #[qproperty(i32, thread_count, READ, NOTIFY, cxx_name = "threadCount")]
        // The Threads the list shows with its "Show only" filters (kept rows too); equal to
        // `threadCount` without a filter ("1 of 16 threads").
        #[qproperty(i32, shown_count, READ, NOTIFY, cxx_name = "shownCount")]
        // The groups in list order, [{ key, name, count }], for the section headers; [] when
        // the list is not grouped.
        #[qproperty(QString, groups_json, READ, NOTIFY, cxx_name = "groupsJson")]
        #[qproperty(bool, folder_loading, READ, NOTIFY, cxx_name = "folderLoading")]
        #[qproperty(
            QString,
            folder_requests_json,
            READ,
            NOTIFY,
            cxx_name = "folderRequestsJson"
        )]
        #[qproperty(QString, folder_error, READ, NOTIFY, cxx_name = "folderError")]
        // Why no more rows come at the list's end (ListEnd, old-mail.md O2–O10), as JSON:
        // `{ state, account, signIn, accountId, provider, retryAt }`; `state` is loading, end,
        // offline, error, busy or signin, or empty while older rows still load on scroll.
        #[qproperty(QString, list_end_json, READ, NOTIFY, cxx_name = "listEndJson")]
        // A search: the Messages in its accounts whose body is not here yet (old-mail.md S2).
        #[qproperty(i32, missing_bodies, READ, NOTIFY, cxx_name = "missingBodies")]
        // A search is active (the list shows its results, not the Unified Inbox).
        #[qproperty(bool, searching, READ, NOTIFY)]
        // Why the search text is not a valid query, for people; empty when it is.
        #[qproperty(QString, query_error, READ, NOTIFY, cxx_name = "queryError")]
        #[qproperty(
            QString,
            server_search_json,
            READ,
            NOTIFY,
            cxx_name = "serverSearchJson"
        )]
        // Multi-select: the checked Threads (see `selection_text`) and how many.
        #[qproperty(QString, selection_json, READ, NOTIFY, cxx_name = "selectionJson")]
        #[qproperty(i32, checked_count, READ, NOTIFY, cxx_name = "checkedCount")]
        // The unread rows in the list, what `checkUnread` checks. `unreadCount` also counts
        // the Threads that are not loaded.
        #[qproperty(i32, unread_rows, READ, NOTIFY, cxx_name = "unreadRows")]
        // While true, a reload's rows wait (at most `HOLD_CAP`): rows that slide to their new
        // places never meet a second change. `setSending` applies at once.
        #[qproperty(bool, hold, READ, WRITE = set_hold, NOTIFY)]
        type ThreadListModel = super::ThreadListModelRust;
    }

    impl cxx_qt::Initialize for ThreadListModel {}
    impl cxx_qt::Threading for ThreadListModel {}

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        fn begin_insert_rows(
            self: Pin<&mut ThreadListModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endInsertRows"]
        fn end_insert_rows(self: Pin<&mut ThreadListModel>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        fn begin_remove_rows(
            self: Pin<&mut ThreadListModel>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        fn end_remove_rows(self: Pin<&mut ThreadListModel>);
        #[inherit]
        #[cxx_name = "beginMoveRows"]
        fn begin_move_rows(
            self: Pin<&mut ThreadListModel>,
            source_parent: &QModelIndex,
            source_first: i32,
            source_last: i32,
            destination_parent: &QModelIndex,
            destination_child: i32,
        ) -> bool;
        #[inherit]
        #[cxx_name = "endMoveRows"]
        fn end_move_rows(self: Pin<&mut ThreadListModel>);
        #[inherit]
        fn index(
            self: &ThreadListModel,
            row: i32,
            column: i32,
            parent: &QModelIndex,
        ) -> QModelIndex;

        #[cxx_name = "dataChanged"]
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut ThreadListModel>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );

        #[cxx_override]
        fn data(self: &ThreadListModel, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &ThreadListModel) -> QHash_i32_QByteArray;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &ThreadListModel, parent: &QModelIndex) -> i32;
        #[cxx_override]
        #[cxx_name = "canFetchMore"]
        fn can_fetch_more(self: &ThreadListModel, parent: &QModelIndex) -> bool;
        #[cxx_override]
        #[cxx_name = "fetchMore"]
        fn fetch_more(self: Pin<&mut ThreadListModel>, parent: &QModelIndex);

        /// The list is near its end (within 100 px, as in GNOME Geary): the next stored page, or
        /// older mail from the server when the store has no more. Does nothing while a load runs.
        #[qinvokable]
        #[cxx_name = "loadMore"]
        fn load_more(self: Pin<&mut ThreadListModel>);

        /// Read the next local page while locating a notification target.
        #[qinvokable]
        #[cxx_name = "loadMoreCached"]
        fn load_more_cached(self: Pin<&mut ThreadListModel>) -> bool;

        /// Retries a visible account or, for -1, failed reads in the current scope.
        #[qinvokable]
        #[cxx_name = "retryFolder"]
        fn retry_folder(self: Pin<&mut ThreadListModel>, account: f64);

        /// Shows the Threads that match what people typed (`from:lina flight`), in the view's
        /// scope; empty text shows the view again.
        #[qinvokable]
        #[cxx_name = "setQuery"]
        fn set_query(self: Pin<&mut ThreadListModel>, text: &QString);
        /// Why `text` is not a query (the parser's message), or empty when it is one. The search
        /// field asks before a typed clause becomes a chip.
        #[qinvokable]
        #[cxx_name = "queryProblem"]
        fn query_problem(self: &ThreadListModel, text: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "setSearchOnServer"]
        fn set_search_on_server(self: Pin<&mut ThreadListModel>, enabled: bool);
        #[qinvokable]
        #[cxx_name = "searchServer"]
        fn search_server(self: Pin<&mut ThreadListModel>);

        #[qinvokable]
        #[cxx_name = "moreServerResults"]
        fn more_server_results(self: Pin<&mut ThreadListModel>);

        /// Shows a mailbox: `account` is an Account id, or -1 for all Accounts;
        /// `mailbox` is `inbox`, `starred`, `sent`, `drafts`, `archive`, `spam` or `trash`;
        /// a `folder` name, when not empty, shows that Folder instead.
        #[qinvokable]
        #[cxx_name = "setView"]
        fn set_view(
            self: Pin<&mut ThreadListModel>,
            account: f64,
            mailbox: &QString,
            folder: &QString,
        );

        /// View options for the mailbox on screen: `group` is none, date, sender or
        /// account; `filters` the "Show only" names (unread, starred, files) joined by commas.
        /// A filter change reads the store again; a grouping change only orders the rows.
        #[qinvokable]
        #[cxx_name = "setDisplay"]
        fn set_display(self: Pin<&mut ThreadListModel>, group: &QString, filters: &QString);

        /// The local starts of today, yesterday, this week and last week (Unix seconds), for
        /// the date groups. QML sets them, and again after midnight.
        #[qinvokable]
        #[cxx_name = "setDayStarts"]
        fn set_day_starts(
            self: Pin<&mut ThreadListModel>,
            today: f64,
            yesterday: f64,
            week: f64,
            last_week: f64,
        );

        /// The Thread id of `row` (for actions), or -1.
        #[qinvokable]
        #[cxx_name = "threadId"]
        fn thread_id(self: &ThreadListModel, row: i32) -> f64;

        /// The row of the Thread with this id, or -1 when the list does not show it.
        #[qinvokable]
        #[cxx_name = "rowOf"]
        fn row_of(self: &ThreadListModel, thread: f64) -> i32;

        /// Archives the Thread: its row goes at once, the engine follows (local-first).
        #[qinvokable]
        fn archive(self: Pin<&mut ThreadListModel>, thread: f64);
        /// Moves the Thread to the trash: its row goes at once, the engine follows.
        #[qinvokable]
        fn trash(self: Pin<&mut ThreadListModel>, thread: f64);
        /// Moves the Thread to the Folder `destination` and out of `source` (-1: none): its row
        /// goes at once, the engine follows. A Thread the view still holds comes back with the
        /// next reload.
        #[qinvokable]
        #[cxx_name = "moveTo"]
        fn move_to(self: Pin<&mut ThreadListModel>, thread: f64, destination: f64, source: f64);

        /// Multi-select: checks or unchecks the Thread of `row` (X, a checkbox, Ctrl click).
        #[qinvokable]
        #[cxx_name = "toggleChecked"]
        fn toggle_checked(self: Pin<&mut ThreadListModel>, row: i32);
        /// Checks the rows from the anchor to `to` (Shift J, Shift K, Shift click); `from` is
        /// the anchor when there is none.
        #[qinvokable]
        #[cxx_name = "checkRange"]
        fn check_range(self: Pin<&mut ThreadListModel>, from: i32, to: i32);
        /// A drag over the checkboxes starts at `row`: it checks rows when that row is not
        /// checked, and unchecks them when it is.
        #[qinvokable]
        #[cxx_name = "beginCheckDrag"]
        fn begin_check_drag(self: Pin<&mut ThreadListModel>, row: i32);
        /// The drag reached `row`: the rows from its start to `row` take its state; rows it left
        /// have their state from before the drag.
        #[qinvokable]
        #[cxx_name = "checkDragTo"]
        fn check_drag_to(self: Pin<&mut ThreadListModel>, row: i32);
        /// Checks every row in the list (Ctrl A).
        #[qinvokable]
        #[cxx_name = "checkAll"]
        fn check_all(self: Pin<&mut ThreadListModel>);
        /// Checks the unread rows in the list, and only them.
        #[qinvokable]
        #[cxx_name = "checkUnread"]
        fn check_unread(self: Pin<&mut ThreadListModel>);
        #[qinvokable]
        #[cxx_name = "clearChecked"]
        fn clear_checked(self: Pin<&mut ThreadListModel>);

        /// Your sends on their way, as JSON `[{ thread, account, date, snippet, files,
        /// messageId, draftKey }]`: from its launch, each send's Thread shows as the store will
        /// list it once the send's copy is in (`display::virtual_row`), at its date place, also
        /// when it is outside the loaded rows. Not in a search or the Drafts.
        #[qinvokable]
        #[cxx_name = "setSending"]
        fn set_sending(self: Pin<&mut ThreadListModel>, json: &QString);

        fn set_hold(self: Pin<&mut ThreadListModel>, hold: bool);

        /// The rows of the view are on screen: after the first read of a new view, and after
        /// each reload.
        #[qsignal]
        fn loaded(self: Pin<&mut ThreadListModel>);

        /// The store lists the Thread of the send `message_id` as the send shows it, with its
        /// copy in: its entry in `setSending` is no longer needed. Once per send.
        #[qsignal]
        #[cxx_name = "sendingConverged"]
        fn sending_converged(self: Pin<&mut ThreadListModel>, thread: f64, message_id: QString);

        /// A short message for a toast: an action the engine refused (its row came back).
        #[qsignal]
        fn notice(self: Pin<&mut ThreadListModel>, text: QString);
    }
}

use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QVariant,
};
use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::{AccountId, FolderId, ThreadId, ThreadRow};
use hyperbox_core::contract::query::{Query, Term};
use hyperbox_core::contract::store::{Count, Page, Store};
use hyperbox_sync::{AccountState, Event};
use tokio::sync::broadcast::error::RecvError;

use crate::mailbox::{self, Mailbox};
use crate::service::{Service, service};
use crate::view;
use display::{Listed, Sending, SendingThread};
use paging::FolderWindow;
use rows::{Edit, Role, Row, edits, rows, selection_text};

/// Rows per page.
const PAGE: u32 = 50;
/// How long `hold` keeps a reload's rows at most: no row slide lasts longer, and a hold that is
/// never released cannot stop the list.
const HOLD_CAP: Duration = Duration::from_secs(1);
/// The most missing bodies the search footer counts (its tooltip says "10000 messages left").
const MISSING_COUNT: u32 = 10_000;

/// A Thread an action (archive, trash) took out of the list before the store has it out.
#[derive(Debug, Clone, Copy)]
enum Hidden {
    /// The action runs: every answer may still have the Thread.
    Pending,
    /// The action ended before reload `n` started: older reloads may still have it.
    Until(u64),
}

#[derive(Default)]
pub struct ThreadListModelRust {
    rows: Vec<Row>,
    draft_headers_json: QString,
    draft_limit: u32,
    more_drafts: bool,
    view: View,
    /// Bumped on every query change, so a late answer for an old query is dropped.
    generation: u64,
    searching: bool,
    query_error: QString,
    mailbox_return_limit: u32,
    query_text: String,
    local_search_only: bool,
    server: server_search::ServerSearch,
    server_search_json: QString,
    /// The store may have more rows after the loaded ones.
    more: bool,
    fetching: bool,
    // One monitor per account in the visible mailbox. A view generation owns its replies.
    folders: HashMap<AccountId, FolderWindow>,
    folder_loading: bool,
    folder_requests_json: QString,
    folder_error: QString,
    list_end_json: QString,
    missing_bodies: i32,
    /// Rows requested by a single near-end gesture. A server page can overlap the cache entirely.
    fill_to: usize,
    local_ready: bool,
    local_error: Option<String>,
    unread_count: i32,
    thread_count: i32,
    /// Reloads started so far: each reload's number orders its answer.
    started: u64,
    /// The number of the last reload applied; an older answer that comes later is dropped.
    applied: u64,
    hidden: HashMap<ThreadId, Hidden>,
    selection: selection::Selection,
    selection_json: QString,
    checked_count: i32,
    unread_rows: i32,
    shown_count: i32,
    groups_json: QString,
    grouping_mode: String,
    day_starts: [i64; 4],
    /// Rows the list keeps although they stopped matching a filter (V6): they leave when the
    /// view, the mailbox or the search changes.
    kept: HashSet<ThreadId>,
    /// The Threads that match the filters in the store (the paging limit).
    matches: usize,
    /// The query generation of the rows on screen: rows of an older query are never kept.
    rows_generation: u64,
    /// Your sends on their way (`setSending`).
    sending: Vec<Sending>,
    /// What the last reads found of the Threads of `sending`, for the view on screen.
    sending_threads: HashMap<ThreadId, SendingThread>,
    /// Threads the rows hold only for a send of theirs: the loaded page does not.
    sending_extra: HashSet<ThreadId>,
    /// The sends whose `sendingConverged` went out.
    converged: HashSet<String>,
    hold: bool,
    /// The newest reload that waits for the end of the hold, and when the hold began.
    held: Option<Loaded>,
    held_since: Option<Instant>,
}

/// A reload's answer, as `apply_loaded` takes it.
struct Loaded {
    number: u64,
    generation: u64,
    limit: u32,
    draft_limit: u32,
    rows: Vec<Row>,
    total: Count,
    matches: Count,
    kept: Vec<ThreadId>,
    folders: Vec<(AccountId, Option<String>)>,
    drafts: Option<(String, bool)>,
    sending: HashMap<ThreadId, SendingThread>,
}

impl Drop for ThreadListModelRust {
    fn drop(&mut self) {
        for (&account, window) in &self.folders {
            if window.remote.is_some() {
                service().engine.select_folder(account, None);
            }
        }
    }
}

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// What the list shows: a mailbox, in one Account or in all, or a search in that scope.
#[derive(Debug, Clone, Default, PartialEq)]
struct View {
    mailbox: Mailbox,
    /// One Account only; `None` is all Accounts.
    scope: Option<AccountId>,
    /// The search, when people typed one.
    search: Option<Query>,
    /// "Show only" (View options).
    only: display::Filters,
}

impl View {
    fn folders(
        &self,
        store: &dyn Store,
    ) -> hyperbox_core::contract::Result<Vec<(AccountId, Option<String>)>> {
        use hyperbox_core::contract::model::{FolderRole as Role, MailBackend};
        let mut result = Vec::new();
        if self.search.is_some() {
            return Ok(result);
        }
        for account in store.accounts()? {
            let shown = match self.scope {
                Some(scope) => scope == account.id,
                None => mailbox::in_unified(&account),
            };
            if !shown {
                continue;
            }
            let folders = store.folders(account.id)?;
            let role = match &self.mailbox {
                Mailbox::Inbox => Some(Role::Inbox),
                Mailbox::Starred => Some(Role::Starred),
                Mailbox::Sent => Some(Role::Sent),
                Mailbox::Drafts => Some(Role::Drafts),
                Mailbox::Archive => Some(Role::Archive),
                Mailbox::Spam => Some(Role::Spam),
                Mailbox::Trash => Some(Role::Trash),
                Mailbox::Folder(_) => None,
            };
            let folder = folders
                .iter()
                .find(|f| match &self.mailbox {
                    Mailbox::Folder(name) => f.name == *name,
                    _ => f.role == role,
                })
                .map(|f| f.remote_id.clone());
            let remote = folder.or_else(|| {
                // Gmail API label ids; an IMAP mailbox has another name.
                (account.mail.backend == MailBackend::GmailRest)
                    .then_some(match &self.mailbox {
                        Mailbox::Inbox => Some("INBOX"),
                        Mailbox::Starred => Some("STARRED"),
                        Mailbox::Sent => Some("SENT"),
                        Mailbox::Drafts => Some("DRAFT"),
                        Mailbox::Archive => Some(hyperbox_gmail::ARCHIVE_VIEW),
                        Mailbox::Spam => Some("SPAM"),
                        Mailbox::Trash => Some("TRASH"),
                        Mailbox::Folder(_) => None,
                    })
                    .flatten()
                    .map(str::to_owned)
            });
            // INBOX exists before IMAP LIST discovery. Starred (flags) and an Archive
            // without its own mailbox use the same local predicates as the list.
            let remote =
                remote.or_else(|| (self.mailbox == Mailbox::Inbox).then(|| "INBOX".into()));
            if remote.is_some() || matches!(self.mailbox, Mailbox::Starred | Mailbox::Archive) {
                result.push((account.id, remote));
            }
        }
        Ok(result)
    }

    /// The store query with the "Show only" filters.
    fn query(&self, store: &dyn Store) -> hyperbox_core::contract::Result<Query> {
        Ok(self.only.apply(self.query_all(store)?))
    }

    /// The store query of the whole mailbox or search. A mailbox needs the Account's Folders
    /// and settings (its Archive), so it is made with the read.
    fn query_all(&self, store: &dyn Store) -> hyperbox_core::contract::Result<Query> {
        match (&self.search, self.scope) {
            (Some(search), None) => Ok(search.clone()),
            (Some(search), Some(account)) => Ok(search.clone().and(Term::Account(account))),
            (None, Some(account)) => {
                let folders = store.folders(account)?;
                let archive = match store.accounts()?.iter().find(|a| a.id == account) {
                    Some(a) => mailbox::archive_folder(a, &folders).cloned(),
                    None => None,
                };
                Ok(mailbox::query(
                    &self.mailbox,
                    Some(account),
                    archive.as_ref(),
                ))
            }
            (None, None) => Ok(mailbox::unified_query(&self.mailbox, &store.accounts()?)),
        }
    }
}

/// The Threads of fired "Remind me if no reply" reminders that the view shows on top, with the
/// time each fired: the Inbox of its Accounts, without a search or a filter.
async fn pinned(s: &Service, view: &View) -> HashMap<ThreadId, i64> {
    if view.mailbox != Mailbox::Inbox || view.search.is_some() || view.only.any() {
        return HashMap::new();
    }
    let left_out: HashSet<AccountId> = s
        .accounts()
        .iter()
        .filter(|a| !mailbox::in_unified(a))
        .map(|a| a.id)
        .collect();
    match s.engine.reminders().await {
        Ok(reminders) => reminders
            .into_iter()
            .filter(|r| match view.scope {
                Some(scope) => scope == r.account,
                None => !left_out.contains(&r.account),
            })
            .map(|r| (r.thread, r.fired))
            .collect(),
        Err(e) => {
            log::warn!("the reminders did not load: {e}");
            HashMap::new()
        }
    }
}

/// A search as people mean it: Trash and Spam only when they ask for a Folder (`in:`).
fn search(text: &str) -> hyperbox_core::contract::Result<Query> {
    use hyperbox_core::contract::model::FolderRole;
    use hyperbox_core::contract::query::{Clause, FolderRef, Term};
    let mut query = hyperbox_core::contract::query::parse_search(text)?;
    if !query.clauses.iter().any(|c| matches!(c.term, Term::In(_))) {
        for role in [FolderRole::Trash, FolderRole::Spam] {
            query.clauses.push(Clause {
                negated: true,
                term: Term::In(FolderRef::Role(role)),
            });
        }
    }
    Ok(query)
}

/// By Thread of a send on its way: its row as the store lists it, and its Messages.
type SendingRead = HashMap<ThreadId, (Option<ThreadRow>, Vec<Listed>)>;

/// What a read finds of the Threads `ids` of your sends on their way, in the view of `query`:
/// each Thread's row (the one in `page`, else the store's when the view holds the Thread) and,
/// for a Thread the view holds, its Messages.
fn read_sending(
    store: &dyn Store,
    query: &Query,
    ids: &[ThreadId],
    page: &[ThreadRow],
    pinned: &HashMap<ThreadId, i64>,
) -> hyperbox_core::contract::Result<SendingRead> {
    let mut read = HashMap::new();
    if ids.is_empty() {
        return Ok(read);
    }
    let outside: Vec<ThreadId> = (ids.iter().copied())
        .filter(|id| !page.iter().any(|r| r.id == *id))
        .collect();
    let matching = if outside.is_empty() {
        Vec::new()
    } else {
        store.matching_thread_ids(query, &outside)?
    };
    let mut found = if matching.is_empty() {
        Vec::new()
    } else {
        store.thread_rows(&matching)?
    };
    // As in the page: a fired reminder keeps its Thread as new as the reminder.
    for row in &mut found {
        if let Some(&fired) = pinned.get(&row.id) {
            row.date = row.date.max(fired);
        }
    }
    for &id in ids {
        let row = page.iter().chain(&found).find(|r| r.id == id).cloned();
        let messages = match (&row, store.thread(id)) {
            (None, _) | (_, Err(Error::NotFound(_))) => Vec::new(),
            (Some(_), Ok(messages)) => messages.iter().map(|(meta, _)| Listed::of(meta)).collect(),
            (Some(_), Err(e)) => return Err(e),
        };
        read.insert(id, (row, messages));
    }
    Ok(read)
}

/// What `read_sending` found, with each row as the list shows it.
fn sending_threads(
    s: &Service,
    read: SendingRead,
    pinned: &HashSet<ThreadId>,
) -> HashMap<ThreadId, SendingThread> {
    (read.into_iter())
        .map(|(id, (row, messages))| {
            let row = row.map(|thread| {
                let mut row = rows_of(s, thread);
                row.no_reply = pinned.contains(&id);
                row
            });
            (id, SendingThread { row, messages })
        })
        .collect()
}

/// The row of one Thread, as `rows` makes it.
fn rows_of(s: &Service, thread: ThreadRow) -> Row {
    let mut made = rows(s, vec![thread]);
    made.remove(0)
}

impl cxx_qt::Initialize for qobject::ThreadListModel {
    fn initialize(self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        let s = service();
        let mut events = s.engine.events();
        let mut accounts = s.watch_accounts();
        s.spawn(async move {
            // Load once, then again after every change; a burst of changes is one reload.
            if qt.queue(|model| model.reload()).is_err() {
                return;
            }
            loop {
                let mut changed = HashSet::new();
                tokio::select! {
                    update = accounts.changed() => {
                        if update.is_err() {
                            return;
                        }
                    }
                    event = events.recv() => match event {
                        Ok(Event::ThreadsChanged { .. }) | Err(RecvError::Lagged(_)) => {}
                        Ok(Event::Account { account, .. }) => {
                            changed.insert(account);
                        }
                        Ok(_) => continue,
                        Err(RecvError::Closed) => return,
                    }
                }
                tokio::time::sleep(Service::SETTLE).await;
                while let Ok(event) = events.try_recv() {
                    if let Event::Account { account, .. } = event {
                        changed.insert(account);
                    }
                }
                if !changed.is_empty()
                    && qt
                        .queue(move |mut model| {
                            for account in changed {
                                model.as_mut().account_changed(account);
                            }
                        })
                        .is_err()
                {
                    return;
                }
                if qt.queue(|model| model.reload()).is_err() {
                    return;
                }
                // A sync saves several pages a second: the changes during this pause become
                // the next reload.
                tokio::time::sleep(Service::BUSY).await;
            }
        });
    }
}

impl qobject::ThreadListModel {
    /// Reads the loaded rows again (at least one page) and applies them in place.
    fn reload(mut self: Pin<&mut Self>) {
        if self.searching && !self.query_error.is_empty() {
            return;
        }
        if self.server.local.is_some() {
            self.reload_search();
            return;
        }
        if !self.local_ready {
            self.as_mut().update_loading();
        }
        let limit = if !self.searching && !self.local_ready && self.mailbox_return_limit > PAGE {
            self.mailbox_return_limit
        } else if self.local_ready {
            u32::try_from(self.page_rows())
                .unwrap_or(u32::MAX)
                .max(PAGE)
        } else {
            PAGE
        };
        let draft_limit = self.draft_limit.max(PAGE);
        let view = self.view.clone();
        let generation = self.generation;
        // With a filter on, the rows on screen stay while they are in the mailbox (V6).
        let shown: Vec<ThreadId> =
            if view.only.any() && self.rows_generation == generation && self.local_ready {
                self.rows.iter().map(|r| r.thread.id).collect()
            } else {
                Vec::new()
            };
        let sending = self.sending_ids();
        let number = self.started + 1;
        self.as_mut().rust_mut().started = number;
        let qt = self.qt_thread();
        let s = service();
        s.spawn(async move {
            let page = Page {
                before: None,
                limit,
            };
            let pinned = pinned(s, &view).await;
            let pinned_ids: HashSet<ThreadId> = pinned.keys().copied().collect();
            let read = s
                .list_read(move |store| {
                    let folders = view.folders(store)?;
                    if view.mailbox == Mailbox::Drafts && view.search.is_none() {
                        let mut headers =
                            store.draft_headers(view.scope, draft_limit.saturating_add(1))?;
                        let more = headers.len() > draft_limit as usize;
                        headers.truncate(draft_limit as usize);
                        let total = Count {
                            threads: headers.len() as u32,
                            unread: 0,
                        };
                        let drafts: Vec<_> = headers
                            .into_iter()
                            .map(|d| {
                                serde_json::json!({
                                    "id": d.id.0, "account": d.account.0, "messageId": d.message_id, "remote": d.remote_id,
                                    "to": d.to.iter().map(view::display_name).collect::<Vec<_>>(),
                                    "subject": d.subject, "snippet": d.snippet, "updated": d.date,
                                })
                            })
                            .collect();
                        return Ok((
                            Vec::new(),
                            total,
                            total,
                            Vec::new(),
                            folders,
                            Some((serde_json::json!({ "rows": drafts, "more": more }).to_string(), more)),
                            HashMap::new(),
                        ));
                    }
                    let query = view.query(store)?;
                    let mut threads = store.threads(&query, page)?;
                    let matches = store.count(&query)?;
                    if !view.only.any() {
                        // The Threads of fired reminders are on top; one the store's Inbox
                        // does not hold counts as a kept row.
                        let ids: Vec<ThreadId> = pinned.keys().copied().collect();
                        let rows = if ids.is_empty() { Vec::new() } else { store.thread_rows(&ids)? };
                        let mut total = matches;
                        for row in rows.iter().filter(|r| !threads.iter().any(|t| t.id == r.id)) {
                            total.threads += 1;
                            total.unread += u32::from(row.unread);
                        }
                        let extra = display::merge_pinned(&mut threads, rows, &pinned);
                        let sending = read_sending(store, &query, &sending, &threads, &pinned)?;
                        return Ok((threads, total, matches, extra, folders, None, sending));
                    }
                    let all = view.query_all(store)?;
                    let total = store.count(&all)?;
                    let got: HashSet<ThreadId> = threads.iter().map(|t| t.id).collect();
                    let missing: Vec<ThreadId> =
                        shown.into_iter().filter(|id| !got.contains(id)).collect();
                    let mut kept = Vec::new();
                    if !missing.is_empty() {
                        let still = store.matching_thread_ids(&all, &missing)?;
                        let matching: HashSet<ThreadId> =
                            store.matching_thread_ids(&query, &still)?.into_iter().collect();
                        kept = still.iter().copied().filter(|id| !matching.contains(id)).collect();
                        display::merge_kept(&mut threads, store.thread_rows(&still)?);
                    }
                    let sending = read_sending(store, &query, &sending, &threads, &pinned)?;
                    Ok((threads, total, matches, kept, folders, None, sending))
                })
                .await;
            match read {
                Ok((threads, total, matches, kept, folders, drafts, sending)) => {
                    let mut rows = rows(s, threads);
                    for row in &mut rows {
                        row.no_reply = pinned_ids.contains(&row.thread.id);
                    }
                    let loaded = Loaded {
                        number,
                        generation,
                        limit,
                        draft_limit,
                        rows,
                        total,
                        matches,
                        kept,
                        folders,
                        drafts,
                        sending: sending_threads(s, sending, &pinned_ids),
                    };
                    let _ = qt.queue(move |mut model| {
                        if model.holding() {
                            let mut rust = model.as_mut().rust_mut();
                            if rust.held.as_ref().is_none_or(|h| h.number < loaded.number) {
                                rust.held = Some(loaded);
                            }
                            return;
                        }
                        model.apply_loaded(loaded);
                    });
                }
                Err(e) => {
                    let _ = qt.queue(move |mut model| {
                        if model.generation == generation
                            && model.server.local.is_none()
                            && number > model.applied
                        {
                            let mut rust = model.as_mut().rust_mut();
                            rust.applied = number;
                            rust.local_ready = true;
                            rust.local_error = Some(e.to_string());
                            model.update_loading();
                        }
                    });
                }
            }
        });
    }

    /// Takes the answer of a reload, unless a newer one or another view came first.
    fn apply_loaded(mut self: Pin<&mut Self>, loaded: Loaded) {
        let Loaded {
            number,
            generation,
            limit,
            draft_limit,
            rows,
            total,
            matches,
            kept,
            folders,
            drafts,
            sending,
        } = loaded;
        if self.generation != generation || self.server.local.is_some() || number <= self.applied {
            return;
        }
        if drafts.is_some() && draft_limit < self.draft_limit {
            // A later near-end request already asked for a larger window.
            return;
        }
        if self.local_ready && (limit as usize) < self.page_rows() {
            // A local page appended while this read was in flight.
            self.reload();
            return;
        }
        self.as_mut().rust_mut().local_ready = true;
        self.as_mut().rust_mut().local_error = None;
        if let Some((json, more)) = drafts {
            let mut rust = self.as_mut().rust_mut();
            rust.more_drafts = more;
            let json = QString::from(json.as_str());
            if rust.draft_headers_json != json {
                rust.draft_headers_json = json;
                self.as_mut().draft_headers_json_changed();
            }
        }
        if !self.searching {
            self.as_mut().open_folders(folders, number);
        }
        let loaded = rows.len() - kept.len();
        let more = loaded >= limit as usize && (limit as usize) < matches.threads as usize;
        let mut rust = self.as_mut().rust_mut();
        rust.matches = matches.threads as usize;
        rust.kept = kept.into_iter().collect();
        rust.sending_threads.extend(sending);
        // The rows of this read are the store's: none came in for a send yet.
        rust.sending_extra.clear();
        self.apply(rows, total, more, number);
    }

    /// The loaded rows of the store's page: not the kept ones, nor the ones a send brought in.
    fn page_rows(&self) -> usize {
        (self.rows.len())
            .saturating_sub(self.kept.len())
            .saturating_sub(self.sending_extra.len())
    }

    /// The Threads of the sends on their way, for a read; none where the list shows no sends.
    fn sending_ids(&self) -> Vec<ThreadId> {
        if !self.sending_shown() {
            return Vec::new();
        }
        let mut ids: Vec<ThreadId> = self.sending.iter().map(|s| s.thread).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// A search or the Drafts never shows a send on its way.
    fn sending_shown(&self) -> bool {
        !self.searching
            && self.view.search.is_none()
            && self.view.mailbox != Mailbox::Drafts
            && self.server.local.is_none()
    }

    fn set_sending(mut self: Pin<&mut Self>, json: &QString) {
        let sending: Vec<Sending> = match serde_json::from_str(&json.to_string()) {
            Ok(sending) => sending,
            Err(e) => {
                log::warn!("the sends for the list did not read: {e}");
                return;
            }
        };
        if sending == self.sending {
            return;
        }
        let ids: HashSet<String> = sending.iter().map(|s| s.message_id.clone()).collect();
        let mut rust = self.as_mut().rust_mut();
        rust.sending = sending;
        rust.converged.retain(|m| ids.contains(m));
        let unread: Vec<ThreadId> = (self.sending_ids().into_iter())
            .filter(|id| !self.sending_threads.contains_key(id))
            .collect();
        let rows = self.rows.clone();
        self.as_mut().replace_rows(rows);
        self.as_mut().prune_checked();
        if !unread.is_empty() {
            self.read_sending_threads(unread);
        }
    }

    /// Reads the Threads of new sends on their way, so their rows can show them.
    fn read_sending_threads(self: Pin<&mut Self>, ids: Vec<ThreadId>) {
        let view = self.view.clone();
        let generation = self.generation;
        // A reload that starts after this read reads these Threads too, and is newer.
        let started = self.started;
        let qt = self.qt_thread();
        let s = service();
        s.spawn(async move {
            let pinned = pinned(s, &view).await;
            let pinned_ids: HashSet<ThreadId> = pinned.keys().copied().collect();
            let read = s
                .list_read(move |store| {
                    let query = view.query(store)?;
                    read_sending(store, &query, &ids, &[], &pinned)
                })
                .await;
            let sending = match read {
                Ok(sending) => sending_threads(s, sending, &pinned_ids),
                Err(e) => {
                    log::warn!("the threads of the sends did not read: {e}");
                    return;
                }
            };
            let _ = qt.queue(move |mut model| {
                if model.generation != generation
                    || model.applied > started
                    || !model.sending_shown()
                {
                    return;
                }
                model.as_mut().rust_mut().sending_threads.extend(sending);
                let rows = model.rows.clone();
                model.as_mut().replace_rows(rows);
                model.prune_checked();
            });
        });
    }

    /// The rows as your sends on their way show them (`display::with_sending`).
    fn with_sending(mut self: Pin<&mut Self>, rows: Vec<Row>) -> Vec<Row> {
        let came = std::mem::take(&mut self.as_mut().rust_mut().sending_extra);
        let rows: Vec<Row> = rows
            .into_iter()
            .filter(|r| !came.contains(&r.thread.id))
            .collect();
        if !self.sending_shown() || self.sending_threads.is_empty() {
            return rows;
        }
        let s = service();
        let accounts: HashMap<AccountId, String> = s
            .accounts()
            .into_iter()
            .map(|a| (a.id, a.address))
            .collect();
        let (rows, came, converged) = display::with_sending(
            rows,
            &self.sending,
            &self.sending_threads,
            |id| !self.hidden.contains_key(&id),
            |account| accounts.get(&account).cloned().unwrap_or_default(),
            |thread, store| {
                let mut row = rows_of(s, thread);
                row.no_reply = store.no_reply;
                row
            },
        );
        let mut rust = self.as_mut().rust_mut();
        rust.sending_extra = came.into_iter().collect();
        // A Thread whose sends are over shows its store row again, now; then it needs no read.
        let threads: HashSet<ThreadId> = rust.sending.iter().map(|s| s.thread).collect();
        rust.sending_threads.retain(|id, _| threads.contains(id));
        let fresh: Vec<(ThreadId, String)> = (converged.into_iter())
            .filter(|(_, message_id)| rust.converged.insert(message_id.clone()))
            .collect();
        if !fresh.is_empty() {
            // After this change of the rows: a handler may set the sends again.
            let _ = self.qt_thread().queue(move |mut model| {
                for (thread, message_id) in fresh {
                    let message_id = QString::from(message_id.as_str());
                    (model.as_mut()).sending_converged(thread.0 as f64, message_id);
                }
            });
        }
        rows
    }

    fn holding(&self) -> bool {
        self.held_since
            .is_some_and(|since| since.elapsed() < HOLD_CAP)
    }

    fn set_hold(mut self: Pin<&mut Self>, hold: bool) {
        if self.hold == hold {
            return;
        }
        let mut rust = self.as_mut().rust_mut();
        rust.hold = hold;
        rust.held_since = hold.then(Instant::now);
        self.as_mut().hold_changed();
        if hold {
            let qt = self.qt_thread();
            service().spawn(async move {
                tokio::time::sleep(HOLD_CAP).await;
                let _ = qt.queue(|model| model.release_held());
            });
        } else {
            self.release_held();
        }
    }

    /// The reload that waited shows, once the hold ended or passed its cap.
    fn release_held(mut self: Pin<&mut Self>) {
        if self.holding() {
            return;
        }
        if let Some(loaded) = self.as_mut().rust_mut().held.take() {
            self.apply_loaded(loaded);
        }
    }

    fn account_changed(mut self: Pin<&mut Self>, account: AccountId) {
        let state = service().engine.account_state(account);
        if matches!(state, Some(AccountState::Idle | AccountState::Syncing))
            && self.server.reconnect(account)
        {
            self.as_mut().request_search(account);
        }
        if matches!(state, Some(AccountState::Idle | AccountState::Syncing))
            && let Some(window) = self.as_mut().rust_mut().folders.get_mut(&account)
            && window.resume()
        {
            self.as_mut().request_folder(account);
        }
    }

    /// Makes the rows equal to `new` (the answer of reload `number`) with few model changes.
    /// `total` counts every Thread of the view, also those after the loaded rows.
    fn apply(mut self: Pin<&mut Self>, new: Vec<Row>, total: Count, more: bool, number: u64) {
        if number <= self.applied {
            return;
        }
        let mut total = total;
        let new = {
            let mut rust = self.as_mut().rust_mut();
            rust.applied = number;
            rust.hidden.retain(|_, h| match h {
                Hidden::Pending => true,
                Hidden::Until(n) => number < *n,
            });
            let hidden = &rust.hidden;
            let (gone, shown): (Vec<Row>, Vec<Row>) = new
                .into_iter()
                .partition(|r| hidden.contains_key(&r.thread.id));
            // The store still counts a Thread an action took out: the count leaves it out too.
            for r in &gone {
                total.threads = total.threads.saturating_sub(1);
                total.unread = total.unread.saturating_sub(u32::from(r.thread.unread));
                rust.matches = rust.matches.saturating_sub(1);
            }
            rust.rows_generation = rust.generation;
            shown
        };
        self.as_mut().replace_rows(new);
        self.as_mut().rust_mut().more = more;
        self.as_mut().set_counts(total);
        self.as_mut().prune_checked();
        self.as_mut().update_loading();
        self.as_mut().loaded();
        self.fill();
    }

    /// Makes the rows equal to `new`, grouped and ordered by the view options, with few model
    /// changes (rows keep their place on screen), then publishes the groups.
    fn replace_rows(mut self: Pin<&mut Self>, new: Vec<Row>) {
        let new = self.as_mut().with_sending(new);
        let grouping = self.grouping();
        let accounts: Vec<AccountId> = service().accounts().iter().map(|a| a.id).collect();
        let new = display::arrange(new, grouping, &accounts);
        let old: Vec<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        let ids: Vec<ThreadId> = new.iter().map(|r| r.thread.id).collect();
        let root = QModelIndex::default();
        for edit in edits(&old, &ids) {
            match edit {
                Edit::Remove { first, last } => {
                    self.as_mut()
                        .begin_remove_rows(&root, count(first), count(last));
                    self.as_mut().rust_mut().rows.drain(first..=last);
                    self.as_mut().end_remove_rows();
                }
                Edit::Move { from, to } => {
                    if self.as_mut().begin_move_rows(
                        &root,
                        count(from),
                        count(from),
                        &root,
                        count(to),
                    ) {
                        let mut rust = self.as_mut().rust_mut();
                        let moved = rust.rows.remove(from);
                        rust.rows.insert(to, moved);
                        self.as_mut().end_move_rows();
                    }
                }
                Edit::Insert { at, count: n } => {
                    self.as_mut()
                        .begin_insert_rows(&root, count(at), count(at + n - 1));
                    let fresh = new[at..at + n].to_vec();
                    self.as_mut().rust_mut().rows.splice(at..at, fresh);
                    self.as_mut().end_insert_rows();
                }
            }
        }
        for (i, wanted) in new.into_iter().enumerate() {
            if self.rows[i] != wanted {
                self.as_mut().rust_mut().rows[i] = wanted;
                let index = self.index(count(i), 0, &root);
                self.as_mut()
                    .data_changed(&index, &index, &QList::default());
            }
        }
        let names: HashMap<AccountId, String> = service()
            .accounts()
            .into_iter()
            .map(|a| (a.id, a.name))
            .collect();
        let groups = QString::from(display::groups_json(&self.rows, &names).as_str());
        if groups != self.groups_json {
            self.as_mut().rust_mut().groups_json = groups;
            self.as_mut().groups_json_changed();
        }
    }

    fn grouping(&self) -> display::Grouping {
        display::Grouping::parse(&self.grouping_mode, self.day_starts)
    }

    fn set_display(mut self: Pin<&mut Self>, group: &QString, filters: &QString) {
        let only = display::Filters::parse(&filters.to_string());
        let group = group.to_string();
        if group != self.grouping_mode {
            self.as_mut().rust_mut().grouping_mode = group;
            let rows = self.rows.clone();
            self.as_mut().replace_rows(rows);
        }
        if only == self.view.only {
            return;
        }
        // The same mailbox: its server folders stay open; kept rows leave with the old query.
        let mut rust = self.as_mut().rust_mut();
        rust.view.only = only;
        rust.generation += 1;
        rust.more = false;
        rust.kept.clear();
        self.as_mut().clear_checked();
        if self.searching {
            self.as_mut().clear_server_search();
        }
        self.reload();
    }

    fn set_day_starts(
        mut self: Pin<&mut Self>,
        today: f64,
        yesterday: f64,
        week: f64,
        last_week: f64,
    ) {
        let starts = [today, yesterday, week, last_week].map(|s| s as i64);
        if starts == self.day_starts {
            return;
        }
        self.as_mut().rust_mut().day_starts = starts;
        if matches!(self.grouping(), display::Grouping::Date(_)) {
            let rows = self.rows.clone();
            self.as_mut().replace_rows(rows);
        }
    }

    fn set_counts(mut self: Pin<&mut Self>, total: Count) {
        let clamp = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        let (unread, threads) = (clamp(total.unread), clamp(total.threads));
        if unread != self.unread_count {
            self.as_mut().rust_mut().unread_count = unread;
            self.as_mut().unread_count_changed();
        }
        if threads != self.thread_count {
            self.as_mut().rust_mut().thread_count = threads;
            self.as_mut().thread_count_changed();
        }
        let shown = if self.view.only.any() {
            count(self.matches + self.kept.len())
        } else {
            threads
        };
        if shown != self.shown_count {
            self.as_mut().rust_mut().shown_count = shown;
            self.shown_count_changed();
        }
    }

    fn archive(self: Pin<&mut Self>, thread: f64) {
        self.act(thread, |s, id| async move {
            crate::commands::archive(&s.engine, id).await.map(drop)
        });
    }

    fn trash(self: Pin<&mut Self>, thread: f64) {
        self.act(thread, |s, id| async move {
            crate::commands::trash(&s.engine, id).await.map(drop)
        });
    }

    fn move_to(self: Pin<&mut Self>, thread: f64, destination: f64, source: f64) {
        let target = FolderId(destination as i64);
        // Choosing the source again must never remove it.
        let remove = (source > 0.0 && source != destination).then_some(FolderId(source as i64));
        self.act(thread, move |s, id| async move {
            crate::commands::move_to(&s.engine, id, vec![target], remove.into_iter().collect())
                .await
                .map(drop)
        });
    }

    fn toggle_checked(mut self: Pin<&mut Self>, row: i32) {
        let Some(id) = usize::try_from(row)
            .ok()
            .and_then(|r| self.rows.get(r))
            .map(|r| r.thread.id)
        else {
            return;
        };
        self.as_mut().rust_mut().selection.toggle(id);
        self.selection_changed();
    }

    fn check_range(mut self: Pin<&mut Self>, from: i32, to: i32) {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        let order: Vec<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        self.as_mut().rust_mut().selection.range(&order, from, to);
        self.selection_changed();
    }

    fn begin_check_drag(mut self: Pin<&mut Self>, row: i32) {
        let Ok(row) = usize::try_from(row) else {
            return;
        };
        let order: Vec<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        self.as_mut().rust_mut().selection.begin_drag(&order, row);
    }

    fn check_drag_to(mut self: Pin<&mut Self>, row: i32) {
        let Ok(row) = usize::try_from(row) else {
            return;
        };
        let order: Vec<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        self.as_mut().rust_mut().selection.drag_to(&order, row);
        self.selection_changed();
    }

    fn check_all(mut self: Pin<&mut Self>) {
        let order: Vec<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        self.as_mut().rust_mut().selection.all(&order);
        self.selection_changed();
    }

    fn check_unread(mut self: Pin<&mut Self>) {
        let order: Vec<ThreadId> = self
            .rows
            .iter()
            .filter(|r| r.thread.unread)
            .map(|r| r.thread.id)
            .collect();
        self.as_mut().rust_mut().selection.all(&order);
        self.selection_changed();
    }

    fn clear_checked(mut self: Pin<&mut Self>) {
        if self.selection.is_empty() {
            return;
        }
        self.as_mut().rust_mut().selection.clear();
        self.selection_changed();
    }

    /// After the rows changed: counts the unread ones, drops checked Threads that left the rows,
    /// then publishes the selection.
    fn prune_checked(mut self: Pin<&mut Self>) {
        let unread = count(self.rows.iter().filter(|r| r.thread.unread).count());
        if unread != self.unread_rows {
            self.as_mut().rust_mut().unread_rows = unread;
            self.as_mut().unread_rows_changed();
        }
        let shown: HashSet<ThreadId> = self.rows.iter().map(|r| r.thread.id).collect();
        self.as_mut().rust_mut().selection.retain(&shown);
        self.selection_changed();
    }

    /// Publishes the selection: the `checked` role of every row, `selectionJson` and the count.
    fn selection_changed(mut self: Pin<&mut Self>) {
        let json = QString::from(selection_text(&self.rows, &self.selection).as_str());
        if json == self.selection_json {
            return;
        }
        if !self.rows.is_empty() {
            let root = QModelIndex::default();
            let first = self.index(0, 0, &root);
            let last = self.index(count(self.rows.len() - 1), 0, &root);
            let mut roles = QList::<i32>::default();
            roles.append(Role::Checked.id());
            self.as_mut().data_changed(&first, &last, &roles);
        }
        self.as_mut().rust_mut().selection_json = json;
        self.as_mut().selection_json_changed();
        let n = count(self.selection.ids().len());
        if n != self.checked_count {
            self.as_mut().rust_mut().checked_count = n;
            self.checked_count_changed();
        }
    }

    /// Takes the Thread out of the list at once, then runs `action` on the engine (local-first,
    /// docs/adr/0008). Reloads that started before the action ended keep it out. When the
    /// action fails, the list shows the store again and `notice` says why.
    fn act<F, Fut>(mut self: Pin<&mut Self>, thread: f64, action: F)
    where
        F: FnOnce(&'static Service, ThreadId) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = hyperbox_core::contract::Result<()>> + Send + 'static,
    {
        if thread < 0.0 {
            return;
        }
        let id = ThreadId(thread as i64);
        self.as_mut().rust_mut().hidden.insert(id, Hidden::Pending);
        if let Some(i) = self.rows.iter().position(|r| r.thread.id == id) {
            let root = QModelIndex::default();
            self.as_mut().begin_remove_rows(&root, count(i), count(i));
            let row = self.as_mut().rust_mut().rows.remove(i);
            self.as_mut().end_remove_rows();
            let mut rust = self.as_mut().rust_mut();
            if !rust.kept.remove(&id) && !rust.sending_extra.remove(&id) {
                rust.matches = rust.matches.saturating_sub(1);
            }
            let clamp = |n: i32| u32::try_from(n).unwrap_or(0);
            let total = Count {
                threads: clamp(self.thread_count).saturating_sub(1),
                unread: clamp(self.unread_count).saturating_sub(u32::from(row.thread.unread)),
            };
            self.as_mut().set_counts(total);
            self.as_mut().prune_checked();
        }
        let qt = self.qt_thread();
        let s = service();
        s.spawn(async move {
            let error = action(s, id).await.err().map(|e| e.to_string());
            let _ = qt.queue(move |mut model| {
                match error {
                    None => {
                        let next = model.started + 1;
                        model
                            .as_mut()
                            .rust_mut()
                            .hidden
                            .insert(id, Hidden::Until(next));
                    }
                    Some(text) => {
                        model.as_mut().rust_mut().hidden.remove(&id);
                        model.as_mut().notice(QString::from(text.as_str()));
                    }
                }
                model.reload();
            });
        });
    }

    fn query_problem(&self, text: &QString) -> QString {
        match search(&text.to_string()) {
            Ok(_) => QString::default(),
            Err(e) => QString::from(e.to_string().as_str()),
        }
    }

    fn set_query(mut self: Pin<&mut Self>, text: &QString) {
        let text = text.to_string();
        let (query, error) = if text.trim().is_empty() {
            (None, String::new())
        } else {
            match search(&text) {
                Ok(mut query) => {
                    if let Mailbox::Folder(name) = &self.view.mailbox {
                        query = query.and(Term::In(
                            hyperbox_core::contract::query::FolderRef::Name(name.clone()),
                        ));
                    }
                    (Some(query), String::new())
                }
                // Keep the last good results while the text is not a query yet.
                Err(e) => (self.view.search.clone(), e.to_string()),
            }
        };
        let searching = !text.trim().is_empty();
        self.as_mut().rust_mut().query_text = text;
        if searching && !self.searching {
            let limit = u32::try_from(self.rows.len()).unwrap_or(u32::MAX);
            self.as_mut().rust_mut().mailbox_return_limit = limit;
        }
        let view = View {
            search: query,
            ..self.view.clone()
        };
        let valid = error.is_empty();
        let error_changed = QString::from(error.as_str()) != self.query_error;
        let changed = self.as_mut().show(view);
        if changed || error_changed {
            self.as_mut().clear_server_search();
            if !changed {
                self.as_mut().rust_mut().generation += 1;
            }
        }
        let search_toggled = searching != self.searching;
        if search_toggled {
            if !changed {
                self.as_mut().close_folders();
                self.as_mut().rust_mut().generation += 1;
            }
            self.as_mut().rust_mut().searching = searching;
            self.as_mut().searching_changed();
        }
        let error = QString::from(error.as_str());
        if error != self.query_error {
            self.as_mut().rust_mut().query_error = error;
            self.as_mut().query_error_changed();
        }
        if changed || search_toggled || error_changed {
            if searching
                && valid
                && !self.local_search_only
                && server_search::eligible(&self.query_text)
            {
                self.as_mut().rust_mut().server.eligible = true;
                self.as_mut().restore_search_cache();
                self.as_mut().publish_search();
            }
            if valid {
                if searching {
                    self.as_mut().count_missing_bodies();
                }
                self.reload();
            }
        }
    }

    /// How many Messages in the search's accounts have no body here yet (old-mail.md S2): local
    /// search cannot read their text.
    fn count_missing_bodies(self: Pin<&mut Self>) {
        let scope = self.view.scope;
        let generation = self.generation;
        let accounts: Vec<AccountId> = service()
            .accounts()
            .into_iter()
            .map(|a| a.id)
            .filter(|a| scope.is_none_or(|s| s == *a))
            .collect();
        let qt = self.qt_thread();
        let s = service();
        s.spawn(async move {
            let counted = s
                .read(move |store| {
                    accounts.iter().try_fold(0usize, |n, a| {
                        Ok(n + store.missing_bodies(*a, MISSING_COUNT)?.len())
                    })
                })
                .await;
            let Ok(n) = counted else {
                return;
            };
            let _ = qt.queue(move |mut model| {
                if model.generation == generation && model.missing_bodies != count(n) {
                    model.as_mut().rust_mut().missing_bodies = count(n);
                    model.as_mut().missing_bodies_changed();
                }
            });
        });
    }

    fn set_view(mut self: Pin<&mut Self>, account: f64, mailbox: &QString, folder: &QString) {
        let Some(mailbox) = Mailbox::parse(&mailbox.to_string(), &folder.to_string()) else {
            return;
        };
        let view = View {
            mailbox,
            scope: (account >= 0.0).then_some(AccountId(account as i64)),
            ..self.view.clone()
        };
        self.as_mut().rust_mut().mailbox_return_limit = 0;
        self.as_mut().clear_server_search();
        if !self.as_mut().show(view) {
            self.as_mut().close_folders();
            self.as_mut().rust_mut().generation += 1;
        }
        self.reload();
    }

    /// Makes `view` the one the list shows; true when it changed (the caller reloads). An
    /// answer for the old view that comes later is dropped.
    fn show(mut self: Pin<&mut Self>, view: View) -> bool {
        if view == self.view {
            return false;
        }
        self.as_mut().close_folders();
        let mut rust = self.as_mut().rust_mut();
        rust.view = view;
        rust.generation += 1;
        rust.more = false;
        rust.kept.clear();
        // What the sends' Threads look like depends on the view.
        rust.sending_threads.clear();
        rust.sending_extra.clear();
        rust.held = None;
        // A new mailbox or search starts with nothing checked.
        self.clear_checked();
        true
    }

    fn thread_id(&self, row: i32) -> f64 {
        usize::try_from(row)
            .ok()
            .and_then(|r| self.rows.get(r))
            .map_or(-1.0, |r| r.thread.id.0 as f64)
    }

    fn row_of(&self, thread: f64) -> i32 {
        let id = ThreadId(thread as i64);
        self.rows
            .iter()
            .position(|r| r.thread.id == id)
            .map_or(-1, count)
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let row = usize::try_from(index.row())
            .ok()
            .and_then(|r| self.rows.get(r));
        match (row, Role::from_id(role)) {
            (Some(row), Some(Role::Checked)) => {
                QVariant::from(&self.selection.contains(row.thread.id))
            }
            (Some(row), Some(role)) => role.value(row),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for role in Role::ALL {
            names.insert(role.id(), QByteArray::from(role.name()));
        }
        names
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            count(self.rows.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_starred_view_uses_remote_and_local_sources_in_the_chosen_scope() {
        let mut store = hyperbox_store::SqliteStore::in_memory().unwrap();
        let mut accounts = hyperbox_demo::demo_accounts();
        let other = &accounts[1];
        accounts[1] =
            crate::service::google_account(other.address.clone(), other.name.clone(), other.tone);
        let gmail = store.add_account(&accounts[0]).unwrap();
        let imap = store.add_account(&accounts[1]).unwrap();
        let mut view = View {
            mailbox: Mailbox::Starred,
            ..Default::default()
        };
        let destinations = view.folders(&store).unwrap();
        assert!(destinations.contains(&(gmail, Some("STARRED".into()))));
        assert!(destinations.contains(&(imap, None)));
        view.scope = Some(imap);
        assert_eq!(view.folders(&store).unwrap(), [(imap, None)]);
        view.search = Some(Query::default());
        assert!(view.folders(&store).unwrap().is_empty());
    }

    /// The Thread of a send can be far down the mailbox, outside the loaded page: the read finds
    /// its row and its Messages, so the send brings it to the top. A Thread the view does not hold
    /// gets no row and no read of its Messages; a fired reminder keeps its Thread as new as the
    /// reminder, as in the page.
    #[test]
    fn a_far_thread_of_a_send_is_read_with_its_row() {
        use hyperbox_core::contract::model::FolderRole;
        use hyperbox_core::contract::source::RemoteFolder;
        let mut store = hyperbox_store::SqliteStore::in_memory().unwrap();
        let mut account = crate::service::gmail_api_account("omar@example.org", "Work", 1);
        account.id = store.add_account(&account).unwrap();
        let folder = |remote: &str, role| RemoteFolder {
            remote_id: remote.into(),
            name: remote.into(),
            role: Some(role),
        };
        let folders = store
            .set_folders(
                account.id,
                &[
                    folder("INBOX", FolderRole::Inbox),
                    folder("TRASH", FolderRole::Trash),
                ],
            )
            .unwrap();
        for n in 0..60 {
            let raw = format!(
                "From: Lina Haddad <lina@example.com>\r\nSubject: Thread {n}\r\n\
                 Date: Mon, 09 Nov 2026 10:{:02}:00 +0000\r\nMessage-ID: <m{n}@example.com>\r\n\
                 \r\nText {n}.\r\n",
                n
            );
            let (mut meta, body) =
                hyperbox_mime::parse(raw.as_bytes(), account.id, &format!("m{n}"), None).unwrap();
            meta.folders = vec![folders[if n == 59 { 1 } else { 0 }].id];
            meta.provider_thread = Some(format!("t{n}"));
            store.upsert_message(&meta, &body).unwrap();
        }
        let query = Query::unified_inbox();
        let page = store
            .threads(
                &query,
                Page {
                    before: None,
                    limit: 50,
                },
            )
            .unwrap();
        let all = store
            .threads(
                &Query::default(),
                Page {
                    before: None,
                    limit: 100,
                },
            )
            .unwrap();
        let id_of = |subject: &str| all.iter().find(|r| r.subject == subject).unwrap().id;
        let (far, near, trashed) = (id_of("Thread 2"), id_of("Thread 40"), id_of("Thread 59"));
        assert!(!page.iter().any(|r| r.id == far), "outside the page");
        let pinned = HashMap::from([(far, i64::MAX / 2)]);
        let read = read_sending(&store, &query, &[far, near, trashed], &page, &pinned).unwrap();

        let (row, messages) = &read[&far];
        let row = row.as_ref().expect("the far Thread is in the view");
        assert_eq!(row.subject, "Thread 2");
        assert_eq!(row.date, i64::MAX / 2, "as new as its fired reminder");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message_id.as_deref(), Some("m2@example.com"));
        let (row, _) = &read[&near];
        assert!(
            row.as_ref() == page.iter().find(|r| r.id == near),
            "the page's row"
        );
        let (row, messages) = &read[&trashed];
        assert!(row.is_none() && messages.is_empty(), "not in the view");
    }
}
