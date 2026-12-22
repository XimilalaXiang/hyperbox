use hyperbox_core::contract::source::{MailSubmission, SentCopy};
use hyperbox_core::contract::{Blocked, Error};
use hyperbox_imap::{Credentials, Sasl, SmtpSubmission};

use hyperbox_conformance::imap::{PASSWORD, TOKEN};
use hyperbox_conformance::servers::{
    Mode, Tokens, bearer, closed_port, password, settings, submission, token,
};
use hyperbox_conformance::smtp::FakeSmtp;
use hyperbox_conformance::tls::{Tls, localhost};

/// A message as `hyperbox-mime` builds it: the Bcc field is still in the header.
const RAW: &str = "From: Lina <lina@example.com>\r\n\
To: Omar <omar@example.com>\r\n\
Cc: \"Sam, K\" <sam@example.com>, omar@example.com\r\n\
Bcc: hidden@example.com\r\n\
Subject: Plans\r\n\
Message-ID: <plans@example.com>\r\n\
\r\n\
See you there.\r\n\
.hidden line that starts with a dot\r\n";

async fn smtp(mode: Mode) -> (Tls, FakeSmtp) {
    let tls = localhost();
    let smtp = FakeSmtp::start(mode, &tls).await;
    (tls, smtp)
}

fn sender(tls: &Tls, smtp: &FakeSmtp, mode: Mode, credentials: Credentials) -> SmtpSubmission {
    let settings = settings((closed_port(), Mode::Tls), (smtp.address, mode));
    submission(&settings, credentials, tls)
}

#[tokio::test]
async fn send_removes_bcc_before_data_and_keeps_every_recipient() {
    let (tls, smtp) = smtp(Mode::StartTls).await;
    let source = sender(&tls, &smtp, Mode::StartTls, password(PASSWORD));
    let sent = source.send(RAW.as_bytes(), None).await.unwrap();
    assert_eq!(sent, SentCopy::AppendNeeded);

    let server = smtp.lock();
    assert_eq!(server.delivered.len(), 1);
    let delivery = &server.delivered[0];
    assert_eq!(delivery.from, "lina@example.com");
    assert_eq!(
        delivery.to,
        ["omar@example.com", "sam@example.com", "hidden@example.com"]
    );
    let data = String::from_utf8(delivery.data.clone()).unwrap();
    assert!(!data.contains("Bcc"), "{data}");
    assert!(!data.contains("hidden@example.com"), "{data}");
    assert_eq!(data, RAW.replace("Bcc: hidden@example.com\r\n", ""));
    assert!(delivery.mail_command.contains("SIZE="));
    let starttls = server.log.iter().position(|l| l == "STARTTLS").unwrap();
    let auth = server
        .log
        .iter()
        .position(|l| l.starts_with("AUTH"))
        .unwrap();
    assert!(starttls < auth);
}

/// Mail from an alias: the From header stays, the envelope is the account's address.
#[tokio::test]
async fn the_envelope_sender_is_the_accounts_address_for_an_alias() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let source = sender(&tls, &smtp, Mode::Tls, password(PASSWORD))
        .with_envelope_sender("account@example.com");
    source.send(RAW.as_bytes(), None).await.unwrap();

    let server = smtp.lock();
    let delivery = &server.delivered[0];
    assert_eq!(delivery.from, "account@example.com");
    let data = String::from_utf8(delivery.data.clone()).unwrap();
    assert!(
        data.starts_with("From: Lina <lina@example.com>\r\n"),
        "{data}"
    );
}

#[tokio::test]
async fn bcc_only_mail_has_an_envelope_recipient_and_no_visible_address() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let source = sender(&tls, &smtp, Mode::Tls, token(TOKEN));
    let raw =
        b"From: lina@example.com\r\nBcc: hidden@example.com\r\nSubject: Plans\r\n\r\nHello.\r\n";
    source.send(raw, None).await.unwrap();

    let server = smtp.lock();
    assert_eq!(server.delivered.len(), 1);
    assert_eq!(server.delivered[0].to, ["hidden@example.com"]);
    assert_eq!(
        server.delivered[0].data,
        b"From: lina@example.com\r\nSubject: Plans\r\n\r\nHello.\r\n"
    );
}

