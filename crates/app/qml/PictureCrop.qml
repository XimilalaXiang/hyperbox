import QtQuick

// A rect of a picture, over `ground` when it covers what is under it.
Rectangle {
    id: crop
    property color ground: "transparent"
    property Item picture: null
    property real fromX: 0
    property real fromY: 0
    color: ground
    clip: true
    ShaderEffect {
        property var source: crop.picture
        visible: crop.picture !== null
        x: -crop.fromX
        y: -crop.fromY
        width: crop.picture?.width ?? 0
        height: crop.picture?.height ?? 0
    }
}
