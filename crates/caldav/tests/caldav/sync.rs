use std::collections::HashMap;
use std::sync::Arc;

use hyperbox_caldav::{CalDav, Calendar, Coverage, Cursor, Href, Page};
use hyperbox_conformance::caldav::{Collection, FakeCalDav, ServerQuirks, event};
use hyperbox_core::contract::{Error, Result};

use crate::{client, discover};

const FASTMAIL: &str = "lina@fastmail.com";
const HOST: &str = "caldav.fastmail.com";
const ICLOUD: &str = "lina@icloud.com";
const PARTITION: &str = "p34-caldav.icloud.com";
const PERSONAL: &str = "personal/";

/// What a caller stores: the objects and the cursor, each page in one transaction.
#[derive(Default)]
struct Store {
    objects: HashMap<Href, (String, String)>,
    cursor: Option<Cursor>,
    skipped: Vec<Href>,
}

impl Store {
    fn known(&self) -> HashMap<Href, String> {
        self.objects
            .iter()
            .map(|(href, (etag, _))| (href.clone(), etag.clone()))
            .collect()
    }

    fn apply(&mut self, page: Page) {
        for object in page.objects {
            self.objects.insert(object.href, (object.etag, object.ics));
        }
        self.skipped.extend(page.skipped);
        for href in page.removed {
            self.objects.remove(&href);
        }
        if let Some(cursor) = page.cursor {
            self.cursor = Some(cursor);
        }
    }

    /// The UIDs of the stored objects, sorted.
    fn uids(&self) -> Vec<String> {
        let mut uids: Vec<_> = self
            .objects
            .values()
            .map(|(_, ics)| {
                ics.lines()
                    .find_map(|l| l.trim_end().strip_prefix("UID:"))
                    .expect("a UID")
                    .to_owned()
            })
            .collect();
        uids.sort();
        uids
    }

    fn summary(&self, uid: &str) -> String {
        self.objects
            .values()
            .map(|(_, ics)| ics)
            .find(|ics| ics.contains(&format!("UID:{uid}")))
            .and_then(|ics| {
                ics.lines()
                    .find_map(|l| l.trim_end().strip_prefix("SUMMARY:"))
            })
            .expect("the event")
            .to_owned()
    }
}

/// One whole run, each page applied as it comes.
async fn sync(caldav: &CalDav, calendar: &Calendar, store: &mut Store) -> Result<()> {
    let known = store.known();
    let mut run = caldav
        .changes(calendar, store.cursor.as_ref(), &known)
        .await?;
    while let Some(page) = run.next().await? {
        store.apply(page);
    }
    Ok(())
}

struct Account {
    fake: Arc<FakeCalDav>,
    caldav: CalDav,
    calendars: Vec<Calendar>,
    host: &'static str,
}

impl Account {
    async fn fastmail(setup: impl FnOnce(&mut Collection)) -> Self {
        let fake = FakeCalDav::fastmail(FASTMAIL).await;
        fake.edit(HOST, PERSONAL, setup);
        Self::new(Arc::new(fake), FASTMAIL, HOST).await
    }

    async fn new(fake: Arc<FakeCalDav>, address: &str, host: &'static str) -> Self {
        let service = discover(&fake, address).await;
        let caldav = client(&fake, address, &service);
        let calendars = caldav.calendars().await.unwrap();
        fake.forget_requests(host).await;
        Self {
            fake,
            caldav,
            calendars,
            host,
        }
    }

    fn calendar(&self, path_end: &str) -> &Calendar {
        self.calendars
            .iter()
            .find(|c| c.href.ends_with(path_end))
            .unwrap()
    }

    fn edit<R>(&self, collection: &str, f: impl FnOnce(&mut Collection) -> R) -> R {
        self.fake.edit(self.host, collection, f)
    }

    /// The requests since the last call.
    async fn requests(&self) -> Vec<String> {
        let requests = self.fake.requests(self.host).await;
        self.fake.forget_requests(self.host).await;
        requests
    }

    async fn sync(&self, collection: &str, store: &mut Store) -> Result<()> {
        sync(&self.caldav, self.calendar(collection), store).await
    }
}

fn events(c: &mut Collection, n: usize) {
    for i in 1..=n {
        c.put(
            &format!("e{i}.ics"),
            &event(&format!("e{i}"), &format!("Event {i}")),
        );
    }
}

/// Changes a stored body on the server without a new etag or version: a client that fetches
/// an unchanged object again sees the new text.
fn change_quietly(c: &mut Collection, name: &str) {
    let object = c.objects.get_mut(name).unwrap();
    object.ics = object.ics.replace("SUMMARY:", "SUMMARY:fetched again ");
}

