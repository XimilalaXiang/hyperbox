//! The calendar conformance suite on the CalDAV source and [`CalDavFixture`] (Fastmail layout),
//! and the CalDAV cases beyond it: the Cyrus multiget, a cut between the listing and the fetch,
//! an endless 507, the iCloud layout, the calendar names, the objects a snapshot skips, a
//! window move, and the fallbacks of D5 (ctag, then a listing of every object, as a
//! `Collection` set) with an old Nextcloud's daily listing.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use hyperbox_conformance::caldav_calendar::CalDavFixture;
use hyperbox_conformance::calendar_suite::{CalendarFixture, Read, Run};
use hyperbox_sync::{AccountState, calendar_window};
use tokio::sync::Notify;

mod suite {
    hyperbox_conformance::calendar_suite!(
        hyperbox_conformance::caldav_calendar::CalDavFixture::fastmail
    );
}

const DAY_MS: i64 = 86_400_000;

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

fn titles(rows: &[(&str, &str)]) -> BTreeMap<String, String> {
    rows.iter()
        .map(|(uid, title)| (uid.to_string(), title.to_string()))
        .collect()
}

async fn arrives(notify: &Notify) {
    tokio::time::timeout(Duration::from_secs(60), notify.notified())
        .await
        .expect("the held read did not come");
}

/// Cyrus leaves a gone href out of a multiget. An object changed and then deleted between the
/// listing and the fetch is not removed by the omission alone (a short answer leaves out real
/// objects too); the next listing names it gone, and it is removed then.
#[tokio::test]
async fn multiget_that_omits_missing_hrefs_removes_them() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.put("b", "B2", now + DAY_MS);
    f.personal(|c| c.vanish = vec!["b.ics".into()]);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    run.stop().await;
}

/// A delta is cut after its `sync-collection` answered and before its `calendar-multiget` did.
/// Nothing of it is saved: the deleted event stays and the old cursor stays. The restart lists
/// the same changes again from the old token, and every change lands.
#[tokio::test]
async fn delta_cut_between_listing_and_multiget_loses_nothing() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let before = run.cursor();
    f.put("a", "A2", now + 2 * DAY_MS);
    f.delete("b");
    f.put("d", "D", now + 3 * DAY_MS);
    let held = Arc::new(Notify::new());
    f.personal(|c| c.hold = Some(("calendar-multiget", Arc::clone(&held))));
    run.engine().sync_calendar(run.account);
    arrives(&held).await;
    run.stop().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B"), ("c", "C")]));
    assert_eq!(run.cursor(), before);

    let reads = f.reads().len();
    run.open().await;
    run.refreshed().await;
    assert_eq!(f.reads()[reads], Read::Delta);
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C"), ("d", "D")]));
    assert!(run.cursor().is_some() && run.cursor() != before);
    run.stop().await;
}

/// A server that answers every `sync-collection` with a 507, a new token and no href: the read
/// stops after three rounds with a server error, and keeps the rows and the cursor. When the
/// server is well again, the changes land.
#[tokio::test]
async fn endless_507_stops_and_keeps_rows_and_cursor() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let before = run.cursor();
    f.put("a", "A2", now + DAY_MS);
    f.personal(|c| c.truncates_forever = true);
    let reads = f.reads().len();
    let state = run.refresh_to_end().await;
    assert!(matches!(state, AccountState::Offline(_)), "{state:?}");
    // Three truncated answers in a row that name nothing new.
    assert_eq!(f.reads().len() - reads, 3);
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    assert_eq!(run.cursor(), before);

    f.personal(|c| c.truncates_forever = false);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2")]));
    run.stop().await;
}

/// iCloud: the objects come with one GET each. The first fill, an edit and a deletion land.
#[tokio::test]
async fn icloud_reads_with_one_get_at_a_time() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B"), ("c", "C")]));
    f.put("a", "A2", now + 2 * DAY_MS);
    f.delete("b");
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C")]));
    run.stop().await;
}

