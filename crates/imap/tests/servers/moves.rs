//! Contract v13: `apply` says what became of the Message's `remote_id` after a move, by the
//! same rule as the sync (checked against a sync after the move).

use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::FlagChanges;
use hyperbox_core::contract::source::{Action, Applied, MailSource};

use crate::imap::{PLAIN, QRESYNC, World, new_messages, sync_all};
use hyperbox_conformance::servers::message;

const DAY1: &str = "01-Nov-2026 10:00:00 +0000";

fn to_archive(uid: u32) -> Action {
    Action::Move {
        remote_id: format!("INBOX/101:{uid}"),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    }
}

/// Applies `action` after a first sync; returns its result and the `New` remote_ids of the
/// sync after it.
async fn apply_then_sync(world: &World, action: Action) -> (Applied, Vec<String>) {
    let source = world.source();
    let (_, cursor) = sync_all(&source, None, 10).await;
    let new_id = source.apply(&action).await.unwrap();
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    let changes = calls.concat();
    let named = new_messages(&changes)
        .into_iter()
        .map(|m| m.remote_id.clone())
        .collect();
    (new_id, named)
}

#[tokio::test]
async fn a_move_with_copyuid_returns_the_new_remote_id() {
    let world = World::new(QRESYNC).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let (new_id, named) = apply_then_sync(&world, to_archive(uid)).await;
    assert_eq!(new_id, Applied::Renamed("Archive/102:1".into()));
    assert_eq!(named, ["Archive/102:1"]);
}

#[tokio::test]
async fn copy_and_expunge_also_gives_copyuid() {
    let world = World::new(PLAIN).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let (new_id, named) = apply_then_sync(&world, to_archive(uid)).await;
    assert_eq!(new_id, Applied::Renamed("Archive/102:1".into()));
    assert_eq!(named, ["Archive/102:1"]);
}

#[tokio::test]
async fn trash_returns_the_copy_in_the_trash() {
    let world = World::new(QRESYNC).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let trash = Action::Trash {
        remote_id: format!("INBOX/101:{uid}"),
    };
    let (new_id, named) = apply_then_sync(&world, trash).await;
    assert_eq!(new_id, Applied::Renamed("Trash/104:1".into()));
    assert_eq!(named, ["Trash/104:1"]);
}

#[tokio::test]
async fn without_uidplus_the_new_remote_id_is_unknown() {
    let world = World::new(&["MOVE"]).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let (new_id, named) = apply_then_sync(&world, to_archive(uid)).await;
    assert_eq!(new_id, Applied::Unknown);
    assert_eq!(named, ["Archive/102:1"]);
}

#[tokio::test]
async fn another_copy_left_names_the_message_so_the_id_is_unknown() {
    let world = World::new(QRESYNC).await;
    let uid = {
        let mut s = world.imap.lock();
        let uid = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.copy("INBOX", uid, "Sent");
        uid
    };
    let (new_id, named) = apply_then_sync(&world, to_archive(uid)).await;
    assert_eq!(new_id, Applied::Unknown);
    assert_eq!(named, ["Sent/103:1"]);
}

