import QtQuick
import QtQuick.Layouts
import Hyperbox.Ui

// Settings › Appearance › Mail list › Account in the list (AccountMark README): four choice cards,
// each with a small list in that style, so the person sees what they choose, in the list's density
// (Comfortable: two lines and a larger avatar, as ThreadRow draws them). The preview's rows are the
// person's first three accounts in their own colors and icons; with fewer, sample accounts fill in.
// The list restyles at once.
ChoiceCards {
    id: root

    // [{ tone, iconPath, letter, avatar }], the person's accounts in sidebar order.
    property var accounts: []
    // compact | comfortable: the list's density (the Appearance setting).
    property string density: "compact"
    readonly property bool comfortable: density === "comfortable"

    label: qsTr("Account in the list")
    // bar | dot | icon | avatar
    value: "bar"
    choices: [
        { value: "bar", label: qsTr("Bar"), detail: qsTr("A colored line at the left") },
        { value: "dot", label: qsTr("Dot"), detail: qsTr("A colored dot by the time") },
        { value: "icon", label: qsTr("Icon"), detail: qsTr("The account’s icon by the time") },
        { value: "avatar", label: qsTr("Avatar"), detail: qsTr("The account’s avatar by the time") }
    ]
    // Three rows: the first unread and selected, as a list shows one.
    readonly property var rows: {
        const samples = [{ tone: 1, letter: "W" }, { tone: 2, letter: "P" }, { tone: 4, letter: "S" }]
        const people = [
            { name: "Lina Haddad", time: "09:41", unread: true },
            { name: "Omar Farouk", time: "09:02", unread: false },
            { name: "Karim Saleh", time: qsTr("Mon"), unread: false }
        ]
        return people.map((p, i) => {
            const a = accounts.length >= 3 ? accounts[i] : samples[i]
            return Object.assign({}, p, { tone: a.tone, iconPath: a.iconPath ?? "", letter: a.letter ?? "", avatar: a.avatar ?? "" })
        })
    }

    preview: Component {
        // The preview: three rows on the list's own ground.
        Rectangle {
            id: sample
            property string choice: ""
            implicitHeight: previewRows.implicitHeight + 12
            radius: Theme.radiusSm
            color: Theme.islands ? Theme.island : Theme.surface
            border.width: 1
            border.color: Theme.line
            ColumnLayout {
                id: previewRows
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                spacing: 1
                Repeater {
                    model: root.rows
                    delegate: Item {
                        id: previewRow
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: root.comfortable ? 38 : 24
                        // Selected: the row's fill, 12 px in, as in the list.
                        Rectangle {
                            anchors { fill: parent; leftMargin: 12; rightMargin: 6 }
                            radius: Theme.radiusSm
                            color: previewRow.index === 0 ? (Theme.islands ? Theme.islandSelected : Theme.surfaceSelected) : "transparent"
                        }
                        Rectangle {
                            visible: sample.choice === "bar"
                            x: 4
                            y: root.comfortable ? 7 : 5
                            width: 3
                            height: parent.height - 2 * y
                            radius: 1.5
                            color: Theme.accountColor(previewRow.modelData.tone)
                        }
                        RowLayout {
                            anchors { fill: parent; leftMargin: 14; rightMargin: 12 }
                            spacing: 6
                            Item {
                                implicitWidth: 8
                                implicitHeight: 8
                                Rectangle {
                                    visible: previewRow.modelData.unread
                                    anchors.centerIn: parent
                                    width: 6
                                    height: 6
                                    radius: 3
                                    color: Theme.accentSolid
                                }
                            }
                            Avatar {
                                name: previewRow.modelData.name
                                size: root.comfortable ? 24 : 16
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 5
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Label {
                                        Layout.maximumWidth: 90
                                        Layout.fillWidth: root.comfortable
                                        style: Theme.text.caption
                                        font.weight: previewRow.modelData.unread ? 600 : 400
                                        color: previewRow.modelData.unread ? Theme.fg : Theme.fgMuted
                                        elide: Text.ElideRight
                                        text: previewRow.modelData.name
                                    }
                                    // The subject, as a placeholder line; Comfortable has it on its own line.
                                    Rectangle {
                                        visible: !root.comfortable
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 8
                                        implicitHeight: 6
                                        radius: 3
                                        color: previewRow.index === 0 ? Theme.surfacePressed : Theme.surfaceSelected
                                    }
                                    Item {
                                        visible: root.comfortable
                                        Layout.fillWidth: true
                                    }
                                    AccountMark {
                                        objectName: "previewTimeDot"
                                        visible: sample.choice === "dot"
                                        tone: previewRow.modelData.tone
                                        dotSize: 6
                                    }
                                    AccountMark {
                                        visible: sample.choice === "icon"
                                        tone: previewRow.modelData.tone
                                        glyph: true
                                        iconPath: previewRow.modelData.iconPath ?? ""
                                        letter: previewRow.modelData.letter ?? ""
                                        size: 13
                                    }
                                    AccountMark {
                                        objectName: "previewTimeAvatar"
                                        visible: sample.choice === "avatar"
                                        tone: previewRow.modelData.tone
                                        glyph: true
                                        iconPath: previewRow.modelData.iconPath ?? ""
                                        letter: previewRow.modelData.letter ?? ""
                                        avatar: previewRow.modelData.avatar ?? ""
                                        size: 15
                                    }
                                    Label {
                                        Layout.minimumWidth: 30
                                        horizontalAlignment: Text.AlignRight
                                        style: Theme.text.caption
                                        color: Theme.fgSubtle
                                        font.features: { "tnum": 1 }
                                        text: previewRow.modelData.time
                                    }
                                }
                                Rectangle {
                                    visible: root.comfortable
                                    Layout.preferredWidth: parent.width * 0.75
                                    implicitHeight: 6
                                    radius: 3
                                    color: previewRow.index === 0 ? Theme.surfacePressed : Theme.surfaceSelected
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
