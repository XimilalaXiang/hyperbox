import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Saved keys that did not load, or that the preset set aside (Settings › Keyboard, artboards
// Settings2KeyboardStates): a card with a line for each, its × removes that one, "Remove N"
// removes them all. A saved text that does not read at all has no lines; its button is Reset all.
Rectangle {
    id: root

    required property var problems
    required property QtObject words
    readonly property bool whole: problems.length === 1
        && (problems[0].reason === "saved_unreadable" || problems[0].reason === "saved_too_long")
    readonly property string kind: words.problemKind(problems)
    readonly property alias button: headButton
    readonly property alias lines: lineRepeater

    signal removeOne(int position)
    signal removeAll()
    signal resetAll()

    // The × of the line at `position`, or null.
    function removeButtonAt(position) {
        const line = lineRepeater.itemAt(position)
        return line ? line.removeButton : null
    }

    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 32
    radius: Theme.radiusLg
    color: Theme.surfaceCard
    border.width: 1
    border.color: Theme.lineStrong
    Accessible.role: Accessible.Grouping
    Accessible.name: title.text

    ColumnLayout {
        id: column
        anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Icon {
                Layout.alignment: Qt.AlignVCenter
                name: "alert"
                size: 12
                color: Theme.warning
            }
            Label {
                id: title
                Layout.fillWidth: true
                style: Theme.text.heading
                font.weight: 500
                wrapMode: Text.WordWrap
                text: root.whole ? qsTr("Hyperbox could not read your saved keys")
                    : root.kind === "mixed" ? qsTr("%1 of your keys do not work").arg(root.problems.length)
                    : root.kind === "aside" ? (root.problems.length === 1 ? qsTr("1 of your keys is set aside")
                        : qsTr("%1 of your keys are set aside").arg(root.problems.length))
                    : root.problems.length === 1 ? qsTr("1 of your keys did not load in this version")
                    : qsTr("%1 of your keys did not load in this version").arg(root.problems.length)
            }
            // At the top right: 12 px from the top, 16 px from the right.
            Button {
                id: headButton
                Layout.alignment: Qt.AlignTop
                Layout.topMargin: -4
                Layout.bottomMargin: -2
                size: "sm"
                text: root.whole ? qsTr("Reset all") : qsTr("Remove %1").arg(root.problems.length)
                onClicked: root.whole ? root.resetAll() : root.removeAll()
            }
        }
        // The head keeps clear of the button (padding-right 120 px from the card's edge).
        Label {
            Layout.fillWidth: true
            Layout.topMargin: 2
            Layout.rightMargin: 104
            style: Theme.text.row
            lineHeight: Theme.px(20)
            color: Theme.fgSubtle
            wrapMode: Text.WordWrap
            text: !root.whole ? qsTr("Hyperbox keeps them until you remove them.")
                : root.problems[0].reason === "saved_too_long"
                ? qsTr("Your saved keys are too long for this version to read. Hyperbox keeps them until you select Reset all. Built-in keys work, and you can add keys of your own.")
                : qsTr("Your saved keys are not in a form this version reads. Hyperbox keeps them until you select Reset all. Built-in keys work, and you can add keys of your own.")
        }
        // The lines: one key column for the whole card (as wide as its widest key, 64 px at
        // least), the text, the ×.
        GridLayout {
            visible: !root.whole
            Layout.fillWidth: true
            Layout.topMargin: 12
            columns: 1
            rowSpacing: 8
            readonly property real keyWidth: {
                let width = 64
                for (let i = 0; i < lineRepeater.count; i++) width = Math.max(width, lineRepeater.itemAt(i)?.keyNatural ?? 0)
                return width
            }
            Repeater {
                id: lineRepeater
                model: root.whole ? 0 : root.problems.length
                delegate: RowLayout {
                    id: line
                    required property int index
                    readonly property var problem: root.problems[index] ?? ({ reason: "", presses: [] })
                    readonly property var said: root.words.problemLine(problem)
                    readonly property real keyNatural: said.presses.length > 0 ? caps.implicitWidth : unreadable.implicitWidth
                    readonly property alias removeButton: removeX
                    Layout.fillWidth: true
                    spacing: 16
                    Item {
                        Layout.preferredWidth: parent.parent.keyWidth
                        Layout.alignment: Qt.AlignTop
                        implicitHeight: 20
                        KeyCaps {
                            id: caps
                            visible: line.said.presses.length > 0
                            anchors.verticalCenter: parent.verticalCenter
                            presses: line.said.presses
                        }
                        Label {
                            id: unreadable
                            visible: line.said.presses.length === 0
                            anchors.verticalCenter: parent.verticalCenter
                            style: Theme.text.row
                            lineHeight: Theme.px(20)
                            color: Theme.fgSubtle
                            text: qsTr("Unreadable")
                        }
                    }
                    KeyText {
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignTop
                        style: Theme.text.row
                        lineHeight: Theme.px(20)
                        color: Theme.fgSubtle
                        text: line.said.text
                    }
                    IconButton {
                        id: removeX
                        Layout.alignment: Qt.AlignTop
                        Layout.preferredWidth: 20
                        Layout.preferredHeight: 20
                        size: "sm"
                        onRow: true
                        icon.name: "x"
                        text: root.words.problemRemoveName(line.problem)
                        onClicked: root.removeOne(line.index)
                    }
                }
            }
        }
    }
}
