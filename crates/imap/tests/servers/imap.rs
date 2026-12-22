use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::{FlagChanges, Flags, FolderRole};
use hyperbox_core::contract::source::{
    Action, Applied, Change, Changes, MailSource, Priority, RemoteSummary, SyncCursor,
};
use std::net::SocketAddr;

use hyperbox_imap::{Credentials, ImapSource, Sasl};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use hyperbox_conformance::imap::{FakeImap, PASSWORD, TOKEN};
use hyperbox_conformance::servers::{
    Mode, Tokens, bearer, closed_port, message, password, settings, source, token,
};
use hyperbox_conformance::tls::{Tls, localhost};

pub(crate) const PLAIN: &[&str] = &["UIDPLUS"];
pub(crate) const CONDSTORE: &[&str] = &["UIDPLUS", "CONDSTORE"];
pub(crate) const QRESYNC: &[&str] = &["UIDPLUS", "MOVE", "CONDSTORE", "QRESYNC", "ENABLE"];

pub(crate) struct World {
    pub(crate) tls: Tls,
    pub(crate) imap: FakeImap,
}

impl World {
    /// A server with INBOX, Archive, Sent and Trash.
    pub(crate) async fn new(capabilities: &[&str]) -> Self {
        let tls = localhost();
        let imap = FakeImap::start(Mode::Tls, &tls, capabilities).await;
        {
            let mut s = imap.lock();
            s.add_mailbox("INBOX", &[], 101);
            s.add_mailbox("Archive", &["\\Archive"], 102);
            s.add_mailbox("Sent", &["\\Sent"], 103);
            s.add_mailbox("Trash", &["\\Trash"], 104);
        }
        Self { tls, imap }
    }

    pub(crate) fn source(&self) -> ImapSource {
        self.source_with(password(PASSWORD))
    }

    pub(crate) fn source_with(&self, credentials: hyperbox_imap::Credentials) -> ImapSource {
        let address = self.imap.address;
        let settings = settings((address, Mode::Tls), (closed_port(), Mode::Tls));
        source(settings, credentials, &self.tls)
    }
}

/// Syncs until `more` is false; returns each call's changes and the last cursor.
pub(crate) async fn sync_all(
    source: &ImapSource,
    since: Option<SyncCursor>,
    limit: usize,
) -> (Vec<Vec<Change>>, SyncCursor) {
    let mut cursor = since;
    let mut calls = Vec::new();
    loop {
        let Changes {
            changes,
            cursor: next,
            more,
        } = source.sync(cursor.as_ref(), limit).await.unwrap();
        calls.push(changes);
        cursor = Some(next);
        if !more {
            return (calls, cursor.unwrap());
        }
        assert!(calls.len() < 20, "sync does not end");
    }
}

pub(crate) fn new_messages(changes: &[Change]) -> Vec<&RemoteSummary> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Summary(m) => Some(m),
            _ => None,
        })
        .collect()
}

pub(crate) fn subject(m: &RemoteSummary) -> String {
    let raw = String::from_utf8_lossy(&m.headers);
    let line = raw.lines().find(|l| l.starts_with("Subject: ")).unwrap();
    line["Subject: ".len()..].to_owned()
}

#[tokio::test]
async fn folders_have_roles_and_skip_noselect() {
    let tls = localhost();
    let imap = FakeImap::start(Mode::Tls, &tls, PLAIN).await;
    {
        let mut s = imap.lock();
        s.add_mailbox("Archive", &["\\HasNoChildren", "\\Archive"], 1);
        s.add_mailbox("INBOX", &[], 2);
        s.add_mailbox("Sent Items", &[], 3);
        s.add_mailbox("Junk", &["\\Junk"], 4);
        s.add_mailbox("Parent", &["\\Noselect", "\\HasChildren"], 5);
        s.add_mailbox("Parent/Entw&APw-rfe", &[], 6);
    }
    let settings = settings((imap.address, Mode::Tls), (closed_port(), Mode::Tls));
    let folders = source(settings, password(PASSWORD), &tls)
        .folders()
        .await
        .unwrap();
    let seen: Vec<(&str, &str, Option<FolderRole>)> = folders
        .iter()
        .map(|f| (f.remote_id.as_str(), f.name.as_str(), f.role))
        .collect();
    assert_eq!(
        seen,
        [
            ("INBOX", "Inbox", Some(FolderRole::Inbox)),
            ("Archive", "Archive", Some(FolderRole::Archive)),
            ("Sent Items", "Sent Items", Some(FolderRole::Sent)),
            ("Junk", "Junk", Some(FolderRole::Spam)),
            ("Parent/Entw&APw-rfe", "Entwürfe", None),
        ]
    );
}

#[tokio::test]
async fn first_sync_is_newest_first_across_mailboxes() {
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        s.append(
            "INBOX",
            &message("1@example.com", "one"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "Archive",
            &message("2@example.com", "two"),
            "02-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "INBOX",
            &message("3@example.com", "three"),
            "03-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "Archive",
            &message("4@example.com", "four"),
            "04-Nov-2026 10:00:00 +0000",
            &["\\Answered", "\\Draft"],
        );
        s.append(
            "INBOX",
            &message("5@example.com", "five"),
            "05-Nov-2026 10:00:00 +0000",
            &["\\Seen", "\\Flagged"],
        );
    }
    let source = world.source();
    let (calls, _) = sync_all(&source, None, 2).await;
    let subjects: Vec<Vec<String>> = calls
        .iter()
        .map(|c| new_messages(c).into_iter().map(subject).collect())
        .collect();
    assert_eq!(
        subjects,
        [vec!["five", "four"], vec!["three", "two"], vec!["one"]]
    );

    let first = new_messages(&calls[0]);
    assert_eq!(first[0].remote_id, "INBOX/101:3");
    assert_eq!(first[0].folders, ["INBOX"]);
    assert_eq!(
        first[0].flags,
        Flags {
            seen: true,
            starred: true,
            answered: false,
            draft: false
        }
    );
    assert_eq!(first[0].received, Some(1_793_527_200 + 4 * 86_400));
    assert!(
        first[0]
            .headers
            .starts_with(b"From: Omar <omar@example.com>\r\n")
    );
    assert_eq!(first[1].remote_id, "Archive/102:2");
    assert_eq!(first[1].folders, ["Archive"]);
    assert!(first[1].flags.answered && first[1].flags.draft && !first[1].flags.seen);
}

