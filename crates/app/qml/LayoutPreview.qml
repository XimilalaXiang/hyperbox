import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// A skeleton of the mail window for the Layout and Style cards of Settings › Appearance (artboard
// LayoutSettings): the rail, the sidebar, the list and the open thread, in the style's own colors.
//     LayoutPreview { look: "classic"; readingPane: "bottom" }
Rectangle {
    id: root

    // classic | islands | inverted
    property string look: "classic"
    // right | bottom
    property string readingPane: "right"
    property bool small: false

    readonly property var colors: Theme.styleColors(look)
    readonly property bool islands: look !== "classic"
    readonly property bool below: readingPane === "bottom"
    readonly property real gap: islands ? 4 : 0

    implicitHeight: small ? 128 : 164
    radius: Theme.radiusSm
    color: colors.ground
    Accessible.ignored: true

    // A word or a line of text.
    component Bar: Rectangle {
        property real strength: 0.14
        implicitWidth: 20
        implicitHeight: 4
        radius: height / 2
        color: Theme.fg
        opacity: strength
    }
    component Dot: Bar { implicitWidth: implicitHeight; implicitHeight: 7 }
    component Pane: Rectangle {
        property bool divided: !root.islands
        color: root.colors.pane
        radius: root.islands ? 5 : 0
        clip: true
        Separator {
            visible: parent.divided
            vertical: true
            anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
        }
    }

    GridLayout {
        anchors { fill: parent; topMargin: root.gap; bottomMargin: root.gap; rightMargin: root.gap }
        columns: 4
        columnSpacing: root.gap
        rowSpacing: root.gap

        ColumnLayout {
            Layout.row: 0
            Layout.column: 0
            Layout.rowSpan: root.below ? 2 : 1
            Layout.preferredWidth: 16
            Layout.maximumWidth: 16
            Layout.topMargin: 9 - root.gap
            Layout.alignment: Qt.AlignTop
            spacing: 6
            Repeater {
                model: 3
                Dot { Layout.alignment: Qt.AlignHCenter; strength: 0.18 }
            }
        }
        Pane {
            Layout.row: 0
            Layout.column: 1
            Layout.rowSpan: root.below ? 2 : 1
            Layout.fillHeight: true
            Layout.fillWidth: true
            Layout.preferredWidth: 19
            ColumnLayout {
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 4; topMargin: 8 }
                spacing: 1
                // Compose.
                Bar { Layout.fillWidth: true; Layout.leftMargin: 2; Layout.rightMargin: 2; Layout.bottomMargin: 4; implicitHeight: 9; radius: 3; strength: 0.78 }
                Repeater {
                    model: [0.7, 0.5, 0.6, 0.45]
                    Rectangle {
                        id: folder
                        required property real modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: 12
                        radius: 3
                        color: index === 0 ? root.colors.selected : "transparent"
                        RowLayout {
                            anchors { fill: parent; leftMargin: 4; rightMargin: 4 }
                            spacing: 4
                            Dot { implicitHeight: 5; radius: 2; strength: folder.index === 0 ? 0.34 : 0.14 }
                            Bar { Layout.preferredWidth: 60 * folder.modelData; Layout.fillWidth: true; Layout.maximumWidth: 60 * folder.modelData; implicitHeight: 3; strength: folder.index === 0 ? 0.34 : 0.14 }
                            Item { Layout.fillWidth: true; Layout.preferredWidth: 0 }
                        }
                    }
                }
            }
        }
        Pane {
            Layout.row: 0
            Layout.column: 2
            Layout.fillHeight: true
            Layout.fillWidth: true
            Layout.preferredWidth: root.below ? 81 : 32
            Layout.preferredHeight: 48
            ColumnLayout {
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 4; topMargin: 9 }
                spacing: 0
                Bar { Layout.leftMargin: 6; Layout.bottomMargin: 7; implicitWidth: 28; implicitHeight: 5; strength: 0.26 }
                Repeater {
                    model: [[22, 70], [28, 54], [18, 80], [24, 60], [30, 72], [20, 48], [26, 66], [22, 58]]
                    Rectangle {
                        id: thread
                        required property var modelData
                        required property int index
                        readonly property bool chosen: index === 0
                        Layout.fillWidth: true
                        implicitHeight: root.small ? 14 : 16
                        radius: 4
                        color: chosen ? root.colors.selected : "transparent"
                        RowLayout {
                            anchors { fill: parent; leftMargin: 6; rightMargin: 6 }
                            spacing: root.small ? 4 : 5
                            Dot { strength: thread.chosen ? 0.24 : 0.14 }
                            Bar { Layout.fillWidth: true; Layout.minimumWidth: 10; Layout.preferredWidth: thread.modelData[0]; Layout.maximumWidth: thread.modelData[0]; strength: thread.chosen ? 0.52 : 0.26 }
                            Bar { Layout.fillWidth: true; Layout.minimumWidth: 0; Layout.preferredWidth: thread.modelData[1]; Layout.maximumWidth: thread.modelData[1] * (root.below ? 2 : 1); strength: thread.chosen ? 0.24 : 0.14 }
                            Item { Layout.fillWidth: true; Layout.preferredWidth: 0 }
                            Bar { implicitWidth: root.small ? 6 : 8; strength: thread.chosen ? 0.24 : 0.14 }
                        }
                    }
                }
            }
        }
        Pane {
            Layout.row: root.below ? 1 : 0
            Layout.column: root.below ? 2 : 3
            Layout.fillHeight: true
            Layout.fillWidth: true
            Layout.preferredWidth: root.below ? 81 : 49
            Layout.preferredHeight: 52
            color: root.colors.reader
            Separator {
                visible: !root.islands && root.below
                anchors { left: parent.left; right: parent.right; top: parent.top }
            }
            ColumnLayout {
                anchors { fill: parent; leftMargin: 8; rightMargin: 8; topMargin: 10 }
                spacing: 8
                Bar { Layout.leftMargin: 2; implicitWidth: 72; implicitHeight: 6; strength: 0.44 }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    // The card goes on under the pane's end.
                    Layout.bottomMargin: -8
                    radius: 5
                    color: root.colors.card
                    border { width: 1; color: Theme.line }
                    ColumnLayout {
                        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 8 }
                        spacing: 7
                        RowLayout {
                            spacing: 6
                            Dot { implicitHeight: 11; strength: 0.18 }
                            Bar { implicitWidth: 36; strength: 0.3 }
                        }
                        Repeater {
                            model: root.below ? [1, 0.7] : [1, 0.92, 0.6, 0.96, 0.8, 0.45]
                            Item {
                                id: line
                                required property real modelData
                                Layout.fillWidth: true
                                implicitHeight: 4
                                Bar { anchors { left: parent.left; top: parent.top; bottom: parent.bottom } width: parent.width * line.modelData }
                            }
                        }
                    }
                }
            }
        }
    }
    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        color: "transparent"
        border { width: 1; color: Theme.line }
    }
}