/// The calendar names are saved with the first page, also for a calendar with no events (and
/// one without `sync-collection`); the task list is left out.
#[tokio::test]
async fn first_read_saves_every_calendar_with_its_name() {
    let f = CalDavFixture::fastmail().await;
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let mut names: Vec<String> = run
        .store()
        .calendars()
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    names.sort();
    assert_eq!(names, ["Holidays", "Personal & family", "Shared"]);
    assert!(run.titles().is_empty());
    assert_eq!(run.cursors().len(), 3);
    run.stop().await;
}

/// A snapshot whose multiget answers short (one object per answer) skips `b`: its row stays,
/// also through the next delta. A later snapshot with no skips still removes a deleted event.
#[tokio::test]
async fn snapshot_with_a_short_multiget_keeps_the_skipped_event() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.personal(|c| {
        c.multiget_limit = Some(1);
        c.expire_tokens();
    });
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));

    f.personal(|c| c.multiget_limit = None);
    f.delete("a");
    f.expire_cursors();
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("b", "B")]));
    run.stop().await;
}

/// A snapshot in which the server will not give `b` (no `calendar-data`, a 403) keeps its row,
/// also through the next delta.
#[tokio::test]
async fn snapshot_with_a_forbidden_object_keeps_its_event() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.personal(|c| {
        c.objects.get_mut("b.ics").unwrap().forbidden = true;
        c.expire_tokens();
    });
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.stop().await;
}

/// An object whose text does not parse keeps its old row, is asked for again (the cursor holds
/// it as skipped), and holds the sweep of a snapshot.
#[tokio::test]
async fn unreadable_object_keeps_its_row_and_is_asked_for_again() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.personal(|c| {
        let span = c.objects["b.ics"].span.clone();
        c.put_at(
            "b.ics",
            "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n",
            &span.0,
            &span.1,
        );
    });
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    let cursor = run.cursor().unwrap().0;
    assert!(
        cursor.contains(r#""skipped":{"#) && cursor.contains("b.ics"),
        "{cursor}"
    );
    f.expire_cursors();
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.stop().await;
}

/// iCloud: one object answers every GET with a 500. The delta skips it and goes on: the other
/// changes land, and so do the next deltas.
#[tokio::test]
async fn icloud_object_that_always_fails_does_not_stop_its_calendar() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.put("a", "A2", now + DAY_MS);
    f.put("b", "B2", now + DAY_MS);
    f.personal(|c| c.objects.get_mut("b.ics").unwrap().fails = true);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("b", "B")]));
    f.put("c", "C", now + DAY_MS);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("b", "B"), ("c", "C")]));
    run.stop().await;
}

/// The GETs of the personal calendar's objects the iCloud host got, by file name.
async fn gets(f: &CalDavFixture) -> Vec<String> {
    f.fake
        .requests(f.host())
        .await
        .into_iter()
        .filter(|r| r.starts_with("GET ") && r.contains("/personal/"))
        .map(|r| r.rsplit('/').next().unwrap().to_owned())
        .collect()
}

