import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// Settings › Appearance › Text › Font (Hyperbox Screens, FontPicker): a Select whose name shows in
// its own font. It opens a picker under its right edge: a search field, Geist (the default) and
// System font (the desktop's interface font), a line, then every font family on the computer, each
// name in itself. Up and Down move the current row, typing filters, Enter or a click picks, Esc
// closes with no change. A preview of two thread rows follows the current row at once.
//     FontChoice { value: appearance.font; onActivated: v => appearance.font = v }
// `value`: "" (Geist), "system", or a family name. A saved family that is gone shows Not installed.
Select {
    id: root

    readonly property string defaultFamily: "Geist"
    readonly property bool missing: value !== "" && value !== "system" && !FontCatalog.installed(value)

    function familyOf(v) {
        return v === "" ? defaultFamily : v === "system" ? FontCatalog.systemFamily : v
    }

    label: qsTr("Font")
    hideLabel: true
    // The families are ready by the first open (a read on a worker).
    Component.onCompleted: FontCatalog.refresh()
    options: [{
        value: root.value,
        label: root.value === "" ? defaultFamily : root.value === "system" ? qsTr("System font") : root.value,
        hint: root.value === "" ? qsTr("Default") : root.missing ? qsTr("Not installed") : ""
    }]
    valueStyle: valueFace
    // The trigger's name in its own font; a family that is gone draws in the default.
    Item {
        id: valueFace
        visible: false
        property font font: Qt.font({ family: root.missing ? root.defaultFamily : root.familyOf(root.value), pixelSize: Theme.text.row.font.pixelSize })
        property int lineHeight: Theme.text.row.lineHeight
    }

    popup: Component {
        T.Popup {
            id: picker

            // The rows: { value, label, hint, family, pinned }.
            readonly property var rows: {
                const q = search.text.trim().toLowerCase()
                const families = FontCatalog.families.filter(f => f.toLowerCase().includes(q))
                    .map(f => ({ value: f, label: f, hint: "", family: f }))
                if (q !== "") return families
                return [
                    { value: "", label: root.defaultFamily, hint: qsTr("Default"), family: root.defaultFamily },
                    { value: "system", label: qsTr("System font"), hint: FontCatalog.systemFamily, family: FontCatalog.systemFamily, pinned: true }
                ].concat(families)
            }
            property int currentIndex: 0
            // Opens above the trigger when the window has no room for it below.
            property bool above: false
            readonly property string previewFamily: rows[currentIndex]?.family ?? ""
            onRowsChanged: currentIndex = search.text.trim() === "" ? Math.max(0, rows.findIndex(r => r.value === root.value)) : 0

            function move(by) {
                currentIndex = Math.max(0, Math.min(rows.length - 1, currentIndex + by))
                list.positionViewAtIndex(currentIndex, ListView.Contain)
            }
            function choose(i) {
                if (i < 0 || i >= rows.length) return
                const v = rows[i].value
                close()
                root.trigger.forceActiveFocus(Qt.PopupFocusReason)
                root.activated(v)
            }

            parent: root.trigger
            x: root.trigger.width - width
            y: above ? -height - Theme.space1 : root.trigger.height + Theme.space1
            width: 320
            implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
            padding: 0
            margins: Theme.space2
            focus: true
            // CloseOnEscape keeps the window's own Esc off while the picker is open (in Settings it goes back).
            closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutside | T.Popup.CloseOnPressOutsideParent

            onAboutToShow: {
                const bottom = root.trigger.mapToItem(null, 0, root.trigger.height).y
                above = bottom + Theme.space1 + implicitHeight + Theme.space2 > root.trigger.Window.height
                    && root.trigger.mapToItem(null, 0, 0).y - Theme.space1 - implicitHeight - Theme.space2 >= 0
                search.text = ""
                FontCatalog.refresh()
                currentIndex = Math.max(0, rows.findIndex(r => r.value === root.value))
                list.positionViewAtIndex(currentIndex, ListView.Contain)
                search.input.forceActiveFocus()
            }

            contentItem: ColumnLayout {
                spacing: 0

                SearchField {
                    id: search
                    objectName: "fontSearch"
                    Layout.fillWidth: true
                    Layout.margins: Theme.space2
                    Layout.bottomMargin: Theme.space1
                    placeholderText: qsTr("Search fonts")
                    kbd: ""
                    keyFilter: event => {
                        switch (event.key) {
                        case Qt.Key_Down: picker.move(1); return true
                        case Qt.Key_Up: picker.move(-1); return true
                        case Qt.Key_PageDown: picker.move(8); return true
                        case Qt.Key_PageUp: picker.move(-8); return true
                        case Qt.Key_Return:
                        case Qt.Key_Enter: picker.choose(picker.currentIndex); return true
                        case Qt.Key_Escape:
                            picker.close()
                            root.trigger.forceActiveFocus(Qt.PopupFocusReason)
                            return true
                        }
                        return false
                    }
                }

                ListView {
                    id: list
                    objectName: "fontList"
                    visible: count > 0
                    Layout.fillWidth: true
                    Layout.leftMargin: 4
                    Layout.rightMargin: 4
                    Layout.preferredHeight: Math.min(contentHeight, 218)
                    model: picker.rows
                    currentIndex: picker.currentIndex
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    reuseItems: true
                    Accessible.role: Accessible.List
                    Accessible.name: qsTr("Fonts")

                    WheelScroller { id: scroller; flickable: list }
                    T.ScrollBar.vertical: ScrollBar { scrolling: scroller.scrolling }

                    delegate: Column {
                        id: entry
                        required property var modelData
                        required property int index
                        width: ListView.view.width

                        ListOption {
                            width: parent.width
                            text: entry.modelData.label
                            hint: entry.modelData.hint
                            query: search.text.trim()
                            markQuery: true
                            labelStyle: face
                            current: entry.index === picker.currentIndex
                            showCheck: true
                            checked: entry.modelData.value === root.value
                            onClicked: picker.choose(entry.index)
                            onHoveredChanged: if (hovered) picker.currentIndex = entry.index
                            // Each name in its own font, at the list's 14/18.
                            Item {
                                id: face
                                visible: false
                                property font font: Qt.font({ family: entry.modelData.family, pixelSize: Theme.px(14) })
                                property int lineHeight: Theme.px(18)
                            }
                        }
                        MenuSeparator {
                            visible: entry.modelData.pinned ?? false
                            width: parent.width
                        }
                    }
                }

                Label {
                    objectName: "fontEmpty"
                    visible: list.count === 0
                    Layout.fillWidth: true
                    Layout.minimumHeight: 30
                    leftPadding: 12
                    rightPadding: 12
                    bottomPadding: Theme.space1
                    verticalAlignment: Text.AlignVCenter
                    style: Theme.text.row
                    color: Theme.fgMuted
                    elide: Text.ElideRight
                    text: FontCatalog.ready ? qsTr("No font matches “%1”").arg(search.text.trim()) : ""
                }

                // The preview: two thread rows in the current row's font.
                ColumnLayout {
                    visible: list.count > 0
                    Layout.fillWidth: true
                    Layout.topMargin: Theme.space1
                    spacing: 6

                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 1
                        color: Theme.line
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        spacing: 4
                        Label {
                            style: Theme.text.caption
                            color: Theme.fgSubtle
                            text: qsTr("Preview ·")
                        }
                        Label {
                            Layout.fillWidth: true
                            style: Theme.text.labelSm
                            color: Theme.fgMuted
                            elide: Text.ElideRight
                            text: picker.previewFamily
                        }
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.bottomMargin: 12
                        implicitHeight: previewRows.implicitHeight
                        radius: Theme.radiusMd
                        color: Theme.canvas
                        border.width: 1
                        border.color: Theme.line
                        clip: true

                        Column {
                            id: previewRows
                            width: parent.width
                            enabled: false
                            ThreadRow {
                                width: parent.width
                                density: "comfortable"
                                textStyles: preview
                                from: "Maya Chen"
                                subject: qsTr("Lunch on Friday")
                                time: "9:41"
                                unread: true
                                accountStyle: "dot"
                            }
                            ThreadRow {
                                width: parent.width
                                density: "comfortable"
                                textStyles: preview
                                from: "Linear"
                                subject: qsTr("Your week: 12 issues closed")
                                time: qsTr("Tue")
                                account: 2
                                accountStyle: "dot"
                            }
                        }
                    }
                }

                // Theme.text in the preview's family: the styles the thread row reads.
                Item {
                    id: preview
                    visible: false
                    readonly property Item row: previewRow
                    readonly property Item caption: previewCaption
                    readonly property Item labelSm: previewLabelSm
                    FontFace { id: previewRow; base: Theme.text.row; family: picker.previewFamily }
                    FontFace { id: previewCaption; base: Theme.text.caption; family: picker.previewFamily }
                    FontFace { id: previewLabelSm; base: Theme.text.labelSm; family: picker.previewFamily }
                }
            }

            background: Surface {
                level: Theme.shadow.popover
                radius: Theme.radiusLg
                color: Theme.surfaceRaised
                transformOrigin: picker.above ? Item.BottomRight : Item.TopRight
            }

            enter: Transition {
                PopIn { target: picker.background }
                PopIn { target: picker.contentItem; restY: picker.topPadding }
            }
            exit: Transition {
                PopOut { target: picker.background }
                PopOut { target: picker.contentItem }
            }
        }
    }

    // A text style in another family: `base`'s size, weight and line height.
    component FontFace: Item {
        property QtObject base
        property string family
        visible: false
        property font font: Qt.font({ family: family, pixelSize: base.font.pixelSize, weight: base.font.weight, letterSpacing: base.font.letterSpacing })
        property int lineHeight: base.lineHeight
    }
}
