import QtQuick
import QtTest
import Hyperbox.Ui
import "support"

// Run by crates/app/tests/qml.rs. The mail list slice, with real clicks, keys and the pointer:
// - ReaderToolbar and SelectionBar `place`: Move to Inbox outside the Inbox, Delete forever in Trash;
//   a click on them sends archiveClicked and deleteClicked.
// - A disabled Button shows its `tooltip` on hover; SelectionBar's blocked Move shows its reason at
//   once on showMoveReason() (the V key).
// - The palette list stops at 420 px and scrolls; the bottom fade shows while more is below, the
//   top fade once scrolled; Down keeps the active item in view.
// - ComposeSheet's From is an inline Select: a click on another account sends fromChanged(address).
Item {
    id: test
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function key(k) {
        events.keyClick(k, Qt.NoModifier, -1)
    }
    function find(item, pred) {
        if (pred(item)) return item
        for (const child of item.children) {
            const found = find(child, pred)
            if (found) return found
        }
        return null
    }
    function button(root, text) {
        return find(root, i => i.clicked !== undefined && i.text === text && i.visible)
    }
    function click(item) {
        events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function tooltipOf(control) {
        // Made by a Loader the first time the button wants it; null before.
        return Array.from(control.data).map(d => d.item).find(d => d?.delay !== undefined && d.text !== undefined) ?? null
    }
    TestEvent { id: events }

    property var log: []

    Column {
        x: 20
        y: 20
        width: 900
        spacing: 8
        ReaderToolbar {
            id: toolbar
            width: 900
            place: "trash"
            onArchiveClicked: test.log.push("archive")
            onDeleteClicked: test.log.push("delete")
        }
        SelectionBar {
            id: bar
            width: 900
            count: 3
            place: "folder"
            moveBlocked: "Pick threads from one account to move them."
            onMoveClicked: test.log.push("move")
        }
    }

    CommandPalette {
        id: palette
        groups: [{ title: "Folders", items: Array.from({ length: 30 }, (_, i) => ({ label: "Folder " + (i + 1), icon: "folder" })) }]
    }

    ComposeSheet {
        id: sheet
        accounts: [{ name: "Gmail", address: "me@example.com", tone: 1 }, { name: "Work", address: "work@example.com", tone: 3 }]
        fromAddress: "me@example.com"
        onFromChanged: address => {
            test.log.push("from " + address)
            fromAddress = address
        }
    }

    StepDriver {
        id: driver
        timeout: 3000
        steps: [
            { what: "the bars are laid out", until: () => toolbar.width > 0 && test.button(toolbar, "Move to Inbox") !== null,
              then: () => {
                  check(test.button(toolbar, "Delete forever") !== null, "in Trash, Delete reads Delete forever")
                  test.click(test.button(toolbar, "Move to Inbox"))
                  test.click(test.button(toolbar, "Delete forever"))
                  check(test.log.join() === "archive,delete", "the renamed buttons send archiveClicked and deleteClicked; got " + test.log)
                  check(test.button(bar, "Move to Inbox") !== null && test.button(bar, "Delete") !== null, "a folder: Move to Inbox; Delete stays")
                  const move = test.button(bar, "Move")
                  check(!move.enabled, "a blocked Move is disabled")
                  test.click(move)
                  check(test.log.length === 2, "a click on the disabled Move does nothing")
                  events.mouseMove(move, move.width / 2, move.height / 2, -1, Qt.NoButton, Qt.NoModifier)
              } },
            { what: "hover shows the disabled Move's reason", until: () => test.tooltipOf(test.button(bar, "Move"))?.opened ?? false,
              then: () => {
                  const tip = test.tooltipOf(test.button(bar, "Move"))
                  check(tip.text === "Pick threads from one account to move them." && tip.kbd === "", "the tooltip gives the reason, with no key")
                  events.mouseMove(test, 5, 700, -1, Qt.NoButton, Qt.NoModifier)
              } },
            { what: "the pointer leaves", until: () => !test.tooltipOf(test.button(bar, "Move")).visible,
              then: () => {
                  bar.showMoveReason()
                  check(test.tooltipOf(test.button(bar, "Move")).delay === 0, "V shows the reason at once")
              } },
            { what: "V shows the reason", until: () => test.tooltipOf(test.button(bar, "Move"))?.opened ?? false,
              then: () => {
                  bar.moveReasonShown = false
                  palette.open()
              } },
            { what: "the palette opens", until: () => palette.opened,
              then: () => {
                  const scroller = test.find(palette.contentItem, i => i.contentY !== undefined && i.atYEnd !== undefined)
                  test.scroller = scroller
                  check(scroller.height === 420, "the list stops at 420 px; got " + scroller.height)
                  const fades = Array.from(scroller.children).filter(c => c.gradient).sort((a, b) => a.y - b.y)
                  test.fades = fades
                  check(fades.length === 2 && !fades[0].visible && fades[1].visible, "at the top: only the bottom fade; " + fades[0].visible + fades[1].visible + " y " + scroller.contentY + " h " + scroller.contentHeight + " " + scroller.originY)
                  for (let i = 0; i < 14; i++) test.key(Qt.Key_Down)
              } },
            { what: "Down scrolls the active item into view", until: () => test.scroller.contentY > 0,
              then: () => {
                  const item = palette.itemAt(palette.activeIndex)
                  const y = item.mapToItem(test.scroller, 0, 0).y
                  check(y >= 0 && y + item.height <= test.scroller.height, "the active item is in view; at " + y)
                  check(test.fades[0].visible, "scrolled: the top fade shows")
                  palette.close()
              } },
            { what: "the palette closes", until: () => !palette.visible,
              then: () => sheet.open() },
            { what: "the sheet opens", until: () => sheet.opened,
              then: () => {
                  const from = test.find(sheet.contentItem, i => i.variant === "inline" && i.activated !== undefined)
                  test.from = from
                  check(from.current.label === "Gmail" && from.current.hint === "me@example.com", "From shows the account and its address")
                  test.click(from.trigger)
              } },
            { what: "the From list opens", until: () => test.from.list.opened,
              then: () => test.click(test.from.list.contentItem.itemAtIndex(1)) },
            { what: "a click picks Work", until: () => !test.from.list.visible,
              then: () => {
                  check(test.log[test.log.length - 1] === "from work@example.com", "fromChanged(work@example.com); got " + test.log)
                  check(test.from.current.label === "Work", "From shows Work")
                  sheet.close()
              } },
        ]
    }
    property var scroller
    property var fades
    property var from
}
