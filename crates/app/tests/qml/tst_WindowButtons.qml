import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The app's window buttons (Windows and Linux, title bar hidden) on the
// real app window (Main.qml) in the demo, with the title bar's work turned on as Windows has it:
// the headers keep their room, the glyphs sit on the reader toolbar's row, a click on each button
// minimizes, maximizes and restores, and a double click on a header's empty part maximizes the
// window. Windows' own input (its hit test, Snap Layouts) is
// `cpp/window_chrome_windows.cpp`'s, checked on Windows.
Item {
    id: test
    readonly property bool busy: driver.busy

    onBusyChanged: if (!busy) {
        if (shell) shell.compose.quitting = true
        main.close()
    }
    Main { id: main; width: 1400; height: 860 }

    property var shell: null
    function find(item, predicate) {
        if (!item || !item.visible) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const result = find(child, predicate)
            if (result) return result
        }
        return null
    }
    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    readonly property var chrome: main.contentItem.children.find(c => c.appButtons !== undefined) ?? null
    readonly property var buttons: main.contentItem.children.find(c => c.maximizeArea !== undefined) ?? null
    function button(label) {
        return find(buttons, c => c.clicked !== undefined && c.text === label)
    }
    TestEvent { id: events }
    function click(item) {
        events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    property real since: 0
    function settled(ms) {
        if (!since) since = Date.now()
        if (Date.now() - since < ms) return false
        since = 0
        return true
    }

    StepDriver {
        id: driver
        windows: [main]
        steps: [
            { what: "the inbox opens its newest thread",
              until: () => (shell = shell ?? find(main.contentItem, c => c.listPane !== undefined && c.compose !== undefined)) !== null
                  && main.visible && shell.thread !== null,
              then: () => {
                  check(chrome !== null && buttons !== null, "Main has its WindowChrome and WindowButtons")
                  check(!buttons.visible && WindowFrame.buttonsRoom === 0, "the desktop draws the title bar here: no buttons, no room")
                  chrome.active = true
                  chrome.appButtons = true
                  buttons.ghost = false
              } },
            { what: "the buttons show, and the reader keeps their room",
              until: () => buttons.visible && settled(300),
              then: () => {
                  check(WindowFrame.buttonsRoom === 3 * 46, "the headers keep three buttons' width: " + WindowFrame.buttonsRoom)
                  const more = shell.readerPane.toolbar.moreButton
                  const moreAt = more.mapToItem(main.contentItem, 0, 0)
                  check(moreAt.x + more.width <= buttons.x + buttons.inset, "More ends before the buttons")
                  const glyphs = buttons.center
                  const row = moreAt.y + more.height / 2
                  check(Math.abs(glyphs - row) <= 1, `the glyphs sit on the toolbar's row: ${glyphs} and ${row}`)
                  const area = buttons.maximizeArea
                  const maximize = button(qsTr("Maximize"))
                  const at = maximize.mapToItem(main.contentItem, 0, 0)
                  check(area.x === at.x && area.y === at.y && area.width === maximize.width, "Windows learns where the maximize button is")
                  // Windows only: Linux has ghost buttons, never the red.
                  const close = button(qsTr("Close"))
                  check(close.red, "close is red on Windows")
                  buttons.ghost = true
                  check(!close.red && WindowFrame.buttonsRoom === buttons.room && buttons.room < 3 * 46, "ghost buttons take less room, with no red")
                  buttons.ghost = false
                  click(maximize)
              } },
            { what: "Maximize maximizes the window",
              until: () => main.visibility === Window.Maximized && settled(300),
              then: () => {
                  check(button(qsTr("Restore down")) !== null, "the maximize button turns into Restore down")
                  click(button(qsTr("Restore down")))
              } },
            { what: "Restore down restores it",
              until: () => main.visibility === Window.Windowed && settled(300),
              then: () => {
                  // The reader header's empty middle, where no control is.
                  const bar = shell.readerPane.toolbar
                  const at = bar.mapToItem(main.contentItem, bar.width / 2, bar.height / 2)
                  check(!chrome.controlAt(at.x, at.y), "the header's middle is empty")
                  events.mouseDoubleClickSequence(main.contentItem, at.x, at.y, Qt.LeftButton, Qt.NoModifier, -1)
              } },
            { what: "a double click on the header maximizes the window",
              until: () => main.visibility === Window.Maximized && settled(300),
              then: () => main.showNormal() },
            { what: "the window is back",
              until: () => main.visibility === Window.Windowed && settled(300),
              then: () => click(button(qsTr("Minimize"))) },
            { what: "Minimize minimizes it",
              until: () => main.visibility === Window.Minimized,
              then: () => main.showNormal() },
            { what: "it shows again", until: () => main.visibility === Window.Windowed },
        ]
    }
}
