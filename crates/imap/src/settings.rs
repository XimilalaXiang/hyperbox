//! The IMAP and SMTP servers of an Account: setup checks them, and the source connects to
//! them. Never secrets.

use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;

use hyperbox_core::contract::model::{
    self, Account, CredentialRef, Endpoint, MailBackend, ServiceConfig, Smtp, SubmitBackend,
};
pub use hyperbox_core::contract::source::PasswordSource;
use hyperbox_core::contract::source::TokenSource;
use hyperbox_core::contract::{Error, Result};
use serde::{Deserialize, Serialize};

/// Where to read and send mail for one IMAP Account. Setup gives it to the UI as this JSON;
/// a saved Account keeps it in its typed services ([`ImapSettings::services`]), never in
/// `Account::settings`.
///
/// ```json
/// {"imap": {"host": "imap.example.com", "port": 993, "security": "tls"},
///  "smtp": {"host": "smtp.example.com", "port": 587, "security": "starttls"},
///  "user": "lina@example.com", "sent_copy": true}
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImapSettings {
    pub imap: Server,
    pub smtp: Server,
    /// The login name on both servers.
    pub user: String,
    /// The engine saves a copy of each sent Message in Sent (IMAP APPEND). False when the SMTP
    /// server saves its own copy (Gmail), else every sent Message shows twice. An Account keeps
    /// it as `Smtp::saves_sent` (the opposite value) in its submit service.
    #[serde(default = "yes")]
    pub sent_copy: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
}

/// How the connection is encrypted. There is no plain-text option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    /// TLS from the first byte (IMAP 993, SMTP 465).
    Tls,
    /// A plain connection that the client upgrades with STARTTLS before it logs in (SMTP 587).
    StartTls,
}

impl ImapSettings {
    /// The servers of an IMAP Account and its `sent_copy`, from its typed services. Fails with
    /// [`Error::Invalid`] for an Account that does not use IMAP and SMTP, or one without a
    /// server (an Account saved without valid settings): it never connects.
    pub fn from_account(account: &Account) -> Result<Self> {
        let (MailBackend::Imap(imap), SubmitBackend::Smtp(smtp)) =
            (&account.mail.backend, &account.submit.backend)
        else {
            return Err(Error::Invalid(
                "This account does not use IMAP and SMTP.".into(),
            ));
        };
        let server = |endpoint: &Endpoint| {
            if endpoint.host.is_empty() || endpoint.port == 0 {
                return Err(Error::Invalid(
                    "This account has no server settings. Remove it and add it again.".into(),
                ));
            }
            Ok(Server {
                host: endpoint.host.clone(),
                port: endpoint.port,
                security: match endpoint.security {
                    model::Security::Tls => Security::Tls,
                    model::Security::StartTls => Security::StartTls,
                },
            })
        };
        Ok(ImapSettings {
            imap: server(imap)?,
            smtp: server(&smtp.endpoint)?,
            user: imap.user.clone(),
            sent_copy: !smtp.saves_sent,
        })
    }

    /// The typed IMAP and SMTP services of these settings, both opened by `credential`.
    pub fn services(
        &self,
        credential: CredentialRef,
    ) -> (ServiceConfig<MailBackend>, ServiceConfig<SubmitBackend>) {
        let endpoint = |server: &Server| Endpoint {
            host: server.host.clone(),
            port: server.port,
            security: match server.security {
                Security::Tls => model::Security::Tls,
                Security::StartTls => model::Security::StartTls,
            },
            user: self.user.clone(),
        };
        (
            ServiceConfig::new(MailBackend::Imap(endpoint(&self.imap)), credential.clone()),
            ServiceConfig::new(
                SubmitBackend::Smtp(Smtp {
                    endpoint: endpoint(&self.smtp),
                    saves_sent: !self.sent_copy,
                }),
                credential,
            ),
        )
    }
}

/// How the source signs in, to IMAP and to SMTP.
#[derive(Clone)]
pub enum Credentials {
    /// `AUTHENTICATE PLAIN` (then LOGIN, when refused or missing) with the settings' user and this password.
    Password(Arc<dyn PasswordSource>),
    /// SASL with the settings' user and a fresh access token.
    OAuth(Arc<dyn TokenSource>, Sasl),
}

/// The SASL mechanism for an OAuth access token. The issuer's profile names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sasl {
    /// Google's and Microsoft's mechanism.
    XOAuth2,
    /// RFC 7628, for issuers of the open public client profile (Fastmail).
    OAuthBearer,
}

