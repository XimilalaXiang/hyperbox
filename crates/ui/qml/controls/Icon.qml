import QtQuick
import Hyperbox.Ui

// A Lucide outline icon from Icons.qml: Icon { name: "archive"; size: 16; color: … }.
// It takes the color of the text it sits with. It is decoration: screen readers skip it.
// A name ending in "-fill" is drawn filled: a set mark. star-fill, the mark of a starred thread or
// message, is always Theme.star (owner, 2026-11-12), in a row, a header, a button or a menu item.
// An Item of exactly size × size: a Shape alone would take the size of its paths' bounds.
Item {
    id: root

    property string name
    // Path data on the 24 px grid in place of Icons.qml's: an icon of the library an account's
    // icon comes from (AccountMark), saved with the account.
    property string path
    property int size: 16
    // Stroke width on the 24 px grid. "more" and "grip-vertical" are dots, drawn as round points.
    property real stroke: name === "more" ? 3 : name === "grip-vertical" ? 2.6 : 1.75
    property color color: Theme.fgMuted
    readonly property color ink: name === "star-fill" ? Theme.star : color

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    // A brand mark is filled on a 48 px grid: Google's G in its own colors; a part with no color
    // (Microsoft's squares) in `color`, the text color.
    readonly property var brand: Icons.brands[name] ?? null

    onNameChanged: if (name !== "" && path === "" && !(name in Icons.paths) && !(name in Icons.brands)) console.warn("Icon: no icon named " + name)

    // The paths are made the first time the icon shows, then kept: rows and buttons hold hidden
    // icons (health, trailing chevrons) from the start, and each path is triangulated on the CPU.
    // A page that hides and shows again (the compact list) must not triangulate every icon again:
    // that cost about 100–450 ms for the thread list.
    property bool shown: false
    onVisibleChanged: if (visible) shown = true
    Component.onCompleted: if (visible) shown = true
    // From a file, not a Component here: a hidden icon then holds only the Loader.
    Loader {
        anchors.fill: parent
        active: root.shown
        source: root.brand === null || root.path !== "" ? "IconOutline.qml" : "IconBrand.qml"
    }
}
