//! `GraphMail` on the fake Graph mail service: the folder list, the first sync, a
//! second sync from the delta links (adds, changes, moves and deletes), an expired cursor, paging,
//! throttling, a refused sign-in, an interrupted first sync, folders deleted mid-round, and
//! both link forms Graph sends.
use std::collections::{BTreeMap, BTreeSet};

use hyperbox_conformance::gmail::FakeToken;
use hyperbox_conformance::graph_mail::{
    CLIENTS, DRAFTS, Expiry, FakeGraphMail, INBOX, JUNK, PROJECTS, SENT, TOKEN, TRASH,
};
use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::FolderRole;
use hyperbox_core::contract::source::{Change, Changes, MailSource, RemoteSummary, SyncCursor};
use hyperbox_graph::{GraphMail, MailboxLimit};
use serde_json::json;

fn source(fake: &FakeGraphMail) -> GraphMail {
    GraphMail::routed(FakeToken::new(TOKEN), &fake.uri(), &MailboxLimit::new()).unwrap()
}

/// Every call until `more` is false; the changes in order and the last cursor.
async fn drain(
    mail: &GraphMail,
    since: Option<&SyncCursor>,
    limit: usize,
) -> (Vec<Change>, SyncCursor) {
    let mut changes = Vec::new();
    let mut cursor = since.cloned();
    for _ in 0..1_000 {
        let page = mail.sync(cursor.as_ref(), limit).await.unwrap();
        changes.extend(page.changes);
        cursor = Some(page.cursor);
        if !page.more {
            return (changes, cursor.unwrap());
        }
    }
    panic!("the sync never ended");
}

fn summaries(changes: &[Change]) -> Vec<&RemoteSummary> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Summary(s) => Some(s),
            _ => None,
        })
        .collect()
}