fn path(name: &str) -> Href {
    Href::new(format!("/dav/calendars/user/{FASTMAIL}/{PERSONAL}{name}"))
}

#[tokio::test]
async fn the_first_fill_gets_every_object_and_a_sync_cursor() {
    let account = Account::fastmail(|c| {
        events(c, 2);
        c.put("lunch.ics", &event("lunch", "Lunch & talk <room 2>"));
    })
    .await;
    let mut store = Store::default();

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2", "lunch"]);
    assert_eq!(store.summary("lunch"), "Lunch & talk <room 2>");
    let (etag, _) = &store.objects[&path("lunch.ics")];
    assert_eq!(etag, "\"lunch.ics-3\"");
    let token = account.edit(PERSONAL, |c| c.token());
    assert_eq!(store.cursor, Some(Cursor(format!("sync:{token}"))));
    let personal = format!("/dav/calendars/user/{FASTMAIL}/{PERSONAL}");
    assert_eq!(
        account.requests().await,
        [
            format!("REPORT sync-collection {personal}"),
            format!("REPORT calendar-multiget {personal}"),
        ]
    );
}

#[tokio::test]
async fn a_delta_fetches_only_the_changes_and_removes_the_deletions() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.put("e1.ics", &event("e1", "Moved"));
        c.delete("e2.ics");
        c.put("e4.ics", &event("e4", "New"));
        change_quietly(c, "e3.ics");
    });

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e3", "e4"]);
    assert_eq!(store.summary("e1"), "Moved");
    assert_eq!(store.summary("e3"), "Event 3");
    let token = account.edit(PERSONAL, |c| c.token());
    assert_eq!(store.cursor, Some(Cursor(format!("sync:{token}"))));
}

#[tokio::test]
async fn nothing_changed_is_one_request_and_the_same_token() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    let before = store.cursor.clone();
    account.requests().await;

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.cursor, before);
    assert_eq!(account.requests().await.len(), 1);
}

#[tokio::test]
async fn a_truncated_answer_loops_with_the_new_token() {
    let account = Account::fastmail(|c| {
        events(c, 5);
        c.sync_limit = Some(2);
    })
    .await;
    let mut store = Store::default();

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2", "e3", "e4", "e5"]);
    let reports = account.requests().await;
    assert_eq!(
        reports
            .iter()
            .filter(|r| r.contains("sync-collection"))
            .count(),
        3
    );
    let token = account.edit(PERSONAL, |c| c.token());
    assert_eq!(store.cursor, Some(Cursor(format!("sync:{token}"))));
}

#[tokio::test]
async fn a_truncated_answer_that_repeats_its_token_is_a_server_error() {
    let account = Account::fastmail(|c| {
        events(c, 2);
        c.sync_limit = Some(0);
    })
    .await;
    let mut store = Store::default();

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert!(store.cursor.is_none());
    // It stops at the first repeat, not after the round limit.
    assert_eq!(account.requests().await.len(), 2);
}

#[tokio::test]
async fn an_expired_token_is_cursor_expired() {
    let account = Account::fastmail(|c| events(c, 2)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.put("e3.ics", &event("e3", "New"));
        c.oldest_token = c.version;
    });

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::CursorExpired(_)), "{err:?}");
}

#[tokio::test]
async fn restart_with_an_expired_token_lists_again_and_deletes_nothing_blindly() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.delete("e3.ics");
        c.put("e4.ics", &event("e4", "New"));
        change_quietly(c, "e1.ics");
        c.oldest_token = c.version;
    });
    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();
    assert!(matches!(err, Error::CursorExpired(_)), "{err:?}");
    assert_eq!(store.uids(), ["e1", "e2", "e3"]);

    // The engine starts again without a cursor and keeps its objects.
    store.cursor = None;
    let known = store.known();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, None, &known)
        .await
        .unwrap();
    let page = run.next().await.unwrap().unwrap();

    assert_eq!(page.removed, [path("e3.ics")]);
    assert_eq!(page.objects.len(), 1);
    assert_eq!(page.objects[0].href, path("e4.ics"));
    assert!(page.cursor.is_some());
    store.apply(page);
    assert_eq!(store.uids(), ["e1", "e2", "e4"]);
    assert_eq!(store.summary("e1"), "Event 1");
}

