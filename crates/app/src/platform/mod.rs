//! What differs between operating systems. Each system has one [`Platform`]; [`current`] gives
//! it, and the rest of the crate asks it instead of writing a `target_os` cfg: the lint test
//! `tests/platform_cfg.rs` keeps every such cfg inside this module. Each system's code is its own
//! file (`linux.rs`, `macos.rs`, `windows.rs`, `other.rs`), with that system's modules under it (the AppImage
//! and the dev launcher on Linux; the Dock and the menu bar item on macOS).

use std::path::Path;

use crate::tray::{NoTray, TrayBackend};

pub mod folder;
#[cfg(target_os = "linux")]
pub mod linux;
// The AppImage launcher integration is plain Unix file and process code (except the D-Bus call),
// so non-Linux Unix test builds run its unit suite too.
#[cfg(all(test, unix, not(target_os = "linux")))]
#[allow(dead_code)]
#[path = "linux/appimage.rs"]
mod appimage_unix_tests;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod other;
#[cfg(windows)]
pub mod windows;

/// Who draws the top of the main window while the person hides the title bar (Settings ›
/// Appearance). `WindowChrome.qml` does the title bar's work in every case but `System`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBar {
    /// The desktop decorates the window as it likes; the setting does not show.
    System,
    /// The content runs under the title bar, which keeps only its buttons (macOS). The top of
    /// the app rail keeps their room.
    SystemButtons,
    /// The app draws the window buttons at the top-right corner (`WindowButtons.qml`); the
    /// system keeps the window's frame: its resize edges, outline, corners and shadow (Windows).
    AppButtons,
    /// The app draws the window buttons and the frame too (`WindowEdge.qml`): a window without
    /// a title bar has no frame at all there (Linux).
    AppFrame,
}

/// What a double click on a window's title bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleBarClick {
    Nothing,
    Zoom,
    Minimize,
}

/// Where Hyperbox shows itself while it runs, on a system with a Dock (Settings › General ›
/// Show Hyperbox in). Hyperbox is never in neither place: it would have no way back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    DockAndMenuBar,
    Dock,
    /// In the menu bar, and in the Dock only while one of its windows is open, so Command Tab
    /// and the Window menu find it.
    MenuBar,
}

impl Presence {
    /// The choice by its name in the settings file.
    pub fn parse(name: &str) -> Option<Presence> {
        match name {
            "dockAndMenuBar" => Some(Presence::DockAndMenuBar),
            "dock" => Some(Presence::Dock),
            "menuBar" => Some(Presence::MenuBar),
            _ => None,
        }
    }
}

/// Choices that depend on the operating system. A method with a body is what a system does when
/// it has nothing of its own: no command, no launcher files, no priority classes.
pub trait Platform: Sync {
    /// The Qt platform theme plugin to load, or `None` for Qt's own choice.
    fn qt_platform_theme(&self) -> Option<&'static str>;

