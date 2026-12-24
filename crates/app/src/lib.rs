//! The Hyperbox app library: the QML module `Hyperbox` and the bridge objects it uses.
//! It imports `Hyperbox.Ui` (Theme and the components) from the hyperbox-ui crate.
//! Binaries call [`init`] before they create a QML engine.

pub mod account_avatar;
pub mod account_icons;
pub mod account_order;
pub mod account_setup;
mod agent_settings;
pub mod agents;
mod ai_backends;
mod ai_run;
pub mod analytics;
pub mod app_info;
pub mod attachment_files;
pub mod attachment_kind;
mod booking;
mod calendar_week;
pub mod clock;
pub mod commands;
pub mod compose;
pub mod composer;
pub mod desktop_theme;
pub mod diagnostics;
mod file_url;
pub mod fold_rule;
pub mod graphics;
pub mod html;
pub mod install;
pub mod instance;
mod invitation_card;
pub mod keyring;
pub mod mail_service;
pub mod mail_theme;
pub mod mailbox;
pub mod mailboxes;
pub mod memory;
mod menu_actions;
pub mod migrate;
mod notifications;
mod original_message;
mod outbox;
pub mod page_heights;
pub mod pdf_export;

pub use notifications::{notify_once, send_test_notification};
pub mod plain;
pub mod platform;
pub mod platform_qml;
mod public_host;
pub mod qml_dev;
pub mod sender_photo;
pub mod service;
mod signature_editor;
mod signature_view;
mod source_lines;
mod spelling;
pub mod startup;
pub mod system_setup;
pub mod text_editor;
pub mod themes;
pub mod thread_list_model;
pub mod thread_reader;
pub mod tray;
#[cfg(feature = "updater")]
pub mod updater;
pub mod updates;
pub mod view;
pub mod wheel;

/// Names the app for Qt. The settings do not depend on it: every QtCore `Settings` uses the
/// profile's settings file (`AppInfo.settingsFile`).
pub fn set_identity(app: std::pin::Pin<&mut cxx_qt_lib::QGuiApplication>) {
    use cxx_qt_lib::QString;
    let mut app = app;
    app.as_mut()
        .set_organization_name(&QString::from(hyperbox_core::profile::FOLDER));
    app.as_mut()
        .set_organization_domain(&QString::from(hyperbox_core::DOMAIN));
    app.as_mut()
        .set_application_name(&QString::from(hyperbox_core::profile::FOLDER));
}

/// Names the app for the desktop: the Wayland app ID and X11 class, so the desktop matches the
/// window to the desktop entry and its icon; D-Bus activation uses the same name. Call before the
/// QGuiApplication exists: Qt registers the name with the portal while it starts.
pub fn set_desktop_identity() {
    cxx_qt_lib::QGuiApplication::set_desktop_file_name(&cxx_qt_lib::QString::from(
        hyperbox_desktop::notifications::APP_ID,
    ));
}

/// Asks Qt for the threaded render loop (docs/adr/0004): animations then advance once per display
/// refresh, on any refresh rate. Qt picks the basic loop for some drivers (the Wayland EGL plugin
/// does for NVIDIA), and the basic loop advances animations at a fixed 60 Hz. A loop the user sets
/// with `QSG_RENDER_LOOP` wins. The software backend keeps Qt's own choice, the basic loop: on a
/// render thread it draws a `Shape` whose item already left the window, and that crashed.
///
/// # Safety
/// Sets an environment variable: call it before any other thread starts.
pub unsafe fn configure_rendering() {
    if std::env::var_os("QSG_RENDER_LOOP").is_none() && !software_rendering() {
        // SAFETY: the caller promises that no other thread runs yet.
        unsafe { platform::set_qt_env("QSG_RENDER_LOOP", "threaded") };
    }
}

/// Whether this run draws with the processor (`QT_QUICK_BACKEND=software`): the person's choice, or
/// a start after the graphics failed (`graphics`).
fn software_rendering() -> bool {
    std::env::var_os("QT_QUICK_BACKEND").is_some_and(|backend| backend == "software")
}

/// Logs wheel events when HYPERBOX_DEBUG_WHEEL is set (docs/adr/0008). Call after the
/// QGuiApplication exists.
pub fn install_wheel_debug() {
    wheel::ffi::hyperbox_app_install_wheel_debug();
}

/// Runs the event loop and returns its exit code. The QML engine and the app
/// object go first, so the windows' render threads and the web views stop before the process
/// ends: ending with them running crashed in the GPU driver (seen with web views).
pub fn exec(
    mut app: cxx::UniquePtr<cxx_qt_lib::QGuiApplication>,
    engine: cxx::UniquePtr<cxx_qt_lib::QQmlApplicationEngine>,
) -> i32 {
    let code = app.as_mut().map_or(1, |app| app.exec());
    drop(engine);
    notifications::finish();
    drop(app);
    code
}

/// Registers this crate's QML module with Qt. Call once, before a QML engine loads anything.
pub fn init() {
    hyperbox_ui::init();
    hyperbox_render::init();
    cxx_qt::init_crate!(hyperbox);
    cxx_qt::init_qml_module!("Hyperbox");
}