#[tokio::test]
async fn one_message_id_is_one_message_across_mailboxes() {
    let world = World::new(QRESYNC).await;
    let (inbox_uid, archive_uid) = {
        let mut s = world.imap.lock();
        let uid = s.append(
            "INBOX",
            &message("a@example.com", "copied"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "Sent",
            &message("b@example.com", "other"),
            "02-Nov-2026 10:00:00 +0000",
            &[],
        );
        (uid, s.copy("INBOX", uid, "Archive"))
    };
    let source = world.source();
    let (calls, cursor) = sync_all(&source, None, 10).await;
    let all: Vec<&RemoteSummary> = calls.iter().flat_map(|c| new_messages(c)).collect();
    assert_eq!(all.len(), 2, "{all:?}");
    let copied = all.iter().find(|m| subject(m) == "copied").unwrap();
    assert_eq!(copied.remote_id, format!("INBOX/101:{inbox_uid}"));
    assert_eq!(copied.folders, ["INBOX", "Archive"]);

    // Another client removes the copy from Archive.
    world.imap.lock().expunge("Archive", archive_uid);
    let (calls, cursor) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(
        calls.concat(),
        [Change::Folders {
            remote_id: format!("INBOX/101:{inbox_uid}"),
            folders: vec!["INBOX".into()],
        }]
    );

    // … and copies it there again.
    let again = world.imap.lock().copy("INBOX", inbox_uid, "Archive");
    let (calls, cursor) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(
        calls.concat(),
        [Change::Folders {
            remote_id: format!("INBOX/101:{inbox_uid}"),
            folders: vec!["INBOX".into(), "Archive".into()],
        }]
    );

    // … then moves the inbox copy away: the Archive copy now names the Message.
    world.imap.lock().expunge("INBOX", inbox_uid);
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    let changes = calls.concat();
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(
        changes[0],
        Change::Deleted {
            remote_id: format!("INBOX/101:{inbox_uid}")
        }
    );
    let moved = new_messages(&changes);
    assert_eq!(moved[0].remote_id, format!("Archive/102:{again}"));
    assert_eq!(moved[0].folders, ["Archive"]);
}

async fn later_sync_finds_flags_deletes_and_new_mail(capabilities: &[&str]) -> Vec<String> {
    let world = World::new(capabilities).await;
    let (one, two) = {
        let mut s = world.imap.lock();
        let one = s.append(
            "INBOX",
            &message("1@example.com", "one"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        let two = s.append(
            "INBOX",
            &message("2@example.com", "two"),
            "02-Nov-2026 10:00:00 +0000",
            &[],
        );
        (one, two)
    };
    let source = world.source();
    let (calls, cursor) = sync_all(&source, None, 10).await;
    assert_eq!(new_messages(&calls.concat()).len(), 2);

    {
        let mut s = world.imap.lock();
        s.set_flags("INBOX", one, &["\\Seen", "\\Flagged"]);
        s.expunge("INBOX", two);
        s.append(
            "Archive",
            &message("3@example.com", "three"),
            "03-Nov-2026 10:00:00 +0000",
            &[],
        );
    }
    let (calls, cursor) = sync_all(&source, Some(cursor), 10).await;
    let changes = calls.concat();
    assert!(changes.contains(&Change::Deleted {
        remote_id: format!("INBOX/101:{two}")
    }));
    assert!(changes.contains(&Change::Flags {
        remote_id: format!("INBOX/101:{one}"),
        flags: Flags {
            seen: true,
            starred: true,
            ..Flags::default()
        },
    }));
    let new = new_messages(&changes);
    assert_eq!(new.len(), 1);
    assert_eq!(
        (subject(new[0]).as_str(), new[0].folders.as_slice()),
        ("three", &["Archive".to_owned()][..])
    );
    assert_eq!(changes.len(), 3, "{changes:?}");

    // Nothing changed since.
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(calls.concat(), []);

    world.imap.lock().logged("UID FETCH")
}

#[tokio::test]
async fn later_sync_without_condstore_diffs_uids_and_flags() {
    let fetches = later_sync_finds_flags_deletes_and_new_mail(PLAIN).await;
    assert!(
        fetches.iter().all(|f| !f.contains("CHANGEDSINCE")),
        "{fetches:?}"
    );
    assert!(
        fetches
            .iter()
            .any(|f| f.starts_with("UID FETCH 1:* (UID FLAGS)"))
    );
}

#[tokio::test]
async fn later_sync_with_condstore_asks_for_changes_only() {
    let fetches = later_sync_finds_flags_deletes_and_new_mail(CONDSTORE).await;
    assert!(
        fetches
            .iter()
            .any(|f| f.contains("(CHANGEDSINCE ") && !f.contains("VANISHED")),
        "{fetches:?}"
    );
    assert!(
        fetches
            .iter()
            .all(|f| !f.starts_with("UID FETCH 1:* (UID FLAGS)") || f.contains("CHANGEDSINCE"))
    );
}

#[tokio::test]
async fn later_sync_with_qresync_uses_vanished() {
    let fetches = later_sync_finds_flags_deletes_and_new_mail(QRESYNC).await;
    assert!(
        fetches.iter().any(|f| f.contains("VANISHED")),
        "{fetches:?}"
    );
}

#[tokio::test]
async fn a_removed_or_emptied_mailbox_deletes_its_messages() {
    let world = World::new(CONDSTORE).await;
    {
        let mut s = world.imap.lock();
        s.append(
            "INBOX",
            &message("1@example.com", "one"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "Archive",
            &message("2@example.com", "two"),
            "02-Nov-2026 10:00:00 +0000",
            &[],
        );
    }
    let source = world.source();
    let (_, cursor) = sync_all(&source, None, 10).await;
    {
        let mut s = world.imap.lock();
        s.mailboxes.retain(|m| m.path != "Archive");
        s.expunge("INBOX", 1);
    }
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    let mut changes = calls.concat();
    changes.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(
        changes,
        [
            Change::Deleted {
                remote_id: "Archive/102:1".into()
            },
            Change::Deleted {
                remote_id: "INBOX/101:1".into()
            },
        ]
    );
}

#[tokio::test]
async fn new_mail_beyond_the_limit_waits_for_the_next_call() {
    let world = World::new(QRESYNC).await;
    let source = world.source();
    let (_, cursor) = sync_all(&source, None, 10).await;
    {
        let mut s = world.imap.lock();
        for day in 1..=5 {
            let id = format!("{day}@example.com");
            s.append(
                "INBOX",
                &message(&id, &format!("n{day}")),
                &format!("0{day}-Nov-2026 10:00:00 +0000"),
                &[],
            );
        }
    }
    let (calls, _) = sync_all(&source, Some(cursor), 2).await;
    let subjects: Vec<Vec<String>> = calls
        .iter()
        .map(|c| new_messages(c).into_iter().map(subject).collect())
        .collect();
    assert_eq!(subjects, [vec!["n5", "n4"], vec!["n3", "n2"], vec!["n1"]]);
}

#[tokio::test]
async fn a_changed_uidvalidity_expires_the_cursor() {
    let world = World::new(PLAIN).await;
    world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &[],
    );
    let source = world.source();
    let (_, cursor) = sync_all(&source, None, 10).await;
    world.imap.lock().mailbox("INBOX").uidvalidity = 999;
    let result = source.sync(Some(&cursor), 10).await;
    assert!(matches!(result, Err(Error::CursorExpired(_))), "{result:?}");
    let result = source
        .sync(Some(&SyncCursor("history:123".into())), 10)
        .await;
    assert!(matches!(result, Err(Error::CursorExpired(_))), "{result:?}");
}

#[tokio::test]
async fn append_saves_a_copy_with_its_flags() {
    let world = World::new(PLAIN).await;
    let source = world.source();
    let raw = message("sent@example.com", "sent").replace('\n', "\r\n");
    let flags = Flags {
        seen: true,
        answered: true,
        ..Flags::default()
    };
    source.append("Sent", raw.as_bytes(), flags).await.unwrap();
    {
        let mut s = world.imap.lock();
        assert_eq!(
            s.logged("APPEND"),
            [format!("APPEND Sent (\\Seen \\Answered) {raw}")]
        );
        assert_eq!(s.flags_of("Sent", 1), ["\\Answered", "\\Seen"]);
        assert_eq!(s.message("Sent", 1).raw, raw.as_bytes());
    }
    let (calls, _) = sync_all(&source, None, 10).await;
    let changes = calls.concat();
    let new = new_messages(&changes);
    assert_eq!(
        (new.len(), new[0].folders.as_slice()),
        (1, &["Sent".to_owned()][..])
    );
    assert_eq!(new[0].flags, flags);

    let result = source.append("Nowhere", raw.as_bytes(), flags).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
}

#[tokio::test]
async fn set_flags_stores_only_the_changed_flags() {
    let world = World::new(PLAIN).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &["\\Flagged", "\\Answered", "$Label"],
    );
    let source = world.source();
    let action = Action::SetFlags {
        remote_id: format!("INBOX/101:{uid}"),
        changes: FlagChanges {
            seen: Some(true),
            starred: Some(false),
            answered: None,
        },
    };
    source.apply(&action).await.unwrap();
    {
        let mut s = world.imap.lock();
        assert_eq!(
            s.logged("UID STORE"),
            [
                format!("UID STORE {uid} +FLAGS.SILENT (\\Seen)"),
                format!("UID STORE {uid} -FLAGS.SILENT (\\Flagged)"),
            ]
        );
        assert_eq!(s.flags_of("INBOX", uid), ["$Label", "\\Answered", "\\Seen"]);
    }

    let nothing = Action::SetFlags {
        remote_id: format!("INBOX/101:{uid}"),
        changes: FlagChanges::default(),
    };
    source.apply(&nothing).await.unwrap();
    assert_eq!(world.imap.lock().logged("UID STORE").len(), 2);
}

#[tokio::test]
async fn move_uses_uid_move() {
    let world = World::new(QRESYNC).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &[],
    );
    let action = Action::Move {
        remote_id: format!("INBOX/101:{uid}"),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    };
    world.source().apply(&action).await.unwrap();
    let mut s = world.imap.lock();
    assert_eq!(s.logged("UID MOVE"), [format!("UID MOVE {uid} Archive")]);
    assert!(s.uids("INBOX").is_empty());
    assert_eq!(s.uids("Archive"), [1]);
}

#[tokio::test]
async fn move_without_move_copies_and_expunges() {
    let world = World::new(PLAIN).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &[],
    );
    let action = Action::Move {
        remote_id: format!("INBOX/101:{uid}"),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    };
    world.source().apply(&action).await.unwrap();
    let mut s = world.imap.lock();
    assert_eq!(s.logged("UID COPY"), [format!("UID COPY {uid} Archive")]);
    assert_eq!(
        s.logged("UID STORE"),
        [format!("UID STORE {uid} +FLAGS.SILENT (\\Deleted)")]
    );
    assert_eq!(s.logged("UID EXPUNGE"), [format!("UID EXPUNGE {uid}")]);
    assert!(s.logged("EXPUNGE").is_empty());
    assert!(s.uids("INBOX").is_empty());
    assert_eq!(s.uids("Archive"), [1]);
}

#[tokio::test]
async fn without_move_and_uidplus_a_move_is_rejected_before_any_change() {
    let world = World::new(&[]).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &[],
    );
    let source = world.source();
    let remote_id = format!("INBOX/101:{uid}");
    let archive = Action::Move {
        remote_id: remote_id.clone(),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    };
    let result = source.apply(&archive).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
    let result = source.apply(&Action::Trash { remote_id }).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");

    let mut s = world.imap.lock();
    for command in [
        "UID COPY",
        "UID MOVE",
        "UID STORE",
        "UID EXPUNGE",
        "EXPUNGE",
    ] {
        assert!(s.logged(command).is_empty(), "{command}: {:?}", s.log);
    }
    assert_eq!(s.uids("INBOX"), [uid]);
    assert!(s.uids("Archive").is_empty());
}

#[tokio::test]
async fn with_move_but_no_uidplus_only_extra_copies_are_refused() {
    let world = World::new(&["MOVE"]).await;
    let (uid, copy) = {
        let mut s = world.imap.lock();
        let raw = message("1@example.com", "one");
        let uid = s.append("INBOX", &raw, "01-Nov-2026 10:00:00 +0000", &[]);
        let other = s.append("Sent", &raw, "01-Nov-2026 10:00:00 +0000", &[]);
        (uid, other)
    };
    let source = world.source();
    // Two copies leave, one mailbox gets one: the other copy would need an expunge.
    let trash = Action::Trash {
        remote_id: format!("INBOX/101:{uid}"),
    };
    let result = source.apply(&trash).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
    assert_eq!(world.imap.lock().uids("Sent"), [copy]);
    // One copy, one new mailbox: UID MOVE is enough.
    let archive = Action::Move {
        remote_id: format!("INBOX/101:{uid}"),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    };
    source.apply(&archive).await.unwrap();
    let mut s = world.imap.lock();
    assert_eq!(s.logged("UID MOVE"), [format!("UID MOVE {uid} Archive")]);
    assert!(s.logged("EXPUNGE").is_empty());
    assert!(s.uids("INBOX").is_empty());
}

