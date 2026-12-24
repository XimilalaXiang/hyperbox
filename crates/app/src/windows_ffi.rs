//! The C++ side of the Windows platform module (`platform::windows`): the notification-area icon
//! and the taskbar button's badge (`cpp/taskbar.cpp`), and the main window's frame while the app
//! draws the window buttons (`cpp/window_chrome_windows.cpp`). This file is in `src/` and not under
//! `platform/` because the cxx-qt build wants every bridge file of a crate in one folder
//! (QTBUG-93443); `platform/windows.rs` declares it with a `#[path]`.

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("taskbar.h");
        fn hyperbox_app_tray_start(
            open: &QString,
            compose: &QString,
            quit: &QString,
            action: fn(u8),
        ) -> bool;
        fn hyperbox_app_tray_show(glyph: &[u8], tip: &QString);
        fn hyperbox_app_taskbar_follow(engine: Pin<&mut QQmlApplicationEngine>);
        fn hyperbox_app_taskbar_badge(count: u32, label: &QString);
        include!("window_chrome.h");
        fn hyperbox_app_window_chrome_follow(engine: Pin<&mut QQmlApplicationEngine>);
        fn hyperbox_app_window_chrome_apply();
        fn hyperbox_app_window_chrome_maximize_button(x: f64, y: f64, width: f64, height: f64);
        fn hyperbox_app_window_chrome_menu(x: f64, y: f64);
    }
}
