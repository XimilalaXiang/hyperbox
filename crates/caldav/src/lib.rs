//! Hyperbox calendar backend over CalDAV (docs/adr/0016 D5, D8, D9): Fastmail, iCloud, Yahoo
//! and self-hosted servers. Shaped after Evolution's `ECalBackendCalDAV` and Thunderbird's
//! `CalDavCalendar`, as a small API:
//!
//! - [`Discovery`]: from an email address to the account's calendar home (RFC 6764).
//! - [`CalDav::calendars`]: the event calendars of the home.
//! - [`CalDav::changes`]: the read sync of one whole calendar: raw objects (href, etag,
//!   iCalendar text), removed and skipped hrefs and an opaque cursor, page by page.
//! - [`CalDav::put`] and [`CalDav::delete`]: one object written under an etag precondition;
//!   a conflict or a retry after a lost answer comes back with the server's copy (D6).
//! - [`CalDav::scheduling`]: whether the server sends meeting invitations itself (RFC 6638).
//! - `CalendarSource for CalDav`: the engine's calendar source. It lists the calendars and
//!   reads each one in pages (`read.rs`: a window snapshot, then `sync-collection` deltas, or
//!   the ctag and a listing of every object where the server has no `sync-collection`; items
//!   from `hyperbox-ical`), writes whole objects (`change.rs`), and sets the account's
//!   own answer to an invitation (`respond.rs`).
//!
//! The transport is `hyperbox_net::Http` with this crate's limiter: rustls and HTTPS only, a
//! body-size limit per kind of answer, no URL, href, user name or password in an error's text.
//! Discovery follows a redirect only inside the address's site and sends the password only
//! after a 401; a sync follows only a collection's trailing-slash redirect on the same origin.
//! Every server answer is untrusted: the XML reader never panics. Errors are the contract kinds (`error.rs` has the table).
//! Only discovery waits for a 401 before it sends the password. The read sync, the writes and
//! the capability read send it on the first request: their home came from discovery, which
//! confirmed it as HTTPS in the address's site, and every target is on the home's origin.
//! This crate does not store, sleep or retry: the caller saves what it returns. A write is
//! sent once and follows no redirect.

mod calendars;
mod change;
mod dav;
mod discovery;
mod error;
mod href;
mod net;
mod read;
mod respond;
mod scheduling;
mod source;
mod sync;
mod write;
mod xml;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use hyperbox_core::contract::Result;
use reqwest::Url;

pub use calendars::{Calendar, SyncSupport};
pub use dav::{Credentials, PasswordSource};
pub use discovery::{Candidate, Confirmed, Discovery, Found, Quirks, Service, Step};
pub use href::Href;
pub use hyperbox_core::contract::calendar::Scheduling;
pub use net::{Net, Srv, SystemNet};
pub use sync::{Coverage, Cursor, Fetched, Object, Page, Run};
pub use write::{Deleted, Put, Written};

/// One account's calendar home.
pub struct CalDav {
    dav: dav::Dav,
    home: Url,
    quirks: Quirks,
    /// Objects per page of the engine's read.
    page_size: usize,
    /// The account's address, the ORGANIZER of the events it makes (it can differ from the
    /// user name it signs in with).
    address: String,
    /// Who sends invitations and answers, asked before each write until it is known.
    scheduling: OnceLock<Scheduling>,
    /// Collections whose `DAV:supported-report-set` explicitly omitted `DAV:sync-collection`,
    /// keyed by canonical collection path. Skips the doomed `REPORT sync-collection` probe on
    /// snapshots until a later calendar listing advertises support.
    no_sync_collection: Mutex<HashSet<String>>,
}

impl CalDav {
    /// `home` and `quirks` as [`Discovery`] found them (the caller stored them). A home that
    /// is not HTTPS is refused.
    pub fn new(
        net: Arc<dyn Net>,
        credentials: Credentials,
        home: Url,
        quirks: Quirks,
    ) -> Result<Self> {
        if home.scheme() != "https" {
            return Err(error::plain_http());
        }
        Ok(Self {
            dav: dav::Dav::new(net, credentials)?,
            home,
            quirks,
            page_size: sync::BATCH,
            address: String::new(),
            scheduling: OnceLock::new(),
            no_sync_collection: Mutex::new(HashSet::new()),
        })
    }

    /// Objects per page of the engine's read: 100 (one `calendar-multiget`). A test makes the
    /// pages smaller to cut a read between them.
    pub fn with_page_size(mut self, objects: usize) -> Self {
        self.page_size = objects.max(1);
        self
    }

    /// The account's address: an event it organizes is editable also when the user name it
    /// signs in with is another one (a Nextcloud user name, an alias).
    pub fn with_address(mut self, address: &str) -> Self {
        self.address = address.trim().to_owned();
        self
    }

    /// The names of the account in an ORGANIZER: its user name and its address. An empty one
    /// is left out, so an empty ORGANIZER is never the account's own.
    fn me(&self) -> Vec<&str> {
        [self.dav.user(), &self.address]
            .into_iter()
            .filter(|name| !name.trim().is_empty())
            .collect()
    }

    pub(crate) fn record_sync_collection_support(&self, href: &str, supported: bool) {
        let key = collection_key(href);
        let mut unsupported = self
            .no_sync_collection
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if supported {
            unsupported.remove(&key);
        } else {
            unsupported.insert(key);
        }
    }

    pub(crate) fn knows_no_sync_collection(&self, collection: &Url) -> bool {
        let key = collection_key(collection.path());
        self.no_sync_collection
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&key)
    }
}

fn collection_key(path: &str) -> String {
    href::key(path).trim_end_matches('/').to_owned()
}
