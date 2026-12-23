//! Windows: the notification-area icon in place of a tray, with the new-mail count on the
//! taskbar button; the app's identity and registrations (toasts, Default apps, the link scheme,
//! the start at login); background priority for the work that waits.

use std::path::Path;

use super::Platform;
use crate::tray::TrayBackend;

pub mod tray;
// The bridge file sits in `src/`: the cxx-qt build wants every bridge file in one folder.
#[path = "../windows_ffi.rs"]
mod windows_ffi;

use windows_ffi::ffi;

pub struct Windows;

impl Platform for Windows {
    /// Qt's Windows theme: native file dialogs and the system font.
    fn qt_platform_theme(&self) -> Option<&'static str> {
        None
    }

    /// Fusion, Qt's choice on Linux: Qt's Windows styles draw the stock controls in the system's
    /// look, and they need Qt Widgets in the package.
    fn quick_controls_style(&self) -> Option<&'static str> {
        Some("Fusion")
    }

    /// The notification-area icon (`tray`); the window hides on close while it shows.
    fn tray(&self) -> Box<dyn TrayBackend> {
        Box::new(tray::NotificationArea::default())
    }

    fn install_label(&self) -> &'static str {
        "Windows app"
    }

    fn analytics_os(&self) -> hyperbox_analytics::Os {
        hyperbox_analytics::Os::Windows
    }

    fn mail_apps_platform(&self) -> Option<hyperbox_migrate::Platform> {
        Some(hyperbox_migrate::Platform::Windows)
    }

    /// Velopack's Setup.exe installs it for the person (`packaging/windows`).
    fn analytics_install(&self) -> hyperbox_analytics::Install {
        hyperbox_analytics::Install::Setup
    }

    /// The private working set: what Task Manager shows as the process's memory.
    fn memory_mb(&self) -> Option<u64> {
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        // SAFETY: the pseudo handle of this process, and a buffer of the size `cb` gives.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
        };
        (ok != 0 && counters.PrivateWorkingSetSize > 0)
            .then_some(counters.PrivateWorkingSetSize as u64 / (1024 * 1024))
    }

    /// The process's identity (the taskbar groups its windows and pins it by it, toasts carry
    /// it), then the registrations of this executable (`hyperbox_desktop::windows::install`), at
    /// each start, so an updated or moved install points to its new path.
    fn integrate(&self, _data_home: &Path) {
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let id: Vec<u16> = hyperbox_core::profile::APP_ID
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: a NUL-terminated string; called before any window exists.
        unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
        let registered = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| {
                hyperbox_desktop::windows::install::register(
                    &exe,
                    crate::install::manages_shortcut(),
                )
            });
        if let Err(e) = registered {
            log::warn!("Windows does not know this install of Hyperbox: {e}");
        }
    }

    fn uninstall(&self) {
        if let Err(e) = hyperbox_desktop::windows::install::unregister() {
            log::warn!("the Windows registrations were not removed: {e}");
        }
    }

    fn hand_off_notification_activation(&self) -> bool {
        crate::instance::notify_existing_activation()
    }

    fn start_notification_activator(&self) {
        hyperbox_desktop::windows::toast_activator::start();
    }

    fn watch_notification_activations(&self) {
        hyperbox_desktop::windows::toast_activator::set_handler(|arguments| {
            if !hyperbox_desktop::notifications::toast_activated(arguments) {
                crate::instance::notification_activated();
            }
        });
    }

    /// The app draws to the window's top edge, as Windows 11's own apps do; the window buttons
    /// are the app's (`WindowButtons.qml`, `cpp/window_frame.cpp`).
    fn content_under_title_bar(&self) -> bool {
        true
    }

    fn app_window_buttons(&self) -> bool {
        true
    }

    fn place_maximize_button(&self, x: f64, y: f64, width: f64, height: f64) {
        ffi::hyperbox_app_window_frame_maximize_button(x, y, width, height);
    }

    fn show_window_menu(&self, x: f64, y: f64) {
        ffi::hyperbox_app_window_frame_system_menu(x, y);
    }

    /// The taskbar button whose badge shows the new-mail count, and the window's frame while the
    /// app draws its buttons.
    fn prepare_main_window(
        &self,
        mut engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>,
    ) {
        ffi::hyperbox_app_taskbar_follow(engine.as_mut());
        ffi::hyperbox_app_window_frame_follow(engine);
    }

    fn title_bar_changed(&self) {
        ffi::hyperbox_app_window_frame_apply();
    }

    /// Background mode: the lowest CPU, I/O and memory priority for this thread.
    fn lower_priority(&self) {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        // SAFETY: changes this thread's own priority.
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }
}
