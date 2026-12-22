import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Records a key for a keymap action (Settings › Keyboard): while it has the focus, every key press
// goes here and no shortcut runs (it accepts the ShortcutOverride of every key: Ctrl Q, Ctrl , and
// the action's own keys do nothing). Each press is checked with the keymap at once.
//     KeyRecorder { action: "mail.archive"; onKept: keys => …; onCancelled: … }
// `status` says what the last press did, for the line under the field:
//     { kind: "open" }                          nothing pressed yet
//     { kind: "keys", check }                   presses that can be kept (`check`: Keymap.check)
//     { kind: "prefix", check }                 a press that starts other keys: it stays
//     { kind: "offer", offer, check }           a clash with keys of one's own only: "move", "replace"
//                                               or "replaceMany" (Enter asks for it: replaceAsked)
//     { kind: "refused", check, presses }       refused: the field clears; `presses` were refused
//     { kind: "tab" }                           Tab, Shift Tab (they move between controls)
//     { kind: "modifiers", hint }               a modifier alone
//     { kind: "unknown" }                       a key no binding can name
//     { kind: "backspace", removed }            Backspace took the press `removed` away
//     { kind: "empty" }                         Enter with nothing pressed
//     { kind: "four" }                          a fifth press: not added
// With `refusals: false` (a key search) every press goes in, reserved keys and Tab too, and
// Enter is a press: `presses` is what was pressed.
Item {
    id: root

    property string action
    // False: a key search; every press goes in.
    property bool refusals: true
    // Draws the field (the recorder line); a key search draws its presses in its own field.
    property bool showField: true
    // [{ keys, hint }], one per press.
    property var presses: []
    property var status: ({ kind: "open" })
    // The modifiers held alone, as caps in the field ("Ctrl").
    property string held: ""
    readonly property string keysText: presses.map(p => p.keys).join(",")
    readonly property var pressHints: held !== "" ? [held] : presses.map(p => p.hint)
    readonly property bool offering: status.kind === "offer"

    signal kept(string keys)
    signal cancelled()
    signal replaceAsked(string keys)

    // Starts with `initial` presses ([{ keys, hint }]) in the field, checked at once (a waiting
    // key from a key search).
    function start(initial) {
        held = ""
        presses = []
        status = { kind: "open" }
        for (const press of initial ?? []) add(press)
        forceActiveFocus(Qt.OtherFocusReason)
    }
    function add(press) {
        if (presses.length === 4) {
            status = { kind: "four" }
            return
        }
        const candidate = presses.concat([press])
        if (!refusals) {
            presses = candidate
            status = { kind: "keys" }
            return
        }
        const text = candidate.map(p => p.keys).join(",")
        const check = Keymap.check(action, text)
        const kind = kindOf(check)
        if (kind === "refused") {
            presses = []
            status = { kind, check, presses: candidate.map(p => p.hint) }
        } else {
            presses = candidate
            status = kind === "offer" ? { kind, check, offer: offerOf(check) } : { kind, check }
        }
    }
    // A check's answer: kept, a start of other keys, an offer to replace keys of one's own, or
    // refused.
    function kindOf(check) {
        if (check.ok) return "keys"
        if (check.reason !== "clash") return "refused"
        const clashes = check.clashes
        if (clashes.some(c => c.action === root.action)) return "refused"
        const starts = clashes.every(c => c.kind === "prefix" && c.shorter)
        if (clashes.every(c => !c.builtIn)) return "offer"
        if (starts && presses.length < 3) return "prefix"
        return "refused"
    }
    function offerOf(check) {
        if (check.clashes.length > 1) return "replaceMany"
        return check.clashes[0].kind === "conflict" ? "move" : "replace"
    }
    function enter() {
        if (status.kind === "offer") replaceAsked(keysText)
        else if (presses.length === 0) status = { kind: "empty" }
        else if (status.kind !== "prefix") kept(keysText)
    }

    implicitWidth: showField ? field.implicitWidth : 0
    implicitHeight: showField ? field.implicitHeight : 0
    activeFocusOnTab: false
    Accessible.role: Accessible.EditableText
    Accessible.name: refusals ? qsTr("New key") : qsTr("Search by pressing keys")
    Accessible.description: pressHints.map(p => KeyLabel.text(p)).join(" " + qsTr("then") + " ")

    // No shortcut runs while a key is recorded.
    Keys.onShortcutOverride: event => event.accepted = true
    Keys.onReleased: event => {
        // A modifier let go with nothing else pressed: the field shows the presses again.
        if (held !== "" && Keymap.pressText(event).kind === "modifiers") held = ""
    }
    Keys.onPressed: event => {
        event.accepted = true
        const plain = (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier | Qt.ShiftModifier)) === 0
        const press = Keymap.pressText(event)
        if (press.kind === "modifiers") {
            held = press.hint
            if (refusals) status = { kind: "modifiers", hint: press.hint }
            return
        }
        held = ""
        if (event.key === Qt.Key_Escape && plain) {
            cancelled()
            return
        }
        if (event.key === Qt.Key_Backspace && plain) {
            if (presses.length === 0) return
            const removed = presses[presses.length - 1].hint
            presses = presses.slice(0, -1)
            status = refusals ? { kind: "backspace", removed, check: presses.length ? Keymap.check(action, keysText) : null } : { kind: "keys" }
            return
        }
        if (refusals && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && plain) {
            enter()
            return
        }
        if (refusals && (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab)
                && (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) === 0) {
            presses = []
            status = { kind: "tab", presses: [press.hint] }
            return
        }
        if (press.kind === "unknown") {
            if (refusals) {
                presses = []
                status = { kind: "unknown" }
            }
            return
        }
        add({ keys: press.keys, hint: press.hint })
    }

    // The window lost the focus: a recording ends with no line.
    Connections {
        target: root.Window.window
        enabled: root.activeFocus
        function onActiveChanged() { if (!root.Window.window.active) root.cancelled() }
    }

    // The field: control height, as wide as its content (64 px at least), the canvas fill and an
    // accent border; with an offer on screen, the off border and no dot.
    Rectangle {
        id: field
        visible: root.showField
        implicitWidth: Math.max(64, content.implicitWidth + 16)
        implicitHeight: Theme.controlMd
        width: implicitWidth
        height: implicitHeight
        radius: Theme.radiusMd
        color: Theme.canvas
        border.width: 1
        border.color: root.offering ? Theme.controlOff : Theme.accentSolid
        Behavior on implicitWidth {
            NumberAnimation { duration: 120 * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
        }

        Row {
            id: content
            anchors.centerIn: parent
            spacing: 6

            // The recording dot: it pulses (scale 1 → 0.6 → 1, a ring that grows to 4 px as it
            // fades) over 1.2 s; still at reduced motion.
            Item {
                id: dot
                visible: !root.offering
                anchors.verticalCenter: parent.verticalCenter
                width: 8
                height: 8
                property real phase: 0
                readonly property real scaleNow: 1 - 0.4 * (0.5 - 0.5 * Math.cos(phase * 2 * Math.PI))
                Rectangle {
                    anchors.centerIn: parent
                    readonly property real grow: Math.min(1, dot.phase / 0.8) * 4
                    width: 8 + 2 * grow
                    height: width
                    radius: width / 2
                    color: "transparent"
                    border.width: grow
                    border.color: Theme.accentSolid
                    opacity: Math.max(0, 0.8 - dot.phase)
                    visible: Theme.motionScale > 0 && grow > 0
                }
                Rectangle {
                    anchors.fill: parent
                    radius: 4
                    color: Theme.accentSolid
                    scale: dot.scaleNow
                }
                NumberAnimation on phase {
                    from: 0
                    to: 1
                    duration: 1200
                    loops: Animation.Infinite
                    running: Theme.motionScale > 0 && dot.visible && root.visible && root.showField && root.WindowExposure.exposed
                    onRunningChanged: if (!running) dot.phase = 0
                }
            }
            Label {
                visible: root.pressHints.length === 0
                anchors.verticalCenter: parent.verticalCenter
                style: Theme.text.caption
                color: Theme.fgSubtle
                text: qsTr("Press keys")
            }
            KeyCaps {
                visible: root.pressHints.length > 0
                anchors.verticalCenter: parent.verticalCenter
                presses: root.pressHints
            }
        }
    }
}