#[tokio::test]
async fn listing_cut_between_pages_commits_no_cursor() {
    let account = Account::fastmail(|c| events(c, 150)).await;
    let mut store = Store::default();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, None, &HashMap::new())
        .await
        .unwrap();
    let first = run.next().await.unwrap().unwrap();
    assert_eq!(first.objects.len(), 100);
    assert_eq!(first.cursor, None);
    store.apply(first);
    account.fake.state(HOST).faults.push_back((503, None));

    let err = run.next().await.unwrap_err();

    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert_eq!(store.objects.len(), 100);
    assert_eq!(store.cursor, None);

    // The next run starts from page 1 and fetches only what is missing.
    account.requests().await;
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.objects.len(), 150);
    assert!(store.cursor.is_some());
    let multigets = account
        .requests()
        .await
        .into_iter()
        .filter(|r| r.contains("calendar-multiget"))
        .count();
    assert_eq!(multigets, 1);
}

#[tokio::test]
async fn collection_listing_cut_between_pages_still_removes_the_deleted_event() {
    // Holidays has no sync-collection, only a ctag.
    const HOLIDAYS: &str = "holidays/";
    let account = Account::fastmail(|_| {}).await;
    account.edit(HOLIDAYS, |c| events(c, 150));
    let mut store = Store::default();
    account.sync(HOLIDAYS, &mut store).await.unwrap();
    let old = store.cursor.clone();
    assert!(old.as_ref().is_some_and(|c| c.0.starts_with("ctag:")));
    account.edit(HOLIDAYS, |c| {
        c.delete("e7.ics");
        for i in 20..=140 {
            c.put(&format!("e{i}.ics"), &event(&format!("e{i}"), "Moved"));
        }
    });
    let known = store.known();
    let calendar = account.calendar(HOLIDAYS);
    let mut run = account
        .caldav
        .changes(calendar, old.as_ref(), &known)
        .await
        .unwrap();
    store.apply(run.next().await.unwrap().unwrap());
    account.fake.state(HOST).faults.push_back((503, None));
    assert!(run.next().await.is_err());
    assert!(store.objects.contains_key(&Href::new(format!(
        "/dav/calendars/user/{FASTMAIL}/{HOLIDAYS}e7.ics"
    ))));
    assert_eq!(store.cursor, old);

    account.sync(HOLIDAYS, &mut store).await.unwrap();

    assert_eq!(store.objects.len(), 149);
    assert!(!store.uids().contains(&"e7".to_string()));
    assert_ne!(store.cursor, old);
}

#[tokio::test]
async fn without_the_sync_report_the_ctag_decides_then_a_listing_fetches() {
    let account = Account::fastmail(|c| {
        events(c, 2);
        c.quirks.no_sync_report = true;
    })
    .await;
    let mut store = Store::default();
    let personal = format!("/dav/calendars/user/{FASTMAIL}/{PERSONAL}");

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2"]);
    assert_eq!(
        account.requests().await,
        [
            format!("REPORT sync-collection {personal}"),
            format!("PROPFIND {personal}"),
            format!("PROPFIND {personal}"),
            format!("REPORT calendar-multiget {personal}"),
        ]
    );
    let ctag = account.edit(PERSONAL, |c| c.version);
    assert_eq!(store.cursor, Some(Cursor(format!("ctag:ctag-{ctag}"))));

    // Unchanged ctag: no listing.
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(
        account.requests().await,
        [
            format!("REPORT sync-collection {personal}"),
            format!("PROPFIND {personal}"),
        ]
    );

    // A deletion changes the ctag, and the listing finds it.
    account.edit(PERSONAL, |c| c.delete("e1.ics"));
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.uids(), ["e2"]);
}

#[tokio::test]
async fn without_sync_or_ctag_every_run_lists_and_finds_deletions() {
    let account = Account::fastmail(|c| {
        events(c, 3);
        c.sync_collection = false;
        c.ctag = false;
    })
    .await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.cursor, Some(Cursor("listing".into())));
    account.edit(PERSONAL, |c| {
        c.delete("e2.ics");
        change_quietly(c, "e1.ics");
    });
    account.requests().await;

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e3"]);
    assert_eq!(store.summary("e1"), "Event 1");
    let personal = format!("/dav/calendars/user/{FASTMAIL}/{PERSONAL}");
    assert_eq!(account.requests().await, [format!("PROPFIND {personal}")]);
}

#[tokio::test]
async fn a_listing_the_server_cut_short_removes_nothing() {
    let account = Account::fastmail(|c| {
        events(c, 3);
        c.sync_collection = false;
        c.ctag = false;
    })
    .await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| c.listing_limit = Some(1));

    let known = store.known();
    let run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &known)
        .await
        .unwrap();
    assert_eq!(run.coverage(), Coverage::TimeRange);
    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
}

