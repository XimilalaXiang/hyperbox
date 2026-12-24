import QtQuick
import Hyperbox
import Hyperbox.Ui

// "View original": a message as it was sent, in a window of its own. AppShell makes one window per
// message and drops it when it closes. As a thread's window (ReaderWindow) it has no transient
// parent and stays when the main window closes.
Window {
    id: win

    required property real messageId
    // The thread the message is in, for Mark as spam.
    required property real threadId
    readonly property OriginalFrame frame: content.item
    signal closeRequested()
    signal spamRequested()
    signal accountsRequested(real account)
    // The app quits: the window closes at once.
    property bool quitting: false

    width: 1080
    height: 760
    minimumWidth: 480
    minimumHeight: 400
    transientParent: null
    color: Theme.pageGround
    title: content.item?.head ? qsTr("Original: %1").arg(content.item.subject) : qsTr("Original message")

    // The close itself is refused, as in ReaderWindow: Qt quits when the last visible window closes.
    onClosing: close => {
        if (quitting || !content.active) return
        close.accepted = false
        closeRequested()
    }
    // As ReaderWindow.release: the window hides first, and its popups go while it still exists.
    function release() {
        hide()
        Qt.callLater(unload)
    }
    function unload() {
        // The list goes with the Loader a turn later: with rows still to make, it would make them in
        // a context that is gone.
        if (frame) frame.source.view.model = null
        content.active = false
        win.destroy()
    }

    // Whether the thread can still go to Spam.
    property bool canMarkSpam: false
    Component.onCompleted: MailService.requestThreadMenu(threadId)
    Connections {
        target: MailService
        function onThreadMenuReady(id, json) {
            if (id !== win.threadId) return
            const row = JSON.parse(json)
            win.canMarkSpam = row !== null && !row.inSpam && row.spamId >= 0
        }
    }

    Loader {
        id: content
        anchors.fill: parent
        focus: true
        sourceComponent: OriginalFrame {
            messageId: win.messageId
            canMarkSpam: win.canMarkSpam
            onSpamRequested: win.spamRequested()
            onAccountsRequested: account => win.accountsRequested(account)
            Keys.onEscapePressed: win.closeRequested()
        }
    }
}