fn ids(changes: &[Change]) -> Vec<String> {
    summaries(changes)
        .iter()
        .map(|s| s.remote_id.clone())
        .collect()
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

/// `count` messages in `folder`, `{prefix}{n}`, the higher `n` the newer.
fn seed(fake: &FakeGraphMail, folder: &str, prefix: &str, count: usize) -> Vec<String> {
    (0..count)
        .map(|n| {
            let id = format!("{prefix}{n:02}");
            let received = format!("2026-11-{:02}T{:02}:00:00Z", 1 + n / 24, n % 24);
            fake.deliver(folder, &id, &format!("Subject {id}"), &received);
            id
        })
        .collect()
}

#[tokio::test]
async fn folders_have_roles_and_children_without_search_folders_or_the_outbox() {
    let fake = FakeGraphMail::start().await;
    let mail = source(&fake);

    let folders = mail.folders().await.unwrap();

    let listed: Vec<(&str, &str, Option<FolderRole>)> = folders
        .iter()
        .map(|f| (f.remote_id.as_str(), f.name.as_str(), f.role))
        .collect();
    assert_eq!(
        listed,
        [
            (INBOX, "Inbox", Some(FolderRole::Inbox)),
            (SENT, "Sent Items", Some(FolderRole::Sent)),
            (DRAFTS, "Drafts", Some(FolderRole::Drafts)),
            (TRASH, "Deleted Items", Some(FolderRole::Trash)),
            (JUNK, "Junk Email", Some(FolderRole::Spam)),
            (PROJECTS, "Projects", None),
            (CLIENTS, "Clients", None),
        ]
    );
    // The well-known names are read once: a second list asks only for the lists.
    fake.take_seen();
    mail.folders().await.unwrap();
    let paths: Vec<String> = fake.take_seen().into_iter().map(|s| s.path).collect();
    assert!(
        paths
            .iter()
            .all(|p| p == "/v1.0/me/mailFolders" || p.ends_with("/childFolders")),
        "{paths:?}"
    );
    // Three folders per page: the top list took three pages.
    assert_eq!(
        paths
            .iter()
            .filter(|p| *p == "/v1.0/me/mailFolders")
            .count(),
        3
    );
}

#[tokio::test]
async fn first_sync_gives_every_folder_headers_only_newest_first_with_immutable_ids() {
    let fake = FakeGraphMail::start().await;
    let inbox = seed(&fake, INBOX, "in", 5);
    seed(&fake, SENT, "se", 2);
    seed(&fake, CLIENTS, "cl", 1);
    let mail = source(&fake);

    let (changes, _) = drain(&mail, None, 2).await;

    let got = ids(&changes);
    assert_eq!(
        got.iter().cloned().collect::<BTreeSet<_>>(),
        set(&[
            "in00", "in01", "in02", "in03", "in04", "se00", "se01", "cl00"
        ])
    );
    assert_eq!(got.len(), 8, "no message twice: {got:?}");
    let inbox_order: Vec<&String> = got.iter().filter(|id| id.starts_with("in")).collect();
    let mut newest_first = inbox.clone();
    newest_first.reverse();
    assert_eq!(inbox_order, newest_first.iter().collect::<Vec<_>>());
    // The folders take turns: the first page of every folder comes before the Inbox's last.
    let last_inbox = got.iter().rposition(|id| id.starts_with("in")).unwrap();
    assert!(
        got.iter().position(|id| id == "cl00").unwrap() < last_inbox,
        "{got:?}"
    );

    let first = summaries(&changes)
        .into_iter()
        .find(|s| s.remote_id == "in04")
        .unwrap();
    assert_eq!(first.folders, [INBOX]);
    assert_eq!(first.provider_thread.as_deref(), Some("conv-in04"));
    assert!(!first.arrived && !first.flags.seen);
    let headers = String::from_utf8(first.headers.clone()).unwrap();
    assert!(
        headers.contains("Message-ID: <in04@example.com>\r\n"),
        "{headers}"
    );
    assert!(headers.contains("Subject: Subject in04\r\n"), "{headers}");

    let deltas: Vec<_> = fake
        .take_seen()
        .into_iter()
        .filter(|s| s.path.ends_with("/messages/delta"))
        .collect();
    assert!(!deltas.is_empty());
    for seen in &deltas {
        assert!(
            seen.prefer.contains(r#"IdType="ImmutableId""#),
            "{}",
            seen.prefer
        );
        assert!(
            seen.prefer.contains("odata.maxpagesize=2"),
            "{}",
            seen.prefer
        );
    }
    for first in deltas.iter().filter(|s| !s.query.contains("skiptoken")) {
        let query: BTreeMap<String, String> = url_query(&first.query);
        assert_eq!(query["$orderby"], "receivedDateTime desc");
        let fields: Vec<&str> = query["$select"].split(',').collect();
        assert!(fields.contains(&"internetMessageId"), "{fields:?}");
        assert!(
            !fields.iter().any(|f| *f == "body" || *f == "uniqueBody"),
            "headers only: {fields:?}"
        );
    }
}

fn url_query(query: &str) -> BTreeMap<String, String> {
    reqwest::Url::parse(&format!("http://x/?{query}"))
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

#[tokio::test]
async fn second_sync_from_the_delta_links_gives_adds_changes_moves_and_deletes() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 4);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;

    fake.deliver(INBOX, "new", "Fresh", "2026-11-20T09:00:00Z");
    fake.mark_read("in00");
    fake.move_to("in01", CLIENTS);
    fake.delete("in02");
    let (changes, cursor) = drain(&mail, Some(&cursor), 10).await;

    let by_id: BTreeMap<&str, &RemoteSummary> = summaries(&changes)
        .into_iter()
        .map(|s| (s.remote_id.as_str(), s))
        .collect();
    assert!(by_id["new"].arrived, "new mail in the Inbox has arrived");
    assert!(by_id["in00"].flags.seen && !by_id["in00"].arrived);
    assert_eq!(
        by_id["in01"].folders,
        [CLIENTS],
        "the move shows in its new folder"
    );
    assert!(!by_id["in01"].arrived);
    assert!(
        !by_id.contains_key("in03"),
        "an unchanged message does not come again"
    );
    let others: Vec<&Change> = changes
        .iter()
        .filter(|c| !matches!(c, Change::Summary(_)))
        .collect();
    assert_eq!(
        others,
        [
            &Change::Folders {
                remote_id: "in01".into(),
                folders: vec![CLIENTS.into()],
            },
            &Change::Deleted {
                remote_id: "in02".into(),
            },
        ],
        "a move is never a delete"
    );

    // Nothing changed: one delta page per folder and no message.
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert!(changes.is_empty(), "{changes:?}");
}

#[tokio::test]
async fn a_move_between_folders_is_never_a_delete_whatever_folder_comes_first() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, CLIENTS, "cl", 1);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;

    // Clients is synced after the Inbox: the Inbox gives the message first, then Clients its
    // `@removed`.
    fake.move_to("cl00", INBOX);
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;

    assert!(
        !changes.iter().any(|c| matches!(c, Change::Deleted { .. })),
        "{changes:?}"
    );
    assert!(changes.contains(&Change::Folders {
        remote_id: "cl00".into(),
        folders: vec![INBOX.into()],
    }));
}

