import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The width classes on the real app window (Main.qml) in
// the demo (the Hyperbox UI README "Layout"): expanded shows the sidebar, the list and the
// reader; medium the rail, the list and the reader, with L opening the sidebar over the list;
// compact one page at a time. A change of class keeps the open thread; real keys and clicks
// push and pop the compact pages, and archive on the reader page goes back to the list.
Item {
    id: test
    readonly property bool busy: driver.busy
    property real opened: -1
    property real archived: -1

    // The capture driver owns another window. Close the fixture's window first so
    // the demo tray and Outbox cannot intercept the driver's final quit.
    onBusyChanged: if (!busy) {
        if (shell) shell.compose.quitting = true
        main.close()
    }
    Main { id: main }
    TestEvent { id: input }

    // AppShell, in its Loader inside the theme stage.
    property var shell: null
    function findShell() {
        const loader = find(main.contentItem, c => c.item?.listPane !== undefined && c.item?.compose !== undefined)
        return loader ? loader.item : null
    }
    readonly property var list: shell ? shell.listPane : null
    readonly property var reader: shell ? shell.readerPane : null

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function find(item, predicate) {
        if (!item || !item.visible) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const result = find(child, predicate)
            if (result) return result
        }
        return null
    }
    function findAny(item, predicate) {
        if (!item) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const result = findAny(child, predicate)
            if (result) return result
        }
        return null
    }
    function button(within, label) {
        return find(within, c => c.clicked !== undefined && c.text === label)
    }
    function click(item) {
        check(item !== null, "a control to click")
        if (item) input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function key(value, modifiers = Qt.NoModifier) {
        main.requestActivate()
        input.keyClick(value, modifiers, -1)
    }
    function row(index) {
        return find(list.listView, c => c.model?.threadId === shell.threads.threadId(index) && c.subject !== undefined)
    }
    // Only the page's panes show, and each one fills the window: the Mailboxes page beside the rail.
    function onlyPage(page) {
        const sidebar = find(shell, c => c.fill === true && c.mailboxActivated !== undefined)
        check((page === 0) === (sidebar !== null), "the Mailboxes page shows only on page 0")
        check((page === 1) === list.visible, "the list shows only on page 1")
        check((page === 2) === reader.visible, "the reader shows only on page 2")
        const shown = page === 0 ? sidebar : page === 1 ? list : reader
        const room = main.width - (page === 0 ? Theme.railWidth : 0)
        if (shown) check(Math.abs(shown.width - room) <= 1, "page " + page + " fills the window (" + shown.width + ")")
    }

    // Each step waits until `until` holds (at most 5 s), then runs `then`.
    StepDriver {
        id: driver
        windows: [main]
        steps: [
            { what: "the inbox opens its newest thread", until: () => (shell = shell ?? findShell()) !== null && main.visible && shell.thread !== null,
              then: () => {
                  check(main.minimumWidth === Theme.widthCompact, "the window's least width is width-compact")
                  main.width = 1600
              } },
            { what: "expanded at 1600 px", until: () => shell.widthClass === "expanded" && findAny(shell, c => c.mailboxActivated !== undefined)?.opacity === 1,
              then: () => {
                  check(list.visible && reader.visible, "the list and the reader show")
                  const docked = findAny(shell, c => c.mailboxActivated !== undefined)
                  check(docked !== null && !docked.fill && docked.width === Theme.sidebarWidth, "the sidebar docks")
                  test.opened = shell.currentThread
                  main.width = 1240
              } },
            // Docked, under rail + sidebar + list-width-min + reader-width-min (1288 px): the list
            // and the reader go tight, and the reader ends inside the window.
            { what: "expanded at 1240 px", until: () => shell.widthClass === "expanded" && shell.width === 1240 - Theme.railWidth,
              then: () => {
                  check(shell.tight, "the docked layout is tight under 1288 px")
                  const end = reader.mapToItem(shell, reader.width, 0).x
                  check(end <= shell.width, "the reader ends inside the window, at " + end + " of " + shell.width)
                  check(reader.width >= Theme.readerWidthTight && list.width >= Theme.listWidthTight, "tight widths at least")
                  main.width = 1000
              } },
            { what: "medium at 1000 px", until: () => shell.widthClass === "medium" && !shell.docked,
              then: () => {
                  check(list.visible && reader.visible, "the list and the reader show")
                  check(reader.width >= Theme.readerWidthTight && list.width >= Theme.listWidthTight, "tight widths at least")
                  check(reader.readerPad === 24, "the reader padding is 24 px under 1024 px")
                  list.listView.forceActiveFocus()
                  key(Qt.Key_L)
              } },
            { what: "L opens the sidebar over the list", until: () => shell.sidebarOverlay.opened,
              then: () => key(Qt.Key_Escape) },
            { what: "Esc closes the overlay", until: () => !shell.sidebarOverlay.visible,
              then: () => main.width = 600 },
            { what: "compact at 600 px shows the list: nobody opened the thread",
              until: () => shell.widthClass === "compact" && shell.page === 1,
              then: () => {
                  onlyPage(1)
                  main.width = 1000
              } },
            { what: "medium again", until: () => shell.widthClass === "medium" && list.visible && reader.visible && !!row(0),
              then: () => click(row(0)) },
            { what: "the person opened the thread", until: () => shell.chosenThread === test.opened,
              then: () => main.width = 600 },
            { what: "compact at 600 px then keeps the open thread on the reader page",
              until: () => shell.widthClass === "compact" && shell.page === 2,
              then: () => {
                  onlyPage(2)
                  check(shell.currentThread === test.opened, "the same thread stays open")
                  check(button(reader.toolbar, qsTr("Back to list")) !== null, "the reader toolbar has a back button")
                  key(Qt.Key_Escape)
              } },
            { what: "Esc goes back to the list", until: () => shell.page === 1 && list.visible,
              then: () => {
                  onlyPage(1)
                  check(shell.currentThread === test.opened, "the cursor stays on the thread")
                  click(button(list, qsTr("Mailboxes")))
              } },
            { what: "the back button goes to Mailboxes", until: () => shell.page === 0,
              then: () => {
                  onlyPage(0)
                  click(find(shell, c => c.clicked !== undefined && c.depth !== undefined && /Inbox/.test(c.text)))
              } },
            { what: "a mailbox pushes the list", until: () => shell.page === 1 && list.listView.count > 3,
              then: () => {
                  onlyPage(1)
                  click(row(2))
              } },
            { what: "a click on a row pushes the reader", until: () => shell.page === 2 && shell.thread !== null,
              then: () => {
                  onlyPage(2)
                  check(shell.currentThread === shell.threads.threadId(2), "the clicked thread opens")
                  key(Qt.Key_Left, Qt.AltModifier)
              } },
            { what: "Alt Left goes back", until: () => shell.page === 1,
              then: () => {
                  check(list.listView.activeFocus, "the focus goes back to the list")
                  key(Qt.Key_Down)
                  key(Qt.Key_Return)
              } },
            { what: "Enter pushes the reader", until: () => shell.page === 2 && shell.currentThread === shell.threads.threadId(3),
              then: () => click(button(reader.toolbar, qsTr("Back to list"))) },
            { what: "the toolbar's back button goes back", until: () => shell.page === 1,
              then: () => {
                  key(Qt.Key_Return)
              } },
            { what: "the reader page again", until: () => shell.page === 2 && shell.thread !== null,
              then: () => {
                  test.opened = shell.currentThread
                  main.width = 1600
              } },
            { what: "back to expanded keeps the thread", until: () => shell.widthClass === "expanded",
              then: () => {
                  check(list.visible && reader.visible, "the list and the reader show")
                  check(shell.currentThread === test.opened, "the same thread stays open")
                  main.width = 600
              } },
            { what: "compact again shows the reader page", until: () => shell.widthClass === "compact" && shell.page === 2,
              then: () => {
                  onlyPage(2)
                  test.archived = shell.currentThread
                  key(Qt.Key_E)
              } },
            { what: "archive goes back to the list, with Undo in a toast",
              until: () => shell.page === 1 && shell.threads.rowOf(test.archived) < 0 && shell.toast.visible,
              then: () => {
                  onlyPage(1)
                  shell.toast.close()
              } },
        ]
    }
}
