import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui

// The View original window in the demo, one state per run (artboards ViewOriginal*):
//   hyperbox-capture file://$PWD/crates/app/tests/capture/OriginalApp.qml <dir>/<state>-dark-1080x760.png 1080 760
// States: source, find, body, unfolded, nowrap, html, parts, file, auth, authfailed, authnone,
// path, pathnone, loading, offline, gone. A stock theme's id goes after the state:
// html_everforest-dark-1080x760.png.
// It draws the window's content (OriginalFrame) in the capture's own window.
Item {
    id: test
    readonly property bool busy: true
    readonly property var args: Qt.application.arguments.filter(a => !a.startsWith("-qmljsdebugger="))
    readonly property string out: args[2]
    readonly property var parts: String(out).split("/").pop().replace(/\.png$/, "").match(/^([a-z]+)(?:_([\w]+))?-(dark|light)-(\d+)x(\d+)$/)
    readonly property string state: parts[1]
    width: Number(parts[4])
    height: Number(parts[5])

    ThreadReader { id: reader }
    ThreadListModel { id: threads }
    Component.onCompleted: {
        Theme.motionScale = 0
        threads.setView(-1, "inbox", "")
    }
    Loader {
        id: frame
        anchors.fill: parent
        active: false
        property real message: -1
        sourceComponent: Rectangle {
            property alias content: content
            color: Theme.canvas
            OriginalFrame { id: content; anchors.fill: parent; messageId: frame.message; canMarkSpam: true; focus: true }
        }
    }
    readonly property OriginalFrame view: frame.item?.content ?? null
    readonly property int row: state === "authfailed" || state === "html" ? 10 : 0
    readonly property string theme: parts[2] ? "stock:" + parts[2].replace("_", "-") : ""
    function dress() {
        const e = JSON.parse(Themes.listJson).find(e => e.id === theme)
        Theme.systemPalettes = { "system-dark": e.dark.palette, "system-light": e.light.palette }
        Theme.current = "system-" + parts[3]
    }

    property int ticks: 0
    property int step: 0
    Timer {
        interval: 50
        running: true
        repeat: true
        onTriggered: {
            test.ticks++
            if (test.step === 0 && threads.threadCount > 10 && (test.theme === "" || Themes.listJson !== "")) {
                if (test.theme) test.dress()
                reader.open(threads.threadId(test.row))
                test.step = 1
            } else if (test.step === 1 && reader.json) {
                const messages = JSON.parse(reader.json).messages
                frame.message = ["authnone", "pathnone"].includes(test.state) ? messages[1].id : test.state === "gone" ? 999999 : messages[messages.length - 1].id
                frame.active = true
                test.step = 2
            } else if (test.step === 2 && (test.view.ready || test.state === "gone" && test.view.message.state === "gone") && test.view.lines.rowCount() >= 0) {
                test.act()
                test.step = 3
                test.ticks = 0
            } else if (test.step === 3 && test.ticks > 14) {
                running = false
                test.grabToImage(r => { r.saveToFile(test.out); Qt.exit(0) })
            }
        }
    }
    function act() {
        const v = view
        switch (state) {
        case "find": v.find(); v.findField.text = "example.com"; break
        case "unfolded": for (let i = 0; i < v.source.view.count; ++i) v.lines.unfold(i); v.source.view.positionViewAtIndex(38, ListView.Beginning); break
        case "loading": case "offline": v.phase = state; break
        case "html": v.tab = "parts"; Qt.callLater(() => find(v, "originalParts").item.choose(v.info.parts.findIndex(p => p.mime === "text/html"))); break
        case "body": v.source.view.positionViewAtEnd(); break
        case "nowrap": v.wrap = false; break
        case "parts": v.tab = "parts"; break
        case "file": v.tab = "parts"; Qt.callLater(() => find(v, "originalParts").item.choose(v.info.parts.length - 1)); break
        case "auth": case "authfailed": case "authnone": v.tab = "checks"; break
        case "path": case "pathnone": v.tab = "path"; break
        }
    }
    function find(item, name) {
        if (item.objectName === name) return item
        for (const c of item.children) { const f = find(c, name); if (f) return f }
        return null
    }
}
