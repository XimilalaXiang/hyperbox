import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// The answer at the top of Authentication and Delivery path: a disc, one line that says it, and why.
//     OriginalVerdict { tone: "danger"; title: qsTr("…"); body: qsTr("…") }
// `trailing` is the action at the end.
RowLayout {
    id: root

    // success | danger | neutral
    property string tone: "neutral"
    property string title
    property string body
    default property alias trailing: action.data

    spacing: 14
    Rectangle {
        Layout.alignment: Qt.AlignTop
        implicitWidth: 32
        implicitHeight: 32
        radius: 16
        color: Theme.surfaceSelected
        Icon {
            anchors.centerIn: parent
            size: 18
            name: ({ success: "shield", danger: "alert" })[root.tone] ?? "info"
            color: ({ success: Theme.success, danger: Theme.danger })[root.tone] ?? Theme.fgSubtle
        }
    }
    ColumnLayout {
        Layout.fillWidth: true
        spacing: 4
        Label {
            Layout.fillWidth: true
            style: Theme.text.title
            wrapMode: Text.Wrap
            text: root.title
            Accessible.role: Accessible.Heading
        }
        Label {
            Layout.fillWidth: true
            style: Theme.text.row
            color: Theme.fgMuted
            wrapMode: Text.Wrap
            text: root.body
        }
    }
    RowLayout { id: action; Layout.alignment: Qt.AlignTop }
}
