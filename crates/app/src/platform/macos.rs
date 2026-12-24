//! macOS: Qt's Cocoa theme (native dialogs and menus), the Dock badge and the menu bar item in
//! place of a tray, the background priority class, the system's memory pressure.

use super::Platform;
use crate::tray::TrayBackend;

pub mod dock;
// The bridge file sits in `src/`: the cxx-qt build wants every bridge file in one folder.
#[path = "../macos_ffi.rs"]
mod macos_ffi;
pub mod menubar;
mod pressure;

use macos_ffi::ffi;

pub struct MacOS;

/// A link the system opened with this running Hyperbox (a `mailto:` link through Launch
/// Services, `instance.cpp`). A `mailto:` link starts a new message; another link shows the
/// window.
///
/// # Safety
/// `link` is a valid NUL-terminated string (`instance.cpp` passes a `QByteArray`'s data).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hyperbox_app_open_link(link: *const std::ffi::c_char) {
    use hyperbox_desktop::launch::Launch;
    // SAFETY: the caller promises a valid NUL-terminated string.
    let link = unsafe { std::ffi::CStr::from_ptr(link) }.to_string_lossy();
    crate::instance::launch("", &Launch::of_links([link.as_ref()]));
}

impl Platform for MacOS {
    fn qt_platform_theme(&self) -> Option<&'static str> {
        None
    }

    /// The menu bar item (`menubar`), with the new-mail count on the Dock icon (`dock`); a
    /// click on the Dock icon brings the window back.
    fn tray(&self) -> Box<dyn TrayBackend> {
        Box::new(menubar::MenuBarItem::default())
    }

    /// Settings › General › Show Hyperbox in.
    fn tray_optional(&self) -> bool {
        true
    }

    /// Settings › General › Show Hyperbox in: the Dock, the menu bar or both.
    fn dock_optional(&self) -> bool {
        true
    }

    /// The menu bar choice leaves the Dock while no window is open (`dock.mm`).
    fn set_presence(&self, presence: super::Presence) {
        dock::follow_windows(presence == super::Presence::MenuBar);
    }

    /// A closed window leaves the app running; Quit ends it (Apple's convention).
    fn close_can_quit(&self) -> bool {
        false
    }

    fn install_label(&self) -> &'static str {
        "macOS app"
    }

    fn analytics_os(&self) -> hyperbox_analytics::Os {
        hyperbox_analytics::Os::Macos
    }

    fn analytics_install(&self) -> hyperbox_analytics::Install {
        hyperbox_analytics::Install::Dmg
    }

    fn mail_apps_platform(&self) -> Option<hyperbox_migrate::Platform> {
        Some(hyperbox_migrate::Platform::MacOs)
    }

    /// Cocoa draws the menu bar at the top of the screen (MacMenuBar).
    fn native_menu_bar(&self) -> bool {
        true
    }

    /// The app draws to the window's top edge; the title bar keeps only its buttons, as in
    /// Apple's own apps.
    fn title_bar(&self) -> super::TitleBar {
        super::TitleBar::SystemButtons
    }

    /// The person's choice in System Settings › Desktop & Dock, read at each double click.
    fn title_bar_double_click(&self) -> super::TitleBarClick {
        match ffi::hyperbox_app_title_bar_double_click() {
            0 => super::TitleBarClick::Nothing,
            2 => super::TitleBarClick::Minimize,
            _ => super::TitleBarClick::Zoom,
        }
    }

    /// The title bar draws no title over the app (`window_chrome_macos.mm`).
    fn prepare_main_window(&self, engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>) {
        ffi::hyperbox_app_window_chrome_follow(engine);
    }

    fn title_bar_changed(&self) {
        ffi::hyperbox_app_window_chrome_apply();
    }

    fn compose_word(&self) -> &'static str {
        "New Message"
    }

    /// Terminal.app, which every Mac has; a terminal program on PATH is rare there.
    fn editor_terminal(&self) -> crate::text_editor::TerminalKind {
        crate::text_editor::TerminalKind::TerminalApp
    }

    /// AppKit must know the process as an application, or the notification center answers
    /// "Notifications are not allowed" and never asks the person (`dock`).
    fn prepare_process(&self) {
        dock::register_with_appkit();
    }

    /// macOS clears an app's notifications when it quits: stay long enough to see it.
    fn notification_linger(&self) -> std::time::Duration {
        std::time::Duration::from_secs(4)
    }

    /// Qt's Quit event, sent here: Qt's own quit goes through `[NSApp terminate:]`, which AppKit
    /// brings back as a new request to the delegate in menubar.mm.
    fn quit(&self) {
        ffi::hyperbox_app_quit();
    }

    fn cancel_quit(&self) {
        ffi::hyperbox_app_cancel_quit();
    }

    fn ended(&self) {
        ffi::hyperbox_app_answer_quit();
    }

    /// macOS malloc gives memory back by itself; under pressure every zone gives back all it can.
    fn relieve_heap(&self) {
        pressure::relieve_heap();
    }

    /// A dispatch source for the system's memory pressure warnings (`pressure`).
    fn watch_memory_pressure(&self, relieve: extern "C" fn()) {
        pressure::watch(relieve);
    }

    /// The physical footprint, what Activity Monitor shows: it counts the GPU surfaces too.
    fn memory_mb(&self) -> Option<u64> {
        let mut info = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
        // SAFETY: the kernel fills a `rusage_info_v4` for the V4 flavor; the buffer is that size.
        let filled = unsafe {
            libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V4,
                info.as_mut_ptr().cast::<libc::rusage_info_t>(),
            )
        };
        // SAFETY: zeroed is a valid value, and a 0 answer filled it.
        (filled == 0).then(|| unsafe { info.assume_init() }.ri_phys_footprint / (1024 * 1024))
    }

    /// The background class (CPU and I/O), for the calling thread.
    fn lower_priority(&self) {
        // SAFETY: a plain call for the calling thread.
        unsafe {
            libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG);
        }
    }
}