#[tokio::test]
async fn old_nextcloud_missed_deletion_is_found_by_the_whole_listing() {
    let account = Account::fastmail(|c| {
        events(c, 3);
        c.quirks.misses_deletions = true;
    })
    .await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| c.delete("e2.ics"));
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.uids(), ["e1", "e2", "e3"], "the delta misses it");

    // The periodic whole listing: no cursor.
    store.cursor = None;
    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e3"]);
}

#[tokio::test]
async fn an_href_a_cyrus_multiget_leaves_out_is_skipped_and_the_next_delta_removes_it() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, store.cursor.as_ref(), &known)
        .await
        .unwrap();
    // Gone between the listing and the fetch.
    account.edit(PERSONAL, |c| c.delete("e2.ics"));

    let page = run.next().await.unwrap().unwrap();

    assert!(page.objects.is_empty());
    assert!(page.removed.is_empty());
    assert_eq!(page.skipped, [path("e2.ics")]);
    store.apply(page);
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.uids(), ["e1", "e3"]);
}

#[tokio::test]
async fn a_short_cyrus_multiget_removes_nothing() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        for i in 1..=3 {
            c.put(&format!("e{i}.ics"), &event(&format!("e{i}"), "Moved"));
        }
        // Answers one href and says nothing of the others, with no 507.
        c.multiget_limit = Some(1);
    });

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
    assert_eq!(store.skipped, [path("e2.ics"), path("e3.ics")]);
}

async fn icloud(events_on_server: usize) -> (Account, Store) {
    let account = Account::new(
        Arc::new(FakeCalDav::icloud(ICLOUD).await),
        ICLOUD,
        PARTITION,
    )
    .await;
    account.edit(PERSONAL, |c| events(c, events_on_server));
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    (account, store)
}

#[tokio::test]
async fn icloud_objects_come_one_get_at_a_time() {
    let (account, store) = icloud(3).await;

    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
    let requests = account.requests().await;
    assert!(
        !requests.iter().any(|r| r.contains("multiget")),
        "{requests:?}"
    );
    assert_eq!(requests.iter().filter(|r| r.starts_with("GET ")).count(), 3);
}

#[tokio::test]
async fn an_icloud_auth_error_for_a_gone_object_is_not_found_and_removes_it() {
    let (account, mut store) = icloud(3).await;
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, store.cursor.as_ref(), &known)
        .await
        .unwrap();
    account.edit(PERSONAL, |c| c.delete("e2.ics"));

    let page = run.next().await.unwrap().unwrap();

    assert_eq!(
        page.removed,
        [Href::from("/123456/calendars/personal/e2.ics")]
    );
    store.apply(page);
    assert_eq!(store.uids(), ["e1", "e3"]);
}

#[tokio::test]
async fn an_icloud_password_revoked_during_the_fetch_is_auth_and_removes_nothing() {
    let (account, store) = icloud(3).await;
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, store.cursor.as_ref(), &known)
        .await
        .unwrap();
    account.fake.state(PARTITION).user = "someone-else@icloud.com".into();

    let err = run.next().await.unwrap_err();

    assert!(matches!(err, Error::Auth(_)), "{err:?}");
}

#[tokio::test]
async fn an_unknown_cursor_is_cursor_expired_before_any_request() {
    let account = Account::fastmail(|c| events(c, 1)).await;
    let mut store = Store {
        cursor: Some(Cursor("v0:old".into())),
        ..Store::default()
    };

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::CursorExpired(_)), "{err:?}");
    assert!(account.requests().await.is_empty());
}

#[tokio::test]
async fn a_server_with_quirks_off_answers_404_in_a_multiget_and_it_is_removed() {
    let account = Account::fastmail(|c| {
        events(c, 2);
        c.quirks = ServerQuirks::default();
    })
    .await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| c.put("e1.ics", &event("e1", "Moved")));
    let known = store.known();
    let calendar = account.calendar(PERSONAL);
    let mut run = account
        .caldav
        .changes(calendar, store.cursor.as_ref(), &known)
        .await
        .unwrap();
    account.edit(PERSONAL, |c| c.delete("e1.ics"));

    let page = run.next().await.unwrap().unwrap();

    assert_eq!(page.removed, [path("e1.ics")]);
}

/// An RFC 5545 UTC time `days` from now.
fn days_from_now(days: i64) -> String {
    let at = jiff::Timestamp::now()
        .checked_add(jiff::SignedDuration::from_hours(24 * days))
        .unwrap();
    at.strftime("%Y%m%dT%H%M%SZ").to_string()
}

