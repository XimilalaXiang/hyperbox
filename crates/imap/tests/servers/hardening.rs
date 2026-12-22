//! Tests from a security review: no Move without a destination, byte budgets, a hostile or
//! unusual server, and the own-client risks (STARTTLS, unsolicited answers, BYE, LIST names).

use std::net::SocketAddr;
use std::time::Duration;

use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::{FlagChanges, Flags};
use hyperbox_core::contract::source::{Action, Change, MailSource, MailSubmission};
use hyperbox_imap::{Credentials, Sasl};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use crate::imap::{CONDSTORE, PLAIN, QRESYNC, World, new_messages, subject, sync_all};
use hyperbox_conformance::imap::{FakeImap, PASSWORD, TOKEN};
use hyperbox_conformance::servers::{
    Mode, Tokens, closed_port, message, password, settings, source, submission,
};
use hyperbox_conformance::smtp::FakeSmtp;
use hyperbox_conformance::tls::{Tls, localhost};

const DAY1: &str = "01-Nov-2026 10:00:00 +0000";
const DAY2: &str = "02-Nov-2026 10:00:00 +0000";
const DAY3: &str = "03-Nov-2026 10:00:00 +0000";

fn archive(remote_id: String) -> Action {
    Action::Move {
        remote_id,
        add: Vec::new(),
        remove: vec!["INBOX".into()],
    }
}

#[tokio::test]
async fn a_move_without_a_destination_is_rejected_before_any_change() {
    let world = World::new(QRESYNC).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let result = world
        .source()
        .apply(&archive(format!("INBOX/101:{uid}")))
        .await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
    let mut s = world.imap.lock();
    for command in ["UID STORE", "UID EXPUNGE", "UID MOVE", "UID COPY"] {
        assert!(s.logged(command).is_empty(), "{command}: {:?}", s.log);
    }
    assert_eq!(s.uids("INBOX"), [uid]);
}

#[tokio::test]
async fn a_move_out_of_one_of_two_mailboxes_needs_no_destination() {
    let world = World::new(PLAIN).await;
    let uid = {
        let mut s = world.imap.lock();
        let uid = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.copy("INBOX", uid, "Sent");
        uid
    };
    world
        .source()
        .apply(&archive(format!("INBOX/101:{uid}")))
        .await
        .unwrap();
    let mut s = world.imap.lock();
    assert!(s.uids("INBOX").is_empty());
    assert_eq!(s.uids("Sent").len(), 1);
}

#[tokio::test]
async fn large_attachments_do_not_limit_a_header_page() {
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        for (i, day) in [DAY1, DAY2, DAY3].into_iter().enumerate() {
            let uid = s.append(
                "INBOX",
                &message(&format!("{i}@example.com"), &format!("m{i}")),
                day,
                &[],
            );
            s.message("INBOX", uid).size = Some(40 << 20);
        }
    }
    let (calls, _) = sync_all(&world.source(), None, 10).await;
    let subjects: Vec<Vec<String>> = calls
        .iter()
        .map(|c| new_messages(c).into_iter().map(subject).collect())
        .collect();
    assert_eq!(subjects, [vec!["m2", "m1", "m0"]]);
}

#[tokio::test]
async fn a_no_during_sync_is_a_server_error() {
    let world = World::new(PLAIN).await;
    world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    world
        .imap
        .lock()
        .fail_next("UID FETCH", "NO [CANNOT] the index is broken");
    let result = world.source().sync(None, 10).await;
    assert!(matches!(result, Err(Error::Server { .. })), "{result:?}");
}

#[tokio::test]
async fn a_mailbox_that_will_not_open_for_the_fetch_loses_nothing() {
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.append("INBOX", &message("2@example.com", "two"), DAY2, &[]);
        // The scan opens INBOX; the body fetch that follows is refused once.
        s.fail_after("EXAMINE INBOX", 1, "NO cannot open the mailbox now");
    }
    let source = world.source();
    let first = source.sync(None, 10).await.unwrap();
    assert!(new_messages(&first.changes).is_empty());
    assert!(first.more);
    // A second refusal cannot claim another page with the exact same checkpoint:
    // that would cause the engine to retry immediately and hold its header count still.
    world
        .imap
        .lock()
        .fail_after("EXAMINE INBOX", 1, "NO cannot open the mailbox now");
    assert!(matches!(
        source.sync(Some(&first.cursor), 10).await,
        Err(Error::Server { .. })
    ));
    let (calls, _) = sync_all(&source, Some(first.cursor), 10).await;
    assert_eq!(new_messages(&calls.concat()).len(), 2);
}

