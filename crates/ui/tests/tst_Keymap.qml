import QtQuick
import QtTest
import Hyperbox.Ui
import "support"

// Run by crates/app/tests/qml.rs. The keymap (KeymapEngine, Keymap, KeyAction): a built-in key, a
// two-step key and a control's own key run their actions; a key of the person's own runs the
// action beside its built-in one, shows in the hints and is saved; a clash, a built-in key and a
// two-step key for a control are refused; a reset takes the person's keys away; a saved entry
// that does not load is listed and kept; a change of preset moves the keys, their hints and the
// shortcut sheet at once, and Undo moves them back with the keys it set aside; Gmail's keys run.
Item {
    id: test
    width: 400
    height: 200
    readonly property bool busy: driver.busy

    property var log: []
    property string saved: ""
    property string savedPreset: ""
    // The saved keys of right after the change of preset.
    property string switched: ""
    function onlyPaletteAside() {
        return Keymap.problems.length === 1 && Keymap.problems[0].action === "app.commandPalette" && Keymap.problems[0].aside
    }

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function key(k, modifiers) {
        events.keyClick(k, modifiers ?? Qt.NoModifier, -1)
    }
    // Presses `keys` and gives what ran.
    function ran(keys) {
        log = []
        keys()
        return log.join(",")
    }
    function answer(json) {
        return JSON.parse(json)
    }
    TestEvent { id: events }

    Connections {
        target: KeymapEngine
        function onSavedChanged() { test.saved = KeymapEngine.saved }
        function onSavedPresetChanged() { test.savedPreset = KeymapEngine.savedPreset }
    }

    KeyAction { action: "mail.archive"; onActivated: test.log.push("archive") }
    KeyAction { action: "mail.star"; onActivated: test.log.push("star") }
    // An attachment claims its keys first: the mail's key of the same press waits.
    AttachmentTile {
        id: tile
        x: 100
        name: "plan.pdf"; size: "84 KB"; kind: "pdf"
        onSaveClicked: test.log.push("save")
    }
    KeyAction { action: "mail.goInbox"; onActivated: test.log.push("inbox") }
    KeyAction { action: "mail.goArchive"; onActivated: test.log.push("goArchive") }
    KeyAction { action: "compose.popOut"; onActivated: test.log.push("popOut") }
    KeyAction { action: "compose.sendAndArchive"; onActivated: test.log.push("sendAndArchive") }
    KeyAction { action: "app.commandPalette"; onActivated: test.log.push("palette") }
    KeyAction { action: "mail.reply"; onActivated: test.log.push("reply") }
    KeyAction { action: "mail.replyAll"; onActivated: test.log.push("replyAll") }
    KeyAction { action: "mail.toggleRead"; onActivated: test.log.push("read") }
    KeyAction { action: "mail.selectAll"; onActivated: test.log.push("selectAll") }
    KeyAction { action: "mail.open"; onActivated: test.log.push("open") }
    ShortcutSheet { id: sheet }
    IconButton { id: tip; x: 200; icon.name: "x"; text: "Pop out"; kbd: Keymap.hint("compose.popOut") }
    // The sheet's key for an action's row.
    function sheetKey(title) {
        for (const group of sheet.groups)
            for (const row of group.rows) if (row[0] === title) return row[1]
        return ""
    }
    // A control that reads its keys itself, as a composer does.
    Item {
        id: control
        focus: true
        Keys.onPressed: event => {
            if (Keymap.matches("compose.send", event)) {
                test.log.push("send")
                event.accepted = true
            }
        }
    }

    Component.onCompleted: {
        KeymapEngine.resetAll()
        control.forceActiveFocus()
    }

    StepDriver {
        id: driver
        timeout: 3000
        steps: [
            { what: "the built-in keys", until: () => test.Window.active, then: () => {
                  check(Keymap.hint("mail.archive") === "E", "the hint is the design's text, got " + Keymap.hint("mail.archive"))
                  check(Keymap.hint("mail.goInbox") === "G I", "a two-step hint, got " + Keymap.hint("mail.goInbox"))
                  check(Keymap.hint("compose.send") === "Ctrl Enter", "Enter as the design writes it")
                  check(ran(() => key(Qt.Key_E)) === "archive", "E archives")
                  check(ran(() => { key(Qt.Key_G); key(Qt.Key_I) }) === "inbox", "G then I goes to the inbox")
                  check(ran(() => key(Qt.Key_Return, Qt.ControlModifier)) === "send", "Ctrl Enter sends")
                  check(ran(() => key(Qt.Key_Enter, Qt.ControlModifier | Qt.KeypadModifier)) === "send", "so does the keypad's Enter")
                  check(ran(() => key(Qt.Key_Y)) === "", "Y does nothing yet")
              } },
            { what: "a key of one's own runs the action beside the built-in one", then: () => {
                  const added = answer(KeymapEngine.add("mail.archive", "y", false))
                  check(added.ok, "Y is added: " + JSON.stringify(added))
                  check(JSON.stringify(Keymap.hints("mail.archive")) === '["E","Y"]', "both keys are hints, built-in first: " + JSON.stringify(Keymap.hints("mail.archive")))
                  check(Keymap.hint("mail.archive") === "E", "the hint stays the built-in key")
                  check(test.saved === '[{"action":"mail.archive","keys":"Y"}]', "the key is saved, got " + test.saved)
                  check(answer(KeymapEngine.add("compose.send", "Ctrl+Alt+S", false)).ok, "a control's action takes a key too")
              } },
            { what: "the new keys work", then: () => {
                  check(ran(() => key(Qt.Key_Y)) === "archive", "Y archives")
                  check(ran(() => key(Qt.Key_E)) === "archive", "E still archives")
                  check(ran(() => key(Qt.Key_S, Qt.ControlModifier | Qt.AltModifier)) === "send", "Ctrl Alt S sends")
              } },
            { what: "clashes and built-in keys are refused", then: () => {
                  const clash = answer(KeymapEngine.add("mail.star", "E", true))
                  check(!clash.ok && clash.reason === "clash" && clash.clashes[0].action === "mail.archive" && clash.clashes[0].builtIn,
                        "a built-in key is never taken: " + JSON.stringify(clash))
                  const prefix = answer(KeymapEngine.add("mail.star", "G", false))
                  check(!prefix.ok && prefix.clashes.every(c => c.kind === "prefix"), "G would cut G I short")
                  check(answer(KeymapEngine.remove("mail.archive", "E")).reason === "built_in", "a built-in key stays")
                  check(answer(KeymapEngine.add("editor.bold", "G,B", false)).reason === "one_step_only", "a control reads one press")
                  check(answer(KeymapEngine.add("mail.star", "Esc", false)).reason === "reserved", "Esc is the controls'")
                  check(answer(KeymapEngine.add("editor.bold", "B", false)).reason === "types_text", "a letter in an editor types")
                  const shadow = JSON.parse(KeymapEngine.clashes("editor.link", "Ctrl+K"))
                  check(shadow.length === 1 && shadow[0].kind === "shadow" && shadow[0].narrower, "the editor's Ctrl K wins over the palette's")
              } },
            { what: "a reset takes one's own keys away", then: () => {
                  KeymapEngine.reset("mail.archive")
                  check(ran(() => key(Qt.Key_Y)) === "", "Y does nothing again")
                  check(JSON.stringify(Keymap.hints("mail.archive")) === '["E"]', "the built-in key stays")
                  check(test.saved === '[{"action":"compose.send","keys":"Ctrl+Alt+S"}]', "the save follows, got " + test.saved)
                  KeymapEngine.resetAll()
                  check(test.saved === "" && ran(() => key(Qt.Key_S, Qt.ControlModifier | Qt.AltModifier)) === "", "a reset of all takes every key of one's own")
              } },
            { what: "a focused attachment takes its key before the mail's", then: () => {
                  const shadow = test.answer(KeymapEngine.add("mail.star", "Ctrl+S", false))
                  check(shadow.ok, "a shadowed key is allowed: " + JSON.stringify(shadow))
                  check(ran(() => key(Qt.Key_S, Qt.ControlModifier)) === "star", "with the list's focus, Ctrl S stars")
                  tile.forceActiveFocus()
                  check(ran(() => key(Qt.Key_S, Qt.ControlModifier)) === "save", "on the attachment, Ctrl S saves it (got " + test.log + ")")
                  control.forceActiveFocus()
                  KeymapEngine.resetAll()
              } },
            { what: "a load keeps what works and lists the rest", then: () => {
                  test.saved = "unchanged"
                  KeymapEngine.load(false, "", '[{"action":"mail.archive","keys":"Y"},{"action":"mail.later","keys":"Q"},{"action":"mail.star","keys":"E"}]')
                  check(test.saved === "unchanged", "a load writes nothing back")
                  const problems = JSON.parse(KeymapEngine.table).problems
                  check(problems.length === 2 && problems[0].reason === "unknown_action" && problems[1].reason === "clash",
                        "the entries that did not load: " + JSON.stringify(problems))
                  check(ran(() => key(Qt.Key_Y)) === "archive", "the good entry works")
                  check(KeymapEngine.saved.includes('"mail.later"'), "the others stay saved")
                  KeymapEngine.resetAll()
              } },
            { what: "a change of preset moves the keys and every hint at once", then: () => {
                  const ctrlShift = Qt.ControlModifier | Qt.ShiftModifier
                  check(ran(() => key(Qt.Key_Return, ctrlShift)) === "popOut", "Hyperbox: Ctrl Shift Enter pops out, got " + test.log)
                  check(answer(KeymapEngine.add("app.commandPalette", "Ctrl+Shift+P", false)).ok, "Ctrl Shift P is free")
                  check(answer(KeymapEngine.add("mail.goArchive", "G,E", false)).ok, "so is G E")
                  const clashes = Keymap.presetClashes("superhuman")
                  check(clashes.length === 1 && clashes[0].action === "app.commandPalette" && clashes[0].clash.action === "compose.popOut",
                        "the key it would set aside is known before: " + JSON.stringify(clashes))
                  check(Keymap.setPreset("superhuman"), "the preset changes")
                  check(Keymap.preset === "superhuman" && test.savedPreset === "superhuman", "it is in use and saved, got " + test.savedPreset)
                  check(ran(() => key(Qt.Key_Return, ctrlShift)) === "sendAndArchive", "Superhuman: Ctrl Shift Enter sends and archives, got " + test.log)
                  check(ran(() => key(Qt.Key_P, ctrlShift)) === "popOut", "Ctrl Shift P pops out, and nothing else, got " + test.log)
                  check(ran(() => { key(Qt.Key_G); key(Qt.Key_E) }) === "goArchive", "G then E goes to the archive, got " + test.log)
                  check(tip.kbd === "Ctrl Shift P", "a tooltip's key follows, got " + tip.kbd)
                  check(test.sheetKey("Pop out") === "Ctrl Shift P", "so does the shortcut sheet, got " + test.sheetKey("Pop out"))
                  check(test.sheetKey("Go to Archive") === "G E", "and its Go to Archive, got " + test.sheetKey("Go to Archive"))
                  check(test.onlyPaletteAside() && test.saved.includes("Ctrl+Shift+P"), "one's own key is set aside, not lost: " + JSON.stringify(Keymap.problems))
                  check(test.saved.includes("G,E"), "one that the preset has too is no problem, and stays saved")
                  test.switched = test.saved
              } },
            { what: "Undo puts back the preset and the key it set aside", then: () => {
                  check(Keymap.undo(), "it can be undone")
                  check(Keymap.preset === "hyperbox" && test.savedPreset === "", "none chosen again, got " + test.savedPreset)
                  check(Keymap.problems.length === 0, "no key is aside")
                  check(ran(() => key(Qt.Key_P, Qt.ControlModifier | Qt.ShiftModifier)) === "palette", "one's own key works again, got " + test.log)
                  check(tip.kbd === "Ctrl Shift Enter" && test.sheetKey("Pop out") === "Ctrl Shift Enter", "the hints are back")
                  check(!Keymap.setPreset("later"), "a preset there is not cannot be chosen")
                  KeymapEngine.load(false, "superhuman", test.switched)
                  check(test.onlyPaletteAside(), "a restart after the change lists the same: " + JSON.stringify(Keymap.problems))
                  KeymapEngine.resetAll()
              } },
            { what: "Gmail's keys run, its two-step key too, and the hints show them", then: () => {
                  check(ran(() => key(Qt.Key_A)) === "" && ran(() => key(Qt.Key_U)) === "read", "Superhuman: A does nothing and U marks as read, got " + test.log)
                  check(Keymap.setPreset("gmail") && test.savedPreset === "gmail", "it is in use and saved, got " + test.savedPreset)
                  check(ran(() => key(Qt.Key_A)) === "replyAll", "A replies to all, got " + test.log)
                  check(ran(() => key(Qt.Key_R)) === "reply", "R replies, got " + test.log)
                  check(ran(() => key(Qt.Key_R, Qt.ShiftModifier)) === "", "Shift R does nothing, got " + test.log)
                  check(ran(() => key(Qt.Key_O)) === "open" && ran(() => key(Qt.Key_Return)) === "open", "O opens, as Enter does, got " + test.log)
                  check(ran(() => key(Qt.Key_U, Qt.ShiftModifier)) === "read" && ran(() => key(Qt.Key_I, Qt.ShiftModifier)) === "read", "Shift U and Shift I mark, got " + test.log)
                  check(ran(() => key(Qt.Key_U)) === "", "U does nothing, got " + test.log)
                  // A layout takes the Shift of * itself, so the shortcut gets the key without it.
                  check(ran(() => { key(Qt.Key_Asterisk); key(Qt.Key_A) }) === "selectAll", "* then A selects all, and does not reply, got " + test.log)
                  check(test.sheetKey("Reply all") === "A" && test.sheetKey("Mark as read or unread") === "Shift U", "the shortcut sheet follows, got " + test.sheetKey("Reply all"))
                  check(Keymap.hint("mail.selectAll") === "* A", "the two-step key's hint, got " + Keymap.hint("mail.selectAll"))
                  check(Keymap.undo() && Keymap.preset === "superhuman", "Undo goes back to Superhuman, not to the default, got " + Keymap.preset)
                  KeymapEngine.load(false, "", "")
              } }
        ]
    }
}
