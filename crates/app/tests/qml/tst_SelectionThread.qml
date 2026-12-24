import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The open thread and the selection on the demo engine, with
// real keys and clicks: the reader's toolbar acts on the thread it shows and the bar on the
// checked ones; the thread that was open comes back when the checks clear; a compact window
// shows either the list with the bar or one thread, and the keys follow the page.
Item {
    id: test
    readonly property bool busy: driver.busy
    property real held: -1
    property real opened: -1
    property var checked: []
    readonly property var view: shell.listPane.listView
    readonly property var threads: shell.threads
    TestEvent { id: input }
    QtObject { id: fakeWindow; signal closing(var event); function close() {} }
    Component.onCompleted: shell.compose.window = fakeWindow
    AppShell { id: shell; width: test.width; height: test.height }

    function find(item, predicate) {
        if (!item || !item.visible) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const result = find(child, predicate)
            if (result) return result
        }
        return null
    }
    function row(index) {
        return find(view, c => c.model?.threadId === threads.threadId(index) && c.subject !== undefined)
    }
    function click(item, modifiers = Qt.NoModifier) {
        check(!!item, "a control to click")
        if (item) input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, modifiers, -1)
    }
    function toolbarButton(name) {
        return find(shell.readerPane, c => c.clicked !== undefined && (c.text === name || c.Accessible.name === name))
    }
    function key(value, modifiers = Qt.NoModifier) { input.keyClick(value, modifiers, -1) }
    function check(ok, detail) { if (!ok) console.error("FAIL: " + detail) }

    StepDriver {
        id: driver
        interval: 40
        timeout: 3000
        steps: [
            { what: "list ready", until: () => view.count > 8 && shell.currentThread >= 0 && shell.thread !== null,
              then: () => {
                  held = shell.currentThread
                  view.forceActiveFocus()
                  click(row(3), Qt.ControlModifier)
                  click(row(4), Qt.ControlModifier)
              } },
            { what: "two rows are checked", until: () => threads.checkedCount === 2 && shell.summaryPane.visible,
              then: () => {
                  key(Qt.Key_J)
                  key(Qt.Key_J)
              } },
            { what: "the cursor moved", until: () => view.currentIndex === threads.rowOf(held) + 2, then: () => key(Qt.Key_Escape) },
            { what: "Esc brings the open thread back", until: () => threads.checkedCount === 0 && !shell.actionBar.visible,
              then: () => {
                  check(shell.currentThread === held, "the reader shows the thread from before the checks")
                  click(row(3), Qt.ControlModifier)
                  click(row(4), Qt.ControlModifier)
              } },
            { what: "two rows are checked again", until: () => threads.checkedCount === 2 && shell.summaryPane.visible,
              then: () => {
                  checked = JSON.parse(threads.selectionJson).ids
                  opened = threads.threadId(3)
                  click(row(3))
              } },
            { what: "a click opens a checked thread", until: () => shell.currentThread === opened && !shell.summaryPane.visible
                  && shell.thread !== null && !!toolbarButton("Archive"),
              then: () => {
                  check(checked.includes(opened), "the open thread is one of the checked ones")
                  click(toolbarButton("Archive"))
              } },
            { what: "the toolbar archives only the open thread", until: () => threads.rowOf(opened) < 0,
              then: () => {
                  check(threads.checkedCount === 1, "the other check stays: " + threads.checkedCount)
                  check(threads.rowOf(checked.find(id => id !== opened)) >= 0, "the other checked thread stays")
                  threads.clearChecked()
                  shell.toast.dismiss()
              } },
            { what: "a compact window", until: () => threads.checkedCount === 0 && !shell.toast.visible,
              then: () => shell.width = 420 },
            { what: "the compact list", until: () => shell.compact, then: () => shell.showPage(1) },
            { what: "the list page", until: () => shell.page === 1 && !!row(1) && !!row(2),
              then: () => {
                  view.forceActiveFocus()
                  click(row(1), Qt.ControlModifier)
                  click(row(2), Qt.ControlModifier)
              } },
            { what: "the bar over the compact list", until: () => threads.checkedCount === 2 && shell.actionBar.opened,
              then: () => {
                  check(!shell.summaryPane.visible, "a compact window has no summary")
                  checked = JSON.parse(threads.selectionJson).ids
                  opened = threads.threadId(1)
                  click(row(1))
              } },
            { what: "the thread's page has no bar", until: () => shell.page === 2 && !shell.actionBar.visible && shell.thread !== null,
              then: () => {
                  check(shell.currentThread === opened && threads.checkedCount === 2, "the checks stay under the page")
                  key(Qt.Key_E)
              } },
            { what: "E archives the thread on the page", until: () => threads.rowOf(opened) < 0,
              then: () => {
                  check(threads.checkedCount === 1, "the key left the other check: " + threads.checkedCount)
                  if (shell.page === 2) key(Qt.Key_Escape)
              } },
            { what: "Esc goes back to the list and its bar", until: () => shell.page === 1 && shell.actionBar.opened,
              then: () => { threads.clearChecked(); shell.toast.dismiss() } },
            { what: "all closed", until: () => !shell.toast.visible && !shell.actionBar.visible }
        ]
    }
}
