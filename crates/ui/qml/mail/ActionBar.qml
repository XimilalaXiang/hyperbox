import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The floating bar for checked threads (Hyperbox UI ActionBar README), 24 px
// above the bottom of its parent, centered: the count, Clear, then Archive, Move, Star, Read or
// Unread, Delete and More. Keys show in the tooltips only.
//     ActionBar { parent: readerPane; count: 3; onArchiveClicked: … }
//     bar.open() when the first row is checked, bar.close() when none is.
// `place`: outside the Inbox, Archive reads "Move to Inbox"; in Trash, Delete reads "Delete forever".
// `moveBlocked` (or `deleteBlocked`) disables the action with that reason in its tooltip;
// `showMoveReason()` (the V key) shows it above Move at once, for duration-toast-life.
// `compact` (a narrow window) shows the actions as icon buttons; so does a full bar that does not
// fit its parent (a narrow reader, a large text size).
T.Popup {
    id: control

    property int count
    property bool compact: false
    // The width of the bar with labels, kept while the icons show, so the choice does not flip on
    // its own result. A new text size or font measures it again.
    property real fullWidth: 0
    readonly property string fullKey: Theme.textScale + " " + Theme.fontSans
    onFullKeyChanged: fullWidth = 0
    function measure() { if (!iconsOnly && spread === 1) fullWidth = bar.implicitWidth }
    readonly property bool iconsOnly: compact || (parent !== null && fullWidth > parent.width - 2 * Theme.space4)
    // A pane that opens or closes moves the bar's middle and can change its form: hold() before the
    // change, glide() after it, and the bar goes there while its labels fold in or out.
    property real away: 0
    property bool held: false
    property bool travelling: false
    property real heldAt: 0
    // How far the labels are out: 0 only icons, 1 whole labels.
    property real spread: iconsOnly ? 0 : 1
    Behavior on spread {
        enabled: control.travelling
        NumberAnimation { duration: Theme.duration.slow * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
    }
    // From the pane, not from the bar: Qt puts a popup in its new place after the pane changes.
    function middle() { return control.parent.mapToItem(null, control.parent.width / 2, 0).x }
    function hold() {
        if (!opened) return
        travel.stop()
        heldAt = middle() + away
        held = travelling = true
    }
    function glide() {
        if (!held) return
        stay()
        held = false
        travel.from = away
        travel.start()
    }
    function stay() { away = heldAt - middle() }
    Connections {
        target: control.held ? control.parent : null
        function onXChanged() { control.stay() }
        function onWidthChanged() { control.stay() }
    }
    NumberAnimation {
        id: travel
        target: control
        property: "away"
        to: 0
        duration: Theme.duration.slow * Theme.motionScale
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
        onFinished: control.travelling = false
    }
    // inbox | folder | trash
    property string place: "inbox"
    readonly property bool outside: place === "folder" || place === "trash"
    // "Mark as read", or "Mark as unread" when every checked thread is read.
    property string markLabel: qsTr("Mark as read")
    // "Star", or "Unstar" when every checked thread has a star.
    property string starLabel: qsTr("Star")
    property string moveBlocked
    property string deleteBlocked
    // The selection menu is open: More shows its active state.
    property bool menuOpen: false

    signal clearClicked()
    signal archiveClicked()
    signal moveClicked()
    signal starClicked()
    signal markClicked()
    signal deleteClicked()
    // More: the selection menu opens above the bar, at its right edge (`button`).
    signal menuRequested(Item button)

    readonly property bool unreadMark: markLabel === qsTr("Mark as unread")
    readonly property bool allStarred: starLabel === qsTr("Unstar")
    // `label` on the bar, `tip` in the tooltip and for screen readers, `wide` the longer label
    // whose width the button keeps (a swap never moves a button under the pointer).
    readonly property var actions: [
        { key: "archive", icon: outside ? "inbox" : "archive", label: outside ? qsTr("Move to Inbox") : qsTr("Archive"), kbd: Keymap.hint("mail.archive") },
        { key: "move", icon: "move", label: qsTr("Move"), tip: qsTr("Move to folder"), kbd: Keymap.hint("mail.move"), blocked: moveBlocked },
        { key: "star", icon: allStarred ? "star-fill" : "star", label: starLabel, wide: qsTr("Unstar"), kbd: Keymap.hint("mail.star") },
        { key: "mark", icon: unreadMark ? "mark-unread" : "mark-read", label: unreadMark ? qsTr("Unread") : qsTr("Read"),
          wide: qsTr("Unread"), tip: markLabel, kbd: Keymap.hint("mail.toggleRead") },
        { key: "delete", icon: "trash", label: place === "trash" ? qsTr("Delete forever") : qsTr("Delete"), kbd: Keymap.hint("mail.delete"), blocked: deleteBlocked }
    ]
    function trigger(key) {
        ({ archive: archiveClicked, move: moveClicked, star: starClicked, mark: markClicked, delete: deleteClicked })[key]()
    }

    // The V key on a blocked Move: its reason at once, for duration-toast-life.
    property bool moveReasonShown: false
    function showMoveReason() {
        if (moveBlocked === "") return
        moveReasonShown = true
        moveReason.restart()
    }
    Timer {
        id: moveReason
        interval: Theme.timing.durationToastLife
        onTriggered: control.moveReasonShown = false
    }

    x: Math.round(((parent ? parent.width : 0) - width) / 2 + away)
    y: (parent ? parent.height : 0) - height - Theme.space6
    implicitWidth: implicitContentWidth
    implicitHeight: implicitContentHeight
    padding: 0
    closePolicy: T.Popup.NoAutoClose
    // The list keeps the keyboard focus; the bar is reached with the pointer (F6 is a follow-up).
    focus: false

    contentItem: T.Control {
        id: bar

        implicitWidth: Math.round(implicitContentWidth + leftPadding + rightPadding)
        // Later, not in the width's own update: the choice changes the row, and so this width.
        onImplicitWidthChanged: Qt.callLater(control.measure)
        implicitHeight: 44
        // .hb-actionbar: height 44px, padding 0 6px 0 14px, gap 2px; compact: padding-left 12px.
        leftPadding: 12 + 2 * control.spread
        rightPadding: 6
        topPadding: 0
        bottomPadding: 0
        Accessible.role: Accessible.ToolBar
        Accessible.name: qsTr("%1 selected").arg(control.count)

        background: Surface {
            level: Theme.shadow.popover
            radius: Theme.radiusLg
            color: Theme.surfaceRaised
        }

        contentItem: RowLayout {
            spacing: 2

            // .hb-actionbar__count: 500 13px/16px, tabular figures, margin-right 2px.
            Label {
                Layout.rightMargin: 2
                style: Theme.text.label
                font.features: { "tnum": 1 }
                text: qsTr("%1 selected").arg(control.count.toLocaleString(Format.locale, "f", 0))
            }
            IconButton {
                size: "sm"
                onCard: true
                tooltipAbove: true
                icon.name: "x"
                text: qsTr("Clear selection")
                kbd: "Esc"
                onClicked: control.clearClicked()
            }
            // .hb-actionbar__sep: 1 × 20 px, margin 0 6px.
            Rectangle {
                Layout.leftMargin: 6
                Layout.rightMargin: 6
                implicitWidth: 1
                implicitHeight: 20
                color: Theme.line
            }

            Repeater {
                model: control.spread > 0 ? control.actions : []
                delegate: Item {
                    id: slot
                    required property var modelData
                    // Folded, it has the size of an icon button, and the icon the same place in it.
                    Layout.preferredWidth: Theme.controlSm + (action.width - Theme.controlSm) * control.spread
                    implicitHeight: action.height
                    clip: control.spread < 1
                    Button {
                        id: action
                        readonly property var modelData: slot.modelData
                        x: ((Theme.controlSm - iconSize) / 2 - leftPadding) * (1 - control.spread)
                        variant: "ghost"
                        size: "sm"
                        onCard: true
                        tooltipAbove: true
                        leading: true
                        icon.name: modelData.icon
                        text: modelData.label
                        kbd: modelData.kbd
                        enabled: !modelData.blocked
                        tooltip: modelData.blocked || modelData.tip || ""
                        tooltipShown: modelData.key === "move" && control.moveReasonShown
                        Accessible.name: modelData.tip ?? modelData.label
                        // A label that swaps keeps the width of the longer one.
                        width: Math.max(implicitWidth, wide.implicitWidth)
                        Button {
                            id: wide
                            visible: false
                            size: "sm"
                            icon.name: action.icon.name
                            text: action.modelData.wide ?? ""
                        }
                        onClicked: control.trigger(modelData.key)
                    }
                }
            }
            Repeater {
                model: control.spread > 0 ? [] : control.actions
                delegate: IconButton {
                    required property var modelData
                    size: "sm"
                    onCard: true
                    tooltipAbove: true
                    icon.name: modelData.icon
                    text: modelData.tip ?? modelData.label
                    kbd: modelData.kbd
                    enabled: !modelData.blocked
                    tooltip: modelData.blocked ?? ""
                    tooltipShown: modelData.key === "move" && control.moveReasonShown
                    onClicked: control.trigger(modelData.key)
                }
            }
            IconButton {
                id: more
                size: "sm"
                onCard: true
                tooltipAbove: true
                icon.name: "more"
                text: qsTr("More actions")
                active: control.menuOpen
                onClicked: control.menuRequested(more)
            }
        }
    }

    // In: opacity and translateY 8 → 0 over duration-base (ease-enter); at motion scale 0 it only
    // fades. Out: opacity over duration-exit.
    enter: Transition {
        ParallelAnimation {
            OpacityAnimator {
                target: bar
                from: 0
                to: 1
                duration: Theme.fade(Theme.duration.base)
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Theme.motionScale > 0 ? Theme.easing.enter : Theme.easing.standard
            }
            YAnimator {
                target: bar
                from: 8
                to: 0
                duration: Theme.duration.base * Theme.motionScale
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Theme.easing.enter
            }
        }
    }
    exit: Transition {
        OpacityAnimator {
            target: bar
            from: 1
            to: 0
            duration: Theme.fade(Theme.duration.exit)
            easing.type: Easing.BezierSpline
            easing.bezierCurve: Theme.easing.exit
        }
    }
}