/// iCloud during an outage: every GET answers 500. The page fails after three GETs with a
/// server error; the rows, the cursor and its retry list stay. When the server is well again,
/// the changes land.
#[tokio::test]
async fn icloud_outage_stops_the_page_and_keeps_rows_and_cursor() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    let uids: Vec<String> = (0..40).map(|n| format!("e{n:02}")).collect();
    for uid in &uids {
        f.put(uid, "Old", now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let before = run.cursor();
    let old = run.titles();
    assert_eq!(old.len(), 40);
    for uid in &uids {
        f.put(uid, "New", now + DAY_MS);
    }
    f.personal(|c| c.objects.values_mut().for_each(|o| o.fails = true));
    let get = gets(&f).await.len();
    let state = run.refresh_to_end().await;
    assert!(matches!(state, AccountState::Offline(_)), "{state:?}");
    assert_eq!(gets(&f).await.len() - get, 3);
    assert_eq!(run.titles(), old);
    assert_eq!(run.cursor(), before);

    f.personal(|c| c.objects.values_mut().for_each(|o| o.fails = false));
    run.refresh().await;
    assert!(run.titles().values().all(|t| t == "New"));
    let cursor = run.cursor().unwrap().0;
    assert!(!cursor.contains(r#""skipped""#), "{cursor}");
    run.stop().await;
}

/// iCloud: the only two changed objects both answer 500. With no good answer in the page, the
/// server is down, not the objects: the page fails, and the rows and the cursor stay.
#[tokio::test]
async fn icloud_page_with_only_failures_stops() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let before = run.cursor();
    f.put("a", "A2", now + DAY_MS);
    f.put("b", "B2", now + DAY_MS);
    f.personal(|c| c.objects.values_mut().for_each(|o| o.fails = true));
    let state = run.refresh_to_end().await;
    assert!(matches!(state, AccountState::Offline(_)), "{state:?}");
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    assert_eq!(run.cursor(), before);
    run.stop().await;
}

/// iCloud: after a good GET, three objects in a row answer 500. That is an outage, not three
/// bad objects: the page fails there with a server error, and nothing of it is saved.
#[tokio::test]
async fn icloud_three_failures_in_a_row_stop_the_page() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    for uid in ["a", "b", "c", "d", "e"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let before = run.cursor();
    for uid in ["a", "b", "c", "d", "e"] {
        f.put(uid, &format!("{}2", uid.to_uppercase()), now + DAY_MS);
    }
    f.personal(|c| {
        for name in ["b.ics", "c.ics", "d.ics"] {
            c.objects.get_mut(name).unwrap().fails = true;
        }
    });
    let get = gets(&f).await.len();
    let state = run.refresh_to_end().await;
    assert!(matches!(state, AccountState::Offline(_)), "{state:?}");
    assert_eq!(gets(&f).await[get..], ["a.ics", "b.ics", "c.ics", "d.ics"]);
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B"), ("c", "C"), ("d", "D"), ("e", "E")])
    );
    assert_eq!(run.cursor(), before);
    run.stop().await;
}

/// A weekly series that began before the window is deleted on the server after the last
/// delta; then the month changes. The read lists the changes since the token before the new
/// window's snapshot, so the series goes (the sweep alone does not reach its row: the row has
/// the times of the first occurrence, before the window).
#[tokio::test]
async fn window_move_removes_a_series_deleted_since_the_last_delta() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let start = calendar_window(now).unwrap().start_ms - 10 * DAY_MS;
    let utc = |ms: i64| {
        jiff::Timestamp::from_millisecond(ms)
            .unwrap()
            .strftime("%Y%m%dT%H%M%SZ")
            .to_string()
    };
    let (dtstart, dtend) = (utc(start), utc(start + 3_600_000));
    let series = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//example.com//fake//EN\r\nBEGIN:VEVENT\r\n\
UID:series\r\nDTSTAMP:20261118T090000Z\r\nDTSTART:{dtstart}\r\nDTEND:{dtend}\r\n\
RRULE:FREQ=WEEKLY\r\nSUMMARY:Series\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    f.personal(|c| c.put_at("series.ics", &series, &dtstart, "29991231T000000Z"));
    f.put("a", "A", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    // The master shows as its occurrences, one row per week.
    let shown = run.titles();
    assert_eq!(shown.get("a").map(String::as_str), Some("A"));
    assert!(
        shown
            .iter()
            .any(|(key, title)| key.starts_with("series_") && title == "Series"),
        "{shown:?}"
    );
    f.personal(|c| c.delete("series.ics"));
    run.engine()
        .advance_clock(Duration::from_millis(31 * DAY_MS as u64));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    run.stop().await;
}

/// An event at the start of the old window is changed on the server after the last delta;
/// then the month changes, and the event is outside the new window. The new window's listing
/// does not name it, so the read fetches it as the delta names it: its new title lands.
#[tokio::test]
async fn window_move_fetches_an_event_changed_since_the_last_delta() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let early = calendar_window(now).unwrap().start_ms + DAY_MS;
    f.put("a", "A", now + DAY_MS);
    f.put("e", "E", early);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("e", "E")]));
    f.put("e", "E2", early);
    run.engine()
        .advance_clock(Duration::from_millis(31 * DAY_MS as u64));
    run.refresh().await;
    assert!(calendar_window(now + 31 * DAY_MS).unwrap().start_ms > early);
    assert_eq!(run.titles(), titles(&[("a", "A"), ("e", "E2")]));
    run.stop().await;
}