#[tokio::test]
async fn a_refused_listing_falls_back_to_a_time_range_query_and_removes_nothing() {
    let account = Account::fastmail(|c| {
        c.sync_collection = false;
        c.ctag = false;
        c.listing_refused = true;
        for (name, days) in [("soon", 10), ("past", -100), ("far", 2000)] {
            let ics = event(name, name);
            c.put_at(
                &format!("{name}.ics"),
                &ics,
                &days_from_now(days),
                &days_from_now(days + 1),
            );
        }
    })
    .await;
    let mut store = Store::default();
    store
        .objects
        .insert(path("far.ics"), ("\"stored\"".into(), event("far", "far")));
    let known = store.known();

    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &known)
        .await
        .unwrap();
    assert_eq!(run.coverage(), Coverage::TimeRange);
    while let Some(page) = run.next().await.unwrap() {
        store.apply(page);
    }

    // The far event is outside the range: not fetched, and not removed either.
    assert_eq!(store.uids(), ["far", "past", "soon"]);
    assert_eq!(store.objects[&path("far.ics")].0, "\"stored\"");
    assert!(store.cursor.is_some());
}

#[tokio::test]
async fn next_after_an_error_gives_nothing_and_no_cursor() {
    let account = Account::fastmail(|c| events(c, 150)).await;
    let mut store = Store::default();
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &HashMap::new())
        .await
        .unwrap();
    account.fake.state(HOST).faults.push_back((503, None));

    // A caller that retries the run instead of starting a new one.
    assert!(run.next().await.is_err());
    assert!(matches!(run.next().await, Ok(None)));
    assert!(!run.finished_cleanly());
    while let Ok(Some(page)) = run.next().await {
        store.apply(page);
    }

    assert!(store.objects.is_empty());
    assert_eq!(store.cursor, None);
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.objects.len(), 150);
}

#[tokio::test]
async fn removed_and_fetched_hrefs_keep_the_callers_spelling() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    // The caller stored every href with `%40` for `@`.
    store.objects = store
        .objects
        .drain()
        .map(|(href, object)| (Href::new(href.as_str().replace('@', "%40")), object))
        .collect();
    account.edit(PERSONAL, |c| {
        c.delete("e2.ics");
        c.put("e3.ics", &event("e3", "Moved"));
    });

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e3"]);
    assert_eq!(store.summary("e3"), "Moved");
    assert!(store.objects.keys().all(|h| h.as_str().contains("%40")));
}

#[tokio::test]
async fn a_truncated_whole_listing_is_confirmed_by_a_propfind_listing() {
    let account = Account::fastmail(|c| {
        events(c, 5);
        c.sync_limit = Some(2);
        // The sync answers lose e3; the PROPFIND listing still has it.
        c.sync_hides = vec!["e3.ics".into()];
    })
    .await;
    let mut store = Store::default();
    store.objects.insert(
        path("e3.ics"),
        ("\"e3.ics-3\"".into(), event("e3", "Event 3")),
    );
    let known = store.known();

    let run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &known)
        .await
        .unwrap();
    assert_eq!(run.coverage(), Coverage::Whole);
    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2", "e3", "e4", "e5"]);
}

#[tokio::test]
async fn an_href_on_another_host_fails_the_run_and_removes_nothing() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| c.foreign_hrefs = true);

    // A whole listing.
    store.cursor = None;
    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();
    assert!(
        matches!(&err, Error::Rejected(m) if m.contains("another host")),
        "{err:?}"
    );
    assert!(!err.is_transient());
    assert_eq!(store.uids(), ["e1", "e2", "e3"]);

    // A delta too.
    account.edit(PERSONAL, |c| c.put("e4.ics", &event("e4", "New")));
    let mut store = Store::default();
    account.edit(PERSONAL, |c| c.foreign_hrefs = false);
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.foreign_hrefs = true;
        c.put("e5.ics", &event("e5", "New"));
    });
    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();
    assert!(matches!(err, Error::Rejected(_)), "{err:?}");
}

#[tokio::test]
async fn a_multiget_cut_short_fails_and_removes_nothing() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.put("e1.ics", &event("e1", "Moved"));
        c.put("e2.ics", &event("e2", "Moved"));
        c.multiget_limit = Some(1);
        c.multiget_cut = true;
    });

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
}

