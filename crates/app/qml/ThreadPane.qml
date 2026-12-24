import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// One thread in a reader pane: its toolbar, header, load status and messages. The main window's
// reader (AppShell) and a thread's own window (ReaderWindow) are both this pane; each adds its
// reply bar and answers what the messages ask of the app (Connections on `stack`).
ReaderPane {
    id: root

    // The mail screen: the accounts, the row of a thread that could not load, and the settings.
    required property AppShell shell
    required property ThreadReader reader
    required property ReaderState reading
    required property ReaderActions actions
    // The thread asked for, the thread read (null until it is), and the messages to show.
    property real threadId: -1
    property var thread: null
    property var messages: []
    readonly property alias stack: stack
    // The skeleton or the "could not load" banner was on screen for this thread.
    readonly property alias loadSeen: loadStatus.seen

    // New mail in the thread you read adds its card at the end; the reader does not move to it
    // (ThreadFold README "The rule is frozen while the thread is open"). The owner calls this as
    // its messages change, before the bindings here follow.
    function observe(id, messages) {
        const visit = reading.observed === id ? reading.recent.find(entry => entry.id === id) : null
        if (visit && !(messages[messages.length - 1].id in visit.open)) stay()
        reading.observe(id, messages)
    }
    // Reader zoom (Hyperbox UI "Reader zoom"): the nearest step to `zoom`; the item at the top of
    // the pane keeps its place while the pages lay out again. False when the zoom stays.
    function zoomTo(zoom) {
        used()
        const next = stack.nearestZoom(zoom)
        if (next === stack.textZoom) return false
        stay()
        stack.textZoom = next
        return true
    }

    zoomable: thread !== null
    onZoomStepped: steps => zoomTo(stack.stepZoom(steps))
    onZoomRequested: scale => endPinch(zoomTo(stack.textZoom * scale))
    subjectItem: threadHeader.title
    topItem: y => stack.itemAt(y)
    toolbar.subject: threadHeader.subject
    // Reserve the toolbar row from selection so the cold preview starts at its final inset. The
    // pane's own buttons keep it with no thread too.
    toolbarVisible: threadId >= 0 || toolbar.paneButtonsShown
    toolbar.ready: thread !== null
    toolbar.place: actions.current && !actions.current.inInbox ? (actions.current.inTrash || actions.current.inSpam ? "trash" : "folder") : "inbox"
    toolbar.deleteAvailable: actions.current?.canDelete ?? true
    toolbar.starred: messages.some(m => m.starred)

    Connections {
        target: root.toolbar
        function onArchiveClicked() { root.actions.runOpen(root.threadId, "archiveKey") }
        function onDeleteClicked() { root.actions.runOpen(root.threadId, "delete") }
        function onMoreClicked() { root.actions.showOpen(root.threadId, root.toolbar.moreButton) }
        function onMoveClicked() { root.actions.runOpen(root.threadId, "move") }
        function onStarClicked() { root.actions.runOpen(root.threadId, "starKey") }
    }
    ThreadHeader {
        id: threadHeader
        // A thread that could not load (old-mail.md R8) keeps the header from its row.
        readonly property var row: root.thread === null && root.reader.failedThread >= 0
            && root.reader.failedThread === root.threadId ? root.shell.rowHeader(root.threadId) : null
        visible: root.thread !== null || row !== null
        Layout.fillWidth: true
        subject: root.thread ? root.thread.subject : row?.subject ?? ""
        tone: root.thread ? root.thread.account.tone : row?.tone ?? 1
        // The account's icon or letter before its name (AccountMark).
        readonly property var mark: root.shell.accounts.find(a => a.id === (root.thread ? root.thread.account.id : row?.id ?? -1)) ?? null
        accountIconPath: mark?.iconPath ?? ""
        accountLetter: mark?.letter ?? ""
        accountAvatar: mark?.avatar ?? ""
        account: root.thread ? root.thread.account.name : row?.account ?? ""
        address: root.thread ? root.thread.account.address : row?.address ?? ""
        folders: root.thread ? root.thread.folders : []
        starred: root.messages.some(m => m.starred)
        noReply: root.thread?.noReply ?? false
    }
    // A thread that takes longer than delay-skeleton to load (LoadingEmptyKit,
    // "Loading thread").
    ReaderLoadStatus {
        id: loadStatus
        thread: root.threadId
        reader: root.reader
        active: root.threadId >= 0 && root.thread === null
        Layout.fillWidth: true
        Layout.topMargin: 14
    }
    // The messages: plain and HTML mail, remote images, attachments.
    MessageStack {
        id: stack
        Layout.fillWidth: true
        matchHtmlMail: root.shell.matchHtmlMail
        replyAllFirst: root.shell.defaultReplyAll
        preparedPages: root.shell.preparedPages
        gravatar: root.shell.gravatar
        companyLogos: root.shell.companyLogos
        senderFaces: root.shell.senderFaces
        blockRemoteImages: root.shell.blockRemoteImages
        activeThreadId: root.threadId
        messages: root.messages
        accountId: root.thread?.account.id ?? -1
        provider: {
            const account = root.shell.accounts.find(a => a.id === root.thread?.account.id)
            return !account || account.signIn === "google" ? "Gmail" : account.name
        }
        history: root.reading
        openMessages: root.reading.current?.open ?? ({})
        offline: root.thread !== null && JSON.parse(MailService.offlineJson).includes(root.thread.account.address)
        reader: root.reader
        flickable: root.flickable
        onMessageMenuRequested: (message, anchor, x, y, keyboard, page) => root.actions.showMessage(message, anchor, x, y, keyboard, page)
        // The person chose a message: the page stays where they are.
        onExpandClicked: id => { root.stay(); root.used(); root.reading.setChoice("open", id, true) }
        onCollapseClicked: id => { root.stay(); root.used(); root.reading.setChoice("open", id, false) }
        onDetailsKeyUsed: root.used()
        // A fold's step: the fold stays where it is (rule 5).
        onUnfolded: fold => root.hold(fold)
        onOpenUrl: link => Qt.openUrlExternally(link)
        onLaunchRequested: (file, ask) => desktopFiles.launch(file, ask)
        onFolderRequested: file => desktopFiles.showInFolder(file)
    }
    // Files go to the desktop through its portal; without one, through Qt.
    AttachmentFiles {
        id: desktopFiles
        onLaunchFailed: (file, folder) => Qt.openUrlExternally(folder ? String(file).replace(/\/[^/]*$/, "") : file)
    }
}
