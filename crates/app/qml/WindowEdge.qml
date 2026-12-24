import QtQuick
import Hyperbox
import Hyperbox.Ui

// The window's frame where the app draws it (Platform.appWindowFrame: Linux, with the title bar
// hidden): the edges and corners that resize the window, a hairline outline, and round corners
// where the window can be see-through (Wayland; `cpp/window_chrome_linux.cpp` draws the shadow
// around them). A window that fills the screen has no edges and no outline.
Item {
    id: root

    required property Window window
    // The app draws the frame: Main takes the desktop's away.
    property bool active: false
    // The window's corners: 0 is square.
    property real radius: 0

    readonly property bool fills: window.visibility === Window.Maximized || window.visibility === Window.FullScreen
    // The edge that takes the pointer, inside the window: it fits in the islands' ground.
    readonly property real grip: 5
    readonly property real cornerGrip: 12

    anchors.fill: parent
    visible: active

    component Grip: MouseArea {
        required property int edges
        cursorShape: edges === (Qt.TopEdge | Qt.LeftEdge) || edges === (Qt.BottomEdge | Qt.RightEdge) ? Qt.SizeFDiagCursor
            : edges === (Qt.TopEdge | Qt.RightEdge) || edges === (Qt.BottomEdge | Qt.LeftEdge) ? Qt.SizeBDiagCursor
            : edges & (Qt.LeftEdge | Qt.RightEdge) ? Qt.SizeHorCursor : Qt.SizeVerCursor
        onPressed: root.window.startSystemResize(edges)
    }

    Item {
        objectName: "grips"
        anchors.fill: parent
        visible: !root.fills
        Grip { edges: Qt.TopEdge; anchors { left: parent.left; right: parent.right; top: parent.top } height: root.grip }
        Grip { edges: Qt.BottomEdge; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: root.grip }
        Grip { edges: Qt.LeftEdge; anchors { left: parent.left; top: parent.top; bottom: parent.bottom } width: root.grip }
        Grip { edges: Qt.RightEdge; anchors { right: parent.right; top: parent.top; bottom: parent.bottom } width: root.grip }
        Repeater {
            model: [Qt.TopEdge | Qt.LeftEdge, Qt.TopEdge | Qt.RightEdge, Qt.BottomEdge | Qt.LeftEdge, Qt.BottomEdge | Qt.RightEdge]
            // Two arms along the edges: a control near the corner (Close) keeps its middle.
            Item {
                id: corner
                required property int modelData
                anchors {
                    left: modelData & Qt.LeftEdge ? parent.left : undefined
                    right: modelData & Qt.RightEdge ? parent.right : undefined
                    top: modelData & Qt.TopEdge ? parent.top : undefined
                    bottom: modelData & Qt.BottomEdge ? parent.bottom : undefined
                }
                width: root.cornerGrip
                height: root.cornerGrip
                Grip {
                    edges: corner.modelData
                    anchors {
                        left: parent.left
                        right: parent.right
                        top: corner.modelData & Qt.TopEdge ? parent.top : undefined
                        bottom: corner.modelData & Qt.BottomEdge ? parent.bottom : undefined
                    }
                    height: root.grip
                }
                Grip {
                    edges: corner.modelData
                    anchors {
                        top: parent.top
                        bottom: parent.bottom
                        left: corner.modelData & Qt.LeftEdge ? parent.left : undefined
                        right: corner.modelData & Qt.RightEdge ? parent.right : undefined
                    }
                    width: root.grip
                }
            }
        }
    }

    WindowCorners { anchors.fill: parent; radius: root.radius }
    Rectangle {
        anchors.fill: parent
        visible: !root.fills
        color: "transparent"
        radius: root.radius
        border { width: 1; color: Theme.line }
    }
}
