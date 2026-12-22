import QtQuick
import Hyperbox.Ui

// A thin progress line (.hb-tile__bar, .hb-qv__progress): an accent fill on a `line` track.
// `value` 0 … 1 is real progress, never eased. A negative `value` (the size is not known yet)
// sweeps a short segment along the track, on the render thread; with reduced motion the track
// stays still.
//     ProgressLine { width: 240; height: 2; value: received / total }
Rectangle {
    id: root

    property real value: -1
    // The fill; a paused transfer (updates.md U4 offline) draws it in fg-subtle.
    property color fillColor: Theme.accentSolid
    readonly property bool known: value >= 0

    implicitHeight: 2
    radius: height / 2
    color: Theme.line
    clip: true
    Accessible.role: Accessible.ProgressBar

    Rectangle {
        visible: root.known
        width: root.width * Math.min(1, root.value) // a progress fill: a share of the track
        height: root.height
        radius: root.radius
        color: root.fillColor
    }
    Rectangle {
        id: sweep
        visible: !root.known && Theme.motionScale > 0
        width: Math.round(root.width * 0.3)
        height: root.height
        radius: root.radius
        color: Theme.accentSolid
        XAnimator {
            target: sweep
            running: sweep.visible && root.visible && root.WindowExposure.exposed
            loops: Animation.Infinite
            from: -sweep.width
            to: root.width
            duration: Theme.duration.pulse
            easing.type: Easing.BezierSpline
            easing.bezierCurve: Theme.easing.pulse
        }
    }
}
