import QtQuick
import Qt.labs.platform as Native
import Hyperbox
import Hyperbox.Ui

// The native menu bar on macOS (Main.qml makes it there only): the app menu (About, Settings,
// Quit, which Cocoa places by their roles), File, Edit, View, Window and Help. The items call the
// window's own entry points, so a menu, the keyboard and the palette do the same thing. Edit's
// items forward to the focused text or web view of the window in front: a menu key equivalent fires
// before the key reaches the window, so without the forward Cmd+C would copy nothing. Menu titles
// follow the macOS convention of title case.
Native.MenuBar {
    id: bar
    required property var host

    // An item takes an action's first key; the KeyActions with `firstKeyInMenu` take the others.
    function firstKey(action) {
        return Keymap.sequences(action)[0] ?? ""
    }
    function editFocused(method) {
        const item = host.frontWindow().activeFocusItem
        if (item && typeof item[method] === "function") item[method]()
    }

    Native.Menu {
        title: qsTr("File")
        Native.MenuItem { text: qsTr("About Hyperbox"); role: Native.MenuItem.AboutRole; onTriggered: bar.host.openSettingsSection(qsTr("About")) }
        Native.MenuItem { text: qsTr("Settings…"); role: Native.MenuItem.PreferencesRole; shortcut: bar.firstKey("app.settings"); onTriggered: bar.host.toggleSettings() }
        Native.MenuItem { text: qsTr("Quit Hyperbox"); role: Native.MenuItem.QuitRole; shortcut: bar.firstKey("app.quit"); onTriggered: bar.host.requestQuit() }
        Native.MenuItem { text: qsTr("New Message"); shortcut: bar.firstKey("app.newMessage"); enabled: bar.host.mailReady; onTriggered: bar.host.composeFromLaunch() }
    }
    Native.Menu {
        title: qsTr("Edit")
        Native.MenuItem { text: qsTr("Undo"); shortcut: StandardKey.Undo; onTriggered: bar.editFocused("undo") }
        Native.MenuItem { text: qsTr("Redo"); shortcut: StandardKey.Redo; onTriggered: bar.editFocused("redo") }
        Native.MenuSeparator {}
        Native.MenuItem { text: qsTr("Cut"); shortcut: StandardKey.Cut; onTriggered: bar.editFocused("cut") }
        Native.MenuItem { text: qsTr("Copy"); shortcut: StandardKey.Copy; onTriggered: bar.editFocused("copy") }
        Native.MenuItem { text: qsTr("Paste"); shortcut: StandardKey.Paste; onTriggered: bar.editFocused("paste") }
        Native.MenuItem { text: qsTr("Select All"); shortcut: StandardKey.SelectAll; onTriggered: bar.editFocused("selectAll") }
    }
    Native.Menu {
        title: qsTr("View")
        Native.MenuItem { text: qsTr("Mail"); enabled: bar.host.mailReady; onTriggered: bar.host.showWorkspaceFromMenu(false) }
        Native.MenuItem { text: qsTr("Calendar"); enabled: bar.host.mailReady; onTriggered: bar.host.showWorkspaceFromMenu(true) }
        Native.MenuSeparator {}
        Native.MenuItem { text: qsTr("Command Palette"); shortcut: bar.firstKey("app.commandPalette"); enabled: bar.host.mailReady; onTriggered: bar.host.openPalette() }
        Native.MenuItem { text: qsTr("Toggle Sidebar"); enabled: bar.host.mailReady; onTriggered: bar.host.toggleNavigation() }
    }
    Native.Menu {
        title: qsTr("Window")
        Native.MenuItem { text: qsTr("Minimize"); shortcut: bar.firstKey("app.minimize"); onTriggered: bar.host.frontWindow().showMinimized() }
        Native.MenuItem {
            text: qsTr("Zoom")
            onTriggered: {
                const front = bar.host.frontWindow()
                if (front.visibility === Window.Maximized) front.showNormal()
                else front.showMaximized()
            }
        }
    }
    Native.Menu {
        title: qsTr("Help")
        Native.MenuItem { text: qsTr("Keyboard Shortcuts"); enabled: bar.host.mailReady; onTriggered: bar.host.openShortcuts("app_menu") }
        Native.MenuItem { text: qsTr("Report a Problem"); onTriggered: Qt.openUrlExternally(AppInfo.reportUrl) }
        Native.MenuItem { text: qsTr("Hyperbox Website"); onTriggered: Qt.openUrlExternally("https://hyperbox.email") }
    }
}
