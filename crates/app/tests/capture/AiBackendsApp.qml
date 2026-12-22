import QtCore
import QtQuick
import QtQuick.Templates as T
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Captures of Settings › AI › AI in Hyperbox (Hyperbox Screens, page Signatures, section
// Settings) on the real window in the demo, with fake backends only (`tests/qml/fake-ai`): a real
// tool is never found or started. Run it with a new scratch TMPDIR each time (the capture keeps
// its home and settings there).
//   TMPDIR=<scratch> hyperbox-capture file://$PWD/crates/app/tests/capture/AiBackendsApp.qml <dir>/ready-dark-1280x800.png
// Views: off, looking (the first look still runs), ready (Claude Code signed in), signedout
// (Codex chosen, not signed in), missing (no tool on this computer); with Advanced open: advanced
// (no command), command (one with a variable, works), wrong (no such program), quote (cannot be
// read), notatool (another program), notfound (OpenCode chosen, not installed). Before it saves, the capture
// prints what LayoutAudit finds wrong ("layout: …" lines).
Item {
    id: test
    readonly property bool busy: true
    readonly property var args: Qt.application.arguments.filter(a => !a.startsWith("-qmljsdebugger="))
    readonly property string out: args[2]
    readonly property var parts: String(out).split("/").pop().replace(/\.png$/, "").match(/^(\w+)-(dark|light)-(\d+)x(\d+)$/)
    readonly property string view: parts[1]
    readonly property string theme: parts[2]
    readonly property int windowWidth: Number(parts[3])
    readonly property int windowHeight: Number(parts[4])
    readonly property string fakes: String(Qt.resolvedUrl("../qml/fake-ai/")).replace(/^file:\/\//, "")

    Settings { id: look; location: AppInfo.settingsFile; category: "appearance" }
    Settings { id: ai; location: AppInfo.settingsFile; category: "ai" }
    Component.onCompleted: {
        look.setValue("mode", test.theme)
        look.setValue("theme", "hyperbox")
        look.setValue("layout", "islands")
        look.setValue("motion", "full")
        look.sync()
        ai.setValue("enabled", test.view !== "off")
        const command = ({ command: "FAKE_SIGN_IN=yes my-codex run", wrong: "~/.local/bin/codex2",
                           quote: "FAKE_SIGN_IN='yes codex", notatool: "other" })[test.view]
        ai.setValue("backend", test.view === "signedout" || command ? "codex" : test.view === "notfound" ? "opencode" : "")
        ai.setValue("commands", command ? JSON.stringify({ codex: command }) : "")
        ai.setValue("model", "")
        ai.sync()
        AiBackends.searchPath = test.fakes + ({ looking: "slow", missing: "none" }[test.view] ?? "mixed")
        if (command) AiBackends.searchPath += ":" + test.fakes + "custom"
        mainLoader.active = true
    }
    Loader {
        id: mainLoader
        active: false
        sourceComponent: Main { width: test.windowWidth; height: test.windowHeight }
    }
    readonly property var main: mainLoader.item
    Item { id: probe; parent: test.main ? test.main.contentItem : null; readonly property var overlay: T.Overlay.overlay }
    LayoutAudit { id: audit }

    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        for (const child of item.children) {
            const found = find(child, match)
            if (found) return found
        }
        return null
    }
    function shell() { return find(main.contentItem, i => i.compose !== undefined && i.openGlobalMore !== undefined) }
    function named(name) { return find(main.contentItem, i => i.objectName === name) }
    // The view's state is on show.
    function shown() {
        if (view === "off") return !!named("useAiSwitch")
        if (view === "looking") return !!named("aiLooking")
        if (view === "missing") return !!named("aiMissingRow")
        if (["advanced", "command"].includes(view) && !named("aiCommandField")) named("aiAdvancedToggle")?.clicked()
        if (["advanced", "command", "wrong", "quote", "notatool", "notfound"].includes(view)) return !!named("aiCommandField")
        return !!named("aiBackendSelect")
    }
    function shoot() {
        audit.run(main, probe.overlay)
        main.contentItem.grabToImage(result => {
            if (!result.saveToFile(test.out)) console.error("cannot write " + test.out)
            Qt.quit()
        })
    }

    property double mark: 0
    function since(ms) { return Date.now() - mark > ms }
    StepDriver {
        windows: test.main ? [test.main] : []
        timeout: 20000
        steps: [
            { what: "the window is up", until: () => !!test.main && !!test.main.contentItem && !!test.shell(), then: () => { test.main.width = test.windowWidth; test.main.height = test.windowHeight } },
            { what: "its size", until: () => test.main.width === test.windowWidth && test.main.height === test.windowHeight },
            { what: "the mail is there", until: () => !!test.shell().mailboxChosen, then: () => test.main.openSettingsSection(qsTr("AI")) },
            { what: "the state shows", until: () => test.shown(), then: () => test.mark = Date.now() },
            { what: "settled", until: () => test.since(1200), then: () => test.shoot() }
        ]
    }
}
