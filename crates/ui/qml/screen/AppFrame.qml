import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// The window frame of a screen: its panes side by side, left to right, on the canvas. Each pane
// states its own width rule (Rail: rail-width; ListPane: list-width; ReaderPane: fills the rest).
// A screen that also puts one pane below another gives every pane its cell (Layout.row, Layout.column).
//
//     AppFrame {
//         Rail {}
//         ListPane { … }
//         ReaderPane { … }
//     }
//
// Islands (after JetBrains' Islands theme): the frame is chrome, and each work pane is an island
// on it, `islandGap` apart. A pane without a ground of its own (the reader) names itself in
// `island`; the frame draws its ground under it.
Rectangle {
    id: frame

    default property alias panes: row.data
    // The narrowest width that fits every pane's minimum: the window's minimum width.
    readonly property real minimumWidth: row.Layout.minimumWidth
    property bool islands: false
    readonly property int islandGap: islands ? 6 : 0
    property Item island: null

    color: islands ? Theme.navGround : Theme.canvas

    Rectangle {
        visible: frame.islands && frame.island !== null && frame.island.visible
        x: frame.island?.x ?? 0
        y: frame.island?.y ?? 0
        width: frame.island?.width ?? 0
        height: frame.island?.height ?? 0
        radius: Theme.radiusMd
        color: Theme.island
    }

    GridLayout {
        id: row
        anchors.fill: parent
        rowSpacing: 0
        columnSpacing: 0
    }
}
