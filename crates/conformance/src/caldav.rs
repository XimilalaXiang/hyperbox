//! A fake CalDAV world for `hyperbox-caldav`: named hosts, each a local wiremock server with a
//! small WebDAV state machine, and the DNS records discovery asks for. `FakeCalDav` is the
//! crate's `Net`: it sends each host name to its own server, and an unknown host to a port that
//! refuses (offline). Four layouts are ready: Fastmail, iCloud (a partition host), an old
//! Nextcloud that leaves deletions out of `sync-collection`, and a self-hosted server found by
//! SRV. A collection holds objects with a change log, so
//! `sync-collection` (with expiry and 507 truncation), `calendar-multiget`, `calendar-query`
//! and GET answer as a server does, with the known provider faults switched on per collection
//! ([`ServerQuirks`]). PUT and DELETE check `If-Match` and `If-None-Match` (RFC 7232) and the
//! CalDAV preconditions a server checks (RFC 4791 5.3.2.1). Objects are kept by their
//! percent-decoded name and named with `@` raw in every answer, as Fastmail does. A host can
//! store a write and lose its answer ([`DavState::lose_answers`]), and `OPTIONS` names `calendar-auto-schedule` on a
//! host that schedules (RFC 6638). Every address is example.com or a provider's own domain; every secret
//! is a test value.
//!
//! For the calendar suite, a collection records the engine's reads ([`Read`]): a
//! `sync-collection` starts a snapshot (empty token) or a delta, and a `calendar-multiget` that
//! does not follow a listing starts a later page. Faults act on those reads
//! ([`Collection::fail`], [`Collection::cut`]) or on the next REPORT of a kind
//! ([`Collection::hold`]), or on the next object fetch ([`Collection::vanish`]).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use base64::Engine;
use hyperbox_caldav::{Credentials, Net, Srv};
use hyperbox_core::contract::BoxFuture;
use tokio::sync::Notify;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use crate::calendar_suite::Read;

pub const PASSWORD: &str = "test-app-password";
/// How long an iCloud GET takes; another GET of the collection in that time answers 503.
const GET_TIME: Duration = Duration::from_millis(2);

pub fn credentials(user: &str) -> Credentials {
    Credentials::new(user, PASSWORD)
}

