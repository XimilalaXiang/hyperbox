import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A reply in the pane under the list: the row with Send stays at the
// pane's bottom while a long text scrolls, and the page follows the caret above it. Reply with the
// pane closed opens it. Closed while the person writes, the pane keeps the reply and its row says
// Draft. Closed while a send counts down, the pill goes over the list and counts on; Undo opens the
// pane with the reply as it was. A send that goes with the pane closed shows in the pill.
Item {
    id: test
    width: 1280
    height: 800
    readonly property bool busy: driver.busy
    // The host's own limit: the steps wait for a countdown.
    readonly property int timeout: 60000
    readonly property var compose: shell.compose
    readonly property var reply: compose.replyEditor
    readonly property var toast: compose.toast
    readonly property var f: shell.readerPane.flickable
    readonly property var view: shell.listPane.listView
    property real key0: -1
    property real contentAt: 0
    TestEvent { id: input }
    Settings { id: composeFile; location: AppInfo.settingsFile; category: "compose" }
    AppShell { id: shell; width: test.width; height: test.height; readingPane: "bottom"; onReadingPaneRequested: v => readingPane = v }

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    function key(k, modifiers = Qt.NoModifier) { input.keyClick(k, modifiers, -1) }
    function type(text) { for (const c of text) input.keyClickChar(c, Qt.NoModifier, -1) }
    function find(item, predicate) {
        if (!item || !item.visible) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const result = find(child, predicate)
            if (result) return result
        }
        return null
    }
    function row() { return find(view, c => c.model?.threadId === shell.currentThread && c.subject !== undefined) }
    // `item`'s part of the reader's view, from its top.
    function inView(item, rect) {
        const r = item.mapToItem(f, rect ?? Qt.rect(0, 0, item.width, item.height))
        return { top: r.y, bottom: r.y + r.height }
    }
    // The row with Send is at the pane's bottom edge.
    function checkFoot(what) {
        const foot = inView(reply.foot)
        check(Math.abs(foot.bottom - f.height) <= 1, what + ": the row with Send ends at " + foot.bottom + " of " + f.height)
    }
    function checkCaret(what) {
        const line = inView(reply.editor, reply.editor.cursorRectangle)
        check(line.top >= 0 && line.bottom <= inView(reply.foot).top, what + ": the caret's line is at " + line.top + " to " + line.bottom)
    }

    StepDriver {
        id: driver
        timeout: 15000
        steps: [
            { what: "the thread in the bottom pane", until: () => shell.thread !== null && compose.message >= 0 && view.count > 4 && driver.waited > 600,
              then: () => {
                  composeFile.setValue("undoSend", 5)
                  view.forceActiveFocus()
                  key(Qt.Key_F8)
              } },
            { what: "F8 closes the pane", until: () => !shell.paneOpen, then: () => key(Qt.Key_R) },
            { what: "Reply opens the pane, then its box", until: () => shell.paneOpen && compose.replying && reply.editor.activeFocus && driver.waited > 1000,
              then: () => {
                  check(shell.readingPane === "bottom", "the pane under the list")
                  test.type("One")
                  for (let i = 0; i < 24; ++i) { key(Qt.Key_Return); test.type("line") }
              } },
            { what: "a long reply", until: () => reply.height > f.height && driver.waited > 400,
              then: () => {
                  test.checkFoot("at the end of the text")
                  test.checkCaret("typed")
                  key(Qt.Key_Home, Qt.ControlModifier)
              } },
            { what: "the caret at the start", until: () => reply.editor.cursorPosition === 0 && driver.waited > 200,
              then: () => {
                  test.checkFoot("at the start of the text")
                  test.checkCaret("Ctrl Home")
                  check(reply.footLift > 100, "the row with Send is over the text, by " + reply.footLift)
                  // Only the drawing moves: Send is there for a click.
                  const send = inView(reply.sendButton)
                  check(send.bottom <= f.height && send.top > f.height - 60, "Send is in view")
                  f.contentY = f.originY
              } },
            { what: "at the thread's top", until: () => driver.waited > 200,
              then: () => {
                  check(inView(reply.foot).top >= inView(reply.recipientEditor).bottom - 1, "the row with Send never covers the recipients")
                  key(Qt.Key_End, Qt.ControlModifier)
              } },
            { what: "the caret at the end", until: () => driver.waited > 200,
              then: () => {
                  test.checkCaret("Ctrl End")
                  test.type("!")
                  shell.closePane()
                  check(!shell.paneOpen, "the pane closes")
              } },
            { what: "the row says Draft", until: () => shell.listPane.replyDraftThreads[shell.currentThread] === true && !!row(),
              then: () => {
                  check(compose.replying && !compose.replyFocused, "the reply waits in the closed pane")
                  key(Qt.Key_F8)
              } },
            { what: "the pane is back with the reply", until: () => shell.paneOpen && driver.waited > 400,
              then: () => {
                  check(compose.replying && reply.editor.text.includes("!"), "the text as it was")
                  reply.editor.forceActiveFocus()
                  test.key0 = compose.replyState.key
                  key(Qt.Key_Return, Qt.ControlModifier)
              } },
            { what: "the pill counts down over the pane", until: () => toast.visible && toast.counting && compose.sends.recordFor(test.key0)?.outbox >= 0 && !compose.replying,
              then: () => {
                  check(toast.parent === shell.readerPane, "over the pane")
                  shell.closePane()
                  check(!shell.paneOpen, "the pane closes during the countdown")
              } },
            { what: "the pill is over the list", until: () => toast.parent === shell.listPane && driver.waited > 200,
              then: () => {
                  check(toast.visible && toast.counting && toast.action === "Undo", "it counts on, with Undo")
                  check(compose.sends.recordFor(test.key0)?.phase !== "sending", "nothing is sent early")
                  view.forceActiveFocus()
                  key(Qt.Key_Z)
              } },
            { what: "Undo opens the pane with the reply", until: () => shell.paneOpen && compose.replying && reply.editor.activeFocus && !toast.visible,
              then: () => {
                  check(reply.editor.text.includes("!"), "the text as it was")
                  test.key0 = compose.replyState.key
                  key(Qt.Key_Return, Qt.ControlModifier)
              } },
            { what: "it counts down again", until: () => toast.visible && toast.counting && !compose.replying, then: () => shell.closePane() },
            { what: "sent with the pane closed", until: () => toast.message.startsWith("Sent") && toast.parent === shell.listPane,
              then: () => check(!shell.paneOpen, "the pane stays closed") },
        ]
    }
}