/// RFC 5321 251: "user not local; will forward" accepts the recipient.
#[tokio::test]
async fn a_recipient_the_server_forwards_is_accepted() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    smtp.lock().forward = Some("sam@example.com".into());
    let source = sender(&tls, &smtp, Mode::Tls, password(PASSWORD));
    source.send(RAW.as_bytes(), None).await.unwrap();

    let server = smtp.lock();
    assert_eq!(server.delivered.len(), 1);
    assert_eq!(
        server.delivered[0].to,
        ["omar@example.com", "sam@example.com", "hidden@example.com"]
    );
}

#[tokio::test]
async fn send_over_implicit_tls_with_xoauth2() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let source = sender(&tls, &smtp, Mode::Tls, token(TOKEN));
    source.send(RAW.as_bytes(), Some("thread")).await.unwrap();
    assert_eq!(smtp.lock().delivered.len(), 1);
}

/// The fake answers 501 (`Rejected`) unless the client ends the failure challenge with `%x01`,
/// so the `Auth` here also proves the abort.
#[tokio::test]
async fn send_with_oauthbearer_and_read_its_failure_challenge() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    smtp.lock().mechanisms = "PLAIN LOGIN XOAUTH2 OAUTHBEARER".into();
    let source = sender(&tls, &smtp, Mode::Tls, bearer(TOKEN));
    source.send(RAW.as_bytes(), None).await.unwrap();
    assert_eq!(smtp.lock().delivered.len(), 1);

    let source = sender(&tls, &smtp, Mode::Tls, bearer("expired"));
    let result = source.send(RAW.as_bytes(), None).await;
    let Err(Error::Auth(message)) = result else {
        panic!("{result:?}");
    };
    assert!(
        message.contains("invalid_token; the server signs in at auth.example.com"),
        "{message}"
    );
    assert!(!message.contains("https://"), "{message}");
    assert_eq!(smtp.lock().delivered.len(), 1);
}

#[tokio::test]
async fn send_invalidates_a_refused_token_and_tries_once_more() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let tokens = Tokens::new(&["stale", TOKEN]);
    let source = sender(
        &tls,
        &smtp,
        Mode::Tls,
        Credentials::OAuth(tokens.clone(), Sasl::XOAuth2),
    );
    source.send(RAW.as_bytes(), None).await.unwrap();
    assert_eq!(*tokens.invalidated.lock().unwrap(), ["stale"]);
    assert_eq!(smtp.lock().delivered.len(), 1);

    let tokens = Tokens::new(&["stale", "revoked", TOKEN]);
    let source = sender(
        &tls,
        &smtp,
        Mode::Tls,
        Credentials::OAuth(tokens.clone(), Sasl::XOAuth2),
    );
    let result = source.send(RAW.as_bytes(), None).await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    assert_eq!(*tokens.asked.lock().unwrap(), 2);
    assert_eq!(smtp.lock().delivered.len(), 1);
}

#[tokio::test]
async fn send_uses_auth_login_when_plain_is_missing() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    smtp.lock().mechanisms = "LOGIN".into();
    let source = sender(&tls, &smtp, Mode::Tls, password(PASSWORD));
    source.send(RAW.as_bytes(), None).await.unwrap();
    assert!(smtp.lock().log.iter().any(|l| l == "AUTH LOGIN"));
}

#[tokio::test]
async fn send_tries_auth_login_after_a_refused_plain() {
    for (refusal, tried) in [
        ("535 5.7.8 no", true),
        ("504 5.5.4 mechanism not supported", true),
        ("454 4.7.0 try later", false),
    ] {
        let (tls, smtp) = smtp(Mode::Tls).await;
        {
            let mut smtp = smtp.lock();
            smtp.mechanisms = "LOGIN PLAIN".into();
            smtp.plain_reply = Some(refusal.into());
        }
        let good = sender(&tls, &smtp, Mode::Tls, password(PASSWORD));
        let result = good.send(RAW.as_bytes(), None).await;
        assert_eq!(result.is_ok(), tried, "{refusal}: {result:?}");
        assert_eq!(smtp.lock().delivered.len(), usize::from(tried));

        let wrong = sender(&tls, &smtp, Mode::Tls, password("wrong"));
        let result = wrong.send(RAW.as_bytes(), None).await;
        assert_eq!(
            matches!(result, Err(Error::Auth(_))),
            tried,
            "{refusal}: {result:?}"
        );
    }
}

