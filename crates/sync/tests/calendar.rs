//! Calendar windows use their own grant and resume a committed page after restart.
use hyperbox_conformance::{
    engine::{gmail_account, setup, with_calendar},
    mail::{Fake, gmail_folders},
    store::file_store,
};
use hyperbox_core::contract::{BoxFuture, Error, Result, calendar::*};
use hyperbox_store::SqliteStore;
use hyperbox_sync::{AccountState, DEFAULT_POLL, DEFAULT_UNDO_WINDOW, Engine, Event};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

type CalendarRequest = (CalendarRange, Option<String>);

/// One calendar "home". A page set started from no cursor is a `Window` snapshot, one started
/// from "base" a `Delta`; the first page continues with "opaque", the next one ends with "final".
#[derive(Default)]
struct Calendar {
    /// How often the engine reads it; `None`: Google's 120 seconds.
    poll: Option<Duration>,
    stop: bool,
    failure: Mutex<Option<Error>>,
    expire: std::sync::atomic::AtomicBool,
    second: Notify,
    requests: Mutex<Vec<CalendarRequest>>,
}

fn page(
    uid: Option<&str>,
    range: &CalendarRange,
    cursor: &str,
    more: bool,
    delta: bool,
) -> CalendarPage {
    let items = uid
        .map(|uid| CalendarItem {
            key: ItemKey {
                uid: uid.into(),
                recurrence_id: None,
            },
            kind: ItemKind::Single,
            instance: Some(uid.into()),
            event: hyperbox_core::contract::calendar::Event {
                title: uid.into(),
                when: When::Timed {
                    start: range.start_ms + 1,
                    end: range.start_ms + 2,
                    timezone: "UTC".into(),
                },
                details: Default::default(),
            },
        })
        .into_iter()
        .collect::<Vec<_>>();
    CalendarPage {
        objects: items
            .iter()
            .map(|i| ObjectInfo {
                uid: i.key.uid.clone(),
                revision: None,
                handle: i.key.uid.clone(),
                raw: None,
            })
            .collect(),
        skipped: items.len(),
        items,
        removed: vec![],
        cursor: CalendarCursor(cursor.into()),
        more,
        coverage: if delta {
            Coverage::Delta
        } else {
            Coverage::Window
        },
    }
}

impl CalendarSource for Calendar {
    fn capabilities(&self) -> CalendarCapabilities {
        CalendarCapabilities {
            scheduling: Scheduling::None,
            conferences: vec![],
            poll: self.poll.unwrap_or(Duration::from_secs(120)),
            writes: true,
        }
    }

    fn calendars(&self) -> BoxFuture<'_, Result<Vec<CalendarInfo>>> {
        Box::pin(async {
            Ok(vec![CalendarInfo {
                remote_id: "home".into(),
                name: "Home".into(),
                primary: true,
                writable: true,
                ..Default::default()
            }])
        })
    }

    fn changes<'a>(
        &'a self,
        _: &'a str,
        range: &'a CalendarRange,
        cursor: Option<&'a CalendarCursor>,
    ) -> BoxFuture<'a, Result<CalendarPage>> {
        Box::pin(async move {
            let cursor = cursor.map(|c| c.0.as_str());
            self.requests
                .lock()
                .unwrap()
                .push((range.clone(), cursor.map(str::to_owned)));
            let next = cursor == Some("opaque");
            if self.stop && cursor.is_none() {
                return Ok(page(None, range, "base", false, false));
            }
            if self.stop && next {
                self.second.notify_one();
                std::future::pending::<()>().await;
            }
            if let Some(error) = self.failure.lock().unwrap().clone() {
                return Err(error);
            }
            if next && self.expire.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::CursorExpired("expired".into()));
            }
            let uid = if self.expire.load(std::sync::atomic::Ordering::SeqCst) {
                "discarded"
            } else if next {
                "opaque"
            } else {
                "first"
            };
            let delta = cursor == Some("base");
            Ok(if next {
                page(Some(uid), range, "final", false, delta)
            } else {
                page(Some(uid), range, "opaque", true, delta)
            })
        })
    }
}

/// The parts of a Google cursor (opaque outside the adapter).
fn google(cursor: &CalendarCursor) -> serde_json::Value {
    serde_json::from_str(&cursor.0).unwrap()
}

