//! Desktop notifications behind one trait, [`Notifier`], so each OS has its own
//! implementation and the app's rules (who, when, one per account) stay OS-independent
//! (docs/adr/0010). On Linux: [`Freedesktop`] (org.freedesktop.Notifications, as Geary
//! uses it) or, inside a Flatpak sandbox, [`Portal`] (org.freedesktop.portal.Notification).
//! On macOS: [`Mac`] (UserNotifications). Windows has none yet. [`fake`] records calls for tests.
//! Also the permission to run in the background (the XDG Background portal; open at login on
//! macOS). The desktop owns presentation, expiry, Do Not Disturb and the token that activates
//! the mail window after a click.

pub mod fake;
#[cfg(target_os = "linux")]
mod freedesktop;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod windows;

use std::future::Future;
use std::sync::LazyLock;

#[cfg(target_os = "linux")]
pub use freedesktop::Freedesktop;
#[cfg(target_os = "linux")]
pub(crate) use linux::in_flatpak;
#[cfg(target_os = "linux")]
pub use linux::{System, connect, permission, read_background, request_background};
#[cfg(target_os = "macos")]
pub use macos::{Mac, System, connect, permission, read_background, request_background};
#[cfg(target_os = "linux")]
pub use portal::Portal;
#[cfg(windows)]
pub use windows::{System, connect, permission, read_background, request_background, state};

/// The app ID: the desktop entry, the D-Bus name and the Wayland app ID. A dev profile has its
/// own (`hyperbox_core::profile`), so it runs beside an installed Hyperbox.
pub const APP_ID: &str = hyperbox_core::profile::APP_ID;
/// The installed icon's name: the release app ID, also in a dev profile, which installs no icon.
pub const ICON_NAME: &str = "email.hyperbox.Hyperbox";
/// The command-line flag for a start without a window, as start at login uses it.
pub const BACKGROUND_FLAG: &str = "--background";
#[cfg(target_os = "linux")]
pub(crate) static ICON: LazyLock<image::RgbaImage> = LazyLock::new(|| {
    image::load_from_memory(include_bytes!("../../ui/images/hyperbox-icon@2x.png"))
        .expect("bundled app icon is a PNG")
        .to_rgba8()
});

/// One notification on one notification service. Numbers are unique only for the
/// lifetime of the service that gave them, so the id names that service too.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct NoticeId {
    service: String,
    number: u32,
}

impl NoticeId {
    pub fn new(service: impl Into<String>, number: u32) -> Self {
        Self {
            service: service.into(),
            number,
        }
    }

    /// The service that shows it: a D-Bus unique name, "portal" or "fake".
    pub fn service(&self) -> &str {
        &self.service
    }

    pub fn number(&self) -> u32 {
        self.number
    }
}

/// What the notification is about (the freedesktop category); the desktop picks the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// New mail: `email.arrived`.
    MailArrived,
    /// Any other mail event (sign-in needed, not sent, still running): `email`.
    Mail,
    /// A calendar reminder or change. The spec has no calendar category: a vendor one.
    Calendar,
}

impl Category {
    pub fn freedesktop(self) -> &'static str {
        match self {
            Category::MailArrived => "email.arrived",
            Category::Mail => "email",
            Category::Calendar => "x-hyperbox.calendar",
        }
    }
}

/// The text of a notification: plain text. Each implementation escapes it as its
/// service needs. A click on the notification is its default action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice<'a> {
    pub summary: &'a str,
    pub body: &'a str,
    pub category: Category,
    /// Buttons as `(action, label)`, on a service with `actions`; a press reports `action`.
    pub buttons: &'a [(&'a str, &'a str)],
}

/// What the service can do. Hyperbox needs none of it to notify.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// A click is reported back (else a click only dismisses).
    pub actions: bool,
    /// The service reads the body as markup.
    pub body_markup: bool,
    /// Notifications stay in a list after the popup hides.
    pub persistence: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NoticeEvent {
    /// A click: on the notification (`action` is `None`) or on one of its buttons. The token
    /// lets the window come to the front on Wayland.
    Activated {
        id: NoticeId,
        token: Option<String>,
        action: Option<String>,
    },
    /// The person or the service closed it.
    Closed(NoticeId),
    /// The service stopped; its notifications are gone.
    ServiceLost(String),
}

