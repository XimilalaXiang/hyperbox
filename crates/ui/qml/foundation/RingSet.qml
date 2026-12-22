import QtQuick

// What Rings draws once it shows. `parent` is the Rings.
Item {
    id: root

    readonly property Item host: parent

    Repeater {
        model: root.host ? root.host.rings.slice().reverse() : []
        delegate: Rectangle {
            required property var modelData
            anchors.fill: parent
            anchors.margins: -modelData.width
            radius: root.host.radius + modelData.width
            color: "transparent"
            border.width: modelData.width
            border.color: modelData.color
        }
    }
}
