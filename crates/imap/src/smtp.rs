//! SMTP submission (RFC 6409): implicit TLS (465) or STARTTLS (587), AUTH PLAIN, LOGIN or
//! XOAUTH2, then one message. The envelope comes from the message's own header: the sender
//! from `Sender` or `From` (or the account's address, [`SmtpSubmission::with_envelope_sender`]),
//! the recipients from `To`, `Cc` and `Bcc`. The `Bcc` fields are removed before DATA.
//!
//! Errors: no connection is [`Error::Offline`]; a 4xx reply is [`Error::Server`]; a refused
//! sign-in (530, 534, 535) is [`Error::Auth`], except Microsoft's `535 5.7.139` that says
//! SMTP client authentication is disabled, which is [`Blocked::SmtpAuthOff`]; any other 5xx
//! reply is
//! [`Error::Rejected`].
//! A lost final DATA acknowledgment is [`Error::SendUnconfirmed`].

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use hyperbox_core::contract::source::{MailSubmission, SentCopy};
use hyperbox_core::contract::{Blocked, BoxFuture, Error, Result};
use rustls::ClientConfig;

use crate::net::{self, Conn};
use crate::pin::{self, CertPin, is_loopback};
use crate::settings::{Credentials, ImapSettings, Secret, Security, Server, bearer_failure, plain};
use hyperbox_mime::headers;

/// The SMTP server of an Account as its [`MailSubmission`] (contract v14a).
pub struct SmtpSubmission {
    server: Server,
    user: String,
    credentials: Credentials,
    tls: Arc<ClientConfig>,
    /// The server keeps its own Sent copy (`ImapSettings::sent_copy` is false).
    saves_sent: bool,
    /// The envelope sender, whatever the From header says.
    envelope: Option<String>,
}

impl SmtpSubmission {
    /// Trusts the Mozilla root certificates (`webpki-roots`).
    pub fn new(settings: &ImapSettings, credentials: Credentials) -> Self {
        Self::with_tls(settings, credentials, net::default_tls())
    }

    /// Uses the caller's TLS setup, as [`ImapSource::with_tls`](crate::ImapSource::with_tls).
    pub fn with_tls(
        settings: &ImapSettings,
        credentials: Credentials,
        tls: Arc<ClientConfig>,
    ) -> Self {
        Self {
            server: settings.smtp.clone(),
            user: settings.user.clone(),
            credentials,
            tls,
            saves_sent: !settings.sent_copy,
            envelope: None,
        }
    }

    /// Sends every message with `address` as the envelope sender (MAIL FROM): the account's own
    /// address, also for mail from one of its aliases. Providers accept an alias in From when
    /// the envelope is the signed-in address, and bounces come back to the account.
    pub fn with_envelope_sender(mut self, address: &str) -> Self {
        self.envelope = Some(address.trim().to_owned());
        self
    }

    /// Trusts only `pin`'s certificate when the SMTP server is a loopback IP literal, as
    /// [`ImapSource::with_pin`](crate::ImapSource::with_pin).
    pub fn with_pin(mut self, pin: Arc<CertPin>) -> Self {
        if is_loopback(&self.server.host) {
            self.tls = pin::pinned_tls(pin);
        }
        self
    }

    async fn submit(&self, raw: &[u8]) -> Result<SentCopy> {
        // A refused sign-in happens before MAIL FROM, so a second attempt cannot send twice.
        self.credentials
            .sign_in(|secret| {
                let envelope = self.envelope.as_deref();
                send(
                    &self.server,
                    &self.user,
                    secret,
                    self.tls.clone(),
                    raw,
                    envelope,
                )
            })
            .await?;
        Ok(if self.saves_sent {
            SentCopy::ServerKept(None)
        } else {
            SentCopy::AppendNeeded
        })
    }
}

impl MailSubmission for SmtpSubmission {
    /// SMTP has no provider threads, so `thread` is not used.
    fn send<'a>(
        &'a self,
        raw: &'a [u8],
        _thread: Option<&'a str>,
    ) -> BoxFuture<'a, Result<SentCopy>> {
        Box::pin(self.submit(raw))
    }
}