/// The requests to the personal calendar, as `METHOD [report] path`, that contain `what`.
async fn asked(f: &CalDavFixture, what: &str) -> usize {
    f.fake
        .requests(f.host())
        .await
        .into_iter()
        .filter(|r| r.contains("/personal/") && r.contains(what))
        .count()
}

/// Sets when the cursor's last listing of every object began; `None`: never.
fn listed_at(run: &Run<'_, CalDavFixture>, at: Option<i64>) {
    let cursor = run.cursor().unwrap();
    let mut state: serde_json::Value =
        serde_json::from_str(cursor.0.strip_prefix("caldav1:").unwrap()).unwrap();
    match at {
        Some(at) => state["listed_at"] = at.into(),
        None => {
            state.as_object_mut().unwrap().remove("listed_at");
        }
    }
    run.publish_cursor(&hyperbox_core::contract::calendar::CalendarCursor(format!(
        "caldav1:{state}"
    )));
}

/// A calendar without `sync-collection` falls back to its ctag and a listing of every object:
/// a `Collection` set, so an event beyond the window comes too. While the ctag stays, nothing
/// is fetched; when it changes, an event deleted outside the window goes and an edit lands.
#[tokio::test]
async fn ctag_calendar_lists_every_object_and_removes_a_deleted_one() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| c.sync_collection = false);
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B"), ("far", "Far")])
    );
    let multigets = asked(&f, "calendar-multiget").await;
    run.refresh().await;
    assert_eq!(asked(&f, "calendar-multiget").await, multigets);

    f.delete("far");
    f.put("b", "B2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B2")]));
    run.stop().await;
}

/// A calendar with neither `sync-collection` nor a ctag lists every object each round, and a
/// deletion goes, also outside the window. When the server then refuses that listing, the
/// window query still reads the calendar.
#[tokio::test]
async fn calendar_without_ctag_lists_every_round_and_falls_back_to_the_window() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| {
        c.sync_collection = false;
        c.ctag = false;
    });
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(run.titles().len(), 3);
    f.delete("b");
    f.delete("far");
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A")]));

    f.personal(|c| c.listing_refused = true);
    f.put("a", "A2", now + DAY_MS);
    f.put("c", "C", now + DAY_MS);
    let queries = asked(&f, "calendar-query").await;
    run.refresh().await;
    assert_eq!(asked(&f, "calendar-query").await, queries + 1);
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C")]));
    run.stop().await;
}

/// An old Nextcloud leaves a deletion out of `sync-collection`: the delta keeps the event. The
/// daily listing of every object finds it, and only it goes.
#[tokio::test]
async fn nextcloud_daily_listing_finds_a_deletion_the_delta_missed() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    // The first fill lists every object.
    assert_eq!(run.titles().len(), 4);
    f.delete("b");
    f.delete("far");
    f.put("c", "C2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B"), ("c", "C2"), ("far", "Far")])
    );
    // Less than a day after the last listing: still no listing.
    listed_at(&run, Some(now_ms() - DAY_MS + 3_600_000));
    run.refresh().await;
    assert_eq!(run.titles().len(), 4);

    listed_at(&run, Some(now_ms() - DAY_MS - 1));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("c", "C2")]));
    run.stop().await;
}

/// A `Collection` set (a ctag calendar) is cut after its first page. Until it ends, the old
/// rows and the old cursor stay. The restart ends the set: the deleted events are gone (also
/// the one outside the window) and every other event stays.
#[tokio::test]
async fn collection_listing_cut_between_pages_still_removes_the_deleted_event() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.page_size(2);
    f.personal(|c| c.sync_collection = false);
    for uid in ["a", "b", "c", "d", "e"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(run.titles().len(), 6);
    let before = run.cursor();
    f.delete("c");
    f.delete("far");
    f.put("e", "E2", now + DAY_MS);
    // The refused `sync-collection`, the first page, then the second page is held.
    let reads = f.reads().len();
    let cut = f.cut_after(1);
    run.engine().sync_calendar(run.account);
    arrives(&cut).await;
    run.stop().await;
    assert_eq!(&f.reads()[reads..], [Read::Snapshot, Read::Next]);
    assert!(run.titles().contains_key("c") && run.titles().contains_key("far"));
    assert_eq!(run.titles()["e"], "E");
    assert_eq!(run.cursor(), before);

    run.open().await;
    run.refreshed().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B"), ("d", "D"), ("e", "E2")])
    );
    assert!(run.cursor().is_some() && run.cursor() != before);
    run.stop().await;
}