/// The secret for one sign-in.
pub(crate) enum Secret {
    Password(String),
    Token(String, Sasl),
}

impl Credentials {
    /// Runs a sign-in `attempt` with a fresh secret. When the server refuses an OAuth token, the
    /// token is invalidated and the attempt runs once more with a new one; a second refusal
    /// stays [`Error::Auth`].
    pub(crate) async fn sign_in<T, F, Fut>(&self, mut attempt: F) -> Result<T>
    where
        F: FnMut(Secret) -> Fut,
        Fut: Future<Output = Result<T>>,
    {
        match self {
            Credentials::Password(p) => attempt(Secret::Password(p.password().await?)).await,
            Credentials::OAuth(source, sasl) => {
                let token = source.access_token().await?;
                match attempt(Secret::Token(token.clone(), *sasl)).await {
                    Err(Error::Auth(_)) => {
                        source.invalidate(&token);
                        attempt(Secret::Token(source.access_token().await?, *sasl)).await
                    }
                    other => other,
                }
            }
        }
    }
}

/// The SASL XOAUTH2 initial response, before base64.
fn xoauth2(user: &str, token: &str) -> String {
    format!("user={user}\x01auth=Bearer {token}\x01\x01")
}

impl Sasl {
    /// The mechanism name and the initial response, before base64. `server` is where the
    /// token goes (OAUTHBEARER names it).
    pub(crate) fn initial_response(
        self,
        user: &str,
        server: &Server,
        token: &str,
    ) -> (&'static str, String) {
        match self {
            Sasl::XOAuth2 => ("XOAUTH2", xoauth2(user, token)),
            Sasl::OAuthBearer => ("OAUTHBEARER", oauthbearer(user, server, token)),
        }
    }

    /// The client's answer to a failure challenge, already in base64: XOAUTH2 takes an empty
    /// line, OAUTHBEARER a `%x01` (RFC 7628 3.2.3).
    pub(crate) fn abort(self) -> &'static str {
        match self {
            Sasl::XOAuth2 => "",
            Sasl::OAuthBearer => "AQ==",
        }
    }
}

/// The SASL OAUTHBEARER initial response (RFC 7628 3.1), before base64. The GS2 `a=` name
/// escapes `,` and `=` (RFC 5801 4).
fn oauthbearer(user: &str, server: &Server, token: &str) -> String {
    let name = user.replace('=', "=3D").replace(',', "=2C");
    format!(
        "n,a={name},\x01host={}\x01port={}\x01auth=Bearer {token}\x01\x01",
        server.host, server.port
    )
}

/// What a server says in a failure challenge (RFC 7628 3.2.2), as text for the error: the
/// `status`, and the host of the `openid-configuration` that names where to sign in. The URL
/// itself stays out of error text. `None` when the challenge is not that JSON (XOAUTH2 at
/// Microsoft, a server's own text).
pub(crate) fn bearer_failure(challenge: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Failure {
        status: String,
        #[serde(rename = "openid-configuration")]
        openid_configuration: Option<String>,
    }
    let json = BASE64.decode(challenge.trim()).ok()?;
    let failure: Failure = serde_json::from_slice(&json).ok()?;
    let status: String = failure
        .status
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(40)
        .collect();
    let host = failure
        .openid_configuration
        .as_deref()
        .and_then(|url| url.strip_prefix("https://"))
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .filter(|host| {
            !host.is_empty()
                && host.len() <= 253
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        });
    Some(match host {
        Some(host) => format!("{status}; the server signs in at {host}"),
        None => status,
    })
}

