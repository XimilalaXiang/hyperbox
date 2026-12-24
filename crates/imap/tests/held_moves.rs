//! The engine on `ImapSource` and a fake IMAP server: a queued move whose mailbox UID is gone
//! when it is sent (contract v13, docs/adr/0016 D3). No network, no real accounts.

use std::sync::Arc;
use std::time::Duration;

use hyperbox_conformance::engine::{action_failed, imap_account};
use hyperbox_conformance::imap::{FakeImap, PASSWORD};
use hyperbox_conformance::servers::{
    Mode, closed_port, message, password, settings, source, submission,
};
use hyperbox_conformance::store::file_store;
use hyperbox_conformance::tls::localhost;
use hyperbox_core::contract::model::{AccountId, FlagChanges, FolderId, MessageMeta};
use hyperbox_core::contract::session::Session;
use hyperbox_sync::{DEFAULT_POLL, Engine, Event};
use tempfile::TempDir;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

async fn open(dir: &TempDir) -> Engine {
    Engine::open(
        file_store(dir),
        dir.path().join("queue.sqlite3"),
        Duration::ZERO,
    )
    .await
    .unwrap()
}

/// Every stored Message of the Account, by `remote_id`.
async fn stored(engine: &Engine, account: AccountId) -> Vec<MessageMeta> {
    engine
        .read(move |s| {
            let remote = s.remote_ids(account)?;
            let mut rows = Vec::new();
            for thread in s.threads_for_remote(account, &remote)? {
                rows.extend(s.thread(thread)?.into_iter().map(|(m, _)| m));
            }
            rows.sort_by(|a, b| a.remote_id.cmp(&b.remote_id));
            rows.dedup_by(|a, b| a.remote_id == b.remote_id);
            Ok(rows)
        })
        .await
        .unwrap()
}

async fn folder(engine: &Engine, account: AccountId, remote_id: &str) -> FolderId {
    let remote_id = remote_id.to_owned();
    engine
        .read(move |s| s.folders(account))
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.remote_id == remote_id)
        .unwrap()
        .id
}

