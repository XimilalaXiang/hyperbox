import QtQuick
import Hyperbox.Ui

// A person's initials in a circle. Avatar { name: "Lina Haddad"; size: 32 }. Decoration: the name
// is always shown next to it, so screen readers skip it.
Rectangle {
    id: root

    property url photoSource
    property string name
    property int size: 28

    // One letter at 24 px and below, else first and last initial.
    function initials(name, one) {
        const parts = String(name || "?").trim().split(/\s+/)
        const first = ((parts[0] || "")[0] || "?").toUpperCase()
        if (one || parts.length < 2) return first
        return first + (parts[parts.length - 1][0] || "").toUpperCase()
    }

    implicitWidth: size
    implicitHeight: size
    radius: size / 2
    color: photo.item && photo.item.ready ? "transparent" : Theme.surfacePressed
    border.width: photo.item && photo.item.ready ? 0 : 1
    border.color: Theme.line
    Accessible.ignored: true

    // Sample the cached photo directly, without an offscreen mask per row. Without shaders the
    // initials stay.
    Loader {
        id: photo
        anchors.fill: parent
        active: Graphics.shaders && root.photoSource.toString().length > 0
        sourceComponent: Item {
            readonly property bool ready: image.status === Image.Ready
            Image {
                id: image
                source: root.photoSource
                asynchronous: true
                smooth: true
                mipmap: true
                visible: false
            }
            ShaderEffect {
                anchors.fill: parent
                visible: parent.ready
                readonly property var source: image
                readonly property vector2d crop: {
                    const w = Math.max(1, image.sourceSize.width)
                    const h = Math.max(1, image.sourceSize.height)
                    return Qt.vector2d(Math.min(1, h / w), Math.min(1, w / h))
                }
                fragmentShader: "qrc:/qt/qml/Hyperbox/Ui/qml/foundation/shaders/avatar.frag.qsb"
            }
        }
    }
    Label {
        visible: !photo.item || !photo.item.ready
        anchors.centerIn: parent
        style: root.size <= 24 ? Theme.text.micro : root.size >= 40 ? Theme.text.subtitle : Theme.text.initials
        color: Theme.fgMuted
        // A binding can run once more while Qt destroys the delegate, after its functions are
        // gone ("is not a function").
        text: typeof root.initials === "function" ? root.initials(root.name, root.size <= 24) : ""
    }
}
