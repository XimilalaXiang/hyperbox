import QtQuick
import QtQuick.Shapes
import Hyperbox.Ui

// The outline that Icon draws once it shows. `parent.parent` is the Icon.
Shape {
    id: root

    readonly property Icon icon: parent?.parent ?? null
    readonly property real grid: (icon?.size ?? 0) / 24

    preferredRendererType: Shape.CurveRenderer
    ShapePath {
        scale: Qt.size(root.grid, root.grid)
        strokeColor: root.icon?.ink ?? "transparent"
        strokeWidth: (root.icon?.stroke ?? 0) * root.grid
        fillColor: root.icon?.name.endsWith("-fill") ? root.icon.ink : "transparent"
        capStyle: ShapePath.RoundCap
        joinStyle: ShapePath.RoundJoin
        PathSvg { path: root.icon?.path || (Icons.paths[root.icon?.name] ?? "") }
    }
}