/// One collection on a fake host.
#[derive(Debug, Clone, Default)]
pub struct Collection {
    pub name: Option<String>,
    pub color: Option<String>,
    /// `None`: the server does not send `supported-calendar-component-set`.
    pub components: Option<Vec<&'static str>>,
    /// `None`: the server does not send `current-user-privilege-set`.
    pub privileges: Option<Vec<&'static str>>,
    /// `None`: the server does not send `DAV:supported-report-set`. Each pair is `(prefix, name)`
    /// such as `("d", "sync-collection")` or `("c", "calendar-query")`.
    pub supported_reports: Option<Vec<(&'static str, &'static str)>>,
    pub sync_collection: bool,
    /// Custom `(status, body, content_type)` answer for `REPORT sync-collection`, modeling
    /// servers that return non-WebDAV XML or missing sync tokens for an unsupported REPORT.
    pub sync_response: Option<(u16, String, &'static str)>,
    pub ctag: bool,
    /// By file name (`e1.ics`).
    pub objects: BTreeMap<String, FakeObject>,
    /// File name to the version that deleted it.
    pub tombstones: BTreeMap<String, u64>,
    /// One more for each change; the sync token and the ctag are made from it.
    pub version: u64,
    /// A sync token older than this version is refused with `DAV:valid-sync-token`.
    pub oldest_token: u64,
    /// At most this many changes per sync-collection answer; the rest after a 507.
    pub sync_limit: Option<usize>,
    /// At most this many objects in a PROPFIND Depth 1, then a 507 for the collection.
    pub listing_limit: Option<usize>,
    /// A PROPFIND Depth 1 of the collection answers 403.
    pub listing_refused: bool,
    /// A PROPFIND Depth 1 of the collection answers this status (a 400, a proxy's 504).
    pub listing_status: Option<u16>,
    /// A PROPFIND Depth 1 of the collection names only the collection, with no 507 (a server
    /// that reads Depth 1 as Depth 0).
    pub listing_empty: bool,
    /// A PUT of a new object when the collection holds this many answers 507 (the account is
    /// full).
    pub max_objects: Option<usize>,
    /// A multiget answers only this many hrefs and says nothing of the rest.
    pub multiget_limit: Option<usize>,
    /// A multiget answer carries a 507: the server cut it short.
    pub multiget_cut: bool,
    /// An expired token gets this status with a proxy's HTML page instead of 403 with
    /// `DAV:valid-sync-token`.
    pub expired_status: Option<u16>,
    /// Object hrefs are written on another host.
    pub foreign_hrefs: bool,
    /// Objects sync-collection never names (Nextcloud: "initial truncated sync can lose
    /// objects"). A PROPFIND listing still has them.
    pub sync_hides: Vec<String>,
    /// Every sync-collection answers 507 with a new token: the changes never end.
    pub truncates_forever: bool,
    pub quirks: ServerQuirks,
    /// The engine's reads, in order.
    pub reads: Vec<Read>,
    /// After this many more reads, the next `times` reads answer 503.
    pub fail: Option<(usize, usize)>,
    /// After this many more reads, the next read is answered an hour later; the notify fires
    /// when it comes.
    pub cut: Option<(usize, Arc<Notify>)>,
    /// The next REPORT of this kind (`calendar-multiget`) is answered an hour later; the
    /// notify fires when it comes.
    pub hold: Option<(&'static str, Arc<Notify>)>,
    /// These objects are deleted when the next `calendar-multiget` or GET comes: a change
    /// between the listing and the fetch.
    pub vanish: Vec<String>,
    /// The account lost the calendar (iCloud): a GET of an object and a PROPFIND of the
    /// collection answer 403, a PROPFIND of an object 404. Its `sync-collection` still answers.
    pub revoked: bool,
    /// The kind of the last REPORT.
    last_report: String,
    /// Answers given to `truncates_forever`.
    rounds: u64,
    /// iCloud: until then a GET is in flight.
    get_until: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeObject {
    pub etag: String,
    pub ics: String,
    /// The version that wrote it.
    pub version: u64,
    /// RFC 5545 UTC start and end, for `calendar-query`.
    pub span: (String, String),
    /// The server lists it but will not give it: 403 to a GET, no data in a multiget.
    pub forbidden: bool,
    /// A GET of it always answers 500.
    pub fails: bool,
}

/// Faults of real servers (docs/providers/fastmail-caldav.md).
#[derive(Debug, Clone, Copy, Default)]
pub struct ServerQuirks {
    /// The collection sends a sync token, but the REPORT answers 501.
    pub no_sync_report: bool,
    /// Old Nextcloud: a deletion never shows in a sync-collection.
    pub misses_deletions: bool,
    /// Cyrus (Fastmail, Yahoo): a multiget leaves out an href that is gone.
    pub multiget_omits_missing: bool,
    /// iCloud: a multiget fails, one GET at a time (a second one in flight answers 503), a GET
    /// of an object that is gone answers 403, a PUT answers without an `ETag`, and a
    /// `calendar-query` with a UID `text-match` answers 412.
    pub icloud: bool,
    /// A PUT stores the text with a property of the server's own added, and still answers with
    /// an `ETag` (Google, old DAViCal and SOGo).
    pub rewrites: bool,
    /// A new object is stored under the server's own name (`server-<version>.ics`), named in the
    /// 201's `Location` (RFC 4791 5.3.2).
    pub renames_new: bool,
    /// Every etag is weak (`W/"…"`).
    pub weak_etags: bool,
    /// A `no-uid-conflict` body names no href.
    pub bare_uid_conflict: bool,
}

/// A small VEVENT with CRLF line ends.
pub fn event(uid: &str, summary: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//example.com//fake//EN\r\nBEGIN:VEVENT\r\n\
UID:{uid}\r\nDTSTAMP:20261118T090000Z\r\nDTSTART:20261120T090000Z\r\n\
DTEND:20261120T100000Z\r\nSUMMARY:{summary}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

impl Collection {
    /// A writable event calendar with sync-collection and a ctag, as Fastmail serves one.
    pub fn events(name: &str) -> Self {
        Self {
            name: Some(name.into()),
            color: Some("#3A87ADFF".into()),
            components: Some(vec!["VEVENT"]),
            privileges: Some(vec!["read", "write", "write-properties", "write-content"]),
            sync_collection: true,
            ctag: true,
            ..Self::default()
        }
    }

    /// Writes an object that `calendar-query` finds in November 2026.
    pub fn put(&mut self, name: &str, ics: &str) {
        self.put_at(name, ics, "20261120T090000Z", "20261120T100000Z");
    }

    /// The object's text and etag.
    pub fn object(&self, name: &str) -> Option<(String, String)> {
        self.objects
            .get(name)
            .map(|o| (o.ics.clone(), o.etag.clone()))
    }

    /// The names of the objects whose UID is `uid`.
    pub fn named(&self, uid: &str) -> Vec<String> {
        self.objects
            .iter()
            .filter(|(_, o)| uid_of(&o.ics) == Some(uid))
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub fn put_at(&mut self, name: &str, ics: &str, start: &str, end: &str) {
        self.version += 1;
        self.tombstones.remove(name);
        self.objects.insert(
            name.into(),
            FakeObject {
                etag: if self.quirks.weak_etags {
                    format!("W/\"{name}-{}\"", self.version)
                } else {
                    format!("\"{name}-{}\"", self.version)
                },
                ics: ics.into(),
                version: self.version,
                span: (start.into(), end.into()),
                forbidden: false,
                fails: false,
            },
        );
    }

    pub fn delete(&mut self, name: &str) {
        if self.objects.remove(name).is_some() {
            self.version += 1;
            self.tombstones.insert(name.into(), self.version);
        }
    }

    /// The sync token of the current version.
    pub fn token(&self) -> String {
        token(self.version)
    }

    /// Writes `<uid>.ics`, a timed event from `start_ms` for an hour.
    pub fn put_event(&mut self, uid: &str, summary: &str, start_ms: i64) {
        let (start, end) = (utc(start_ms), utc(start_ms + 3_600_000));
        let ics = format!(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//example.com//fake//EN\r\nBEGIN:VEVENT\r\n\
UID:{uid}\r\nDTSTAMP:20261118T090000Z\r\nDTSTART:{start}\r\nDTEND:{end}\r\n\
SUMMARY:{summary}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        self.put_at(&format!("{uid}.ics"), &ics, &start, &end);
    }

    /// Every sync token given so far is refused from now on.
    pub fn expire_tokens(&mut self) {
        self.version += 1;
        self.oldest_token = self.version;
    }

    /// Records one REPORT. `Err`: the fault to answer with instead; `Ok(Some)`: answer an hour
    /// later and fire the notify.
    // A test fake: the large error is the response it answers with.
    #[allow(clippy::result_large_err)]
    fn read(&mut self, kind: &str) -> Result<Option<Arc<Notify>>, ResponseTemplate> {
        let read = match kind {
            "sync-collection-empty" => Some(Read::Snapshot),
            "sync-collection" => Some(Read::Delta),
            "calendar-multiget"
                if !matches!(
                    self.last_report.as_str(),
                    "sync-collection" | "sync-collection-empty" | "calendar-query"
                ) =>
            {
                Some(Read::Next)
            }
            _ => None,
        };
        self.last_report = kind.to_owned();
        if kind == "calendar-multiget" {
            for name in std::mem::take(&mut self.vanish) {
                self.delete(&name);
            }
        }
        if let Some((held, notify)) = self.hold.take() {
            if kind.starts_with(held) {
                return Ok(Some(notify));
            }
            self.hold = Some((held, notify));
        }
        if read.is_none() {
            return Ok(None);
        }
        self.reads.extend(read);
        match self.fail {
            Some((0, times)) => {
                self.fail = (times > 1).then_some((0, times - 1));
                return Err(ResponseTemplate::new(503));
            }
            Some((reads, times)) => self.fail = Some((reads - 1, times)),
            None => {}
        }
        Ok(match self.cut.take() {
            Some((0, notify)) => Some(notify),
            Some((n, notify)) => {
                self.cut = Some((n - 1, notify));
                None
            }
            None => None,
        })
    }
}

/// RFC 5545 UTC date-time.
fn utc(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms)
        .expect("a time in range")
        .strftime("%Y%m%dT%H%M%SZ")
        .to_string()
}

fn token(version: u64) -> String {
    format!("https://example.com/ns/sync/{version}")
}

/// What one fake host serves. Paths end with `/`.
#[derive(Debug, Default)]
pub struct DavState {
    pub user: String,
    /// Paths that answer `current-user-principal` (the root, a `.well-known` target).
    pub contexts: Vec<String>,
    /// The principal's href as the server writes it.
    pub principal: Option<String>,
    /// The `calendar-home-set` href as the server writes it (iCloud: an absolute URL on the
    /// partition host).
    pub home_href: Option<String>,
    /// The home's path when this host serves it.
    pub home: Option<String>,
    /// By their name below the home (`personal/`).
    pub collections: BTreeMap<String, Collection>,
    /// Path to `Location`, answered with 301.
    pub redirects: HashMap<String, String>,
    /// The next answers, whatever the request: (status, `Retry-After`).
    pub faults: VecDeque<(u16, Option<&'static str>)>,
    /// Paths that answer 200 with an HTML page (a web host).
    pub pages: Vec<String>,
    /// A collection or home path without its trailing slash answers 301 to the path with it.
    pub slash_redirects: bool,
    /// The next this many PUTs and DELETEs are applied, and then the connection closes before
    /// any status line: the client never learns that they were stored.
    pub lose_answers: usize,
    /// The next PUT or DELETE is applied, then its answer waits: the first sender says it
    /// arrived, and the answer goes when the second one sends.
    pub write_gate: Option<(std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>)>,
    /// `OPTIONS` names `calendar-auto-schedule` (RFC 6638).
    pub auto_schedule: bool,
    /// `OPTIONS` answers 403: who schedules stays unknown.
    pub options_refused: bool,
    /// The principal has a `schedule-outbox-URL`. With `auto_schedule`, the server sends
    /// meeting invitations itself.
    pub outbox: bool,
    /// The OAuth access token that opens the host (`Bearer`) instead of the password.
    pub bearer: Option<String>,
}

struct Host {
    server: MockServer,
    state: Arc<Mutex<DavState>>,
}

pub struct FakeCalDav {
    hosts: HashMap<String, Host>,
    srv: HashMap<String, Vec<Srv>>,
    txt: HashMap<String, Vec<String>>,
    /// The next request to a host whose path ends so goes to this origin (host, path end,
    /// origin): [`FakeCalDav::cut_after_status`].
    cuts: Mutex<Vec<(String, String, String)>>,
}

/// Where an unknown host goes: a connection to port 0 is refused at once. A port that was
/// free a moment ago could be taken by another test's server.
const CLOSED: &str = "http://127.0.0.1:0";

impl FakeCalDav {
    pub fn new() -> Self {
        Self {
            hosts: HashMap::new(),
            srv: HashMap::new(),
            txt: HashMap::new(),
            cuts: Mutex::new(Vec::new()),
        }
    }

    /// Fastmail: `caldav.fastmail.com` serves the principal and the home (Cyrus: a multiget
    /// leaves out a missing href); `fastmail.com` sends `.well-known/caldav` to the CalDAV
    /// host, a redirect to another host.
    pub async fn fastmail(user: &str) -> Self {
        let mut fake = Self::new();
        let principal = format!("/dav/principals/user/{user}/");
        let home = format!("/dav/calendars/user/{user}/");
        fake.host(
            "caldav.fastmail.com",
            DavState {
                user: user.into(),
                contexts: vec!["/".into()],
                principal: Some(principal),
                home_href: Some(home.clone()),
                home: Some(home),
                collections: provider_calendars(ServerQuirks {
                    multiget_omits_missing: true,
                    ..ServerQuirks::default()
                }),
                auto_schedule: true,
                outbox: true,
                ..DavState::default()
            },
        )
        .await;
        fake.host(
            "fastmail.com",
            DavState {
                user: user.into(),
                redirects: HashMap::from([(
                    "/.well-known/caldav/".into(),
                    "https://caldav.fastmail.com/".into(),
                )]),
                ..DavState::default()
            },
        )
        .await;
        fake
    }

    /// iCloud: `caldav.icloud.com` serves the principal; its home is on the partition host
    /// `p34-caldav.icloud.com`, which serves the principal too, whose multiget fails, whose GET
    /// of a missing object is 403 and whose PUT answers without an `ETag`.
    pub async fn icloud(user: &str) -> Self {
        let mut fake = Self::new();
        fake.host(
            "caldav.icloud.com",
            DavState {
                user: user.into(),
                contexts: vec!["/".into()],
                principal: Some("/123456/principal/".into()),
                home_href: Some("https://p34-caldav.icloud.com:443/123456/calendars/".into()),
                ..DavState::default()
            },
        )
        .await;
        fake.host(
            "p34-caldav.icloud.com",
            DavState {
                user: user.into(),
                principal: Some("/123456/principal/".into()),
                home_href: Some("/123456/calendars/".into()),
                home: Some("/123456/calendars/".into()),
                collections: provider_calendars(ServerQuirks {
                    icloud: true,
                    ..ServerQuirks::default()
                }),
                auto_schedule: true,
                outbox: true,
                ..DavState::default()
            },
        )
        .await;
        fake
    }

    /// An old Nextcloud: `cloud.example.com` serves the principal and the home, and its
    /// `sync-collection` never names a deletion.
    pub async fn nextcloud(user: &str) -> Self {
        let mut fake = Self::new();
        fake.host(
            "cloud.example.com",
            DavState {
                user: user.into(),
                contexts: vec!["/remote.php/dav/".into()],
                principal: Some("/remote.php/dav/principals/users/lina/".into()),
                home_href: Some("/remote.php/dav/calendars/lina/".into()),
                home: Some("/remote.php/dav/calendars/lina/".into()),
                collections: provider_calendars(ServerQuirks {
                    misses_deletions: true,
                    ..ServerQuirks::default()
                }),
                ..DavState::default()
            },
        )
        .await;
        fake
    }

    /// A self-hosted server: SRV `_caldavs._tcp.example.com` points at `dav.example.com:8443`
    /// with TXT `path=/dav/`.
    pub async fn self_hosted(user: &str) -> Self {
        let mut fake = Self::new();
        fake.dns_srv("_caldavs._tcp.example.com", 0, 0, 8443, "dav.example.com");
        fake.dns_txt("_caldavs._tcp.example.com", "path=/dav/");
        fake.host(
            "dav.example.com",
            DavState {
                user: user.into(),
                contexts: vec!["/dav/".into()],
                principal: Some("/dav/principals/lina/".into()),
                home_href: Some("/dav/calendars/lina/".into()),
                home: Some("/dav/calendars/lina/".into()),
                collections: BTreeMap::from([(
                    "personal/".into(),
                    Collection {
                        // Radicale sends neither a privilege set nor a ctag.
                        privileges: None,
                        ctag: false,
                        color: None,
                        name: None,
                        ..Collection::events("")
                    },
                )]),
                ..DavState::default()
            },
        )
        .await;
        fake
    }

    /// Adds a host with its state.
    pub async fn host(&mut self, name: &str, state: DavState) {
        let server = MockServer::start().await;
        let state = Arc::new(Mutex::new(state));
        Mock::given(wiremock::matchers::any())
            .respond_with(Responder(Arc::clone(&state)))
            .mount(&server)
            .await;
        self.hosts.insert(name.into(), Host { server, state });
    }

    pub fn dns_srv(&mut self, name: &str, priority: u16, weight: u16, port: u16, target: &str) {
        self.srv.entry(name.into()).or_default().push(Srv {
            priority,
            weight,
            port,
            target: target.into(),
        });
    }

    pub fn dns_txt(&mut self, name: &str, text: &str) {
        self.txt.entry(name.into()).or_default().push(text.into());
    }

    pub fn state(&self, host: &str) -> MutexGuard<'_, DavState> {
        self.hosts[host].state.lock().unwrap()
    }

    /// Changes one collection of a host (`personal/`).
    pub fn edit<R>(&self, host: &str, collection: &str, f: impl FnOnce(&mut Collection) -> R) -> R {
        let mut state = self.state(host);
        f(state
            .collections
            .get_mut(collection)
            .expect("a collection of this host"))
    }

    /// The requests a host got, as `METHOD /path`, and `REPORT kind /path` for a REPORT.
    pub async fn requests(&self, host: &str) -> Vec<String> {
        self.hosts[host]
            .server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|r| match r.method.as_str() {
                "REPORT" => format!("REPORT {} {}", report(&r.body).kind, r.url.path()),
                method => format!("{method} {}", r.url.path()),
            })
            .collect()
    }

    /// For each request a host got: the value of the header `name`.
    pub async fn header(&self, host: &str, name: &str) -> Vec<Option<String>> {
        self.hosts[host]
            .server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|r| {
                r.headers
                    .get(name)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
            })
            .collect()
    }

    /// For each request a host got: whether it carried a password.
    pub async fn authorizations(&self, host: &str) -> Vec<bool> {
        self.hosts[host]
            .server
            .received_requests()
            .await
            .unwrap_or_default()
            .iter()
            .map(|r| r.headers.contains_key("authorization"))
            .collect()
    }

    /// The next request to `host` whose path ends with `end` (`e1.ics`) reaches the host and
    /// is answered as usual, but its answer is cut after the status line and headers: the
    /// `Content-Length` promises a body that never comes (a 204 goes as a 200, which has a
    /// body). A 2xx write is stored, and the client gets an error, not the answer. wiremock cannot cut there, so a one-request server in
    /// front of the host does it.
    pub async fn cut_after_status(&self, host: &str, end: &str) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a local port");
        let origin = format!("http://{}", listener.local_addr().expect("a local address"));
        let target = *self.hosts[host].server.address();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            let Some(request) = read_message(&mut client, true).await else {
                return;
            };
            let Ok(mut server) = tokio::net::TcpStream::connect(target).await else {
                return;
            };
            if server.write_all(&request).await.is_err() {
                return;
            }
            let Some(answer) = read_message(&mut server, false).await else {
                return;
            };
            // A 204 has no body to cut: it goes as a 200, which a server may send too.
            let head = String::from_utf8_lossy(&answer).replacen(" 204 ", " 200 ", 1);
            let mut cut = String::new();
            for line in head.split("\r\n").filter(|l| !l.is_empty()) {
                let name = line
                    .split(':')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if name != "content-length" && name != "transfer-encoding" {
                    cut.push_str(line);
                    cut.push_str("\r\n");
                }
            }
            cut.push_str("Content-Length: 64\r\n\r\ncut");
            let _ = client.write_all(cut.as_bytes()).await;
            let mut rest = [0u8; 1];
            // Hold the connection until the client gives up on the body.
            let _ = tokio::time::timeout(Duration::from_secs(5), client.read(&mut rest)).await;
        });
        self.cuts
            .lock()
            .unwrap()
            .push((host.to_owned(), end.to_owned(), origin));
    }