#[tokio::test(start_paused = true)]
async fn window_sync_cut_between_pages_resumes_from_saved_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let queue = dir.path().join("queue.db");
    let engine = Engine::open(file_store(&dir), &queue, DEFAULT_UNDO_WINDOW)
        .await
        .unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let first = Arc::new(Calendar {
        stop: true,
        ..Default::default()
    });
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(first.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    first.second.notified().await;
    let cp = engine
        .read(move |s| s.calendar_checkpoint(id))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cp.continuation, Some(CalendarCursor("opaque".into())));
    assert_eq!(cp.updates[0].items[0].instance.as_deref(), Some("first"));
    assert_eq!(cp.updates[0].skipped, 1);
    assert_eq!(cp.updates[0].coverage, Some(Coverage::Delta));
    assert_eq!(cp.updates[0].cursor, None);
    let published = engine.read(move |s| s.calendar_cursors(id)).await.unwrap();
    assert_eq!(published["home"].0, "base");
    let reader = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let r = cp.sync.range();
    assert!(
        reader
            .calendar_events(r.start_ms, r.end_ms, &r.start_date, &r.end_date)
            .unwrap()
            .is_empty()
    );
    drop(reader);
    engine.shutdown().await;
    drop(engine);
    let engine = Engine::open(file_store(&dir), &queue, DEFAULT_UNDO_WINDOW)
        .await
        .unwrap();
    tokio::time::advance(Duration::from_secs(3 * 86400)).await;
    let second = Arc::new(Calendar::default());
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(second.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    while events.recv().await.unwrap() != (Event::CalendarChanged { account: id }) {}
    engine.shutdown().await;
    let requests = second.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let resumed = &requests[0].0;
    assert_eq!(
        (
            resumed.start_ms,
            resumed.end_ms,
            &resumed.start_date,
            &resumed.end_date
        ),
        (
            cp.sync.range.start_ms,
            cp.sync.range.end_ms,
            &cp.sync.range.start_date,
            &cp.sync.range.end_date
        )
    );
    assert_eq!(requests[0].1.as_deref(), Some("opaque"));
    let db = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let r = &cp.sync.range;
    assert_eq!(
        db.calendar_events(r.start_ms, r.end_ms, &r.start_date, &r.end_date)
            .unwrap()
            .len(),
        2
    );
    use hyperbox_core::contract::store::Store;
    assert_eq!(db.calendar_cursors(id).unwrap()["home"].0, "final");
    let raw = rusqlite::Connection::open(dir.path().join("mail.sqlite3")).unwrap();
    assert_eq!(
        raw.query_row(
            "SELECT calendar_applied FROM accounts WHERE id=?",
            [id.0],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        cp.sync.generation
    );
}

#[tokio::test(start_paused = true)]
async fn auth_on_mail_grant_keeps_the_calendar_running() {
    let fake = Fake::new(gmail_folders());
    fake.script().down = Some(Error::Auth("mail".into()));
    let mut t = setup(gmail_account(), fake.clone()).await;
    t.engine
        .start(
            t.account,
            with_calendar(fake, Some(Arc::new(Calendar::default()))),
            DEFAULT_POLL,
        )
        .unwrap();
    let mut paused = false;
    let mut refreshed = 0;
    while !paused || refreshed < 2 {
        match t.events.recv().await.unwrap() {
            Event::Account {
                state: AccountState::SignInNeeded,
                ..
            } => paused = true,
            Event::CalendarChanged { .. } => refreshed += 1,
            _ => {}
        }
    }
}

#[tokio::test(start_paused = true)]
async fn expired_continuation_discards_only_staging() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        file_store(&dir),
        dir.path().join("queue.db"),
        DEFAULT_UNDO_WINDOW,
    )
    .await
    .unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let source = Arc::new(Calendar {
        expire: true.into(),
        ..Default::default()
    });
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    while events.recv().await.unwrap() != (Event::CalendarChanged { account: id }) {}
    engine.shutdown().await;
    let requests = source.requests.lock().unwrap();
    assert_eq!(
        requests.iter().map(|r| r.1.as_deref()).collect::<Vec<_>>(),
        [None, Some("opaque"), None, Some("opaque")]
    );
    let r = &requests[0].0;
    let db = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let rows = db
        .calendar_events(r.start_ms, r.end_ms, &r.start_date, &r.end_date)
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, e)| e.uid != "discarded"));
}