/// An old Nextcloud's daily listing is cut after the listing, before its first fetch. Nothing
/// is saved; the restart lists again (the cursor's listing time did not move) and the missed
/// deletion goes.
#[tokio::test]
async fn nextcloud_listing_cut_before_the_fetch_loses_nothing() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.delete("b");
    f.put("a", "A2", now + DAY_MS);
    listed_at(&run, None);
    let before = run.cursor();
    let held = Arc::new(Notify::new());
    f.personal(|c| c.hold = Some(("calendar-multiget", Arc::clone(&held))));
    run.engine().sync_calendar(run.account);
    arrives(&held).await;
    run.stop().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B"), ("c", "C")]));
    assert_eq!(run.cursor(), before);

    run.open().await;
    run.refreshed().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C")]));
    run.stop().await;
}

/// iCloud: an object is deleted after the delta listed it, so its GET answers 403. The
/// object's own PROPFIND says 404: it is removed in the same refresh. An object the server
/// will not give (403, and its PROPFIND still finds it) keeps its row.
#[tokio::test]
async fn icloud_get_of_a_deleted_object_removes_it() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    for uid in ["a", "b", "c"] {
        f.put(uid, &format!("{}2", uid.to_uppercase()), now + DAY_MS);
    }
    f.personal(|c| {
        c.vanish = vec!["b.ics".into()];
        c.objects.get_mut("c.ics").unwrap().forbidden = true;
    });
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C")]));
    run.stop().await;
}

/// iCloud, a calendar the account lost: each GET answers 403, each object's PROPFIND 404, and
/// the calendar's own PROPFIND 403. That is the whole calendar refused, not objects gone:
/// nothing is removed.
#[tokio::test]
async fn icloud_calendar_wide_403_removes_nothing() {
    let f = CalDavFixture::icloud().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.put("a", "A2", now + DAY_MS);
    f.put("b", "B2", now + DAY_MS);
    f.personal(|c| c.revoked = true);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));
    run.stop().await;
}

/// The listings of every object of the personal calendar (a PROPFIND of the collection; a
/// calendar with a token reads no ctag).
async fn listings(f: &CalDavFixture) -> usize {
    f.fake
        .requests(f.host())
        .await
        .into_iter()
        .filter(|r| r.starts_with("PROPFIND") && r.ends_with("/personal/"))
        .count()
}

/// The time until the next daily listing is due, as the cursor says.
fn next_listing_in(run: &Run<'_, CalDavFixture>) -> i64 {
    let cursor = run.cursor().unwrap();
    let state: serde_json::Value =
        serde_json::from_str(cursor.0.strip_prefix("caldav1:").unwrap()).unwrap();
    state["listed_at"].as_i64().unwrap() + DAY_MS - now_ms()
}

/// An old Nextcloud's daily listing answers 400. The listing is an extra: the delta's edit
/// still lands, nothing is removed, and the listing waits a day; it is not tried each round.
/// When it works again, the missed deletion goes.
#[tokio::test]
async fn nextcloud_daily_listing_refused_with_400_keeps_the_delta() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    for uid in ["a", "b", "c"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.delete("b");
    f.put("a", "A2", now + DAY_MS);
    listed_at(&run, None);
    f.personal(|c| c.listing_status = Some(400));
    let before = listings(&f).await;
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("b", "B"), ("c", "C")]));
    assert_eq!(listings(&f).await, before + 1);
    assert!(next_listing_in(&run) > DAY_MS - 60_000);

    f.put("c", "C2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A2"), ("b", "B"), ("c", "C2")])
    );
    assert_eq!(listings(&f).await, before + 1);

    f.personal(|c| c.listing_status = None);
    listed_at(&run, Some(now_ms() - DAY_MS - 1));
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A2"), ("c", "C2")]));
    run.stop().await;
}

