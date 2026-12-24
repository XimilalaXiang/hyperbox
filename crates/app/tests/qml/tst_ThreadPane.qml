import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The thread pane beside the list and under it, on the demo engine
// with real keys and clicks: it closes with its button or F8, a closed pane reads nothing until a
// thread is opened, a selection shows its summary only in an open pane, and a layout chosen in
// Settings shows its pane.
Item {
    id: test
    width: 1600
    height: 900
    readonly property bool busy: driver.busy
    property real opened: -1
    readonly property var list: shell.listPane
    readonly property var view: list.listView
    readonly property var reader: shell.readerPane
    readonly property var threads: shell.threads
    TestEvent { id: input }
    QtObject { id: fakeWindow; signal closing(var event); function close() {} }
    Component.onCompleted: shell.compose.window = fakeWindow
    AppShell { id: shell; width: test.width; height: test.height }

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
    // The whole row shows in the list.
    function inView(index) {
        const item = row(index), y = item ? item.mapToItem(view, 0, 0).y : -1
        return y >= 0 && y + item.height <= view.height
    }
    property rect close
    function button(within, label) { return find(within, c => c.clicked !== undefined && c.text === label) }
    function sidebarRow(label) {
        return find(shell, c => c.clicked !== undefined && c.depth !== undefined && label.test(c.text))
    }
    function click(item, modifiers = Qt.NoModifier) {
        check(!!item, "a control to click")
        if (item) input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, modifiers, -1)
    }
    function key(value, modifiers = Qt.NoModifier) { input.keyClick(value, modifiers, -1) }
    function area(item) { return item.mapToItem(shell, 0, 0, item.width, item.height) }
    // The list has all the room beside the sidebar.
    function closed() {
        const at = area(list)
        check(!reader.visible && !shell.summaryPane.visible, "no pane")
        check(Math.abs(at.x + at.width - shell.width) <= 1 && Math.abs(at.y + at.height - shell.height) <= 1,
              "the list has the window: " + at)
    }
    // What the motion between two sizes of the list moves (ListMorph): its parts, where they are.
    function placesHold() {
        const at = list.places()
        const own = (item, name) => {
            const p = at.parts[name], q = item.mapToItem(list, 0, 0, item.width, item.height)
            check(!!p && p.x === q.x && p.y === q.y && p.width === q.width, name + " is at " + p + ", not " + q)
        }
        own(list.search, "search")
        check(!!at.parts.title && !!at.parts.view && !!at.parts.refresh, "the title and the buttons are parts")
        check(at.kind === "rows" && at.width === list.width && at.rowsHeight === view.height, "the rows' area")
        const shown = at.rows.find(r => r.index === 1), item = row(1)
        check(!!shown && Math.abs(at.top + shown.y - item.mapToItem(list, 0, 0).y) < 0.5, "a row is where it shows")
        check(at.rows.every(r => r.metaX > at.textX && r.metaX < at.width), "the time is at the row's end")
        check(at.rows.every(r => r.y < at.rowsHeight && r.y + r.height > 0), "only rows in view")
        return at
    }
    // The open mail's blocks, in order, and the toolbar's end group (ReaderMorph).
    function readerPlacesHold() {
        const at = reader.places()
        check(at.blocks.length > 1 && at.blocks.every((b, i) => i === 0 || b.y >= at.blocks[i - 1].y), "the blocks go down the page")
        check(at.blocks.some(b => b.trails.length > 0), "a message has its time at its end")
        check(at.blocks.every(b => b.trails.every(t => t.x > at.left && t.x < at.right)), "in the column")
        check(at.parts.more?.atEnd === true && at.parts.archive?.atEnd === false, "More is at the end, Archive at the start")
        return at
    }
    // The selection's bar, in the middle of the pane, or of the list when no pane is open.
    function barHolds() {
        const bar = area(shell.actionBar.contentItem), at = area(shell.paneOpen ? shell.summaryPane : list)
        return Math.abs(bar.x + bar.width / 2 - at.x - at.width / 2) <= 1 && bar.x >= at.x
    }
    property var before: null
    Connections { target: shell; function onReadingPaneRequested(value) { shell.readingPane = value } }

    StepDriver {
        id: driver
        timeout: 4000
        steps: [
            { what: "Right, with the newest thread", until: () => view.count > 8 && shell.thread !== null && list.visible && reader.visible,
              then: () => {
                  check(area(reader).x >= area(list).x + list.width - 1, "the pane is beside the list")
                  check(!button(reader.toolbar, "Back to list"), "no way back beside the list")
                  const more = area(button(reader.toolbar, "More actions")), full = area(button(reader.toolbar, "Full view"))
                  test.close = area(button(reader.toolbar, "Close pane"))
                  check(more.x < full.x && full.x < test.close.x && full.x - more.x === test.close.x - full.x, "More, Full view and Close, evenly at the end")
                  check(more.y === full.y && full.y === test.close.y, "on one line")
                  test.before = placesHold()
                  readerPlacesHold()
                  click(button(reader.toolbar, "Close pane"))
              } },
            { what: "the pane closes", until: () => !reader.visible,
              then: () => {
                  closed()
                  check(view.activeFocus, "the focus is in the list")
                  const now = placesHold()
                  check(now.parts.search.y < test.before.parts.search.y && now.parts.view.x > test.before.parts.view.x, "the header has its wide form")
                  check(now.rows.length > 0 && now.rows[0].metaX > test.before.rows[0].metaX, "the time goes with the list's end")
                  test.opened = shell.chosenThread
                  key(Qt.Key_Down)
                  key(Qt.Key_Down)
              } },
            { what: "the arrows move only the cursor", until: () => view.currentIndex === 2,
              then: () => {
                  check(!shell.paneOpen && shell.chosenThread === test.opened, "nothing opens and nothing is read")
                  test.opened = threads.threadId(2)
                  key(Qt.Key_Return)
              } },
            { what: "Enter opens the pane", until: () => reader.visible && shell.thread !== null,
              then: () => {
                  check(shell.currentThread === test.opened && shell.chosenThread === test.opened, "with the cursor's thread")
                  key(Qt.Key_F8)
              } },
            { what: "F8 closes it", until: () => !reader.visible, then: () => { closed(); click(row(1)) } },
            { what: "a click opens it", until: () => reader.visible && shell.currentThread === threads.threadId(1), then: () => key(Qt.Key_F8) },
            { what: "closed for a selection", until: () => !reader.visible,
              then: () => {
                  click(row(1), Qt.ControlModifier)
                  click(row(2), Qt.ControlModifier)
              } },
            { what: "a selection leaves the pane closed", until: () => threads.checkedCount === 2 && shell.actionBar.opened && barHolds(),
              then: () => {
                  closed()
                  key(Qt.Key_F8)
              } },
            { what: "an open pane has the summary", until: () => shell.summaryPane.visible && barHolds(),
              then: () => {
                  check(!!button(shell.summaryPane, "Full view"), "Full view is in every state of the pane")
                  const close = area(button(shell.summaryPane, "Close pane"))
                  check(close.x === test.close.x && close.y === test.close.y, "Close keeps its place")
                  click(button(shell.summaryPane, "Close pane"))
              } },
            { what: "it closes from the summary", until: () => !shell.summaryPane.visible && barHolds(),
              then: () => { closed(); check(threads.checkedCount === 2, "the selection stays"); threads.clearChecked() } },
            { what: "no selection", until: () => threads.checkedCount === 0 && !shell.actionBar.visible,
              then: () => {
                  check(!shell.paneOpen, "still closed")
                  view.currentIndex = 9
                  test.opened = threads.threadId(9)
                  view.forceActiveFocus()
              } },
            { what: "the cursor's thread is ready", until: () => shell.currentThread === test.opened && shell.thread !== null, then: () => key(Qt.Key_R) },
            { what: "Reply opens the pane, then its box", until: () => reader.visible && shell.compose.replying,
              then: () => {
                  check(shell.currentThread === test.opened, "the cursor's thread")
                  // After a scroll, Qt does not hold the current row in view by itself.
                  view.positionViewAtBeginning()
                  shell.chooseLayout("bottom")
              } },
            { what: "Bottom puts the pane under the list", until: () => shell.below && area(reader).y > area(list).y && inView(9),
              then: () => {
                  const at = area(reader), over = area(list)
                  check(Math.abs(at.y - over.y - over.height) <= 4 && at.x === over.x && Math.abs(at.width - over.width) <= 1, "under it, as wide: " + over + " " + at)
                  check(list.height >= list.minimumHeight && reader.height >= shell.belowMinimumHeight, "both have their least height")
                  check(shell.compose.replying && shell.currentThread === test.opened, "the reply is still open")
                  shell.compose.closeReply()
                  const divider = find(list, c => c.objectName === "listHeightResizer")
                  check(!!divider, "a divider")
                  test.opened = list.height
                  divider.forceActiveFocus()
                  key(Qt.Key_Down)
              } },
            { what: "Down on the divider makes the list higher", until: () => list.height > test.opened,
              then: () => key(Qt.Key_End) },
            { what: "the pane keeps its least height", until: () => list.height > test.opened + 100,
              then: () => {
                  check(reader.height >= shell.belowMinimumHeight && area(reader).y + reader.height <= shell.height + 1, "the pane is " + reader.height)
                  list.paneHeight = 0
                  click(button(reader.toolbar, "Close pane"))
              } },
            { what: "Bottom closes the same", until: () => !reader.visible, then: () => { closed(); key(Qt.Key_F8, Qt.ShiftModifier) } },
            { what: "Full view from a closed pane has the list", until: () => shell.fullView && shell.page === 1,
              then: () => { closed(); key(Qt.Key_F8, Qt.ShiftModifier) } },
            { what: "back to a closed pane", until: () => !shell.fullView, then: () => { closed(); key(Qt.Key_F8, Qt.ShiftModifier) } },
            { what: "Full view again", until: () => shell.fullView, then: () => key(Qt.Key_F8) },
            { what: "F8 shows the thread in full view", until: () => shell.page === 2 && reader.visible, then: () => key(Qt.Key_F8) },
            { what: "and the list again", until: () => shell.page === 1 && list.visible, then: () => shell.chooseLayout("bottom") },
            { what: "a layout chosen turns full view off and opens the pane", until: () => !shell.fullView && shell.paneOpen && reader.visible && list.visible,
              then: () => shell.height = 420 },
            { what: "a low window shows one page", until: () => shell.paged && !shell.fullView, then: () => shell.height = test.height },
            { what: "both panes again", until: () => list.visible && reader.visible, then: () => shell.chooseLayout("right") },
            { what: "all closed", until: () => shell.beside && !shell.toast.visible && !shell.actionBar.visible }
        ]
    }
}
