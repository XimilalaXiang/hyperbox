import QtCore
import QtQuick
import QtQuick.Templates as T
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Captures of the mail window in each layout (Settings › Appearance › Layout) on the real window
// (Main.qml) in the demo, in full
// view and with the pane closed. The out file's name picks the state, the theme, the style, the
// pane and the window size:
//   hb capture crates/app/tests/capture/LayoutsApp.qml <dir>/thread-dark-classic-full-1280x800.png 1280 800 dark
// States: list (as the window opens), thread (the fourth row clicked), reply (its reply box open),
// long (a reply taller than the pane), selected (three rows checked), empty (a mailbox with no mail), search (a search that finds
// nothing).
Item {
    id: test
    readonly property bool busy: true
    readonly property var args: Qt.application.arguments.filter(a => !a.startsWith("-qmljsdebugger="))
    readonly property string out: args[2]
    readonly property var parts: out.split("/").pop().match(/^(\w+)-(dark|light)-(classic|islands|inverted)-(right|bottom|full|closed|closedbottom)-(\d+)x(\d+)\.png$/)
    readonly property string state: parts[1]
    readonly property var main: mainLoader.item

    Settings { id: look; location: AppInfo.settingsFile; category: "appearance" }
    Component.onCompleted: {
        look.setValue("mode", parts[2])
        look.setValue("theme", "hyperbox")
        look.setValue("layout", parts[3])
        look.setValue("readingPane", parts[4].endsWith("bottom") ? "bottom" : "right")
        look.sync()
        mainLoader.active = true
    }
    Loader {
        id: mainLoader
        active: false
        sourceComponent: Main { width: Number(test.parts[5]); height: Number(test.parts[6]) }
    }
    Item { id: probe; parent: test.main ? test.main.contentItem : null; readonly property var overlay: T.Overlay.overlay }
    LayoutAudit { id: audit }
    TestEvent { id: input }

    property var shell: null
    function find(item, test) {
        if (!item || !item.visible) return null
        if (test(item)) return item
        for (const child of item.children) {
            const found = find(child, test)
            if (found) return found
        }
        return null
    }
    function open() {
        const threads = shell.threads
        shell.fullView = parts[4] === "full"
        shell.paneOpen = !parts[4].startsWith("closed")
        if (["thread", "reply", "long"].includes(state)) {
            const row = find(shell.listPane.listView, c => c.model?.threadId === threads.threadId(3) && c.subject !== undefined)
            input.mouseClick(row, row.width / 2, row.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
        } else if (state === "selected") {
            for (const row of [1, 3, 4]) threads.toggleChecked(row)
        } else if (state === "empty") {
            shell.go(-1, "starred", "")
        } else if (state === "search") {
            shell.listPane.search.text = "zzz"
        }
    }
    property real since: 0
    function rested(ms) { return Date.now() - since > ms }
    StepDriver {
        windows: [test.main]
        interval: 100
        timeout: 8000
        steps: [
            { what: "the window", until: () => {
                  test.shell = test.main ? test.find(test.main.contentItem, i => i.compose !== undefined && i.openGlobalMore !== undefined) : null
                  return test.shell !== null && test.shell.thread !== null && test.shell.listPane.listView.count > 4
              }, then: () => { test.since = Date.now(); test.open() } },
            { what: "the state", until: () => test.rested(900), then: () => { test.since = Date.now(); if (test.state === "reply" || test.state === "long") test.shell.compose.reply(false) } },
            { what: "the reply", until: () => test.rested(1200), then: () => {
                  if (test.state !== "long") return
                  test.since = Date.now()
                  const lines = Array.from({ length: 18 }, (_, i) => "Line " + (i + 1) + " of a long reply about the dinner on Thursday.")
                  test.shell.compose.replyEditor.editor.insert(0, lines.join("<br>"))
              } },
            { what: "at rest", until: () => test.rested(1200), then: () => {
                  audit.run(test.main, probe.overlay)
                  test.main.contentItem.grabToImage(image => { image.saveToFile(test.out); Qt.exit(0) })
              } }
        ]
    }
}