#[tokio::test]
async fn an_unchanged_mailbox_is_not_fetched_again() {
    let world = World::new(CONDSTORE).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let source = world.source();
    let (_, cursor) = sync_all(&source, None, 10).await;
    let reads = |w: &World| {
        let s = w.imap.lock();
        s.logged("UID FETCH").len() + s.logged("UID SEARCH").len()
    };
    let before = reads(&world);
    let (calls, cursor) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(calls.concat(), []);
    assert_eq!(reads(&world), before, "{:?}", world.imap.lock().log);

    world.imap.lock().set_flags("INBOX", uid, &["\\Seen"]);
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(calls.concat().len(), 1);
}

#[tokio::test]
async fn a_promoted_copy_without_headers_gives_way_to_the_next_copy() {
    let world = World::new(PLAIN).await;
    let uid = {
        let mut s = world.imap.lock();
        let uid = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        s.copy("INBOX", uid, "Archive");
        s.copy("INBOX", uid, "Sent");
        uid
    };
    let source = world.source();
    let (calls, cursor) = sync_all(&source, None, 10).await;
    assert_eq!(
        new_messages(&calls.concat())[0].folders,
        ["INBOX", "Archive", "Sent"]
    );
    {
        let mut s = world.imap.lock();
        s.message("Archive", 1).hide_body = true;
        s.expunge("INBOX", uid);
    }
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    let changes = calls.concat();
    assert!(changes.contains(&Change::Deleted {
        remote_id: format!("INBOX/101:{uid}")
    }));
    let new = new_messages(&changes);
    assert_eq!(new.len(), 1, "{changes:?}");
    assert_eq!(new[0].remote_id, "Sent/103:1");
}

#[tokio::test]
async fn starttls_must_be_offered_and_nothing_may_come_before_tls() {
    let tls = localhost();
    for case in ["not offered", "injected"] {
        let imap = FakeImap::start(Mode::StartTls, &tls, PLAIN).await;
        {
            let mut s = imap.lock();
            s.add_mailbox("INBOX", &[], 1);
            match case {
                "not offered" => s.offer_starttls = false,
                _ => {
                    s.inject_after_starttls =
                        Some("* OK [CAPABILITY IMAP4rev1] injected\r\n".into())
                }
            }
        }
        let settings = settings((imap.address, Mode::StartTls), (closed_port(), Mode::Tls));
        let result = source(settings, password(PASSWORD), &tls).folders().await;
        assert!(
            matches!(result, Err(Error::Rejected(_))),
            "{case}: {result:?}"
        );
        let log = imap.lock().log.clone();
        assert!(
            !log.iter().any(|l| l.starts_with("AUTHENTICATE")),
            "{case}: {log:?}"
        );
    }
}