async fn send(
    server: &Server,
    user: &str,
    secret: Secret,
    tls: Arc<ClientConfig>,
    raw: &[u8],
    envelope: Option<&str>,
) -> Result<()> {
    let (from_header, recipients) = headers::envelope(raw);
    let sender = envelope
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .or(from_header)
        .ok_or_else(|| Error::Rejected("the message has no From address".into()))?;
    if recipients.is_empty() {
        return Err(Error::Rejected("the message has no recipients".into()));
    }
    let data = data(&headers::without_bcc(raw))?;

    let mut client = Client::connect(server, tls).await?;
    client.authenticate(server, user, secret).await?;
    let mut mail_from = format!("MAIL FROM:<{sender}>");
    if client.extension("SIZE") {
        mail_from += &format!(" SIZE={}", data.len());
    }
    if !raw.is_ascii() {
        if !client.extension("8BITMIME") {
            return Err(Error::Rejected(
                "the message has 8-bit text and the server has no 8BITMIME".into(),
            ));
        }
        mail_from += " BODY=8BITMIME";
    }
    let unicode = !sender.is_ascii() || recipients.iter().any(|r| !r.is_ascii());
    if unicode {
        if !client.extension("SMTPUTF8") {
            return Err(Error::Rejected(
                "the server cannot send to addresses with non-ASCII characters".into(),
            ));
        }
        mail_from += " SMTPUTF8";
    }
    client.command(&mail_from, 250).await?;
    for recipient in &recipients {
        client.send(&format!("RCPT TO:<{recipient}>")).await?;
        // 251 (RFC 5321 §3.4): the server takes the address and forwards it.
        let reply = client.reply().await?;
        if !matches!(reply.code, 250 | 251) {
            return Err(failure("RCPT", &reply));
        }
    }
    client.command("DATA", 354).await?;
    // Until the final dot the server cannot have accepted the message. Once submission of
    // that dot starts, only an explicit refusal makes an automatic retry safe.
    let (body, terminator) = data.split_at(data.len() - b".\r\n".len());
    client.conn.write(body).await?;
    client
        .conn
        .write(terminator)
        .await
        .map_err(|_| Error::SendUnconfirmed)?;
    let reply = client.reply().await.map_err(|_| Error::SendUnconfirmed)?;
    match reply.code {
        250 => {}
        400..=599 => return Err(failure("message", &reply)),
        _ => return Err(Error::SendUnconfirmed),
    }
    // The message is accepted; a failed goodbye does not change that.
    let _ = client.command("QUIT", 221).await;
    Ok(())
}

/// Signs in and leaves, sending nothing: the connection test before an Account is saved.
pub(crate) async fn sign_in(
    server: &Server,
    user: &str,
    secret: Secret,
    tls: Arc<ClientConfig>,
) -> Result<()> {
    let mut client = Client::connect(server, tls).await?;
    client.authenticate(server, user, secret).await?;
    let _ = client.command("QUIT", 221).await;
    Ok(())
}

/// The longest line SMTP allows, without CRLF (RFC 5321 4.5.3.1.6).
const MAX_LINE: usize = 998;
/// The most bytes the client reads for one reply.
const REPLY_BUDGET: usize = 64 * 1024;

/// The message as DATA: every line end (CRLF, a bare LF or a bare CR) as CRLF, so no bare CR
/// or LF can end the data early on a lenient server (SMTP smuggling); a dot doubled at a line
/// start; the final `.`. A line longer than 998 octets is `Rejected`.
fn data(raw: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 64 + 5);
    let mut rest = raw;
    while !rest.is_empty() {
        let end = rest
            .iter()
            .position(|&b| b == b'\r' || b == b'\n')
            .unwrap_or(rest.len());
        let line = &rest[..end];
        if line.len() > MAX_LINE {
            return Err(Error::Rejected(format!(
                "the message has a line longer than {MAX_LINE} octets"
            )));
        }
        if line.first() == Some(&b'.') {
            out.push(b'.');
        }
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
        let ending = match &rest[end..] {
            [b'\r', b'\n', ..] => 2,
            [] => 0,
            _ => 1,
        };
        rest = &rest[end + ending..];
    }
    out.extend_from_slice(b".\r\n");
    Ok(out)
}

struct Client {
    conn: Conn,
    extensions: Vec<String>,
}

/// One SMTP reply: the code and the text of all its lines.
struct Reply {
    code: u16,
    text: String,
}