#[tokio::test]
async fn remote_ids_name_their_mailbox() {
    let world = World::new(PLAIN).await;
    // Two mailboxes with one UIDVALIDITY: allowed by RFC 3501, and no longer ambiguous.
    world.imap.lock().mailbox("Archive").uidvalidity = 101;
    let (inbox, archive) = {
        let mut s = world.imap.lock();
        let a = s.append(
            "INBOX",
            &message("1@example.com", "one"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        let b = s.append(
            "Archive",
            &message("2@example.com", "two"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        (a, b)
    };
    let source = world.source();
    let star = |remote_id: String| Action::SetFlags {
        remote_id,
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    source
        .apply(&star(format!("INBOX/101:{inbox}")))
        .await
        .unwrap();
    source
        .apply(&star(format!("Archive/101:{archive}")))
        .await
        .unwrap();
    assert_eq!(world.imap.lock().flags_of("INBOX", inbox), ["\\Flagged"]);
    assert_eq!(
        world.imap.lock().flags_of("Archive", archive),
        ["\\Flagged"]
    );

    for stale in [
        format!("INBOX/999:{inbox}"),
        format!("Gone/101:{inbox}"),
        format!("101:{inbox}"),
    ] {
        let result = source.apply(&star(stale.clone())).await;
        assert!(
            matches!(result, Err(Error::NotFound(_))),
            "{stale}: {result:?}"
        );
    }
}

#[tokio::test]
async fn trash_moves_the_message_out_of_every_mailbox() {
    let world = World::new(QRESYNC).await;
    let uid = {
        let mut s = world.imap.lock();
        let uid = s.append(
            "INBOX",
            &message("1@example.com", "one"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.append(
            "INBOX",
            &message("2@example.com", "stays"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        s.copy("INBOX", uid, "Archive");
        uid
    };
    let action = Action::Trash {
        remote_id: format!("INBOX/101:{uid}"),
    };
    world.source().apply(&action).await.unwrap();
    let mut s = world.imap.lock();
    assert_eq!(s.uids("INBOX"), [2]);
    assert!(s.uids("Archive").is_empty());
    assert_eq!(s.uids("Trash").len(), 1);
}

#[tokio::test]
async fn attachments_are_fetched_by_part_and_decoded() {
    let world = World::new(PLAIN).await;
    let uid = {
        let mut s = world.imap.lock();
        let uid = s.append(
            "INBOX",
            &message("1@example.com", "parts"),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        );
        let m = s.message("INBOX", uid);
        m.structure = Some(
            "((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \"7BIT\" 5 1)\
             (\"APPLICATION\" \"PDF\" (\"NAME\" \"a.pdf\") NIL NIL \"BASE64\" 10)\
             (\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \"QUOTED-PRINTABLE\" 9 1) \"MIXED\")"
                .into(),
        );
        m.parts = vec![
            ("2".into(), b"aGVs\r\nbG8=".to_vec()),
            ("3".into(), b"caf=C3=A9".to_vec()),
        ];
        uid
    };
    let source = world.source();
    let remote_id = format!("INBOX/101:{uid}");
    assert_eq!(source.attachment(&remote_id, "2").await.unwrap(), b"hello");
    assert_eq!(
        source.attachment(&remote_id, "3").await.unwrap(),
        "café".as_bytes()
    );
    for part in ["9", "2.1", "x", ""] {
        let result = source.attachment(&remote_id, part).await;
        assert!(
            matches!(result, Err(Error::NotFound(_))),
            "{part}: {result:?}"
        );
    }
    let result = source.attachment("INBOX/101:99", "2").await;
    assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
}

#[tokio::test]
async fn sign_in_failures_are_auth_errors() {
    let world = World::new(PLAIN).await;
    let result = world.source_with(password("wrong")).folders().await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    let result = world.source_with(token("expired")).folders().await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    assert!(world.source_with(token(TOKEN)).folders().await.is_ok());
}

#[tokio::test]
async fn a_refused_token_is_invalidated_and_tried_once_more() {
    let world = World::new(PLAIN).await;
    let tokens = Tokens::new(&["stale", TOKEN]);
    let folders = world
        .source_with(Credentials::OAuth(tokens.clone(), Sasl::XOAuth2))
        .folders()
        .await;
    assert!(folders.is_ok(), "{folders:?}");
    assert_eq!(*tokens.invalidated.lock().unwrap(), ["stale"]);

    let tokens = Tokens::new(&["stale", "revoked", TOKEN]);
    let result = world
        .source_with(Credentials::OAuth(tokens.clone(), Sasl::XOAuth2))
        .folders()
        .await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    assert_eq!(*tokens.invalidated.lock().unwrap(), ["stale"]);
    assert_eq!(*tokens.asked.lock().unwrap(), 2);
}

/// Fastmail's mechanism: the token signs in; a refused one gets the RFC 7628 challenge, the
/// client answers `%x01`, and the error names the status and the issuer's host, not its URL.
#[tokio::test]
async fn oauthbearer_signs_in_and_reads_the_failure_challenge() {
    for auth in [
        vec!["AUTH=OAUTHBEARER".to_owned(), "SASL-IR".to_owned()],
        vec!["AUTH=OAUTHBEARER".to_owned()],
    ] {
        let world = World::new(PLAIN).await;
        world.imap.lock().auth = auth;
        assert!(world.source_with(bearer(TOKEN)).folders().await.is_ok());
        let result = world.source_with(bearer("expired")).folders().await;
        let Err(Error::Auth(message)) = result else {
            panic!("{result:?}");
        };
        assert!(
            message.contains("invalid_token; the server signs in at auth.example.com"),
            "{message}"
        );
        assert!(!message.contains("https://"), "{message}");
        assert!(!message.contains("expired"), "{message}");
    }
}

#[tokio::test]
async fn sasl_works_without_an_initial_response() {
    let world = World::new(PLAIN).await;
    world.imap.lock().auth = vec!["AUTH=PLAIN".into(), "AUTH=XOAUTH2".into()];
    assert!(world.source().folders().await.is_ok());
    let result = world.source_with(token("expired")).folders().await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    let log = world.imap.lock().logged("AUTHENTICATE");
    // The refused token is tried once more after `invalidate`.
    assert_eq!(
        log,
        [
            "AUTHENTICATE PLAIN",
            "AUTHENTICATE XOAUTH2",
            "AUTHENTICATE XOAUTH2"
        ]
    );
}

#[tokio::test]
async fn login_is_used_without_sasl_plain() {
    let world = World::new(PLAIN).await;
    world.imap.lock().auth.clear();
    assert!(world.source().folders().await.is_ok());
    assert_eq!(world.imap.lock().logged("LOGIN").len(), 1);
}

/// A server that offers PLAIN, refuses it and takes the same password with LOGIN.
#[tokio::test]
async fn a_refused_plain_is_tried_with_login_and_later_connections_start_with_it() {
    let world = World::new(PLAIN).await;
    let refusal = "NO [AUTHENTICATIONFAILED] authentication failed";
    world.imap.lock().fail_next("AUTHENTICATE", refusal);
    let source = world.source();
    assert!(source.folders().await.is_ok());
    world.imap.lock().fail_next("LIST", "* BYE closing");
    assert!(source.folders().await.is_err());
    assert!(source.folders().await.is_ok());
    let imap = world.imap.lock();
    assert_eq!(imap.logged("AUTHENTICATE").len(), 1, "{:?}", imap.log);
    assert_eq!(imap.logged("LOGIN").len(), 2, "{:?}", imap.log);
}

/// As GMX and Dovecot do: SASL LOGIN is offered, so it is used, never the LOGIN command.
#[tokio::test]
async fn a_refused_plain_is_tried_with_sasl_login_when_offered() {
    for refusal in ["NO [AUTHENTICATIONFAILED] no", "BAD not here"] {
        let world = World::new(PLAIN).await;
        {
            let mut imap = world.imap.lock();
            imap.auth
                .extend(["AUTH=LOGIN".into(), "LOGINDISABLED".into()]);
            imap.fail_next("AUTHENTICATE", refusal);
        }
        let result = world.source().folders().await;
        assert!(result.is_ok(), "{refusal}: {result:?}");
        let imap = world.imap.lock();
        assert_eq!(imap.logged("AUTHENTICATE").len(), 2, "{:?}", imap.log);
        assert!(imap.logged("LOGIN").is_empty(), "{:?}", imap.log);
    }
}

#[tokio::test]
async fn a_busy_server_gets_no_second_sign_in() {
    let world = World::new(PLAIN).await;
    let busy = "NO [UNAVAILABLE] too many connections";
    world.imap.lock().fail_next("AUTHENTICATE", busy);
    let result = world.source().folders().await;
    assert!(matches!(result, Err(Error::Server { .. })), "{result:?}");
    assert!(world.imap.lock().logged("LOGIN").is_empty());
}

#[tokio::test]
async fn a_refused_plain_stays_refused_when_login_cannot_help() {
    let refusal = "NO [AUTHENTICATIONFAILED] authentication failed";
    // LOGIN is refused, the server hangs up, LOGIN is off.
    for (login, disabled) in [
        ("NO [AUTHENTICATIONFAILED] no", false),
        ("* BYE too many tries", false),
        ("", true),
    ] {
        let world = World::new(PLAIN).await;
        {
            let mut imap = world.imap.lock();
            imap.fail_next("AUTHENTICATE", refusal);
            if disabled {
                imap.auth.push("LOGINDISABLED".into());
            } else {
                imap.fail_next("LOGIN", login);
            }
        }
        let result = world.source().folders().await;
        assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
        let tries = world.imap.lock().logged("LOGIN").len();
        assert_eq!(tries, usize::from(!disabled));
    }
}

#[tokio::test]
async fn starttls_upgrades_before_sign_in() {
    let tls = localhost();
    let imap = FakeImap::start(Mode::StartTls, &tls, PLAIN).await;
    imap.lock().add_mailbox("INBOX", &[], 1);
    let settings = settings((imap.address, Mode::StartTls), (closed_port(), Mode::Tls));
    let folders = source(settings, password(PASSWORD), &tls)
        .folders()
        .await
        .unwrap();
    assert_eq!(folders.len(), 1);
    let log = imap.lock().log.clone();
    let starttls = log.iter().position(|l| l == "STARTTLS").unwrap();
    let sign_in = log
        .iter()
        .position(|l| l.starts_with("AUTHENTICATE"))
        .unwrap();
    assert!(starttls < sign_in, "{log:?}");
}

#[tokio::test]
async fn hostile_answers_are_errors_not_panics() {
    /// A TLS server that greets, reads the first command, sends `answer` and closes.
    async fn hostile(tls: &Tls, answer: &'static [u8]) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let acceptor = TlsAcceptor::from(tls.server.clone());
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            let mut io = BufReader::new(acceptor.accept(tcp).await.unwrap());
            io.get_mut().write_all(b"* OK hi\r\n").await.unwrap();
            let mut line = String::new();
            io.read_line(&mut line).await.unwrap();
            let _ = io.get_mut().write_all(answer).await;
            let _ = io.get_mut().shutdown().await;
        });
        address
    }

    let tls = localhost();
    let answers: [&'static [u8]; 5] = [
        b"* OK {99999999999999}\r\n",
        b"* 1 FETCH (UID 1 BODY[] {5}\r\nab",
        b"h1 MAYBE\r\n",
        b"\xff\xfe\x00 garbage",
        b"+ go on\r\n",
    ];
    for answer in answers {
        let address = hostile(&tls, answer).await;
        let settings = settings((address, Mode::Tls), (closed_port(), Mode::Tls));
        let result = source(settings, password(PASSWORD), &tls).folders().await;
        assert!(
            matches!(
                result,
                Err(Error::Server { .. } | Error::Offline(_) | Error::Rejected(_))
            ),
            "{answer:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn network_and_server_failures_map_to_errors() {
    let tls = localhost();
    let nowhere = settings((closed_port(), Mode::Tls), (closed_port(), Mode::Tls));
    let result = source(nowhere, password(PASSWORD), &tls).folders().await;
    assert!(matches!(result, Err(Error::Offline(_))), "{result:?}");

    let world = World::new(PLAIN).await;
    world.imap.lock().greeting = "* BYE too many connections".into();
    let result = world.source().folders().await;
    assert!(matches!(result, Err(Error::Server { .. })), "{result:?}");
}

#[tokio::test]
async fn refused_requests_are_rejected_and_busy_ones_are_server_errors() {
    let world = World::new(PLAIN).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("1@example.com", "one"),
        "01-Nov-2026 10:00:00 +0000",
        &[],
    );
    let source = world.source();
    let star = Action::SetFlags {
        remote_id: format!("INBOX/101:{uid}"),
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    world
        .imap
        .lock()
        .fail_next("UID STORE", "NO [CANNOT] mailbox is read-only");
    let result = source.apply(&star).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
    world
        .imap
        .lock()
        .fail_next("UID STORE", "NO [UNAVAILABLE] try again later");
    let result = source.apply(&star).await;
    assert!(matches!(result, Err(Error::Server { .. })), "{result:?}");
    // A refused request keeps the connection; a busy server gets a new one.
    assert_eq!(world.imap.lock().connections, 1);
    source.apply(&star).await.unwrap();
    assert_eq!(world.imap.lock().connections, 2);
    assert_eq!(world.imap.lock().flags_of("INBOX", uid), ["\\Flagged"]);
}

#[tokio::test]
async fn headers_sync_without_reading_the_body() {
    let world = World::new(PLAIN).await;
    let raw = message("header@example.com", "headers first");
    world
        .imap
        .lock()
        .append("INBOX", &raw, "11-Nov-2026 10:00:00 +0000", &[]);
    let source = world.source();
    let page = source.sync(None, 10).await.unwrap();
    let rows = new_messages(&page.changes);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].headers.ends_with(b"\r\n\r\n"));
    assert_eq!(rows[0].size as usize, raw.replace('\n', "\r\n").len());
    assert!(
        world
            .imap
            .lock()
            .logged("UID FETCH")
            .iter()
            .all(|q| !q.contains("BODY.PEEK[]"))
    );
    assert_eq!(
        source.body(&rows[0].remote_id).await.unwrap(),
        raw.replace('\n', "\r\n").as_bytes()
    );
    world.imap.lock().mailbox("INBOX").uidvalidity += 1;
    assert!(matches!(
        source.body(&rows[0].remote_id).await,
        Err(Error::NotFound(_))
    ));
}

#[tokio::test]
async fn a_rejected_legacy_action_rechecks_old_flags_and_confirmed_copies() {
    let world = World::new(PLAIN).await;
    let remote = {
        let mut s = world.imap.lock();
        let uid = s.append(
            "INBOX",
            &message("old@example.com", "old"),
            "01-Jan-2000 10:00:00 +0000",
            &["\\Flagged"],
        );
        s.copy("INBOX", uid, "Archive");
        format!("INBOX/{}:{uid}", s.mailbox("INBOX").uidvalidity)
    };
    let source = world.source().with_window(14);
    let initial = source.sync(None, 10).await.unwrap();
    assert!(new_messages(&initial.changes).is_empty());
    let result = source
        .recheck_actions(std::slice::from_ref(&remote))
        .await
        .unwrap();
    assert!(result.contains(&Change::Flags {
        remote_id: remote.clone(),
        flags: Flags {
            starred: true,
            ..Flags::default()
        }
    }));
    assert!(
        result
            .iter()
            .any(|c| matches!(c, Change::Folders {remote_id, folders}
        if remote_id == &remote && folders.len()==2 && folders.iter().any(|f| f=="Archive")
        && folders.iter().any(|f| f=="INBOX")))
    );
    world.imap.lock().mailbox("INBOX").uidvalidity += 1;
    assert!(source.recheck_actions(&[remote]).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_folder_page_tracks_older_copies_and_leaves_the_background_window_bounded() {
    let world = World::new(PLAIN).await;
    let oldest = "01-Jan-2000 10:00:00 +0000";
    let recent = "01-Jan-2090 10:00:00 +0000";
    {
        let mut s = world.imap.lock();
        let uid = s.append("INBOX", &message("old@example.com", "old"), oldest, &[]);
        s.copy("INBOX", uid, "Archive");
        s.append(
            "INBOX",
            &message("middle@example.com", "middle"),
            oldest,
            &[],
        );
        s.append("INBOX", &message("new@example.com", "new"), recent, &[]);
    }
    let source = world.source().with_window(14);
    let recent_page = source.sync(None, 5).await.unwrap();
    assert!(!recent_page.more);
    assert_eq!(
        new_messages(&recent_page.changes)
            .into_iter()
            .map(subject)
            .collect::<Vec<_>>(),
        ["new"]
    );
    // The selected folder stores the old copy under its original remote id.
    let (archive, state) = source
        .folder_page_with_state("Archive", None, 1, Some(&recent_page.cursor))
        .await
        .unwrap();
    assert!(!archive.more);
    assert_eq!(new_messages(&archive.changes)[0].remote_id, "Archive/102:1");
    let (first, state) = source
        .folder_page_with_state("INBOX", None, 1, state.as_ref())
        .await
        .unwrap();
    assert_eq!(subject(new_messages(&first.changes)[0]), "new");
    assert!(first.more);
    let (first, state) = source
        .folder_page_with_state("INBOX", Some(&first.cursor), 1, state.as_ref())
        .await
        .unwrap();
    assert_eq!(subject(new_messages(&first.changes)[0]), "middle");
    assert!(first.more);
    // A failed request before the second page leaves the same cursors usable on retry.
    world
        .imap
        .lock()
        .fail_next("UID FETCH", "NO [UNAVAILABLE] try again");
    assert!(
        source
            .folder_page_with_state("INBOX", Some(&first.cursor), 1, state.as_ref())
            .await
            .is_err()
    );
    let (second, state) = source
        .folder_page_with_state("INBOX", Some(&first.cursor), 1, state.as_ref())
        .await
        .unwrap();
    assert!(!second.more);
    assert_eq!(
        second.changes,
        [Change::Folders {
            remote_id: "Archive/102:1".into(),
            folders: vec!["Archive".into(), "INBOX".into()]
        }]
    );
    // Without CONDSTORE a flag change alone leaves STATUS as it was, so the sync does not open
    // the mailbox (contract v14b)…
    world.imap.lock().set_flags("Archive", 1, &["\\Seen"]);
    let restarted = world.source().with_window(14);
    let skipped = restarted.sync(state.as_ref(), 5).await.unwrap();
    assert_eq!(skipped.changes, []);
    // …until its full check is due (15 minutes; here a cursor without check times). Then a new
    // source after restart sees the same identity and follows an old UID's flags.
    let due = {
        let mut json: serde_json::Value = serde_json::from_str(&state.as_ref().unwrap().0).unwrap();
        for folder in json["folders"].as_array_mut().unwrap() {
            folder.as_object_mut().unwrap().remove("checked");
        }
        SyncCursor(json.to_string())
    };
    let after = restarted.sync(Some(&due), 5).await.unwrap();
    assert!(
        matches!(&after.changes[..], [Change::Flags { remote_id, flags }] if remote_id == "Archive/102:1" && flags.seen)
    );
    // Reopening a cached folder refreshes its flags and removes vanished
    // memberships. Expunging the canonical copy promotes its surviving Inbox alias.
    world.imap.lock().set_flags("Archive", 1, &[]);
    let (head, state) = source
        .folder_page_cached(
            "Archive",
            None,
            5,
            Some(&after.cursor),
            &std::collections::HashSet::from(["Archive/102:1".into()]),
        )
        .await
        .unwrap();
    assert!(head.changes.iter().any(|change| matches!(change,
        Change::Flags { remote_id, flags } if remote_id == "Archive/102:1" && !flags.seen
    )));
    // An OK without the untagged SEARCH result is not evidence of an expunge: a FETCH checks.
    world
        .imap
        .lock()
        .fail_next("UID SEARCH", "OK missing search result");
    let (head, _) = source
        .folder_page_with_state("Archive", None, 5, state.as_ref())
        .await
        .unwrap();
    assert!(
        !head
            .changes
            .iter()
            .any(|c| matches!(c, Change::Deleted { .. }))
    );
    world.imap.lock().expunge("Archive", 1);
    let (head, state) = source
        .folder_page_with_state("Archive", None, 5, state.as_ref())
        .await
        .unwrap();
    assert!(head.changes.contains(&Change::Deleted {
        remote_id: "Archive/102:1".into()
    }));
    let promoted = new_messages(&head.changes);
    assert_eq!(promoted[0].remote_id, "INBOX/101:1");
    assert_eq!(promoted[0].folders, ["INBOX"]);
    world.imap.lock().mailbox("INBOX").uidvalidity += 1;
    assert!(matches!(
        source
            .folder_page_with_state("INBOX", Some(&first.cursor), 1, state.as_ref())
            .await,
        Err(Error::CursorExpired(_))
    ));
    // A bounded rescan explicitly retires cached out-of-window UIDs of the old
    // generation. They cannot be removed by the engine's date-bounded sweep.
    world
        .imap
        .lock()
        .fail_next("UID FETCH", "NO [UNAVAILABLE] interrupted during rescan");
    assert!(matches!(
        source.sync(state.as_ref(), 10).await,
        Err(Error::Server { .. })
    ));
    world
        .imap
        .lock()
        .fail_next("UID SEARCH", "NO [UNAVAILABLE] interrupted head migration");
    assert!(
        source
            .folder_page_with_state("INBOX", None, 1, state.as_ref())
            .await
            .is_err()
    );
    let (head, _) = source
        .folder_page_with_state("INBOX", None, 1, state.as_ref())
        .await
        .unwrap();
    assert!(head.changes.contains(&Change::Deleted {
        remote_id: "INBOX/101:1".into()
    }));
    assert_eq!(new_messages(&head.changes)[0].remote_id, "INBOX/102:3");
    let replacement = source.sync(state.as_ref(), 10).await.unwrap();
    for uid in [1, 2, 3] {
        assert!(replacement.changes.contains(&Change::Deleted {
            remote_id: format!("INBOX/101:{uid}")
        }));
    }
    assert_eq!(
        new_messages(&replacement.changes)[0].remote_id,
        "INBOX/102:3"
    );
}

#[tokio::test]
async fn idle_on_sent_reports_a_change_and_leaves_the_command_connection_free() {
    use std::sync::Arc;
    use std::time::Duration;
    let world = World::new(&["IDLE"]).await;
    let source = Arc::new(world.source());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let watch = tokio::spawn({
        let source = source.clone();
        async move {
            source
                .watch(&["Sent".to_owned()], &|_| {
                    let _ = tx.send(());
                })
                .await
        }
    });
    tokio::time::timeout(Duration::from_secs(3), async {
        rx.recv().await.unwrap(); // EXAMINE finished
        rx.recv().await.unwrap(); // unsolicited EXISTS while IDLE
        assert!(!source.folders().await.unwrap().is_empty());
    })
    .await
    .unwrap();
    watch.abort();
    assert!(watch.await.unwrap_err().is_cancelled());
    assert!(world.imap.lock().log.iter().any(|line| line == "IDLE"));
    assert!(
        world
            .imap
            .lock()
            .log
            .iter()
            .any(|line| line.contains("EXAMINE Sent"))
    );
}

#[tokio::test]
async fn gmail_identity_survives_archive_and_keeps_distinct_messages_in_one_thread() {
    use hyperbox_conformance::imap::Gmail;

    const ALL: &str = "[Gmail]/Tous les messages";
    const LABEL: &str = r#"My "label"\work"#;
    const ID: u64 = 12_784_553_442_303_348_650;
    let world = World::new(&["X-GM-EXT-1"]).await;
    let raw = message("duplicate@example.com", "first");
    let date = "11-Nov-2026 10:00:00 +0000";
    let (inbox, all) = {
        let mut s = world.imap.lock();
        s.mailbox("Archive").attributes.clear();
        s.add_mailbox(ALL, &["\\All"], 881);
        s.add_mailbox(LABEL, &[], 999);
        let inbox = s.append("INBOX", &raw, date, &[]);
        s.message("INBOX", inbox).gmail = Some(Gmail {
            id: ID,
            thread: ID - 1,
            labels: ["\\Inbox", LABEL].into_iter().map(str::to_owned).collect(),
        });
        let other = s.append(ALL, &message("duplicate@example.com", "other"), date, &[]);
        s.message(ALL, other).gmail = Some(Gmail {
            id: ID + 1,
            thread: ID - 1,
            labels: Default::default(),
        });
        let all = s.copy("INBOX", inbox, ALL);
        s.copy("INBOX", inbox, LABEL);
        (inbox, all)
    };
    let source = world.source().with_gmail_extensions();
    // Open a folder first, before the background scan has seen any aliases.
    let (head, state) = source
        .folder_page_with_state("INBOX", None, 10, None)
        .await
        .unwrap();
    let first = new_messages(&head.changes)[0];
    let remote = format!("gm:{ID}");
    assert_eq!(first.remote_id, remote);
    assert_eq!(first.folders, ["INBOX", ALL, LABEL]);
    let folders = source.folders().await.unwrap();
    assert_eq!(
        folders
            .iter()
            .find(|f| f.remote_id == "Archive")
            .unwrap()
            .role,
        None
    );
    let (calls, state) = sync_all(&source, state, 10).await;
    let changes: Vec<_> = calls.into_iter().flatten().collect();
    let rows = new_messages(&changes);
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|m| m.provider_thread == Some((ID - 1).to_string()))
    );
    assert!(rows.iter().any(|m| m.remote_id == format!("gm:{}", ID + 1)));
    assert_eq!(rows.iter().filter(|m| m.remote_id == remote).count(), 1);
    let archive = Action::Move {
        remote_id: remote.clone(),
        add: vec![ALL.into()],
        remove: vec!["INBOX".into()],
    };
    assert_eq!(source.apply(&archive).await.unwrap(), Applied::Unchanged);
    {
        let mut s = world.imap.lock();
        assert!(
            !s.message(ALL, all)
                .gmail
                .as_ref()
                .unwrap()
                .labels
                .contains("\\Inbox")
        );
        // Server applied archive before the client restarted and replayed its queued action.
        s.expunge("INBOX", inbox);
    }
    let source = world.source().with_gmail_extensions();
    assert_eq!(source.apply(&archive).await.unwrap(), Applied::Unchanged);
    let page = source
        .folder_page_with_state("INBOX", None, 10, Some(&state))
        .await
        .unwrap()
        .0;
    assert!(page.changes.iter().any(|c| matches!(c, Change::Folders { remote_id, folders } if *remote_id == remote && folders == &[ALL, LABEL])));
    assert!(
        !page
            .changes
            .iter()
            .any(|c| matches!(c, Change::Deleted { .. }))
    );
    assert_eq!(
        source.body(&remote).await.unwrap(),
        raw.replace('\n', "\r\n").as_bytes()
    );
    let remove_label = Action::Move {
        remote_id: remote.clone(),
        add: vec![],
        remove: vec![LABEL.into()],
    };
    assert_eq!(
        source.apply(&remove_label).await.unwrap(),
        Applied::Unchanged
    );
    assert!(
        !world
            .imap
            .lock()
            .message(ALL, all)
            .gmail
            .as_ref()
            .unwrap()
            .labels
            .contains(LABEL)
    );
    // The pre-existing password-based IMAP profile on the very same server keeps its UIDs.
    let generic = world.source().folder_page(ALL, None, 10).await.unwrap();
    assert!(
        new_messages(&generic.changes)
            .iter()
            .all(|m| m.remote_id.starts_with(ALL) && m.provider_thread.is_none())
    );
    let trash = Action::Trash {
        remote_id: remote.clone(),
    };
    assert_eq!(source.apply(&trash).await.unwrap(), Applied::Unchanged);
    {
        let mut s = world.imap.lock();
        assert!(
            s.message(ALL, all)
                .gmail
                .as_ref()
                .unwrap()
                .labels
                .contains("\\Trash")
        );
        assert!(s.logged("UID MOVE").is_empty());
        assert!(s.logged("UID EXPUNGE").is_empty());
        assert!(s.logged("UID SEARCH HEADER").is_empty());
    }
    // Archive can remove the last visible UID when All Mail is hidden from IMAP.
    {
        let mut s = world.imap.lock();
        s.mailboxes.retain(|f| f.path != ALL && f.path != LABEL);
    }
    let source = world.source().with_gmail_extensions();
    let remote = format!("gm:{ID}");
    let lost = source
        .recheck_actions(std::slice::from_ref(&remote))
        .await
        .unwrap();
    assert!(matches!(lost.as_slice(), [Change::Folders { folders, .. }] if folders.is_empty()));
    // With full mailbox coverage the same search can confirm permanent deletion.
    {
        let mut s = world.imap.lock();
        s.add_mailbox(ALL, &["\\All"], 111);
        s.add_mailbox("Junk", &["\\Junk"], 112);
    }
    let gone = source
        .recheck_actions(std::slice::from_ref(&remote))
        .await
        .unwrap();
    assert!(matches!(gone.as_slice(), [Change::Deleted { remote_id }] if *remote_id == remote));
}

#[tokio::test]
async fn reader_loads_uncached_bodies_while_sync_or_prefetch_is_waiting_on_the_server() {
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::time::timeout;

    let world = World::new(PLAIN).await;
    let raw = message("reader@example.com", "Unread body");
    world
        .imap
        .lock()
        .append("INBOX", &raw, "11-Nov-2026 10:00:00 +0000", &[]);
    world.imap.lock().append(
        "INBOX",
        &message("prefetch@example.com", "Prefetched body"),
        "11-Nov-2026 10:00:00 +0000",
        &[],
    );
    let source = Arc::new(world.source());
    for command in ["LIST", "UID FETCH"] {
        let (release, hold) = tokio::sync::oneshot::channel();
        world.imap.lock().pause = Some((command.into(), hold));
        let source_for_background = source.clone();
        let background = tokio::spawn(async move {
            if command == "LIST" {
                source_for_background.sync(None, 10).await.unwrap();
            } else {
                source_for_background
                    .prefetch_body("INBOX/101:2")
                    .await
                    .unwrap();
            }
        });
        timeout(Duration::from_secs(2), async {
            while world.imap.lock().pause.is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("background reached its command");
        let deferred = timeout(
            Duration::from_secs(1),
            source.try_prefetch_body("INBOX/101:1"),
        )
        .await
        .expect("prefetch queued behind the busy session")
        .unwrap();
        assert!(deferred.is_none());
        let body = timeout(Duration::from_secs(1), source.body("INBOX/101:1"))
            .await
            .expect("reader waited for the background reply")
            .unwrap();
        assert_eq!(body, raw.replace('\n', "\r\n").as_bytes());
        release.send(()).unwrap();
        background.await.unwrap();
    }
    assert_eq!(
        world.imap.lock().connections,
        2,
        "reuse the reader connection"
    );
}

#[tokio::test]
async fn a_kept_gmail_reader_finds_a_message_in_a_newly_exposed_label() {
    use hyperbox_conformance::imap::Gmail;
    let world = World::new(&["X-GM-EXT-1"]).await;
    let raw = message("fresh@example.com", "Stored under one label");
    let source = world.source().with_gmail_extensions();
    for (folder, id) in [("INBOX", 100), ("New label", 101)] {
        {
            let mut s = world.imap.lock();
            if folder != "INBOX" {
                s.add_mailbox(folder, &[], 201);
            }
            let uid = s.append(folder, &raw, "11-Nov-2026 10:00:00 +0000", &[]);
            s.message(folder, uid).gmail = Some(Gmail {
                id,
                thread: id,
                labels: Default::default(),
            });
        }
        assert_eq!(
            source.body(&format!("gm:{id}")).await.unwrap(),
            raw.replace('\n', "\r\n").as_bytes()
        );
    }
    assert_eq!(world.imap.lock().logged("LIST").len(), 2);
    assert_eq!(world.imap.lock().connections, 1);
}

#[tokio::test]
async fn a_server_refusing_a_third_connection_can_still_serve_the_reader() {
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::time::timeout;

    let world = World::new(&["IDLE"]).await;
    let raw = message("limited@example.com", "On a two-connection server");
    world
        .imap
        .lock()
        .append("INBOX", &raw, "11-Nov-2026 10:00:00 +0000", &[]);
    let source = Arc::new(world.source());
    source.folders().await.unwrap();
    let (changed, mut events) = tokio::sync::mpsc::unbounded_channel();
    let watcher = tokio::spawn({
        let source = source.clone();
        async move {
            source
                .watch(&["Sent".to_owned()], &|_| {
                    let _ = changed.send(());
                })
                .await
        }
    });
    let deadline = Duration::from_secs(2);
    timeout(deadline, events.recv()).await.unwrap().unwrap();
    timeout(deadline, events.recv()).await.unwrap().unwrap();
    assert_eq!(world.imap.lock().connections, 2);
    world.imap.lock().greeting = "* BYE [LIMIT] too many connections".into();

    // The command connection is occupied when the reader opens this message.
    let (resume, paused) = tokio::sync::oneshot::channel();
    world.imap.lock().pause = Some(("LIST".into(), paused));
    let folders = tokio::spawn({
        let source = source.clone();
        async move { source.folders().await }
    });
    timeout(deadline, async {
        while world.imap.lock().pause.is_some() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let read = tokio::spawn({
        let source = source.clone();
        async move { source.body("INBOX/101:1").await }
    });
    timeout(deadline, async {
        while world.imap.lock().connections < 3 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    resume.send(()).unwrap();
    folders.await.unwrap().unwrap();
    let wire = raw.replace('\n', "\r\n");
    assert_eq!(
        timeout(deadline, read).await.unwrap().unwrap().unwrap(),
        wire.as_bytes()
    );

    // Reopening when the command session is free needs no additional login.
    assert_eq!(source.body("INBOX/101:1").await.unwrap(), wire.as_bytes());
    assert_eq!(world.imap.lock().connections, 3);
    // The person's bodies share the command connection: a download ahead of need (a body or
    // a file of up to 5 MB) never holds it, though it is free now.
    assert!(
        source
            .try_prefetch_body("INBOX/101:1")
            .await
            .unwrap()
            .is_none()
    );
    let ahead = source
        .fetch_attachment("INBOX/101:1", "1", Priority::Background, &|_, _| {})
        .await
        .unwrap();
    assert!(ahead.is_none());
    assert!(!watcher.is_finished());
    watcher.abort();
}

/// iCloud answers a SEARCH that finds nothing with only its tagged OK: no match, not an error
/// that keeps the account offline.
#[tokio::test]
async fn a_search_without_a_search_line_finds_nothing() {
    use hyperbox_core::contract::query::parse;
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        s.search_omits_empty = true;
        let date = "10-Nov-2026 10:00:00 +0000";
        s.append(
            "INBOX",
            &message("report@example.com", "summer report"),
            date,
            &[],
        );
    }
    let page = world
        .source()
        .search(
            &parse("winter").unwrap(),
            5,
            None,
            &std::collections::HashSet::new(),
        )
        .await
        .unwrap();
    assert!(page.messages.is_empty());
}

#[tokio::test]
async fn search_fetches_only_matching_headers_and_tracks_copies_without_skipping_sync() {
    use hyperbox_core::contract::query::parse;
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        let date = "10-Nov-2026 10:00:00 +0000";
        let uid = s.append(
            "INBOX",
            &message("report@example.com", "summer report"),
            date,
            &[],
        );
        s.copy("INBOX", uid, "Archive");
        s.append(
            "INBOX",
            &message("skip@example.com", "unrelated"),
            date,
            &[],
        );
        let also_trash = s.append(
            "Archive",
            &message("alias@example.com", "summer copy"),
            date,
            &[],
        );
        s.copy("Archive", also_trash, "Trash");
        s.append(
            "Trash",
            &message("gone@example.com", "summer report"),
            date,
            &[],
        );
    }
    let source = world.source();
    assert!(matches!(
        source
            .search(
                &parse("is:automated").unwrap(),
                5,
                None,
                &std::collections::HashSet::new()
            )
            .await,
        Err(Error::Rejected(_))
    ));
    assert_eq!(world.imap.lock().connections, 0);
    let q = parse("summer -in:trash -in:spam").unwrap();
    let page = source
        .search(&q, 5, None, &std::collections::HashSet::new())
        .await
        .unwrap();
    let (hits, aliases) = (page.messages, page.identity_state);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].remote_id, "INBOX/101:1");
    assert_eq!(hits[0].folders, ["INBOX", "Archive"]);
    assert!(subject(&hits[0]).contains("summer report"));
    assert!(
        world
            .imap
            .lock()
            .log
            .iter()
            .all(|l| !l.contains("BODY.PEEK[]"))
    );
    // Search a different folder spelling of the same hit and keep its canonical ID.
    let again = source
        .search(
            &parse("report in:archive").unwrap(),
            5,
            aliases.as_ref(),
            &std::collections::HashSet::new(),
        )
        .await
        .unwrap();
    assert_eq!(again.messages[0].remote_id, hits[0].remote_id);
    let known: std::collections::HashSet<_> = hits.iter().map(|m| m.remote_id.clone()).collect();
    world.imap.lock().set_flags("INBOX", 1, &["\\Seen"]);
    world.imap.lock().log.clear();
    let cached = source
        .search(
            &parse("report in:archive").unwrap(),
            5,
            aliases.as_ref(),
            &known,
        )
        .await
        .unwrap();
    assert_eq!(cached.remote_ids, ["INBOX/101:1"]);
    assert!(cached.messages.is_empty());
    assert!(cached.identity_state.is_none());
    assert!(
        !world
            .imap
            .lock()
            .log
            .iter()
            .any(|l| l.contains("BODY.PEEK[HEADER]"))
    );
    {
        let mut server = world.imap.lock();
        server.copy("INBOX", 1, "Sent");
        server.log.clear();
    }
    let new_alias = source
        .search(
            &parse("report in:sent").unwrap(),
            5,
            aliases.as_ref(),
            &known,
        )
        .await
        .unwrap();
    assert_eq!(new_alias.remote_ids, ["INBOX/101:1"]);
    assert_eq!(new_alias.messages.len(), 1);
    assert!(new_alias.messages[0].folders.contains(&"Sent".into()));
    assert!(new_alias.messages[0].flags.seen);
    assert!(new_alias.identity_state.is_some());
    assert_eq!(
        world
            .imap
            .lock()
            .log
            .iter()
            .filter(|l| l.contains("BODY.PEEK[HEADER]"))
            .count(),
        1
    );
    let second_sent = source
        .search(
            &parse("report in:sent").unwrap(),
            5,
            new_alias.identity_state.as_ref(),
            &known,
        )
        .await
        .unwrap();
    assert_eq!(second_sent.remote_ids, new_alias.remote_ids);
    assert!(second_sent.messages.is_empty());
    let (pages, _) = sync_all(&source, new_alias.identity_state, 5).await;
    assert!(
        pages
            .iter()
            .flatten()
            .any(|c| matches!(c, Change::Flags {remote_id, flags}
        if remote_id == "INBOX/101:1" && flags.seen))
    );
    assert!(
        pages
            .iter()
            .any(|page| new_messages(page).iter().any(|m| subject(m) == "unrelated"))
    );
}

#[tokio::test]
async fn search_gmail_uses_all_mail_stable_ids_and_one_header_batch() {
    use hyperbox_conformance::imap::Gmail;
    use hyperbox_core::contract::query::parse;

    let world = World::new(&["X-GM-EXT-1"]).await;
    {
        let mut server = world.imap.lock();
        server.add_mailbox("Tous", &["\\All"], 825);
        let uid = server.append(
            "Tous",
            &message("test@example.com", "matches"),
            "10-Nov-2026 10:00:00 +0000",
            &[],
        );
        server.message("Tous", uid).gmail = Some(Gmail {
            id: 123456789,
            thread: 12345,
            labels: ["\\Inbox".into()].into_iter().collect(),
        });
        server.copy("Tous", uid, "INBOX");
    }
    {
        let mut server = world.imap.lock();
        let uid = server.append(
            "Tous",
            &message("archived@example.com", "old receipt"),
            "01-Jan-2026 12:00:00 +0000",
            &[],
        );
        server.message("Tous", uid).gmail = Some(Gmail {
            id: 789,
            thread: 10,
            labels: ["Receipts".into()].into_iter().collect(),
        });
    }
    let source = world.source().with_gmail_extensions();
    let q = parse("matches -in:spam -in:trash").unwrap();
    let hits = source
        .search(&q, 12, None, &std::collections::HashSet::new())
        .await
        .unwrap()
        .messages;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].remote_id, "gm:123456789");
    assert_eq!(hits[0].provider_thread.as_deref(), Some("12345"));
    assert!(hits[0].folders.contains(&"INBOX".into()));
    let log = world.imap.lock().log.clone();
    assert_eq!(
        log.iter()
            .filter(|line| line.starts_with("EXAMINE"))
            .count(),
        1
    );
    assert_eq!(
        log.iter()
            .filter(|line| line.contains("BODY.PEEK[HEADER]"))
            .count(),
        1
    );
    let known: std::collections::HashSet<_> = hits.iter().map(|m| m.remote_id.clone()).collect();
    world.imap.lock().log.clear();
    // The account-wide ID lets us reuse the cached result even without a mailbox cursor.
    let cached = source.search(&q, 12, None, &known).await.unwrap();
    assert_eq!(cached.remote_ids, ["gm:123456789"]);
    assert!(cached.messages.is_empty());
    assert!(cached.identity_state.is_none());
    assert!(
        !world
            .imap
            .lock()
            .log
            .iter()
            .any(|l| l.contains("BODY.PEEK[HEADER]"))
    );
    world.imap.lock().log.clear();
    let mixed = source
        .search(&parse("-in:spam -in:trash").unwrap(), 12, None, &known)
        .await
        .unwrap();
    assert_eq!(mixed.remote_ids, ["gm:123456789", "gm:789"]);
    assert_eq!(mixed.messages.len(), 1);
    assert_eq!(mixed.messages[0].remote_id, "gm:789");
    assert_eq!(
        world
            .imap
            .lock()
            .log
            .iter()
            .filter(|l| l.contains("BODY.PEEK[HEADER]"))
            .count(),
        1
    );
    // Archive is computed even when there is no Archive mailbox in Gmail. The
    // server also knows labels hidden from IMAP LIST.
    let archived = source
        .search(
            &parse("in:archive").unwrap(),
            2,
            None,
            &std::collections::HashSet::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        archived
            .messages
            .iter()
            .map(|m| m.remote_id.as_str())
            .collect::<Vec<_>>(),
        ["gm:789"]
    );
    let opposite = source
        .search(
            &parse("-in:archive").unwrap(),
            2,
            None,
            &std::collections::HashSet::new(),
        )
        .await;
    assert_eq!(
        opposite
            .unwrap()
            .messages
            .iter()
            .map(|m| m.remote_id.as_str())
            .collect::<Vec<_>>(),
        ["gm:123456789"]
    );
    assert!(
        world
            .imap
            .lock()
            .log
            .iter()
            .any(|l| l.contains("{in:inbox in:sent in:draft in:trash in:spam}"))
    );
    let excluded = source
        .search(
            &parse("-in:\"Receipts\"").unwrap(),
            2,
            None,
            &std::collections::HashSet::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        excluded
            .messages
            .iter()
            .map(|m| m.remote_id.as_str())
            .collect::<Vec<_>>(),
        ["gm:123456789"]
    );
}

#[tokio::test]
async fn foreground_body_reads_overlap_without_occupying_the_command_connection() {
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::time::timeout;

    let world = World::new(PLAIN).await;
    let raw = message("reader@example.com", "Visible body");
    let expected = raw.replace('\n', "\r\n");
    for _ in 0..3 {
        world
            .imap
            .lock()
            .append("INBOX", &raw, "11-Nov-2026 10:00:00 +0000", &[]);
    }
    let source = Arc::new(world.source());
    source.folders().await.unwrap(); // a warm sync connection stays available
    let deadline = Duration::from_secs(2);
    let read = |uid| {
        let source = source.clone();
        tokio::spawn(async move { source.body(&format!("INBOX/101:{uid}")).await })
    };
    let pause = || {
        let (release, hold) = tokio::sync::oneshot::channel();
        world.imap.lock().pause = Some(("UID FETCH".into(), hold));
        release
    };
    let reached = || async {
        timeout(deadline, async {
            while world.imap.lock().pause.is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the foreground UID FETCH did not reach the server")
    };

    let release_first = pause();
    let first = read(1);
    reached().await;
    let release_second = pause();
    let second = read(2);
    reached().await;

    let mut queued = read(3);
    timeout(deadline, source.folders())
        .await
        .expect("sync waited behind a reader")
        .unwrap();
    assert!(
        timeout(Duration::from_millis(100), &mut queued)
            .await
            .is_err()
    );
    assert_eq!(
        world.imap.lock().connections,
        3,
        "two readers and one command socket"
    );

    // A cancelled literal must not corrupt the next caller's protocol stream.
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    release_first.send(()).unwrap();
    assert_eq!(
        timeout(deadline, queued).await.unwrap().unwrap().unwrap(),
        expected.as_bytes()
    );
    release_second.send(()).unwrap();
    assert_eq!(second.await.unwrap().unwrap(), expected.as_bytes());
    assert_eq!(
        source.body("INBOX/101:1").await.unwrap(),
        expected.as_bytes()
    );
    assert_eq!(
        world.imap.lock().connections,
        4,
        "only the cancelled socket was replaced"
    );
}

#[tokio::test]
async fn gmail_catchup_defers_completed_labels_then_checks_them_before_finishing() {
    use hyperbox_conformance::imap::Gmail;
    let world = World::new(&["X-GM-EXT-1"]).await;
    let (inbox, in_all) = {
        let mut server = world.imap.lock();
        server.add_mailbox("All Mail", &["\\All"], 400);
        server.add_mailbox("Drafts", &["\\Drafts"], 500);
        let inbox = server.append(
            "INBOX",
            &message("label@example.com", "labelled"),
            "02-Jan-2090 12:00:00 +0000",
            &[],
        );
        server.message("INBOX", inbox).gmail = Some(Gmail {
            id: 100,
            thread: 100,
            labels: ["\\Inbox".into()].into_iter().collect(),
        });
        let copy = server.copy("INBOX", inbox, "All Mail");
        for i in 0..5 {
            let uid = server.append(
                "All Mail",
                &message(&format!("letter{i}@example.com"), "letter"),
                "01-Jan-2090 12:00:00 +0000",
                &[],
            );
            server.message("All Mail", uid).gmail = Some(Gmail {
                id: i + 200,
                thread: i + 200,
                labels: Default::default(),
            });
        }
        server.add_mailbox("Projects", &[], 600);
        for i in 0..4 {
            let uid = server.append(
                "Projects",
                &message(&format!("project{i}@example.com"), "project update"),
                "01-Jan-2090 12:00:00 +0000",
                &[],
            );
            server.message("Projects", uid).gmail = Some(Gmail {
                id: i + 400,
                thread: i + 400,
                labels: ["Projects".into()].into_iter().collect(),
            });
            server.copy("Projects", uid, "All Mail");
        }
        (inbox, copy)
    };
    let make_source = || world.source().with_gmail_extensions().with_window(14);
    let first = make_source().sync(None, 1).await.unwrap();
    assert!(first.more);
    // Simulate restart with the saved checkpoint, then new activity in completed folders.
    {
        let mut server = world.imap.lock();
        server.log.clear();
        server.expunge("INBOX", inbox);
        server
            .message("All Mail", in_all)
            .gmail
            .as_mut()
            .unwrap()
            .labels
            .clear();
        let draft = server.append(
            "Drafts",
            &message("draft@example.com", "saved draft"),
            "03-Jan-2090 12:00:00 +0000",
            &["\\Draft"],
        );
        server.message("Drafts", draft).gmail = Some(Gmail {
            id: 300,
            thread: 300,
            labels: ["\\Draft".into()].into_iter().collect(),
        });
    }
    let resumed = make_source();
    let page = resumed.sync(Some(&first.cursor), 1).await.unwrap();
    assert!(page.more);
    assert!(
        !world
            .imap
            .lock()
            .log
            .iter()
            .any(|line| line.starts_with("EXAMINE Drafts"))
    );
    {
        let server = world.imap.lock();
        let visited: std::collections::BTreeSet<_> = server
            .log
            .iter()
            .filter(|line| line.starts_with("EXAMINE "))
            .collect();
        assert_eq!(
            visited.len(),
            1,
            "a resumed catch-up page should work on one folder: {visited:?}"
        );
    }
    let (remaining, _) = sync_all(&resumed, Some(page.cursor), 1).await;
    let changes = remaining.concat();
    assert!(
        new_messages(&changes)
            .iter()
            .any(|m| m.remote_id == "gm:403")
    );
    assert!(changes.iter().any(|c| matches!(c, Change::Folders { remote_id, folders } if remote_id=="gm:100" && folders==&["All Mail"])));
    assert!(
        new_messages(&changes)
            .iter()
            .any(|m| m.remote_id == "gm:300" && m.flags.draft)
    );
    assert!(
        !changes
            .iter()
            .any(|c| matches!(c,Change::Deleted {remote_id} if remote_id=="gm:100"))
    );
}

#[tokio::test]
async fn cached_folder_reopen_rechecks_flags_labels_and_only_fetches_missing_headers() {
    use hyperbox_conformance::imap::Gmail;
    use std::collections::HashSet;

    for gmail in [false, true] {
        let world = World::new(if gmail { &["X-GM-EXT-1"] } else { PLAIN }).await;
        let source = if gmail {
            world.source().with_gmail_extensions()
        } else {
            world.source()
        };
        let add = |name: &str, id: u64| {
            let mut world = world.imap.lock();
            let uid = world.append(
                "INBOX",
                &message(&format!("{name}@example.com"), name),
                "11-Nov-2026 10:00:00 +0000",
                &[],
            );
            if gmail {
                world.message("INBOX", uid).gmail = Some(Gmail {
                    id,
                    thread: id,
                    labels: ["\\Inbox".into()].into_iter().collect(),
                });
            }
            uid
        };
        let kept = add("kept", 101);
        add("evicted", 102);
        if gmail {
            world.imap.lock().add_mailbox("Trips", &[], 220);
        }
        let (first, state) = source
            .folder_page_with_state("INBOX", None, 5, None)
            .await
            .unwrap();
        assert_eq!(new_messages(&first.changes).len(), 2);
        let id = if gmail { "gm:101" } else { "INBOX/101:1" };
        let cached = HashSet::from([id.to_owned()]);
        let since = world.imap.lock().log.len();
        world.imap.lock().set_flags("INBOX", kept, &["\\Seen"]);
        if gmail {
            world
                .imap
                .lock()
                .message("INBOX", kept)
                .gmail
                .as_mut()
                .unwrap()
                .labels
                .insert("Trips".into());
        }
        add("new", 103);
        let (page, state) = source
            .folder_page_cached("INBOX", None, 5, state.as_ref(), &cached)
            .await
            .unwrap();
        let fetched = new_messages(&page.changes);
        let subjects: HashSet<_> = fetched.iter().map(|s| subject(s)).collect();
        assert_eq!(
            subjects,
            HashSet::from(["evicted".to_string(), "new".to_string()])
        );
        assert!(page.changes.iter().any(
            |c| matches!(c, Change::Flags {remote_id, flags} if remote_id == id && flags.seen)
        ));
        let membership = if gmail { "Trips" } else { "INBOX" };
        assert!(page.changes.iter().any(|change| matches!(
            change, Change::Folders { remote_id, folders }
                if remote_id == id && folders.iter().any(|name| name == membership)
        )));
        let commands = world.imap.lock().log[since..].to_vec();
        let header_requests: Vec<_> = commands
            .iter()
            .filter(|line| line.contains("BODY.PEEK[HEADER]"))
            .collect();
        assert_eq!(header_requests.len(), 1);
        assert!(
            header_requests[0].starts_with("UID FETCH 2:3 "),
            "{header_requests:?}"
        );

        let all = fetched
            .iter()
            .map(|s| s.remote_id.clone())
            .chain(cached.into_iter())
            .collect::<HashSet<_>>();
        let since = world.imap.lock().log.len();
        let (again, state) = source
            .folder_page_cached("INBOX", None, 5, state.as_ref(), &all)
            .await
            .unwrap();
        assert_eq!(new_messages(&again.changes).len(), 0);
        let commands = world.imap.lock().log[since..].to_vec();
        assert!(commands.iter().any(|line| line.starts_with("EXAMINE")));
        assert!(
            commands
                .iter()
                .any(|line| line.starts_with("UID FETCH 1:3 (UID FLAGS"))
        );
        assert!(
            !commands
                .iter()
                .any(|line| line.contains("BODY.PEEK[HEADER]"))
        );

        // The same UID after a generation change is a different locator, even when the
        // server supplies the same Gmail IDs or the store still has the old generic rows.
        world.imap.lock().mailbox("INBOX").uidvalidity += 1;
        let (replacement, _) = source
            .folder_page_cached("INBOX", None, 5, state.as_ref(), &all)
            .await
            .unwrap();
        assert_eq!(new_messages(&replacement.changes).len(), 3);
    }
}

#[tokio::test]
async fn delivery_from_a_folder_refresh_uses_the_previous_uid_boundary() {
    let world = World::new(CONDSTORE).await;
    let source = world.source();
    let append = |subject: &str| {
        world.imap.lock().append(
            "INBOX",
            &message(&format!("{subject}@example.com"), subject),
            "01-Nov-2026 10:00:00 +0000",
            &[],
        )
    };
    append("history");
    let (pages, cursor) = sync_all(&source, None, 50).await;
    assert!(
        pages
            .iter()
            .flat_map(|page| new_messages(page))
            .all(|m| !m.arrived)
    );
    append("delivery");
    let (head, cursor) = source
        .folder_page_with_state("INBOX", None, 50, Some(&cursor))
        .await
        .unwrap();
    let arrivals = |changes: &[Change]| {
        new_messages(changes)
            .into_iter()
            .filter(|m| m.arrived)
            .map(subject)
            .collect::<Vec<_>>()
    };
    assert_eq!(arrivals(&head.changes), ["delivery"]);
    let (pages, cursor) = sync_all(&source, cursor, 50).await;
    assert!(
        pages.iter().all(|page| arrivals(page).is_empty()),
        "account scan cannot repeat the IDLE delivery"
    );
    append("next");
    let (pages, _) = sync_all(&source, Some(cursor), 50).await;
    assert_eq!(
        pages
            .iter()
            .flat_map(|page| arrivals(page))
            .collect::<Vec<_>>(),
        ["next"]
    );
}

#[tokio::test]
async fn draft_reconciliation_recovers_after_append_and_mailbox_uid_reuse() {
    use hyperbox_core::contract::source::DraftMirror;
    const KEY: &str = "11111111-1234-4123-8123-111111111111";
    let world = World::new(PLAIN).await;
    let source = world.source();
    let first = DraftMirror::new(KEY, 1, [3; 32]).unwrap();
    let next = DraftMirror::new(KEY, 2, [3; 32]).unwrap();
    let make = |id: &str, revision| {
        format!(
            "Message-ID: <{id}>\r\n{}: {revision}\r\n\r\nSaved {revision}\r\n",
            DraftMirror::REVISION_HEADER
        )
    };
    let old = String::from_utf8(first.sign(make(first.message_id(), 1).as_bytes())).unwrap();
    let new = String::from_utf8(next.sign(make(next.message_id(), 2).as_bytes())).unwrap();
    let foreign = make(&format!("foreign-{}", first.message_id()), 1);
    let date = "11-Nov-2026 09:00:00 +0000";
    {
        let mut server = world.imap.lock();
        server.add_mailbox("Brouillons", &["\\Drafts"], 105);
        server.append("Brouillons", &foreign, date, &["\\Draft", "\\Deleted"]);
    }
    source
        .mirror_draft(&first, Some(old.as_bytes()))
        .await
        .unwrap();
    // Resume after the replacement reached the server, but before the old copy was removed.
    world
        .imap
        .lock()
        .fail_next("UID STORE", "NO [UNAVAILABLE] disconnected");
    assert!(
        source
            .mirror_draft(&next, Some(new.as_bytes()))
            .await
            .is_err()
    );
    assert_eq!(world.imap.lock().uids("Brouillons"), [1, 2, 3]);
    let restarted = world.source();
    restarted
        .mirror_draft(&next, Some(new.as_bytes()))
        .await
        .unwrap();
    assert_eq!(world.imap.lock().uids("Brouillons"), [1, 3]);
    assert_eq!(world.imap.lock().logged("APPEND").len(), 2);
    // Former UID 3 is now another draft in a new generation; the owned copy has moved.
    {
        let mut server = world.imap.lock();
        let mailbox = server.mailbox("Brouillons");
        mailbox.uidvalidity += 1;
        mailbox.messages.clear();
        mailbox.uidnext = 3;
        server.append(
            "Brouillons",
            &new.replace("Saved 2", "Edited elsewhere")
                .replace("\r\n", "\n"),
            date,
            &["\\Draft"],
        );
        server.append("Brouillons", &new.replace("\r\n", "\n"), date, &["\\Draft"]);
    }
    restarted.mirror_draft(&next, None).await.unwrap();
    restarted.mirror_draft(&next, None).await.unwrap();
    assert_eq!(world.imap.lock().uids("Brouillons"), [3]);
    assert!(world.imap.lock().logged("EXPUNGE").is_empty());
}

#[tokio::test]
async fn draft_cleanup_without_uidplus_marks_the_verified_uid_and_expunges_drafts() {
    use hyperbox_core::contract::source::DraftMirror;
    let world = World::new(&[]).await;
    let source = world.source();
    let draft = DraftMirror::new("11111111-1234-4123-8123-111111111111", 1, [3; 32]).unwrap();
    let raw = format!(
        "Message-ID: <{}>\r\n{}: 1\r\n\r\nOne\r\n",
        draft.message_id(),
        DraftMirror::REVISION_HEADER
    );
    let raw = String::from_utf8(draft.sign(raw.as_bytes())).unwrap();
    {
        let mut server = world.imap.lock();
        server.add_mailbox("Drafts", &["\\Drafts"], 139);
        server.append(
            "Drafts",
            &raw.replace("One", "Another").replace("\r\n", "\n"),
            "11-Nov-2026 09:00:00 +0000",
            &["\\Draft"],
        );
    }
    assert!(
        source
            .mirror_draft(&draft, Some(raw.as_bytes()))
            .await
            .unwrap()
            .is_some()
    );
    source.mirror_draft(&draft, None).await.unwrap();
    let mut server = world.imap.lock();
    // The other client's copy stays; the old copy does not stay behind marked forever.
    assert_eq!(server.uids("Drafts"), [1]);
    assert_eq!(server.flags_of("Drafts", 1), ["\\Draft"]);
    assert_eq!(server.logged("EXPUNGE").len(), 1);
    assert!(server.logged("UID EXPUNGE").is_empty());
}
