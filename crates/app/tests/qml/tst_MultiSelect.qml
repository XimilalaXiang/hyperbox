import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Multi-select on the demo engine with real keys and clicks
// (Hyperbox UI ActionBar README): X checks the cursor's row, Shift J and Shift K
// set a range from the anchor, Ctrl click toggles one row, the reader shows the summary and
// the floating bar archives the checked threads together; Enter and Esc follow the Esc order.
Item {
    id: test
    readonly property bool busy: driver.busy
    property int start: -1
    property var archived: []
    property real nextThread: -1
    readonly property var view: shell.listPane.listView
    readonly property var bar: shell.actionBar
    TestEvent { id: input }
    QtObject { id: fakeWindow; signal closing(var event); function close() {} }
    Component.onCompleted: shell.compose.window = fakeWindow
    AppShell { id: shell; anchors.fill: parent }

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
        return find(view, c => c.model?.threadId === shell.threads.threadId(index) && c.subject !== undefined)
    }
    function barButton(name) {
        return find(bar.contentItem, c => c.clicked !== undefined && c.text === name)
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
                  check(!bar.visible && !shell.summaryPane.visible, "no bar and no summary before a check")
                  start = view.currentIndex
                  view.forceActiveFocus()
                  key(Qt.Key_X)
              } },
            { what: "X checks the cursor's row", until: () => shell.threads.checkedCount === 1 && bar.opened,
              then: () => {
                  check(row(start).checked && row(start).multiselect, "the cursor's row is checked")
                  check(row(start + 1).multiselect && !row(start + 1).checked, "every row shows its checkbox")
                  check(shell.summaryPane.visible, "the reader shows the summary")
                  key(Qt.Key_J, Qt.ShiftModifier)
                  key(Qt.Key_J, Qt.ShiftModifier)
              } },
            { what: "Shift J extends the range", until: () => shell.threads.checkedCount === 3,
              then: () => {
                  check(view.currentIndex === start + 2, "the cursor moved with the range")
                  check(row(start + 2).focused, "the cursor is the outline")
                  key(Qt.Key_K, Qt.ShiftModifier)
              } },
            { what: "Shift K shrinks it", until: () => shell.threads.checkedCount === 2,
              then: () => {
                  check(!row(start + 2).checked && row(start + 1).checked, "the range ends at the cursor")
                  key(Qt.Key_J)
                  key(Qt.Key_J)
              } },
            { what: "J moves only the cursor", until: () => view.currentIndex === start + 3,
              then: () => {
                  check(shell.threads.checkedCount === 2 && shell.summaryPane.visible, "the checks and the summary stay")
                  const r = row(start + 5)
                  input.mouseClick(r, r.width / 2, r.height / 2, Qt.LeftButton, Qt.ControlModifier, -1)
              } },
            { what: "Ctrl click toggles one row", until: () => shell.threads.checkedCount === 3,
              then: () => {
                  check(row(start + 5).checked && view.currentIndex === start + 3, "Ctrl click keeps the cursor")
                  const title = find(shell.summaryPane, c => c.text === "3 threads selected")
                  check(!!title, "the summary counts three threads")
                  check(bar.contentItem.Accessible.name === "3 selected", "the bar counts three")
                  key(Qt.Key_Return)
              } },
            { what: "Enter opens the cursor's thread", until: () => !shell.summaryPane.visible && shell.thread !== null,
              then: () => {
                  check(shell.threads.checkedCount === 3 && bar.visible, "the checks and the bar stay")
                  key(Qt.Key_Escape)
              } },
            { what: "Esc goes back to the summary", until: () => shell.summaryPane.visible,
              then: () => {
                  check(shell.threads.checkedCount === 3, "the first Esc keeps the checks")
                  // Main sets this when Settings or the calendar covers the mail.
                  shell.workspaceActive = false
              } },
            { what: "the bar hides with the mail view", until: () => !bar.visible,
              then: () => {
                  check(shell.threads.checkedCount === 3, "the checks stay while the mail is away")
                  shell.workspaceActive = true
              } },
            { what: "the bar comes back with the mail", until: () => bar.opened,
              then: () => {
                  archived = JSON.parse(shell.threads.selectionJson).ids
                  nextThread = shell.threads.threadId(start + 3)
                  const archive = barButton("Archive")
                  check(!!archive && archive.enabled, "the bar has Archive")
                  input.mouseClick(archive, archive.width / 2, archive.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
              } },
            { what: "the bar archives the checked threads", until: () => shell.threads.checkedCount === 0
                  && archived.every(id => shell.threads.rowOf(id) < 0) && shell.toast.visible,
              then: () => {
                  check(shell.toast.message === "Archived 3 threads", "toast: " + shell.toast.message)
                  check(shell.currentThread === nextThread, "the thread that was open comes back")
                  check(!bar.visible && !shell.summaryPane.visible, "the bar and the summary leave")
                  key(Qt.Key_X)
              } },
            { what: "a new check", until: () => shell.threads.checkedCount === 1, then: () => key(Qt.Key_Escape) },
            { what: "Esc clears the checks", until: () => shell.threads.checkedCount === 0 && !bar.visible,
              then: () => check(!row(view.currentIndex).multiselect, "the checkboxes go") },
            // The toast would stay open past the end of the test.
            { what: "dismiss the toast", then: () => shell.toast.dismiss() },
            { what: "the toast is gone", until: () => !shell.toast.visible }
        ]
    }
}