impl Client {
    async fn connect(server: &Server, tls: Arc<ClientConfig>) -> Result<Self> {
        let mut client = Self {
            // No ALPN: some TLS proxies (Hetzner's mail.your-server.de) answer an `smtp` offer
            // with a broken extension, and the handshake fails. A retry without it would not
            // help against cross-protocol attacks either, as an attacker could force the retry.
            conn: Conn::open(server, tls, None).await?,
            extensions: Vec::new(),
        };
        client.expect(220, "greeting").await?;
        client.ehlo().await?;
        if server.security == Security::StartTls {
            if !client.extension("STARTTLS") {
                return Err(Error::Rejected(format!(
                    "{}: the server does not offer STARTTLS",
                    server.host
                )));
            }
            client.command("STARTTLS", 220).await?;
            client = Self {
                conn: client.conn.start_tls().await?,
                extensions: Vec::new(),
            };
            client.ehlo().await?;
        }
        Ok(client)
    }

    async fn ehlo(&mut self) -> Result<()> {
        let ehlo = format!("EHLO {}", self.conn.local_literal());
        let reply = self.command(&ehlo, 250).await?;
        self.extensions = reply.text.lines().skip(1).map(str::to_owned).collect();
        Ok(())
    }

    /// An EHLO keyword, such as `STARTTLS` or `AUTH` (its parameters are not compared).
    fn extension(&self, keyword: &str) -> bool {
        self.extensions.iter().any(|e| {
            e.split_whitespace()
                .next()
                .is_some_and(|k| k.eq_ignore_ascii_case(keyword))
        })
    }

    fn auth_mechanism(&self, mechanism: &str) -> bool {
        self.extensions.iter().any(|e| {
            let mut words = e.split_whitespace();
            words.next().is_some_and(|k| k.eq_ignore_ascii_case("AUTH"))
                && words.any(|m| m.eq_ignore_ascii_case(mechanism))
        })
    }

    async fn authenticate(&mut self, server: &Server, user: &str, secret: Secret) -> Result<()> {
        let mut refusal = None;
        let step = match secret {
            Secret::Token(token, sasl) => {
                let (mechanism, response) = sasl.initial_response(user, server, &token);
                let response = BASE64.encode(response);
                self.send(&format!("AUTH {mechanism} {response}")).await?;
                let reply = self.reply().await?;
                if reply.code == 334 {
                    // The failure details come as a challenge; the mechanism's abort ends it.
                    refusal = bearer_failure(&reply.text);
                    self.send(sasl.abort()).await?;
                    self.reply().await?
                } else {
                    reply
                }
            }
            Secret::Password(password)
                if self.auth_mechanism("PLAIN") || !self.auth_mechanism("LOGIN") =>
            {
                let response = BASE64.encode(plain(user, &password));
                self.send(&format!("AUTH PLAIN {response}")).await?;
                let refused = self.reply().await?;
                // As for IMAP: a server can refuse PLAIN and take the same password with
                // LOGIN. When LOGIN fails too, the reply that names the password (535) stands.
                if (500..600).contains(&refused.code)
                    && !smtp_auth_off(&refused.text)
                    && self.auth_mechanism("LOGIN")
                {
                    match self.login(user, &password).await {
                        Ok(reply)
                            if reply.code == 235 || (reply.code == 535 && refused.code != 535) =>
                        {
                            reply
                        }
                        _ => refused,
                    }
                } else {
                    refused
                }
            }
            Secret::Password(password) => self.login(user, &password).await?,
        };
        match step.code {
            235 => Ok(()),
            535 if smtp_auth_off(&step.text) => Err(Error::Blocked {
                reason: Blocked::SmtpAuthOff,
                help: None,
            }),
            530 | 534 | 535 => Err(Error::Auth(match refusal {
                Some(refusal) => format!("SMTP AUTH: {} {} ({refusal})", step.code, step.text),
                None => format!("SMTP AUTH: {} {}", step.code, step.text),
            })),
            _ => Err(failure("AUTH", &step)),
        }
    }

    async fn login(&mut self, user: &str, password: &str) -> Result<Reply> {
        self.send("AUTH LOGIN").await?;
        let mut reply = self.reply().await?;
        for answer in [user, password] {
            if reply.code != 334 {
                break;
            }
            self.send(&BASE64.encode(answer)).await?;
            reply = self.reply().await?;
        }
        Ok(reply)
    }