#[tokio::test]
async fn an_expired_cursor_is_cursor_expired_and_a_full_sync_gives_all_mail_again() {
    for expiry in [Expiry::Gone, Expiry::SyncStateNotFound] {
        let fake = FakeGraphMail::start().await;
        fake.state().expiry = expiry;
        seed(&fake, INBOX, "in", 3);
        let mail = source(&fake);
        let (_, cursor) = drain(&mail, None, 10).await;

        fake.expire_links();
        let err = mail.sync(Some(&cursor), 10).await.unwrap_err();
        assert!(
            matches!(err, Error::CursorExpired(_)),
            "{expiry:?}: {err:?}"
        );

        let (changes, _) = drain(&mail, None, 10).await;
        assert_eq!(
            ids(&changes).into_iter().collect::<BTreeSet<_>>(),
            set(&["in00", "in01", "in02"])
        );
    }
    // A cursor this source did not make is expired too: never a request with it.
    let fake = FakeGraphMail::start().await;
    let err = source(&fake)
        .sync(Some(&SyncCursor("12345".into())), 10)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::CursorExpired(_)), "{err:?}");
    assert!(fake.take_seen().is_empty());
}

#[tokio::test]
async fn pages_follow_the_server_page_size_and_more_until_the_last_folder_ends() {
    let fake = FakeGraphMail::start().await;
    fake.state().max_page = Some(2);
    seed(&fake, INBOX, "in", 5);
    let mail = source(&fake);

    let mut cursor = None;
    let mut pages: Vec<Changes> = Vec::new();
    loop {
        assert!(pages.len() < 100, "the sync never ended");
        let page = mail.sync(cursor.as_ref(), 100).await.unwrap();
        cursor = Some(page.cursor.clone());
        let more = page.more;
        pages.push(page);
        if !more {
            break;
        }
    }
    let inbox_pages: Vec<usize> = pages
        .iter()
        .map(|p| {
            ids(&p.changes)
                .iter()
                .filter(|id| id.starts_with("in"))
                .count()
        })
        .filter(|&n| n > 0)
        .collect();
    assert_eq!(inbox_pages, [2, 2, 1]);
    // Seven folders: one page for each of the six empty ones, three for the Inbox.
    assert_eq!(pages.len(), 3 + 6);
    let all: Vec<String> = pages.iter().flat_map(|p| ids(&p.changes)).collect();
    assert_eq!(all.len(), 5);
}

#[tokio::test]
async fn a_throttled_page_is_a_server_error_with_its_wait_and_the_same_page_comes_after() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 4);
    let mail = source(&fake);
    let first = mail.sync(None, 2).await.unwrap();
    assert_eq!(ids(&first.changes), ["in03", "in02"]);

    fake.fault(429, Some("1"), Some("ApplicationThrottled"));
    let err = mail.sync(Some(&first.cursor), 2).await.unwrap_err();
    assert!(
        matches!(
            err,
            Error::Server {
                retry_after: Some(1),
                ..
            }
        ),
        "{err:?}"
    );
    fake.fault(503, None, None);
    let err = mail.sync(Some(&first.cursor), 2).await.unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");

    // The cursor did not move: the next try gives the next folder's page, and the Inbox's
    // second page comes in its turn.
    let (rest, _) = drain(&mail, Some(&first.cursor), 2).await;
    assert_eq!(ids(&rest), ["in01", "in00"]);
}

