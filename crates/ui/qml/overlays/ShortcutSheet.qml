import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// Every shortcut on one sheet, opened with ? from anywhere and from the command palette's footer:
//     ShortcutSheet { id: shortcuts }
//     shortcuts.open()
// Grouped Navigate, Act, Write, Format (the composer's text keys), as the Shortcuts artboard. The
// keys are the keymap's (built in and the person's own), so the sheet shows what the keys do. Esc
// closes it and gives the focus back.
T.Popup {
    id: control

    // Settings › Compose › Default reply is Reply all: R replies to all, Shift R replies.
    property bool replyAllFirst: false
    // [{ title, rows: [[action, keys]] }]
    property var groups: [
        { title: qsTr("Navigate"), rows: [
            [qsTr("Next / previous"), control.pair("workspace.next", "workspace.previous")], [qsTr("Open / back"), Keymap.hint("mail.open") + " Esc"],
            [qsTr("Search"), Keymap.hint("workspace.search")], [qsTr("Command palette"), Keymap.hint("app.commandPalette")],
            [qsTr("Expand or collapse the sidebar"), Keymap.hint("workspace.toggleSidebar")], [qsTr("Go to account 1–9"), control.accounts()],
            [qsTr("Open or close the pane"), Keymap.hint("mail.togglePane")], [qsTr("Full view"), Keymap.hint("mail.toggleFullView")],
            [qsTr("Move focus: sidebar, list, reader, toast"), Keymap.hint("app.focusNext")], [qsTr("Go to Unified Inbox"), Keymap.hint("mail.goInbox")],
            [qsTr("Go to Starred"), Keymap.hint("mail.goStarred")], [qsTr("Go to Sent"), Keymap.hint("mail.goSent")], [qsTr("Go to Drafts"), Keymap.hint("mail.goDrafts")],
            [qsTr("Go to Archive"), Keymap.hint("mail.goArchive")]] },
        { title: qsTr("Act"), rows: [
            [qsTr("Archive"), Keymap.hint("mail.archive")], [qsTr("Move to folder"), Keymap.hint("mail.move")], [qsTr("Star"), Keymap.hint("mail.star")],
            [qsTr("Mark as read or unread"), Keymap.hint("mail.toggleRead")], [qsTr("Delete"), Keymap.hints("mail.delete").join(" ")],
            [qsTr("Select"), Keymap.hint("mail.select")], [qsTr("Undo"), Keymap.hint("app.undo")],
            [qsTr("Show message details"), Keymap.hint("mail.details")], [qsTr("View original"), Keymap.hint("mail.viewOriginal")],
            [qsTr("Show all shortcuts"), Keymap.hint("workspace.shortcuts")]] },
        { title: qsTr("Write"), rows: [
            [qsTr("Compose"), Keymap.hint("mail.compose")], [qsTr("Reply"), Keymap.hint(control.replyAllFirst ? "mail.replyAll" : "mail.reply")],
            [qsTr("Reply all"), Keymap.hint(control.replyAllFirst ? "mail.reply" : "mail.replyAll")], [qsTr("Reply to list"), Keymap.hint("mail.replyList")],
            [qsTr("Forward"), Keymap.hint("mail.forward")], [qsTr("Send"), Keymap.hint("compose.send")],
            [qsTr("Send and archive"), Keymap.hint("compose.sendAndArchive")], [qsTr("Send later"), Keymap.hint("compose.sendLater")],
            [qsTr("Pop out"), Keymap.hint("compose.popOut")], [qsTr("Attach files"), Keymap.hint("compose.attach")], [qsTr("Settings"), Keymap.hint("app.settings")]] },
        { title: qsTr("Format"), rows: [
            [qsTr("Bold"), Keymap.hint("editor.bold")], [qsTr("Italic"), Keymap.hint("editor.italic")], [qsTr("Underline"), Keymap.hint("editor.underline")],
            [qsTr("Strikethrough"), Keymap.hint("editor.strikethrough")], [qsTr("Code"), Keymap.hint("editor.code")], [qsTr("Link"), Keymap.hint("editor.link")],
            [qsTr("Numbered list"), Keymap.hint("editor.numberedList")], [qsTr("Bulleted list"), Keymap.hint("editor.bulletedList")],
            [qsTr("Quote"), Keymap.hint("editor.quote")], [qsTr("Increase indent"), Keymap.hint("editor.indent")],
            [qsTr("Decrease indent"), Keymap.hint("editor.outdent")], [qsTr("Remove formatting"), Keymap.hint("editor.clearFormatting")],
            [qsTr("Paste as text"), Keymap.hint("editor.pasteAsText")]] }
    ]

    // Two actions' first keys side by side ("J K").
    function pair(first, second) {
        return Keymap.hint(first) + " " + Keymap.hint(second)
    }
    // "G 1–9" while account n's key is the same first step and n, else account 1's key.
    function accounts() {
        const first = Keymap.hint("workspace.account1")
        const stem = first.slice(0, -1)
        for (let n = 2; n <= 9; n++)
            if (Keymap.hint("workspace.account" + n) !== stem + n) return first
        return stem + "1–9"
    }

    // Centered, 120 px from the top of the window (the Shortcuts artboard). A modal places itself
    // (docs/adr/0003). A sheet taller than that leaves (fewer columns in a low window) starts 16 px
    // from the top and scrolls its groups.
    parent: T.Overlay.overlay
    readonly property real windowHeight: parent ? parent.height : 0
    readonly property bool tall: implicitContentHeight > windowHeight - 136
    x: Math.round(((parent ? parent.width : 0) - width) / 2)
    y: tall ? 16 : 120
    implicitWidth: implicitContentWidth
    implicitHeight: tall ? windowHeight - 32 : implicitContentHeight
    padding: 0
    modal: true
    focus: true
    T.Overlay.modal: Scrim {}

    contentItem: T.Control {
        id: card

        // .hb-shortcuts: width 720px, padding 20px 22px 18px; a fourth group widens it to 1024, within
        // the window.
        implicitWidth: Math.min(control.groups.length > 3 ? 1024 : 720, (control.parent?.width ?? 1024) - 32)
        implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
        leftPadding: 22
        rightPadding: 22
        topPadding: 20
        bottomPadding: 18
        transformOrigin: Item.Top
        Accessible.role: Accessible.Dialog
        Accessible.name: heading.text

        background: Surface {
            level: Theme.shadow.popover
            radius: Theme.radiusXl
            color: Theme.surfaceRaised
        }

        contentItem: ColumnLayout {
            spacing: 14

            RowLayout {
                Layout.fillWidth: true
                Label {
                    id: heading
                    Layout.fillWidth: true
                    style: Theme.text.subtitle
                    text: qsTr("Keyboard shortcuts")
                }
                IconButton {
                    size: "sm"
                    onCard: true
                    icon.name: "x"
                    text: qsTr("Close")
                    kbd: "Esc"
                    onClicked: control.close()
                }
            }

            // .hb-shortcuts__grid: columns of groups, gap 18px. Each column is at least as wide as
            // its widest row, and the columns share the rest: no label is cut. As many columns as
            // fit: every group gets one at the design's width; a 700 px window holds two.
            Flickable {
                id: scroller
                Layout.fillWidth: true
                Layout.fillHeight: true
                implicitHeight: grid.implicitHeight
                contentHeight: grid.implicitHeight
                interactive: contentHeight > height
                clip: interactive
                boundsBehavior: Flickable.StopAtBounds

                WheelScroller { id: wheel; flickable: scroller }
                T.ScrollBar.vertical: ScrollBar { scrolling: wheel.scrolling }

                GridLayout {
                    id: grid
                    width: scroller.width
                    columnSpacing: 18
                    rowSpacing: 14
                    // The groups' natural widths, in order; measured as they are made.
                    property var widths: []
                    columns: fit(width, widths)
                    function measure() {
                        widths = children.filter(g => g.implicitWidth > 0).map(g => g.implicitWidth)
                    }
                    // The most columns whose widest rows fit side by side in `width`.
                    function fit(width, widths) {
                        for (let n = widths.length; n > 1; n--) {
                            let need = (n - 1) * columnSpacing
                            for (let c = 0; c < n; c++) {
                                let column = 0
                                for (let i = c; i < widths.length; i += n) column = Math.max(column, widths[i])
                                need += column
                            }
                            if (need <= width) return n
                        }
                        return 1
                    }

                    Repeater {
                        // Rows exist only while the sheet shows: a closed sheet costs no objects.
                        model: control.visible ? control.groups : []
                        delegate: ColumnLayout {
                            id: group
                            required property var modelData
                            Layout.fillWidth: true
                            Layout.minimumWidth: implicitWidth
                            Layout.alignment: Qt.AlignTop
                            spacing: 2
                            onImplicitWidthChanged: grid.measure()
                            Accessible.role: Accessible.Grouping
                            Accessible.name: modelData.title

                            // .hb-shortcuts__gtitle: margin-bottom 6px.
                            Label {
                                Layout.bottomMargin: 6
                                style: Theme.text.labelSm
                                color: Theme.fgSubtle
                                text: group.modelData.title
                            }
                            Repeater {
                                model: group.modelData.rows
                                // .hb-shortcuts__row: 26 px, the action cut at the end, its keys after it.
                                delegate: RowLayout {
                                    id: row
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Layout.preferredHeight: 26
                                    spacing: 8
                                    Accessible.role: Accessible.StaticText
                                    Accessible.name: modelData[0] + ", " + KeyLabel.text(modelData[1])

                                    Label {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        style: Theme.text.control
                                        color: Theme.fgMuted
                                        elide: Text.ElideRight
                                        text: row.modelData[0]
                                    }
                                    Kbd {
                                        keys: row.modelData[1]
                                        keyColor: Theme.surfaceRaisedHover
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    enter: Transition { PopIn { target: card } }
    exit: Transition { PopOut { target: card } }
}