#[tokio::test]
async fn an_href_a_multiget_leaves_out_is_checked_without_the_cyrus_quirk() {
    const SELF_HOSTED: &str = "lina@example.com";
    let account = Account::new(
        Arc::new(FakeCalDav::self_hosted(SELF_HOSTED).await),
        SELF_HOSTED,
        "dav.example.com",
    )
    .await;
    account.edit(PERSONAL, |c| events(c, 3));
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        for i in 1..=3 {
            c.put(&format!("e{i}.ics"), &event(&format!("e{i}"), "Moved"));
        }
        // Answers e1 only; e3 is gone, and the server says nothing of it.
        c.multiget_limit = Some(1);
        c.quirks.multiget_omits_missing = true;
    });
    let known = store.known();
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), store.cursor.as_ref(), &known)
        .await
        .unwrap();
    account.edit(PERSONAL, |c| c.delete("e3.ics"));

    let page = run.next().await.unwrap().unwrap();

    let path = |name: &str| Href::new(format!("/dav/calendars/lina/personal/{name}"));
    assert_eq!(page.objects.len(), 1);
    assert_eq!(page.removed, [path("e3.ics")]);
    assert_eq!(page.skipped, [path("e2.ics")]);
}

#[tokio::test]
async fn a_conflict_with_an_html_page_for_a_stored_token_is_cursor_expired() {
    for status in [409, 410, 412] {
        let account = Account::fastmail(|c| {
            events(c, 2);
            c.expired_status = Some(status);
        })
        .await;
        let mut store = Store::default();
        account.sync(PERSONAL, &mut store).await.unwrap();
        account.edit(PERSONAL, |c| {
            c.put("e3.ics", &event("e3", "New"));
            c.oldest_token = c.version;
        });

        let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

        assert!(matches!(err, Error::CursorExpired(_)), "{status}: {err:?}");
    }
}

#[tokio::test]
async fn an_object_the_server_will_not_give_is_skipped_not_removed() {
    let account = Account::fastmail(|c| {
        events(c, 3);
        c.objects.get_mut("e2.ics").unwrap().forbidden = true;
    })
    .await;
    let mut store = Store::default();

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e3"]);
    assert_eq!(store.skipped, [path("e2.ics")]);
    assert!(store.cursor.is_some());
}

#[tokio::test]
async fn an_icloud_403_to_the_get_and_to_the_propfind_is_a_skip() {
    let (account, mut store) = icloud(3).await;
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), store.cursor.as_ref(), &known)
        .await
        .unwrap();
    // e2 answers 403 to its GET and to its own PROPFIND.
    {
        let mut state = account.fake.state(PARTITION);
        state.faults.push_back((403, None));
        state.faults.push_back((403, None));
    }

    let page = run.next().await.unwrap().unwrap();

    assert!(page.removed.is_empty());
    assert_eq!(
        page.skipped,
        [Href::from("/123456/calendars/personal/e2.ics")]
    );
    assert!(page.cursor.is_some());
    store.apply(page);
    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
}

#[tokio::test]
async fn an_icloud_403_on_an_object_that_is_still_there_skips_it_and_removes_nothing() {
    let (account, mut store) = icloud(3).await;
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), store.cursor.as_ref(), &known)
        .await
        .unwrap();
    // One 403 on the GET of e2, which the server still has.
    account.fake.state(PARTITION).faults.push_back((403, None));

    let page = run.next().await.unwrap().unwrap();

    assert!(page.removed.is_empty());
    assert_eq!(
        page.skipped,
        [Href::from("/123456/calendars/personal/e2.ics")]
    );
    store.apply(page);
    assert_eq!(store.uids(), ["e1", "e2", "e3"]);
}

#[tokio::test]
async fn two_spellings_of_one_href_are_one_object() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    // Data from before the spelling fix: e1 and e2 also under `%40`, e2's copy stale.
    for name in ["e1.ics", "e2.ics"] {
        let (etag, ics) = store.objects[&path(name)].clone();
        let stale = if name == "e2.ics" {
            ("\"old\"".to_string(), event("e2", "Old"))
        } else {
            (etag, ics)
        };
        store
            .objects
            .insert(Href::new(path(name).as_str().replace('@', "%40")), stale);
    }
    account.edit(PERSONAL, |c| c.delete("e1.ics"));

    account.sync(PERSONAL, &mut store).await.unwrap();

    // e1 is gone under both spellings; e2 is one object with the server's text.
    assert_eq!(store.uids(), ["e2", "e3"]);
    assert_eq!(store.summary("e2"), "Event 2");
    assert_eq!(store.objects.len(), 2);
}

#[tokio::test]
async fn a_run_that_gave_its_last_page_finished_cleanly() {
    let account = Account::fastmail(|c| events(c, 150)).await;
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &HashMap::new())
        .await
        .unwrap();

    assert!(run.next().await.unwrap().is_some());
    assert!(!run.finished_cleanly(), "a page is still to come");
    assert!(run.next().await.unwrap().unwrap().cursor.is_some());
    assert!(run.finished_cleanly());
    assert!(run.next().await.unwrap().is_none());
    assert!(run.finished_cleanly());
}