    /// The Qt Quick Controls style of the few stock controls (scroll bars, popups), or `None`
    /// for Qt's choice for the system.
    fn quick_controls_style(&self) -> Option<&'static str> {
        None
    }

    /// The scene graph backend that `hyperbox-capture` forces, or `None` for Qt's own choice.
    /// Linux names OpenGL: the offscreen platform there falls back to the software renderer,
    /// which cannot draw shaders. macOS keeps Qt's choice (Metal): its offscreen platform has no
    /// OpenGL, and a forced OpenGL ends the threaded render loop in `-[NSOpenGLContext setView:]`.
    fn capture_rhi_backend(&self) -> Option<&'static str> {
        None
    }

    /// The tray icon's form here (`crate::tray`): a StatusNotifierItem, the menu bar item, or
    /// none.
    fn tray(&self) -> Box<dyn TrayBackend> {
        Box::new(NoTray)
    }

    /// Whether the person can hide the tray item (the macOS menu bar). Elsewhere the desktop's
    /// panel decides.
    fn tray_optional(&self) -> bool {
        false
    }

    /// Whether Hyperbox can leave the Dock and live in its menu bar item (macOS): Settings ›
    /// General then asks where it shows.
    fn dock_optional(&self) -> bool {
        false
    }

    /// Shows Hyperbox where the person chose. The system keeps it in the Dock while its menu bar
    /// item does not show, whatever the choice.
    fn set_presence(&self, _presence: Presence) {}

    /// Whether the person chooses what closing the main window does (Settings › General): keep
    /// Hyperbox running in the background, or quit as the explicit quit does. macOS keeps its
    /// own convention: a closed window leaves the app running, and Quit ends it.
    fn close_can_quit(&self) -> bool {
        true
    }

    /// A command in `args` (the command line without the program) that runs before Qt and then
    /// ends the process: `Some(code)` is its exit code.
    fn before_qt(&self, _args: &[String]) -> Option<i32> {
        None
    }

    /// Installs the launcher files of this install in `data_home` (the desktop entry, the D-Bus
    /// service file, the icons), as a start that is not from a package needs.
    fn integrate(&self, _data_home: &Path) {}

    /// Removes what [`Platform::integrate`] registered with the system, before the app's
    /// uninstall (Velopack's hook, `updater::startup`).
    fn uninstall(&self) {}

    /// Receives launches from the desktop into this running process. Call once, after the
    /// window loaded.
    fn serve_launches(&self) {}

    /// Hands a DCOM-launched notification activation to a running instance before taking the
    /// profile lock. `true`: it was handed off and this process must exit.
    fn hand_off_notification_activation(&self) -> bool {
        false
    }

    /// Starts the platform's notification activation service, before the window exists
    /// (Windows: the COM class object for toast clicks).
    fn start_notification_activator(&self) {}

    /// Gives the notification activator a way to raise the window. Call once, after it loaded.
    fn watch_notification_activations(&self) {}

    /// What About and a report call a release install that updates itself.
    fn install_label(&self) -> &'static str;

    /// The system, as usage data names it (docs/adr/0026).
    fn analytics_os(&self) -> hyperbox_analytics::Os;

    /// A release install that updates itself, as usage data names it: the AppImage, the app
    /// bundle from the DMG, the Setup.exe install.
    fn analytics_install(&self) -> hyperbox_analytics::Install;

    /// The path that starts Hyperbox from outside (the agents' command in Settings › AI). This
    /// binary unless the install has a better entry point; neither is on PATH for sure.
    fn executable(&self) -> String {
        std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "hyperbox".into())
    }

    /// Whether the system draws the app's menu bar (macOS): Main then makes the native menus.
    fn native_menu_bar(&self) -> bool {
        false
    }

    /// Who draws the top of the main window while the title bar is hidden.
    fn title_bar(&self) -> TitleBar {
        TitleBar::System
    }

    /// What a double click on the window's top edge does (`WindowChrome.qml`), where the app
    /// draws the title bar's place.
    fn title_bar_double_click(&self) -> TitleBarClick {
        TitleBarClick::Zoom
    }

    /// Where the app's maximize button is, in the window's logical pixels, so the system treats
    /// it as its own (Windows shows Snap Layouts over it). An empty rect while none shows.
    fn place_maximize_button(&self, _x: f64, _y: f64, _width: f64, _height: f64) {}

    /// Opens the window's system menu at a point in its logical pixels, where a right click on a
    /// title bar opens it (Windows and Wayland, where the app draws the title bar's place).
    fn show_window_menu(&self, _x: f64, _y: f64) {}

    /// Native changes to the main window after QML made it and before it shows.
    fn prepare_main_window(&self, _engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>) {}

    /// The main window's content moved under the title bar or out of it (its flags changed).
    fn title_bar_changed(&self) {}

    /// The menu word for a new message. macOS menus say "New Message", as Mail's File menu does.
    fn compose_word(&self) -> &'static str {
        "Compose"
    }

    /// Where an editor that needs a terminal (Vim, Nano) opens: a terminal program here.
    fn editor_terminal(&self) -> crate::text_editor::TerminalKind {
        crate::text_editor::TerminalKind::Emulator
    }

    /// Gives the calling thread the lowest priority for CPU and I/O: the mail and the window
    /// come first.
    fn lower_priority(&self) {}

    /// Gives the heap's free memory back to the system (`crate::memory`: at idle moments and
    /// after a burst, on the GUI thread), and says whether it did. glibc keeps it; other
    /// allocators give it back themselves.
    fn trim_heap(&self) -> bool {
        false
    }

    /// Gives back all the heap can when the system is short of memory.
    fn relieve_heap(&self) {
        self.trim_heap();
    }

    /// This process's memory in MB, as the system counts it for the person: the proportional
    /// set (PSS) on Linux, the physical footprint (what Activity Monitor shows) on macOS, the
    /// private working set (what Task Manager shows) on Windows. None where the system does not
    /// tell it.
    fn memory_mb(&self) -> Option<u64> {
        None
    }

    /// Calls `relieve` on the GUI thread when the system is short of memory, where it says so
    /// (macOS). Call once, after the QGuiApplication exists.
    fn watch_memory_pressure(&self, _relieve: extern "C" fn()) {}

    /// Makes the process one the system shows notifications for, in a run that has no Qt
    /// application (`--test-notification`). Call on the main thread.
    fn prepare_process(&self) {}

    /// How long the test notification command stays after it sent, where the system takes an
    /// app's notifications with it when it quits.
    fn notification_linger(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }

    /// Ends the app at the end of the quit flow (Main's `quitApp`, `Platform.quit` in QML):
    /// the windows close, the event loop ends and `main` does its last steps. Qt's own quit,
    /// unless the system brings that back as a new request (macOS).
    fn quit(&self) {
        crate::platform_qml::qobject::hyperbox_app_qt_quit();
    }

    /// The person kept working at the quit flow's question (or a draft could not be saved): a
    /// quit from the system that waits for the flow gets its answer, no.
    fn cancel_quit(&self) {}

    /// The event loop ended and the app's last steps ran; the process ends next. A quit from the
    /// system that waited for the flow gets its answer, yes.
    fn ended(&self) {}

    /// The system whose mail apps Hyperbox looks for accounts in (`hyperbox_migrate::scan`), or
    /// `None` where Hyperbox knows of none.
    fn mail_apps_platform(&self) -> Option<hyperbox_migrate::Platform> {
        None
    }
}