    /// Forgets the requests so far.
    pub async fn forget_requests(&self, host: &str) {
        self.hosts[host].server.reset().await;
        let state = Arc::clone(&self.hosts[host].state);
        Mock::given(wiremock::matchers::any())
            .respond_with(Responder(state))
            .mount(&self.hosts[host].server)
            .await;
    }
}

impl Default for FakeCalDav {
    fn default() -> Self {
        Self::new()
    }
}

impl Net for FakeCalDav {
    fn srv<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Vec<Srv>> {
        Box::pin(async move { self.srv.get(name).cloned().unwrap_or_default() })
    }

    fn txt<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move { self.txt.get(name).cloned().unwrap_or_default() })
    }

    fn plain_http(&self) -> bool {
        true
    }

    fn route(&self, url: &reqwest::Url) -> reqwest::Url {
        let host = url.host_str().unwrap_or_default();
        let cut = {
            let mut cuts = self.cuts.lock().unwrap();
            let at = (cuts.iter()).position(|(h, end, _)| h == host && url.path().ends_with(end));
            at.map(|at| cuts.remove(at).2)
        };
        let origin = cut.unwrap_or_else(|| {
            self.hosts
                .get(host)
                .map_or(CLOSED.to_owned(), |h| h.server.uri())
        });
        let mut routed = reqwest::Url::parse(&origin).expect("a local server URL");
        routed.set_path(url.path());
        routed.set_query(url.query());
        routed
    }
}