#[tokio::test(start_paused = true)]
async fn metering_and_calendar_auth_leave_mail_running() {
    let mail = Fake::new(gmail_folders());
    let t = setup(gmail_account(), mail.clone()).await;
    let source = Arc::new(Calendar::default());
    *source.failure.lock().unwrap() = Some(Error::Auth("calendar".into()));
    t.engine.set_metered(true);
    t.engine
        .start(
            t.account,
            with_calendar(mail.clone(), Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    hyperbox_conformance::engine::run_for(125).await;
    assert!(source.requests.lock().unwrap().is_empty());
    t.engine.set_metered(false);
    hyperbox_conformance::engine::run_for(125).await;
    let rounds = mail.calls("sync").len();
    t.engine.network_available();
    hyperbox_conformance::engine::run_for(125).await;
    assert_eq!(source.requests.lock().unwrap().len(), 1);
    assert!(mail.calls("sync").len() > rounds);
    *source.failure.lock().unwrap() = None;
    t.engine.wake(t.account);
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(source.requests.lock().unwrap().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn metering_holds_the_poll_and_a_persons_refresh_still_syncs() {
    let mail = Fake::new(gmail_folders());
    let t = setup(gmail_account(), mail.clone()).await;
    let source = Arc::new(Calendar::default());
    t.engine.set_metered(true);
    t.engine
        .start(
            t.account,
            with_calendar(mail, Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    let requests = || source.requests.lock().unwrap().len();
    hyperbox_conformance::engine::run_for(125).await;
    assert_eq!(requests(), 0, "no window sync at start");
    t.engine.wake(t.account);
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(requests(), 2, "a person's refresh syncs both pages");
    hyperbox_conformance::engine::run_for(300).await;
    assert_eq!(requests(), 2, "no window sync at the poll");
    t.engine.network_available();
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(requests(), 2, "no window sync when the network comes back");
}

#[tokio::test(start_paused = true)]
async fn power_saver_holds_the_window_sync_and_a_wake_still_syncs() {
    let mail = Fake::new(gmail_folders());
    let t = setup(gmail_account(), mail.clone()).await;
    let source = Arc::new(Calendar::default());
    t.engine.set_power_saver(true);
    t.engine
        .start(
            t.account,
            with_calendar(mail, Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    let requests = || source.requests.lock().unwrap().len();
    hyperbox_conformance::engine::run_for(125).await;
    assert_eq!(requests(), 0, "no window sync at start");
    t.engine.wake(t.account);
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(requests(), 2, "a person's refresh syncs both pages");
    hyperbox_conformance::engine::run_for(300).await;
    assert_eq!(requests(), 2, "no window sync at the poll");
    t.engine.network_available();
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(requests(), 2, "no window sync when the network comes back");
    t.engine.set_power_saver(false);
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(requests(), 4, "the held sync runs when power-saver ends");
}

#[tokio::test(start_paused = true)]
async fn going_online_retries_an_offline_calendar_before_the_next_poll() {
    let mail = Fake::new(gmail_folders());
    let t = setup(gmail_account(), mail.clone()).await;
    let source = Arc::new(Calendar::default());
    *source.failure.lock().unwrap() = Some(Error::Offline("calendar".into()));
    t.engine
        .start(
            t.account,
            with_calendar(mail, Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(t.engine.account_state(t.account), Some(AccountState::Idle));
    assert_eq!(source.requests.lock().unwrap().len(), 1);
    *source.failure.lock().unwrap() = None;
    t.engine.network_available();
    hyperbox_conformance::engine::run_for(1).await;
    assert_eq!(source.requests.lock().unwrap().len(), 3);
}

/// A refresh that fails as a whole says so in the log. An offline one does not: it comes and goes,
/// and the app shows it.
#[tokio::test(start_paused = true)]
async fn a_failed_refresh_is_logged_and_an_offline_one_is_not() {
    let _ = log::set_logger(&Capture);
    log::set_max_level(log::LevelFilter::Trace);
    for error in [
        Error::Storage("the test disk is full".into()),
        Error::Offline("the test network is gone".into()),
    ] {
        let mail = Fake::new(gmail_folders());
        let t = setup(gmail_account(), mail.clone()).await;
        let source = Arc::new(Calendar::default());
        *source.failure.lock().unwrap() = Some(error);
        t.engine
            .start(t.account, with_calendar(mail, Some(source)), DEFAULT_POLL)
            .unwrap();
        hyperbox_conformance::engine::run_for(1).await;
    }
    let logged = LOGGED.lock().unwrap().clone();
    let count = |text: &str| logged.iter().filter(|l| l.contains(text)).count();
    // Other tests of this binary log too: look for these errors only.
    assert_eq!(count("the test disk is full"), 1, "{logged:?}");
    assert_eq!(count("the test network is gone"), 0, "{logged:?}");
}

/// A per-calendar `NotFound` or `Rejected` failure logs a warning with the account number so it
/// is not silent.
#[tokio::test(start_paused = true)]
async fn a_per_calendar_not_found_or_rejected_failure_is_logged() {
    let _ = log::set_logger(&Capture);
    log::set_max_level(log::LevelFilter::Trace);
    for error in [
        Error::NotFound("the test calendar answered 404".into()),
        Error::Rejected("the test calendar refused 403".into()),
    ] {
        let mail = Fake::new(gmail_folders());
        let t = setup(gmail_account(), mail.clone()).await;
        let source = Arc::new(Calendar::default());
        *source.failure.lock().unwrap() = Some(error);
        t.engine
            .start(t.account, with_calendar(mail, Some(source)), DEFAULT_POLL)
            .unwrap();
        hyperbox_conformance::engine::run_for(1).await;
    }
    let logged = LOGGED.lock().unwrap().clone();
    let count = |text: &str| logged.iter().filter(|l| l.contains(text)).count();
    assert_eq!(count("the test calendar answered 404"), 1, "{logged:?}");
    assert_eq!(count("the test calendar refused 403"), 1, "{logged:?}");
}

/// A fixed access token for the Google adapter on loopback.
struct Token;

impl hyperbox_core::contract::source::TokenSource for Token {
    fn access_token(&self) -> BoxFuture<'_, Result<String>> {
        Box::pin(async { Ok("fixture".into()) })
    }
    fn invalidate(&self, _: &str) {}
}

/// The Google adapter of the account "me@example.com" on `server`.
fn google_source(
    server: &wiremock::MockServer,
) -> Arc<hyperbox_gmail::calendar::GoogleCalendarSource> {
    use hyperbox_gmail::calendar::{GoogleCalendar, GoogleCalendarSource};
    let client = Arc::new(GoogleCalendar::new(Arc::new(Token), &server.uri()).unwrap());
    Arc::new(GoogleCalendarSource::new(
        client.clone(),
        client,
        "me@example.com",
    ))
}

async fn published(events: &mut tokio::sync::broadcast::Receiver<Event>) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !matches!(events.recv().await.unwrap(), Event::CalendarChanged { .. }) {}
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn google_resume_skips_repeated_token_and_publishes_healthy_calendar() {
    google_resume(false).await;
}

#[tokio::test]
async fn failed_snapshot_after_page_expiry_keeps_published_cursor() {
    google_resume(true).await;
}

async fn google_resume(expire_page: bool) {
    use hyperbox_core::contract::store::Store;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::path};

    let server = MockServer::start().await;
    let source = || google_source(&server);
    let lists = Arc::new(AtomicUsize::new(0));
    Mock::given(path("/calendar/v3/users/me/calendarList"))
        .respond_with({
            let lists = lists.clone();
            move |_: &Request| {
                lists.fetch_add(1, Ordering::SeqCst);
                ResponseTemplate::new(200).set_body_json(json!({
                    "kind":"calendar#calendarList","items":[
                    {"id":"bad","primary":true},{"id":"healthy","timeZone":"Asia/Tokyo"}]
                }))
            }
        })
        .mount(&server)
        .await;
    let interrupted = Arc::new(Notify::new());
    let date = jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .date()
        .to_string();
    let timed_event = move |id: &str, offset: &str| {
        json!({
            "id": id,
            "start": {"dateTime": format!("{date}T10:00:00{offset}")},
            "end": {"dateTime": format!("{date}T11:00:00{offset}")}
        })
    };
    // Seed both cursors, interrupt the bad calendar on page two, then repeat
    // its token on resume. A separate refresh finally recovers that calendar.
    Mock::given(path("/calendar/v3/calendars/bad/events"))
        .respond_with({
            let interrupted = interrupted.clone();
            let n = AtomicUsize::new(0);
            let timed_event = timed_event.clone();
            move |request: &Request| {
                let n = n.fetch_add(1, Ordering::SeqCst);
                let param = |key: &str| {
                    request
                        .url
                        .query_pairs()
                        .find(|(k, _)| k == key)
                        .map(|(_, v)| v.into_owned())
                };
                assert_eq!(
                    param("pageToken").as_deref(),
                    (matches!(n, 2 | 3) || (expire_page && n == 5)).then_some("loop")
                );
                assert_eq!(
                    param("syncToken").as_deref(),
                    (n > 0 && !(expire_page && matches!(n, 4 | 5))).then_some("base")
                );
                if expire_page && n == 3 {
                    return ResponseTemplate::new(400)
                        .set_body_json(json!({"error":{"message":"invalid page token"}}));
                }
                let mut body = json!({"kind":"calendar#events","items":[]});
                match n {
                    0 | 1 => {
                        let id = if n == 0 { "keep" } else { "partial" };
                        body["items"] = json!([timed_event(id, "Z")]);
                    }
                    2 => interrupted.notify_one(),
                    _ => {}
                }
                if (1..=3).contains(&n) || (expire_page && matches!(n, 4 | 5)) {
                    body["nextPageToken"] = json!("loop");
                } else {
                    body["nextSyncToken"] = json!(if n == 0 { "base" } else { "recovered" });
                }
                let reply = ResponseTemplate::new(200).set_body_json(body);
                if n == 2 {
                    reply.set_delay(Duration::from_secs(30))
                } else {
                    reply
                }
            }
        })
        .expect(if expire_page { 7 } else { 5 })
        .mount(&server)
        .await;
    Mock::given(path("/calendar/v3/calendars/healthy/events"))
        .respond_with({
            let calls = AtomicUsize::new(0);
            move |_: &Request| {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                let items = if n == 1 {
                    vec![timed_event("local", "")]
                } else {
                    vec![]
                };
                ResponseTemplate::new(200).set_body_json(json!({
                    "kind": "calendar#events",
                    "nextSyncToken": format!("healthy-{n}"),
                    "items": items
                }))
            }
        })
        .expect(3)
        .mount(&server)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let reopen = || {
        Engine::open(
            file_store(&dir),
            dir.path().join("queue.db"),
            DEFAULT_UNDO_WINDOW,
        )
    };
    let engine = reopen().await.unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(source())),
            DEFAULT_POLL,
        )
        .unwrap();
    published(&mut events).await;
    let baseline = lists.load(Ordering::SeqCst);
    engine.wake(id);
    tokio::time::timeout(Duration::from_secs(5), interrupted.notified())
        .await
        .unwrap();
    let cp = engine
        .read(move |s| s.calendar_checkpoint(id))
        .await
        .unwrap()
        .unwrap();
    let continuation = google(cp.continuation.as_ref().unwrap());
    assert_eq!(
        (&continuation["token"], &continuation["page"]),
        (&json!("base"), &json!("loop"))
    );
    engine.shutdown().await;
    drop(engine);
    let engine = reopen().await.unwrap();
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(source())),
            DEFAULT_POLL,
        )
        .unwrap();
    published(&mut events).await;
    // The interrupted refresh listed the calendars once; the resumed one does not list them
    // again for the engine (the staged updates keep the listing), but the new Google source
    // reads the list once for each calendar's zone and owner (contract v15 passes the id only).
    assert_eq!(lists.load(Ordering::SeqCst) - baseline, 2);
    let db = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let r = cp.sync.range();
    let rows = db
        .calendar_events(r.start_ms, r.end_ms, &r.start_date, &r.end_date)
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|(_, e)| e.uid == "keep"));
    assert!(rows.iter().any(|(_, e)| e.uid == "local"
        && matches!(&e.when,When::Timed{timezone,..} if timezone=="Asia/Tokyo")));
    let cursors = db.calendar_cursors(id).unwrap();
    assert_eq!(google(&cursors["bad"])["token"], "base");
    assert_eq!(google(&cursors["healthy"])["token"], "healthy-1");
    engine.wake(id);
    published(&mut events).await;
    assert_eq!(
        google(&db.calendar_cursors(id).unwrap()["bad"])["token"],
        "recovered"
    );
    engine.shutdown().await;
}

/// The calendar loop reads the window every `poll` of its source, not of the mail loop.
#[tokio::test(start_paused = true)]
async fn mail_and_calendar_use_independent_intervals() {
    assert_eq!(DEFAULT_POLL, Duration::from_secs(60));
    let mail = Fake::new(gmail_folders());
    let t = setup(gmail_account(), mail.clone()).await;
    let source = Arc::new(Calendar {
        poll: Some(Duration::from_secs(90)),
        ..Default::default()
    });
    t.engine
        .start(
            t.account,
            with_calendar(mail.clone(), Some(source.clone())),
            DEFAULT_POLL,
        )
        .unwrap();
    hyperbox_conformance::engine::run_for(1).await;
    let initial = mail.calls("sync").len();
    assert!(initial > 0);
    hyperbox_conformance::engine::run_for(64).await;
    assert!(mail.calls("sync").len() > initial);
    assert_eq!(source.requests.lock().unwrap().len(), 2);
    hyperbox_conformance::engine::run_for(30).await;
    assert_eq!(source.requests.lock().unwrap().len(), 4);
}

/// A week read beyond the engine's window saves event X. A later delta of the window lists X
/// changed: Google's delta has no bounds, and X is still outside the window. Only the server
/// saying an event is gone removes it, so X stays in its week with the new values.
#[tokio::test]
async fn a_delta_keeps_an_event_that_a_week_read_saved_beyond_the_window() {
    use hyperbox_core::contract::store::Store;
    use jiff::{ToSpan, tz::TimeZone};
    use serde_json::json;
    use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::path};

    let today = jiff::Timestamp::now().to_zoned(TimeZone::UTC).date();
    let first = today.checked_add(2.years().months(3)).unwrap();
    let last = first.checked_add(7.days()).unwrap();
    let midnight = |d: jiff::civil::Date| {
        TimeZone::UTC
            .to_timestamp(d.at(0, 0, 0, 0))
            .unwrap()
            .as_millisecond()
    };
    let far_week = CalendarRange {
        start_ms: midnight(first),
        end_ms: midnight(last),
        start_date: first.to_string(),
        end_date: last.to_string(),
    };
    let day = first.checked_add(1.day()).unwrap();
    let launch = move |title: &str| {
        json!({"id": "launch", "etag": format!("\"{title}\""), "summary": title,
            "start": {"dateTime": format!("{day}T10:00:00Z")},
            "end": {"dateTime": format!("{day}T11:00:00Z")}})
    };
    let server = MockServer::start().await;
    Mock::given(path("/calendar/v3/users/me/calendarList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "kind":"calendar#calendarList","items":[{"id":"home","primary":true,"timeZone":"UTC"}]
        })))
        .mount(&server)
        .await;
    // The window's snapshot starts a year back; the week read starts after today.
    let today_text = today.to_string();
    Mock::given(path("/calendar/v3/calendars/home/events"))
        .respond_with(move |request: &Request| {
            let param = |key: &str| {
                request
                    .url
                    .query_pairs()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| v.into_owned())
            };
            let (items, token) = match (param("syncToken"), param("timeMin")) {
                // The week read.
                (None, Some(min)) if min > today_text => (vec![launch("Launch")], "unused"),
                // The engine's window: X is outside it.
                (None, _) => (vec![], "base"),
                (Some(t), _) if t == "base" => (vec![launch("Launch moved")], "next"),
                (Some(_), _) => (vec![], "next"),
            };
            ResponseTemplate::new(200).set_body_json(json!({
                "kind": "calendar#events", "nextSyncToken": token, "items": items
            }))
        })
        .mount(&server)
        .await;
    let source = || google_source(&server);

    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        file_store(&dir),
        dir.path().join("queue.db"),
        DEFAULT_UNDO_WINDOW,
    )
    .await
    .unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(source())),
            DEFAULT_POLL,
        )
        .unwrap();
    published(&mut events).await;

    // The week read, as the app does it: a snapshot of the week that keeps the window cursors.
    let mut db = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let reader = source();
    let sync = db.begin_calendar_sync(id, far_week.clone()).unwrap();
    let info = reader.calendars().await.unwrap().remove(0);
    let page = reader.changes("home", &far_week, None).await.unwrap();
    assert!(!page.more);
    let mut update = CalendarUpdate::new(info, 1);
    update.add(page);
    update.cursor = None;
    assert!(db.apply_calendar_refresh(&sync, &[update], &[]).unwrap());
    let titles = |db: &SqliteStore| -> Vec<String> {
        let w = &far_week;
        db.calendar_events(w.start_ms, w.end_ms, &w.start_date, &w.end_date)
            .unwrap()
            .into_iter()
            .map(|(_, e)| e.title)
            .collect()
    };
    assert_eq!(titles(&db), ["Launch"]);

    engine.wake(id);
    published(&mut events).await;
    assert_eq!(
        google(&db.calendar_cursors(id).unwrap()["home"])["token"],
        "next"
    );
    assert_eq!(titles(&db), ["Launch moved"]);
    engine.shutdown().await;
}