#[tokio::test]
async fn send_errors_say_what_the_app_does() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let wrong = sender(&tls, &smtp, Mode::Tls, password("wrong"));
    let result = wrong.send(RAW.as_bytes(), None).await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");
    let expired = sender(&tls, &smtp, Mode::Tls, token("expired"));
    let result = expired.send(RAW.as_bytes(), None).await;
    assert!(matches!(result, Err(Error::Auth(_))), "{result:?}");

    let good = sender(&tls, &smtp, Mode::Tls, password(PASSWORD));
    smtp.lock().refuse = Some("sam@example.com".into());
    let result = good.send(RAW.as_bytes(), None).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");

    smtp.lock().greeting = Some("421 4.3.2 busy, try later".into());
    let result = good.send(RAW.as_bytes(), None).await;
    assert!(matches!(result, Err(Error::Server { .. })), "{result:?}");
    assert!(smtp.lock().delivered.is_empty());

    let nowhere = settings((closed_port(), Mode::Tls), (closed_port(), Mode::Tls));
    let result = submission(&nowhere, password(PASSWORD), &tls)
        .send(RAW.as_bytes(), None)
        .await;
    assert!(matches!(result, Err(Error::Offline(_))), "{result:?}");

    let result = good.send(b"Subject: no one\r\n\r\nbody", None).await;
    assert!(matches!(result, Err(Error::Rejected(_))), "{result:?}");
}

/// Microsoft's answer when the tenant turned SMTP AUTH off. It comes before MAIL FROM, so the
/// message cannot have gone out, and a new token cannot fix it: no second sign-in.
const SMTP_AUTH_OFF: &str = "535 5.7.139 Authentication unsuccessful, SmtpClientAuthentication \
is disabled for the Tenant. Visit https://aka.ms/smtp_auth_disabled for more information.";

#[tokio::test]
async fn smtp_auth_off_is_blocked_before_any_message_and_never_signs_in_twice() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    smtp.lock().sign_in_reply = Some(SMTP_AUTH_OFF.into());
    let tokens = Tokens::new(&[TOKEN]);
    let source = sender(
        &tls,
        &smtp,
        Mode::Tls,
        Credentials::OAuth(tokens.clone(), Sasl::XOAuth2),
    );
    let result = source.send(RAW.as_bytes(), None).await;
    assert_eq!(
        result,
        Err(Error::Blocked {
            reason: Blocked::SmtpAuthOff,
            help: None
        })
    );
    assert_eq!(*tokens.asked.lock().unwrap(), 1);
    assert!(tokens.invalidated.lock().unwrap().is_empty());
    {
        let server = smtp.lock();
        assert!(server.delivered.is_empty());
        assert!(!server.log.iter().any(|l| l.starts_with("MAIL FROM")));
    }

    // Another 535, and a 5.7.139 for wrong credentials, is still a refused sign-in.
    for reply in [
        "535 5.7.3 Authentication unsuccessful",
        "535 5.7.139 Authentication unsuccessful, the user credentials were incorrect.",
    ] {
        smtp.lock().sign_in_reply = Some(reply.into());
        let result = source.send(RAW.as_bytes(), None).await;
        assert!(matches!(result, Err(Error::Auth(_))), "{reply}: {result:?}");
    }
}

#[tokio::test]
async fn missing_final_acknowledgment_requires_manual_review() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let source = sender(&tls, &smtp, Mode::Tls, password(PASSWORD));
    smtp.lock().refuse_data = Some("451 try later".into());
    assert!(matches!(
        source.send(RAW.as_bytes(), None).await,
        Err(Error::Server { .. })
    ));
    assert!(smtp.lock().delivered.is_empty());
    smtp.lock().refuse_data = None;
    smtp.lock().drop_after_delivery = true;
    assert_eq!(
        source.send(RAW.as_bytes(), None).await,
        Err(Error::SendUnconfirmed)
    );
    assert_eq!(smtp.lock().delivered.len(), 1);
}

/// A server that keeps its own Sent copy (Gmail's SMTP: `sent_copy` is false in setup) says so
/// with the submission, so the engine appends none (contract v14a).
#[tokio::test]
async fn a_server_that_keeps_the_sent_copy_says_so() {
    let (tls, smtp) = smtp(Mode::Tls).await;
    let mut settings = settings((closed_port(), Mode::Tls), (smtp.address, Mode::Tls));
    settings.sent_copy = false;
    let sent = submission(&settings, password(PASSWORD), &tls)
        .send(RAW.as_bytes(), None)
        .await
        .unwrap();
    assert_eq!(sent, SentCopy::ServerKept(None));
    assert_eq!(smtp.lock().delivered.len(), 1);
}
