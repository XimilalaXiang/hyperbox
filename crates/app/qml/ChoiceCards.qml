import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// A choice of a few cards (ChoiceSurface, the theme picker's rule), each with a small picture of
// what it does over its name and one line. One tab stop on the chosen card; all four arrows, Home
// and End move the choice and the focus together.
//     ChoiceCards { label: "Layout"; value: "right"; choices: [{ value, label, detail }]
//                   preview: Component { LayoutPreview {} }; onActivated: v => … }
T.Control {
    id: root

    property string label: ""
    property string value: ""
    property var choices: []
    // The picture of a card. It has a `choice`, the card's value.
    property Component preview: null
    property int columns: 2

    // A click on the chosen card says so too: a setting may have more to do than change its value.
    signal activated(string value)

    // One card per row when there is no room for readable pictures.
    readonly property bool stacked: availableWidth < 560
    readonly property alias cards: cardRepeater

    function choose(index) {
        const choice = choices[Math.max(0, Math.min(choices.length - 1, index))]
        if (choice.value !== value) activated(choice.value)
    }

    implicitWidth: 560
    implicitHeight: grid.implicitHeight
    focusPolicy: Qt.TabFocus
    Accessible.role: Accessible.Grouping
    Accessible.name: label
    Keys.onPressed: event => {
        const at = choices.findIndex(c => c.value === value)
        switch (event.key) {
        case Qt.Key_Left:
        case Qt.Key_Up: choose(at - 1); break
        case Qt.Key_Right:
        case Qt.Key_Down: choose(at + 1); break
        case Qt.Key_Home: choose(0); break
        case Qt.Key_End: choose(choices.length - 1); break
        default: return
        }
        event.accepted = true
    }

    contentItem: GridLayout {
        id: grid
        columns: root.stacked ? 1 : root.columns
        columnSpacing: 8
        rowSpacing: 8
        Layout.maximumWidth: Number.POSITIVE_INFINITY

        Repeater {
            id: cardRepeater
            model: root.choices
            delegate: T.AbstractButton {
                id: card
                required property var modelData
                required property int index
                readonly property bool chosen: root.value === modelData.value
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                hoverEnabled: true
                focusPolicy: Qt.NoFocus
                Accessible.role: Accessible.RadioButton
                Accessible.name: modelData.label
                Accessible.description: modelData.detail
                Accessible.checked: chosen
                onClicked: {
                    root.forceActiveFocus(Qt.MouseFocusReason)
                    root.activated(modelData.value)
                }
                implicitHeight: content.implicitHeight

                background: ChoiceSurface {
                    selected: card.chosen
                    hovered: card.hovered
                    down: card.down
                    focused: card.chosen && root.visualFocus
                }

                contentItem: GridLayout {
                    id: content
                    columns: root.stacked ? 2 : 1
                    columnSpacing: 0
                    rowSpacing: 0

                    Loader {
                        Layout.fillWidth: !root.stacked
                        Layout.preferredWidth: root.stacked ? 300 : -1
                        Layout.margins: 8
                        Layout.bottomMargin: root.stacked ? 8 : 0
                        sourceComponent: root.preview
                        onLoaded: item.choice = card.modelData.value
                    }

                    // The foot: the name and one line; the check when chosen.
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.topMargin: root.stacked ? 0 : 10
                        Layout.bottomMargin: root.stacked ? 0 : 12
                        Layout.alignment: Qt.AlignVCenter
                        spacing: 8
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                style: Theme.text.row
                                color: Theme.fg
                                text: card.modelData.label
                            }
                            Label {
                                Layout.fillWidth: true
                                style: Theme.text.caption
                                color: Theme.fgMuted
                                elide: Text.ElideRight
                                text: card.modelData.detail
                            }
                        }
                        Icon {
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 2
                            visible: card.chosen
                            name: "check"
                            size: 14
                            color: Theme.fg
                        }
                    }
                }
            }
        }
    }
}
