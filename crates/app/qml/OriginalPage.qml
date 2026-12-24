import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// A scrolling page of the View original window: one column, at most 760 px, 24 px between its
// sections.
//     OriginalPage { anchors.fill: parent; OriginalVerdict { … } }
T.Control {
    id: root

    default property alias sections: column.data
    readonly property alias flickable: view

    focusPolicy: Qt.StrongFocus
    Keys.onPressed: event => scroller.key(event)

    Flickable {
        id: view
        anchors.fill: parent
        clip: true
        interactive: false
        contentWidth: width
        contentHeight: column.implicitHeight + 48
        T.ScrollBar.vertical: ScrollBar { scrolling: scroller.scrolling }
        ColumnLayout {
            id: column
            anchors { top: parent.top; horizontalCenter: parent.horizontalCenter; topMargin: 24 }
            width: Math.min(760, view.width - 40)
            spacing: 24
        }
    }
    WheelScroller {
        id: scroller
        anchors.fill: parent
        flickable: view
    }
    FocusRing { anchors.fill: parent; anchors.margins: 2; visible: root.visualFocus; radius: Theme.radiusSm }
}
