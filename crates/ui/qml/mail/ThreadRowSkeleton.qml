import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Placeholder rows while a folder loads for the first time: ThreadRowSkeleton { rows: 6 }.
// Bars share the real row layout in both densities. They appear only after delay-skeleton, so a fast load never
// flashes, then pulse 1 → 0.6, each row offset by stagger-skeleton; static at 0.8 under reduced motion.
ColumnLayout {
    id: root

    property int rows: 6
    property string density: "compact"
    property bool wide: false
    readonly property int rowHeight: density === "comfortable" ? Theme.rowComfortable : Theme.rowCompact
    // The wait before the rows show, in ms (Theme.timing.delaySkeleton).
    property int delay: Theme.timing.delaySkeleton

    readonly property bool moving: Theme.motionScale > 0
    // ThreadRowSkeleton: the bar widths of the name and the line column, in percent, row by row.
    readonly property var widths: [[64, 72], [52, 88], [70, 60], [58, 80], [66, 70], [48, 92]]

    // False hides the rows; true shows them again after their own delay. A kept skeleton (the
    // list end's) waits for each load as a new one does.
    property bool active: true

    spacing: 1
    visible: active && shown.done
    Accessible.role: Accessible.Indicator
    Accessible.name: qsTr("Loading mail")

    Timer {
        id: shown
        property bool done: root.delay <= 0
        interval: root.delay
        running: root.active && !done
        onTriggered: done = true
    }
    onActiveChanged: if (!active) shown.done = Qt.binding(() => root.delay <= 0)

    // A column cell with a pill bar `percent` of its width, left-aligned (CSS `width: 64%`). The
    // percentage is the bar's own size rule: Qt layouts have no percent size, and stretch factors do
    // not share space in proportion (measured: 64/36 of 112 px gave 56/56 and 86/26).
    component Bar: Item {
        id: bar
        property int percent: 100
        implicitHeight: Theme.text.row.lineHeight
        Rectangle {
            anchors { left: parent.left; verticalCenter: parent.verticalCenter }
            width: bar.width * bar.percent / 100
            height: 8
            radius: 4
            color: Theme.surfaceSelected // --skeleton in a list
        }
    }

    Repeater {
        model: root.rows
        delegate: ThreadRowLayout {
            id: skeletonRow
            required property int index
            readonly property var barWidths: root.widths[index % root.widths.length]
            density: root.density
            wide: root.wide
            Layout.fillWidth: true
            enabled: false
            focusPolicy: Qt.NoFocus
            Accessible.ignored: true
            opacity: root.moving ? 1 : 0.8

            avatarComponent: Rectangle {
                implicitWidth: skeletonRow.avatarSize
                implicitHeight: skeletonRow.avatarSize
                radius: width / 2
                color: Theme.surfaceSelected
            }
            senderItems: Bar {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                percent: skeletonRow.barWidths[0]
            }
            subjectItems: Bar {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                percent: skeletonRow.barWidths[1]
            }
            metaItems: [
                // Compact rows always reserve space for the account mark.
                Item { visible: !skeletonRow.comfortable; implicitWidth: 6 },
                Bar {
                    implicitWidth: skeletonRow.timeWidth
                    implicitHeight: Theme.text.caption.lineHeight
                }
            ]

            // hb-pulse: 1 → 0.6 over duration-pulse, alternating, after the row's stagger.
            SequentialAnimation {
                running: root.moving && root.visible && root.WindowExposure.exposed
                onRunningChanged: if (!running) skeletonRow.opacity = Qt.binding(() => root.moving ? 1 : 0.8)
                PauseAnimation { duration: skeletonRow.index * Theme.timing.staggerSkeleton }
                SequentialAnimation {
                    loops: Animation.Infinite
                    OpacityAnimator { target: skeletonRow; from: 1; to: 0.6; duration: Theme.duration.pulse; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                    OpacityAnimator { target: skeletonRow; from: 0.6; to: 1; duration: Theme.duration.pulse; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                }
            }
        }
    }
}