    /// Sends a command and expects the reply code. The command text is in errors, so it must
    /// not hold a secret.
    async fn command(&mut self, line: &str, expected: u16) -> Result<Reply> {
        self.send(line).await?;
        let name = line.split([' ', ':']).next().unwrap_or(line).to_owned();
        self.expect(expected, &name).await
    }

    async fn expect(&mut self, expected: u16, what: &str) -> Result<Reply> {
        let reply = self.reply().await?;
        if reply.code == expected {
            Ok(reply)
        } else {
            Err(failure(what, &reply))
        }
    }

    async fn send(&mut self, line: &str) -> Result<()> {
        self.conn.write(format!("{line}\r\n").as_bytes()).await
    }

    /// Reads a reply: lines `250-…` until `250 …`.
    async fn reply(&mut self) -> Result<Reply> {
        self.conn.set_budget(REPLY_BUDGET);
        let mut lines = Vec::new();
        loop {
            let mut buf = Vec::new();
            self.conn.read_line(&mut buf).await?;
            let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
            let code = line
                .get(..3)
                .and_then(|c| c.parse::<u16>().ok())
                .ok_or_else(|| Error::Server {
                    message: format!("unexpected answer from the SMTP server: {line}"),
                    retry_after: None,
                })?;
            let last = line.as_bytes().get(3) != Some(&b'-');
            lines.push(line.get(4..).unwrap_or_default().to_owned());
            if last {
                return Ok(Reply {
                    code,
                    text: lines.join("\n"),
                });
            }
        }
    }
}

/// Microsoft 365 with SMTP AUTH off for the tenant or the mailbox; no new token or password
/// can change it (docs/adr/0016 D4). Microsoft also sends `5.7.139` for wrong credentials and
/// for security defaults or Conditional Access; those stay a refused sign-in, so only the text
/// tells them apart.
fn smtp_auth_off(text: &str) -> bool {
    text.split_whitespace().next() == Some("5.7.139")
        && text
            .to_ascii_lowercase()
            .contains("smtpclientauthentication is disabled")
}

fn failure(what: &str, reply: &Reply) -> Error {
    let message = format!("SMTP {what}: {} {}", reply.code, reply.text);
    match reply.code {
        400..=499 => Error::Server {
            message,
            retry_after: None,
        },
        _ => Error::Rejected(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_disabled_smtp_client_authentication_is_smtp_auth_off() {
        assert!(smtp_auth_off(
            "5.7.139 Authentication unsuccessful, SmtpClientAuthentication is disabled for the \
             Tenant. Visit https://aka.ms/smtp_auth_disabled for more information."
        ));
        assert!(smtp_auth_off(
            "5.7.139 Authentication unsuccessful, SMTPCLIENTAUTHENTICATION IS DISABLED for the Mailbox."
        ));
        assert!(!smtp_auth_off(
            "5.7.139 Authentication unsuccessful, the user credentials were incorrect."
        ));
        assert!(!smtp_auth_off(
            "5.7.139 Authentication unsuccessful, the request did not meet the criteria to be \
             authenticated successfully."
        ));
        assert!(!smtp_auth_off(
            "5.7.3 Authentication unsuccessful, SmtpClientAuthentication is disabled"
        ));
    }

    #[test]
    fn stuffs_dots_and_ends_data() {
        assert_eq!(
            data(b"a\r\n.b\r\n..c").unwrap(),
            b"a\r\n..b\r\n...c\r\n.\r\n"
        );
        assert_eq!(data(b".x\nend\n").unwrap(), b"..x\r\nend\r\n.\r\n");
        assert_eq!(data(b"").unwrap(), b".\r\n");
    }

    #[test]
    fn makes_every_bare_cr_and_lf_a_line_end() {
        // "\r.\r" would end the data on a server that takes a bare CR as a line end.
        let smuggled = b"text\r.\rMAIL FROM:<x@example.com>\n\r\n";
        assert_eq!(
            data(smuggled).unwrap(),
            b"text\r\n..\r\nMAIL FROM:<x@example.com>\r\n\r\n.\r\n"
        );
    }

    #[test]
    fn refuses_lines_over_998_octets() {
        let long = vec![b'a'; MAX_LINE + 1];
        assert!(matches!(data(&long), Err(Error::Rejected(_))));
        assert!(data(&long[1..]).is_ok());
    }
}
