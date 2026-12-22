import QtQuick
import QtQuick.Shapes
import Hyperbox.Ui

// The brand mark that Icon draws once it shows. `parent.parent` is the Icon.
Item {
    id: root

    readonly property Icon icon: parent?.parent ?? null

    Repeater {
        model: root.icon?.brand ?? []
        Shape {
            id: part
            required property var modelData
            readonly property real grid: root.icon.size / 48
            anchors.fill: parent
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(part.grid, part.grid)
                strokeColor: "transparent"
                fillColor: part.modelData.color ?? root.icon.color
                PathSvg { path: part.modelData.path }
            }
        }
    }
}
