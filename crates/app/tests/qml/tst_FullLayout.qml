import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Full view on the demo engine with real keys and clicks: from the
// pane's button and Shift F8, the list takes the reader's place beside the sidebar, a thread takes
// the list's, Previous and Next walk the threads, archive and a mailbox go back to the list.
Item {
    id: test
    width: 1600
    height: 900
    readonly property bool busy: driver.busy
    property real opened: -1
    property point at
    readonly property var list: shell.listPane
    readonly property var view: list.listView
    readonly property var reader: shell.readerPane
    readonly property var threads: shell.threads
    TestEvent { id: input }
    QtObject { id: fakeWindow; signal closing(var event); function close() {} }
    Component.onCompleted: shell.compose.window = fakeWindow
    AppShell { id: shell; width: test.width; height: test.height; onReadingPaneRequested: v => readingPane = v }

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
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
    function button(within, label) { return find(within, c => c.clicked !== undefined && c.text === label) }
    function sidebarRow(label) {
        return find(shell, c => c.clicked !== undefined && c.depth !== undefined && label.test(c.text))
    }
    function click(item, modifiers = Qt.NoModifier) {
        check(!!item, "a control to click")
        if (item) input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, modifiers, -1)
    }
    // A command of the palette.
    function run(id) {
        const command = shell.paneItems().find(c => c.id === id)
        check(!!command, "the palette has " + id)
        command?.run()
    }
    function key(value, modifiers = Qt.NoModifier) { input.keyClick(value, modifiers, -1) }
    // One page beside the sidebar, up to the window's end.
    function onlyPage(page) {
        check((page === 1) === list.visible && (page === 2) === reader.visible, "only page " + page + " shows")
        const shown = page === 1 ? list : reader
        const start = shown.mapToItem(shell, 0, 0).x
        check(start >= Theme.sidebarWidth && Math.abs(start + shown.width - shell.width) <= 1,
              "page " + page + " is beside the sidebar, from " + start + " to " + (start + shown.width))
    }

    StepDriver {
        id: driver
        timeout: 4000
        steps: [
            { what: "Right: the list and the newest thread", until: () => view.count > 8 && shell.thread !== null && list.visible && reader.visible,
              then: () => {
                  check(!list.wide, "a list beside the reader has the search under its title")
                  list.search.text = "in"
                  list.search.text = ""
                  test.opened = shell.currentThread
                  click(button(reader.toolbar, "Full view"))
              } },
            { what: "the thread takes the list's place", until: () => shell.page === 2 && reader.visible && !list.visible,
              then: () => {
                  onlyPage(2)
                  check(shell.currentThread === test.opened, "the same thread")
                  check(!!button(reader.toolbar, "Exit full view") && !button(reader.toolbar, "Close pane"), "the button turns it off")
                  key(Qt.Key_Escape)
              } },
            { what: "Esc shows the list", until: () => shell.page === 1 && list.visible && !!row(0),
              then: () => {
                  onlyPage(1)
                  check(list.wide, "the list is wide")
                  const search = list.search.mapToItem(list, 0, 0)
                  check(search.y < 20 && list.search.width <= 360, "the search is in the title's line, at " + search.y)
                  check(shell.widthClass === "expanded", "the window class stays")
                  view.forceActiveFocus()
                  key(Qt.Key_Down)
                  key(Qt.Key_Down)
              } },
            { what: "the arrows move the cursor", until: () => view.currentIndex === 2,
              then: () => {
                  check(shell.page === 1 && shell.chosenThread === -1, "the cursor opens and reads nothing")
                  test.opened = threads.threadId(2)
                  key(Qt.Key_Return)
              } },
            { what: "Enter shows the thread in the list's place", until: () => shell.page === 2 && shell.thread !== null,
              then: () => {
                  onlyPage(2)
                  check(shell.currentThread === test.opened && shell.chosenThread === test.opened, "the cursor's thread is open")
                  check(!!button(reader.toolbar, "Back to list"), "a way back")
                  click(button(reader.toolbar, "Next thread"))
              } },
            { what: "Next", until: () => shell.currentThread === threads.threadId(3) && shell.page === 2,
              then: () => { click(button(reader.toolbar, "Previous thread")); click(button(reader.toolbar, "Previous thread")) } },
            { what: "Previous", until: () => shell.currentThread === threads.threadId(1) && shell.page === 2,
              then: () => click(button(reader.toolbar, "Previous thread")) },
            { what: "the newest thread has no Previous", until: () => view.currentIndex === 0,
              then: () => {
                  check(!button(reader.toolbar, "Previous thread").enabled, "Previous is off")
                  check(button(reader.toolbar, "Next thread").enabled, "Next is on")
                  key(Qt.Key_Escape)
              } },
            { what: "Esc goes back to the list", until: () => shell.page === 1 && list.visible,
              then: () => {
                  onlyPage(1)
                  check(view.activeFocus && view.currentIndex === 0, "the focus is on the thread's row")
                  click(row(2))
              } },
            { what: "a click opens a thread", until: () => shell.page === 2 && shell.thread !== null && shell.currentThread === test.opened,
              then: () => key(Qt.Key_E) },
            { what: "archive goes back to the list", until: () => shell.page === 1 && threads.rowOf(test.opened) < 0,
              then: () => {
                  check(view.currentIndex === 2, "the cursor is on the next row, got " + view.currentIndex)
                  shell.toast.dismiss()
                  test.opened = threads.threadId(2)
                  // Reply from the list page shows the thread first.
                  key(Qt.Key_R)
              } },
            { what: "Reply opens the thread, then its box", until: () => shell.page === 2 && shell.compose.replying,
              then: () => {
                  check(shell.currentThread === test.opened, "the cursor's thread")
                  shell.compose.closeReply()
              } },
            { what: "the box is closed", until: () => !shell.compose.replying, then: () => click(sidebarRow(/^Starred/)) },
            { what: "a mailbox shows its list", until: () => shell.mailbox === "starred" && shell.page === 1,
              then: () => {
                  onlyPage(1)
                  shell.go(-1, "inbox", "")
              } },
            { what: "the inbox again", until: () => shell.mailbox === "inbox" && !!row(2),
              then: () => {
                  click(row(1), Qt.ControlModifier)
                  click(row(2), Qt.ControlModifier)
              } },
            { what: "a selection has only its bar", until: () => threads.checkedCount === 2 && shell.actionBar.opened,
              then: () => {
                  check(!shell.summaryPane.visible && shell.page === 1, "no summary takes the list's place")
                  test.opened = threads.threadId(1)
                  click(row(1))
              } },
            { what: "a click opens one of them", until: () => shell.page === 2 && shell.thread !== null && !shell.actionBar.visible,
              then: () => click(button(reader.toolbar, "Next thread")) },
            { what: "Next in a selection", until: () => shell.currentThread === threads.threadId(2) && shell.page === 2,
              then: () => {
                  check(threads.checkedCount === 2, "the checks stay")
                  click(button(reader.toolbar, "Back to list"))
              } },
            { what: "back to the selection", until: () => shell.page === 1 && shell.actionBar.opened,
              then: () => { threads.clearChecked(); click(row(1)) } },
            { what: "a thread is open", until: () => shell.page === 2 && shell.thread !== null,
              then: () => { test.opened = shell.currentThread; key(Qt.Key_F8, Qt.ShiftModifier) } },
            { what: "the pane has the thread", until: () => list.visible && reader.visible,
              then: () => {
                  check(shell.currentThread === test.opened, "the same thread")
                  check(!button(reader.toolbar, "Next thread") && !button(reader.toolbar, "Back to list"), "no page buttons beside the list")
                  key(Qt.Key_F8, Qt.ShiftModifier)
              } },
            { what: "Full keeps it too", until: () => shell.page === 2 && reader.visible && !list.visible,
              then: () => { check(shell.currentThread === test.opened, "the same thread"); run("toggleFullView") } },
            { what: "the palette ends full view", until: () => !shell.fullView && list.visible && reader.visible,
              then: () => run("layoutBottom") },
            { what: "the palette puts the thread below the list", until: () => shell.readingPane === "bottom" && reader.mapToItem(shell, 0, 0).y > list.height / 2,
              then: () => run("togglePane") },
            { what: "the palette closes the pane", until: () => !shell.paneOpen && list.visible && !reader.visible,
              then: () => run("layoutRight") },
            { what: "a layout opens the pane", until: () => shell.readingPane === "right" && shell.paneOpen && reader.visible,
              then: () => key(Qt.Key_F8) },
            { what: "F8 closes it", until: () => !shell.paneOpen && !reader.visible && !!row(8),
              then: () => {
                  // The first click opens the pane, and the rows move under the second one.
                  test.opened = threads.threadId(8)
                  test.at = row(8).mapToItem(shell, row(8).width / 4, row(8).height / 2)
                  input.mouseClick(shell, test.at.x, test.at.y, Qt.LeftButton, Qt.NoModifier, -1)
              } },
            { what: "the first click of a double click opens the thread", until: () => shell.paneOpen && reader.visible && !list.wide && shell.currentThread === test.opened && !!row(8),
              then: () => {
                  const now = row(8).mapToItem(shell, 0, 0).y
                  check(test.at.y < now || test.at.y > now + row(8).height, "another row is under the pointer now")
                  input.mouseClick(shell, test.at.x, test.at.y, Qt.LeftButton, Qt.NoModifier, -1)
                  check(shell.currentThread === test.opened, "the second click opens no other thread")
                  shell.toast.dismiss()
              } },
            { what: "all closed", until: () => !shell.toast.visible && !shell.actionBar.visible }
        ]
    }
}