/// An event calendar, a read-only one, a task list and one with no component set.
fn provider_calendars(quirks: ServerQuirks) -> BTreeMap<String, Collection> {
    let mut calendars = BTreeMap::new();
    calendars.insert(
        "personal/".to_string(),
        Collection::events("Personal & family"),
    );
    calendars.insert(
        "holidays/".to_string(),
        Collection {
            color: Some("#E6C800".into()),
            privileges: Some(vec!["read", "read-free-busy"]),
            sync_collection: false,
            ..Collection::events("Holidays")
        },
    );
    calendars.insert(
        "tasks/".to_string(),
        Collection {
            components: Some(vec!["VTODO"]),
            ..Collection::events("Tasks")
        },
    );
    calendars.insert(
        "shared/".to_string(),
        Collection {
            components: None,
            privileges: Some(vec!["all"]),
            ..Collection::events("Shared")
        },
    );
    for calendar in calendars.values_mut() {
        calendar.quirks = quirks;
    }
    calendars
}

struct Responder(Arc<Mutex<DavState>>);

impl Respond for Responder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let mut state = self.0.lock().unwrap();
        if let Some((status, retry_after)) = state.faults.pop_front() {
            let answer = ResponseTemplate::new(status);
            return match retry_after {
                Some(seconds) => answer.insert_header("Retry-After", seconds),
                None => answer,
            };
        }
        let raw = request.url.path();
        let path = slash(raw);
        // A web host redirects and serves pages without asking who you are.
        if let Some(location) = state.redirects.get(&path) {
            return ResponseTemplate::new(301).insert_header("Location", location.as_str());
        }
        if state.pages.contains(&path) {
            return ResponseTemplate::new(200)
                .set_body_raw("<!doctype html><title>Welcome</title>", "text/html");
        }
        if !authorized(&state, request) {
            return ResponseTemplate::new(401)
                .insert_header("WWW-Authenticate", "Basic realm=\"fake\"");
        }
        let collection_path =
            state.home.as_deref() == Some(path.as_str()) || collection_of(&state, &path).is_some();
        if state.slash_redirects && collection_path && !raw.ends_with('/') {
            return ResponseTemplate::new(301).insert_header("Location", path.as_str());
        }
        match request.method.as_str() {
            "PUT" | "DELETE" => {
                let answer = write(&mut state, request);
                if state.lose_answers > 0 && answer.success() {
                    state.lose_answers -= 1;
                    return lost(answer);
                }
                if let Some((arrived, go)) = state.write_gate.take() {
                    drop(state);
                    let _ = arrived.send(());
                    let _ = go.recv();
                }
                answer.template()
            }
            "OPTIONS" if state.options_refused => ResponseTemplate::new(403),
            "OPTIONS" => options(&state),
            "PROPFIND" if object_of(&state, raw).is_some() => propfind_object(&state, raw),
            "PROPFIND" => propfind(&state, &path, depth(request)),
            "REPORT" => {
                let asked = report(&request.body);
                let Some(collection) = collection_of_mut(&mut state, &path) else {
                    return ResponseTemplate::new(404);
                };
                let kind = match asked.kind.as_str() {
                    "sync-collection" if asked.token.is_empty() => "sync-collection-empty",
                    kind => kind,
                };
                let hold = match collection.read(kind) {
                    Ok(hold) => hold,
                    Err(fault) => return fault,
                };
                if collection.truncates_forever && asked.kind == "sync-collection" {
                    collection.rounds += 1;
                }
                let answer = answer_report(collection, &path, &asked);
                match hold {
                    Some(notify) => {
                        notify.notify_one();
                        answer.set_delay(Duration::from_secs(3600))
                    }
                    None => answer,
                }
            }
            "GET" => get(&mut state, request.url.path()),
            _ => ResponseTemplate::new(405),
        }
    }
}