/// The platform this build runs on.
pub fn current() -> &'static dyn Platform {
    #[cfg(target_os = "linux")]
    return &linux::Linux;
    #[cfg(target_os = "macos")]
    return &macos::MacOS;
    #[cfg(windows)]
    return &windows::Windows;
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    return &other::QtDefaults;
}

/// Sets an environment variable that Qt or the C runtime reads (`QT_*`, `QSG_*`, `TZ`). On
/// Windows they read the C runtime's own copy of the environment (`getenv`), which
/// `std::env::set_var` does not change: Qt then saw none of the app's choices (it loaded its
/// Windows controls style, which the package does not have, and the window never opened). This
/// sets both there.
///
/// # Safety
/// Sets an environment variable: call it before any other thread starts.
pub unsafe fn set_qt_env(name: &str, value: impl AsRef<std::ffi::OsStr>) {
    let value = value.as_ref();
    // SAFETY: the caller promises that no other thread runs yet.
    unsafe { std::env::set_var(name, value) };
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        unsafe extern "C" {
            fn _wputenv_s(name: *const u16, value: *const u16) -> i32;
        }
        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
        let (name, value) = (wide(name.as_ref()), wide(value));
        // SAFETY: NUL-terminated strings; the caller promises that no other thread runs yet.
        unsafe { _wputenv_s(name.as_ptr(), value.as_ptr()) };
    }
}

/// Applies the platform's Qt choices. `HYPERBOX_PLATFORM_THEME=<plugin>` loads that theme plugin
/// in place of the platform's choice (for example `kde`). It wins over `QT_QPA_PLATFORMTHEME`,
/// which desktop setups often set for every Qt app.
///
/// # Safety
/// Sets environment variables: call it before any other thread starts.
pub unsafe fn configure_qt(platform: &dyn Platform) {
    let theme = std::env::var_os("HYPERBOX_PLATFORM_THEME")
        .or_else(|| platform.qt_platform_theme().map(Into::into));
    if let Some(theme) = theme {
        // SAFETY: the caller promises that no other thread runs yet.
        unsafe { set_qt_env("QT_QPA_PLATFORMTHEME", theme) };
    }
    // SAFETY: the caller promises that no other thread runs yet.
    unsafe { configure_controls_style(platform) };
}

/// Applies the platform's Qt Quick Controls style only (`hyperbox-bench`, which keeps Qt's own
/// platform theme). `QT_QUICK_CONTROLS_STYLE` wins.
///
/// # Safety
/// Sets an environment variable: call it before any other thread starts.
pub unsafe fn configure_controls_style(platform: &dyn Platform) {
    if let Some(style) = platform.quick_controls_style()
        && std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none()
    {
        // SAFETY: the caller promises that no other thread runs yet.
        unsafe { set_qt_env("QT_QUICK_CONTROLS_STYLE", style) };
    }
}