#[tokio::test]
async fn a_refused_sign_in_refreshes_once_then_stops_as_auth() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 1);
    let token = FakeToken::rotating(&["old-token", TOKEN]);
    let mail = GraphMail::routed(token.clone(), &fake.uri(), &MailboxLimit::new()).unwrap();
    let (changes, _) = drain(&mail, None, 10).await;
    assert_eq!(ids(&changes), ["in00"]);
    assert_eq!(token.invalidated(), ["old-token"]);

    let fake = FakeGraphMail::start().await;
    let token = FakeToken::rotating(&["old-token", "older-token"]);
    let mail = GraphMail::routed(token.clone(), &fake.uri(), &MailboxLimit::new()).unwrap();
    let err = mail.sync(None, 10).await.unwrap_err();
    assert!(matches!(err, Error::Auth(_)), "{err:?}");
    assert_eq!(
        fake.take_seen().len(),
        2,
        "one try and one after the refresh, no more"
    );
}

/// The worst interrupted case of a first sync: cut off mid-way (a failed page, a lost answer, a
/// removal check that fails), then a restart from the saved cursor in a new process. Every
/// message comes, and no saved page gives a message twice.
#[tokio::test]
async fn an_interrupted_first_sync_resumes_with_no_lost_and_no_doubled_messages() {
    let fake = FakeGraphMail::start().await;
    let inbox = seed(&fake, INBOX, "in", 25);
    let clients = seed(&fake, CLIENTS, "cl", 7);
    let limit = 5;

    // What the engine saved: the changes and the cursor of each call that returned.
    let mut saved: Vec<String> = Vec::new();
    let mut cursor: Option<SyncCursor> = None;
    let mail = source(&fake);
    for _ in 0..3 {
        let page = mail.sync(cursor.as_ref(), limit).await.unwrap();
        saved.extend(ids(&page.changes));
        cursor = Some(page.cursor);
    }
    // Cut off: the next page fails.
    fake.fault(503, None, None);
    assert!(mail.sync(cursor.as_ref(), limit).await.is_err());
    // An answer lost on the way: the engine never saved it.
    mail.sync(cursor.as_ref(), limit).await.unwrap();
    drop(mail);

    // A new process, from the saved cursor.
    let restarted = source(&fake);
    let (rest, _) = drain(&restarted, cursor.as_ref(), limit).await;
    saved.extend(ids(&rest));

    let expected: BTreeSet<String> = inbox.into_iter().chain(clients).collect();
    assert_eq!(saved.iter().cloned().collect::<BTreeSet<_>>(), expected);
    assert_eq!(
        saved.len(),
        expected.len(),
        "a message came twice: {saved:?}"
    );
}

/// A page link that expired mid-way through a first sync: `CursorExpired`, and the full sync
/// from the start gives every message.
#[tokio::test]
async fn a_first_sync_whose_page_link_expired_starts_again_and_gives_every_message() {
    let fake = FakeGraphMail::start().await;
    let inbox = seed(&fake, INBOX, "in", 6);
    let mail = source(&fake);
    let page = mail.sync(None, 2).await.unwrap();
    assert!(page.more);

    fake.expire_links();
    // The other folders take their turns until the Inbox's page link comes again.
    let mut cursor = page.cursor;
    let err = loop {
        match mail.sync(Some(&cursor), 2).await {
            Ok(page) => {
                assert!(page.more);
                cursor = page.cursor;
            }
            Err(err) => break err,
        }
    };
    assert!(matches!(err, Error::CursorExpired(_)), "{err:?}");
    let (changes, _) = drain(&mail, None, 2).await;
    assert_eq!(
        ids(&changes).into_iter().collect::<BTreeSet<_>>(),
        inbox.into_iter().collect::<BTreeSet<_>>()
    );
}

/// A removal whose check fails ends the call before its cursor: the same page comes again, and
/// the move is not lost.
#[tokio::test]
async fn a_removal_check_that_fails_gives_the_page_again() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 2);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;
    fake.move_to("in00", TRASH);

    fake.state().failed_message_reads = 1;
    let err = mail.sync(Some(&cursor), 10).await.unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");

    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert!(changes.contains(&Change::Folders {
        remote_id: "in00".into(),
        folders: vec![TRASH.into()],
    }));
    assert!(!changes.iter().any(|c| matches!(c, Change::Deleted { .. })));
}