fn authorized(state: &DavState, request: &Request) -> bool {
    let expected = match &state.bearer {
        Some(token) => format!("Bearer {token}"),
        None => format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(format!("{}:{PASSWORD}", state.user))
        ),
    };
    request
        .headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == expected)
}

fn depth(request: &Request) -> u8 {
    match request.headers.get("depth").and_then(|v| v.to_str().ok()) {
        Some("0") => 0,
        _ => 1,
    }
}

fn slash(path: &str) -> String {
    if path.ends_with('/') {
        path.into()
    } else {
        format!("{path}/")
    }
}

fn propfind(state: &DavState, path: &str, depth: u8) -> ResponseTemplate {
    let principal_path = state.principal.as_deref().map(slash);
    let mut responses = Vec::new();
    if state.contexts.iter().any(|c| c == path) {
        responses.push(response(path, &principal_props(state), &[]));
    } else if principal_path.as_deref() == Some(path) {
        let mut props = principal_props(state);
        if let Some(home) = &state.home_href {
            props.push_str(&format!(
                "<c:calendar-home-set><d:href>{}</d:href></c:calendar-home-set>",
                esc(home)
            ));
        }
        if state.outbox {
            props.push_str(&format!(
                "<c:schedule-outbox-URL><d:href>{path}outbox/</d:href></c:schedule-outbox-URL>"
            ));
        }
        responses.push(response(path, &props, &[]));
    } else if state.home.as_deref() == Some(path) {
        responses.push(response(
            path,
            &format!(
                "<d:resourcetype><d:collection/></d:resourcetype>{}",
                principal_props(state)
            ),
            &["c:calendar-home-set"],
        ));
        if depth == 1 {
            responses.push(response(
                &format!("{path}inbox/"),
                "<d:resourcetype><d:collection/><c:schedule-inbox/></d:resourcetype>",
                &[],
            ));
            for (name, collection) in &state.collections {
                // A name with a scheme is written as an absolute href.
                let href = if name.contains("://") {
                    name.clone()
                } else {
                    format!("{path}{name}")
                };
                responses.push(collection_response(&href, collection));
            }
        }
    } else if let Some(collection) = collection_of(state, path) {
        if collection.revoked || (depth == 1 && collection.listing_refused) {
            return ResponseTemplate::new(403);
        }
        if let (1, Some(status)) = (depth, collection.listing_status) {
            return ResponseTemplate::new(status);
        }
        responses.push(collection_response(path, collection));
        if depth == 1 && !collection.listing_empty {
            let limit = collection.listing_limit.unwrap_or(usize::MAX);
            if collection.objects.len() > limit {
                responses.push(status_response(path, "507 Insufficient Storage"));
            }
            for (name, object) in collection.objects.iter().take(limit) {
                responses.push(response(
                    &object_href(collection, path, name),
                    &format!(
                        "<d:resourcetype/><d:getetag>{}</d:getetag>",
                        esc(&object.etag)
                    ),
                    &[],
                ));
            }
        }
    } else {
        return ResponseTemplate::new(404);
    }
    multistatus(&responses.concat())
}

fn principal_props(state: &DavState) -> String {
    state
        .principal
        .as_ref()
        .map(|p| {
            format!(
                "<d:current-user-principal><d:href>{}</d:href></d:current-user-principal>",
                esc(p)
            )
        })
        .unwrap_or_default()
}

