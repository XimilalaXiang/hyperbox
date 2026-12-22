import QtQuick
import Hyperbox.Ui

// Sharp outline rings around the parent, as CSS `0 0 0 <width> <color>` shadow layers.
// The first ring in the list paints on top, as in CSS.
// The rings are made the first time they show, then kept (as Icon): focus rings stay hidden until
// keyboard focus, and a page that hides and shows again does not build them again. A window holds
// more than a thousand hidden rings, so a hidden one is this one object, with no Component in it.
Loader {
    id: root

    // A Theme.shadow.<level>.rings list: [{ width, color }].
    property var rings: []
    property real radius: 0

    anchors.fill: parent

    property bool shown: false
    onVisibleChanged: if (visible) shown = true
    Component.onCompleted: if (visible) shown = true
    active: shown
    // Resolved here: a Loader resolves a plain name from the file that made the Rings.
    source: Qt.resolvedUrl("RingSet.qml")
}
