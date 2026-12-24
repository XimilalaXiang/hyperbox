import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// One action in Settings › Keyboard: its label and note on the left; on the right one line per
// key, as the keymap editors of VS Code and Zed show them: the caps, where the key comes from
// ("Built-in" or "Yours") and, for a key of one's own, its ×. A fixed label and × column keeps the
// last cap of every line at one x.
// A click on the row only moves the focus to it; Enter on the row or the + opens the recorder
// line under it (KeyRecorder): a stray click never starts a recording.
T.Control {
    id: row

    required property string action
    // KeyboardSettings: the page's state and acts.
    required property QtObject page
    required property QtObject words
    property bool first: false
    // Text search: the label part to mark. Key search: the portable text of the key to mark.
    property string query
    property string matchKeys

    readonly property string label: words.label(action)
    readonly property bool recording: page.recordingAction === action
    readonly property var keyList: Keymap.actions[action]?.keys ?? []
    readonly property string keysJson: JSON.stringify(keyList.map(k => [k.keys, k.builtIn]))
    readonly property var ownKeys: keyList.filter(k => !k.builtIn)
    readonly property var savedKeys: page.ownKeys.filter(k => k.action === action && keyList.some(b => b.builtIn && b.keys === k.keys))
    // The row's caption: the action's own note, then the note of each key of one's own.
    readonly property string caption: [words.note(action)].concat(ownKeys.map(k => words.ownNote(action, k.keys)))
        .concat(savedKeys.map(k => words.savedNote(k.keys)))
        .filter(t => t !== "").join(" ")
    // The + shows on hover, or with visible keyboard focus in the row; never while it records.
    readonly property bool plusShown: !recording && (hover.hovered || visualFocus || plusFocused || xFocused)
    property bool xFocused: false
    // The row's keys narrow enough to go under the text (a window of about 420 px).
    readonly property bool stacked: availableWidth <= 388
    // The recorder line is made the first time the row records, then kept: made in every row, the
    // lines were a third of the page's first open.
    property Item recorder: null
    property bool recorderMade: false
    onRecordingChanged: if (recording) recorderMade = true

    // KeyText markup and spoken words of the row's keys, for a screen reader.
    Accessible.role: Accessible.ListItem
    Accessible.name: {
        const built = keyList.filter(k => k.builtIn).map(k => words.spoken(k.presses)).join(", ")
        const own = ownKeys.map(k => words.spoken(k.presses)).join(", ")
        return own === "" ? qsTr("%1, key %2").arg(label).arg(built)
            : qsTr("%1, key %2; your key %3").arg(label).arg(built).arg(own)
    }

    activeFocusOnTab: true
    focusPolicy: Qt.TabFocus
    hoverEnabled: true
    Layout.fillWidth: true
    implicitWidth: 400
    implicitHeight: content.implicitHeight + topPadding + bottomPadding
    leftPadding: 16
    rightPadding: 16
    topPadding: 8
    bottomPadding: 8

    Keys.onPressed: event => {
        if (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier | Qt.ShiftModifier)) return
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            row.page.record(row, true)
        } else if (event.key === Qt.Key_Up || event.key === Qt.Key_Down || event.key === Qt.Key_Home || event.key === Qt.Key_End) {
            event.accepted = true
            row.page.moveFocus(row, event.key)
        }
    }

    TapHandler {
        id: tap
        // A click on another row ends a recording; on the row that records, the keys stay there.
        onTapped: {
            if (row.recording) return
            row.page.cancelRecording()
            row.forceActiveFocus(Qt.MouseFocusReason)
        }
    }
    HoverHandler { id: hover }

    // The parts of the key line: each key, built-in first, with its line and its motion. A
    // ListModel, so a key that comes or goes keeps the other keys' items (and the focus on them).
    ListModel { id: partModel }
    // A removed key stays in the line while it fades and its room closes; an added one opens its
    // room and fades in.
    property string going: ""
    property string coming: ""
    property real motion: 1
    property var shownKeys: []
    NumberAnimation {
        id: motionRun
        target: row
        property: "motion"
        from: 0
        to: 1
        easing.type: Easing.Linear
        onFinished: row.settle()
    }
    onMotionChanged: applyMotion()
    onKeysJsonChanged: Qt.callLater(syncKeys)
    Component.onCompleted: syncKeys()

    // ease-standard on x in [0, 1] (cubic-bezier(0.2, 0, 0, 1)), by bisection.
    function ease(x) {
        if (x <= 0) return 0
        if (x >= 1) return 1
        let lo = 0, hi = 1, t = x
        for (let n = 0; n < 20; n++) {
            t = (lo + hi) / 2
            const bx = 3 * (1 - t) * (1 - t) * t * 0.2 + t * t * t
            if (bx < x) lo = t
            else hi = t
        }
        return 3 * (1 - t) * t * t + t * t * t
    }
    function clamp(x) { return Math.max(0, Math.min(1, x)) }

    function syncKeys() {
        const next = keyList.map(k => ({ keys: k.keys, presses: k.presses, own: !k.builtIn }))
        const before = shownKeys
        shownKeys = next
        const removed = before.filter(b => !next.some(n => n.keys === b.keys))
        const added = next.filter(n => !before.some(b => b.keys === n.keys))
        const animate = partModel.count > 0 && Theme.motionScale > 0 && removed.length + added.length === 1
        motionRun.stop()
        going = animate && removed.length === 1 ? removed[0].keys : ""
        coming = animate && added.length === 1 ? added[0].keys : ""
        // The model: the keys now, and the key that goes at its old place.
        const list = next.slice()
        if (going !== "") list.splice(before.findIndex(b => b.keys === going), 0, removed[0])
        for (let i = 0; i < list.length; i++) {
            const item = { keys: list[i].keys, pressText: list[i].presses.join("‖"), own: list[i].own, room: 1, alpha: 1 }
            const at = indexOfPart(item.keys, i)
            if (at < 0) partModel.insert(i, item)
            else {
                if (at !== i) partModel.move(at, i, 1)
                partModel.setProperty(i, "own", item.own)
            }
        }
        while (partModel.count > list.length) partModel.remove(partModel.count - 1)
        if (going !== "" || coming !== "") {
            motion = 0
            motionRun.duration = (going !== "" ? 110 : 120) * Theme.motionScale
            motionRun.restart()
        } else {
            motion = 1
            applyMotion()
        }
    }
    function indexOfPart(keys, from) {
        for (let i = from; i < partModel.count; i++) if (partModel.get(i).keys === keys) return i
        return -1
    }
    // Each line's room (its height) and opacity in the motion: a going key fades at once (0–30 ms)
    // and its line closes from 25 ms; a coming key opens its line (full at 0.78 of the curve) and
    // fades in from 40 ms.
    function applyMotion() {
        for (let i = 0; i < partModel.count; i++) {
            const keys = partModel.get(i).keys
            let room = 1, alpha = 1
            if (keys === going) {
                const ms = motion * 110
                alpha = 1 - clamp(ms / 30)
                room = 1 - ease(clamp((ms - 25) / 85))
            } else if (keys === coming) {
                const ms = motion * 120
                room = clamp(ease(motion) / 0.78)
                alpha = clamp((ms - 40) / 50)
            }
            partModel.setProperty(i, "room", room)
            partModel.setProperty(i, "alpha", alpha)
        }
    }
    function settle() {
        if (going !== "") {
            const at = indexOfPart(going, 0)
            going = ""
            if (at >= 0) partModel.remove(at)
        }
        coming = ""
        motion = 1
        applyMotion()
        page.rowSettled(row)
    }

    // The source column: as wide as its longest word, so the caps of every line end at one x.
    readonly property FontMetrics sans: page.captionMetrics
    readonly property real sourceWidth: 12 + Math.ceil(Math.max(sans.advanceWidth(qsTr("Built-in")), sans.advanceWidth(qsTr("Yours"))))

    // Focus after a key goes: the next ×, the one before it, or the +.
    function focusAfterRemove(index, reason) {
        const xs = []
        for (const p of lines.children) if (p.isPart && p.isOwn && p.keysText !== going) xs.push(p)
        xs.sort((a, b) => a.index - b.index)
        const next = xs.find(p => p.index > index) ?? xs[xs.length - 1]
        // Focus the app moved: the ring (for a key act), and no tooltip until it leaves.
        const target = next ? next.removeButton : plus
        if (!target) return
        target.quietFocus = true
        target.forceActiveFocus(reason)
    }

    // The × of the key `keys`, once the row shows it (an Undo brings a key back).
    function focusKey(keys, reason) {
        for (const p of lines.children)
            if (p.isPart && p.keysText === keys && p.isOwn) {
                p.removeButton.forceActiveFocus(reason)
                return
            }
        forceActiveFocus(reason)
    }

    background: Item {
        // The card hover, as SettingRow draws it: inset 4 px with radius 8, so it never touches the
        // card's edge; the recording row keeps it. The keyboard focus ring sits on the same shape.
        Rectangle {
            anchors { fill: parent; margins: 4 }
            radius: Theme.radiusMd
            readonly property bool lit: row.recording || hover.hovered || tap.pressed
            color: tap.pressed && !row.recording ? Theme.surfaceCardPressed
                : lit ? Theme.surfaceCardHover : Qt.rgba(Theme.surfaceCardHover.r, Theme.surfaceCardHover.g, Theme.surfaceCardHover.b, 0)
            StateFade on color { instant: () => row.recording || hover.hovered || tap.pressed }
            FocusRing { visible: row.visualFocus; radius: Theme.radiusMd }
        }
        // The divider: the card's line at 55%, inset 16 px; none on the card's first row.
        Rectangle {
            visible: !row.first
            anchors { top: parent.top; left: parent.left; right: parent.right; leftMargin: 16; rightMargin: 16 }
            height: 1
            color: Theme.lineStrong
            opacity: 0.55
        }
    }

    contentItem: ColumnLayout {
        id: content
        spacing: 0

        GridLayout {
            id: mainLine
            Layout.fillWidth: true
            columns: row.stacked ? 1 : 2
            columnSpacing: 24
            rowSpacing: 8

            ColumnLayout {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                Layout.minimumWidth: 0
                spacing: 2

                Loader {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Theme.px(20)
                    sourceComponent: row.query !== "" ? markedTitle : plainTitle
                }
                KeyText {
                    visible: row.caption !== ""
                    Layout.fillWidth: true
                    Layout.maximumWidth: Math.min(implicitWidth, 560)
                    style: Theme.text.row
                    lineHeight: Theme.px(18)
                    color: Theme.fgSubtle
                    text: row.caption
                }
            }

            // The key column: one line per key, right-aligned (left-aligned when stacked).
            Column {
                id: lines
                Layout.alignment: (row.stacked ? Qt.AlignLeft : Qt.AlignRight) | Qt.AlignTop
                Repeater {
                    model: partModel
                    delegate: KeyLine {}
                }
            }
        }

        // The recorder line: the hint at the left; the field, an offer and Cancel at the right.
        // It clips only while its height moves: at rest a control's focus ring and border (2 px
        // past its box) stay whole, in the row's bottom padding.
        Item {
            id: recorderBox
            Layout.fillWidth: true
            clip: grow.running
            readonly property real openHeight: (recorderLine.item?.implicitHeight ?? 0) + 8
            implicitHeight: row.recording ? openHeight : 0
            Behavior on implicitHeight {
                NumberAnimation {
                    id: grow
                    duration: (row.recording ? 80 : 120) * Theme.motionScale
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
            }
            visible: implicitHeight > 0

            Loader {
                id: recorderLine
                anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 8; rightMargin: -8 }
                active: row.recorderMade
                sourceComponent: Component {
                    GridLayout {
                        readonly property bool wraps: row.availableWidth < 560
                        columns: wraps ? 1 : 2
                        columnSpacing: 16
                        rowSpacing: 8
                        opacity: row.recording ? 1 : 0
                        Behavior on opacity {
                            NumberAnimation { duration: (row.recording ? 60 : 10) * Theme.motionScale }
                        }

                        KeyHint {
                            id: hint
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            readonly property var line: row.recording ? row.words.recorderLine(recorder.status, row.action, recorder.presses) : ({ text: "", tone: "info" })
                            tone: line.tone
                            text: line.text
                        }
                        RowLayout {
                            Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                            spacing: 8
                            KeyRecorder {
                                id: recorder
                                Component.onCompleted: row.recorder = this
                                action: row.action
                                enabled: row.recording
                                onKept: keys => row.page.keep(row, keys)
                                onCancelled: row.page.cancelRecording(true)
                                onReplaceAsked: keys => row.page.replace(row, keys)
                            }
                            Button {
                                id: offerButton
                                visible: recorder.offering
                                variant: "primary"
                                size: "sm"
                                Layout.preferredHeight: Theme.controlMd
                                forceState: recorder.offering && recorder.activeFocus ? "focus" : ""
                                focusPolicy: Qt.NoFocus
                                text: hint.line.offer ?? ""
                                onClicked: row.page.replace(row, recorder.keysText)
                            }
                            Button {
                                id: cancelButton
                                variant: "ghost"
                                size: "sm"
                                Layout.preferredHeight: Theme.controlMd
                                focusPolicy: Qt.NoFocus
                                kbd: "Esc"
                                text: qsTr("Cancel")
                                onClicked: row.page.cancelRecording(false)
                            }
                        }
                    }
                }
            }
        }
    }

    // The + : 22 × 22, 10 px before the first cap of the first line, taking no room. Made in the
    // first line; `plus` is that button.
    property IconButton plus: null
    readonly property bool plusFocused: plus ? plus.visualFocus : false
    Component {
        id: plusComponent
        IconButton {
            width: 22
            height: 22
            size: "sm"
            onRow: true
            icon.name: "plus"
            text: qsTr("Add a key to %1").arg(row.label)
            tooltipAbove: true
            tooltipAlign: "start"
            opacity: row.plusShown ? 1 : 0
            visible: !row.recording
            Behavior on opacity {
                enabled: !row.plusShown
                NumberAnimation { duration: 120 * Theme.motionScale }
            }
            onClicked: row.page.record(row, visualFocus)
            Component.onCompleted: row.plus = this
        }
    }


    // One key: its caps, its source and its × (an empty × column for a built-in key). The first
    // line holds the +, 10 px before its first cap.
    component KeyLine: Item {
        id: part
        required property int index
        required property string keys
        required property string pressText
        required property bool own
        required property real room
        required property real alpha
        readonly property bool isPart: true
        readonly property bool isOwn: own
        readonly property string keysText: keys
        readonly property var presses: pressText.split("‖")
        readonly property alias removeButton: removeX
        readonly property bool matched: row.matchKeys !== "" && keys === row.matchKeys
        // A line is 22 px, 6 px under the one above it.
        readonly property int pitch: index > 0 ? 28 : 22

        anchors.right: row.stacked ? undefined : parent.right
        width: partRow.implicitWidth
        height: Math.round(pitch * room)
        clip: room < 1
        opacity: alpha

        Loader {
            active: part.index === 0
            x: partRow.x + caps.x - 32
            anchors.bottom: partRow.bottom
            sourceComponent: plusComponent
        }
        Row {
            id: partRow
            anchors { right: parent.right; bottom: parent.bottom }
            height: 22
            KeyCaps {
                id: caps
                anchors.verticalCenter: parent.verticalCenter
                presses: part.presses
                keyColor: part.matched ? Theme.surfaceSelected : Theme.surface
                edgeColor: part.matched ? Theme.fg : Theme.lineStrong
                flat: part.matched
            }
            Label {
                anchors.verticalCenter: parent.verticalCenter
                // Stacked under the text, the lines start at the left: the word follows the caps.
                width: row.stacked ? implicitWidth : row.sourceWidth
                leftPadding: row.stacked ? 8 : 0
                horizontalAlignment: row.stacked ? Text.AlignLeft : Text.AlignRight
                style: Theme.text.caption
                color: Theme.fgSubtle
                text: part.own ? qsTr("Yours") : qsTr("Built-in")
                Accessible.ignored: true
            }
            // The × column: 22 px, empty for a built-in key.
            Item {
                width: part.own ? 2 : 22
                height: 1
            }
            // The × : 20 × 20 (a 24 × 24 hit area).
            IconButton {
                id: removeX
                visible: part.own
                anchors.verticalCenter: parent.verticalCenter
                width: 20
                height: 20
                size: "sm"
                onRow: true
                icon.name: "x"
                text: qsTr("Remove %1 from %2").arg(row.words.spoken(part.presses)).arg(row.label)
                tooltipKeyText: qsTr("Remove %1 from %2").arg(row.words.cap(part.presses)).arg(row.label)
                tooltipAbove: part.index === 0
                tooltipAlign: "end"
                enabled: part.keys !== row.going
                onVisualFocusChanged: row.xFocused = visualFocus
                onClicked: row.page.removeKey(row, part.keys, part.presses, part.index, visualFocus)
                // A 24 × 24 hit area: 2 px past the drawing on each side.
                containmentMask: Item {
                    parent: removeX
                    x: -2
                    y: -2
                    width: 24
                    height: 24
                }
            }
        }
    }

    Component {
        id: plainTitle
        Label {
            style: Theme.text.heading
            font.weight: 500
            color: Theme.fg
            elide: Text.ElideRight
            text: row.label
        }
    }
    Component {
        id: markedTitle
        MarkedLabel {
            implicitHeight: Theme.px(20)
            style: Theme.text.heading
            text: row.label
            query: row.query
        }
    }
}