fn collection_response(href: &str, c: &Collection) -> String {
    let mut found = String::from("<d:resourcetype><d:collection/><c:calendar/></d:resourcetype>");
    let mut missing = Vec::new();
    match &c.name {
        Some(name) => found.push_str(&format!("<d:displayname>{}</d:displayname>", esc(name))),
        None => missing.push("d:displayname"),
    }
    match &c.color {
        Some(color) => found.push_str(&format!("<a:calendar-color>{color}</a:calendar-color>")),
        None => missing.push("a:calendar-color"),
    }
    match &c.components {
        Some(components) => {
            found.push_str("<c:supported-calendar-component-set>");
            for comp in components {
                found.push_str(&format!("<c:comp name=\"{comp}\"/>"));
            }
            found.push_str("</c:supported-calendar-component-set>");
        }
        None => missing.push("c:supported-calendar-component-set"),
    }
    match &c.privileges {
        Some(privileges) => {
            found.push_str("<d:current-user-privilege-set>");
            for p in privileges {
                found.push_str(&format!("<d:privilege><d:{p}/></d:privilege>"));
            }
            found.push_str("</d:current-user-privilege-set>");
        }
        None => missing.push("d:current-user-privilege-set"),
    }
    if let Some(reports) = &c.supported_reports {
        found.push_str("<d:supported-report-set>");
        for (ns, name) in reports {
            found.push_str(&format!(
                "<d:supported-report><d:report><{ns}:{name}/></d:report></d:supported-report>"
            ));
        }
        found.push_str("</d:supported-report-set>");
    }
    if c.sync_collection {
        found.push_str(&format!("<d:sync-token>{}</d:sync-token>", c.token()));
    } else {
        missing.push("d:sync-token");
    }
    if c.ctag {
        found.push_str(&format!("<cs:getctag>ctag-{}</cs:getctag>", c.version));
    } else {
        missing.push("cs:getctag");
    }
    response(href, &found, &missing)
}

/// One `DAV:response`: the found properties under 200, the missing ones under 404.
fn response(href: &str, found: &str, missing: &[&str]) -> String {
    let mut out = format!(
        "<d:response><d:href>{}</d:href><d:propstat><d:prop>{found}</d:prop>\
<d:status>HTTP/1.1 200 OK</d:status></d:propstat>",
        esc(href)
    );
    if !missing.is_empty() {
        out.push_str("<d:propstat><d:prop>");
        for name in missing {
            out.push_str(&format!("<{name}/>"));
        }
        out.push_str("</d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat>");
    }
    out.push_str("</d:response>");
    out
}

fn multistatus(responses: &str) -> ResponseTemplate {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
<d:multistatus xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\" \
xmlns:cs=\"http://calendarserver.org/ns/\" xmlns:a=\"http://apple.com/ns/ical/\">{responses}</d:multistatus>"
    );
    ResponseTemplate::new(207).set_body_raw(body, "application/xml; charset=utf-8")
}

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn collection_of<'a>(state: &'a DavState, path: &str) -> Option<&'a Collection> {
    let name = path.strip_prefix(state.home.as_deref()?)?;
    state.collections.get(name)
}

fn collection_of_mut<'a>(state: &'a mut DavState, path: &str) -> Option<&'a mut Collection> {
    let name = path.strip_prefix(state.home.as_deref()?)?.to_owned();
    state.collections.get_mut(&name)
}

/// The collection and the object name (percent-decoded) of an object path.
fn object_of<'a>(state: &'a DavState, path: &str) -> Option<(&'a Collection, String)> {
    let (collection, name) = path.rsplit_once('/')?;
    if name.is_empty() {
        return None;
    }
    Some((
        collection_of(state, &format!("{collection}/"))?,
        decode(name),
    ))
}

/// A percent-decoded name: a server reads `%40` and `@` as one name.
fn decode(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|_| bytes[i] == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A PROPFIND of one object: its etag, or 404.
fn propfind_object(state: &DavState, path: &str) -> ResponseTemplate {
    let Some((collection, name)) = object_of(state, path) else {
        return ResponseTemplate::new(404);
    };
    match collection.objects.get(&name) {
        Some(_) if collection.revoked => ResponseTemplate::new(404),
        Some(object) => multistatus(&response(
            path,
            &format!("<d:getetag>{}</d:getetag>", esc(&object.etag)),
            &[],
        )),
        None => ResponseTemplate::new(404),
    }
}

/// An object's href, on another host when the collection says so.
fn object_href(c: &Collection, path: &str, name: &str) -> String {
    if c.foreign_hrefs {
        format!("https://other.example.net{path}{name}")
    } else {
        format!("{path}{name}")
    }
}

fn get(state: &mut DavState, path: &str) -> ResponseTemplate {
    let Some((folder, name)) = path.rsplit_once('/').filter(|(_, name)| !name.is_empty()) else {
        return ResponseTemplate::new(404);
    };
    let name = decode(name);
    let Some(collection) = collection_of_mut(state, &format!("{folder}/")) else {
        return ResponseTemplate::new(404);
    };
    for gone in std::mem::take(&mut collection.vanish) {
        collection.delete(&gone);
    }
    if !collection.quirks.icloud {
        return get_object(collection, &name);
    }
    let now = Instant::now();
    if collection.get_until.is_some_and(|until| now < until) {
        return ResponseTemplate::new(503);
    }
    collection.get_until = Some(now + GET_TIME);
    get_object(collection, &name).set_delay(GET_TIME)
}

fn get_object(collection: &Collection, name: &str) -> ResponseTemplate {
    match collection.objects.get(name) {
        Some(_) if collection.revoked => ResponseTemplate::new(403),
        Some(object) if object.forbidden => ResponseTemplate::new(403),
        Some(object) if object.fails => ResponseTemplate::new(500),
        Some(object) => ResponseTemplate::new(200)
            .insert_header("ETag", object.etag.as_str())
            .set_body_raw(object.ics.clone(), "text/calendar; charset=utf-8"),
        None if collection.quirks.icloud => ResponseTemplate::new(403),
        None => ResponseTemplate::new(404),
    }
}

/// What a REPORT body asks: its root element and the values the fake reads.
#[derive(Debug, Default)]
struct Report {
    kind: String,
    token: String,
    hrefs: Vec<String>,
    range: Option<(String, String)>,
    /// A `calendar-query`'s UID `text-match`.
    uid: Option<String>,
}

fn report(body: &[u8]) -> Report {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(body);
    let mut out = Report::default();
    let mut inside = String::new();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                if out.kind.is_empty() {
                    out.kind = name.clone();
                }
                if name == "time-range" {
                    let attr = |key: &[u8]| {
                        e.try_get_attribute(key)
                            .ok()
                            .flatten()
                            .and_then(|a| a.unescape_value().ok())
                            .map(|v| v.into_owned())
                            .unwrap_or_default()
                    };
                    out.range = Some((attr(b"start"), attr(b"end")));
                }
                inside = name;
            }
            Ok(Event::Text(t)) => {
                let text = t
                    .xml10_content()
                    .map(|t| t.into_owned())
                    .unwrap_or_default();
                match inside.as_str() {
                    "sync-token" => out.token.push_str(&text),
                    "href" => out.hrefs.push(text),
                    "text-match" => out.uid.get_or_insert_default().push_str(&text),
                    _ => {}
                }
            }
            Ok(Event::End(_)) => inside.clear(),
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
        buf.clear();
    }
    out
}