/// Waits for `done`, and wakes the Account so a back-off after a cut-off does not slow the test.
async fn until<F: Future<Output = bool>>(
    what: &str,
    engine: &Engine,
    account: AccountId,
    mut done: impl FnMut() -> F,
) {
    tokio::time::timeout(Duration::from_secs(20), async {
        while !done().await {
            engine.wake(account);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out: {what}"));
}

fn drain(events: &mut Receiver<Event>) -> Vec<Event> {
    let mut out = Vec::new();
    loop {
        match events.try_recv() {
            Ok(event) => out.push(event),
            Err(TryRecvError::Lagged(_)) => continue,
            Err(_) => return out,
        }
    }
}

/// What the person does offline to the message in Projects.
#[derive(Clone, Copy)]
enum Offline {
    Archive,
    Trash,
}

/// How another client makes the old mailbox UID go.
#[derive(Clone, Copy)]
enum Gone {
    /// It moves the message and deletes Projects (SELECT gives NO).
    Folder,
    /// It moves the message and Projects gets a new UIDVALIDITY.
    Uidvalidity,
}

/// The person moves a message out of Projects while offline. Meanwhile another client moves it
/// to the same place and its mailbox UID goes. Back online, the app quits while the move is on
/// its way, with a star queued after it. After a restart on the old cursor the move finds no
/// mailbox UID: the IMAP source answers `Applied::Unknown`, the engine holds the star with the
/// Message-ID header, and the next sync finds the moved copy, so the star reaches it and no
/// action is reported lost.
async fn held_until_rematch(offline: Offline, gone: Gone) {
    let (to, validity) = match offline {
        Offline::Archive => ("Archive", 102),
        Offline::Trash => ("Trash", 104),
    };
    let tls = localhost();
    let imap = FakeImap::start(Mode::Tls, &tls, &["UIDPLUS", "MOVE"]).await;
    {
        let mut s = imap.lock();
        s.add_mailbox("INBOX", &[], 101);
        s.add_mailbox("Archive", &["\\Archive"], 102);
        s.add_mailbox("Trash", &["\\Trash"], 104);
        s.add_mailbox("Projects", &[], 105);
        s.append(
            "Projects",
            &message("m1@example.com", "Plans"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
    }
    let servers = settings((imap.address, Mode::Tls), (closed_port(), Mode::Tls));
    let session = Session {
        mail: Arc::new(source(servers.clone(), password(PASSWORD), &tls)),
        submit: Arc::new(submission(&servers, password(PASSWORD), &tls)),
        calendar: None,
    };
    let dir = tempfile::tempdir().unwrap();

    // First run: the message syncs, then the app quits.
    let engine = open(&dir).await;
    let id = engine.add_account(imap_account()).await.unwrap();
    engine.start(id, session.clone(), DEFAULT_POLL).unwrap();
    until("first sync", &engine, id, || async {
        stored(&engine, id).await.len() == 1
    })
    .await;
    engine.shutdown().await;

    // Offline: the action changes only the store and the queue.
    let engine = open(&dir).await;
    let [moved] = stored(&engine, id).await.try_into().unwrap();
    assert_eq!(moved.remote_id, "Projects/105:1");
    let thread = engine
        .read(move |s| Ok(s.threads_for_remote(id, &["Projects/105:1".into()])?[0]))
        .await
        .unwrap();
    let destination = folder(&engine, id, to).await;
    match offline {
        Offline::Archive => {
            let projects = folder(&engine, id, "Projects").await;
            engine
                .move_to(thread, vec![destination], vec![projects])
                .await
                .unwrap();
        }
        Offline::Trash => engine.trash(thread).await.unwrap(),
    }
    engine.shutdown().await;

    // Meanwhile another client moves the message, and its mailbox UID goes.
    let (release, paused) = tokio::sync::oneshot::channel();
    {
        let mut s = imap.lock();
        s.copy("Projects", 1, to);
        match gone {
            Gone::Folder => s.mailboxes.retain(|m| m.path != "Projects"),
            Gone::Uidvalidity => {
                s.expunge("Projects", 1);
                s.mailbox("Projects").uidvalidity = 106;
            }
        }
        s.pause = Some(("SELECT Projects".into(), paused));
    }

    // Back online, the action is on its way when the person stars the message; then the app
    // quits before the server answers.
    let engine = open(&dir).await;
    engine.start(id, session.clone(), DEFAULT_POLL).unwrap();
    until("the action is in flight", &engine, id, || async {
        imap.lock().pause.is_none()
    })
    .await;
    let star = FlagChanges {
        starred: Some(true),
        ..FlagChanges::default()
    };
    engine.set_flags(moved.id, star).await.unwrap();
    engine.shutdown().await;
    drop(release);

    // Restart on the cursor of the first run: the action finds no mailbox UID.
    let engine = open(&dir).await;
    let mut events = engine.events();
    engine.start(id, session.clone(), DEFAULT_POLL).unwrap();
    until("the star reaches the moved copy", &engine, id, || async {
        imap.lock()
            .flags_of(to, 1)
            .contains(&"\\Flagged".to_owned())
    })
    .await;
    let new_id = format!("{to}/{validity}:1");
    until("the store follows the server", &engine, id, || async {
        let rows = stored(&engine, id).await;
        rows.len() == 1 && rows[0].remote_id == new_id
    })
    .await;
    let [kept] = stored(&engine, id).await.try_into().unwrap();
    assert!(kept.flags.starred);
    assert_eq!(kept.folders, [destination]);
    assert!(!action_failed(&drain(&mut events)));
    engine.shutdown().await;
}

#[tokio::test]
async fn imap_not_found_on_move_holds_header_until_rematch() {
    held_until_rematch(Offline::Archive, Gone::Folder).await;
}

#[tokio::test]
async fn imap_not_found_on_trash_holds_header_until_rematch() {
    held_until_rematch(Offline::Trash, Gone::Folder).await;
}

#[tokio::test]
async fn imap_new_uidvalidity_on_move_holds_header_until_rematch() {
    held_until_rematch(Offline::Archive, Gone::Uidvalidity).await;
}

#[tokio::test]
async fn imap_new_uidvalidity_on_trash_holds_header_until_rematch() {
    held_until_rematch(Offline::Trash, Gone::Uidvalidity).await;
}

/// The server refuses to open the Inbox while the person archives (a plain NO, the mailbox is
/// still there). The archive must reach the server at the next try, not end as if it was done.
#[tokio::test]
async fn an_archive_refused_at_the_select_reaches_the_server_later() {
    let tls = localhost();
    let imap = FakeImap::start(Mode::Tls, &tls, &["UIDPLUS", "MOVE"]).await;
    {
        let mut s = imap.lock();
        s.add_mailbox("INBOX", &[], 101);
        s.add_mailbox("Archive", &["\\Archive"], 102);
        s.append(
            "INBOX",
            &message("m1@example.com", "Plans"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
    }
    let servers = settings((imap.address, Mode::Tls), (closed_port(), Mode::Tls));
    let session = Session {
        mail: Arc::new(source(servers.clone(), password(PASSWORD), &tls)),
        submit: Arc::new(submission(&servers, password(PASSWORD), &tls)),
        calendar: None,
    };
    let dir = tempfile::tempdir().unwrap();
    let engine = open(&dir).await;
    let id = engine.add_account(imap_account()).await.unwrap();
    engine.start(id, session, DEFAULT_POLL).unwrap();
    until("first sync", &engine, id, || async {
        stored(&engine, id).await.len() == 1
    })
    .await;

    imap.lock().fail_next(
        "SELECT INBOX",
        "NO User is authenticated but not connected.",
    );
    let mut events = engine.events();
    let thread = engine
        .read(move |s| Ok(s.threads_for_remote(id, &["INBOX/101:1".into()])?[0]))
        .await
        .unwrap();
    engine.archive(thread).await.unwrap();
    until("the archive reaches the server", &engine, id, || async {
        imap.lock().uids("Archive").len() == 1
    })
    .await;
    assert!(imap.lock().uids("INBOX").is_empty());
    assert!(!action_failed(&drain(&mut events)));
    engine.shutdown().await;
}
