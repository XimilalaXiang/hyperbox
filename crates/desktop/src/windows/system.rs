//! What Windows allows Hyperbox, for Settings: the `mailto:` choice of Default apps, the startup
//! apps entry and the notification setting. Windows sets a default app only from its own
//! Settings: Hyperbox opens that page, where the person picks it.

use crate::system::{Login, MailHandler, Page, State};

pub fn read() -> State {
    let mail = super::install::is_mail_handler().map(|chosen| {
        if chosen {
            MailHandler::Hyperbox
        } else {
            MailHandler::Other(super::install::mail_handler_name().unwrap_or_default())
        }
    });
    let login = Some(if super::install::starts_at_login() {
        Login::On
    } else {
        Login::Off
    });
    let notifications = Some(crate::notifications::state());
    State {
        mail,
        login,
        notifications,
        badge: None,
    }
}

/// Windows asks for no permission: toasts are on until the person turns them off.
pub fn ask_notifications() {}

/// Opens Default apps at Hyperbox's page (Windows 11; Windows 10 opens Default apps).
pub fn make_mail_handler() -> Result<(), String> {
    open_uri(&format!(
        "ms-settings:defaultapps?registeredAppUser={}",
        hyperbox_core::profile::FOLDER
    ))
}

pub fn has_settings_page(page: Page) -> bool {
    settings_uri(page).is_some()
}

pub fn open_settings(page: Page) {
    if let Some(uri) = settings_uri(page)
        && let Err(e) = open_uri(uri)
    {
        log::warn!("the Windows settings did not open: {e}");
    }
}

fn settings_uri(page: Page) -> Option<&'static str> {
    match page {
        Page::Notifications => Some("ms-settings:notifications"),
        Page::LoginItems => Some("ms-settings:startupapps"),
        Page::MenuBar => None,
    }
}

/// Opens a URI with its handler (`ms-settings:` opens Settings).
fn open_uri(uri: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(uri));
    // SAFETY: NUL-terminated strings; no window, parameters or folder.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute returns a value above 32 when it worked.
    if result as usize > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecute failed ({})", result as usize))
    }
}