fn answer_report(collection: &Collection, path: &str, request: &Report) -> ResponseTemplate {
    match request.kind.as_str() {
        "sync-collection" => sync_collection(collection, path, &request.token),
        "calendar-multiget" => multiget(collection, path, &request.hrefs),
        "calendar-query" => match (&request.uid, &request.range) {
            (Some(_), _) if collection.quirks.icloud => ResponseTemplate::new(412),
            (Some(uid), _) => uid_query(collection, path, uid),
            (None, Some((start, end))) => calendar_query(collection, path, start, end),
            (None, None) => ResponseTemplate::new(400),
        },
        _ => ResponseTemplate::new(403),
    }
}

fn sync_collection(c: &Collection, path: &str, sent: &str) -> ResponseTemplate {
    if let Some((status, body, content_type)) = &c.sync_response {
        return ResponseTemplate::new(*status).set_body_raw(body.clone(), content_type);
    }
    if !c.sync_collection || c.quirks.no_sync_report {
        return ResponseTemplate::new(501);
    }
    if c.truncates_forever {
        return multistatus(&format!(
            "{}<d:sync-token>https://example.com/ns/sync/endless-{}</d:sync-token>",
            status_response(path, "507 Insufficient Storage"),
            c.rounds
        ));
    }
    let since = if sent.is_empty() {
        Some(0)
    } else {
        sent.strip_prefix("https://example.com/ns/sync/")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v >= c.oldest_token && *v <= c.version)
    };
    let Some(since) = since else {
        if let Some(status) = c.expired_status {
            return ResponseTemplate::new(status).set_body_raw(
                "<html><body><h1>Precondition Failed</h1></body></html>",
                "text/html",
            );
        }
        return ResponseTemplate::new(403).set_body_raw(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><d:error xmlns:d=\"DAV:\"><d:valid-sync-token/></d:error>",
            "application/xml; charset=utf-8",
        );
    };
    // (version, name, still there)
    let mut changes: Vec<(u64, &str, bool)> = c
        .objects
        .iter()
        .filter(|(_, o)| o.version > since)
        .map(|(n, o)| (o.version, n.as_str(), true))
        .collect();
    if !sent.is_empty() && !c.quirks.misses_deletions {
        changes.extend(
            c.tombstones
                .iter()
                .filter(|(_, v)| **v > since)
                .map(|(n, v)| (*v, n.as_str(), false)),
        );
    }
    changes.sort();
    changes.retain(|(_, name, _)| !c.sync_hides.iter().any(|h| h == name));
    let mut version = c.version;
    let mut truncated = false;
    if let Some(limit) = c.sync_limit
        && changes.len() > limit
    {
        changes.truncate(limit);
        version = changes.last().map_or(since, |(v, _, _)| *v);
        truncated = true;
    }
    let mut out = String::new();
    for (_, name, present) in changes {
        let href = object_href(c, path, name);
        if present {
            let etag = &c.objects[name].etag;
            out.push_str(&response(
                &href,
                &format!("<d:getetag>{}</d:getetag>", esc(etag)),
                &[],
            ));
        } else {
            out.push_str(&status_response(&href, "404 Not Found"));
        }
    }
    if truncated {
        out.push_str(&status_response(path, "507 Insufficient Storage"));
    }
    out.push_str(&format!("<d:sync-token>{}</d:sync-token>", token(version)));
    multistatus(&out)
}

fn multiget(c: &Collection, path: &str, hrefs: &[String]) -> ResponseTemplate {
    if c.quirks.icloud {
        return ResponseTemplate::new(500);
    }
    let mut out = String::new();
    for href in hrefs.iter().take(c.multiget_limit.unwrap_or(usize::MAX)) {
        let name = decode(href.rsplit('/').next().unwrap_or_default());
        let written = if c.foreign_hrefs {
            object_href(c, path, &name)
        } else {
            href.clone()
        };
        match c.objects.get(&name) {
            Some(object) if object.forbidden => out.push_str(&response(
                &written,
                &format!("<d:getetag>{}</d:getetag>", esc(&object.etag)),
                &["c:calendar-data"],
            )),
            Some(object) => out.push_str(&response(
                &written,
                &format!(
                    "<d:getetag>{}</d:getetag><c:calendar-data>{}</c:calendar-data>",
                    esc(&object.etag),
                    esc(&object.ics)
                ),
                &[],
            )),
            None if c.quirks.multiget_omits_missing => {}
            None => out.push_str(&status_response(href, "404 Not Found")),
        }
    }
    if c.multiget_cut {
        out.push_str(&status_response(path, "507 Insufficient Storage"));
    }
    multistatus(&out)
}

fn calendar_query(c: &Collection, path: &str, start: &str, end: &str) -> ResponseTemplate {
    let mut out = String::new();
    for (name, object) in &c.objects {
        // RFC 5545 UTC times compare as text.
        let (from, to) = (&object.span.0, &object.span.1);
        if from.as_str() < end && to.as_str() > start {
            out.push_str(&response(
                &format!("{path}{name}"),
                &format!("<d:getetag>{}</d:getetag>", esc(&object.etag)),
                &[],
            ));
        }
    }
    multistatus(&out)
}

/// The objects whose UID holds `uid` (a `text-match` is a substring match, RFC 4791 9.7.5).
fn uid_query(c: &Collection, path: &str, uid: &str) -> ResponseTemplate {
    let mut out = String::new();
    for (name, object) in &c.objects {
        if uid_of(&object.ics).is_some_and(|u| u.contains(uid)) {
            out.push_str(&response(
                &format!("{path}{name}"),
                &format!("<d:getetag>{}</d:getetag>", esc(&object.etag)),
                &[],
            ));
        }
    }
    multistatus(&out)
}

