import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Select all and Select unread from the command palette and the selection menu, on the demo engine
// with real keys and clicks. The palette holds the focus while they run, so they do not depend on
// the list's focus; the list takes it after, so the next keys act on the selection. Neither shows
// when it could select nothing, nor in Drafts and the Outbox, whose rows have no checks.
Item {
    id: test
    readonly property bool busy: driver.busy
    property var marked: []
    property var unread: []
    readonly property var view: shell.listPane.listView
    readonly property var threads: shell.threads
    readonly property var actions: shell.readerActions
    readonly property var box: commands.commandPalette
    property var archived: ({})
    TestEvent { id: input }
    Connections {
        target: MailService
        function onThreadMenuReady(id, json) { archived[id] = JSON.parse(json)?.inInbox === false }
    }
    QtObject { id: fakeWindow; signal closing(var event); function close() {} }
    Component.onCompleted: shell.compose.window = fakeWindow
    AppShell { id: shell; anchors.fill: parent; commandCenter: commands }
    CommandCenter { id: commands; sources: shell.commandSources; keysEnabled: shell.paletteKeys }

    function key(value, modifiers = Qt.NoModifier) { input.keyClick(value, modifiers, -1) }
    function check(ok, detail) { if (!ok) console.error("FAIL: " + detail) }
    function selected() { return JSON.parse(threads.selectionJson).ids.slice().sort() }
    function same(a, b) { return JSON.stringify(a.slice().sort()) === JSON.stringify(b.slice().sort()) }
    function offered(id) { return box.items.filter(i => i.id === id).length }
    function type(text) { for (const c of text) input.keyClickChar(c, Qt.NoModifier, -1) }
    function menuItem(id) {
        for (let i = 0; actions.menu.visible && i < actions.menu.count; i++)
            if (actions.menu.itemAt(i).entry?.id === id) return actions.menu.itemAt(i)
        return null
    }

    StepDriver {
        id: driver
        interval: 40
        timeout: 3000
        steps: [
            { what: "list ready", until: () => view.count > 8 && shell.currentThread >= 0 && shell.thread !== null,
              then: () => {
                  marked = [threads.threadId(4), threads.threadId(6)]
                  for (const id of marked) MailService.setUnread(id, true)
              } },
            { what: "three threads are unread", until: () => threads.unreadRows === 3, then: () => {
                unread = marked.concat([threads.threadId(1)])
                // Not in the unread ones: Select unread must replace it.
                threads.toggleChecked(2)
                shell.listPane.search.input.forceActiveFocus()
                commands.open()
            } },
            { what: "the palette offers both, once", until: () => box.opened && actions.paletteItems.some(i => i.id === "clear"), then: () => {
                check(offered("selectAll") === 1 && offered("selectUnread") === 1, "offered " + offered("selectAll") + " and " + offered("selectUnread"))
                type("select unread")
                check(box.items.length === 1 && box.items[0].id === "selectUnread", "one match")
                key(Qt.Key_Return)
            } },
            { what: "Select unread replaces the selection", until: () => !box.visible && threads.checkedCount === 3, then: () => {
                check(same(selected(), unread), "the unread threads: " + selected())
                check(shell.actionBar.contentItem.Accessible.name === "3 selected", "the bar counts three")
                check(view.activeFocus, "the list has the focus")
                MailService.setUnread(marked[0], false)
            } },
            { what: "a thread read after that stays selected", until: () => threads.unreadRows === 2, then: () => {
                check(same(selected(), unread), "still the three: " + selected())
                commands.open()
            } },
            { what: "the palette opens again", until: () => box.opened, then: () => { type("select all"); key(Qt.Key_Return) } },
            { what: "Select all selects every thread", until: () => !box.visible && threads.checkedCount === view.count, then: () => {
                actions.showSelection(shell.actionBar.contentItem)
            } },
            { what: "the selection menu has Select unread", until: () => menuItem("selectUnread"), then: () => {
                const item = menuItem("selectUnread")
                input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
            } },
            { what: "it leaves the unread threads", until: () => !actions.menu.visible && threads.checkedCount === 2, then: () => {
                unread = selected()
                key(Qt.Key_E)
            } },
            { what: "E archives them", until: () => threads.checkedCount === 0 && unread.every(id => threads.rowOf(id) < 0) && shell.toast.visible, then: () => {
                check(shell.toast.message === "Archived 2 threads", "toast: " + shell.toast.message)
                check(threads.unreadRows === 0, "no unread row is left: " + threads.unreadRows)
            } },
            // The rows leave before the store has the archive.
            { what: "the store archived them", until: () => { for (const id of unread) MailService.requestThreadMenu(id); return unread.every(id => archived[id]) },
              then: () => key(Qt.Key_Z) },
            { what: "Z brings them back", until: () => unread.every(id => threads.rowOf(id) >= 0), then: () => {
                for (const id of unread) MailService.setUnread(id, false)
            } },
            { what: "all read", until: () => threads.unreadRows === 0, then: () => { threads.toggleChecked(2); commands.open() } },
            { what: "no unread thread: no Select unread", until: () => box.opened && actions.paletteItems.some(i => i.id === "clear"), then: () => {
                check(offered("selectAll") === 1 && offered("selectUnread") === 0, "only Select all")
                check(threads.checkedCount === 1, "the selection stays")
                key(Qt.Key_Escape)
            } },
            { what: "write a draft", until: () => !box.visible, then: () => { threads.clearChecked(); view.forceActiveFocus(); key(Qt.Key_C) } },
            { what: "the composer", until: () => shell.compose.sheet.visible, then: () => {
                type("mina@example.com")
                shell.compose.sheet.close()
            } },
            { what: "to Drafts", until: () => !shell.compose.sheet.visible, then: () => shell.go(-1, "drafts", "") },
            { what: "Drafts has a row", until: () => shell.draftsView && view.count > 0, then: () => commands.open() },
            { what: "Drafts has neither", until: () => box.opened, then: () => {
                check(offered("search") === 1 && offered("selectAll") === 0 && offered("selectUnread") === 0, "no selection in Drafts")
                key(Qt.Key_Escape)
            } },
            // The toast would stay open past the end of the test.
            { what: "dismiss the toast", until: () => !box.visible, then: () => shell.toast.dismiss() },
            { what: "the toast is gone", until: () => !shell.toast.visible }
        ]
    }
}