/// Each calendar keeps the color Google gives it (`backgroundColor`, `#RRGGBB`). Any other
/// value is no color: the app then uses the account shade.
#[tokio::test]
async fn a_calendar_keeps_its_google_color_and_a_bad_one_is_no_color() {
    use serde_json::json;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{path, path_regex},
    };

    let server = MockServer::start().await;
    Mock::given(path("/calendar/v3/users/me/calendarList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "kind":"calendar#calendarList","items":[
                {"id":"home","primary":true,"backgroundColor":"#0B8043"},
                {"id":"team","backgroundColor":"javascript:alert(1)"},
                {"id":"short","backgroundColor":"#fff"},
                {"id":"plain"}]
        })))
        .mount(&server)
        .await;
    Mock::given(path_regex("^/calendar/v3/calendars/[a-z]+/events$"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "kind": "calendar#events", "nextSyncToken": "base", "items": []
        })))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        file_store(&dir),
        dir.path().join("queue.db"),
        DEFAULT_UNDO_WINDOW,
    )
    .await
    .unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(google_source(&server))),
            DEFAULT_POLL,
        )
        .unwrap();
    published(&mut events).await;
    let db = SqliteStore::open(dir.path().join("mail.sqlite3")).unwrap();
    let mut colors: Vec<_> = db
        .calendars()
        .unwrap()
        .into_iter()
        .map(|c| (c.remote_id, c.color))
        .collect();
    colors.sort();
    assert_eq!(
        colors,
        [
            ("home".into(), Some("#0B8043".into())),
            ("plain".into(), None),
            ("short".into(), None),
            ("team".into(), None),
        ]
    );
    engine.shutdown().await;
}

