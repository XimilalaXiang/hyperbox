import QtQuick
import Hyperbox
import Hyperbox.Ui

// The mail shell beside the app rail, wired as Main.qml wires them (sidebar.md direction B), for
// tests that drive the shell without the whole window. Set the size on this item: the shell's
// width class follows it.
Item {
    id: root
    readonly property alias shell: shell
    readonly property alias rail: rail
    property alias calendarPending: shell.calendarPending

    AppRail {
        id: rail
        z: 1
        visible: shell.railShown
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
        mailCount: shell.sidebarTotal
        countUnread: shell.countUnread
        accounts: shell.singleAccount ? [] : shell.sidebarAccounts
        scopeIndex: shell.scopeIndex
        panelShown: shell.panelShown
        contextEnabled: shell.mailContentActive
        onMailRequested: reason => shell.chooseMail(reason)
        onCalendarRequested: reason => shell.calendarRequested(reason)
        onScopeRequested: index => shell.chooseAccount(index)
        onMoreRequested: button => shell.openGlobalMore(button, null)
        onSettingsRequested: reason => shell.openSettings(reason)
        onToggleRequested: reason => shell.toggleSidebar(reason)
    }
    AppShell {
        id: shell
        anchors { fill: parent; leftMargin: rail.visible ? Theme.railWidth : 0 }
        appRail: rail
        frameWidth: root.width
        commandCenter: commands
    }
    CommandCenter { id: commands; sources: shell.commandSources; keysEnabled: shell.paletteKeys }
}
