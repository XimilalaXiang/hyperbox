import QtQuick
import QtQuick.Shapes
import Hyperbox.Ui

// A sync or busy indicator. At motion scale 0 it does not turn: a decorative spinner (one next to
// its own status text) disappears, and a spinner that stands alone shows its label instead. A
// decorative spinner draws nothing then even when its host binds `visible` itself: a host that
// showed it by state printed "Loading…" into the 14 px slot over its own text.
Item {
    id: root

    property int size: 14
    property color color: Theme.fgMuted
    property bool decorative: false
    property string label: qsTr("Loading…")
    // The label style when the label replaces the spinner.
    property QtObject labelStyle: Theme.text.caption

    readonly property bool moving: Theme.motionScale > 0

    visible: moving || !decorative
    implicitWidth: moving ? size : decorative ? 0 : text.implicitWidth
    implicitHeight: moving ? size : decorative ? 0 : text.implicitHeight

    Accessible.role: Accessible.Indicator
    Accessible.name: label
    Accessible.ignored: decorative

    // The ring (a Shape and an endless animation) exists only while the spinner shows: thread
    // rows, buttons and sidebar rows each hold a hidden spinner, and made at start they cost
    // thousands of objects.
    Loader {
        anchors.centerIn: parent
        active: root.visible && root.moving
        sourceComponent: Shape {
            id: ring
            width: root.size
            height: root.size
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(root.size / 24, root.size / 24)
                strokeColor: Qt.alpha(root.color, 0.25)
                strokeWidth: 2.5 * root.size / 24
                fillColor: "transparent"
                PathSvg { path: "M21 12a9 9 0 1 1 -18 0a9 9 0 1 1 18 0" }
            }
            ShapePath {
                scale: Qt.size(root.size / 24, root.size / 24)
                strokeColor: root.color
                strokeWidth: 2.5 * root.size / 24
                fillColor: "transparent"
                capStyle: ShapePath.RoundCap
                PathSvg { path: "M21 12a9 9 0 0 0-9-9" }
            }
            RotationAnimator {
                target: ring
                running: root.visible && root.moving && root.WindowExposure.exposed
                from: 0
                to: 360
                duration: Theme.duration.spin
                loops: Animation.Infinite
            }
        }
    }

    Label {
        id: text
        visible: !root.moving && !root.decorative
        anchors.centerIn: parent
        style: root.labelStyle
        color: root.color
        text: root.label
    }
}
