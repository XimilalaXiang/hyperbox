//! A start on a system where Qt cannot start its graphics (a driver that gives no context, no
//! graphics memory). Qt aborts the process then, before Hyperbox shows anything. Hyperbox starts
//! again once and draws with the processor. The choice is for that run only: the next start tries
//! the GPU again. Qt does the same on Windows by itself (WARP).
#![cfg(unix)]

use std::os::unix::process::CommandExt;
use std::pin::Pin;

use cxx_qt_lib::QQmlApplicationEngine;

/// The event loop's exit code when the graphics did not start.
pub const FAILED: i32 = 70;

/// Makes the event loop end with [`FAILED`] when the main window's graphics do not start. Call
/// after the engine loaded.
pub fn watch(engine: Pin<&mut QQmlApplicationEngine>) {
    crate::platform_qml::qobject::hyperbox_app_exit_on_failed_graphics(engine, FAILED);
}

/// Replaces this process with a new start of the same command that draws with the processor.
/// `exec` closes what this process holds (the profile's lock, the D-Bus names), and an AppImage
/// stays mounted because the process stays. Returns only when it cannot start. Call as the
/// process's last step.
pub fn restart_in_software() {
    if crate::software_rendering() {
        return;
    }
    log::warn!("the graphics did not start: Hyperbox starts again and draws with the processor");
    let error = std::env::current_exe().map(|program| {
        std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env("QT_QUICK_BACKEND", "software")
            // This run's own choice is in the environment (`configure_rendering`).
            .env_remove("QSG_RENDER_LOOP")
            .exec()
    });
    let (Ok(error) | Err(error)) = error;
    log::error!("cannot start Hyperbox again: {error}");
}
