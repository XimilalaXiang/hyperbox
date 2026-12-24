//! Hyperbox sign-in and secrets (docs/adr/0006, docs/adr/0016 D7).
//!
//! - OAuth 2 for installed apps (RFC 8252), for each issuer in the profile table
//!   ([`GOOGLE`], [`MICROSOFT`]): [`OAuth::sign_in`] listens on `127.0.0.1` and a random port,
//!   and gives the consent page URL with a PKCE S256 challenge and a random `state`. The app
//!   opens it in the browser; [`SignIn::finish`] waits for the redirect, checks `state`, and
//!   trades the code for a [`Grant`].
//! - [`Tokens`] holds one refresh token (one keyring secret, by [`SecretKind`]) and gives an
//!   access token per [`Resource`] through [`Tokens::token_source`]: Microsoft's one refresh
//!   token serves IMAP/SMTP and Graph. Refresh is single-flight, 30 seconds before expiry, and a
//!   rotated refresh token is saved before the next refresh starts.
//! - An issuer without a fixed client ([`FASTMAIL`]) gets one per device by dynamic
//!   registration ([`OAuthClient::registered`]); the client id lives in the mail service's
//!   `discovered`.
//! - [`Secrets`] keeps refresh tokens and IMAP passwords by Account and [`SecretKind`]:
//!   [`SystemSecrets`] in the system keyring (the Secret Service, the macOS Keychain),
//!   [`MemorySecrets`] in tests.
//!
//! The OAuth client comes from configuration ([`OAuthClient::from_config_for`]: the
//! environment, else a private client file), never from source code. No Qt, no store.
//!
//! A typical sign-in:
//!
//! ```no_run
//! # use hyperbox_auth::*;
//! # use std::sync::Arc;
//! # use hyperbox_core::contract::{model::AccountId, Result};
//! # async fn example(secrets: Arc<dyn Secrets>, account: AccountId) -> Result<()> {
//! let client = OAuthClient::from_config_for(&MICROSOFT)?;
//! let oauth = OAuth::new(client, MICROSOFT.endpoints())?;
//! let sign_in = oauth.sign_in().await?;
//! // The app opens sign_in.url() in the browser.
//! let grant = sign_in.finish().await?;
//! let address = oauth.verified_email(&grant).await?;
//! secrets.store(account, SecretKind::RefreshToken, grant.refresh_token()).await?;
//! let tokens = Arc::new(
//!     Tokens::from_grant(oauth, grant).saving(secrets, account, SecretKind::RefreshToken),
//! );
//! let imap = tokens.token_source(&MICROSOFT_MAIL)?;
//! let calendar = tokens.token_source(&MICROSOFT_GRAPH)?;
//! # Ok(()) }
//! ```

mod client_file;
mod config;
#[cfg(windows)]
mod credentials;
mod error;
pub mod grants;
mod id_token;
mod issuers;
#[cfg(target_os = "macos")]
mod keychain;
// The tests run on every Unix, so CI on Linux runs them.
#[cfg(any(target_os = "macos", all(test, unix)))]
mod keychain_vault;
mod loopback;
mod oauth;
mod pkce;
mod registration;
#[cfg(target_os = "linux")]
mod secret_service;
mod secrets;
mod tokens;

pub use client_file::{
    ImportError, ImportedClient, PROJECT_ID_VAR, own_google_project, read_google_client,
    save_google_client,
};
pub use config::{
    CALENDAR_EVENTS_SCOPE, CALENDAR_READONLY_SCOPE, CLIENT_ID_VAR, CLIENT_SECRET_VAR, ClientError,
    Endpoints, GMAIL_SCOPE, GoogleClient, OAuthClient,
};
#[cfg(windows)]
pub use credentials::Credentials;
pub use issuers::{
    CALENDARS_SCOPE, ClientKind, FASTMAIL, FASTMAIL_CALENDAR, FASTMAIL_JMAP, FASTMAIL_MAIL, GOOGLE,
    GOOGLE_MAIL, IdentityClaim, IssuerId, JMAP_SCOPES, MAIL_SCOPE, MICROSOFT,
    MICROSOFT_CALENDAR_SCOPE, MICROSOFT_CLIENT_ID_VAR, MICROSOFT_GRAPH, MICROSOFT_GRAPH_MAIL,
    MICROSOFT_IMAP_SCOPE, MICROSOFT_MAIL, MICROSOFT_MAIL_SCOPE, MICROSOFT_SEND_SCOPE,
    MICROSOFT_SMTP_SCOPE, OAuthProfile, Resource,
};
#[cfg(target_os = "macos")]
pub use keychain::Keychain;
pub use loopback::{ADMIN_POLICY_ENFORCED, refusal_code};
pub use oauth::{Grant, OAuth, SignIn, SignInFailure, revoke_token};
pub use registration::forget as forget_registration;
#[cfg(target_os = "linux")]
pub use secret_service::SecretService;
pub use secrets::{BOOKING_ACCOUNT, INSTALL_SECRETS, MemorySecrets, SecretKind, Secrets};

/// The system's keyring: the Secret Service on Linux, the Keychain on macOS, the Credential
/// Manager on Windows. Each connects with `connect()` and checks with `ready()`.
#[cfg(target_os = "linux")]
pub type SystemSecrets = SecretService;
#[cfg(target_os = "macos")]
pub type SystemSecrets = Keychain;
#[cfg(windows)]
pub type SystemSecrets = Credentials;
pub use tokens::Tokens;

/// The old name of [`OAuth`], for the app until its sign-in moves to profiles.
pub type GoogleOAuth = OAuth;
/// The old name of [`Tokens`], for the app until its sign-in moves to profiles.
pub type GoogleTokens = Tokens;