/// A removal check that gets a 404 with another code than `ErrorItemNotFound` (here a
/// mailbox off REST) is an error, not a delete: the same page comes again and the move shows.
#[tokio::test]
async fn a_removal_check_with_another_404_is_an_error_and_never_a_delete() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 2);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;
    fake.move_to("in00", TRASH);

    {
        let mut state = fake.state();
        state.failed_message_reads = 1;
        state.message_read_failure = Some((404, "MailboxNotEnabledForRESTAPI"));
    }
    let err = mail.sync(Some(&cursor), 10).await.unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");

    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert!(changes.contains(&Change::Folders {
        remote_id: "in00".into(),
        folders: vec![TRASH.into()],
    }));
    assert!(!changes.iter().any(|c| matches!(c, Change::Deleted { .. })));

    // `ErrorItemNotFound` is the delete.
    fake.delete("in01");
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert!(changes.contains(&Change::Deleted {
        remote_id: "in01".into(),
    }));
}

/// Two folders deleted for good while one of them has a saved page link (Deleted Items
/// emptied mid-way through a first sync): they leave the cursor, and the sync ends, also after
/// a restart from the saved cursor. The next round does not ask for them.
#[tokio::test]
async fn folders_deleted_mid_round_leave_the_cursor_and_the_sync_ends() {
    let fake = FakeGraphMail::start().await;
    let inbox = seed(&fake, INBOX, "in", 5);
    seed(&fake, PROJECTS, "pr", 5);
    seed(&fake, CLIENTS, "cl", 3);
    let mail = source(&fake);

    // Calls until Projects gave its first page and has a page link.
    let mut cursor = None;
    let mut saved: Vec<String> = Vec::new();
    while !saved.iter().any(|id| id.starts_with("pr")) {
        let page = mail.sync(cursor.as_ref(), 2).await.unwrap();
        assert!(page.more);
        saved.extend(ids(&page.changes));
        cursor = Some(page.cursor);
    }
    fake.delete_folder(PROJECTS);
    fake.delete_folder(CLIENTS);

    let restarted = source(&fake);
    for mail in [&mail, &restarted] {
        let (rest, last) = drain(mail, cursor.as_ref(), 2).await;
        let got: BTreeSet<String> = saved.iter().cloned().chain(ids(&rest)).collect();
        assert!(inbox.iter().all(|id| got.contains(id)), "{got:?}");
        assert!(!ids(&rest).iter().any(|id| id.starts_with("pr")));

        // The next round lists the folders again: no request to a gone folder.
        fake.take_seen();
        let (changes, _) = drain(mail, Some(&last), 2).await;
        assert!(changes.is_empty(), "{changes:?}");
        let seen = fake.take_seen();
        assert!(
            !seen
                .iter()
                .any(|s| s.path.contains(PROJECTS) || s.path.contains(CLIENTS)),
            "{seen:?}"
        );
    }
}

/// A 404 on the page of a folder that Graph still has (re-review 1, R1): the folder keeps its
/// delta link and the page comes again, so a delete in it is still given. Dropping the folder
/// would read it from the start and never give the delete.
#[tokio::test]
async fn a_404_on_the_page_of_a_live_folder_keeps_its_link() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 3);
    seed(&fake, SENT, "se", 2);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;
    fake.delete("se00");

    // The new round: the Inbox first, then Sent, whose page gets a 404 of another kind.
    let inbox = mail.sync(Some(&cursor), 10).await.unwrap();
    fake.fault(404, None, Some("ResourceNotFound"));
    let err = mail.sync(Some(&inbox.cursor), 10).await.unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");

    let (changes, _) = drain(&mail, Some(&inbox.cursor), 10).await;
    assert!(
        changes.contains(&Change::Deleted {
            remote_id: "se00".into(),
        }),
        "{changes:?}"
    );
}

/// Graph's samples give the key form (`mailfolders('{id}')`), the other tests' fake too; the
/// slash form works as well.
#[tokio::test]
async fn the_slash_form_of_a_page_link_is_followed_too() {
    let fake = FakeGraphMail::start().await;
    fake.state().slash_links = true;
    fake.state().max_page = Some(2);
    seed(&fake, INBOX, "in", 3);
    let mail = source(&fake);
    let (changes, cursor) = drain(&mail, None, 10).await;
    assert_eq!(ids(&changes), ["in02", "in01", "in00"]);

    fake.mark_read("in00");
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(ids(&changes), ["in00"]);
    assert!(fake.take_seen().iter().any(|s| s.path
        == format!("/v1.0/me/mailFolders/{INBOX}/messages/delta")
        && s.query.contains("deltatoken")),);
}