/// A big old Nextcloud calendar hits a proxy's time limit on the daily listing (504). The
/// deltas still land, and the listing is tried again after an hour, not each round.
#[tokio::test]
async fn nextcloud_listing_504_keeps_the_deltas_and_tries_again_in_an_hour() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    f.page_size(2);
    for uid in ["a", "b", "c", "d", "e"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.delete("b");
    f.put("a", "A2", now + DAY_MS);
    listed_at(&run, None);
    f.personal(|c| c.listing_status = Some(504));
    let before = listings(&f).await;
    run.refresh().await;
    assert_eq!(run.titles().len(), 5);
    assert_eq!(run.titles()["a"], "A2");
    assert_eq!(listings(&f).await, before + 1);
    let wait = next_listing_in(&run);
    assert!(wait > 3_600_000 - 60_000 && wait <= 3_600_000, "{wait}");

    f.put("e", "E2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(run.titles()["e"], "E2");
    assert_eq!(listings(&f).await, before + 1);

    // An hour later the proxy lets it through.
    f.personal(|c| c.listing_status = None);
    listed_at(&run, Some(now_ms() - DAY_MS - 1));
    run.refresh().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A2"), ("c", "C"), ("d", "D"), ("e", "E2")])
    );
    run.stop().await;
}

/// A refused sign-in on the daily listing still stops the calendar as before: nothing lands,
/// the cursor stays, and the person is asked to sign in.
#[tokio::test]
async fn nextcloud_listing_auth_error_still_stops() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    f.put("a", "A", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.put("a", "A2", now + DAY_MS);
    listed_at(&run, None);
    let before = run.cursor();
    f.personal(|c| c.listing_status = Some(401));
    assert_eq!(run.refresh_to_end().await, AccountState::SignInNeeded);
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    assert_eq!(run.cursor(), before);
    run.stop().await;
}

/// The clock was ahead once, so the last listing time is 10 days ahead. The listing is due
/// anyway: the deletion the delta missed goes, and the next round lists no more.
#[tokio::test]
async fn nextcloud_listing_time_ahead_of_the_clock_still_lists() {
    let f = CalDavFixture::nextcloud().await;
    let now = now_ms();
    for uid in ["a", "b"] {
        f.put(uid, &uid.to_uppercase(), now + DAY_MS);
    }
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.delete("b");
    listed_at(&run, Some(now + 10 * DAY_MS));
    let before = listings(&f).await;
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    run.refresh().await;
    assert_eq!(listings(&f).await, before + 1);
    run.stop().await;
}

/// A ctag calendar whose listing names no object and no 507 (the server read Depth 1 as Depth
/// 0) is not a `Collection` set: no row is swept, the window query reads the change.
#[tokio::test]
async fn ctag_calendar_empty_listing_keeps_every_row() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| c.sync_collection = false);
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.personal(|c| c.listing_empty = true);
    f.put("b", "B2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B2"), ("far", "Far")])
    );
    run.stop().await;
}

/// A ctag calendar's listing is cut with a 507: the read is a `Window` set, never a
/// `Collection` one. The event outside the window stays; the event deleted in the window goes.
#[tokio::test]
async fn ctag_calendar_listing_cut_with_507_is_a_window_set() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| c.sync_collection = false);
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    f.personal(|c| c.listing_limit = Some(1));
    f.delete("b");
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("far", "Far")]));
    run.stop().await;
}

/// A ctag calendar read by a listing: the month changes and the ctag stays. The listing covers
/// every window, so nothing is read again and every row stays; a later change lands.
#[tokio::test]
async fn ctag_calendar_window_move_reads_without_a_new_listing() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let later = calendar_window(now).unwrap().end_ms + 10 * DAY_MS;
    f.personal(|c| c.sync_collection = false);
    f.put("a", "A", now + DAY_MS);
    f.put("later", "Later", later);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    let multigets = asked(&f, "calendar-multiget").await;
    run.engine()
        .advance_clock(Duration::from_millis(31 * DAY_MS as u64));
    run.refresh().await;
    assert_eq!(asked(&f, "calendar-multiget").await, multigets);
    assert_eq!(asked(&f, "calendar-query").await, 0);
    assert_eq!(run.titles(), titles(&[("a", "A"), ("later", "Later")]));

    f.put("later", "Later2", later);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("later", "Later2")]));
    run.stop().await;
}