#[tokio::test]
async fn actions_that_keep_the_naming_copy_return_the_same_id() {
    let world = World::new(QRESYNC).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let same = format!("INBOX/101:{uid}");
    let star = Action::SetFlags {
        remote_id: same.clone(),
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    let (new_id, _) = apply_then_sync(&world, star).await;
    assert_eq!(new_id, Applied::Unchanged);

    let source = world.source();
    // A move that only adds a mailbox: the own copy stays where it is.
    let copy_too = Action::Move {
        remote_id: same.clone(),
        add: vec!["Archive".into()],
        remove: Vec::new(),
    };
    assert_eq!(source.apply(&copy_too).await.unwrap(), Applied::Unchanged);
    assert_eq!(world.imap.lock().uids("INBOX"), [uid]);
    // Nothing to do at all.
    let nothing = Action::Move {
        remote_id: same.clone(),
        add: vec!["INBOX".into()],
        remove: Vec::new(),
    };
    assert_eq!(source.apply(&nothing).await.unwrap(), Applied::Unchanged);
}

#[tokio::test]
async fn trash_of_a_message_already_in_the_trash_keeps_its_id() {
    let world = World::new(QRESYNC).await;
    let uid = world
        .imap
        .lock()
        .append("Trash", &message("1@example.com", "one"), DAY1, &[]);
    let same = format!("Trash/104:{uid}");
    let trash = Action::Trash {
        remote_id: same.clone(),
    };
    let (new_id, named) = apply_then_sync(&world, trash).await;
    assert_eq!(new_id, Applied::Unchanged);
    assert!(named.is_empty());
    assert_eq!(world.imap.lock().uids("Trash"), [uid]);
}

/// Gmail over IMAP: Archive moves the Inbox copy to `[Gmail]/All Mail` (role `All`), where the
/// Message is already. Without All Mail in `add`, the move is refused: a copy in a virtual
/// mailbox does not count, so the engine always names it (`hyperbox-sync` `archive`).
#[tokio::test]
async fn archive_to_all_mail_moves_the_inbox_copy() {
    let world = World::new(QRESYNC).await;
    let uid = {
        let mut s = world.imap.lock();
        s.add_mailbox("[Gmail]/All Mail", &["\\All"], 105);
        let uid = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.copy("INBOX", uid, "[Gmail]/All Mail");
        uid
    };
    let source = world.source();
    let remote_id = format!("INBOX/101:{uid}");

    let only_remove = Action::Move {
        remote_id: remote_id.clone(),
        add: Vec::new(),
        remove: vec!["INBOX".into()],
    };
    assert!(matches!(
        source.apply(&only_remove).await,
        Err(hyperbox_core::contract::Error::Rejected(_))
    ));
    assert_eq!(world.imap.lock().uids("INBOX"), [uid]);

    let archive = Action::Move {
        remote_id,
        add: vec!["[Gmail]/All Mail".into()],
        remove: vec!["INBOX".into()],
    };
    source.apply(&archive).await.unwrap();
    let mut s = world.imap.lock();
    assert!(s.uids("INBOX").is_empty());
    assert!(!s.uids("[Gmail]/All Mail").is_empty());
}

/// The Message's id can name its All Mail copy (it was first seen there). Archive still takes
/// the Inbox copy away, and the All Mail copy, the only one left, stays.
#[tokio::test]
async fn archive_by_the_all_mail_copy_moves_the_inbox_copy() {
    let world = World::new(QRESYNC).await;
    let all_uid = {
        let mut s = world.imap.lock();
        s.add_mailbox("[Gmail]/All Mail", &["\\All"], 105);
        let uid = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.copy("INBOX", uid, "[Gmail]/All Mail");
        s.uids("[Gmail]/All Mail")[0]
    };
    let source = world.source();
    let archive = Action::Move {
        remote_id: format!("[Gmail]/All Mail/105:{all_uid}"),
        add: vec!["[Gmail]/All Mail".into()],
        remove: vec!["INBOX".into()],
    };
    source.apply(&archive).await.unwrap();
    let mut s = world.imap.lock();
    assert!(s.uids("INBOX").is_empty(), "the Inbox copy is gone");
    assert_eq!(
        s.uids("[Gmail]/All Mail"),
        [all_uid],
        "the All Mail copy stays"
    );
}

/// A server with a passing problem can refuse SELECT with a plain text and no response code.
/// The mailbox is still in LIST, so its message did not move: the action must be tried again.
#[tokio::test]
async fn a_refused_select_of_a_listed_mailbox_is_a_server_error() {
    let same = "INBOX/101:1".to_owned();
    let star = Action::SetFlags {
        remote_id: same.clone(),
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    let trash = Action::Trash { remote_id: same };
    for action in [to_archive(1), trash, star] {
        let world = World::new(QRESYNC).await;
        {
            let mut s = world.imap.lock();
            s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
            s.fail_next("SELECT", "NO User is authenticated but not connected.");
        }
        let source = world.source();
        let refused = source.apply(&action).await;
        assert!(
            matches!(
                refused,
                Err(Error::Server {
                    retry_after: None,
                    ..
                })
            ),
            "{action:?}: {refused:?}"
        );
        source.apply(&action).await.unwrap();
    }
}

/// The server says the mailbox is gone: no other LIST is needed to know that the copy is gone.
#[tokio::test]
async fn a_select_refused_as_nonexistent_means_the_message_moved() {
    let world = World::new(QRESYNC).await;
    let gone = Action::Trash {
        remote_id: "Old/109:1".into(),
    };
    let source = world.source();
    assert_eq!(source.apply(&gone).await.unwrap(), Applied::Unknown);
    // The one LIST that finds the Trash.
    assert_eq!(world.imap.lock().logged("LIST").len(), 1);
}

/// Older servers give no NONEXISTENT code: a mailbox that is not in LIST is gone too.
#[tokio::test]
async fn a_refused_select_of_an_unlisted_mailbox_means_the_message_moved() {
    let world = World::new(QRESYNC).await;
    world
        .imap
        .lock()
        .fail_next("SELECT", "NO Unknown mailbox: Old");
    let gone = Action::Trash {
        remote_id: "Old/109:1".into(),
    };
    assert_eq!(world.source().apply(&gone).await.unwrap(), Applied::Unknown);
}