/// One id twice in one page: only the last entry counts, whatever its order.
#[tokio::test]
async fn one_id_twice_in_a_page_counts_once_by_its_last_entry() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 1);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;
    let live = fake.state().messages["in00"].json.clone();
    let removed = json!({ "id": "in00", "@removed": { "reason": "deleted" } });

    // A live entry, then a removal: the check says it is still in the Inbox.
    fake.state().extra_entries = vec![
        (INBOX.into(), live.clone()),
        (INBOX.into(), removed.clone()),
    ];
    let (changes, cursor) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(
        changes,
        [Change::Folders {
            remote_id: "in00".into(),
            folders: vec![INBOX.into()],
        }]
    );

    // A removal, then a live entry: the message, and no removal check.
    fake.state().extra_entries = vec![(INBOX.into(), removed), (INBOX.into(), live)];
    fake.take_seen();
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(ids(&changes), ["in00"]);
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert!(
        !fake
            .take_seen()
            .iter()
            .any(|s| s.path.contains("/me/messages/"))
    );
}

/// Microsoft: a changed item comes with its id and "at least the updated properties". A read mark
/// can come alone, and the message keeps its sender, subject, time and folder.
#[tokio::test]
async fn an_entry_with_only_the_read_mark_gives_the_whole_message() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 1);
    let mail = source(&fake);
    let (first, cursor) = drain(&mail, None, 10).await;
    let mut read = summaries(&first)[0].clone();
    read.flags.seen = true;

    fake.state().messages.get_mut("in00").unwrap().json["isRead"] = true.into();
    fake.state().extra_entries = vec![(INBOX.into(), json!({ "id": "in00", "isRead": true }))];
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(changes, [Change::Summary(read)]);
}

/// The message is gone before the sync reads the rest of it: a delete, not an empty message.
#[tokio::test]
async fn an_entry_with_only_the_read_mark_of_a_gone_message_is_a_delete() {
    let fake = FakeGraphMail::start().await;
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;

    fake.state().extra_entries = vec![(INBOX.into(), json!({ "id": "gone", "isRead": true }))];
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(
        changes,
        [Change::Deleted {
            remote_id: "gone".into()
        }]
    );
}

/// The rest of the message cannot be read now: the page comes again, and no change is lost.
#[tokio::test]
async fn an_entry_whose_message_cannot_be_read_gives_the_page_again() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 1);
    let mail = source(&fake);
    let (_, cursor) = drain(&mail, None, 10).await;

    fake.state().extra_entries = vec![(INBOX.into(), json!({ "id": "in00", "isRead": true }))];
    fake.state().failed_message_reads = 1;
    let error = mail.sync(Some(&cursor), 10).await.unwrap_err();
    assert!(error.is_transient(), "{error:?}");
}

/// `days` days ago, as Graph writes a received time.
fn days_ago(days: i64) -> String {
    jiff::Timestamp::from_second(jiff::Timestamp::now().as_second() - days * 86_400)
        .unwrap()
        .to_string()
}

/// With a window, the first sync of each folder stops at the window edge, a later
/// round from the delta links stays inside it, and `older` gives the mail before the edge,
/// newest first, page by page, only in the listed folders. A cursor made for another window
/// is `CursorExpired`.
#[tokio::test]
async fn a_window_bounds_the_first_sync_and_older_mail_comes_page_by_page() {
    let fake = FakeGraphMail::start().await;
    fake.deliver(INBOX, "new-in", "New in", &days_ago(1));
    fake.deliver(SENT, "new-se", "New sent", &days_ago(2));
    fake.deliver(INBOX, "old-in", "Old in", &days_ago(30));
    fake.deliver(SENT, "old-se", "Old sent", &days_ago(40));
    fake.deliver("hidden-outgoing", "draft", "Outgoing", &days_ago(50));
    let mail = source(&fake).with_window(14);
    assert_eq!(mail.sync_window(), Some(14));

    let (changes, cursor) = drain(&mail, None, 10).await;
    assert_eq!(
        ids(&changes).into_iter().collect::<BTreeSet<_>>(),
        set(&["new-in", "new-se"])
    );
    let first = fake
        .take_seen()
        .into_iter()
        .find(|s| s.path.ends_with("/messages/delta"))
        .unwrap();
    let edge = url_query(&first.query)["$filter"].clone();
    assert!(edge.starts_with("receivedDateTime ge "), "{edge}");

    fake.deliver(INBOX, "newer-in", "Newer", &days_ago(0));
    let (changes, _) = drain(&mail, Some(&cursor), 10).await;
    assert_eq!(ids(&changes), ["newer-in"]);

    let mut older = Vec::new();
    let mut from: Option<SyncCursor> = None;
    for _ in 0..10 {
        let page = mail.older(from.as_ref(), 1).await.unwrap();
        older.extend(ids(&page.changes));
        from = Some(page.cursor);
        if !page.more {
            break;
        }
    }
    assert_eq!(older, ["old-in", "old-se"]);

    let all = source(&fake);
    let (_, unbounded) = drain(&all, None, 10).await;
    assert!(matches!(
        mail.sync(Some(&unbounded), 10).await,
        Err(Error::CursorExpired(_))
    ));
    assert!(matches!(
        all.sync(Some(&cursor), 10).await,
        Err(Error::CursorExpired(_))
    ));
}