/// A cPanel-like CalDAV server does not advertise `DAV:sync-collection` in `supported-report-set`
/// and returns a 200 non-WebDAV body if `sync-collection` is sent anyway. After listing calendars,
/// the sync engine skips `sync-collection` and falls back to `PROPFIND` + `calendar-multiget`.
#[tokio::test]
async fn cpanel_calendar_without_sync_collection_report_syncs_and_removes_deletions() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| {
        c.sync_collection = false;
        c.ctag = false;
        c.supported_reports = Some(vec![
            ("d", "expand-property"),
            ("d", "principal-property-search"),
            ("c", "calendar-multiget"),
            ("c", "free-busy-query"),
            ("c", "calendar-query"),
        ]);
        c.sync_response = Some((
            200,
            "<html><body>Unsupported REPORT</body></html>".into(),
            "text/html",
        ));
    });
    f.put("a", "A", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(asked(&f, "sync-collection").await, 0);
    assert_eq!(run.titles(), titles(&[("a", "A"), ("far", "Far")]));

    f.delete("far");
    f.put("a", "A2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(asked(&f, "sync-collection").await, 0);
    assert_eq!(run.titles(), titles(&[("a", "A2")]));
    run.stop().await;
}

/// Even when `supported-report-set` is absent, a server that answers the initial empty-token
/// `sync-collection` with a 200 non-WebDAV body falls back cleanly to `PROPFIND` + `multiget`.
#[tokio::test]
async fn non_webdav_sync_collection_answer_without_supported_report_set_falls_back() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    f.personal(|c| {
        c.sync_collection = false;
        c.ctag = false;
        c.sync_response = Some((200, "not webdav xml".into(), "text/plain"));
    });
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert!(asked(&f, "sync-collection").await >= 1);
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B")]));

    f.delete("b");
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A")]));
    run.stop().await;
}

/// A Mail.ru-like CalDAV server omits `DAV:supported-report-set` and `DAV:sync-token`,
/// advertises `getctag`, and answers 404 to `REPORT sync-collection`. The initial probe falls
/// back to `getctag` and `PROPFIND Depth 1`, so events sync, unchanged refreshes skip
/// `multiget`, and later edits and deletions land.
#[tokio::test]
async fn mailru_404_sync_collection_without_supported_report_set_syncs_and_removes_deletions() {
    let f = CalDavFixture::fastmail().await;
    let now = now_ms();
    let far = calendar_window(now).unwrap().end_ms + 30 * DAY_MS;
    f.personal(|c| {
        c.sync_collection = false;
        c.ctag = true;
        c.supported_reports = None;
        c.sync_response = Some((
            404,
            r#"{"title":"not found","type":"caldav"}"#.into(),
            "application/json",
        ));
    });
    f.put("a", "A", now + DAY_MS);
    f.put("b", "B", now + DAY_MS);
    f.put("far", "Far", far);
    let mut run = Run::start(&f).await;
    run.refreshed().await;
    assert_eq!(
        run.titles(),
        titles(&[("a", "A"), ("b", "B"), ("far", "Far")])
    );

    // Unchanged ctag: no new multiget and no extra sync-collection probe.
    let multigets = asked(&f, "calendar-multiget").await;
    let syncs = asked(&f, "sync-collection").await;
    assert!(syncs >= 1);
    run.refresh().await;
    assert_eq!(asked(&f, "calendar-multiget").await, multigets);
    assert_eq!(asked(&f, "sync-collection").await, syncs);

    // A change bumps the ctag; the fallback listing brings the edit and removes the deletion.
    f.delete("far");
    f.put("b", "B2", now + DAY_MS);
    run.refresh().await;
    assert_eq!(run.titles(), titles(&[("a", "A"), ("b", "B2")]));
    run.stop().await;
}
