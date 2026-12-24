import QtCore
import QtQuick
import QtQuick.Templates as T
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Captures of Settings › Keyboard on the real window (Main.qml) in the demo, with the design's
// own keys (Ctrl P on Command palette, Y on Archive, G then G on Go to Starred, Ctrl S on Star).
// The out file's name picks the view (the design's names, artboards Settings2Keyboard*), the
// theme and the window size:
//   hyperbox-capture file://$PWD/crates/app/tests/capture/KeyboardApp.qml <dir>/keyboard-record-dark-1280x800.png 1280 800 dark
// Views: keyboard, keyboard-first (no keys of one's own), keyboard-row-focus, keyboard-record,
// keyboard-record-two, keyboard-record-prefix, keyboard-record-tab, keyboard-record-modifier,
// keyboard-refused, keyboard-types, keyboard-replace, keyboard-recorded, keyboard-removed,
// keyboard-many-own, keyboard-problems, keyboard-problems-unreadable, keyboard-search,
// keyboard-search-none, keyboard-search-keys, keyboard-search-keys-none,
// keyboard-search-keys-cleared, keyboard-reset, keyboard-reset-done, keyboard-record-reduced,
// keyboard-preset (Superhuman's keys), keyboard-preset-focus, keyboard-preset-open,
// keyboard-preset-saved (a key of one's own that is built in too), keyboard-preset-toast,
// keyboard-preset-clash (the dialog), keyboard-preset-aside, keyboard-preset-gmail (Gmail's keys),
// keyboard-preset-gmail-larger (with the larger text size).
// Before it saves, the capture prints what LayoutAudit finds wrong in the layout ("layout: …").
Item {
    id: test
    readonly property bool busy: true
    readonly property var args: Qt.application.arguments.filter(a => !a.startsWith("-qmljsdebugger="))
    readonly property string out: args[2]
    readonly property var parts: String(out).split("/").pop().replace(/\.png$/, "").match(/^([\w-]+?)-(dark|light)-(\d+)x(\d+)$/)
    readonly property string view: parts[1]
    readonly property string theme: parts[2]
    readonly property int windowWidth: Number(parts[3])
    readonly property int windowHeight: Number(parts[4])

    readonly property string demoKeys: JSON.stringify([
        { action: "app.commandPalette", keys: "Ctrl+P" }, { action: "mail.archive", keys: "Y" },
        { action: "mail.goStarred", keys: "G,G" }, { action: "mail.star", keys: "Ctrl+S" }])
    readonly property string manyKeys: JSON.stringify([
        { action: "app.commandPalette", keys: "Ctrl+P" }, { action: "mail.archive", keys: "Y" },
        { action: "mail.goStarred", keys: "G,G" }, { action: "mail.goStarred", keys: "Ctrl+3" },
        { action: "mail.goStarred", keys: "Alt+S" }, { action: "mail.goStarred", keys: "Ctrl+Shift+8" },
        { action: "mail.star", keys: "Ctrl+S" }])
    // Two that Superhuman needs, one that is free.
    readonly property string clashingKeys: JSON.stringify([
        { action: "app.commandPalette", keys: "Ctrl+Shift+P" }, { action: "calendar.today", keys: "B" },
        { action: "mail.archive", keys: "Y" }])
    readonly property string problemKeys: JSON.stringify([
        { action: "app.commandPalette", keys: "Ctrl+P" }, { action: "mail.archive", keys: "Y" },
        { action: "mail.goStarred", keys: "G,G" }, { action: "mail.star", keys: "Ctrl+S" },
        { action: "calendar.newEvent", keys: "Ctrl+N" }, { action: "mail.snooze", keys: "Z,S" }])

    Settings { id: look; location: AppInfo.settingsFile; category: "appearance" }
    Settings { id: keyboard; location: AppInfo.settingsFile; category: "keyboard" }
    Component.onCompleted: {
        look.setValue("mode", test.theme)
        look.setValue("theme", "hyperbox")
        look.setValue("layout", "islands")
        look.setValue("motion", view.endsWith("-reduced") ? "reduced" : "full")
        look.setValue("textSize", view.endsWith("-larger") ? "larger" : "default")
        look.setValue("font", "")
        look.sync()
        keyboard.setValue("keymap", view === "keyboard-first" ? ""
            : view === "keyboard-many-own" ? test.manyKeys
            : view === "keyboard-preset-clash" || view === "keyboard-preset-aside" ? test.clashingKeys
            : view.startsWith("keyboard-problems-unreadable") ? "[{ not json"
            : view.startsWith("keyboard-problems") || view === "keyboard-reset" ? test.problemKeys : test.demoKeys)
        keyboard.setValue("preset", view === "keyboard-preset" ? "superhuman" : view.startsWith("keyboard-preset-gmail") ? "gmail" : "")
        keyboard.sync()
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
    function pages() { return find(main.contentItem, i => i.sectionPages !== undefined && i.openAccount !== undefined) }
    function kb() { return pages().keyboardPage.children.length ? find(pages().keyboardPage, i => i.recordingAction !== undefined && i.rowFor !== undefined) : null }
    function row(action) { return kb().rowFor[action] }
    function scrollTo(y) { pages().keyboardPage.flickable.contentY = y }
    function press(keys, hint) { row(kb().recordingAction).recorder.add({ keys, hint }) }

    function setUp() {
        const page = kb()
        const toggle = page.rowFor["mail.toggleRead"]
        switch (view) {
        case "keyboard-row-focus":
            scrollTo(1550)
            toggle.forceActiveFocus(Qt.TabFocusReason)
            break
        case "keyboard-record": case "keyboard-record-reduced": case "keyboard-record-narrow":
            scrollTo(1550)
            page.record(toggle, true)
            break
        case "keyboard-record-two":
            scrollTo(1550)
            page.record(toggle, true)
            Qt.callLater(() => { press("G", "G"); press("U", "U") })
            break
        case "keyboard-record-prefix":
            scrollTo(1500)
            page.record(page.rowFor["mail.star"], true)
            Qt.callLater(() => press("G", "G"))
            break
        case "keyboard-record-tab":
            scrollTo(1550)
            page.record(toggle, true)
            Qt.callLater(() => toggle.recorder.status = { kind: "tab", presses: ["Tab"] })
            break
        case "keyboard-record-modifier":
            scrollTo(1550)
            page.record(toggle, true)
            Qt.callLater(() => { toggle.recorder.held = "Ctrl"; toggle.recorder.status = { kind: "modifiers", hint: "Ctrl" } })
            break
        case "keyboard-refused":
            scrollTo(1500)
            page.record(page.rowFor["mail.star"], true)
            Qt.callLater(() => press("E", "E"))
            break
        case "keyboard-types":
            scrollTo(2780)
            page.record(page.rowFor["compose.send"], true)
            Qt.callLater(() => press("B", "B"))
            break
        case "keyboard-replace":
            scrollTo(1456)
            page.record(page.rowFor["mail.delete"], true)
            Qt.callLater(() => press("Y", "Y"))
            break
        case "keyboard-recorded":
            scrollTo(1550)
            page.record(toggle, true)
            Qt.callLater(() => { press("G", "G"); press("U", "U"); page.keep(toggle, "G,U") })
            break
        case "keyboard-removed":
            scrollTo(1400)
            page.removeKey(page.rowFor["mail.archive"], "Y", ["Y"], 1, true)
            break
        case "keyboard-many-own":
            scrollTo(1970)
            break
        case "keyboard-search":
            page.search.text = "arch"
            page.search.input.forceActiveFocus(Qt.TabFocusReason)
            break
        case "keyboard-search-none":
            page.search.text = "snooze"
            page.search.input.forceActiveFocus(Qt.TabFocusReason)
            break
        case "keyboard-search-keys":
            page.setKeySearch(true)
            Qt.callLater(() => page.searchRecorder.add({ keys: "Ctrl+Shift+L", hint: "Ctrl Shift L" }))
            break
        case "keyboard-search-keys-none":
            page.setKeySearch(true)
            Qt.callLater(() => page.searchRecorder.add({ keys: "Ctrl+Shift+M", hint: "Ctrl Shift M" }))
            break
        case "keyboard-search-keys-cleared":
            page.setKeySearch(true)
            Qt.callLater(() => { page.searchRecorder.add({ keys: "Ctrl+Shift+M", hint: "Ctrl Shift M" }); Qt.callLater(() => page.clearSearch()) })
            break
        case "keyboard-preset-focus":
            page.presetControl.trigger.forceActiveFocus(Qt.TabFocusReason)
            break
        case "keyboard-preset-open":
            Qt.callLater(() => page.presetControl.openList())
            break
        case "keyboard-preset-saved":
            Keymap.add("mail.goArchive", "G,E")
            Keymap.setPreset("superhuman")
            page.search.text = "go to archive"
            break
        case "keyboard-preset-toast":
        case "keyboard-preset-clash":
            page.choosePreset("superhuman")
            break
        case "keyboard-preset-aside":
            page.switchPreset("superhuman", 2)
            break
        case "keyboard-reset":
            page.askReset(null)
            break
        case "keyboard-reset-done":
            page.resetAll()
            break
        }
    }

    property bool shot: false
    function shoot() {
        if (shot) return
        shot = true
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
            { what: "the mail is there", until: () => !!test.shell().mailboxChosen, then: () => { test.main.openSettingsSection(qsTr("Keyboard")); test.mark = Date.now() } },
            { what: "the page is made", until: () => test.since(900) && !!test.kb(), then: () => { test.setUp(); test.mark = Date.now() } },
            { what: "the state settled", until: () => test.since(1200), then: () => test.shoot() }
        ]
    }
}
