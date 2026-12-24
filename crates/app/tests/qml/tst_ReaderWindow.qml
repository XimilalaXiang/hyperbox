import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A thread in a window of its own, with real clicks and keys: "Open
// in new window" of a row's menu opens the right-clicked thread and not the open one, and the
// reader's More opens the open one; the same thread twice is one window. The window keeps its
// thread while the main window goes to another thread and mailbox. Its keys, bar and menus act on
// its thread alone, a reply opens in a compose window, and Esc closes it. An archive there closes
// it, also with the menu still open, and its Undo is in the main window; so does a delete. A
// draft's row has no menu.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var windows: shell.readerWindows
    readonly property var view: shell.listPane.listView
    readonly property var actions: shell.readerActions
    readonly property var compose: shell.compose
    property real open: -1
    property real other: -1
    property real newest: -1
    property bool starred: false
    property string subject: ""
    property var win: null
    property var second: null
    property int closed: 0
    property string sender: ""

    TestEvent { id: input }
    AppShell {
        id: shell
        anchors.fill: parent
        onReaderWindowClosed: test.closed++
        onSenderSearchRequested: address => test.sender = address
    }

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        for (const child of item.children) {
            const found = find(child, match)
            if (found) return found
        }
        return null
    }
    function button(item, name) { return find(item, c => c.clicked !== undefined && (c.text === name || c.Accessible.name === name)) }
    function row(id) { return find(view, c => c.model?.threadId === id && c.subject !== undefined) }
    function choice(menu, id) {
        if (!menu.visible) return null
        for (let i = 0; i < menu.count; i++)
            if (menu.itemAt(i).entry?.id === id) return menu.itemAt(i)
        return null
    }
    function click(item, which = Qt.LeftButton) { input.mouseClick(item, item.width / 2, item.height / 2, which, Qt.NoModifier, -1) }
    function key(k, modifiers = Qt.NoModifier) { input.keyClick(k, modifiers, -1) }
    function ready(w) { return !!w?.pane?.thread && w.actions.current !== null && w.active }
    function shows(w, thread) { return w.threadId === thread && w.pane.thread !== null && w.pane.reader.shown === thread }
    function starredIn(messages) { return messages.some(m => m.starred) }

    StepDriver {
        id: driver
        windows: test.windows.concat(compose.windows)
        timeout: 4000
        steps: [
            { what: "the list", until: () => shell.thread !== null && view.count > 3, then: () => compose.newMessageTo("lina@example.com") },
            { what: "a new draft", until: () => compose.sheet.opened, then: () => {
                compose.sheet.bodyEditor.insert(0, "Later")
                compose.popOut(compose.sheet)
            } },
            { what: "it has a window", until: () => compose.windows.length === 1 && compose.windows[0].visible, then: () => {
                compose.windows[0].close()
                shell.go(-1, "drafts", "")
            } },
            { what: "the drafts", until: () => shell.draftsView && view.itemAtIndex(0)?.model.status === "draft", then: () => {
                click(view.itemAtIndex(0), Qt.RightButton)
                check(!actions.menu.visible, "a draft's row has no menu")
                shell.go(-1, "inbox", "")
            } },
            { what: "a thread is open", until: () => shell.mailbox === "inbox" && shell.thread !== null && view.count > 3, then: () => {
                test.open = shell.currentThread
                test.other = shell.threads.threadId(2)
                test.subject = shell.rowHeader(test.other).subject
                click(row(test.other), Qt.RightButton)
            } },
            { what: "a row's menu has the entry", until: () => choice(actions.menu, "openWindow"),
              then: () => click(choice(actions.menu, "openWindow")) },
            { what: "the window shows the right-clicked thread", until: () => ready(test.win = test.windows[0] ?? null), then: () => {
                check(shows(win, test.other) && win.title === test.subject, "it shows that thread, and its subject is the title: " + win.title)
                check(win.transientParent === null, "it is a window of its own")
                check(shell.currentThread === test.open, "the main window keeps its thread")
                test.newest = win.pane.messages[win.pane.messages.length - 1].id
                shell.openThreadWindow(test.other)
                check(test.windows.length === 1, "the same thread is one window")
                // The main window goes to another thread and another mailbox.
                view.currentIndex = 1
                shell.go(-1, "sent", "")
            } },
            { what: "the main window is in Sent", until: () => shell.mailbox === "sent" && !shell.threads.folderLoading, then: () => {
                check(ready(win) && shows(win, test.other) && win.pane.messages.length > 0, "the window keeps its thread")
                test.starred = starredIn(win.pane.messages)
                key(Qt.Key_S)
            } },
            { what: "S in the window stars its thread", until: () => starredIn(win.pane.messages) !== test.starred, then: () => {
                key(Qt.Key_Equal, Qt.ControlModifier)
                check(win.pane.stack.textZoom > 1 && shell.messageStack.textZoom === 1, "its zoom is its own: " + win.pane.stack.textZoom)
                // The reader has the whole window: its files are narrow under its own least width.
                check(!win.pane.stack.narrowFiles, "a window of the default size has files side by side")
                win.pane.stack.imagesFrom = ["news@example.com"]
                check(shell.messageStack.imagesFrom[0] === "news@example.com", "images always shown from a sender show in the main window too")
                win.width = win.minimumWidth
            } },
            { what: "a narrow window has one file per row", until: () => win.pane.stack.narrowFiles,
              then: () => click(win.pane.toolbar.moreButton) },
            { what: "More has its actions", until: () => choice(win.actions.menu, "star") || choice(win.actions.menu, "unstar"), then: () => {
                check(!choice(win.actions.menu, "openWindow") && !choice(win.actions.menu, "select"), "no second window and no Select there")
                check(win.actions.targets[0].id === test.other, "they act on its thread")
                click(choice(win.actions.menu, "fromSender"))
            } },
            { what: "All mail from … goes to the main window", until: () => test.sender !== "" && !win.actions.menusOpen,
              then: () => click(button(win.pane, "Reply")) },
            { what: "Reply opens a compose window", until: () => compose.windows.length === 1 && compose.windows[0].visible, then: () => {
                check(compose.windows[0].state.message === test.newest && compose.windows[0].state.thread === test.other, "it answers the window's thread")
                check(!compose.replying && !compose.sheet.visible, "and not in the main window")
                compose.windows[0].close()
            } },
            { what: "the inbox again", until: () => compose.windows.length === 0, then: () => shell.go(-1, "inbox", "") },
            { what: "the inbox shows a thread", until: () => shell.thread !== null && shell.currentThread !== test.other && shell.mailbox === "inbox", then: () => {
                test.open = shell.currentThread
                shell.openThreadWindow(test.other)
            } },
            { what: "the window has the focus", until: () => win.active, then: () => key(Qt.Key_Escape) },
            { what: "Esc closes the window", until: () => test.closed === 1 && test.windows.length === 0,
              then: () => click(shell.readerPane.toolbar.moreButton) },
            { what: "the reader's More has the entry", until: () => choice(actions.menu, "openWindow"),
              then: () => click(choice(actions.menu, "openWindow")) },
            { what: "it opens the open thread", until: () => ready(test.windows[0]), then: () => {
                check(shows(test.windows[0], test.open), "the reader's thread")
                shell.openThreadWindow(test.other)
            } },
            { what: "two windows", until: () => test.windows.length === 2 && ready(test.windows[1]), then: () => {
                test.second = test.windows[1]
                click(second.pane.toolbar.moreButton)
            } },
            // The menu is still open as its Archive closes the window.
            { what: "Archive in its menu", until: () => choice(second.actions.menu, "archive"),
              then: () => click(choice(second.actions.menu, "archive")) },
            { what: "the archived thread's window closes", until: () => test.closed === 2 && shell.threads.rowOf(test.other) < 0, then: () => {
                check(test.windows.length === 1 && shows(test.windows[0], test.open), "the other window stays")
                check(shell.threads.rowOf(test.open) >= 0, "and its thread too")
                check(shell.toast.visible && shell.toast.action === "Undo", "the main window offers Undo")
                shell.toast.actionClicked()
            } },
            { what: "Undo brings the thread back", until: () => shell.threads.rowOf(test.other) >= 0, then: () => test.windows[0].close() },
            { what: "the window's own close", until: () => test.closed === 3 && test.windows.length === 0,
              then: () => { shell.openThreadWindow(test.open); click(row(test.open), Qt.RightButton) } },
            { what: "the menu of a window that closes", until: () => ready(test.windows[0]), then: () => {
                actions.dismiss()
                click(test.windows[0].pane.toolbar.moreButton)
            } },
            { what: "a close under an open menu", until: () => test.windows[0].actions.menu.opened, then: () => test.windows[0].close() },
            { what: "nothing is left", until: () => test.closed === 4 && test.windows.length === 0, then: () => {
                shell.threads.toggleChecked(0)
                shell.threads.toggleChecked(1)
                click(row(shell.threads.threadId(0)), Qt.RightButton)
            } },
            { what: "a selection of two has no entry", until: () => choice(actions.menu, "clear"), then: () => {
                check(!choice(actions.menu, "openWindow"), "no Open in new window for two threads")
                actions.dismiss()
                shell.threads.clearChecked()
                shell.openThreadWindow(test.open)
            } },
            { what: "Delete in a window", until: () => ready(test.windows[0]), then: () => key(Qt.Key_Delete) },
            { what: "the deleted thread's window closes",
              until: () => test.closed === 5 && test.windows.length === 0 && shell.threads.rowOf(test.open) < 0 },
        ]
    }
}
