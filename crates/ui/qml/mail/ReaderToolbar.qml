import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The toolbar above an open thread: Archive · Move · Star · Delete, and at the far end More, then
// the pane's own buttons: Full view and Close. The pane's buttons stay when the thread's are not
// `ready`. `back` puts Back first (one page at a time), and `steps` adds Previous and Next before
// More (Full view). The first icon lines up with the subject, the last with the column's end.
// `place` names where the thread is: outside the Inbox, Archive reads "Move to Inbox" (E still
// sends `archiveClicked()`, which the screen runs as a move to the Inbox); in Trash, Delete reads
// "Delete forever" (the screen asks first).
T.ToolBar {
    id: root

    property bool back: false
    property bool closable: false
    property bool fullViewAvailable: false
    property bool fullView: false
    readonly property bool paneButtonsShown: back || closable || fullViewAvailable
    // There is a thread for the thread's buttons to act on.
    property bool ready: true
    readonly property alias moreButton: moreButton
    property bool steps: false
    property bool canStepBack: false
    property bool canStepOn: false
    property bool deleteAvailable: true
    // Other buttons in place of the thread's (the Outbox: Edit draft, Delete draft), with no More.
    property Component actions: null
    readonly property bool threadActions: actions === null
    property bool starred: false
    // inbox | folder | trash
    property string place: "inbox"
    // The thread's subject, shown after the actions while `subjectShown` (the thread header has
    // scrolled under the toolbar; artboard ReadHtmlScrolled). It keeps its words while it fades out.
    property string subject
    property bool subjectShown: false
    readonly property bool outside: place === "folder" || place === "trash"
    // The thread column's side inset (--reader-pad, more in a wide reader).
    property int readerPad: 40
    // From an IconButton's edge to its icon.
    readonly property int iconInset: (Theme.controlSm - 14) / 2

    // Archive and Move show their words while the row has room for them, else their icons only
    // (a narrow window, or the window buttons at the toolbar's end). The row with the words: its
    // buttons, the subject's 8 px and the 4 px gaps.
    readonly property bool labels: {
        const parts = [back ? backButton.implicitWidth : -1, archiveLabelled.implicitWidth, moveLabelled.implicitWidth,
            starButton.implicitWidth, deleteAvailable ? deleteButton.implicitWidth : -1, 0,
            steps ? previousButton.implicitWidth : -1, steps ? nextButton.implicitWidth : -1, moreButton.implicitWidth,
            fullViewAvailable ? fullViewButton.implicitWidth : -1, closable ? closeButton.implicitWidth : -1]
            .filter(w => w >= 0)
        return parts.reduce((sum, w) => sum + w, 8 + 4 * (parts.length - 1)) <= availableWidth
    }

    // Where each button is now, in the toolbar, for the motion between two of its widths
    // (ReaderPane.places). `look` tells two layouts of one button apart.
    function places() {
        const parts = {}
        const add = (name, item, atEnd, look) => {
            if (!item.visible || item.width <= 0) return
            const at = item.mapToItem(root, 0, 0)
            parts[name] = { x: at.x, y: at.y, width: item.width, height: item.height, atEnd, look }
        }
        add("back", backButton, false, "")
        if (ready) {
            add("actions", otherActions, false, "")
            add("archive", labels ? archiveLabelled : archiveIcon, false, labels + archiveIcon.icon.name)
            add("move", labels ? moveLabelled : moveIcon, false, labels)
            add("star", starButton, false, starred)
            add("delete", deleteButton, false, "")
            if (subjectShown) add("subject", subjectRow, false, "")
            add("previous", previousButton, true, canStepBack)
            add("next", nextButton, true, canStepOn)
            add("more", moreButton, true, "")
        }
        add("fullView", fullViewButton, true, fullView)
        add("close", closeButton, true, "")
        return parts
    }

    // Close, or Back with `back`.
    signal backClicked()
    signal fullViewClicked()
    signal stepBackClicked()
    signal stepOnClicked()
    signal archiveClicked()
    signal moveClicked()
    signal starClicked()
    signal deleteClicked()
    signal moreClicked()

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: 48 // .hb-readerbar: height 48px
    // Archive with its word has its icon 8 px in.
    leftPadding: readerPad - (back ? iconInset : 8)
    // The reader is the pane at the window's top-right corner: the app's window buttons sit there,
    // and the last button keeps 8 px from them. A wide reader's own inset is room enough. A reader in another
    // window, which has the system's frame, sets this to 0.
    property real buttonsRoom: WindowFrame.buttonsRoom
    rightPadding: Math.max(readerPad - iconInset, buttonsRoom + 8)
    topPadding: 0
    bottomPadding: 0
    Accessible.name: qsTr("Thread actions")

    contentItem: RowLayout {
        spacing: 4
        IconButton {
            id: backButton
            visible: root.back
            size: "sm"
            icon.name: "chevron-left"
            text: qsTr("Back to list")
            kbd: "Esc"
            onClicked: root.backClicked()
        }
        RowLayout {
            id: threadRow
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            spacing: 4
            enabled: root.ready
            opacity: root.ready ? 1 : 0
            Loader {
                id: otherActions
                active: !root.threadActions
                visible: active
                sourceComponent: root.actions
            }
            Button {
                id: archiveLabelled
                visible: root.threadActions && root.labels
                variant: "ghost"
                size: "sm"
                icon.name: archiveIcon.icon.name
                text: archiveIcon.text
                kbd: archiveIcon.kbd
                onClicked: root.archiveClicked()
            }
            IconButton {
                id: archiveIcon
                visible: root.threadActions && !root.labels
                Layout.leftMargin: root.back ? 0 : 8 - root.iconInset
                size: "sm"
                icon.name: root.outside ? "inbox" : "archive"
                text: root.outside ? qsTr("Move to Inbox") : qsTr("Archive")
                kbd: Keymap.hint("mail.archive")
                onClicked: root.archiveClicked()
            }
            Button {
                id: moveLabelled
                visible: root.threadActions && root.labels
                variant: "ghost"
                size: "sm"
                icon.name: "move"
                text: qsTr("Move")
                tooltip: moveIcon.text
                kbd: moveIcon.kbd
                onClicked: root.moveClicked()
            }
            IconButton {
                id: moveIcon
                visible: root.threadActions && !root.labels
                size: "sm"
                icon.name: "move"
                text: qsTr("Move to folder")
                kbd: Keymap.hint("mail.move")
                onClicked: root.moveClicked()
            }
            IconButton {
                id: starButton
                visible: root.threadActions
                size: "sm"
                icon.name: root.starred ? "star-fill" : "star"
                text: root.starred ? qsTr("Unstar") : qsTr("Star")
                kbd: Keymap.hint("mail.star")
                active: root.starred
                onClicked: root.starClicked()
            }
            IconButton {
                id: deleteButton
                size: "sm"
                visible: root.threadActions && root.deleteAvailable
                icon.name: "trash"
                text: root.place === "trash" ? qsTr("Delete forever") : qsTr("Delete")
                kbd: Keymap.hint("mail.delete")
                onClicked: root.deleteClicked()
            }
            // .hb-readerbar__sep, .hb-readerbar__subject: a divider, then one line of 13/600. At rest it
            // is the space that keeps More at the far end.
            RowLayout {
                id: subjectRow
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.leftMargin: 8
                spacing: 12
                opacity: root.subjectShown && root.subject !== "" ? 1 : 0
                Behavior on opacity {
                    NumberAnimation {
                        duration: Theme.fade(Theme.duration.fast)
                        easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
                    }
                }
                Rectangle {
                    implicitWidth: 1
                    implicitHeight: 16
                    color: Theme.line
                }
                Label {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    style: Theme.text.label
                    font.weight: 600
                    elide: Text.ElideRight
                    text: root.subject
                    Accessible.ignored: !root.subjectShown
                }
            }
            IconButton {
                id: previousButton
                visible: root.threadActions && root.steps
                enabled: root.canStepBack
                size: "sm"
                icon.name: "chevron-down"
                iconRotation: 180
                text: qsTr("Previous thread")
                kbd: Keymap.hint("workspace.previous")
                onClicked: root.stepBackClicked()
            }
            IconButton {
                id: nextButton
                visible: root.threadActions && root.steps
                enabled: root.canStepOn
                size: "sm"
                icon.name: "chevron-down"
                text: qsTr("Next thread")
                kbd: Keymap.hint("workspace.next")
                onClicked: root.stepOnClicked()
            }
            IconButton {
                size: "sm"
                id: moreButton
                visible: root.threadActions
                icon.name: "more"
                text: qsTr("More actions")
                onClicked: root.moreClicked()
            }
        }
        IconButton {
            id: fullViewButton
            visible: root.fullViewAvailable
            size: "sm"
            icon.name: root.fullView ? "minimize" : "maximize"
            text: root.fullView ? qsTr("Exit full view") : qsTr("Full view")
            kbd: Keymap.hint("mail.toggleFullView")
            onClicked: root.fullViewClicked()
        }
        IconButton {
            id: closeButton
            visible: root.closable
            size: "sm"
            icon.name: "x"
            text: qsTr("Close pane")
            kbd: Keymap.hint("mail.togglePane")
            onClicked: root.backClicked()
        }
    }
}
