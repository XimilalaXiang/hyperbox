import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Placeholder bars for content on its way, as wide and as tall as the real lines:
//     Skeleton { Layout.fillWidth: true; lines: [42, 96, 90, 64] }
// It shows after delay-skeleton. The bars pulse, each one stagger-skeleton later than the one
// above; at motion scale 0 they are still, at 0.8 opacity. The host crossfades real content in.
ColumnLayout {
    id: root

    // Each bar's width, in % of the skeleton's width.
    property list<int> lines: [100]
    property int barHeight: 8
    // --skeleton: Theme.surfaceCardPressed on a card, Theme.surfaceRaisedSelected on a popover.
    property color color: Theme.surfaceSelected
    property string label: qsTr("Loading")
    property int delay: Theme.timing.delaySkeleton
    property bool pending: true
    onPendingChanged: if (!pending) shown = false
    // True after a continuous wait of delay ms.
    property bool shown: false

    // CSS gap: 10px by default.
    spacing: 10
    opacity: shown ? 1 : 0
    Accessible.role: Accessible.StatusBar
    Accessible.name: label
    Accessible.ignored: !shown

    Timer {
        interval: root.delay
        running: root.pending
        onTriggered: root.shown = true
    }

    Repeater {
        model: root.lines
        Rectangle {
            id: bar
            required property int modelData
            required property int index
            // A CSS percentage width: a share of the skeleton.
            Layout.fillWidth: true
            Layout.maximumWidth: root.width * modelData / 100
            implicitHeight: root.barHeight
            radius: height / 2
            color: root.color
            // CSS: still at 0.8 when motion is reduced.
            readonly property real rest: Theme.motionScale > 0 ? 1 : 0.8
            opacity: rest

            // Loops are never scaled; they stop at motion scale 0.
            SequentialAnimation {
                running: root.shown && Theme.motionScale > 0 && root.visible && root.WindowExposure.exposed
                // A stopped animator writes its last value over the binding's: take the rest again.
                onRunningChanged: if (!running) bar.opacity = Qt.binding(() => bar.rest)
                PauseAnimation { duration: bar.index * Theme.timing.staggerSkeleton }
                SequentialAnimation {
                    loops: Animation.Infinite
                    OpacityAnimator {
                        target: bar
                        from: 1
                        to: 0.6
                        duration: Theme.duration.pulse
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: Theme.easing.pulse
                    }
                    OpacityAnimator {
                        target: bar
                        from: 0.6
                        to: 1
                        duration: Theme.duration.pulse
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: Theme.easing.pulse
                    }
                }
            }
        }
    }
}