/// A failed call to the notification service. The text names no mail content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// Whether the system allows Hyperbox to show notifications, as far as Hyperbox can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// The system reports that Hyperbox may show notifications.
    Allowed,
    /// The system reports that Hyperbox may not show notifications.
    Denied,
    /// Hyperbox could not get an answer from the system.
    Unknown,
}

impl Permission {
    /// The state that Settings shows for the permission a platform reported.
    pub(crate) fn state(self) -> crate::system::Notifications {
        use crate::system::Notifications;
        match self {
            Permission::Allowed => Notifications::On,
            Permission::Denied => Notifications::Off,
            Permission::Unknown => Notifications::Unknown,
        }
    }

    /// Why `--test-notification` fails after the notifier accepted the request, if it must.
    pub fn test_notification_failure(self) -> Option<&'static str> {
        match self {
            Permission::Allowed => None,
            Permission::Denied => Some(
                "the system does not show Hyperbox's notifications: allow them for Hyperbox in the \
                 system's notification settings",
            ),
            Permission::Unknown => {
                Some("Hyperbox cannot determine the notification status: check System Settings")
            }
        }
    }
}

/// What the desktop allows: running on with no window, and a start at login.
pub struct BackgroundPermission {
    pub background: bool,
    pub autostart: bool,
}

/// A notification service of one OS. Show with `replaces` updates that notification in
/// place when the service still has it, else adds a new one; the result is its id.
/// Every method is cancel-safe for the caller's `select!` loop.
pub trait Notifier: Send {
    /// A short name for the debug log: "freedesktop", "portal", "fake".
    fn kind(&self) -> &'static str;
    fn capabilities(&mut self) -> impl Future<Output = Result<Capabilities>> + Send;
    fn show(
        &mut self,
        replaces: Option<&NoticeId>,
        notice: &Notice<'_>,
    ) -> impl Future<Output = Result<NoticeId>> + Send;
    /// Withdraws one of this process's notifications. An unknown id does nothing.
    fn close(&mut self, id: &NoticeId) -> impl Future<Output = Result<()>> + Send;
    /// On quit: withdraws all of them without waiting for each reply.
    fn close_all(&mut self) -> impl Future<Output = ()> + Send;
    /// The next click or close. `None`: the connection ended; connect again.
    fn next_event(&mut self) -> impl Future<Output = Option<NoticeEvent>> + Send;
}

/// `HYPERBOX_DEBUG_NOTIFY=1` prints each notification decision on stderr: why one was not
/// sent, or the id it got. Never mail content (no names, addresses or subjects).
pub fn debug_enabled() -> bool {
    static ON: LazyLock<bool> =
        LazyLock::new(|| std::env::var_os("HYPERBOX_DEBUG_NOTIFY").is_some_and(|v| v == "1"));
    *ON
}

/// Logs one decision when [`debug_enabled`]. The message is built only then.
pub fn debug(message: impl FnOnce() -> String) {
    if debug_enabled() {
        log::info!("{}", message());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Notifications;

    #[test]
    fn permission_state_keeps_unknown_apart_from_allowed_and_denied() {
        assert_eq!(Permission::Allowed.state(), Notifications::On);
        assert_eq!(Permission::Denied.state(), Notifications::Off);
        assert_eq!(Permission::Unknown.state(), Notifications::Unknown);
    }

    #[test]
    fn test_notification_separates_allowed_denied_and_unknown_permissions() {
        assert_eq!(Permission::Allowed.test_notification_failure(), None);
        assert!(
            Permission::Denied
                .test_notification_failure()
                .is_some_and(|reason| reason.contains("does not show"))
        );
        assert!(
            Permission::Unknown
                .test_notification_failure()
                .is_some_and(|reason| reason.contains("cannot determine"))
        );
    }
}