/// The SASL PLAIN initial response, before base64.
pub(crate) fn plain(user: &str, password: &str) -> String {
    format!("\0{user}\0{password}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyperbox_core::contract::model::{AccountId, MailSemantics, ProfileId};

    fn settings(sent_copy: bool) -> ImapSettings {
        ImapSettings {
            imap: Server {
                host: "imap.example.com".into(),
                port: 993,
                security: Security::Tls,
            },
            smtp: Server {
                host: "smtp.example.com".into(),
                port: 587,
                security: Security::StartTls,
            },
            user: "lina@example.com".into(),
            sent_copy,
        }
    }

    /// An Account saved with these settings and these `Account::settings`.
    fn account(imap: &ImapSettings, preferences: serde_json::Value) -> Account {
        let (mail, submit) = imap.services(CredentialRef::Password);
        Account {
            id: AccountId(1),
            address: "lina@example.com".into(),
            name: "Work".into(),
            tone: 1,
            profile: ProfileId::Generic,
            identities: Vec::new(),
            mail,
            submit,
            calendar: None,
            semantics: MailSemantics::folders(),
            settings: preferences,
        }
    }

    /// `sent_copy` goes into the typed submit service and back, never into the preferences.
    #[test]
    fn an_account_gives_back_its_settings() {
        for sent_copy in [true, false] {
            let saved = settings(sent_copy);
            let account = account(&saved, serde_json::json!({ "sync_days": 30 }));
            let SubmitBackend::Smtp(smtp) = &account.submit.backend else {
                panic!("an SMTP account");
            };
            assert_eq!(smtp.saves_sent, !sent_copy);
            assert_eq!(ImapSettings::from_account(&account).unwrap(), saved);
        }
    }

    /// An Account without IMAP and SMTP, or with an empty server (port 0 after schema 16), is
    /// refused before any connect, with an error the engine never retries.
    #[test]
    fn refuses_other_backends_and_empty_servers() {
        let invalid = |account: &Account| {
            matches!(ImapSettings::from_account(account), Err(Error::Invalid(_)))
        };
        let mut gmail = account(&settings(true), serde_json::json!({}));
        gmail.mail.backend = MailBackend::GmailRest;
        assert!(invalid(&gmail));
        let mut gmail_submit = account(&settings(true), serde_json::json!({}));
        gmail_submit.submit.backend = SubmitBackend::GmailRest;
        assert!(invalid(&gmail_submit));

        let mut no_port = settings(true);
        no_port.smtp.port = 0;
        assert!(invalid(&account(&no_port, serde_json::json!({}))));
        let mut no_host = settings(true);
        no_host.imap.host.clear();
        assert!(invalid(&account(&no_host, serde_json::json!({}))));
    }

    #[test]
    fn oauthbearer_names_the_server_and_escapes_the_user() {
        let server = Server {
            host: "imap.example.com".into(),
            port: 993,
            security: Security::Tls,
        };
        let (mechanism, response) =
            Sasl::OAuthBearer.initial_response("a,b=c@example.com", &server, "tok");
        assert_eq!(mechanism, "OAUTHBEARER");
        assert_eq!(
            response,
            "n,a=a=2Cb=3Dc@example.com,\x01host=imap.example.com\x01port=993\x01auth=Bearer tok\x01\x01"
        );
        assert_eq!(Sasl::OAuthBearer.abort(), BASE64.encode([1u8]));
    }

    #[test]
    fn a_failure_challenge_gives_its_status_and_only_a_safe_host() {
        let challenge = |json: &str| BASE64.encode(json);
        assert_eq!(
            bearer_failure(&challenge(
                r#"{"status":"invalid_token","openid-configuration":"https://auth.example.com/.well-known/openid-configuration"}"#
            ))
            .as_deref(),
            Some("invalid_token; the server signs in at auth.example.com")
        );
        // No https, or a host with other characters: the status alone.
        for url in [
            "http://auth.example.com/x",
            "https://user@auth.example.com/",
            "https:///x",
            "https://a b/",
        ] {
            let json =
                serde_json::json!({ "status": "invalid_token", "openid-configuration": url });
            assert_eq!(
                bearer_failure(&challenge(&json.to_string())).as_deref(),
                Some("invalid_token"),
                "{url}"
            );
        }
        // The status keeps only token characters.
        assert_eq!(
            bearer_failure(&challenge(r#"{"status":"bad\r\nA1 OK"}"#)).as_deref(),
            Some("badA1OK")
        );
        // Microsoft's XOAUTH2 challenge and plain text are not this JSON.
        assert_eq!(
            bearer_failure(&challenge(r#"{"status":"401"}"#)).as_deref(),
            Some("401")
        );
        assert_eq!(bearer_failure("not base64 at all"), None);
        assert_eq!(bearer_failure(&challenge("[1,2]")), None);
    }

    #[test]
    fn any_challenge_bytes_never_panic() {
        let mut seed = 0x2545_f491_u32;
        for len in 0..400 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                })
                .collect();
            let _ = bearer_failure(&BASE64.encode(&bytes));
            let _ = bearer_failure(&String::from_utf8_lossy(&bytes));
        }
    }
}