/// `folder_page` reads a folder newest first, page by page, to a terminal empty/last
/// page, and resolves the pre-discovery `"INBOX"` fallback.
#[tokio::test]
async fn folder_page_reads_newest_first_and_continues_to_the_end() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 5);
    seed(&fake, SENT, "se", 2);
    let mail = source(&fake);

    let mut got = Vec::new();
    let mut from: Option<SyncCursor> = None;
    let mut pages = 0;
    for _ in 0..10 {
        let page = mail.folder_page(INBOX, from.as_ref(), 2).await.unwrap();
        pages += 1;
        assert!(page.changes.iter().all(|c| matches!(c, Change::Summary(_))));
        got.extend(ids(&page.changes));
        from = Some(page.cursor);
        if !page.more {
            break;
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(got, ["in04", "in03", "in02", "in01", "in00"]);

    // An empty folder ends on the first page.
    let empty = mail.folder_page(PROJECTS, None, 10).await.unwrap();
    assert!(empty.changes.is_empty());
    assert!(!empty.more);

    // Pre-discovery `"INBOX"` fallback resolves Graph's well-known inbox and pages cleanly.
    let first = mail.folder_page("INBOX", None, 2).await.unwrap();
    assert_eq!(ids(&first.changes), ["in04", "in03"]);
    assert!(first.more);
    let second = mail
        .folder_page("INBOX", Some(&first.cursor), 2)
        .await
        .unwrap();
    assert_eq!(ids(&second.changes), ["in02", "in01"]);
    assert!(second.more);
}

/// Wrong-folder, terminal, malformed, foreign and off-folder cursors are
/// `CursorExpired`; key-form `@odata.nextLink` (`mailfolders('{id}')/messages`) is accepted.
#[tokio::test]
async fn folder_page_rejects_bad_cursors_and_accepts_key_form_links() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 3);
    seed(&fake, SENT, "se", 2);
    let mail = source(&fake);

    let first = mail.folder_page(INBOX, None, 2).await.unwrap();
    assert!(first.more);
    // Cursor from INBOX passed to SENT -> CursorExpired.
    assert!(matches!(
        mail.folder_page(SENT, Some(&first.cursor), 2).await,
        Err(Error::CursorExpired(_))
    ));

    // Terminal cursor passed back -> CursorExpired.
    let last = mail
        .folder_page(INBOX, Some(&first.cursor), 2)
        .await
        .unwrap();
    assert!(!last.more);
    assert_eq!(ids(&last.changes), ["in00"]);
    assert!(matches!(
        mail.folder_page(INBOX, Some(&last.cursor), 2).await,
        Err(Error::CursorExpired(_))
    ));

    // Garbage, foreign host, and another folder's link -> CursorExpired.
    for bad in [
        "not json".to_owned(),
        json!({
            "tag": "wrong-tag",
            "folder": INBOX,
            "target": INBOX,
            "next": format!("https://graph.microsoft.com/v1.0/me/mailFolders/{INBOX}/messages?$skip=2"),
        })
        .to_string(),
        json!({
            "tag": "graph-folder1",
            "folder": INBOX,
            "target": INBOX,
            "next": format!("https://evil.example.com/v1.0/me/mailFolders/{INBOX}/messages?$skip=2"),
        })
        .to_string(),
        json!({
            "tag": "graph-folder1",
            "folder": INBOX,
            "target": INBOX,
            "next": format!("https://graph.microsoft.com/v1.0/me/mailFolders/{SENT}/messages?$skip=2"),
        })
        .to_string(),
    ] {
        assert!(
            matches!(
                mail.folder_page(INBOX, Some(&SyncCursor(bad.clone())), 2)
                    .await,
                Err(Error::CursorExpired(_))
            ),
            "{bad}"
        );
    }

    // Key-form nextLink (`mailfolders('{id}')/messages`) works.
    let key_cursor = SyncCursor(
        json!({
            "tag": "graph-folder1",
            "folder": INBOX,
            "target": INBOX,
            "next": format!(
                "https://graph.microsoft.com/v1.0/me/mailfolders('{INBOX}')/messages?$orderby=receivedDateTime+desc&$top=2&$skip=2"
            ),
        })
        .to_string(),
    );
    let page = mail.folder_page(INBOX, Some(&key_cursor), 2).await.unwrap();
    assert_eq!(ids(&page.changes), ["in00"]);
    assert!(!page.more);
}