#[tokio::test]
async fn unsolicited_answers_do_not_change_the_result() {
    let world = World::new(QRESYNC).await;
    let (one, two) = {
        let mut s = world.imap.lock();
        let one = s.append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
        let two = s.append("Archive", &message("2@example.com", "two"), DAY2, &[]);
        s.noise = [
            "* 99 EXISTS",
            "* 1 RECENT",
            "* 3 EXPUNGE",
            "* 1 FETCH (FLAGS (\\Seen \\Deleted))",
            "* VANISHED 999",
            "* OK [ALERT] the server will restart soon",
        ]
        .map(String::from)
        .to_vec();
        (one, two)
    };
    let source = world.source();
    let (calls, cursor) = sync_all(&source, None, 10).await;
    let new = new_messages(&calls.concat())
        .into_iter()
        .map(|m| (m.remote_id.clone(), m.flags))
        .collect::<Vec<_>>();
    assert_eq!(
        new,
        [
            (format!("Archive/102:{two}"), Flags::default()),
            (format!("INBOX/101:{one}"), Flags::default()),
        ]
    );
    let star = Action::SetFlags {
        remote_id: format!("INBOX/101:{one}"),
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    source.apply(&star).await.unwrap();
    let (calls, _) = sync_all(&source, Some(cursor), 10).await;
    assert_eq!(
        calls.concat(),
        [Change::Flags {
            remote_id: format!("INBOX/101:{one}"),
            flags: Flags {
                starred: true,
                ..Flags::default()
            },
        }]
    );
}

#[tokio::test]
async fn bye_in_the_middle_of_a_command_is_offline() {
    let world = World::new(PLAIN).await;
    world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    world
        .imap
        .lock()
        .fail_next("UID FETCH", "* BYE the server is shutting down");
    let source = world.source();
    let result = source.sync(None, 10).await;
    assert!(matches!(result, Err(Error::Offline(_))), "{result:?}");
    let (calls, _) = sync_all(&source, None, 10).await;
    assert_eq!(new_messages(&calls.concat()).len(), 1);
    assert_eq!(world.imap.lock().connections, 2);
}

#[tokio::test]
async fn list_names_with_escapes_literals_and_modified_utf7() {
    for literals in [false, true] {
        let tls = localhost();
        let imap = FakeImap::start(Mode::Tls, &tls, PLAIN).await;
        let uid = {
            let mut s = imap.lock();
            s.list_literals = literals;
            s.add_mailbox("INBOX", &[], 1);
            s.add_mailbox("Say \"hi\"", &[], 2);
            s.add_mailbox("back\\slash", &[], 3);
            s.add_mailbox("Entw&APw-rfe", &[], 4);
            s.append("Say \"hi\"", &message("1@example.com", "one"), DAY1, &[])
        };
        let settings = settings((imap.address, Mode::Tls), (closed_port(), Mode::Tls));
        let source = source(settings, password(PASSWORD), &tls);
        let folders = source.folders().await.unwrap();
        let names: Vec<(&str, &str)> = folders
            .iter()
            .map(|f| (f.remote_id.as_str(), f.name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("INBOX", "Inbox"),
                ("Say \"hi\"", "Say \"hi\""),
                ("back\\slash", "back\\slash"),
                ("Entw&APw-rfe", "Entwürfe"),
            ],
            "literals: {literals}"
        );
        let (calls, _) = sync_all(&source, None, 10).await;
        let new = new_messages(&calls.concat())
            .into_iter()
            .map(|m| (m.remote_id.clone(), m.folders.clone()))
            .collect::<Vec<_>>();
        assert_eq!(
            new,
            [(format!("Say \"hi\"/2:{uid}"), vec!["Say \"hi\"".to_owned()])]
        );
        let read = Action::SetFlags {
            remote_id: format!("Say \"hi\"/2:{uid}"),
            changes: FlagChanges {
                seen: Some(true),
                ..FlagChanges::default()
            },
        };
        source.apply(&read).await.unwrap();
        assert_eq!(imap.lock().flags_of("Say \"hi\"", uid), ["\\Seen"]);
    }
}

#[tokio::test]
async fn message_ids_that_need_escaping_still_join_copies() {
    let world = World::new(PLAIN).await;
    {
        let mut s = world.imap.lock();
        let uid = s.append(
            "INBOX",
            &message("we\"ird\\id@example.com", "odd"),
            DAY1,
            &[],
        );
        s.copy("INBOX", uid, "Archive");
    }
    // One message per call, so the second copy is joined by a search.
    let (calls, _) = sync_all(&world.source(), None, 1).await;
    let changes = calls.concat();
    let new = new_messages(&changes);
    assert_eq!(new.len(), 1, "{changes:?}");
    assert!(changes.contains(&Change::Folders {
        remote_id: "INBOX/101:1".into(),
        folders: vec!["INBOX".into(), "Archive".into()],
    }));
}

#[tokio::test]
async fn bad_to_a_sign_in_is_rejected_and_not_retried() {
    let world = World::new(PLAIN).await;
    {
        let mut imap = world.imap.lock();
        imap.fail_next("AUTHENTICATE", "BAD unknown mechanism");
        imap.fail_next("LOGIN", "BAD unknown command");
    }
    let result = world.source().folders().await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");

    let tokens = Tokens::new(&[TOKEN]);
    world
        .imap
        .lock()
        .fail_next("AUTHENTICATE", "BAD unknown mechanism");
    let result = world
        .source_with(Credentials::OAuth(tokens.clone(), Sasl::XOAuth2))
        .folders()
        .await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
    assert!(tokens.invalidated.lock().unwrap().is_empty());
}

/// An answer past its command's budget leaves the rest of it on the connection. The change is
/// refused at once (a retry gets the same answer), and the connection is not used again.
#[tokio::test]
async fn an_answer_too_large_is_refused_and_its_connection_is_not_used_again() {
    let world = World::new(PLAIN).await;
    let uid = world.imap.lock().append(
        "INBOX",
        &message("a@example.com", "a"),
        "01-Jan-2026 10:00:00 +0000",
        &[],
    );
    let source = world.source();
    source.folders().await.unwrap();
    let huge = format!("NO {}", "x".repeat(2 << 20));
    world.imap.lock().fail_next("SELECT", &huge);
    let star = Action::SetFlags {
        remote_id: format!("INBOX/101:{uid}"),
        changes: FlagChanges {
            starred: Some(true),
            ..FlagChanges::default()
        },
    };
    let result = source.apply(&star).await;
    assert!(
        matches!(&result, Err(Error::Rejected(m)) if m.ends_with("too large")),
        "{result:?}"
    );
    let connections = world.imap.lock().connections;
    source.folders().await.unwrap();
    assert_eq!(world.imap.lock().connections, connections + 1);
    source.apply(&star).await.unwrap();
    assert_eq!(world.imap.lock().flags_of("INBOX", uid), ["\\Flagged"]);
}

/// Send valid continuation lines past the aggregate reply budget, then close. If the
/// client stops counting bytes, it now sees EOF instead of an endless supply of lines.
async fn talker(
    tls: &Tls,
    greeting: &'static [u8],
    prefix: &'static [u8],
    budget: usize,
) -> (SocketAddr, impl Future<Output = ()> + use<>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let acceptor = TlsAcceptor::from(tls.server.clone());
    let serve = async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut io = BufReader::new(acceptor.accept(tcp).await.unwrap());
        io.get_mut().write_all(greeting).await.unwrap();
        io.get_mut().flush().await.unwrap();
        let mut first = String::new();
        assert!(io.read_line(&mut first).await.unwrap() > 0);

        let mut line = prefix.to_vec();
        line.resize(254, b'x');
        line.extend_from_slice(b"\r\n");
        let batch = line.repeat(budget / line.len() + 1);
        // The client may already have rejected the response and closed its socket.
        if io.get_mut().write_all(&batch).await.is_ok() {
            let _ = io.get_mut().shutdown().await;
        }
    };
    (address, serve)
}