/// The log records of this test binary.
static LOGGED: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        LOGGED.lock().unwrap().push(record.args().to_string());
    }
    fn flush(&self) {}
}

/// A Google primary calendar is named by the account's address, and other calendars by other
/// people. The line about unreadable events gives the count only, never the name.
#[tokio::test]
async fn the_skipped_line_gives_the_count_and_no_calendar_name() {
    use serde_json::json;
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::path};

    let _ = log::set_logger(&Capture);
    log::set_max_level(log::LevelFilter::Trace);
    let server = MockServer::start().await;
    Mock::given(path("/calendar/v3/users/me/calendarList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "kind":"calendar#calendarList","items":[{"id":"person@example.com","primary":true}]
        })))
        .mount(&server)
        .await;
    Mock::given(path("/calendar/v3/calendars/person@example.com/events"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "kind": "calendar#events", "nextSyncToken": "base", "items": [
                {"id": "bad", "start": {"date": "2026-13-40"}, "end": {"date": "2026-11-10"}}]
        })))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(
        file_store(&dir),
        dir.path().join("queue.db"),
        DEFAULT_UNDO_WINDOW,
    )
    .await
    .unwrap();
    let id = engine.add_account(gmail_account()).await.unwrap();
    let mut events = engine.events();
    engine
        .start(
            id,
            with_calendar(Fake::new(gmail_folders()), Some(google_source(&server))),
            DEFAULT_POLL,
        )
        .unwrap();
    published(&mut events).await;
    engine.shutdown().await;
    let logged = LOGGED.lock().unwrap().clone();
    // Other tests of this binary log too: look for this line, and for the name anywhere.
    assert!(
        logged
            .iter()
            .any(|l| l == "Skipped 1 unreadable events in a calendar"),
        "{logged:?}"
    );
    assert!(
        logged.iter().all(|l| !l.contains("person@example.com")),
        "{logged:?}"
    );
}
