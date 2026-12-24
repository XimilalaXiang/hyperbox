import QtQuick
import Hyperbox
import Hyperbox.Ui

// What Mail gives the command palette (CommandCenter): the actions of the open thread or the
// selection, a reply's booking links, then Mail's own actions and its folders. Also the Shortcuts
// artboard (?), which the sidebar More menu and the palette open.
Item {
    id: commands
    required property Item shell
    readonly property bool opened: shortcuts.visible
    // Ctrl K may open the palette: not over a compose sheet, whose editor uses Ctrl K for links.
    readonly property bool paletteKeys: shell.visible && shell.mailContentActive && !shell.compose.sheet.visible
    readonly property var sources: [thread, reply, page]

    // `via`: the path that opened it (? by default), for the usage count.
    function openShortcuts(via = "shortcut") {
        Analytics.count("shortcuts_sheet", via)
        shortcuts.open()
    }

    KeyAction { action: "workspace.shortcuts"; enabled: commands.paletteKeys; onActivated: commands.openShortcuts() }
    // On macOS the menu bar's Quit owns Ctrl Q (MacMenuBar); a second one here makes the key
    // ambiguous.
    KeyAction { action: "app.quit"; enabled: !Platform.nativeMenuBar && commands.shell.visible && commands.shell.mailContentActive; onActivated: if (commands.shell.compose.mayQuit()) commands.shell.compose.quit() }

    // The open thread's actions, or the selection's (artboard MultiSelectPalette): only the ones
    // that can run now.
    CommandSource {
        id: thread
        active: commands.shell.mailContentActive
        rank: 0
        prefix: commands.shell.selecting ? qsTr("%1 selected").arg(commands.shell.threads.checkedCount) : ""
        prepare: () => commands.shell.readerActions.preparePalette()
        groups: () => {
            const reader = commands.shell.readerActions
            return [{title: qsTr("Actions"), items: reader.paletteItems.map(item => Object.assign({}, item, {run: () => reader.runCurrent(item.id, "palette")}))}]
        }
    }
    // A reply gets booking links (booking.md "Entry points").
    CommandSource {
        id: reply
        active: commands.shell.mailContentActive && commands.shell.compose.replying
        rank: 0
        groups: () => {
            const compose = commands.shell.compose
            if (!BookingKit.loaded || !BookingKit.turnedOn) return []
            return [{title: qsTr("Reply"), items: BookingKit.eventTypes.filter(t => t.active)
                .map(t => ({id: "insertBooking:" + t.id, label: qsTr("Insert booking link: %1").arg(t.title), icon: "link", run: () => compose.insertBookingLink(t)}))
                .concat([{id: "shareTimes", label: qsTr("Share times…"), icon: "clock", run: () => compose.shareBookingTimes()}])}]
        }
    }
    CommandSource {
        id: page
        active: commands.shell.mailContentActive
        rank: 1
        placeholder: qsTr("Type a command, folder, or person")
        showShortcuts: via => commands.openShortcuts(via)
        groups: () => {
            const shell = commands.shell
            const select = []
            if (shell.canSelectAll) select.push({id: "selectAll", label: qsTr("Select all"), icon: "check-square", kbd: Keymap.hint("mail.selectAll"), run: () => shell.selectAll()})
            if (shell.canSelectUnread) select.push({id: "selectUnread", label: qsTr("Select unread"), icon: "check-square", run: () => shell.selectUnread()})
            const actions = [{id: "search", label: qsTr("Search"), icon: "search", kbd: Keymap.hint("workspace.search"), run: () => shell.listPane.search.input.forceActiveFocus()}]
                .concat(select)
                .concat(shell.folderGroupItems())
                .concat(shell.paneItems())
                .concat([{id: "shortcuts", label: qsTr("Keyboard shortcuts"), icon: "keyboard", kbd: Keymap.hint("workspace.shortcuts"), run: () => commands.openShortcuts("palette")}])
            const folders = [{id: "folder:-1:inbox:", label: qsTr("Unified Inbox"), icon: "inbox", run: () => shell.go(-1, "inbox", "")}]
            for (const a of shell.nav.accounts) {
                for (const row of a.rows) {
                    folders.push({id: "folder:" + a.id + ":" + row.key + ":" + row.folder, label: row.folder || row.label, hint: a.name,
                                  account: a.tone, icon: row.icon, run: () => shell.go(a.id, row.key, row.folder)})
                }
            }
            return [{title: qsTr("Mail"), items: actions}, {title: qsTr("Folders"), items: folders}]
        }
    }
    ShortcutSheet { id: shortcuts; objectName: "globalShortcutSheet"; replyAllFirst: commands.shell.compose.defaultReplyAll }
}
