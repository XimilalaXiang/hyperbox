#pragma once

class QQmlApplicationEngine;

// The native half of a main window whose content runs in the title bar's place (WindowChrome.qml).
// Each system has one file for it: window_chrome_macos.mm, window_chrome_windows.cpp and
// window_chrome_linux.cpp. All calls run on the GUI thread.

// Keeps the engine's main window and makes the system's part of its frame. Call before the
// window shows.
void hyperbox_app_window_chrome_follow(QQmlApplicationEngine &engine);
// The main window's flags changed: the title bar went or came back.
void hyperbox_app_window_chrome_apply();
// Windows, Linux: opens the system's menu for the window (Move, Maximize, Close) at a point in the
// window's logical pixels, as a right click on a title bar does. Wayland opens it at the pointer;
// X11 has no request for it.
void hyperbox_app_window_chrome_menu(double x, double y);

// macOS: what a double click on the title bar does, from System Settings › Desktop & Dock:
// 0 nothing, 1 zoom, 2 minimize.
int hyperbox_app_title_bar_double_click();

// Windows: where the QML maximize button is, in the window's logical pixels; an empty rect while
// none shows.
void hyperbox_app_window_chrome_maximize_button(double x, double y, double width, double height);

// Linux: whether the window is on a desktop (Wayland or X11), not on one of Qt's test platforms.
bool hyperbox_app_window_on_desktop();
