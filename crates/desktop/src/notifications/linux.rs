//! The Linux notifier choice and the XDG Background portal.

use super::{
    APP_ID, BACKGROUND_FLAG, BackgroundPermission, Capabilities, Error, Freedesktop, Notice,
    NoticeEvent, NoticeId, Notifier, Permission, Portal, Result,
};

impl From<zbus::Error> for Error {
    fn from(e: zbus::Error) -> Self {
        Error(e.to_string())
    }
}

impl From<ashpd::Error> for Error {
    fn from(e: ashpd::Error) -> Self {
        Error(e.to_string())
    }
}

/// The notifier for this desktop: the portal inside a Flatpak sandbox (the session's
/// notification service is not reachable there), else org.freedesktop.Notifications, which
/// every Linux desktop's notification daemon serves.
pub enum System {
    Freedesktop(Box<Freedesktop>),
    Portal(Portal),
}

/// Whether this process runs inside a Flatpak sandbox, where the session's services are
/// reachable only through the portals.
pub(crate) fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists() || std::env::var_os("FLATPAK_ID").is_some()
}

/// Whether the desktop shows this app's notifications. Linux desktops have no permission for an
/// app: a notification service that runs shows them.
pub fn permission() -> Permission {
    Permission::Allowed
}

pub async fn connect() -> Result<System> {
    if in_flatpak() {
        Ok(System::Portal(Portal::connect().await?))
    } else {
        Ok(System::Freedesktop(Box::new(Freedesktop::connect().await?)))
    }
}

impl Notifier for System {
    fn kind(&self) -> &'static str {
        match self {
            System::Freedesktop(n) => n.kind(),
            System::Portal(n) => n.kind(),
        }
    }

    async fn capabilities(&mut self) -> Result<Capabilities> {
        match self {
            System::Freedesktop(n) => n.capabilities().await,
            System::Portal(n) => n.capabilities().await,
        }
    }

    async fn show(&mut self, replaces: Option<&NoticeId>, notice: &Notice<'_>) -> Result<NoticeId> {
        match self {
            System::Freedesktop(n) => n.show(replaces, notice).await,
            System::Portal(n) => n.show(replaces, notice).await,
        }
    }

    async fn close(&mut self, id: &NoticeId) -> Result<()> {
        match self {
            System::Freedesktop(n) => n.close(id).await,
            System::Portal(n) => n.close(id).await,
        }
    }

    async fn close_all(&mut self) {
        match self {
            System::Freedesktop(n) => n.close_all().await,
            System::Portal(n) => n.close_all().await,
        }
    }

    async fn next_event(&mut self) -> Option<NoticeEvent> {
        match self {
            System::Freedesktop(n) => n.next_event().await,
            System::Portal(n) => n.next_event().await,
        }
    }
}

/// The desktop's decisions as they are now. The portal cannot be read without a request: this
/// asks again with `autostart`, which the desktop answers without a prompt once it has decided.
pub async fn read_background(autostart: bool) -> ashpd::Result<BackgroundPermission> {
    request_background(autostart).await
}

/// Request the desktop's actual decisions, including when the user declines autostart
/// but permits background activity. Older desktops may lack the host registry.
pub async fn request_background(autostart: bool) -> ashpd::Result<BackgroundPermission> {
    let _ = ashpd::register_host_app(APP_ID.parse()?).await;
    let mut request = ashpd::desktop::background::Background::request()
        .reason("Keep getting mail and sending from the Outbox.")
        .auto_start(autostart);
    if autostart {
        let executable = std::env::current_exe()?;
        let command = executable.to_str().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the executable path is not UTF-8",
            )
        })?;
        request = request.command([command, BACKGROUND_FLAG]);
    }
    let decision = request.send().await?.response()?;
    Ok(BackgroundPermission {
        background: decision.run_in_background(),
        autostart: decision.auto_start(),
    })
}
