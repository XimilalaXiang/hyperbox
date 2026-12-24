import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// One folder in the FolderPanel: icon, name, and the unread count when there is unread mail.
// FolderItem { icon.name: "inbox"; text: qsTr("Inbox"); count: 2; current: true }
T.Button {
    id: control

    // Unread threads; 0 hides the number.
    property int count: 0
    // The folder on screen (aria-current="page").
    property bool current: false
    // A child folder, indented 24 px.
    property bool child: false
    // Draws a state without input, for the gallery and the state matrix: hover | active | focus.
    property string forceState: ""

    readonly property bool showHover: hovered || forceState === "hover"
    readonly property bool showActive: down || forceState === "active"
    readonly property color foreground: current || showHover ? Theme.fg : Theme.fgMuted

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    // .hb-folders__item: height 30px, padding 0 10px, gap 10px; a child folder: padding-left 34px.
    leftPadding: child ? 34 : 10
    rightPadding: 10
    topPadding: 0
    bottomPadding: 0
    spacing: 10
    hoverEnabled: true
    icon.name: "folder"
    Accessible.role: Accessible.Button
    Accessible.name: text + (count > 0 ? ", " + qsTr("%n unread", "", count) : "") + (current ? ", " + qsTr("current") : "")

    contentItem: RowLayout {
        spacing: control.spacing
        Icon {
            name: control.icon.name
            size: 15
            color: control.foreground
        }
        Label {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            style: Theme.text.control
            font.weight: control.current ? 600 : 400
            color: control.foreground
            elide: Text.ElideRight
            text: control.text
        }
        // .hb-folders__count: 400 12px/16px, tabular, fg-subtle.
        Label {
            visible: control.count > 0
            style: Theme.text.caption
            color: Theme.fgSubtle
            font.features: { "tnum": 1 }
            text: Format.count(control.count)
        }
    }

    // Pressed over current over hover, as the CSS rules are ordered. No transition.
    background: Rectangle {
        implicitHeight: 30
        radius: Theme.radiusMd
        color: control.showActive ? Theme.surfacePressed : control.current ? Theme.surfaceSelected : control.showHover ? Theme.surfaceHover : "transparent"
        FocusRing {
            visible: control.visualFocus || control.forceState === "focus"
            radius: Theme.radiusMd
        }
    }
}
