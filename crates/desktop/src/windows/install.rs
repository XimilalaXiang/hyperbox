//! What makes this install of Hyperbox known to Windows, in the person's own registry hive (no
//! administrator rights): the app identity that toasts and the taskbar use, the `mailto:` handler
//! that Settings › Apps › Default apps offers, the app's link scheme (the sign-in pages' button
//! back to the app), and the start at login. Each profile has its own names, so a dev build runs
//! beside the release app.

use std::path::Path;

use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

use super::registry::{self, set_string};
use super::shortcut;
use super::toast_activator::activator_clsid_string;
use crate::notifications::BACKGROUND_FLAG;
use hyperbox_core::profile::{APP_ID, FOLDER, URL_SCHEME};

const CLASSES: &str = r"Software\Classes";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const REGISTERED_APPS: &str = r"Software\RegisteredApplications";
/// The `mailto:` association the person chose in Default apps.
const MAILTO_CHOICE: &str =
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\mailto\UserChoice";

/// The class of this profile's `mailto:` links: what Default apps sets as the person's choice.
fn mailto_class() -> String {
    format!("{APP_ID}.mailto")
}

/// Where Default apps finds this profile.
fn capabilities() -> String {
    format!(r"Software\Clients\Mail\{FOLDER}\Capabilities")
}

/// The command line that opens a link with `exe`.
fn open_command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// The app icon that toasts show: Windows reads it from a file.
const ICON_PNG: &[u8] = include_bytes!("../../../ui/images/hyperbox-icon@2x.png");

/// Writes every registration for the executable `exe`; call at each start, so a moved or
/// updated install points to its new path. `create_shortcut` is true for a Setup install only.
/// Returns the first failure.
pub fn register(exe: &Path, create_shortcut: bool) -> Result<(), String> {
    let hkcu = HKEY_CURRENT_USER;
    let icon_png = hyperbox_core::profile::home().join("app-icon.png");
    if std::fs::read(&icon_png).ok().as_deref() != Some(ICON_PNG) {
        std::fs::create_dir_all(hyperbox_core::profile::home())
            .and_then(|()| std::fs::write(&icon_png, ICON_PNG))
            .map_err(|e| format!("the app icon file: {e}"))?;
    }
    let command = open_command(exe);
    let icon = format!("\"{}\",0", exe.display());
    // The app identity: toasts show this name and icon (`notifications::windows`).
    let identity = format!(r"{CLASSES}\AppUserModelId\{APP_ID}");
    set_string(hkcu, &identity, "DisplayName", FOLDER)?;
    set_string(hkcu, &identity, "IconUri", &icon_png.display().to_string())?;
    set_string(
        hkcu,
        &identity,
        "CustomActivator",
        &activator_clsid_string(),
    )?;
    // The COM toast activator: Windows starts this executable to deliver a notification click.
    let toast_class = format!(r"{CLASSES}\CLSID\{}", activator_clsid_string());
    set_string(
        hkcu,
        &format!(r"{toast_class}\LocalServer32"),
        "",
        &format!("\"{}\" -ToastActivated", exe.display()),
    )?;
    // The `mailto:` handler.
    let class = format!(r"{CLASSES}\{}", mailto_class());
    set_string(hkcu, &class, "", &format!("{FOLDER} mail link"))?;
    set_string(hkcu, &format!(r"{class}\DefaultIcon"), "", &icon)?;
    set_string(hkcu, &format!(r"{class}\shell\open\command"), "", &command)?;
    let capabilities = capabilities();
    set_string(hkcu, &capabilities, "ApplicationName", FOLDER)?;
    set_string(
        hkcu,
        &capabilities,
        "ApplicationDescription",
        "Hyper fast email client for the modern human, written in Rust.",
    )?;
    set_string(
        hkcu,
        &format!(r"{capabilities}\URLAssociations"),
        "mailto",
        &mailto_class(),
    )?;
    set_string(hkcu, REGISTERED_APPS, FOLDER, &capabilities)?;
    // The app's own scheme (`hyperbox:`): a link to it brings the app to the front.
    let scheme = format!(r"{CLASSES}\{}", URL_SCHEME.trim_end_matches(':'));
    set_string(hkcu, &scheme, "", &format!("URL:{FOLDER}"))?;
    set_string(hkcu, &scheme, "URL Protocol", "")?;
    set_string(hkcu, &format!(r"{scheme}\shell\open\command"), "", &command)?;
    // A start at login points to this executable too.
    if starts_at_login() {
        set_login(exe, true)?;
    }
    shortcut::ensure(exe, create_shortcut)?;
    Ok(())
}

/// Removes every registration of this profile: Velopack calls it before it uninstalls the app.
pub fn unregister() -> Result<(), String> {
    let hkcu = HKEY_CURRENT_USER;
    registry::delete(hkcu, RUN, APP_ID)?;
    registry::delete(hkcu, REGISTERED_APPS, FOLDER)?;
    registry::delete_key(hkcu, &format!(r"Software\Clients\Mail\{FOLDER}"))?;
    registry::delete_key(hkcu, &format!(r"{CLASSES}\{}", mailto_class()))?;
    registry::delete_key(
        hkcu,
        &format!(r"{CLASSES}\{}", URL_SCHEME.trim_end_matches(':')),
    )?;
    registry::delete_key(hkcu, &format!(r"{CLASSES}\AppUserModelId\{APP_ID}"))?;
    registry::delete_key(
        hkcu,
        &format!(r"{CLASSES}\CLSID\{}", activator_clsid_string()),
    )?;
    shortcut::remove()
}

/// Whether the person chose this profile for `mailto:` links in Default apps.
pub fn is_mail_handler() -> Option<bool> {
    let chosen = registry::string(HKEY_CURRENT_USER, MAILTO_CHOICE, "ProgId")?;
    Some(chosen.eq_ignore_ascii_case(&mailto_class()))
}

/// The name of the app that opens `mailto:` links now ("Mail", "Outlook"), as Windows shows it,
/// for Settings. The person's choice in Default apps holds only the app's class (a Store app's is
/// `AppX` and a hash): Windows resolves the class to the app and its name.
pub fn mail_handler_name() -> Option<String> {
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW,
    };
    let scheme: Vec<u16> = "mailto".encode_utf16().chain([0]).collect();
    let mut name = [0u16; 260];
    let mut len = name.len() as u32;
    // SAFETY: a NUL-terminated scheme, and a buffer of the length given.
    let status = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_FRIENDLYAPPNAME,
            scheme.as_ptr(),
            std::ptr::null(),
            name.as_mut_ptr(),
            &mut len,
        )
    };
    if status != 0 {
        return None;
    }
    let name = String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)]);
    (!name.is_empty()).then_some(name)
}

/// Whether Windows starts this profile at login.
pub fn starts_at_login() -> bool {
    registry::string(HKEY_CURRENT_USER, RUN, APP_ID).is_some()
}

/// Starts this profile at login with no window (`--background`), or stops that.
pub fn set_login(exe: &Path, on: bool) -> Result<(), String> {
    if on {
        let command = format!("\"{}\" {BACKGROUND_FLAG}", exe.display());
        set_string(HKEY_CURRENT_USER, RUN, APP_ID, &command)
    } else {
        registry::delete(HKEY_CURRENT_USER, RUN, APP_ID)
    }
}
