import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// A thread in a window of its own ("Open in new window"): the reader (ThreadPane) with its own
// ThreadReader, reading state and actions, so the main window's thread, mailbox and selection never
// change it. AppShell makes one window per thread and drops it when it closes. As a compose window
// it has no transient parent and stays when the main window closes; its title is the subject.
// What needs a text or the list goes to the app: a reply opens in a compose window beside this one,
// "All mail from …" and Undo of an archive are in the main window.
Window {
    id: win

    // The mail screen: its accounts, reader settings and composer. No reply box or draft line
    // of the main window's reader shows here; a reply on its way shows in both.
    required property AppShell shell
    required property real threadId
    // The mailbox the thread was opened from, for the folder a move takes it from.
    required property string folder
    required property string mailbox
    required property bool searching
    // The parts of the reader, null once the window closed.
    readonly property ThreadPane pane: content.item?.pane ?? null
    readonly property ReaderActions actions: content.item?.actions ?? null
    readonly property Toast toast: content.item?.toast ?? null
    // The person closed the window, or the thread left the place it was read in.
    signal closeRequested()

    width: 820
    height: 720
    minimumWidth: 480
    minimumHeight: 400
    transientParent: null
    color: Theme.islands ? Theme.island : Theme.canvas
    title: (content.item?.subject ?? "").trim() || qsTr("No subject")

    // The close itself is refused, as in ComposeWindow: Qt quits when the last visible window
    // closes, also with Hyperbox in the background. Once the quit flow runs it closes at once.
    onClosing: close => {
        if (shell.compose.quitting || !content.active) return
        close.accepted = false
        closeRequested()
    }
    // Lets the reader go. The window hides first (a hidden window runs no exit transition), and its
    // popups go while it still exists: Qt crashes when it deletes a window with a popup that closes.
    // Later than the click or key in it that asked for this.
    function release() {
        hide()
        Qt.callLater(unload)
    }
    function unload() {
        content.active = false
        win.destroy()
    }

    Loader {
        id: content
        anchors.fill: parent
        focus: true
        sourceComponent: FocusScope {
            id: root

            readonly property alias pane: pane
            readonly property alias actions: actions
            readonly property alias toast: toast
            // The reader has the whole window, so it is narrow later than the main window.
            readonly property bool narrow: win.width < Theme.readerWidthMin
            readonly property var compose: win.shell.compose
            readonly property var thread: reader.json.length > 0 && reader.shown === win.threadId ? JSON.parse(reader.json) : null
            readonly property var messages: sent.shownMessages.filter(m => !compose.holdsDraft(m))
            // The newest message that is no draft: what the reply bar answers.
            readonly property var newestSent: messages.filter(m => !m.draft).pop() ?? null
            property string subject: win.shell.rowHeader(win.threadId)?.subject ?? ""
            readonly property var origin: ({ thread: win.threadId, account: thread?.account.address ?? "" })
            readonly property bool menusOpen: actions.menusOpen || pane.stack.senderOpen || pane.stack.previewer.visible || pane.stack.fileMenu.visible
            readonly property bool keys: thread !== null && !menusOpen

            // The sends cover their copies in this thread too (SendTracker.View).
            SendTracker.View {
                id: sent
                thread: win.threadId
                messages: root.thread?.messages ?? []
                reader: reader
            }
            Component.onDestruction: compose?.sends?.removeView(sent)
            Component.onCompleted: {
                compose.sends.addView(sent)
                pane.stack.imagesFrom = win.shell.messageStack.imagesFrom
                reader.open(win.threadId)
                pane.follow()
                pane.flickable.forceActiveFocus()
            }
            // The person asked for this thread: it is read once it has shown for a moment. Mail that
            // comes later stays unread.
            onThreadChanged: {
                if (!thread) return
                subject = thread.subject
                if (!markRead.asked) markRead.restart()
                markRead.asked = true
            }
            onMessagesChanged: {
                actions.refreshCurrent()
                if (messages.length) pane.observe(win.threadId, messages)
            }
            Timer {
                id: markRead
                property bool asked: false
                interval: 600
                onTriggered: if (root.messages.some(m => m.unread)) MailService.setUnread(win.threadId, false)
            }

            function showToast(options, action) {
                toast.perform = action ?? null
                toast.message = options.message
                toast.tone = options.tone ?? ""
                toast.action = options.action ?? ""
                toast.show()
            }
            function notify(text) { showToast({ message: text, tone: "error" }) }
            // A reply quotes the text selected in its message alone, as in the main window.
            function answer(kind, message) {
                if (message < 0) return
                if (kind === "forward") {
                    const blocked = pane.stack.forwardBlocked(message)
                    if (blocked) notify(blocked)
                    else compose.openBeside(origin, kind, message)
                    return
                }
                pane.stack.selectionIn(message, text => compose.openBeside(origin, kind, message, "", null, String(text ?? "").trim() ? String(text) : ""))
            }
            // Reply or Reply all, by the bar and the keys: Reply all only where there is more than one.
            function reply(all, message) {
                answer(all && pane.stack.messageOf(message)?.can_reply_all === true ? "replyAll" : "reply", message)
            }

            // R and Shift R, with Settings › Compose › Default reply as in ComposeFlow.replyByKey.
            function replyByKey(other) { reply(win.shell.defaultReplyAll !== other, pane.stack.keyTarget()) }

            ThreadReader { id: reader }
            ReaderState { id: reading; threadId: win.threadId }

            ThreadPane {
                id: pane
                anchors.fill: parent
                shell: win.shell
                reader: reader
                reading: reading
                actions: actions
                threadId: win.threadId
                thread: root.thread
                messages: root.messages
                readerPad: root.narrow ? 24 : 40
                stack.narrowFiles: root.narrow
                // A reply that leaves with the page at its end stays in view.
                property Item launched: null
                anchor: root.thread ? launched ?? stack.newestCard : null
                stack.outgoing: root.thread ? root.compose.sends.outgoingFor(win.threadId) : []
                stack.sends: root.compose.sends
                // The app's window buttons are in the main window only.
                toolbar.buttonsRoom: 0
                stack.menusOpen: actions.menusOpen

                ReplyBar {
                    // It answers your own message on its way when that is the newest, as the main
                    // window's bar does, and waits while a reply has not settled.
                    readonly property var answered: {
                        const newest = pane.stack.items[pane.stack.items.length - 1]
                        const own = newest?.kind === "outgoing" ? pane.stack.messageOf(root.compose.sends.replyTarget(win.threadId)) : null
                        return own ?? root.newestSent
                    }
                    Layout.fillWidth: true
                    Layout.topMargin: 6
                    visible: answered !== null && !root.messages.some(m => m.draft) && !root.compose.sends.holdsReplyBar(win.threadId)
                    name: {
                        const m = answered
                        const to = m?.to?.[0]
                        const who = !m ? "" : m.from !== "You" ? m.from : to ? (to.name || to.email.split("@")[0]) : ""
                        return who.split(" ")[0]
                    }
                    canReplyAll: answered?.can_reply_all === true
                    replyAllFirst: win.shell.defaultReplyAll
                    forwardOffline: answered !== null && pane.stack.forwardBlocked(answered.id) !== ""
                    onReplyClicked: root.reply(false, answered.id)
                    onReplyAllClicked: root.reply(true, answered.id)
                    onForwardClicked: root.answer("forward", answered.id)
                }
            }
            Connections {
                target: pane.stack
                function onComposeRequested(kind, message) {
                    Analytics.count(({reply: "reply", replyAll: "reply_all", replyList: "reply_all", forward: "forward"})[kind] ?? "", "message_card")
                    root.answer(kind, message)
                }
                function onDraftEditRequested(message) { root.compose.editDraftMessage(message, true) }
                function onDraftDiscardRequested(message) { root.compose.discardDraftMessage(message) }
                function onSenderSearchRequested(address) { win.shell.senderSearchRequested(address) }
                function onSenderComposeRequested(address) { root.compose.openBeside(root.origin, "new", -1, address) }
                function onMailtoRequested(link) {
                    const fields = root.compose.mailtoFields(link)
                    root.compose.openBeside(root.origin, "new", -1, fields.to, fields)
                }
                function onSendRetryRequested(outbox) { root.compose.retrySend(outbox) }
                function onSendEditRequested(outbox) { root.compose.undo(outbox, root.compose, "card") }
                function onOutgoingCardAdded(outbox, card) {
                    // A quick send is already on its way when its card shows.
                    const launching = ["submitting", "pending", "sending"].includes(root.compose.sends.recordOf(outbox)?.shown)
                    if (!launching || !pane.flickable.atYEnd) return
                    pane.launched = card
                    pane.follow()
                }
                function onAccountRequested(account) {
                    win.shell.windowRequested()
                    win.shell.openAccountSettings(account)
                }
                function onOriginalRequested(message) { win.shell.openOriginal(message, win.threadId) }
                function onCalendarRequested() {
                    win.shell.windowRequested()
                    win.shell.calendarRequested(Qt.OtherFocusReason)
                }
                function onCopied(text) { root.showToast({ message: text }) }
                function onNotice(text) { root.notify(text) }
                function onToast(options, action) { root.showToast(options, action) }
                // "Always show images from …" holds in both readers. The list only grows, and two reads
                // of one list are not the same object, so its length tells whether to copy it.
                function onImagesFromChanged() {
                    if (win.shell.messageStack.imagesFrom.length !== pane.stack.imagesFrom.length)
                        win.shell.messageStack.imagesFrom = pane.stack.imagesFrom
                }
            }
            Connections {
                target: win.shell.messageStack
                function onImagesFromChanged() {
                    if (pane.stack.imagesFrom.length !== win.shell.messageStack.imagesFrom.length)
                        pane.stack.imagesFrom = win.shell.messageStack.imagesFrom
                }
            }
            Connections {
                target: MailService
                function onAccountsJsonChanged() { reader.refreshAccounts() }
                // The thread is gone (deleted for good, its account removed).
                function onThreadMenuReady(id, json) {
                    if (id === win.threadId && markRead.asked && JSON.parse(json) === null) win.closeRequested()
                }
            }

            ReaderActions {
                id: actions
                windowed: true
                stack: pane.stack
                shell: actionShell
                onMoved: ids => { if (ids.includes(win.threadId)) win.closeRequested() }
            }
            // What ReaderActions needs of a mail screen, for this window's thread alone.
            QtObject {
                id: actionShell
                readonly property var selection: ({})
                readonly property real currentThread: win.threadId
                readonly property var thread: root.thread
                readonly property string folder: win.folder
                readonly property string mailbox: win.mailbox
                readonly property QtObject threads: QtObject {
                    readonly property bool searching: win.searching
                    function archive(id) { win.shell.threads.archive(id) }
                    function trash(id) { win.shell.threads.trash(id) }
                }
                readonly property QtObject compose: QtObject {
                    readonly property bool defaultReplyAll: win.shell.defaultReplyAll
                    readonly property bool offline: root.compose.offline
                    function open(kind, message) { root.answer(kind, message) }
                    function forwardAsAttachment(message) { root.compose.forwardAsAttachment(message, true) }
                }
                function readerUsed() {}
                function stopAutoRead(id) {
                    markRead.stop()
                    if (id === win.shell.currentThread) win.shell.stopAutoRead(id)
                }
                function searchSender(address) { win.shell.senderSearchRequested(address) }
                function offerUnarchive(ids) { win.shell.offerUnarchive(ids) }
                function refuse(entry) { root.notify(entry.reason) }
                function openShortcutSheet(via) {
                    win.shell.windowRequested()
                    win.shell.openShortcutSheet(via)
                }
            }

            Toast {
                id: toast
                property var perform: null
                parent: pane
                onActionClicked: if (perform) perform()
            }

            KeyAction { action: "view.zoomIn"; enabled: root.keys; onActivated: pane.zoomTo(pane.stack.stepZoom(1)) }
            KeyAction { action: "view.zoomOut"; enabled: root.keys; onActivated: pane.zoomTo(pane.stack.stepZoom(-1)) }
            KeyAction { action: "view.zoomReset"; enabled: root.keys; onActivated: pane.zoomTo(1) }
            KeyAction { action: "mail.archive"; enabled: root.keys; onActivated: actions.runCurrent("archiveKey") }
            KeyAction { action: "mail.delete"; enabled: root.keys; onActivated: actions.runCurrent("delete") }
            KeyAction { action: "mail.star"; enabled: root.keys; onActivated: actions.runCurrent("starKey") }
            KeyAction { action: "mail.toggleRead"; enabled: root.keys; onActivated: actions.runCurrent("readKey") }
            KeyAction { action: "mail.move"; enabled: root.keys; onActivated: actions.runCurrent("move") }
            KeyAction { action: "mail.reply"; enabled: root.keys; onActivated: root.replyByKey(false) }
            KeyAction { action: "mail.replyAll"; enabled: root.keys; onActivated: root.replyByKey(true) }
            KeyAction {
                action: "mail.replyList"
                enabled: root.keys
                onActivated: {
                    const target = pane.stack.keyTarget()
                    if (pane.stack.messageOf(target)?.can_reply_list === true) root.answer("replyList", target)
                }
            }
            KeyAction { action: "mail.forward"; enabled: root.keys; onActivated: root.answer("forward", pane.stack.keyTarget()) }
            Shortcut {
                sequence: "Esc"
                enabled: !root.menusOpen && !(toast.returnFocus)
                onActivated: win.closeRequested()
            }
        }
    }
}