#[tokio::test]
async fn a_time_range_run_on_a_ctag_server_commits_no_ctag_cursor() {
    let account = Account::fastmail(|c| {
        for name in ["e1", "e2"] {
            let ics = event(name, name);
            c.put_at(
                &format!("{name}.ics"),
                &ics,
                &days_from_now(3),
                &days_from_now(4),
            );
        }
        c.sync_collection = false;
        c.listing_refused = true;
    })
    .await;
    let mut store = Store::default();

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(store.uids(), ["e1", "e2"]);
    assert_eq!(store.cursor, Some(Cursor("listing".into())));
}

#[tokio::test]
async fn a_truncated_listing_whose_check_is_refused_is_unconfirmed_and_removes_nothing() {
    let account = Account::fastmail(|c| {
        events(c, 5);
        c.sync_limit = Some(2);
        c.sync_hides = vec!["e3.ics".into()];
        c.listing_refused = true;
    })
    .await;
    let mut store = Store::default();
    store.objects.insert(
        path("e3.ics"),
        ("\"e3.ics-3\"".into(), event("e3", "Event 3")),
    );
    let known = store.known();

    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), None, &known)
        .await
        .unwrap();

    assert_eq!(run.coverage(), Coverage::Unconfirmed);
    while let Some(page) = run.next().await.unwrap() {
        store.apply(page);
    }
    assert_eq!(store.uids(), ["e1", "e2", "e3", "e4", "e5"]);
}

/// An event with an inline attachment of `bytes` bytes.
fn with_attachment(uid: &str, bytes: usize) -> String {
    let attachment = format!(
        "ATTACH;ENCODING=BASE64;VALUE=BINARY:{}\r\nEND:VEVENT",
        "A".repeat(bytes)
    );
    event(uid, uid).replacen("END:VEVENT", &attachment, 1)
}

#[tokio::test]
async fn a_page_too_large_to_read_is_split_and_one_object_too_large_is_skipped() {
    const MB: usize = 1 << 20;
    let account = Account::fastmail(|c| events(c, 4)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    // 3 x 12 MB is over the 32 MB page limit; one 33 MB object is over it alone.
    account.edit(PERSONAL, |c| {
        for i in 1..=3 {
            c.put(
                &format!("e{i}.ics"),
                &with_attachment(&format!("e{i}"), 12 * MB),
            );
        }
        c.put("e4.ics", &with_attachment("e4", 33 * MB));
    });

    account.sync(PERSONAL, &mut store).await.unwrap();

    for name in ["e1.ics", "e2.ics", "e3.ics"] {
        assert!(store.objects[&path(name)].1.len() > 12 * MB, "{name}");
    }
    assert_eq!(store.skipped, [path("e4.ics")]);
    assert_eq!(store.summary("e4"), "Event 4");
    assert!(store.cursor.is_some());
}

#[tokio::test]
async fn an_icloud_object_too_large_to_read_is_skipped() {
    let (account, mut store) = icloud(2).await;
    account.edit(PERSONAL, |c| {
        c.put("e2.ics", &with_attachment("e2", 33 << 20));
    });

    account.sync(PERSONAL, &mut store).await.unwrap();

    assert_eq!(
        store.skipped,
        [Href::from("/123456/calendars/personal/e2.ics")]
    );
    assert!(store.cursor.is_some());
}

#[tokio::test]
async fn a_skipped_icloud_object_is_fetched_by_href_on_the_next_run() {
    let (account, mut store) = icloud(3).await;
    account.edit(PERSONAL, |c| c.put("e2.ics", &event("e2", "Moved")));
    let known = store.known();
    let mut run = account
        .caldav
        .changes(account.calendar(PERSONAL), store.cursor.as_ref(), &known)
        .await
        .unwrap();
    // One transient 403 on e2's GET; its PROPFIND says it is there.
    account.fake.state(PARTITION).faults.push_back((403, None));
    while let Some(page) = run.next().await.unwrap() {
        store.apply(page);
    }
    assert_eq!(store.summary("e2"), "Event 2");
    let skipped = std::mem::take(&mut store.skipped);
    assert_eq!(skipped, [Href::from("/123456/calendars/personal/e2.ics")]);

    // The next delta lists nothing new for e2; the caller asks for its skipped hrefs.
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.summary("e2"), "Event 2");
    let fetched = account
        .caldav
        .fetch(account.calendar(PERSONAL), &skipped)
        .await
        .unwrap();

    assert!(fetched.removed.is_empty() && fetched.skipped.is_empty());
    assert_eq!(fetched.objects.len(), 1);
    assert_eq!(fetched.objects[0].href, skipped[0]);
    assert!(fetched.objects[0].ics.contains("SUMMARY:Moved"));
}