#[tokio::test]
async fn a_server_that_never_stops_talking_is_refused() {
    let tls = localhost();
    let deadline = Duration::from_secs(10);
    tokio::time::timeout(deadline, async {
        let (imap, serve) = talker(&tls, b"* OK hi\r\n", b"* OK ", 1024 * 1024).await;
        let config = settings((imap, Mode::Tls), (closed_port(), Mode::Tls));
        let client = source(config, password(PASSWORD), &tls);
        let ((), result) = tokio::join!(serve, client.folders());
        assert!(matches!(&result, Err(Error::Rejected(message)) if message.ends_with("the server sent an answer that is too large")), "IMAP response budget: {result:?}");
    })
    .await
    .expect("IMAP client and fake server exceeded the test deadline");

    tokio::time::timeout(deadline, async {
        let (smtp, serve) = talker(&tls, b"220 hi\r\n", b"250-", 64 * 1024).await;
        let config = settings((closed_port(), Mode::Tls), (smtp, Mode::Tls));
        let client = submission(&config, password(PASSWORD), &tls);
        let raw = b"From: lina@example.com\r\nTo: omar@example.com\r\n\r\nhi\r\n";
        let ((), result) = tokio::join!(serve, client.send(raw, None));
        assert!(matches!(&result, Err(Error::Rejected(message)) if message.ends_with("the server sent an answer that is too large")), "SMTP response budget: {result:?}");
    })
    .await
    .expect("SMTP client and fake server exceeded the test deadline");
}

