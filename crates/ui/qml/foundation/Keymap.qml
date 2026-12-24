pragma Singleton
import QtQuick
import Hyperbox.Ui

// The keymap: every action's keys, the built-in ones and the person's own (hyperbox-keymap,
// through KeymapEngine). The only place the app reads a key:
//     KeyAction { action: "mail.archive"; enabled: …; onActivated: … }   // a shortcut
//     Kbd { keys: Keymap.hint("mail.archive") }                          // its first key, for a hint
//     if (Keymap.matches("compose.send", event)) …                       // a control that reads keys
// An action id is `<area>.<action>` (crates/keymap/src/actions.rs); a key written anywhere else
// fails `tests/qml_literals.rs` there.
// Settings › Keyboard changes the preset and the person's own keys through the calls at the end.
QtObject {
    // The parsed table, once per change: { actions: { <action>: { hints, keys, scopes, steps } },
    // problems: [{ index, action, keys, reason, clash, presses }], preset, presets: [{ id, name }] }.
    readonly property var table: JSON.parse(KeymapEngine.table)
    readonly property var actions: table.actions
    readonly property var problems: table.problems
    // The set of built-in keys in use: its id, and every one there is.
    readonly property string preset: table.preset
    readonly property var presets: table.presets

    // Every key of `action` as Qt's Shortcut takes it, from its key `from` on (a key with Enter is
    // two: Return and the keypad's Enter).
    function sequences(action, from = 0) {
        return [].concat(...(actions[action]?.keys ?? []).slice(from).map(key => key.sequences))
    }
    // The first key of `action` as the design writes it ("Ctrl Shift L", "G I"): its key hint.
    function hint(action) {
        return actions[action]?.hints[0] ?? ""
    }
    // Every key of `action` as the design writes it.
    function hints(action) {
        return actions[action]?.hints ?? []
    }
    // The presses of `action`'s first key (["G", "I"]), for KeyCaps.
    function presses(action) {
        return actions[action]?.keys[0]?.presses ?? []
    }
    // A key event is one of `action`'s one-step keys.
    function matches(action, event) {
        return KeymapEngine.matches(action, event.key, event.modifiers)
    }

    // The keys of the person's own that would not work with the preset `id`, as `problems`.
    function presetClashes(id) {
        return JSON.parse(KeymapEngine.presetClashes(id))
    }
    // Takes the built-in keys of the preset `id`; it can be undone. False: nothing changed.
    function setPreset(id) { return KeymapEngine.setPreset(id) }

    // What adding `keys` (portable text, "G,I") to `action` would answer: { ok, reason, clashes,
    // shadows }, with no change.
    function check(action, keys) {
        return JSON.parse(KeymapEngine.check(action, keys))
    }
    // One press of a key event: { kind: "key", keys, hint } | { kind: "modifiers", hint } |
    // { kind: "unknown" }.
    function pressText(event) {
        return JSON.parse(KeymapEngine.pressText(event.key, event.modifiers))
    }
    // The presses of a portable text (["G", "I"]); empty for a text that is no key.
    function pressesOf(keys) {
        return JSON.parse(KeymapEngine.presses(keys))
    }
    // { ok, removed } or { ok: false, reason, clashes }. A replace can be undone.
    function add(action, keys, replace = false) {
        return JSON.parse(KeymapEngine.add(action, keys, replace))
    }
    // Takes a key of the person's own; it can be undone.
    function remove(action, keys) {
        return JSON.parse(KeymapEngine.remove(action, keys))
    }
    function removeProblem(position) { return KeymapEngine.removeProblem(position) }
    function clearProblems() { KeymapEngine.clearProblems() }
    function resetAll() { KeymapEngine.resetAll() }
    function undo() { return KeymapEngine.undo() }
    function dropUndo() { KeymapEngine.dropUndo() }
}