#[tokio::test]
async fn a_skipped_object_is_fetched_by_href_with_a_multiget() {
    let account = Account::fastmail(|c| events(c, 3)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    account.edit(PERSONAL, |c| {
        c.put("e2.ics", &event("e2", "Moved"));
        c.objects.get_mut("e2.ics").unwrap().forbidden = true;
    });
    account.sync(PERSONAL, &mut store).await.unwrap();
    assert_eq!(store.skipped, [path("e2.ics")]);
    account.edit(PERSONAL, |c| {
        c.objects.get_mut("e2.ics").unwrap().forbidden = false
    });

    let fetched = account
        .caldav
        .fetch(account.calendar(PERSONAL), &store.skipped)
        .await
        .unwrap();

    assert_eq!(fetched.objects.len(), 1);
    assert!(fetched.objects[0].ics.contains("SUMMARY:Moved"));
    let foreign = [Href::from("https://evil.example.net/x.ics")];
    let err = account
        .caldav
        .fetch(account.calendar(PERSONAL), &foreign)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Rejected(_)), "{err:?}");
}

#[tokio::test]
async fn non_webdav_initial_sync_collection_answers_fall_back_to_listing() {
    let cases = [
        (200, "<html><body>Not supported</body></html>", "text/html"),
        (200, "", "text/plain"),
        (
            200,
            r#"<?xml version="1.0" encoding="utf-8"?><d:error xmlns:d="DAV:"/>"#,
            "application/xml",
        ),
        (
            207,
            r#"<?xml version="1.0" encoding="utf-8"?><d:multistatus xmlns:d="DAV:"/>"#,
            "application/xml",
        ),
        (
            404,
            r#"{"title":"not found","type":"caldav"}"#,
            "application/json",
        ),
        (412, "", "text/plain"),
        (422, "", "text/plain"),
    ];
    for (status, body, content_type) in cases {
        let account = Account::fastmail(|c| {
            events(c, 2);
            c.sync_response = Some((status, body.into(), content_type));
        })
        .await;
        let mut store = Store::default();

        account.sync(PERSONAL, &mut store).await.unwrap();

        assert_eq!(store.uids(), ["e1", "e2"], "status={status} body={body:?}");
        assert!(
            store
                .cursor
                .as_ref()
                .is_some_and(|c| c.0.starts_with("ctag:")),
            "status={status} cursor={:?}",
            store.cursor
        );
    }
}

#[tokio::test]
async fn non_webdav_delta_sync_collection_answer_still_fails_with_server_error() {
    let account = Account::fastmail(|c| events(c, 2)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    let before = store.cursor.clone();
    account.edit(PERSONAL, |c| {
        c.sync_response = Some((200, "<html>proxy glitch</html>".into(), "text/html"));
    });

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert_eq!(store.cursor, before);
    assert_eq!(store.uids(), ["e1", "e2"]);
}

#[tokio::test]
async fn captive_portal_html_on_every_request_still_fails_and_removes_nothing() {
    let account = Account::fastmail(|c| events(c, 2)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    store.cursor = None;
    let personal = format!("/dav/calendars/user/{FASTMAIL}/{PERSONAL}");
    account.fake.state(HOST).pages.push(personal);

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert_eq!(store.uids(), ["e1", "e2"]);
}

#[tokio::test]
async fn delta_404_on_sync_collection_still_fails_with_not_found() {
    let account = Account::fastmail(|c| events(c, 2)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    let before = store.cursor.clone();
    account.edit(PERSONAL, |c| {
        c.sync_response = Some((
            404,
            r#"{"title":"not found","type":"caldav"}"#.into(),
            "application/json",
        ));
    });

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    assert_eq!(store.cursor, before);
    assert_eq!(store.uids(), ["e1", "e2"]);
}

#[tokio::test]
async fn missing_collection_404_still_fails_with_not_found() {
    let account = Account::fastmail(|c| events(c, 2)).await;
    let mut store = Store::default();
    account.sync(PERSONAL, &mut store).await.unwrap();
    store.cursor = None;
    account.fake.state(HOST).collections.remove(PERSONAL);

    let err = account.sync(PERSONAL, &mut store).await.unwrap_err();

    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    assert_eq!(store.uids(), ["e1", "e2"]);
}
