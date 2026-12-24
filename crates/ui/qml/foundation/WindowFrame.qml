pragma Singleton
import QtQuick

// The window buttons where the app draws them (Windows and Linux, with the title bar hidden): they
// sit at the window's top-right corner, in the header of the pane there, so that header keeps their
// width free at its end. 0 where the system draws them (macOS, a tiling desktop). The app's Main
// sets it.
QtObject {
    property real buttonsRoom: 0
}