/// A refused `internetMessageHeaders` field retries once without it; missing folder
/// maps to `NotFound`; non-item 404 maps to retryable `Server`; 403 maps to `Blocked`.
#[tokio::test]
async fn folder_page_falls_back_on_refused_headers_and_maps_errors() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 2);
    fake.state().refused_fields = vec!["internetMessageHeaders"];
    let mail = source(&fake).with_consent_page(std::sync::Arc::new(|| {
        Some("https://login.microsoftonline.com/common/adminconsent?client_id=test".into())
    }));

    let page = mail.folder_page(INBOX, None, 10).await.unwrap();
    assert_eq!(ids(&page.changes), ["in01", "in00"]);

    fake.state().refused_fields.clear();

    // Deleted folder -> NotFound.
    let err = mail
        .folder_page("no-such-folder", None, 10)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");

    // Passing 404 (not ErrorItemNotFound) -> Server (retryable).
    fake.fault(404, None, Some("ResourceNotFound"));
    let err = mail.folder_page(INBOX, None, 10).await.unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");

    // 403 ErrorAccessDenied -> Blocked(AdminConsent) with consent page.
    fake.fault(403, None, Some("ErrorAccessDenied"));
    let err = mail.folder_page(INBOX, None, 10).await.unwrap_err();
    assert!(
        matches!(
            err,
            Error::Blocked {
                reason: hyperbox_core::contract::Blocked::AdminConsent,
                help: Some(_),
            }
        ),
        "{err:?}"
    );
}

/// `recheck_members` confirms moved messages (flags + folder) and deleted messages,
/// never turns a non-item 404 into a delete, and stops at the first error.
#[tokio::test]
async fn recheck_members_confirms_state_and_stops_at_first_error() {
    let fake = FakeGraphMail::start().await;
    seed(&fake, INBOX, "in", 3);
    fake.move_to("in00", SENT);
    fake.mark_read("in00");
    fake.delete("in01");
    let mail = source(&fake);

    let confirmed = mail
        .recheck_members(&["in00".into(), "in01".into()])
        .await
        .unwrap();
    assert!(
        confirmed.iter().any(|c| matches!(
            c,
            Change::Flags { remote_id, flags } if remote_id == "in00" && flags.seen
        )),
        "{confirmed:?}"
    );
    assert!(
        confirmed.contains(&Change::Folders {
            remote_id: "in00".into(),
            folders: vec![SENT.into()],
        }),
        "{confirmed:?}"
    );
    assert!(
        confirmed.contains(&Change::Deleted {
            remote_id: "in01".into(),
        }),
        "{confirmed:?}"
    );

    // Non-item 404 must be a retryable Server error, never a blind delete.
    fake.fault(404, None, Some("ResourceNotFound"));
    let err = mail.recheck_members(&["in02".into()]).await.unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");

    // Stops at the first error: 3 ids, fault on first -> only 1 request sent.
    fake.take_seen();
    fake.fault(503, None, Some("ServiceUnavailable"));
    let err = mail
        .recheck_members(&["in00".into(), "in01".into(), "in02".into()])
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Server { .. }), "{err:?}");
    assert_eq!(fake.take_seen().len(), 1);
}