/// A `DAV:response` with a status and no properties.
fn status_response(href: &str, status: &str) -> String {
    format!(
        "<d:response><d:href>{}</d:href><d:status>HTTP/1.1 {status}</d:status></d:response>",
        esc(href)
    )
}

/// An answer to a write before it goes out, so a lost answer can still be cut.
struct WriteAnswer {
    status: u16,
    etag: Option<String>,
    location: Option<String>,
    /// The `DAV:error` body's precondition element (`<c:valid-calendar-data/>`).
    precondition: Option<String>,
}

impl WriteAnswer {
    fn success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    fn template(self) -> ResponseTemplate {
        let mut answer = ResponseTemplate::new(self.status);
        if let Some(etag) = self.etag {
            answer = answer.insert_header("ETag", etag.as_str());
        }
        if let Some(location) = self.location {
            answer = answer.insert_header("Location", location.as_str());
        }
        if let Some(precondition) = self.precondition {
            answer = answer.set_body_raw(
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?><d:error xmlns:d=\"DAV:\" \
xmlns:c=\"urn:ietf:params:xml:ns:caldav\">{precondition}</d:error>"
                ),
                "application/xml; charset=utf-8",
            );
        }
        answer
    }
}

fn written(status: u16) -> WriteAnswer {
    WriteAnswer {
        status,
        etag: None,
        location: None,
        precondition: None,
    }
}

fn refused(status: u16, precondition: &str) -> WriteAnswer {
    WriteAnswer {
        precondition: Some(format!("<{precondition}/>")),
        ..written(status)
    }
}

/// A PUT or a DELETE of one object, with its preconditions (RFC 7232 3.1, 3.2; RFC 4791
/// 5.3.2.1). `If-Match` on an object that is gone fails, as the RFC says.
fn write(state: &mut DavState, request: &Request) -> WriteAnswer {
    let path = request.url.path();
    let Some((folder, name)) = path
        .rsplit_once('/')
        .filter(|(_, name)| !name.is_empty())
        .map(|(c, name)| (format!("{c}/"), decode(name)))
    else {
        return written(404);
    };
    let Some(collection) = home_name(state, &folder) else {
        return written(404);
    };
    let Some(c) = state.collections.get_mut(&collection) else {
        return written(409);
    };
    let header = |name: &str| {
        request
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let current = c.objects.get(&name).map(|o| o.etag.clone());
    if header("if-none-match").as_deref() == Some("*") && current.is_some() {
        return written(412);
    }
    if let Some(wanted) = header("if-match")
        && current.as_deref() != Some(wanted.as_str())
    {
        return written(412);
    }
    if request.method.as_str() == "DELETE" {
        if current.is_none() {
            return written(404);
        }
        c.delete(&name);
        return written(204);
    }
    let Ok(ics) = String::from_utf8(request.body.clone()) else {
        return refused(403, "c:valid-calendar-data");
    };
    let Some(uid) = uid_of(&ics).filter(|_| ics.starts_with("BEGIN:VCALENDAR")) else {
        return refused(403, "c:valid-calendar-data");
    };
    if !ics.contains("BEGIN:VEVENT")
        || c.components
            .as_ref()
            .is_some_and(|comps| !comps.contains(&"VEVENT"))
    {
        return refused(403, "c:supported-calendar-component");
    }
    if let Some(other) = c.named(uid).into_iter().find(|other| *other != name) {
        let href = if c.quirks.bare_uid_conflict {
            String::new()
        } else {
            format!("<d:href>{}</d:href>", esc(&object_href(c, &folder, &other)))
        };
        return WriteAnswer {
            precondition: Some(format!("<c:no-uid-conflict>{href}</c:no-uid-conflict>")),
            ..written(409)
        };
    }
    if current.is_none() && c.max_objects.is_some_and(|max| c.objects.len() >= max) {
        return written(507);
    }
    let renamed = current.is_none() && c.quirks.renames_new;
    let name = if renamed {
        format!("server-{}.ics", c.version + 1)
    } else {
        name
    };
    let ics = if c.quirks.rewrites {
        ics.replace("END:VEVENT", "X-SERVER-SEEN:1\r\nEND:VEVENT")
    } else {
        ics
    };
    c.put(&name, &ics);
    WriteAnswer {
        etag: (!c.quirks.icloud).then(|| c.objects[&name].etag.clone()),
        location: renamed.then(|| format!("{folder}{name}")),
        ..written(if current.is_some() { 204 } else { 201 })
    }
}

/// The name of a collection below the home.
fn home_name(state: &DavState, path: &str) -> Option<String> {
    Some(path.strip_prefix(state.home.as_deref()?)?.to_owned())
}

/// A write's answer that never comes: hyper refuses the short body that the `Content-Length`
/// promises before it writes the status line, so the connection closes with no answer at all.
/// [`FakeCalDav::cut_after_status`] cuts an answer after its status line.
fn lost(answer: WriteAnswer) -> ResponseTemplate {
    answer
        .template()
        .insert_header("Content-Length", "64")
        .set_body_raw("cut", "text/plain")
}

fn options(state: &DavState) -> ResponseTemplate {
    let mut dav = String::from("1, 2, 3, access-control, calendar-access");
    if state.auto_schedule {
        dav.push_str(", calendar-auto-schedule, calendar-schedule");
    }
    ResponseTemplate::new(200)
        .insert_header("DAV", dav.as_str())
        .insert_header("Allow", "OPTIONS, GET, PUT, DELETE, PROPFIND, REPORT")
}

/// One HTTP message from `stream`: with its body (a request, by its `Content-Length`), or its
/// head only (an answer).
async fn read_message(stream: &mut tokio::net::TcpStream, body: bool) -> Option<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    let end = loop {
        if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..n]);
    };
    if !body {
        data.truncate(end);
        return Some(data);
    }
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let length: usize = head
        .lines()
        .find_map(|l| {
            let (name, value) = l.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().ok())?
        })
        .unwrap_or(0);
    while data.len() < end + length {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..n]);
    }
    data.truncate(end + length);
    Some(data)
}

fn uid_of(ics: &str) -> Option<&str> {
    ics.lines().find_map(|l| l.trim_end().strip_prefix("UID:"))
}