#[tokio::test]
async fn alpn_names_imap_and_smtp_offers_none() {
    let world = World::new(PLAIN).await;
    world.source().folders().await.unwrap();
    assert_eq!(world.imap.lock().alpn, [Some(b"imap".to_vec())]);

    let smtp = FakeSmtp::start(Mode::StartTls, &world.tls).await;
    let settings = settings((closed_port(), Mode::Tls), (smtp.address, Mode::StartTls));
    let raw = b"From: lina@example.com\r\nTo: omar@example.com\r\n\r\nhi\r\n";
    submission(&settings, password(PASSWORD), &world.tls)
        .send(raw, None)
        .await
        .unwrap();
    assert_eq!(smtp.lock().alpn, [None]);
}

#[tokio::test]
async fn smtp_refuses_a_missing_starttls_injected_bytes_and_8bit_without_8bitmime() {
    let tls = localhost();
    let raw = "From: lina@example.com\r\nTo: omar@example.com\r\n\r\ncafé\r\n";
    for case in ["not offered", "injected", "8-bit"] {
        let smtp = FakeSmtp::start(Mode::StartTls, &tls).await;
        {
            let mut s = smtp.lock();
            match case {
                "not offered" => s.offer_starttls = false,
                "injected" => s.inject_after_starttls = Some("250 injected".into()),
                _ => s.eight_bit = false,
            }
        }
        let settings = settings((closed_port(), Mode::Tls), (smtp.address, Mode::StartTls));
        let result = submission(&settings, password(PASSWORD), &tls)
            .send(raw.as_bytes(), None)
            .await;
        assert!(
            matches!(result, Err(Error::Rejected(_))),
            "{case}: {result:?}"
        );
        let s = smtp.lock();
        assert!(s.delivered.is_empty(), "{case}");
        if case != "8-bit" {
            assert!(
                !s.log.iter().any(|l| l.starts_with("AUTH")),
                "{case}: {:?}",
                s.log
            );
        }
    }
}

#[tokio::test]
async fn smtp_keeps_a_quoted_local_part_in_the_envelope() {
    let tls = localhost();
    let smtp = FakeSmtp::start(Mode::Tls, &tls).await;
    let settings = settings((closed_port(), Mode::Tls), (smtp.address, Mode::Tls));
    let raw = b"From: lina@example.com\r\nTo: \"a b\"@example.com\r\n\r\nhi\r\n";
    submission(&settings, password(PASSWORD), &tls)
        .send(raw, None)
        .await
        .unwrap();
    assert_eq!(smtp.lock().delivered[0].to, ["\"a b\"@example.com"]);
}

/// The worst interrupted move: the copy is made, then the connection is cut before the old
/// copy is removed. No mail is lost, the retry finishes the move, and a sync with the cursor
/// from before the move still sees one Message.
#[tokio::test]
async fn a_move_cut_off_half_way_loses_no_mail() {
    let world = World::new(PLAIN).await;
    let uid = world
        .imap
        .lock()
        .append("INBOX", &message("1@example.com", "one"), DAY1, &[]);
    let source = world.source();
    let (_, before) = sync_all(&source, None, 10).await;
    let to_archive = Action::Move {
        remote_id: format!("INBOX/101:{uid}"),
        add: vec!["Archive".into()],
        remove: vec!["INBOX".into()],
    };
    world.imap.lock().fail_next("UID STORE", "* BYE cut off");
    let result = source.apply(&to_archive).await;
    assert!(matches!(result, Err(Error::Offline(_))), "{result:?}");
    {
        let mut s = world.imap.lock();
        assert_eq!(s.uids("INBOX"), [uid]);
        assert_eq!(s.uids("Archive").len(), 1);
    }

    source.apply(&to_archive).await.unwrap();
    {
        let mut s = world.imap.lock();
        assert!(s.uids("INBOX").is_empty());
        assert!(!s.uids("Archive").is_empty());
    }
    let (calls, _) = sync_all(&source, Some(before), 10).await;
    let changes = calls.concat();
    assert_eq!(new_messages(&changes).len(), 1, "{changes:?}");
    assert!(changes.contains(&Change::Deleted {
        remote_id: format!("INBOX/101:{uid}")
    }));
}
