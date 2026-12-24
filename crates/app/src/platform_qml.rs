//! `Platform`: a QML singleton with the operating system's choices, read from
//! [`crate::platform::current`], so QML never asks `Qt.platform.os` for them. `Qt.platform.os`
//! stays for the windowing system only (a saved window position on Wayland, the offscreen test
//! platform).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("quit.h");
        /// Qt's own quit: what `Qt.quit()` does.
        pub fn hyperbox_app_qt_quit();
        /// Ends the event loop when a component of `engine` fails to load (`quit.cpp`).
        pub fn hyperbox_app_exit_on_failed_load(engine: Pin<&mut QQmlApplicationEngine>);
        include!("graphics.h");
        /// Ends the event loop when Qt cannot start the main window's graphics (`graphics.cpp`).
        pub fn hyperbox_app_exit_on_failed_graphics(
            engine: Pin<&mut QQmlApplicationEngine>,
            exit_code: i32,
        );
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// The system draws the app's menu bar (macOS): Main makes MacMenuBar.
        #[qproperty(bool, native_menu_bar, READ, CONSTANT, cxx_name = "nativeMenuBar")]
        /// The window's content can run in the title bar's place (`platform::TitleBar`; not
        /// where the desktop decides): WindowChrome then makes the title bar's work the app's.
        #[qproperty(
            bool,
            content_under_title_bar,
            READ,
            CONSTANT,
            cxx_name = "contentUnderTitleBar"
        )]
        /// The app draws the window buttons at the window's top-right corner while its content
        /// runs under the title bar (Windows, Linux): Main shows WindowButtons.
        #[qproperty(
            bool,
            app_window_buttons,
            READ,
            CONSTANT,
            cxx_name = "appWindowButtons"
        )]
        /// The app draws the window's frame too while it draws the title bar's place (Linux):
        /// the window's flags take the system's away, and Main shows WindowEdge.
        #[qproperty(bool, app_window_frame, READ, CONSTANT, cxx_name = "appWindowFrame")]
        /// The menu word for a new message: "Compose", or "New Message" where the system's
        /// menus say so.
        #[qproperty(QString, compose_word, READ, CONSTANT, cxx_name = "composeWord")]
        /// The system's name for reports ("Fedora Linux 43", "macOS 26.1").
        #[qproperty(QString, system_name, READ, CONSTANT, cxx_name = "systemName")]
        /// What About calls a release install that updates itself ("AppImage", "macOS app").
        #[qproperty(QString, install_label, READ, CONSTANT, cxx_name = "installLabel")]
        /// The person chooses whether the tray item shows (the macOS menu bar).
        #[qproperty(bool, tray_optional, READ, CONSTANT, cxx_name = "trayOptional")]
        /// The app can leave the Dock and live in its menu bar item (macOS): Settings › General
        /// asks where it shows.
        #[qproperty(bool, dock_optional, READ, CONSTANT, cxx_name = "dockOptional")]
        /// The person chooses whether closing the main window quits Hyperbox (Settings ›
        /// General); where not, a closed window leaves the app running (macOS).
        #[qproperty(bool, close_can_quit, READ, CONSTANT, cxx_name = "closeCanQuit")]
        type Platform = super::PlatformRust;

        /// Ends the app at the end of the quit flow (Main's `quitApp`). In place of `Qt.quit()`:
        /// on macOS that goes through the system, which asks Hyperbox to quit again while it
        /// waits for the flow's answer, and the app never ended from a hidden start.
        #[qinvokable]
        fn quit(self: &Platform);
        /// The quit flow did not end the app (the person kept working at its question): a quit
        /// from the system that waits for the flow gets its answer, no.
        #[qinvokable]
        #[cxx_name = "cancelQuit"]
        fn cancel_quit(self: &Platform);
        /// Shows Hyperbox where the person chose: "dockAndMenuBar", "dock" or "menuBar" (the
        /// Dock only while a window is open). An unknown name changes nothing.
        #[qinvokable]
        #[cxx_name = "setPresence"]
        fn set_presence(self: &Platform, presence: &QString);
        /// The main window's flags changed: its content moved under the title bar or out of it.
        #[qinvokable]
        #[cxx_name = "titleBarChanged"]
        fn title_bar_changed(self: &Platform);
        /// What a double click on the window's top edge does: "zoom", "minimize" or "none".
        #[qinvokable]
        #[cxx_name = "titleBarDoubleClick"]
        fn title_bar_double_click(self: &Platform) -> QString;
        /// Where the app's maximize button is, in the window's logical pixels (an empty rect
        /// while none shows): Windows shows Snap Layouts over it.
        #[qinvokable]
        #[cxx_name = "placeMaximizeButton"]
        fn place_maximize_button(self: &Platform, x: f64, y: f64, width: f64, height: f64);
        /// Opens the window's system menu at a point in the window (a right click on the top
        /// edge, Windows and Wayland).
        #[qinvokable]
        #[cxx_name = "showWindowMenu"]
        fn show_window_menu(self: &Platform, x: f64, y: f64);
    }
}

use cxx_qt_lib::QString;

use crate::platform::TitleBar;

pub struct PlatformRust {
    native_menu_bar: bool,
    content_under_title_bar: bool,
    app_window_buttons: bool,
    app_window_frame: bool,
    compose_word: QString,
    system_name: QString,
    install_label: QString,
    tray_optional: bool,
    dock_optional: bool,
    close_can_quit: bool,
}

impl qobject::Platform {
    fn quit(&self) {
        crate::platform::current().quit();
    }

    fn cancel_quit(&self) {
        crate::platform::current().cancel_quit();
    }

    fn set_presence(&self, presence: &QString) {
        if let Some(presence) = crate::platform::Presence::parse(&presence.to_string()) {
            crate::platform::current().set_presence(presence);
        }
    }

    fn title_bar_changed(&self) {
        crate::platform::current().title_bar_changed();
    }

    fn place_maximize_button(&self, x: f64, y: f64, width: f64, height: f64) {
        crate::platform::current().place_maximize_button(x, y, width, height);
    }

    fn show_window_menu(&self, x: f64, y: f64) {
        crate::platform::current().show_window_menu(x, y);
    }

    fn title_bar_double_click(&self) -> QString {
        use crate::platform::TitleBarClick;
        QString::from(match crate::platform::current().title_bar_double_click() {
            TitleBarClick::Nothing => "none",
            TitleBarClick::Zoom => "zoom",
            TitleBarClick::Minimize => "minimize",
        })
    }
}

impl Default for PlatformRust {
    fn default() -> Self {
        let platform = crate::platform::current();
        let title_bar = platform.title_bar();
        Self {
            native_menu_bar: platform.native_menu_bar(),
            content_under_title_bar: title_bar != TitleBar::System,
            app_window_buttons: matches!(title_bar, TitleBar::AppButtons | TitleBar::AppFrame),
            app_window_frame: title_bar == TitleBar::AppFrame,
            compose_word: QString::from(platform.compose_word()),
            system_name: QString::from(hyperbox_desktop::info::os_name().as_str()),
            install_label: QString::from(platform.install_label()),
            tray_optional: platform.tray_optional(),
            dock_optional: platform.dock_optional(),
            close_can_quit: platform.close_can_quit(),
        }
    }
}
