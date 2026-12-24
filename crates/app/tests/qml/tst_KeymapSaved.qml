import QtQuick
import QtCore
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Main reads the person's own keys from the settings file at
// start ([keyboard] keymap) and the mail's shortcuts take them; a key added later is written
// back, and a reset of all empties the entry again. The preset is read and written the same way: one
// of a newer version is the default and stays in the file until the person switches, and a new
// window starts with the choice, its shortcuts and the command palette's keys too.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var main: mainWindow.item
    readonly property string saved: '[{"action":"mail.archive","keys":"Y"}]'

    // The window's CommandCenter, and the key it shows for the item `id`.
    readonly property var center: Array.from(main?.contentItem.children ?? []).find(c => c.activeSources !== undefined) ?? null
    function paletteKey(id) {
        for (const group of center?.collect(center.activeSources, "") ?? [])
            for (const item of group.items) if (item.id === id) return item.kbd ?? ""
        return null
    }

    function check(ok, what) { if (!ok) driver.fail(what) }
    function shellOf(item) {
        if (item.compose && item.listPane) return item
        for (const child of item.children) {
            const found = shellOf(child)
            if (found) return found
        }
        return null
    }
    // The enabled shortcuts of `action` in the shell.
    function shortcutsOf(item, action) {
        let found = []
        for (const object of item.resources)
            if (object.action === action && object.sequences !== undefined) found.push(object)
        for (const child of item.children) found = found.concat(shortcutsOf(child, action))
        return found
    }

    Settings { id: keyboard; location: AppInfo.settingsFile; category: "keyboard" }
    Loader { id: mainWindow; active: false; source: "qrc:/qt/qml/Hyperbox/qml/Main.qml" }
    Component.onCompleted: {
        keyboard.setValue("keymap", test.saved)
        keyboard.setValue("preset", "later")
        keyboard.sync()
        mainWindow.active = true
    }

    StepDriver {
        id: driver
        windows: [mainWindow.item]
        timeout: 10000
        steps: [
            { what: "the mail loads with the saved key",
              until: () => main && main.visible && test.shellOf(main.contentItem)?.nav.accounts.length > 0,
              then: () => {
                  check(Keymap.preset === "hyperbox", "an unknown preset is the default, got " + Keymap.preset)
                  check(JSON.stringify(Keymap.hints("mail.archive")) === '["E","Y"]', "the saved key is the archive's, got " + JSON.stringify(Keymap.hints("mail.archive")))
                  const archive = test.shortcutsOf(test.shellOf(main.contentItem), "mail.archive")
                  check(archive.length > 0 && archive.every(s => Array.from(s.sequences).join() === "E,Y"), "the shell's archive shortcut takes E and Y")
                  check(JSON.parse(KeymapEngine.add("mail.star", "Ctrl+Shift+S", false)).ok, "a new key is added")
              } },
            { what: "the new key is written to the settings file",
              until: () => String(keyboard.value("keymap", "")).includes("mail.star"),
              then: () => {
                  check(keyboard.value("keymap", "") === '[{"action":"mail.archive","keys":"Y"},{"action":"mail.star","keys":"Ctrl+Shift+S"}]',
                        "both keys are saved, got " + keyboard.value("keymap", ""))
                  check(keyboard.value("preset", "") === "later", "the unknown preset stays in the file, got " + keyboard.value("preset", ""))
                  KeymapEngine.resetAll()
              } },
            { what: "a reset of all empties the saved keys",
              until: () => keyboard.value("keymap", "x") === "",
              then: () => {
                  check(JSON.stringify(Keymap.hints("mail.archive")) === '["E"]', "only the built-in key stays")
                  check(Keymap.setPreset("superhuman"), "the preset changes")
                  const go = test.shortcutsOf(test.shellOf(main.contentItem), "mail.goArchive")
                  check(go.length > 0 && go.every(s => Array.from(s.sequences).join() === "G, E,G, A"), "the shell's shortcut has the new keys at once, got " + go.map(s => Array.from(s.sequences).join()))
              } },
            { what: "the preset is written to the settings file", until: () => keyboard.value("preset", "") === "superhuman",
              then: () => mainWindow.active = false },
            { what: "the window is gone", until: () => mainWindow.item === null,
              then: () => {
                  // As a new start: the engine knows nothing until Main reads the file.
                  KeymapEngine.load(false, "", "")
                  check(Keymap.preset === "hyperbox", "the default before the file is read")
                  mainWindow.active = true
              } },
            { what: "a new window starts with the saved preset",
              until: () => main && main.visible && test.shellOf(main.contentItem)?.nav.accounts.length > 0,
              then: () => {
                  check(Keymap.preset === "superhuman" && Keymap.hint("compose.popOut") === "Ctrl Shift P", "Superhuman's keys, got " + Keymap.preset)
                  main.showWorkspace(true)
              } },
            { what: "the command palette shows the preset's keys", until: () => !!test.paletteKey("newEvent"),
              then: () => {
                  check(test.paletteKey("newEvent") === "B", "New event is B, got " + test.paletteKey("newEvent"))
                  Keymap.setPreset("hyperbox")
                  check(test.paletteKey("newEvent") === "N", "and N again in Hyperbox, got " + test.paletteKey("newEvent"))
                  check(Keymap.setPreset("gmail"), "a third preset")
                  const shell = test.shellOf(main.contentItem)
                  const keysOf = action => test.shortcutsOf(shell, action).map(s => Array.from(s.sequences).join()).join(" / ")
                  check(keysOf("mail.selectAll") === "*, A,Ctrl+A", "Select all takes Gmail's two-step key, got " + keysOf("mail.selectAll"))
                  check(keysOf("mail.toggleRead") === "Shift+U,Shift+I", "so does Mark as read, got " + keysOf("mail.toggleRead"))
              } },
            { what: "Gmail is written too", until: () => keyboard.value("preset", "") === "gmail" }
        ]
    }
}
