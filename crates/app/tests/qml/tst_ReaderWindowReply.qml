// env: HYPERBOX_DEMO_STATE=send-copy
import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A reply from a thread's own window, with the main window on
// another thread and then on the same one: the reply shows in that window from its launch, with
// its page, and the page stays at its end. Its synced copy adds no second message there, its reply
// bar comes back and answers it, and it stays while the window is open. Once no reader shows the
// thread, the card retires.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property int timeout: 60000

    readonly property var compose: shell.compose
    readonly property var sends: compose.sends
    readonly property var win: shell.readerWindows[0] ?? null
    readonly property var stack: win?.pane?.stack ?? null
    property real thread: -1
    property real other: -1
    property var card: null
    property string ids: ""

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    TestEvent { id: events }
    function key(k, modifiers) { events.keyClick(k, modifiers ?? Qt.NoModifier, -1) }
    function type(text) { for (const c of text) events.keyClickChar(c, Qt.NoModifier, -1) }
    function record() { return sends.records[0] ?? null }
    function copy() { return sends.copyOf(record()) }
    function outgoing(s) { return s?.outgoingCards[0] ?? null }
    function ready(c) { return !!c && c.visible && c.pageReady && c.height > 0 }
    function idsOf(list) { return list.map(m => m.id).join() }
    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        for (const child of item.children) {
            const found = find(child, match)
            if (found) return found
        }
        return null
    }
    function bar() { return find(win?.pane, c => c instanceof ReplyBar) }

    Settings { id: composeFile; location: AppInfo.settingsFile; category: "compose" }
    Item {
        width: 1280
        height: 800
        AppShell { id: shell; anchors.fill: parent }
    }

    StepDriver {
        id: driver
        windows: shell.readerWindows.concat(compose.windowPool)
        timeout: 15000
        steps: [
            { what: "the demo thread opens", until: () => shell.thread?.subject === "Flight change for Friday", then: () => {
                composeFile.setValue("undoSend", 0)
                test.thread = shell.currentThread
                shell.openThreadWindow(test.thread)
                key(Qt.Key_J)
            } },
            { what: "its window, and the main window on another thread",
              until: () => !!win?.pane?.thread && win.active && ready(stack.newestCard) && shell.thread !== null && shell.currentThread !== test.thread,
              then: () => {
                  test.other = shell.currentThread
                  test.ids = idsOf(win.pane.messages)
                  win.pane.flickable.contentY = Math.max(0, win.pane.flickable.contentHeight - win.pane.flickable.height)
                  key(Qt.Key_R)
              } },
            { what: "R opens a compose window", until: () => compose.windows[0]?.active === true && compose.windows[0].form.bodyEditor.activeFocus, then: () => {
                type("Booked the car for 9.")
                key(Qt.Key_Return, Qt.ControlModifier)
            } },
            { what: "the reply shows in the thread's window", until: () => ready(outgoing(stack)), then: () => {
                test.card = outgoing(stack)
                check(test.card.view.snippet.includes("Booked the car"), "it is the reply: " + test.card.view.snippet)
                check(shell.currentThread === test.other && !outgoing(shell.messageStack), "the main window keeps its thread, with no card")
            } },
            { what: "it left, and the reply bar answers it",
              until: () => record()?.shown === "delivered" && test.card.status === "time" && bar() !== null, then: () => {
                  check(bar().answered === stack.messageOf(test.card.target), "the bar answers the reply")
                  check(win.pane.flickable.atYEnd, "the page stays at its end")
                  MailService.retry()
              } },
            { what: "the copy syncs", until: () => copy() >= 0 && win.pane.thread.messages.some(m => m.id === copy()), then: () => {
                check(idsOf(win.pane.messages) === test.ids, "the copy is no second message: " + idsOf(win.pane.messages) + ", not " + test.ids)
                check(outgoing(stack) === test.card && stack.outgoingCards.length === 1, "the same card")
                check(test.card.copy?.id === copy(), "the card has the copy's view")
                shell.openThreadWindow(test.thread)
                shell.listPane.listView.currentIndex = shell.threads.rowOf(test.thread)
            } },
            { what: "the main window shows the thread too, with one card", until: () => shell.currentThread === test.thread && ready(outgoing(shell.messageStack)), then: () => {
                check(!shell.messages.some(m => m.id === copy()), "and no copy beside it")
                shell.listPane.listView.currentIndex = shell.threads.rowOf(test.other)
            } },
            { what: "the main window leaves it", until: () => shell.thread !== null && shell.currentThread === test.other, then: () => {
                sends.sync()
                check(sends.records.length === 1, "the card stays while the window shows the thread")
                win.close()
            } },
            { what: "the window closes: the card retires", until: () => shell.readerWindows.length === 0 && sends.records.length === 0 },
        ]
    }
}
