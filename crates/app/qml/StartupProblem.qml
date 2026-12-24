import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// Why the mail store did not open (Startup.problem), in place of the mail: what happened, then
// the next step. Main shows it while Startup has a problem. It never deletes, moves or replaces
// the person's store: Try again opens the same files again. Nothing else paints the window's
// ground before the mail opens, so the screen paints it.
Rectangle {
    id: root
    color: Theme.pageGround

    // Startup's values: "corrupt", "tooNew", "migrationFailed", "locked" or "other"; the file with
    // the problem; the data folder; the error text.
    property string problem
    property string file
    property url folder
    property string detail
    // A retry runs: Startup's problem is empty until it ends.
    property bool busy: false
    // Seams for tests: the desktop's file manager, and the clipboard.
    property var openFolder: url => Qt.openUrlExternally(url)
    property var copyText: text => {
        clipboard.text = text
        clipboard.selectAll()
        clipboard.copy()
        clipboard.text = ""
    }
    property bool copied: false

    signal retryRequested()

    // The last problem: a retry empties Startup's, and the words stay until it answers.
    property string shown: problem
    onProblemChanged: if (problem !== "") {
        shown = problem
        copied = false
    }

    readonly property var words: ({
        corrupt: {
            title: qsTr("The mail store is damaged"),
            text: qsTr("Hyperbox could not read the mail store and did not change it. Keep a copy of the data folder, then try again. If the problem stays, copy the details and report it.")
        },
        tooNew: {
            title: qsTr("A newer Hyperbox made this mail store"),
            text: qsTr("This version of Hyperbox is older than the one that last opened your mail, so it cannot read the store. Install the newer version, then open Hyperbox again. Hyperbox did not change the store.")
        },
        migrationFailed: {
            title: qsTr("Hyperbox could not update the mail store"),
            text: qsTr("This version of Hyperbox needs an update of the mail store, and the update stopped. Hyperbox deleted no mail. Try again. If the problem stays, copy the details and report it.")
        },
        locked: {
            title: qsTr("Another program is using the mail store"),
            text: qsTr("Hyperbox could not open the mail store because another program holds a lock on it, such as a second Hyperbox or a backup tool. Close that program, then try again.")
        },
        other: {
            title: qsTr("Hyperbox could not open the mail store"),
            text: qsTr("Make sure that the data folder exists, that you can write to it and that the disk has free space, then try again.")
        }
    })
    readonly property var current: words[shown] ?? words.other

    // What "Copy details" puts on the clipboard, for a report.
    readonly property string details: [
        qsTr("Hyperbox %1").arg(AppInfo.version),
        qsTr("Problem: %1").arg(shown),
        qsTr("File: %1").arg(file),
        qsTr("Error: %1").arg(detail)
    ].join("\n")

    // For tests: the card and its buttons.
    readonly property alias card: card
    function retryButton() { return card.actionButton(0) }
    function folderButton() { return card.actionButton(1) }
    function copyButton() { return card.actionButton(2) }

    Component.onCompleted: Qt.callLater(() => root.retryButton()?.forceActiveFocus(Qt.OtherFocusReason))

    HelpCard {
        id: card
        anchors.centerIn: parent
        width: Math.min(460, parent.width - Theme.space4 * 2)
        icon: "alert"
        tone: root.shown === "locked" ? "warning" : "danger"
        title: root.current.title
        text: root.current.text
        facts: [{ label: qsTr("File"), value: root.file, mono: true }]
        actions: [
            { label: qsTr("Try again"), icon: "refresh", primary: true, loadingLabel: qsTr("Opening…") },
            { label: qsTr("Open the data folder"), icon: "folder" },
            { label: qsTr("Copy details"), icon: "copy" }
        ]
        busyAction: root.busy ? 0 : -1
        onActionClicked: index => {
            if (index === 0) {
                if (!root.busy) root.retryRequested()
            } else if (index === 1) {
                root.openFolder(root.folder)
            } else {
                root.copyText(root.details)
                root.copied = true
            }
        }

        Label {
            visible: root.copied
            Layout.fillWidth: true
            style: Theme.text.caption
            color: Theme.fgMuted
            text: qsTr("The details are on the clipboard.")
            Accessible.role: Accessible.StaticText
        }
    }

    TextEdit { id: clipboard; visible: false }
}
