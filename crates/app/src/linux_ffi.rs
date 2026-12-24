//! The C++ side of the Linux platform module (`platform::linux`): the main window's frame while
//! the app draws it (`cpp/window_chrome_linux.cpp`). This file is in `src/` and not under `platform/`
//! because the cxx-qt build wants every bridge file of a crate in one folder (QTBUG-93443);
//! `platform/linux.rs` declares it with a `#[path]`.

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("window_chrome.h");
        fn hyperbox_app_window_on_desktop() -> bool;
        fn hyperbox_app_window_chrome_follow(engine: Pin<&mut QQmlApplicationEngine>);
        fn hyperbox_app_window_chrome_apply();
        fn hyperbox_app_window_chrome_menu(x: f64, y: f64);
    }
}
