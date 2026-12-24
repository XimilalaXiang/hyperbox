import QtCore
import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox
import Hyperbox.Ui

// The Inbox screen: the mail panel, the Unified Inbox and the reader, from the Hyperbox.Ui screen
// kit, on the mail engine (MailService, ThreadListModel, ThreadReader). Main.qml puts it in a window
// beside the app rail (AppRail, sidebar.md direction B); hyperbox-capture renders it alone.
AppFrame {
    id: root

    // Islands: the list and the reader are islands on the chrome, beside the sidebar.
    islands: Theme.islands && !compact
    island: [pane, addedPane, summaryPane, outboxReader].find(p => p.visible) ?? null

    // Settings › Appearance › Layout, where the thread pane sits: right (beside the list) or
    // bottom (under it). Main.qml keeps it.
    property string readingPane: "right"
    signal readingPaneRequested(string value)
    // The pane is open or closed as the person left it, the same for right and bottom.
    property bool paneOpen: true
    // Full view, a toggle in the pane (ReaderToolbar) for either layout: the list has the window,
    // and each thread opens in its place, as in a compact window.
    property bool fullView: false

    readonly property alias readerActions: actions
    readonly property alias messageStack: pane.stack
    readonly property alias listPane: list
    // compact | comfortable (Settings › Appearance). Kept between runs.
    // compact | comfortable (Settings › Appearance).
    property alias density: list.density
    // Previews: the snippet line (Settings › Appearance). View options asks for a change of
    // these app-wide values; Main.qml keeps them.
    property alias previews: list.previews
    // Settings › Appearance › Account in the list: bar | dot | icon.
    property alias accountStyle: list.accountStyle
    // Settings › Appearance › Sidebar counts: unread threads, not new mail.
    property bool countUnread: false
    signal densityRequested(string value)
    signal previewsRequested(bool on)
    readonly property alias listOptions: listOptions
    property bool matchHtmlMail: true
    // Settings › Compose › Default reply: R and the main reply buttons reply to all.
    property bool defaultReplyAll: false
    // Settings › Advanced › Text editor (Main's `advancedSettings`), for the composers.
    property QtObject editorSettings: null
    signal editorSettingsRequested()
    // Settings › Compose › Mark addresses outside my domains, and the domains typed there.
    property bool markExternal: false
    property string internalDomainsText: ""
    // Settings › Advanced: collapsed messages whose page loads before a click.
    property int preparedPages: 2
    property alias dimReadThreads: list.dimReadThreads
    // Remote images wait until the user allows them (Settings › Accounts).
    property bool blockRemoteImages: false
    property bool gravatar: false
    property bool companyLogos: false
    property string senderFaces: "initials"
    readonly property alias threads: inbox
    readonly property alias toast: toast
    readonly property alias actionBar: actionBar
    readonly property alias summaryPane: summaryPane
    property alias windowHandlesClose: compose.windowHandlesClose
    property bool readingVisible: true
    property bool workspaceActive: true
    property bool calendarPending: false
    readonly property bool mailContentActive: workspaceActive && !calendarPending
    property Item previousWorkspaceFocus
    // The app rail in Main.qml: the shell moves the focus to it (F6, L, back from Settings).
    property Item appRail: null
    // The rail shows beside the shell, except on a narrow window's list and thread pages (S10).
    readonly property bool railShown: !compact || page === 0
    // The rail's sidebar button: "Collapse sidebar" while the panel shows.
    readonly property bool panelShown: docked ? sidebarExpanded : overlay.visible
    property int lastMailPage: 1
    // Settings opened from the rail give the focus back to the rail (Main.qml); from the mail,
    // to where it was.
    function restoreAfterSettings(reason = Qt.TabFocusReason) {
        if (!mailContentActive || !visible) return
        restoreWorkspaceFocus(reason)
    }
    function prepareWorkspaceLeave(reason = Qt.TabFocusReason) {
        if (!compose.suspendWorkspace()) {
            draftRetention.requestReason = reason
            draftRetention.open()
            return false
        }
        const current = Window.window?.activeFocusItem
        if (current && (inside(current, list) || inside(current, pane)))
            previousWorkspaceFocus = current
        if (overlay.visible) overlay.close()
        return true
    }
    function inside(item, ancestor) {
        for (let child = item; child; child = child.parent)
            if (child === ancestor) return true
        return false
    }
    function restoreWorkspaceFocus(reason = Qt.TabFocusReason) {
        if (!mailContentActive || !visible) return
        if (compose.restoreWorkspace()) return
        if (compact && page === 0) showPage(lastMailPage, reason)
        if (previousWorkspaceFocus?.visible && previousWorkspaceFocus.enabled)
            previousWorkspaceFocus.forceActiveFocus(reason)
        else focusPage(reason)
    }
    function chooseMail(reason) {
        if (calendarPending) mailRequested(reason)
        else if (compact && page === 0) showPage(lastMailPage, reason)
        else if (overlay.visible) overlay.close()
    }
    Dialog {
        id: draftRetention
        objectName: "mailWorkspaceDraftError"
        property int requestReason: Qt.TabFocusReason
        title: qsTr("Hyperbox could not keep this draft")
        body: qsTr("Your draft is still open. Check the sending account and available storage, then try again.")
        cancelText: qsTr("Keep editing")
        confirmText: qsTr("Retry and switch")
        enterConfirms: false
        onAccepted: Qt.callLater(() => root.calendarRequested(requestReason))
    }
    readonly property alias workspaceDraftError: draftRetention
    readonly property alias compose: compose
    readonly property alias readerPane: pane
    readonly property alias outboxReader: outboxReader
    readonly property alias banner: offline
    readonly property alias pickPane: addedPane
    readonly property alias sidebarOverlay: overlay
    // For tst_Sidebar.qml: the marks of notifications.md C2, by markKey().
    property alias countMarks: sidebarState.countMarks
    function markKey(account) { return sidebarState.markKey(account) }
    readonly property var accounts: JSON.parse(MailService.accountsJson)
    // The thread of the current row. From the row itself, not from currentIndex: when the
    // current row leaves the list (archive, trash, a change from another device), the list makes
    // the next row current at the same index, and only the current item tells.
    readonly property real currentThread: draftsView ? draftReaderThread : !restoringMailbox && list.listView.currentItem ? (list.listView.currentItem.model.threadId ?? -1) : -1
    // The thread the reader shows. While the current thread loads, the reader shows nothing,
    // never a thread that is no longer current (triage.md T1).
    readonly property real threadShown: reader.shown
    readonly property var thread: reader.json.length > 0 && reader.shown === currentThread ? JSON.parse(reader.json) : null
    // The thread's messages, and those the reader shows: a server copy of a draft that shows as
    // its own line or box is left out (artboard ThreadDraft), and so are the copy and the mirror
    // of your own message on its way, which its outgoing card shows (SendTracker.shownMessages).
    readonly property var allMessages: thread ? thread.messages : []
    readonly property var messages: compose.sends.shownMessages.filter(m => !compose.coversDraft(m))
    // The newest message that is not a draft: what Reply and the reply bar answer.
    readonly property var newestSent: {
        for (let i = messages.length - 1; i >= 0; --i)
            if (!messages[i].draft) return messages[i]
        return null
    }
    readonly property bool newestCanReplyAll: newestSent?.can_reply_all === true

    // Multi-select (Hyperbox UI ActionBar README): the checked threads (see
    // ThreadListModel selectionJson). While some are checked, J and K move only the keyboard
    // cursor and the open thread pane shows the summary; Enter opens the cursor's thread
    // (`openedThread`). With one page at a time there is no summary: the reader page shows only a
    // thread.
    readonly property var selection: JSON.parse(inbox.selectionJson || "{}")
    readonly property bool selecting: inbox.checkedCount > 0 && !draftsView
    property real openedThread: -1
    readonly property bool summaryWanted: selecting && openedThread !== currentThread
    readonly property bool showSummary: summaryWanted && !paged && paneOpen
    // The reader page: its thread is the target of the keys, whatever is checked.
    readonly property bool readerPaged: paged && page === 2
    // The thread the reader last showed: it comes back when the checks clear.
    property real heldThread: -1
    onOpenedThreadChanged: if (openedThread >= 0) heldThread = openedThread
    onSelectingChanged: {
        if (selecting) {
            heldThread = currentThread
            if (readerPaged) showPage(1)
            return
        }
        const row = !paged && paneOpen && list.currentIndex >= 0 && openedThread !== currentThread ? inbox.rowOf(heldThread) : -1
        openedThread = -1
        heldThread = -1
        if (row >= 0) {
            list.currentIndex = row
            list.listView.positionViewAtIndex(row, ListView.Contain)
        }
        readSoon()
    }

    // The account just added (its name), until a thread opens (`addedSeen`). The newest thread
    // does not open by itself then: the reader says what happens (artboards ImapFirstSync, ImapDone).
    property string addedAccount: ""
    // The calendars it connected ([{ name, color }]), listed under "… is ready"
    // (CalendarConnected).
    property var addedCalendars: []
    // The accounts in their first sync: [{ name, tone, messages }].
    readonly property var accountSyncs: JSON.parse(AccountSetup.syncing)
    property var firstSyncs: accountSyncs.filter(a => scope < 0 || a.id === scope)
    readonly property bool showAdded: addedAccount !== "" && thread === null
    // The welcome is done once a thread opens: with no thread later (Inbox Zero, a thread
    // archived) the reader is the normal empty one, not "… is ready" again.
    signal addedSeen()
    onThreadChanged: if (thread !== null && addedAccount !== "") addedSeen()
    MailStatus {
        id: status
        threads: inbox
        scope: root.scope
        place: root.folder || (root.mailbox === "inbox" ? qsTr("Inbox") : root.mailboxTitle)
        accountSyncs: root.accountSyncs
        firstSyncs: root.firstSyncs
    }
    readonly property alias problem: status.problem
    readonly property alias fixStatus: status.fixStatus
    readonly property bool listEmpty: draftsView ? draftRows.count === 0 : outboxView ? outboxRows.count === 0 : inbox.threadCount === 0
    readonly property bool firstLoad: listEmpty && !inbox.searching && inbox.folderLoading && !problem && !inbox.folderError
    // In a first load the reader says mail is on its way (artboard ImapFirstSync). With no
    // thread at all it stays empty (artboards InboxClear, SearchEmpty).
    readonly property bool showPick: !showAdded && firstLoad
    // No thread, and an account cannot sync: the reader says why the list is empty and what
    // happens next (LoadingEmptyKit, offline pane).
    readonly property bool showWaiting: !showAdded && !showPick && problem !== null
        && listEmpty && !inbox.searching
    // When the last sync of every account finished (ms), for "Nothing new since 09:41".
    property real syncedAt: MailService.status === "Synced just now" ? Date.now() : 0
    Connections {
        target: MailService
        function onStatusChanged() { if (MailService.status === "Synced just now") root.syncedAt = Date.now() }
        function onAccountRemoved(account, error) {
            if (!error) navigation.clear()
            if (!error && account === root.scope) {
                const remaining = root.accounts.filter(a => a.id !== account)
                root.setMailbox(remaining.length === 1 ? remaining[0].id : -1, "inbox", "")
            }
        }
    }
    // Opens "add account" (Main.qml).
    signal calendarRequested(int reason)
    // A booking page in Calendar ("setup", "new", "bookings", "et:<id>"), from the palette.
    signal bookingRequested(string view)
    // "Set up booking…" in a draft's More menu: `reply` is its first recipient's first name.
    signal bookingSetupFromReply(string reply)
    // The composer's "Edit signature": the signature window for this From address.
    signal signatureWindowRequested(real account, int tone, string address, string name)
    signal mailRequested(int reason)
    signal addAccount()
    // Opens Settings (Main.qml): the rail's settings button.
    signal openSettings(int reason)
    // The update journey (UpdateFlow in Main.qml): More's update item and the palette's commands.
    property QtObject updates: null
    signal openAccountSettings(real account)

    onAddedAccountChanged: announceAdded()
    function announceAdded() {
        if (addedAccount === "") return
        compose.showToast({ message: qsTr("%1 added").arg(addedAccount) })
    }

    // The demo shows its mail at the demo's "now", as the approved screens do.
    Component.onCompleted: {
        if (MailService.nowMs > 0) Format.now = MailService.nowMs
        announceAdded()
        Qt.callLater(restoreMailbox)
    }

    // Apply the global preference to every mailbox.
    property bool searchOnServer: true
    ThreadListModel {
        id: inbox
        // The first rows arrive after the first sync: open the newest Thread.
        onThreadCountChanged: if (!root.draftsView && !root.restoringMailbox && root.pendingThread < 0 && !searching && !root.searchReturn && list.currentIndex < 0 && threadCount > 0 && root.addedAccount === "" && root.viewing === null) list.currentIndex = 0
    }

    ThreadReader {
        id: reader
    }

    ListViewOptions {
        id: listOptions
        parent: root
        shell: root
        model: inbox
        pane: list
        density: root.density
        previews: root.previews
        onDensityRequested: v => root.densityRequested(v)
        onPreviewsRequested: on => root.previewsRequested(on)
    }

    // Open the current Thread; an unread one that the person chose is read once it has been open
    // for a moment. Its neighbors are read ahead, so J, K and the next thread after archive open
    // at once.
    onCurrentThreadChanged: {
        // The reader shows no thread: the visit ends, also when the same thread opens next.
        if (currentThread < 0) reading.observed = -1
        else if (chosenThread !== currentThread) chosenThread = -1
        actions.dismiss()
        reader.open(currentThread)
        pane.follow()
        readSoon()
        if (!draftsView) {
            messageStack.pin(currentThread)
            prepareNeighbors.restart()
        }
        followThread()
    }

    // The neighbors are read and prepared once the thread's open motion has ended, so their work
    // never shares its frames (it delayed the thread's show by 20-30 ms, and each made a view).
    Timer {
        id: prepareNeighbors
        interval: Theme.duration.slow + 50
        onTriggered: {
            const i = list.currentIndex
            root.prepareThread(inbox.threadId(i + 1))
            root.prepareThread(inbox.threadId(i - 1))
        }
    }
    // A thread likely next is read ahead, and the page of its newest message is made on the reader's
    // shelf, so its open shows the page at once (a read already in makes the page now; one on its
    // way makes it when it comes).
    function prepareThread(thread) {
        if (thread < 0) return
        reader.prefetch(thread)
        messageStack.prepareThread(thread)
    }
    Connections {
        target: reader
        function onPrefetched(thread) { messageStack.prepareThread(thread) }
    }

    // A thread that shows after its loading state was on screen fades in; a fast one does not.
    onThreadShownChanged: {
        if (threadShown !== currentThread) return
        if (pane.loadSeen) pane.fadeIn()
        readSoon()
    }

    ReaderState {
        id: reading
        threadId: root.currentThread
        draft: compose.replyLine?.message ?? -1
    }
    onMessagesChanged: {
        actions.refreshCurrent()
        if (!thread || threadShown !== currentThread) return
        pane.observe(currentThread, messages)
    }
    // A background delivery can populate an empty list and select its first row.
    // Give the reader its normal read delay only while the person can see it.
    onReaderOnScreenChanged: readSoon()
    // The thread the person chose in the list or used in the reader. Hyperbox opens threads by
    // itself too (the newest one of a mailbox, the next one after an archive): such a thread stays
    // unread until the person uses it, or mail nobody looked at would be marked read.
    property real chosenThread: -1
    function choose(thread) {
        chosenThread = thread
        readSoon()
    }
    // The arrows, J and K: the thread they show is the person's choice. With no reader on screen
    // (the list page, a closed pane) only the cursor moves.
    function cursorMoved() {
        if (draftsView || !readerSlot) return
        if (selecting && readerPaged) openedThread = currentThread
        choose(currentThread)
    }
    // Only the first use counts: a thread marked unread again stays unread while the person goes on.
    function readerUsed() {
        if (currentThread >= 0 && !showSummary && chosenThread !== currentThread) choose(currentThread)
    }
    // The read delay counts from when the thread's content shows: a thread that loads for longer
    // than the delay is read after it shows, not never.
    function readSoon() {
        if (readerOnScreen && currentThread >= 0 && chosenThread === currentThread && threadShown === currentThread) markRead.restart()
        else markRead.stop()
    }
    Timer {
        id: markRead
        interval: 600
        onTriggered: if (root.readerOnScreen && !root.showSummary && root.messages.some(m => m.unread)) MailService.setUnread(root.currentThread, false)
    }
    // The person set the thread's read state: using it does not change that.
    function stopAutoRead(thread) {
        markRead.stop()
        if (thread === currentThread) chosenThread = thread
    }

    // Thread actions, from the toolbar and the keyboard (the Hyperbox UI README "Keyboard").
    // Archive and trash take the row out at once; the next older thread opens (triage.md T1).
    // The keyboard focus stays in the list, also after a click on the toolbar.
    function archive(via = "shortcut") { actions.runCurrent("archiveKey", via) }
    function trash(via = "shortcut") { actions.runCurrent("delete", via) }
    function toggleStar(via = "shortcut") { actions.runCurrent("starKey", via) }
    function markUnread(via = "shortcut") { actions.runCurrent("readKey", via) }
    // An action that cannot run: Move across accounts shows its reason above Move at once, any
    // other reason is an error toast.
    function refuse(entry) {
        if (selecting && entry.id === "move") actionBar.showMoveReason()
        else compose.notify(entry.reason)
    }
    // A bulk Archive, Delete, Move to Inbox or Move (ActionBar README "Motion"): the rows fade
    // together over duration-exit, then fold while the rows below close the gap over
    // duration-base, then leave. The cursor goes to the thread that comes back to the reader, or
    // to the first row after them; the toast names the count.
    property var removal: null
    function removeTogether(rows, kind, destination = -1, name = "") {
        if (removal) return
        const ids = rows.map(r => r.id)
        const at = ids.map(id => inbox.rowOf(id)).filter(i => i >= 0)
        let next = !paged && paneOpen && inbox.rowOf(heldThread) >= 0 && !ids.includes(heldThread) ? heldThread : -1
        for (let i = Math.max(...at) + 1; i < list.listView.count && next < 0; i++)
            if (!ids.includes(inbox.threadId(i))) next = inbox.threadId(i)
        for (let i = Math.min(...at) - 1; i >= 0 && next < 0; i--)
            if (!ids.includes(inbox.threadId(i))) next = inbox.threadId(i)
        removal = { rows, kind, destination, name, next }
        list.leavingThreads = ids
        fadeRows.restart()
    }
    Timer {
        id: fadeRows
        interval: Theme.fade(Theme.duration.exit) + Theme.duration.base * Theme.motionScale
        onTriggered: root.finishRemoval()
    }
    function finishRemoval() {
        const r = removal
        removal = null
        for (const row of r.rows) {
            if (r.kind === "archive") inbox.archive(row.id)
            else if (r.kind === "delete") inbox.trash(row.id)
            else if (r.kind === "inbox") inbox.moveTo(row.id, row.inboxId, row.inSpam ? row.spamId : row.inTrash ? row.trashId : actions.sourceFolder(row))
            else inbox.moveTo(row.id, r.destination, actions.sourceFolder(row))
        }
        list.leavingThreads = []
        inbox.clearChecked()
        if (r.next >= 0) list.currentIndex = inbox.rowOf(r.next)
        const n = r.rows.length
        const threads = n === 1 ? qsTr("1 thread") : qsTr("%1 threads").arg(n.toLocaleString(Format.locale, "f", 0))
        if (r.kind === "archive") {
            offerUnarchive(r.rows.map(row => row.id))
            return
        }
        // Undo of the other moves comes with the engine's undo call.
        compose.showToast({ message: ({ delete: qsTr("Moved %1 to Trash").arg(threads), inbox: qsTr("Moved %1 to Inbox").arg(threads),
                                        move: qsTr("Moved %1 to %2").arg(threads).arg(r.name) })[r.kind],
                            icon: r.kind === "delete" ? "trash" : "check" })
    }
    // After an archive (E, the row's button, a row swipe, a selection): the toast offers Undo (Z).
    // The engine unarchives, as for Undo of Send and archive, and the first thread opens again in
    // the Inbox.
    function offerUnarchive(ids) {
        const n = ids.length
        const threads = n === 1 ? qsTr("1 thread") : qsTr("%1 threads").arg(n.toLocaleString(Format.locale, "f", 0))
        compose.showToast({ message: qsTr("Archived %1").arg(threads), icon: "check", action: qsTr("Undo"), kbd: Keymap.hint("app.undo"), undo: true }, () => {
            for (const id of ids) MailService.unarchiveThread(id)
            if (root.mailbox === "inbox" && root.folder === "" && !inbox.searching) root.unarchived = ids[0]
        })
    }
    function searchSender(address) {
        if (!address) return
        list.search.text = ""
        list.search.chips = ['from:"' + address.replace(/"/g, "") + '"']
        list.search.input.forceActiveFocus()
    }

    // "Open in new window": a window for each thread, raised when the same thread opens again. The
    // windows go with the shell.
    property var readerWindows: []
    // Windows beside the main one that show mail: while one is open, closing the main window only
    // hides it (Main.qml).
    readonly property int secondaryWindows: compose.windows.length + readerWindows.length + originalWindows.length
    signal readerWindowClosed()
    // A thread's window asks for something that the main window shows.
    signal windowRequested()
    signal senderSearchRequested(string address)
    Component { id: readerWindowComponent; ReaderWindow {} }
    function openThreadWindow(thread) {
        let win = readerWindows.find(w => w.threadId === thread)
        if (!win) {
            win = readerWindowComponent.createObject(root, { shell: root, threadId: thread, folder: root.folder, mailbox: root.mailbox, searching: inbox.searching })
            win.closeRequested.connect(() => closeThreadWindow(win))
            readerWindows = readerWindows.concat([win])
        }
        compose.raiseWindow(win)
    }
    function closeThreadWindow(win) {
        if (!readerWindows.includes(win)) return
        readerWindows = readerWindows.filter(w => w !== win)
        win.release()
        readerWindowClosed()
    }
    // "View original": a window for each message, raised when the same message opens again.
    property var originalWindows: []
    Component { id: originalWindowComponent; OriginalWindow { quitting: root.compose.quitting } }
    function openOriginal(message, thread) {
        let win = originalWindows.find(w => w.messageId === message)
        if (!win) {
            win = originalWindowComponent.createObject(root, { messageId: message, threadId: thread })
            win.closeRequested.connect(() => closeOriginal(win))
            win.spamRequested.connect(() => {
                actions.runOpen(win.threadId, "spam")
                closeOriginal(win)
            })
            win.accountsRequested.connect(account => {
                root.windowRequested()
                root.openAccountSettings(account)
            })
            originalWindows = originalWindows.concat([win])
        }
        compose.raiseWindow(win)
    }
    function closeOriginal(win) {
        if (!originalWindows.includes(win)) return
        originalWindows = originalWindows.filter(w => w !== win)
        win.release()
        readerWindowClosed()
    }
    // The messages of the reader, or of the thread's window, that shows message `id`.
    function stackWith(id) {
        return [messageStack].concat(readerWindows.map(w => w.pane.stack)).find(s => s.messageOf(id)) ?? messageStack
    }

    ReaderActions {
        id: actions
        parent: root
        shell: root
        stack: root.messageStack
    }
    readonly property bool mailKeys: visible && mailContentActive && !overlay.visible && !actions.menusOpen && !globalMenusOpen
        && !compose.sheet.visible && !compose.inlineEditing && !list.search.input.activeFocus
        && !messageStack.senderOpen
    KeyAction { action: "view.zoomIn"; enabled: root.mailKeys && root.thread !== null; onActivated: pane.zoomTo(messageStack.stepZoom(1)) }
    KeyAction { action: "view.zoomOut"; enabled: root.mailKeys && root.thread !== null; onActivated: pane.zoomTo(messageStack.stepZoom(-1)) }
    KeyAction { action: "view.zoomReset"; enabled: root.mailKeys && root.thread !== null; onActivated: pane.zoomTo(1) }
    KeyAction { action: "mail.archive"; enabled: root.mailKeys && root.currentThread >= 0; onActivated: root.archive() }
    KeyAction { action: "mail.delete"; enabled: root.mailKeys && root.currentThread >= 0; onActivated: root.trash() }
    KeyAction { action: "mail.star"; enabled: root.mailKeys && root.currentThread >= 0; onActivated: root.toggleStar() }
    KeyAction { action: "mail.toggleRead"; enabled: root.mailKeys && root.currentThread >= 0; onActivated: root.markUnread() }
    KeyAction { action: "mail.move"; enabled: root.mailKeys && root.currentThread >= 0; onActivated: actions.runCurrent("move") }
    KeyAction { action: "mail.select"; enabled: root.mailKeys && !root.draftsView && list.currentIndex >= 0; onActivated: inbox.toggleChecked(list.currentIndex) }
    KeyAction { action: "mail.selectDown"; enabled: root.mailKeys && !root.draftsView && list.currentIndex >= 0; onActivated: root.extendSelection(1) }
    KeyAction { action: "mail.selectUp"; enabled: root.mailKeys && !root.draftsView && list.currentIndex >= 0; onActivated: root.extendSelection(-1) }
    // Ctrl A checks every thread only while the list has the focus: in the reader it selects the
    // mail's text, and in an editor it selects the text (a page takes no shortcut override).
    KeyAction { action: "mail.selectAll"; enabled: root.mailKeys && !root.draftsView && root.inside(root.Window.activeFocusItem, list); onActivated: inbox.checkAll() }
    // Select all and Select unread of the command palette and the selection menu: the loaded
    // threads, wherever the focus is. The list then takes the focus, so the keys act on the
    // selection.
    readonly property bool canSelectAll: !draftsView && !outboxView && list.listView.count > 0
    readonly property bool canSelectUnread: canSelectAll && inbox.unreadRows > 0
    function selectAll() {
        inbox.checkAll()
        showSelected()
    }
    function selectUnread() {
        inbox.checkUnread()
        showSelected()
    }
    function showSelected() {
        if (paged) showPage(1)
        list.listView.forceActiveFocus()
    }
    // Enter opens the cursor's thread; the checks and the bar stay.
    KeyAction {
        action: "mail.open"
        enabled: root.mailKeys && root.showSummary && root.currentThread >= 0
        onActivated: {
            root.openedThread = root.currentThread
            root.choose(root.currentThread)
        }
    }
    // Shift J, Shift K: the cursor moves and the range runs from the anchor to it.
    function extendSelection(by) {
        const from = list.currentIndex
        const to = Math.max(0, Math.min(list.listView.count - 1, from + by))
        // The check comes first: the selection keeps the thread the reader shows.
        inbox.checkRange(from, to)
        list.currentIndex = to
    }
    KeyAction { action: "workspace.search"; enabled: root.mailKeys; onActivated: list.search.input.forceActiveFocus() }
    KeyAction { action: "workspace.next"; enabled: root.mailKeys; onActivated: root.next() }
    KeyAction { action: "workspace.previous"; enabled: root.mailKeys; onActivated: root.previous() }

    // A refused action, from the engine: the error toast.
    Connections {
        target: MailService
        function onNotice(text) { compose.notify(text) }
        function onAccountsJsonChanged() { reader.refreshAccounts() }
        function onActionCompleted(text) { compose.showToast({message: text, icon: "check"}) }
    }
    Connections {
        target: inbox
        function onNotice(text) { compose.notify(text) }
    }
    // Over the reader, 24 px above its bottom (.hb-toast; artboards Offline and ImapFirstSync).
    // The update offer is about the whole app, not the open thread: it centres in the window.
    SendToast {
        id: toast
        parent: inverse ? T.Overlay.overlay : root.readerArea
    }
    // The sends' motion over the window: the composer's fold into the pill and back, the
    // countdown, and the path of each send to its card or its pill.
    SendStage {
        id: sendStage
        flow: compose
        tracker: compose.sends
        pane: pane
        stack: root.messageStack
        list: list
        inbox: inbox
        reader: reader
        toast: toast
        thread: root.currentThread
        readerShows: root.readerOnScreen
    }
    // The pane in the reader's place now: the bar and the toast sit over it. The list holds them
    // where it is alone (artboards MultiSelectNarrow, LayoutPane).
    readonly property Item readerArea: compact && page === 0 ? navColumn : !readerSlot ? list
        : addedPane.visible ? addedPane : summaryPane.visible ? summaryPane : outboxReader.visible ? outboxReader : pane
    // The reader's place shows: as the open pane, or as the reader page.
    readonly property bool readerSlot: paged ? page === 2 : paneOpen
    readonly property bool addedWanted: showAdded || showPick || showWaiting
    ActionBar {
        id: actionBar
        parent: root.readerArea
        // A popup sits in the window's overlay: it hides with the mail view (Settings, the
        // calendar) on its own, and shows again with the checks when the mail comes back.
        visible: root.mailContentActive && root.selecting && !root.readerPaged && !root.paletteOpen && !commands.opened && root.removal === null
        count: inbox.checkedCount
        place: root.mailbox === "trash" && root.folder === "" ? "trash"
            : root.mailbox === "inbox" && root.folder === "" && !inbox.searching ? "inbox" : "folder"
        markLabel: root.selection.unread ? qsTr("Mark as read") : qsTr("Mark as unread")
        starLabel: root.selection.starred ? qsTr("Unstar") : qsTr("Star")
        moveBlocked: (root.selection.accounts?.length ?? 0) > 1 ? qsTr("Pick threads from one account to move them.") : ""
        // Delete forever needs the engine's call.
        deleteBlocked: place === "trash" ? qsTr("Delete forever is not available yet.") : ""
        menuOpen: actions.menu.visible && actions.fromBar
        onClearClicked: inbox.clearChecked()
        onArchiveClicked: root.archive("selection_bar")
        onMoveClicked: actions.runCurrent("move", "selection_bar")
        onStarClicked: root.toggleStar("selection_bar")
        onMarkClicked: root.markUnread("selection_bar")
        onDeleteClicked: root.trash("selection_bar")
        onMenuRequested: actions.showSelection(contentItem)
    }

    // Compose, reply and forward: the sheet, the reply in the reader, the undo toast and
    // the quit warning. It has no pane, so it sits outside the frame's row.
    ComposeFlow {
        id: compose
        onBookingSetupRequested: reply => root.bookingSetupFromReply(reply)
        onAnswering: root.readerUsed()
        onSignatureEditRequested: (account, tone, address, name) => root.signatureWindowRequested(account, tone, address, name)
        // Scheduled mail waits for its time, not for a quit: the quit warning leaves it out.
        outbox: JSON.parse(Composer.outboxJson).filter(m => !m.scheduled)
        canArchive: thread => actions.current?.id === thread && actions.current.inInbox && actions.current.canArchive
        onArchiveRequested: thread => inbox.archive(thread)
        // Undo of Send and archive: the thread is in the Inbox again and opens there.
        onArchiveUndone: thread => {
            MailService.unarchiveThread(thread)
            if (root.mailbox === "inbox" && root.folder === "" && !inbox.searching) root.unarchived = thread
        }
        defaultReplyAll: root.defaultReplyAll
        editorSettings: root.editorSettings
        onEditorSettingsRequested: root.editorSettingsRequested()
        internalDomains: {
            if (!root.markExternal) return []
            // With no domain typed they are the accounts': read again when the accounts change.
            const accounts = root.accounts
            return accounts.length ? JSON.parse(Composer.internalDomains(root.internalDomainsText)) : []
        }
        canReplyAllTo: id => root.stackWith(id).messageOf(id)?.can_reply_all === true
        canReplyListTo: id => root.stackWith(id).messageOf(id)?.can_reply_list === true
        workspaceActive: root.mailContentActive
        menusOpen: !root.mailContentActive || overlay.visible || actions.menusOpen || root.globalMenusOpen || messageStack.senderOpen
        parent: root
        threadId: root.currentThread
        showDraftThread: (account, thread) => root.showDraftThread(account, thread)
        showOpenThread: () => root.showOpenThread()
        message: root.newestSent?.id ?? -1
        threadMessages: root.allMessages.map(m => m.id).concat(messageStack.outgoing.map(o => o.messageId))
        keyTarget: () => messageStack.keyTarget()
        selectionOf: (id, done) => messageStack.selectionIn(id, done)
        senderName: id => (root.stackWith(id).messageOf(id)?.from ?? "").split(" ")[0]
        forwardedOf: id => root.stackWith(id).forwardedOf(id)
        forwardBlocked: id => root.stackWith(id).forwardBlocked(id)
        onReplyLeft: id => messageStack.focusReplyButton(id)
        threadAccount: root.thread ? root.thread.account.address : ""
        offline: MailService.status === "Offline"
        replyEditor: messageStack.replyEditor
        toast: toast
        stage: sendStage
        onViewSentRequested: record => root.viewSent(record)
        // Open Outbox on a send's pill: the Outbox opens as its sidebar entry opens it.
        onOutboxRequested: {
            root.go(root.scope, "outbox", "")
            root.showPage(1)
        }
    }
    // The sends follow the thread on screen: its messages (each reply's copy and mirror), and the
    // reader that reads each reply's preview.
    Binding { target: compose.sends; property: "messages"; value: root.allMessages }
    Binding { target: compose.sends; property: "thread"; value: root.currentThread }
    Binding { target: compose.sends; property: "reader"; value: reader }
    // The thread that Undo of Send and archive brings back: its row opens when it is in the list
    // again (not pendingThread: the row's insert moves the cursor, which clears that).
    property real unarchived: -1
    Connections {
        target: inbox
        enabled: root.unarchived >= 0
        function onRowsInserted() { Qt.callLater(root.openUnarchived) }
    }
    function openUnarchived() {
        const row = inbox.rowOf(unarchived)
        if (row < 0) return
        unarchived = -1
        list.currentIndex = row
        list.listView.positionViewAtIndex(row, ListView.Contain)
    }
    // The list follows your replies on their way: each thread shows as the store will list it once
    // the reply's copy is in (ThreadListModel.setSending), and its row shows the send's status.
    Connections {
        target: compose.sends
        function onListSendingChanged() { inbox.setSending(compose.sends.listSending) }
        function onListPreviewWanted(outbox) { reader.previewOutbox(outbox) }
    }
    Connections {
        target: inbox
        function onSendingConverged(thread, messageId) { compose.sends.listConverged(thread, messageId) }
    }
    Connections {
        target: reader
        function onOutboxPreviewed(outbox, json) { compose.sends.listPreviewed(outbox, json) }
    }
    // While the window is not active, a row's sending spinner stops at the cap of the send light
    // (16 laps of its 1800 ms sheen, as SendEdge) and shows a still glyph; an active window runs it
    // again. At reduced motion the glyph is still from the start.
    readonly property bool sendRowsActive: Window.active
    property bool sendRowsStill: false
    onSendRowsActiveChanged: if (sendRowsActive) sendRowsStill = false
    Timer {
        interval: 16 * 1800
        running: !root.sendRowsActive && !root.sendRowsStill
            && Object.values(compose.sends.rowStatus).some(s => s.status === "sending")
        onTriggered: root.sendRowsStill = true
    }
    readonly property var sendRows: {
        const rows = compose.sends.rowStatus
        if (!sendRowsStill && Theme.motionScale > 0) return rows
        const still = {}
        for (const thread of Object.keys(rows)) still[thread] = Object.assign({}, rows[thread], { live: false })
        return still
    }
    // View on the Sent pill: Sent of the send's account opens and syncs now (a person's refresh),
    // and the send's copy is selected once its row is listed. Until then a skeleton row holds its
    // place at the top of the list, 10 s at most. With one page at a time the list shows, then the copy.
    property var viewing: null
    function viewSent(record) {
        go(record.account, "sent", "")
        if (paged) showPage(1)
        // The copy's row is the one to select, not the newest row.
        pickFirst = false
        // The rows of the last mailbox stay until Sent is read: the copy's thread can be one of
        // them (a reply's thread in the Inbox), so no row counts before Sent's first load.
        viewing = { account: record.account, outbox: record.outbox, listed: false }
        viewSentEnd.restart()
        MailService.retry()
    }
    function viewSentListed() {
        if (!viewing?.listed) return
        // The send's record may be gone: its outcome names the copy.
        const outcome = JSON.parse(Composer.outboxDoneJson).find(o => o.id === viewing.outbox)
        const row = outcome?.copy ? inbox.rowOf(outcome.copy.thread) : -1
        if (row < 0) return
        viewing = null
        viewSentEnd.stop()
        list.currentIndex = row
        choose(currentThread)
        list.listView.positionViewAtIndex(row, ListView.Contain)
        openReader()
    }
    Timer {
        id: viewSentEnd
        interval: 10000
        onTriggered: root.viewing = null
    }
    Connections {
        target: inbox
        enabled: root.viewing !== null
        function onLoaded() {
            root.viewing.listed = true
            root.viewSentListed()
        }
        function onRowsInserted() { Qt.callLater(root.viewSentListed) }
        function onSearchingChanged() { if (inbox.searching) root.viewing = null }
    }
    Connections {
        target: Composer
        enabled: root.viewing !== null
        function onOutboxDoneJsonChanged() { root.viewSentListed() }
    }
    // Another mailbox or account, a search or a row the person opens ends the wait.
    Connections {
        target: root
        enabled: root.viewing !== null
        function onMailboxChanged() { if (root.mailbox !== "sent") root.viewing = null }
        function onScopeChanged() { if (root.scope !== root.viewing.account) root.viewing = null }
    }
    Connections {
        target: list
        enabled: root.viewing !== null
        function onThreadOpened() { root.viewing = null }
    }
    // The box answers its own message: Reply all only when that message has more people.
    Binding {
        target: messageStack.replyEditor
        property: "canReplyAll"
        value: compose.replying ? messageStack.messageOf(compose.replyMessage)?.can_reply_all === true : root.newestCanReplyAll
    }
    Binding {
        target: messageStack.replyEditor
        property: "canReplyList"
        value: compose.replying && messageStack.messageOf(compose.replyMessage)?.can_reply_list === true
    }

    // The mailbox on screen. `scope` is an account id, or -1 for all accounts; `mailbox`
    // a key (inbox, starred, sent, drafts, archive, spam, trash); `folder` a folder name.
    property real scope: -1
    property string mailbox: "inbox"
    property string folder: ""
    // Only a full application window restores navigation. Standalone previews start in Inbox.
    property bool rememberMailbox: false
    property bool mailboxChosen: false
    readonly property bool restoringMailbox: rememberMailbox && !mailboxChosen && typeof windowSettings.lastMailbox?.key === "string"
    onNavChanged: if (rememberMailbox && !mailboxChosen) Qt.callLater(restoreMailbox)

    function restoreMailbox() {
        if (!rememberMailbox || mailboxChosen || !nav.accounts.length) return
        const saved = windowSettings.lastMailbox
        if (!saved || typeof saved.key !== "string") { mailboxChosen = true; return }
        const owner = nav.accounts.find(a => a.id === saved.account && a.address === saved.address)
        if (saved.account >= 0 && !owner) return setMailbox(-1, "inbox", "", false)
        const account = owner ? owner.id : -1
        const available = owner ?? nav.accounts[0]
        if (available.rows.some(r => r.key === saved.key && r.folder === saved.folder))
            setMailbox(account, saved.key, saved.folder, false)
        else
            setMailbox(account, "inbox", "", false)
    }

    // The sidebar and its counts.
    MailSidebarState {
        id: sidebarState
        mailStatus: status
        scope: root.scope
        looking: root.Window.active && root.visible && root.mailContentActive && root.mailbox === "inbox"
            && root.folder === "" && !inbox.searching && (!root.compact || root.page > 0)
    }
    readonly property alias nav: sidebarState.nav
    // The sidebar's Outbox: its rows, but a send that counts down or leaves shows itself, not
    // here. A failed or queued one stays.
    readonly property var sidebarOutbox: Object.assign({}, nav.outbox, { count: Math.max(0, compose.outbox.length - compose.sends.quietCount) })
    // One account only (S8): its mailboxes are the top section, and "Unified Inbox" never shows.
    readonly property bool singleAccount: nav.accounts.length === 1
    // The account the list shows, or null for all accounts.
    readonly property var scopeAccount: nav.accounts.find(a => a.id === scope) ?? null
    property alias openAccounts: sidebarState.openAccounts
    readonly property alias sidebarAccounts: sidebarState.sidebarAccounts
    readonly property alias newTotal: sidebarState.newTotal
    readonly property alias unreadTotal: sidebarState.unreadTotal
    // The Unified Inbox's number in the sidebar and on the rail's Mail button.
    readonly property int sidebarTotal: countUnread ? unreadTotal : newTotal

    readonly property bool draftsView: mailbox === "drafts" && folder === "" && !inbox.searching
    // The Outbox (compose.md C12–C15): its own list and reader. It spans every account, and shows
    // in the sidebar only while it has mail: when it empties, the Unified Inbox opens. Scheduled
    // is the same list for the mail that waits for its time (Send later).
    readonly property int outboxFailed: outboxItems.filter(m => m.state === "failed").length
    readonly property bool scheduledView: mailbox === "scheduled" && folder === "" && !inbox.searching
    readonly property bool outboxView: (mailbox === "outbox" || scheduledView) && folder === "" && !inbox.searching
    readonly property var outboxItems: JSON.parse(Composer.outboxJson || "[]").filter(m => !!m.scheduled === (mailbox === "scheduled"))
    OutboxListModel {
        id: outboxRows
        items: root.outboxItems
        accounts: root.accounts
        signIn: status.syncStates.filter(a => a.state === "signIn").map(a => a.id)
        scheduled: root.scheduledView
        active: root.outboxView
        onCountChanged: Qt.callLater(root.pickOutbox)
    }
    // After setMailbox clears the list's row: the first Outbox row, or the Unified Inbox.
    onOutboxViewChanged: Qt.callLater(pickOutbox)
    function pickOutbox() {
        if (!outboxView) return
        if (outboxRows.count === 0) go(-1, "inbox", "")
        else if (list.currentIndex < 0 || list.currentIndex >= outboxRows.count) list.currentIndex = 0
    }
    readonly property var outboxMessage: outboxView && list.currentIndex >= 0 && list.currentIndex < outboxRows.count
        ? outboxItems.find(m => m.id === outboxRows.get(list.currentIndex).outboxId) ?? null : null
    // The open thread, for a reply that starts from the list page or with the pane closed. The box
    // takes its focus next, so nothing moves first.
    function showOpenThread() {
        if (readerSlot) return
        openReader(false)
        readCursor()
    }
    property real draftReaderThread: -1
    function showDraftThread(account, thread) {
        if (thread <= 0 || !accounts.some(a => a.id === account)) return false
        if (currentThread !== thread) {
            if (!draftsView || (scope >= 0 && scope !== account)) go(account, "drafts", "")
            draftReaderThread = thread
        }
        openReader()
        return true
    }
    DraftListModel {
        id: draftRows
        local: JSON.parse(Composer.draftsJson || "[]")
        readonly property var page: JSON.parse(inbox.draftHeadersJson || "{}")
        server: page.rows ?? []
        hasOlderServerDrafts: page.more ?? false
        owned: JSON.parse(Composer.ownedDraftsJson || "[]")
        accounts: root.accounts
        scope: root.scope
        active: root.draftsView
    }

    // The words of the mailbox on screen: its title, and its empty state (reading.md "Mailboxes").
    readonly property string mailboxTitle: folder !== "" ? folder.split("/").pop()
        : mailbox === "inbox" ? (scope < 0 && !singleAccount ? qsTr("Unified Inbox") : qsTr("Inbox"))
        : ({ outbox: qsTr("Outbox"), scheduled: qsTr("Scheduled"), starred: qsTr("Starred"), sent: qsTr("Sent"), drafts: qsTr("Drafts"), archive: qsTr("Archive"),
             spam: qsTr("Spam"), trash: qsTr("Trash") })[mailbox] ?? ""
    // "Inbox · Work · Hyperbox", "Starred · Hyperbox" (sidebar.md "See where I am").
    readonly property string windowTitle: [inbox.searching ? qsTr("Search") : mailboxTitle]
        .concat(scopeAccount && !singleAccount ? [scopeAccount.name] : []).concat(["Hyperbox"]).join(" · ")

    // Opens a mailbox: the list shows it from its top, with no search; the scope follows.
    function go(account, key, folderName) {
        if (singleAccount && account < 0) account = nav.accounts[0].id
        // The mailbox on screen again: back to its newest mail.
        if (scope === account && mailbox === key && folder === folderName && !query) list.scrollToTop()
        if (compact || scope !== account || mailbox !== key || folder !== folderName || query)
            navigation.leaving()
        setMailbox(account, key, folderName)
        // The sidebar stays beside a full reader page: a mailbox chosen there shows its list.
        if (readerPaged) showPage(1)
    }
    function setMailbox(account, key, folderName, revealAccount = true) {
        pendingThread = -1
        draftReaderThread = -1
        if (singleAccount && account < 0) account = nav.accounts[0].id
        const same = scope === account && mailbox === key && folder === folderName
        if (revealAccount && account >= 0 && openAccounts[account] !== true) setOpen(account, true)
        if (rememberMailbox) {
            const owner = nav.accounts.find(a => a.id === account)
            windowSettings.lastMailbox = { account, address: owner?.address ?? "", key, folder: folderName }
        }
        searchReturn = null
        list.search.text = ""
        list.search.chips = []
        if (same) {
            inbox.setView(account, key, folderName)
            if (!draftsView && restoringMailbox && inbox.threadCount > 0 && list.currentIndex < 0 && addedAccount === "") list.currentIndex = 0
            mailboxChosen = true
            return
        }
        actions.dismiss()
        inbox.clearChecked()
        scope = account
        mailbox = key
        folder = folderName
        localRead = false
        inbox.setView(account, key, folderName)
        list.currentIndex = -1
        chosenThread = -1
        pickFirst = true
        mailboxChosen = true
    }
    // Notifications and history can request a thread before its mailbox rows arrive.
    property real pendingThread: -1
    // `chosen`: the person opened the thread (a click on its notification), not an agent.
    function openInboxNotification(account, thread, chosen) {
        go(account, "inbox", "")
        pendingThread = thread
        if (chosen && thread >= 0) choose(thread)
        if (thread >= 0) openReader()
    }
    function selectPendingThread() {
        if (pendingThread < 0) return false
        const row = inbox.rowOf(pendingThread)
        if (row >= 0) {
            list.currentIndex = row
            list.listView.positionViewAtIndex(row, ListView.Contain)
            pendingThread = -1
            return true
        }
        if (inbox.loadMoreCached()) return true
        pendingThread = -1
        // The thread is not there: the list, not a page with another thread.
        if (readerPaged) showPage(1)
        return false
    }

    // A new mailbox opens its newest thread when its rows arrive, as the first load does.
    property bool pickFirst: false
    // The store's rows of the mailbox on screen are in: a list that is still empty now waits
    // for the server, so its skeleton shows at once, without delay-skeleton.
    property bool localRead: false
    Connections {
        target: inbox
        function onRowsInserted() {
            if (root.pendingThread >= 0) Qt.callLater(root.selectPendingThread)
        }
        function onLoaded() {
            root.localRead = true
            if (root.selectPendingThread()) {
                root.pickFirst = false
                return
            }
            if (!inbox.searching && root.searchReturn && root.query === "") {
                const saved = root.searchReturn
                root.searchReturn = null
                list.currentIndex = inbox.rowOf(saved.thread)
                list.listView.contentY = list.listView.originY + saved.offset
            }
            if (!root.draftsView && !inbox.searching && root.pickFirst && list.currentIndex < 0 && inbox.threadCount > 0) list.currentIndex = 0
            root.pickFirst = false
            Qt.callLater(list.nearEnd)
        }
    }
    // The same mailbox in the scope people are in: G S, G T, G D, G A (rule 4).
    function goHere(key) { go(scope, key, "") }
    // Account n (from 0) in sidebar order: its Inbox, its folders open (G 1 … G 9).
    function goAccount(index) {
        if (index < nav.accounts.length) go(nav.accounts[index].id, "inbox", "")
    }
    function setOpen(account, open) {
        openAccounts = Object.assign({}, openAccounts, { [account]: open })
    }
    // The palette's "Open all groups" and "Close all groups" (sidebar.md S11), while the panel shows
    // the accounts' folder groups.
    function folderGroupItems() {
        if (scope >= 0 || singleAccount) return []
        const accounts = nav.accounts.filter(a => a.rows.some(row => row.folder !== ""))
        if (accounts.length < 2) return []
        const setAll = open => {
            const next = Object.assign({}, openAccounts)
            for (const a of accounts) next[a.id] = open
            openAccounts = next
        }
        return [{ label: qsTr("Open all groups"), icon: "chevron-down", run: () => setAll(true) },
                { label: qsTr("Close all groups"), icon: "chevron-right", run: () => setAll(false) }]
    }

    KeyAction { action: "mail.goInbox"; enabled: root.mailKeys; onActivated: root.go(-1, "inbox", "") }
    KeyAction { action: "mail.goStarred"; enabled: root.mailKeys; onActivated: root.goHere("starred") }
    KeyAction { action: "mail.goSent"; enabled: root.mailKeys; onActivated: root.goHere("sent") }
    KeyAction { action: "mail.goDrafts"; enabled: root.mailKeys; onActivated: root.goHere("drafts") }
    KeyAction { action: "mail.goArchive"; enabled: root.mailKeys; onActivated: root.goHere("archive") }
    Instantiator {
        model: 9
        delegate: KeyAction {
            required property int index
            action: "workspace.account" + (index + 1)
            enabled: root.mailKeys
            onActivated: root.goAccount(index)
        }
    }

    // The width class (the Hyperbox UI README "Layout"): expanded from width-expanded
    // (the sidebar docks), medium from width-medium (the rail, the list and the reader; the
    // sidebar opens over the list), compact below it (one page at a time: the nav stack).
    // The window's width: Main.qml puts the shell beside the rail.
    property real frameWidth: width
    readonly property string widthClass: frameWidth >= Theme.widthExpanded ? "expanded"
        : frameWidth >= Theme.widthMedium ? "medium" : "compact"
    readonly property bool compact: widthClass === "compact"
    // The least height of the pane under the list. A window with no room for it and the list's
    // header, footer and 4 rows shows one page at a time.
    readonly property int belowMinimumHeight: 240
    readonly property bool tooLow: readingPane === "bottom" && height < belowMinimumHeight + 120
        + 4 * (density === "comfortable" ? Theme.rowComfortable : Theme.rowCompact)
    // The list and the reader take turns in one place.
    readonly property bool paged: compact || fullView || tooLow
    readonly property bool fullViewAvailable: !compact && !tooLow
    readonly property bool below: !paged && readingPane === "bottom"
    readonly property bool beside: !paged && readingPane === "right"
    // The list reaches the window's top-right corner, where the app's window buttons sit.
    readonly property bool listAtCorner: paged ? page === 1 : below || !paneOpen
    // The middle of the action row at that corner, from the window's top, where it is not the
    // reader toolbar's (Main lines the window buttons up with it): the list's. -1 elsewhere.
    readonly property real cornerActionsCenter: listAtCorner ? list.y + list.actionsCenter : -1
    readonly property bool docked: widthClass === "expanded"
    // Under rail-width + list-width-min + reader-width-min (1048 px), plus sidebar-width while the
    // sidebar docks open (1288 px), the list and the reader may go to their tight widths, and the
    // reader padding to 24 px. The docked sidebar counts: width-expanded (1212 px) leaves out the
    // rail, and from there to 1288 px the reader ran past the window's edge. Only a list beside
    // the reader counts, also while the pane is closed: the sidebar keeps its width then.
    readonly property bool tight: compact || frameWidth < Theme.railWidth + (docked && sidebarExpanded ? Theme.sidebarWidth : 0) + (beside ? Theme.listWidthMin : 0) + Theme.readerWidthMin
    readonly property real readerMinimumWidth: !beside ? 0 : tight ? Theme.readerWidthTight : Theme.readerWidthMin
    readonly property real windowMinimumWidth: Theme.widthCompact

    // The nav stack while `paged`: 1 the list, 2 the thread, and in a compact window 0 Mailboxes
    // (the sidebar). Else every page shows; the page is kept, so a change of class or layout keeps
    // the place.
    property int page: 1
    onPageChanged: if (page > 0) lastMailPage = page
    readonly property Item pageItem: [navColumn, list, readerArea][page]
    // The reader is on screen: it may mark the thread read.
    readonly property bool readerOnScreen: mailContentActive && readingVisible && readerSlot
    onDockedChanged: if (docked && overlay.visible) overlay.close()
    onCompactChanged: arrange()
    onPagedChanged: arrange()
    // The page after a change of class or layout. The thread page only for a thread the person
    // opened, not for one that Hyperbox opened by itself.
    function arrange() {
        stackMotion.stop()
        if (compact && overlay.opened) {
            page = 0
            navigation.hasPage = true
        } else if (paged && !navigation.hasPage) page = paneOpen && currentThread >= 0 && chosenThread === currentThread && !summaryWanted ? 2 : 1
        // The thread page of a window that was narrow stays on screen in the pane.
        else if (!paged && navigation.hasPage && page === 2) paneOpen = true
        else if (!compact && page === 0) page = lastMailPage
        if (compact) overlay.close()
        Qt.callLater(keepFocus)
    }
    // A change of class can hide the item with the focus: the page's own item takes it.
    function keepFocus() {
        const f = Window.activeFocusItem
        if (mailContentActive && visible && (!f || f === Window.contentItem || !f.visible)) focusPage()
    }
    // F6 and Shift F6 (sidebar.md "Keys"): the focus moves sidebar → list → reader and round.
    function focusRegion(step) {
        const nav = docked && sidebarExpanded ? sidebar : appRail
        const regions = (nav ? [nav] : []).concat(list.visible ? [list] : []).concat(pane.visible && currentThread >= 0 ? [pane] : [])
        const here = regions.findIndex(r => inside(Window.activeFocusItem, r))
        const next = regions[(here + step + regions.length) % regions.length]
        if (next === list) list.listView.forceActiveFocus(Qt.TabFocusReason)
        else if (next === pane) pane.flickable.forceActiveFocus(Qt.TabFocusReason)
        else next.focusCurrent(Qt.TabFocusReason)
    }
    KeyAction { action: "app.focusNext"; enabled: root.mailKeys && !root.compact && !toast.takesF6; onActivated: root.focusRegion(1) }
    KeyAction { action: "app.focusPrevious"; enabled: root.mailKeys && !root.compact; onActivated: root.focusRegion(-1) }
    function focusPage(reason = Qt.TabFocusReason) {
        if (page === 0 && compact) sidebar.focusDestination(reason)
        else if (readerPaged) pane.flickable.forceActiveFocus(reason)
        else list.listView.forceActiveFocus(reason)
    }
    // Push or pop to `to` (while `paged`). The new page shows at once under the motion layer, so input
    // never waits for the animation.
    function showPage(to, reason = Qt.TabFocusReason) {
        if (paged) navigation.hasPage = true
        if (to === page) return
        paneMotion.finish()
        const leaving = pageItem
        const pushing = to > page
        page = to
        if (!paged) return
        if (Theme.motionScale > 0 && !stackMotion.dragging) stackMotion.run(leaving, pageItem, pushing)
        focusPage(reason)
    }
    // Shows the reader: its page, or the pane.
    // `then`: what the open pane shows; a list that scrolls to it does so in the motion.
    function openReader(moving = true, then = () => {}) {
        paneMotion.settle()
        if (!paged && !paneOpen) return paneMotion.run(() => { paneOpen = true; then() }, moving)
        if (paged) showPage(2)
        then()
    }
    function closePane() {
        paneMotion.run(() => {
            // A thread opened from a selection closes with it: the selection stays.
            openedThread = -1
            navigation.hasPage = false
            page = 1
            paneOpen = false
            Qt.callLater(keepFocus)
        })
    }
    // The thread at the cursor is the person's choice: it shows, also from a selection.
    function readCursor() {
        if (draftsView || currentThread < 0) return
        if (selecting && paged) openedThread = currentThread
        choose(currentThread)
    }
    // The pane's first button: Close pane, or Back to list.
    function leaveReader() { paneMotion.settle(); paged ? navigation.back() : closePane() }
    // F8. One page at a time: from the thread to the list, and back to the thread.
    function togglePane() {
        paneMotion.settle()
        if (!paged) {
            if (paneOpen) closePane()
            else openReader(true, readCursor)
        } else if (page === 2) navigation.back()
        else if (page === 1 && (currentThread >= 0 || outboxMessage !== null)) {
            navigation.leaving(currentThread)
            openReader(true, readCursor)
        }
    }
    // The pane's Full view button, Shift F8. A thread in the pane takes the list's place, and goes
    // back to the pane; from the list page the pane comes back as it was.
    function toggleFullView() {
        paneMotion.settle()
        if (!fullViewAvailable) return
        if (fullView) {
            const threadShows = page === 2
            paneMotion.run(() => {
                if (threadShows) paneOpen = true
                navigation.hasPage = false
                fullView = false
            })
            return
        }
        const threadShows = paneOpen && !showSummary && !addedWanted && (currentThread >= 0 || outboxMessage !== null)
        paneMotion.run(() => {
            navigation.hasPage = true
            page = threadShows ? 2 : 1
            fullView = true
        })
        if (threadShows) readCursor()
    }
    // A layout chosen in Settings or the palette, also the one in use: its pane shows, open.
    function chooseLayout(value) {
        paneMotion.finish()
        if (!compact) navigation.hasPage = false
        fullView = false
        paneOpen = true
        readingPaneRequested(value)
    }
    // The palette's commands for the pane. A compact window has none.
    function paneItems() {
        if (compact) return []
        const items = [readerSlot
            ? {id: "togglePane", label: paged ? qsTr("Back to list") : qsTr("Close pane"), icon: paged ? "chevron-left" : "x", kbd: Keymap.hint("mail.togglePane"), run: () => togglePane()}
            : {id: "togglePane", label: paged ? qsTr("Open thread") : qsTr("Open pane"), icon: "sidebar", kbd: Keymap.hint("mail.togglePane"), run: () => togglePane()}]
        if (fullViewAvailable) items.push({id: "toggleFullView", label: fullView ? qsTr("Exit full view") : qsTr("Full view"), icon: fullView ? "minimize" : "maximize",
                                           kbd: Keymap.hint("mail.toggleFullView"), run: () => toggleFullView()})
        items.push(readingPane === "right"
            ? {id: "layoutBottom", label: qsTr("Show the thread below the list"), icon: "sidebar", run: () => chooseLayout("bottom")}
            : {id: "layoutRight", label: qsTr("Show the thread beside the list"), icon: "sidebar", run: () => chooseLayout("right")})
        return items
    }
    // They also work in the reply box and in the search field: neither key types.
    readonly property bool paneKeys: visible && mailContentActive && !overlay.visible && !actions.menusOpen && !globalMenusOpen
        && !compose.sheet.visible && !messageStack.senderOpen
    KeyAction { action: "mail.togglePane"; enabled: root.paneKeys; onActivated: root.togglePane() }
    KeyAction { action: "mail.toggleFullView"; enabled: root.paneKeys && root.fullViewAvailable; onActivated: root.toggleFullView() }
    PaneMotion {
        id: paneMotion
        parent: root
        // Over the pages' place, as stackMotion.
        anchors { fill: parent; leftMargin: navColumn.width; topMargin: root.islandGap; bottomMargin: root.islandGap; rightMargin: root.islandGap }
        z: 3
        color: root.color
        list: root.listPane
        reader: root.readerSlot ? root.readerArea : null
        vertical: root.readingPane === "bottom"
        able: root.visible && root.mailContentActive && !root.compact
        islands: root.islands
        gap: root.islandGap
        onPhaseChanged: phase === "layout" ? actionBar.hold() : phase !== "stills" ? actionBar.glide() : undefined
    }
    MailNavigation {
        id: navigation
        shell: root
    }
    // NavRouter's surface: the side buttons and Alt+Left/Right.
    readonly property bool canNavigateBack: navigation.available && navigation.canBack && (!paged || !selecting || page === 2)
    readonly property bool canNavigateForward: navigation.available && navigation.canForward
    function navigateBack() { if (navigation.available) navigation.back() }
    function navigateForward() { if (navigation.available) navigation.forward() }

    // Two fingers sideways that the content does not scroll with (MailSwipe).
    Gestures.swipe: Qt.Horizontal
    Gestures.enabled: navigation.available
    Gestures.onSwipeBegan: (dx, dy) => mailSwipe.begin(dx)
    Gestures.onSwipeMoved: (dx, dy) => mailSwipe.move(dx)
    Gestures.onSwipeEnded: (vx, vy) => mailSwipe.end(vx)
    MailSwipe {
        id: mailSwipe
        parent: root
        anchors.fill: parent
        z: 4
        shell: root
        navigation: navigation
        stack: stackMotion
    }
    function mailLocation(thread = pendingThread >= 0 ? pendingThread : currentThread) {
        const destination = paged || navigation.hasPage ? page : paneOpen && thread >= 0 && !showSummary ? 2 : 1
        return { account: scope, key: mailbox, folder, thread, page: destination,
                 text: list.search.text, chips: list.search.chips.slice() }
    }
    function restoreReader(id) {
        if (id < 0) return false
        if (draftsView) return draftReaderThread === id
        const row = inbox.rowOf(id)
        if (row < 0) return false
        list.currentIndex = row
        list.listView.positionViewAtIndex(row, ListView.Contain)
        if (selecting) openedThread = id
        return true
    }
    function restoreLocation(target) {
        const same = scope === target.account && mailbox === target.key && folder === target.folder
            && list.search.text === target.text && JSON.stringify(list.search.chips) === JSON.stringify(target.chips)
        pendingThread = -1
        if (same && ((paged && target.page !== 2) || restoreReader(target.thread))) {
            showPage(target.page)
            return
        }
        setMailbox(target.account, target.key, target.folder)
        list.search.text = target.text
        list.search.chips = target.chips
        applySearch()
        if (draftsView) draftReaderThread = target.thread
        else pendingThread = target.thread
        showPage(target.page)
    }
    function openPage(index, previousIndex) {
        const thread = inbox.threadId(index)
        if (thread < 0) return
        const previous = pendingThread >= 0 ? pendingThread : inbox.threadId(previousIndex)
        pendingThread = -1
        if (paged || previous !== thread) navigation.leaving(previous)
        openReader()
    }
    // The thread on the reader page left the list (archive, delete, move): back to the list,
    // where the cursor is on the next thread.
    property real pagedThread: -1
    function followThread() {
        if (readerPaged && pendingThread < 0 && pagedThread >= 0 && pagedThread !== currentThread
                && (currentThread < 0 || (!draftsView && inbox.rowOf(pagedThread) < 0)))
            showPage(1)
        pagedThread = currentThread
    }
    Shortcut {
        sequence: "Escape"
        enabled: navigation.available && navigation.backToParent && (!root.selecting || root.page === 2)
        onActivated: navigation.back()
    }

    // Push and pop (the Hyperbox UI README "Layout"): stills of the two pages move over the
    // canvas while the real pages already sit in place under them. Push: the new page comes in
    // from push-offset at full opacity, over the old one that moves left and fades. Pop: the top
    // page moves right and fades; the page under it comes back from -push-offset and fades in.
    // Reduced motion displays the destination directly.
    // A swipe back drives the same stills (MailSwipe): the page under it is in place at once, the
    // top page's still follows the fingers over a fading scrim, and a release settles from where it
    // is (Animators). A swipe that springs back puts the top page in place again under the stills.
    Rectangle {
        id: stackMotion
        parent: root
        // Over the pages' place: beside the docked sidebar, and in islands on the pages' island.
        anchors { fill: parent; leftMargin: root.compact ? 0 : navColumn.width; topMargin: root.islandGap; bottomMargin: root.islandGap; rightMargin: root.islandGap }
        z: 3
        visible: motion.running || dragging || settleDrag.running
        color: root.color
        clip: !root.compact
        readonly property color ground: root.islands ? Theme.island : Theme.canvas
        readonly property real corner: root.islands ? Theme.radiusMd : 0
        property bool pushing: true
        readonly property real offset: Theme.motionScale > 0 ? Theme.pushOffset : 0
        // A swipe moves the stills; showPage runs no motion meanwhile.
        property bool dragging: false
        readonly property bool settling: settleDrag.running
        property real dragX: 0
        property bool dragCommit: false
        property bool halting: false
        property real dragStart: 0
        // The swipe begins: back at once under the stills. Returns the top still's x on the screen
        // (a settle that a new swipe catches goes on from there).
        function beginDrag() {
            if (settleDrag.running) {
                const x = Motion.value(dragTop.from, dragTop.to, Theme.easing.enter, dragStart, dragTop.duration)
                halt()
                dragging = true
                return x
            }
            if (Theme.motionScale === 0) return 0
            paneMotion.finish()
            motion.stop()
            dragging = true
            pushing = false
            oldMove.x = 0
            newMove.x = 0
            oldPage.opacity = 1
            newPage.opacity = 1
            oldShot.sourceItem = root.pageItem
            oldShot.scheduleUpdate()
            navigation.back()
            newShot.sourceItem = root.pageItem
            return 0
        }
        function drag(x) {
            dragX = x
            if (!dragging) return
            const top = x < 0 ? GestureMotion.rubberBand(x, width) : Math.min(x, width)
            oldPage.x = top
            const progress = Math.max(0, top / width)
            newPage.x = -Theme.pushOffset * (1 - progress)
            dragScrim.opacity = GestureMotion.dim(progress)
        }
        function endDrag(velocity) {
            if (!dragging) {
                // Reduced motion: nothing moved; a committed swipe goes back with no motion.
                if (GestureMotion.commits(Math.max(0, Math.min(1, dragX / width)), velocity)) navigation.back()
                return
            }
            const progress = Math.max(0, Math.min(1, oldPage.x / width))
            dragCommit = GestureMotion.commits(progress, velocity)
            const to = dragCommit ? width : 0
            const duration = GestureMotion.settleDuration(to - oldPage.x, velocity)
            if (duration <= 0) {
                finishDrag()
                return
            }
            dragTop.from = oldPage.x
            dragTop.to = to
            dragUnder.from = newPage.x
            dragUnder.to = dragCommit ? 0 : -Theme.pushOffset
            dragDim.from = dragScrim.opacity
            dragDim.to = dragCommit ? 0 : GestureMotion.dim(0)
            for (const a of [dragTop, dragUnder, dragDim]) a.duration = duration
            dragStart = Date.now()
            settleDrag.start()
        }
        function finishDrag() {
            // Sprung back: the page the swipe began on goes in place again under the stills.
            if (!dragCommit) navigation.forward()
            dragging = false
            dragCommit = false
            oldPage.x = 0
            newPage.x = 0
            oldShot.sourceItem = null
            newShot.sourceItem = null
        }
        // Stops a settle where it is. A stopped animation also says it finished: that is no end.
        function halt() {
            halting = true
            settleDrag.stop()
            halting = false
        }
        function run(from, to, push) {
            motion.stop()
            pushing = push
            oldShot.sourceItem = from
            oldShot.scheduleUpdate()
            newShot.sourceItem = to
            motion.start()
        }
        function stop() {
            motion.stop()
            if (dragging || settleDrag.running) {
                halt()
                dragCommit = true
                finishDrag()
            }
        }
        // Each still is opaque: a page without its own background (the reader) sits on the
        // canvas, so the page under it never shows through.
        // Sized, not anchored: a swipe moves the stills with x.
        Rectangle {
            id: oldPage
            width: stackMotion.width
            height: stackMotion.height
            z: stackMotion.pushing ? 0 : 2
            color: stackMotion.ground
            radius: stackMotion.corner
            transform: Translate { id: oldMove }
            ShaderEffectSource {
                id: oldShot
                anchors.fill: parent
                live: false
            }
        }
        Rectangle {
            id: dragScrim
            anchors.fill: parent
            z: 1
            visible: stackMotion.dragging || settleDrag.running
            color: Theme.scrim
        }
        Rectangle {
            id: newPage
            width: stackMotion.width
            height: stackMotion.height
            color: stackMotion.ground
            radius: stackMotion.corner
            transform: Translate { id: newMove }
            ShaderEffectSource {
                id: newShot
                anchors.fill: parent
            }
        }
        ParallelAnimation {
            id: settleDrag
            onFinished: if (!stackMotion.halting) stackMotion.finishDrag()
            XAnimator { id: dragTop; target: oldPage; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
            XAnimator { id: dragUnder; target: newPage; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
            OpacityAnimator { id: dragDim; target: dragScrim; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
        }
        ParallelAnimation {
            id: motion
            onStopped: {
                oldShot.sourceItem = null
                newShot.sourceItem = null
            }
            NumberAnimation {
                target: newMove; property: "x"
                from: stackMotion.pushing ? stackMotion.offset : -stackMotion.offset; to: 0
                duration: Theme.fade(stackMotion.pushing ? Theme.duration.push : Theme.duration.pop)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
            NumberAnimation {
                target: newPage; property: "opacity"
                from: stackMotion.pushing && stackMotion.offset > 0 ? 1 : 0; to: 1
                duration: Theme.fade(stackMotion.pushing ? Theme.duration.push : Theme.duration.pop)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
            NumberAnimation {
                target: oldMove; property: "x"
                from: 0; to: stackMotion.pushing ? -stackMotion.offset : stackMotion.offset
                duration: Theme.fade(Theme.duration.exit)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit
            }
            NumberAnimation {
                target: oldPage; property: "opacity"
                from: 1; to: 0
                duration: Theme.fade(Theme.duration.exit)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit
            }
        }
    }

    // L: expand or collapse the sidebar; kept between runs. In a medium window the rail stays and
    // L opens the sidebar over the list (S10); in a compact one it goes to Mailboxes.
    property bool sidebarExpanded: true
    KeyAction {
        action: "workspace.toggleSidebar"
        enabled: root.mailKeys
        onActivated: root.toggleSidebar()
    }
    function toggleSidebar(reason = Qt.TabFocusReason) {
        if (compact) {
            showPage(page === 0 ? lastMailPage : 0, reason)
        } else if (docked) {
            sidebarExpanded = !sidebarExpanded
            appRail?.focusToggle(reason)
        }
        else if (overlay.requested) overlay.close()
        else {
            if (!overlay.visible) overlay.opener = Window.window?.activeFocusItem
            overlay.focusReason = reason
            overlay.restoreOpener = true
            overlay.open()
        }
    }
    // The docked sidebar's width that people chose (its handle), kept between runs. It shows wider
    // than sidebar-width only while the list and the reader keep their least widths beside it.
    property real sidebarWidth: Theme.sidebarWidth
    // Within its limits, so a stored value from an older version can never break the layout.
    readonly property real sidebarChosenWidth: Math.max(Theme.sidebarWidthMin, Math.min(Theme.sidebarWidthMax, sidebarWidth))
    // A tight window narrows the reader so the layout fits, not to give the sidebar more room.
    readonly property real sidebarShownWidth: Math.min(sidebarChosenWidth, Math.max(Theme.sidebarWidth,
        width - (beside ? Theme.listWidthMin : 0) - Theme.readerWidthMin))
    // The sidebar's width and its open accounts (S1: the account used last stays open).
    Settings {
        id: windowSettings
        location: AppInfo.settingsFile
        category: "window"
        property var lastMailbox: ({})
        property alias sidebarExpanded: root.sidebarExpanded
        property alias sidebarWidth: root.sidebarWidth
        property alias paneOpen: root.paneOpen
        property alias fullView: root.fullView
        property string openAccounts: "{}"
        Component.onCompleted: {
            try { root.openAccounts = JSON.parse(openAccounts) } catch (e) {}
            root.openAccountsChanged.connect(() => openAccounts = JSON.stringify(root.openAccounts))
        }
    }

    // The account choice in the rail: -1 for all accounts, else the account's index.
    readonly property int scopeIndex: singleAccount ? -1 : nav.accounts.findIndex(a => a.id === scope)
    // A choice in the rail: all accounts opens the Unified Inbox, an account its Inbox.
    function chooseAccount(index) {
        if (overlay.visible) overlay.finishChoice()
        if (index < 0) go(-1, "inbox", "")
        else goAccount(index)
    }

    WorkspaceDockMotion {
        id: dockMotion
        width: root.sidebarShownWidth
        expanded: root.docked && root.sidebarExpanded
        animate: root.docked && root.workspaceActive && root.visible
    }
    Item {
        id: navColumn
        readonly property real navWidth: dockMotion.visualWidth
        // Compact: the Mailboxes page, full width (artboard NarrowRoot).
        visible: !root.compact || root.page === 0
        Layout.row: 0
        Layout.column: 0
        // An empty second row would take a part of the height.
        Layout.rowSpan: root.below && root.readerSlot ? 2 : 1
        Layout.fillHeight: true
        Layout.fillWidth: root.compact
        Layout.preferredWidth: root.compact ? -1 : navWidth
        Layout.minimumWidth: root.compact ? 0 : navWidth
        Layout.maximumWidth: root.compact ? Number.POSITIVE_INFINITY : navWidth
        z: 2
        Item {
            id: navVisual
            anchors { top: parent.top; bottom: parent.bottom; left: parent.left }
            width: root.compact ? parent.width : dockMotion.visualWidth
            clip: true
            visible: !overlay.visible

            Rectangle {
                anchors.fill: parent
                color: Theme.navGround
            }

            // The panel slides out from under the rail with its content (S3).
            Sidebar {
                id: sidebar
                contextEnabled: root.mailContentActive
                anchors { top: parent.top; bottom: parent.bottom; left: parent.left }
                width: fill ? parent.width : dockMotion.width
                fill: root.compact
                transform: Translate { x: root.compact ? 0 : dockMotion.panelShift }
                enabled: root.workspaceActive && (root.compact || (root.docked && root.sidebarExpanded)) && !overlay.visible
                visible: root.compact || dockMotion.visualWidth > 0
                accounts: root.sidebarAccounts
                selectedAccount: root.scope
                selectedKey: root.mailbox
                selectedFolder: root.folder
                unified: root.sidebarTotal
                countUnread: root.countUnread
                outbox: root.sidebarOutbox
                // The header gives up its space as the account name flies to the list.
                headerReveal: root.docked && root.scopeFlightNeeded ? dockMotion.progress : 1
                titleHidden: scopeFlight.visible
                onComposeClicked: root.compose.newMessage("sidebar")
                onMailboxActivated: (account, key, folderName) => {
                    root.go(account, key, folderName)
                    root.showPage(1)
                }
                onAccountToggled: (index, open) => root.setOpen(root.nav.accounts[index].id, open)
            }
        }
        // The docked panel's handle, on its right border as the list's is on its own (in islands,
        // the island's edge, before the gap).
        PaneResizer {
            objectName: "sidebarResizer"
            anchors.rightMargin: sidebar.islandGap - 5
            visible: root.docked && root.sidebarExpanded && !dockMotion.moving && !overlay.visible
            value: root.sidebarChosenWidth
            shownValue: navColumn.width
            from: Theme.sidebarWidthMin
            to: Theme.sidebarWidthMax
            defaultValue: Theme.sidebarWidth
            label: qsTr("Resize sidebar")
            widthText: qsTr("Sidebar width %1 pixels")
            onMoved: v => root.sidebarWidth = v
        }
    }

    // One account's name lives in the docked panel's header while the panel shows, and in the list's
    // eyebrow while it does not. As the panel opens or closes, the name flies between the two (like
    // an iOS large title): each frame it sits between the two live places, eased by the dock's own
    // progress, and grows or shrinks from the panel title's style to the eyebrow's, the two styles
    // crossfading as they scale. Both islands make room or give it back under it.
    readonly property bool scopeFlightNeeded: list.scopeName !== ""
    Item {
        id: scopeFlight
        // Above the panes, not one of them (the frame's children are its panes).
        parent: root
        anchors.fill: parent
        z: 4
        visible: root.docked && root.scopeFlightNeeded && dockMotion.moving && Theme.motionScale > 0
        // 0 in the panel's header, 1 in the list's eyebrow.
        readonly property real t: 1 - dockMotion.progress
        // A place in the shell, summed from the item's own x and y and every parent's: reading
        // each one makes the binding follow the layout, so it is current in the frame the layout
        // moves them, never one frame behind. Transforms are left out on purpose: the panes do not
        // translate with the live dock, and the panel's slide under the rail is not where its title
        // reads, so the name leaves from (and lands on) the title's place in the panel.
        function place(item, t) {
            let x = 0, y = 0
            for (let at = item; at && at !== root; at = at.parent) {
                x += at.x
                y += at.y
            }
            return Qt.point(x, y)
        }
        function mix(from, to) { return from + (to - from) * t }
        readonly property real scale: Theme.text.labelSm.font.pixelSize / Theme.text.subtitle.font.pixelSize
        // The two styles trade places in the middle of the flight, not along all of it, so the
        // label never reads as two.
        readonly property real swap: Math.min(1, Math.max(0, (t - 0.35) / 0.3))

        AccountMark {
            readonly property point from: scopeFlight.place(sidebar.titleMark, scopeFlight.t)
            readonly property point to: scopeFlight.place(list.scopeMark, scopeFlight.t)
            x: scopeFlight.mix(from.x, to.x)
            y: scopeFlight.mix(from.y, to.y)
            tone: Math.max(1, list.scopeTone)
        }
        Item {
            readonly property point from: scopeFlight.place(sidebar.titleLabel, scopeFlight.t)
            readonly property point to: scopeFlight.place(list.scopeLabel, scopeFlight.t)
            x: scopeFlight.mix(from.x, to.x)
            y: scopeFlight.mix(from.y, to.y)
            Label {
                style: Theme.text.subtitle
                text: list.scopeName
                opacity: 1 - scopeFlight.swap
                transformOrigin: Item.TopLeft
                scale: scopeFlight.mix(1, scopeFlight.scale)
            }
            Label {
                style: Theme.text.labelSm
                color: Theme.fgMuted
                text: list.scopeName
                opacity: scopeFlight.swap
                transformOrigin: Item.TopLeft
                scale: scopeFlight.mix(1 / scopeFlight.scale, 1)
            }
        }
    }

    // S10, medium windows: the panel floats over the list, beside the rail, with no scrim (S4). A
    // choice closes it; Esc or a click outside closes it too.
    T.Popup {
        id: overlay
        parent: root
        property Item opener
        property bool restoreOpener: true
        property int focusReason: Qt.TabFocusReason
        property bool requested: false
        property real slide: 0
        readonly property real progress: Theme.motionScale ? slide : requested ? 1 : 0
        onAboutToShow: requested = true
        onAboutToHide: requested = false
        // 12 px from the rail edge and a fade (S4).
        x: (progress - 1) * 12
        opacity: progress
        width: Theme.sidebarWidth
        height: root.height
        modal: true
        padding: 0
        closePolicy: T.Popup.CloseOnEscape | T.Popup.CloseOnPressOutside
        focus: true
        // A click outside closes the panel and goes no further; nothing dims.
        T.Overlay.modal: Item {}
        enter: Transition {
            NumberAnimation {
                target: overlay; property: "slide"; to: 1
                duration: Theme.duration.base * (1 - overlay.slide) * Theme.motionScale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
        }
        exit: Transition {
            NumberAnimation {
                target: overlay; property: "slide"; to: 0
                duration: Theme.duration.exit * overlay.slide * Theme.motionScale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit
            }
        }
        onOpened: {
            // MediumOverlay: the focus goes to the selected item.
            sidebarOver.item?.focusCurrent(focusReason)
        }
        onClosed: {
            if (root.mailContentActive && root.visible && restoreOpener) {
                if (opener?.visible && opener.enabled) opener.forceActiveFocus(focusReason)
                else root.focusPage(focusReason)
            }
            opener = null
        }
        function finishChoice() {
            restoreOpener = false
            close()
        }
        background: Item {
            Surface {
                anchors { fill: parent; topMargin: Theme.islands ? 6 : 0; bottomMargin: Theme.islands ? 6 : 0; rightMargin: Theme.islands ? 6 : 0 }
                level: Theme.shadow.popover
                radius: Theme.islands ? Theme.radiusMd : 0
                color: Theme.islands ? Theme.island : Theme.navGround
            }
        }
        // The drawer's sidebar exists only while the drawer shows: a wide window never opens it.
        contentItem: Loader {
            id: sidebarOver
            active: overlay.visible
            readonly property bool folderMenuOpen: item?.folderMenuOpen ?? false
            sourceComponent: Sidebar {
                // Qt gives the active modal popup its own shortcut context, including during exit.
                KeyAction {
                    action: "workspace.toggleSidebar"
                    enabled: root.mailContentActive && overlay.visible && !root.globalMenusOpen
                    onActivated: root.toggleSidebar()
                }
                contextEnabled: root.mailContentActive
                accounts: root.sidebarAccounts
                selectedAccount: root.scope
                selectedKey: root.mailbox
                selectedFolder: root.folder
                unified: root.sidebarTotal
                countUnread: root.countUnread
                outbox: root.sidebarOutbox
                onComposeClicked: { overlay.finishChoice(); root.compose.newMessage("sidebar") }
                onMailboxActivated: (account, key, folderName) => { overlay.finishChoice(); root.go(account, key, folderName) }
                onAccountToggled: (index, open) => root.setOpen(root.nav.accounts[index].id, open)
            }
        }
    }

    // The window's command palette (CommandCenter), which shows `commandSources` with the actions
    // of the whole app.
    property Item commandCenter: null
    readonly property bool paletteOpen: commandCenter?.opened ?? false
    readonly property var commandSources: commands.sources
    readonly property bool paletteKeys: commands.paletteKeys
    readonly property bool globalMenusOpen: moreMenu.visible || sidebar.folderMenuOpen || sidebarOver.folderMenuOpen || paletteOpen || commands.opened
    function openGlobalMore(button, workspacePage) {
        moreMenu.workspacePage = workspacePage
        moreMenu.opener = button
        moreMenu.restoreOpener = true
        moreMenu.popup(button, button.width + Theme.space2, Math.min(0, button.Window.window.height - button.mapToItem(null, 0, 0).y - moreMenu.implicitHeight - Theme.space2))
        if (button.visualFocus) moreMenu.makeCurrent(0)
    }
    function openCommandPalette(via) { commandCenter?.open(via) }
    function openShortcutSheet(via) { commands.openShortcuts(via) }

    MailCommands {
        id: commands
        parent: root
        shell: root
    }
    Menu {
        id: moreMenu
        objectName: "sidebarMoreMenu"
        property Item workspacePage
        property Item opener
        property bool restoreOpener: true
        onClosed: if (restoreOpener && opener?.visible && opener.enabled) opener.forceActiveFocus()
        MenuItem { text: qsTr("Command palette"); icon.name: "command"; kbd: Keymap.hint("app.commandPalette"); onTriggered: { moreMenu.restoreOpener = false; Qt.callLater(() => root.openCommandPalette("sidebar")) } }
        MenuItem { text: qsTr("Keyboard shortcuts"); icon.name: "keyboard"; kbd: Keymap.hint("workspace.shortcuts"); onTriggered: { moreMenu.restoreOpener = false; Qt.callLater(() => moreMenu.workspacePage ? moreMenu.workspacePage.openShortcuts("sidebar") : root.openShortcutSheet("sidebar")) } }
        MenuSeparator {}
        // updates.md: "Update now" (U15) or "Restart to update" (U5, U11, P4) above Quit.
        MenuItem {
            objectName: "moreUpdateItem"
            readonly property string updateAction: root.updates?.menuAction ?? ""
            visible: updateAction !== ""
            height: visible ? implicitHeight : 0
            text: updateAction === "update" ? qsTr("Update now") : qsTr("Restart to update")
            icon.name: "download"
            meta: root.updates?.newVersion ?? ""
            onTriggered: {
                moreMenu.restoreOpener = false
                if (updateAction === "update") root.updates.aboutRequested("updateNow")
                else root.updates.restart()
            }
        }
        MenuItem { text: qsTr("Quit"); kbd: Keymap.hint("app.quit"); onTriggered: if (compose.mayQuit()) compose.quit() }
    }

    // The list width and height people chose, kept between runs (settings.conf in the profile's
    // home folder).
    Settings {
        location: AppInfo.settingsFile
        category: "window"
        property alias listWidth: list.paneWidth
        property alias listHeight: list.paneHeight
    }

    // Focus: Esc that the search field does not use (no query) and a click on an empty area move
    // the keyboard focus to the list, out of the field.
    // With threads checked, Esc first closes an opened thread (back to the summary), then
    // clears the checks; menus and the palette close themselves first.
    Keys.onEscapePressed: event => {
        if (!mailContentActive) { event.accepted = false; return }
        if (compact && page === 0) { showPage(lastMailPage); return }
        if (selecting && !summaryWanted) {
            openedThread = -1
            if (readerPaged) showPage(1)
        }
        else inbox.clearChecked()
        list.listView.forceActiveFocus()
    }
    TapHandler {
        enabled: root.mailContentActive
        onTapped: if (list.search.input.activeFocus) list.listView.forceActiveFocus()
    }
    Binding {
        target: list.search
        property: "clearable"
        value: true
    }

    // Search (artboards Search and SearchEmpty): operators become chips, the rest is free text.
    readonly property string query: (list.search.chips.join(" ") + " " + list.search.text).trim()
    readonly property alias searchAssistant: searchAssistant
    SearchAssistant {
        id: searchAssistant
        field: list.search
        threads: inbox
        accounts: root.sidebarAccounts
    }
    MailSearch {
        id: mailSearch
        searchOnServer: root.searchOnServer
        threads: inbox
        pane: list
        query: root.query
        currentThread: root.currentThread
    }
    property alias searchReturn: mailSearch.searchReturn
    function applySearch() { mailSearch.applySearch() }
    onQueryChanged: {
        pendingThread = -1
        if (paged) navigation.next = []
    }
    readonly property alias searchState: mailSearch.searchState
    // What the search covered on this computer: some bodies may not be here yet (old-mail.md
    // S2); offline, the server cannot cover them (S4).
    readonly property string searchedHere: inbox.missingBodies > 0
        ? qsTr("Searched this computer. Some message text is not downloaded yet.") : qsTr("Searched this computer")
    readonly property bool searchOffline: inbox.missingBodies > 0 && mailSearch.finishedSearch.length === 0
        && (mailSearch.failedSearch.some(a => a.state === "offline") || problem?.state === "offline")
    readonly property string searchProgress: qsTr("Searching %1…").arg(mailSearch.searchNames(mailSearch.pendingSearch))
    // A query error shows only in the search popover, while the field has focus (SearchAssistant).
    readonly property string searchStatus: {
        if (inbox.folderError) return inbox.folderError
        if (searchState.prepareError) return qsTr("Could not read search results from this computer.")
        if (searchState.busy) return searchProgress
        const found = mailSearch.finishedSearch.length
        const searched = found ? qsTr("Searched this computer and %1").arg(mailSearch.searchNames(mailSearch.finishedSearch)) : root.searchedHere
        if (!mailSearch.failedSearch.length) return searchState.capped ? searched + " · " + qsTr("First 200 server matches per account") : searched
        const issue = mailSearch.failedSearch[0]
        const details = issue.state === "auth" ? qsTr("Sign in to %1 to search its mail.").arg(issue.name)
            : issue.state === "wait" ? qsTr("%1 asked Hyperbox to wait until %2.").arg(issue.name).arg(new Date(issue.retryAt).toLocaleTimeString(Format.locale, Locale.ShortFormat))
            : issue.state === "unsupported" ? (issue.reason || qsTr("%1 does not support this search.").arg(issue.name))
            : issue.state === "offline" ? qsTr("%1 is offline.").arg(issue.name)
            : qsTr("Could not search %1.").arg(issue.name)
        return searched + " · " + details
    }
    ListPane {
        id: list
        refreshAvailable: root.accounts.length > 0
        // Only a refresh the person asked for turns the button. Syncs that start by themselves
        // (an account opened, the poll, push) show in the footer only, or the button turned
        // nearly all the time and looked slow.
        refreshing: status.refreshing
        onRefreshClicked: {
            status.askRefresh()
            root.scope < 0 ? MailService.retry() : MailService.retryAccount(root.scope)
        }
        enabled: root.mailContentActive
        markAccounts: !listOptions.oneAccount && listOptions.group !== "account"
        accountMarks: {
            const marks = {}
            for (const a of root.accounts) marks[a.id] = { iconPath: a.iconPath ?? "", letter: a.letter ?? "", avatar: a.avatar ?? "" }
            return marks
        }
        island: root.islands
        Layout.topMargin: root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        // Compact: the list page, full width, with the way back to Mailboxes (artboard Narrow).
        // Medium under 1024 px: it may go to list-width-tight. Full view and a closed pane: all
        // the width beside the sidebar (artboards LayoutFull, LayoutPane).
        visible: !root.paged || root.page === 1
        Layout.row: 0
        Layout.column: 1
        readonly property bool readerBeside: root.beside && root.paneOpen
        Layout.minimumWidth: !readerBeside ? 0 : root.tight ? Theme.listWidthTight : Theme.listWidthMin
        Layout.maximumWidth: readerBeside ? list.chosenWidth : Number.POSITIVE_INFINITY
        readerBelow: root.below && root.paneOpen
        maximumHeight: root.height - 3 * root.islandGap - root.belowMinimumHeight
        Layout.minimumHeight: readerBelow ? list.minimumHeight : 0
        Layout.preferredHeight: readerBelow ? list.chosenHeight : -1
        Layout.maximumHeight: readerBelow ? list.chosenHeight : Number.POSITIVE_INFINITY
        back: root.compact ? qsTr("Mailboxes") : ""
        // At the window's corner the window buttons sit over its title.
        cornerRoom: root.listAtCorner ? WindowFrame.buttonsRoom : 0
        onBackClicked: navigation.back()
        onThreadOpened: (index, previousIndex) => {
            // A click or Enter on a row (docs/adr/0026); the arrows move the cursor only.
            if (!root.draftsView && !root.outboxView) Analytics.count(inbox.searching ? "search_result_open" : "thread_open", "list")
            if (root.selecting) root.openedThread = inbox.threadId(index)
            root.openPage(index, previousIndex)
            root.choose(inbox.threadId(index))
        }
        onCursorMoved: root.cursorMoved()
        // "Search Legal" in a folder, "Search Work" in one account's mailbox (sidebar.md S3).
        search.placeholderText: root.folder ? qsTr("Search %1").arg(root.folder)
            : root.scopeAccount && !root.singleAccount ? qsTr("Search %1").arg(root.scopeAccount.name)
            : qsTr("Search mail")
        // The account eyebrow over the title in one account (S3, S4).
        scopeName: root.scopeAccount && !root.singleAccount ? root.scopeAccount.name : ""
        // The docked panel names the account while it shows; the name flies here as it closes.
        scopeReveal: root.docked ? 1 - dockMotion.progress : 1
        scopeHidden: scopeFlight.visible
        scopeTone: root.scopeAccount?.tone ?? 0
        photoResolver: SenderPhoto {
            gravatar: root.gravatar
            companyLogos: root.companyLogos
            faces: root.senderFaces
        }
        selecting: root.selecting
        contextThread: actions.outlinedThread
        onToggleRequested: index => inbox.toggleChecked(index)
        onRangeRequested: (from, to) => {
            inbox.checkRange(from, to)
            list.currentIndex = to
        }
        onCheckDragStarted: index => inbox.beginCheckDrag(index)
        onCheckDragMoved: index => inbox.checkDragTo(index)
        onThreadMenuRequested: (id, anchor, x, y, keyboard) => actions.showThread(id, anchor, x, y, keyboard)
        // Within 100 px of the end, or no scrolling at all: 50 more (local first, then the
        // server), as in GNOME Geary.
        function nearEnd() {
            const v = listView
            if (visible && v.height > 0 && v.contentY - v.originY + v.height >= v.contentHeight - 100)
                inbox.loadMore()
        }
        Connections {
            target: list.listView
            function onContentYChanged() { list.nearEnd() }
            function onContentHeightChanged() { list.nearEnd() }
            function onHeightChanged() { list.nearEnd() }
        }
        resizable: readerBeside || readerBelow
        title: inbox.searching ? qsTr("Search") : root.mailboxTitle
        meta: inbox.searching ? (inbox.threadCount === 1 ? qsTr("1 result") : qsTr("%1 results").arg(inbox.threadCount)) : ""
        model: root.draftsView ? draftRows : root.outboxView ? outboxRows : inbox
        swipeActions: true
        // A swipe runs the same action as its key: Archive (E), Delete (#), Mark read or unread (U).
        onRowSwipeAction: (thread, action) => actions.request(thread, "action", null, 0, 0, false,
            ({ archive: "archiveKey", delete: "delete", read: "readKey" })[action], false, false, "row_swipe")
        plainRows: root.draftsView || root.outboxView
        replyDraftThreads: draftRows.replyThreads
        sendRows: root.sendRows
        pendingTop: root.viewing !== null
        onRowRested: index => root.prepareThread(inbox.threadId(index))
        onRowActivated: index => {
            if (root.outboxView) root.openReader()
            if (!root.draftsView || index < 0 || index >= draftRows.count) return
            const row = draftRows.get(index)
            root.draftReaderThread = -1
            if (row.draftId) compose.resumeDraft(row.draftId)
            else Composer.openServerDraft(row.serverMessage)
        }
        currentIndex: -1
        serverGroup: inbox.searching && root.searchState.remote > 0
        listEnd: !root.draftsView && !root.outboxView && !inbox.searching ? listEndLine : null
        resultsFooter: inbox.searching && !inbox.queryError
            && (root.searchState.busy || mailSearch.failedSearch.length || root.searchState.prepareError || root.searchState.more) ? searchFeedback : null
        syncActivities: status.syncActivities
        footerStart: root.outboxView && root.outboxFailed > 0 ? qsTr("%n not sent", "", root.outboxFailed)
            : inbox.searching ? (root.searchOffline ? qsTr("Offline. Searched this computer only. Some message text is not downloaded yet.")
            : root.searchState.busy ? root.searchedHere : root.searchStatus)
            : status.syncing ? qsTr("Syncing…")
            : root.problem !== null && root.problem.state === "busy" && root.problem.retryAt > 0
                && status.viewStatus === "Waiting for the server"
            ? qsTr("%1 asks us to wait. Syncing goes on at %2.").arg(root.problem.name)
                .arg(new Date(status.nextTryAt(root.problem, nextTryClock.now)).toLocaleTimeString(Format.locale, Locale.ShortFormat))
            : root.fixStatus !== "" ? root.fixStatus
            : status.viewStatus
        // Search over what is downloaded (old-mail.md S2, S4).
        footerIcon: inbox.searching && root.searchOffline ? "wifi-off" : ""
        footerTip: inbox.searching && inbox.missingBodies > 0
            ? qsTr("Hyperbox downloads message text in the background: %1 messages left.").arg(inbox.missingBodies.toLocaleString(Format.locale, "f", 0)) : ""
        footerTone: root.outboxView ? (root.outboxFailed > 0 ? "danger" : "")
            : !inbox.searching && root.fixStatus !== "" ? "danger"
            : !inbox.searching && (status.viewStatus === "Offline" || status.viewStatus === "Sync failed") ? "warning" : ""
        // The unread count is in the header; the footer counts threads ("1 of 16 threads" while
        // a Show only filter is on).
        footerEnd: root.scheduledView ? qsTr("%n scheduled", "", outboxRows.count)
            : root.outboxView ? qsTr("%n waiting", "", outboxRows.count)
            : inbox.searching || root.draftsView ? qsTr("Newest first")
            : root.firstSyncs.length > 0
            ? qsTr("%1 threads so far").arg(inbox.threadCount.toLocaleString(Format.locale, "f", 0))
            : listOptions.filtering
            ? qsTr("%1 of %2 threads").arg(inbox.shownCount.toLocaleString(Format.locale, "f", 0)).arg(inbox.threadCount.toLocaleString(Format.locale, "f", 0))
            : inbox.threadCount === 1 ? qsTr("1 thread") : qsTr("%1 threads").arg(inbox.threadCount.toLocaleString(Format.locale, "f", 0))
        count: inbox.searching || root.draftsView || root.outboxView || inbox.unreadCount === 0 ? ""
            : qsTr("%1 unread").arg(inbox.unreadCount.toLocaleString(Format.locale, "f", 0))
        // View options. The Drafts list is its own model: no options there yet.
        viewOptions: !root.draftsView && !root.outboxView
        viewModified: listOptions.modified
        viewOpen: listOptions.opened
        onViewOptionsToggled: listOptions.toggle()
        filterChips: root.draftsView || root.outboxView ? [] : listOptions.chips
        onFilterToggled: (name, on) => listOptions.setFilter(name, on)
        filterEnd: root.draftsView || root.outboxView ? "" : listOptions.endLine
        onShowAllRequested: listOptions.showAll()
        grouped: !root.draftsView && !root.outboxView && listOptions.group !== "none"
        groups: JSON.parse(inbox.groupsJson || "[]")
        // A filter that matches nothing shows only its end line, never the mailbox's empty state.
        emptyState: root.outboxView || (listOptions.filtering && !root.draftsView) ? null : inbox.searching ? (inbox.queryError || inbox.folderLoading || root.searchState.busy
            || (root.searchState.eligible && !root.searchState.started && !root.searchState.settled) ? null : noMatches) : root.problem !== null || inbox.folderError ? noMailYet
            : mailboxEmpty
        loading: root.firstLoad
        skeletonDelay: root.localRead ? 0 : Theme.timing.delaySkeleton

        // .hb-listpane slot: padding 0 12px 10px.
        afterHead: [
            // An account that cannot sync, why, and when it tries again (artboard Offline).
            Banner {
                id: offline
                // A server wait is not a failure (triage.md H8): the footer and the reader say it.
                // "Do not trust" on Bridge's new certificate removes it (FixBridgeCert declinedMail);
                // the footer and the rail badge stay.
                shown: !inbox.searching && (root.problem ? root.problem.state !== "busy" && !root.problem.declined : inbox.folderError.length > 0)
                Layout.fillWidth: true
                Layout.leftMargin: 12
                Layout.rightMargin: 12
                Layout.bottomMargin: 10
                // A problem that the account page fixes says so: danger, and "Fix".
                tone: root.problem?.fix ? "danger" : "warning"
                primary: !!root.problem?.fix
                text: root.problem === null ? inbox.folderError : (root.problem.reason + " " + status.nextTry(root.problem, nextTryClock.now)).trim()
                action: root.problem?.fix === "bridgeCert" ? qsTr("Review") : root.problem?.fix ? qsTr("Fix")
                    : root.problem?.state === "signIn" ? qsTr("Open Settings") : qsTr("Retry")
                onActionClicked: {
                    if (root.problem?.fix || root.problem?.state === "signIn") root.openAccountSettings(root.problem.id)
                    else inbox.retryFolder(root.problem ? root.problem.id : -1)
                }
                Timer {
                    id: nextTryClock
                    property real now: Date.now()
                    running: (root.problem !== null && root.problem.retryAt > 0) || mailSearch.failedSearch.some(a => a.state === "wait")
                    interval: 1000
                    repeat: true
                    triggeredOnStart: true
                    onTriggered: now = Date.now()
                }
            },
            // Ctrl A (artboard Selection, state all): every loaded thread is checked. The offer
            // to select the whole mailbox waits for the bulk-by-query contract.
            Rectangle {
                visible: root.selecting && inbox.checkedCount > 1 && inbox.checkedCount === list.listView.count
                Layout.fillWidth: true
                Layout.leftMargin: 12
                Layout.rightMargin: 12
                Layout.bottomMargin: 10
                // .hb-selall: padding 8px 12px, radius-md, surface-raised; 400 12px/16px fg-muted.
                implicitHeight: allText.implicitHeight + 16
                radius: Theme.radiusMd
                color: Theme.surfaceRaised
                Label {
                    id: allText
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 12; rightMargin: 12 }
                    style: Theme.text.caption
                    color: Theme.fgMuted
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    font.features: { "tnum": 1 }
                    text: qsTr("All %1 threads in view are selected.").arg(inbox.checkedCount.toLocaleString(Format.locale, "f", 0))
                }
            }
        ]
    }
    // The header of a thread from its list row: { subject, tone, account, address }, or null.
    function rowHeader(thread) {
        const row = inbox.rowOf(thread)
        if (row < 0) return null
        const index = inbox.index(row, 0)
        // Roles from Qt.UserRole in ThreadListModel's order: subject 2, accountId 12.
        const account = root.accounts.find(a => a.id === inbox.data(index, 0x0100 + 12))
        return { subject: inbox.data(index, 0x0100 + 2), tone: account?.tone ?? 1, id: account?.id ?? -1,
                 account: account?.name ?? "", address: account?.address ?? "" }
    }
    // The list's end (artboard OldMail, old-mail.md Part 1).
    readonly property var listEnd: JSON.parse(inbox.listEndJson || "{}")
    // J on the last row: the cursor moves to the first older row when it arrives.
    property bool nextWaits: false
    // Older threads can still come after the last row.
    readonly property bool moreThreads: !draftsView && !inbox.searching && ["", "loading"].includes(listEnd.state ?? "")
    function next() {
        const v = list.listView
        if (v.currentIndex < v.count - 1 || v.count === 0) {
            v.incrementCurrentIndex()
            cursorMoved()
        } else if (!root.draftsView && !inbox.searching) {
            root.nextWaits = true
            inbox.loadMore()
        }
    }
    function previous() {
        const v = list.listView
        if (v.currentIndex <= 0) return
        v.decrementCurrentIndex()
        cursorMoved()
    }
    Connections {
        target: inbox
        function onRowsInserted(parent, first, last) {
            if (root.nextWaits && first > list.currentIndex) {
                root.nextWaits = false
                list.currentIndex = first
                root.cursorMoved()
                list.listView.positionViewAtIndex(first, ListView.Contain)
            }
        }
    }
    onListEndChanged: if (listEnd.state !== "loading" && listEnd.state !== "") nextWaits = false
    Component {
        id: listEndLine
        ListEnd {
            // A Show only filter has its own end line; an empty list shows its empty state or
            // the first load's skeleton.
            readonly property string wanted: root.listEnd.state ?? ""
            state: wanted === "end" && list.filterEnd !== "" ? ""
                : list.listView.count === 0 && (wanted !== "loading" || list.showsSkeleton) ? "" : wanted
            mailbox: root.scope < 0 && root.mailbox === "inbox" && root.folder === "" ? "" : root.mailboxTitle
            account: root.listEnd.account ?? ""
            signInAccount: root.listEnd.signIn ?? ""
            provider: root.listEnd.provider ?? ""
            retryAt: root.listEnd.retryAt ?? 0
            density: list._rowDensity
            wide: list.wide
            onRetryClicked: inbox.retryFolder(root.listEnd.accountId)
            onSignInClicked: root.openAccountSettings(root.listEnd.accountId)
        }
    }
    // An empty mailbox: the onboarding scene at rest, its mail cards floating over the box
    // (artboard MailOnboard inbox and folder). The Inbox (Unified, or one account's) is clear
    // since the last sync; one account's Inbox also says what the other accounts hold.
    readonly property var composeAction: ({ key: "compose", label: qsTr("Compose"), icon: "pencil", kbd: Keymap.hint("mail.compose") })
    Component {
        id: mailboxEmpty
        EmptyState {
            readonly property int othersUnread: root.scopeAccount && !root.singleAccount
                ? root.nav.unified - (root.scopeAccount.unified === false ? 0 : root.scopeAccount.unread) : 0
            readonly property string since: root.syncedAt > 0
                ? new Date(root.syncedAt).toLocaleTimeString(Format.locale, Locale.ShortFormat) : ""
            // The key "" is a folder: setMailbox sets it before the folder's name.
            readonly property var words: root.folder !== "" || root.mailbox === ""
                ? { title: qsTr("Nothing in %1").arg(root.mailboxTitle), body: qsTr("Threads you move to %1 show up here.").arg(root.mailboxTitle) }
                : ({
                    inbox: { title: qsTr("Inbox clear"),
                             body: (since ? qsTr("Nothing new since %1.").arg(since) : qsTr("New mail will show up here."))
                                 + (othersUnread > 0 ? "\n" + qsTr("Other accounts have %1 unread.").arg(othersUnread) : ""),
                             actions: [root.composeAction].concat(othersUnread > 0
                                 ? [{ key: "unified", label: qsTr("Go to Unified Inbox"), kbd: Keymap.hint("mail.goInbox"), ghost: true }] : []) },
                    starred: { title: qsTr("No starred threads"), body: qsTr("Star a thread to keep it here.") },
                    sent: { title: qsTr("Nothing sent yet"), body: qsTr("Mail you send shows up here."), actions: [root.composeAction] },
                    drafts: { title: qsTr("No drafts"), body: qsTr("Drafts you start are saved here."), actions: [root.composeAction] },
                    archive: { title: qsTr("Archive is empty"), body: qsTr("Archived threads are kept here.") },
                    trash: { title: qsTr("Trash is empty"), body: qsTr("Deleted threads stay here until the server removes them.") },
                    spam: { title: qsTr("No spam"), body: qsTr("Mail marked as spam shows up here.") },
                    // The Outbox shows no empty state (it closes when it empties), but this page
                    // reads its words for a moment while the list changes to the Outbox.
                    outbox: { title: qsTr("Outbox is empty"), body: qsTr("Mail waits here until it is sent.") },
                    scheduled: { title: qsTr("Nothing scheduled"), body: qsTr("Mail you send later waits here.") }
                })[root.mailbox]
            scene: "mail"
            title: words.title
            body: words.body
            actions: words.actions ?? []
            onActionClicked: index => {
                if (actions[index].key === "compose") compose.newMessage("empty_state")
                else root.go(-1, "inbox", "")
            }
        }
    }
    // No thread, and an account cannot sync (LoadingEmptyKit, offline pane); the banner
    // above says why.
    Component {
        id: noMailYet
        EmptyState {
            icon: "inbox"
            title: root.problem ? qsTr("No mail here yet") : qsTr("Could not load %1").arg(root.mailboxTitle)
            body: root.problem ? qsTr("Mail shows up here when %1 answers.").arg(root.problem.name) : ""
        }
    }
    Component {
        id: searchFeedback
        RowLayout {
            width: list.listView.width
            spacing: 8
            Item { Layout.preferredWidth: 4 }
            Spinner {
                size: 14
                decorative: true
                visible: root.searchState.busy && moving
            }
            Label {
                Layout.fillWidth: true
                Layout.topMargin: 8
                Layout.bottomMargin: 8
                style: Theme.text.caption
                color: Theme.fgMuted
                text: root.searchState.busy || mailSearch.failedSearch.length || root.searchState.prepareError ? root.searchStatus : ""
                wrapMode: Text.Wrap
            }
            Button {
                visible: !root.searchState.busy && (root.searchState.prepareError ||
                    mailSearch.failedSearch.some(a => a.state === "failed" || a.state === "offline" || a.state === "wait"))
                variant: "ghost"
                size: "sm"
                text: qsTr("Retry")
                enabled: root.searchState.prepareError || mailSearch.failedSearch.some(a => a.state === "failed" || a.state === "offline"
                    || (a.state === "wait" && nextTryClock.now >= a.retryAt))
                onClicked: inbox.searchServer()
            }
            Button {
                readonly property var account: mailSearch.failedSearch.find(a => a.state === "auth")
                visible: !root.searchState.busy && !!account
                variant: "ghost"
                size: "sm"
                text: qsTr("Sign in")
                onClicked: root.openAccountSettings(account.id)
            }
            Button {
                visible: !root.searchState.busy && !!root.searchState.more
                variant: "ghost"
                size: "sm"
                text: qsTr("Show more from the server")
                onClicked: inbox.moreServerResults()
            }
            Item { Layout.preferredWidth: 4 }
        }
    }
    Component {
        id: noMatches
        // The box with no cards (artboard MailOnboard search).
        EmptyState {
            scene: "empty"
            title: qsTr("No mail matches")
            body: mailSearch.finishedSearch.length ? qsTr("Nothing on this computer or on %1 matched this search.").arg(mailSearch.searchNames(mailSearch.finishedSearch)) : qsTr("Nothing on this computer matches this search.")
            actions: [{ label: qsTr("Clear search"), icon: "x", kbd: "Esc" }]
            onActionClicked: {
                list.search.text = ""
                list.search.chips = []
            }
        }
    }

    // The pane's own buttons where no thread is open, at the same place as in the reader.
    Component {
        id: paneToolbar
        ReaderToolbar {
            ready: false
            readerPad: Math.max(root.tight ? 24 : 40, Math.floor((width - Theme.readerColumnMax) / 2))
            buttonsRoom: root.below ? 0 : WindowFrame.buttonsRoom
            back: root.paged
            closable: !root.paged
            fullViewAvailable: root.fullViewAvailable
            fullView: root.fullView
            onBackClicked: root.leaveReader()
            onFullViewClicked: root.toggleFullView()
        }
    }

    // F15 and F18: after an account is added, until a thread is picked (artboards ImapFirstSync,
    // ImapDone); in a first load. It takes the reader's place, with the reader's width
    // rule. Also with no thread while an account cannot sync.
    Item {
        id: addedPane
        enabled: root.mailContentActive
        Layout.row: root.below ? 1 : 0
        Layout.column: root.below ? 1 : 2
        Layout.minimumHeight: root.below ? root.belowMinimumHeight : 0
        Layout.preferredHeight: root.below ? root.belowMinimumHeight : -1
        Layout.topMargin: root.below ? 0 : root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        visible: root.readerSlot && root.addedWanted
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumWidth: root.readerMinimumWidth
        Layout.preferredWidth: root.readerMinimumWidth
        Loader {
            anchors { left: parent.left; right: parent.right; top: parent.top }
            active: parent.visible
            sourceComponent: paneToolbar
        }
        EmptyState {
            anchors.centerIn: parent
            readonly property bool syncing: root.firstSyncs.length > 0 || root.firstLoad
            readonly property bool ready: root.showAdded && !syncing
            readonly property string waiting: root.showWaiting ? root.problem.state : ""
            readonly property string account: root.problem ? root.problem.name : ""
            icon: ready ? "check" : waiting === "offline" ? "wifi-off" : waiting === "busy" ? "clock"
                : waiting === "failed" ? "alert" : "inbox"
            title: ready ? qsTr("%1 is ready").arg(root.addedAccount)
                : waiting === "offline" ? qsTr("You are offline")
                : waiting === "busy" ? qsTr("Waiting for %1").arg(account)
                : waiting === "signIn" ? qsTr("Sign in to %1").arg(account)
                : waiting === "failed" ? qsTr("%1 could not sync").arg(account)
                : qsTr("Pick a thread")
            readonly property bool calendars: ready && root.addedCalendars.length > 0
            body: calendars ? qsTr("Your %1 mail and %n calendars are on this computer.", "", root.addedCalendars.length).arg(root.addedAccount)
                : ready ? qsTr("Your %1 mail is on this computer. Pick a thread, or add another account.").arg(root.addedAccount)
                : waiting === "offline" ? qsTr("Your mail downloads when you reconnect. Then pick a thread to read it here.")
                : waiting === "busy" ? qsTr("%1 asked Hyperbox to wait. Your mail downloads when syncing goes on.").arg(account)
                : waiting === "signIn" ? qsTr("Open the account in Settings to sign in again.")
                : waiting === "failed" ? qsTr("Your mail downloads when the sync works again. Retry is above the list.")
                : qsTr("Mail shows up in the list as it downloads, newest first.")
            actions: calendars ? [{ label: qsTr("Open Calendar"), icon: "calendar" }, { label: qsTr("Add another account"), icon: "plus", ghost: true }]
                : ready ? [{ label: qsTr("Add another account"), icon: "plus" }] : []
            onActionClicked: index => {
                if (calendars && index === 0) root.calendarRequested(Qt.OtherFocusReason)
                else root.addAccount()
            }
            extra: calendars ? addedCalendars : null
        }
        Component {
            id: addedCalendars
            AddedCalendars {
                calendars: root.addedCalendars
                account: root.addedAccount
                tone: root.accounts.find(a => a.name === root.addedAccount)?.tone ?? 1
            }
        }
    }


    // Threads are checked: a calm summary takes the reader's place (artboard Selection), with
    // the reader's width rule, so the panes never shift.
    Rectangle {
        id: summaryPane
        enabled: root.mailContentActive
        Layout.row: root.below ? 1 : 0
        Layout.column: root.below ? 1 : 2
        Layout.minimumHeight: root.below ? root.belowMinimumHeight : 0
        Layout.preferredHeight: root.below ? root.belowMinimumHeight : -1
        Layout.topMargin: root.below ? 0 : root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        visible: root.readerSlot && root.showSummary && !root.addedWanted
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumWidth: root.readerMinimumWidth
        Layout.preferredWidth: root.readerMinimumWidth
        // Islands: the frame draws the island ground under it.
        color: root.islands ? "transparent" : Theme.canvas
        Loader {
            anchors { left: parent.left; right: parent.right; top: parent.top }
            active: parent.visible
            sourceComponent: paneToolbar
        }
        SelectionSummary {
            anchors.centerIn: parent
            count: inbox.checkedCount
            items: root.selection.deck ?? []
            detail: root.selectionDetail(root.selection)
        }
    }
    // "Codeyard, Ledgerly and Taskline, from Gmail and Fastmail."; after Ctrl A, "Every thread in
    // view, from …".
    function selectionDetail(s) {
        const join = names => names.length < 2 ? names.join("")
            : qsTr("%1 and %2").arg(names.slice(0, -1).join(", ")).arg(names[names.length - 1])
        const senders = s.senders ?? []
        const who = inbox.checkedCount > 1 && inbox.checkedCount === list.listView.count ? qsTr("Every thread in view")
            : senders.length > 3 ? qsTr("%1, %2, %3 and %n others", "", senders.length - 3).arg(senders[0]).arg(senders[1]).arg(senders[2])
            : join(senders)
        const accounts = (s.accounts ?? []).map(id => root.accounts.find(a => a.id === id)?.name).filter(n => !!n)
        return accounts.length && !root.singleAccount ? qsTr("%1, from %2.").arg(who).arg(join(accounts)) : who ? who + "." : ""
    }

    OutboxReader {
        id: outboxReader
        enabled: root.mailContentActive
        Layout.row: root.below ? 1 : 0
        Layout.column: root.below ? 1 : 2
        Layout.minimumHeight: root.below ? root.belowMinimumHeight : 0
        Layout.preferredHeight: root.below ? root.belowMinimumHeight : -1
        Layout.topMargin: root.below ? 0 : root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        visible: root.readerSlot && root.outboxView
        Layout.minimumWidth: root.readerMinimumWidth
        Layout.preferredWidth: root.readerMinimumWidth
        readerPad: root.tight ? 24 : 40
        toolbar.back: root.paged
        toolbar.closable: !root.paged
        toolbar.fullViewAvailable: root.fullViewAvailable
        toolbar.fullView: root.fullView
        toolbar.buttonsRoom: root.below ? 0 : WindowFrame.buttonsRoom
        message: root.outboxMessage
        account: root.accounts.find(a => a.id === message?.account) ?? null
        waiting: outboxRows.signIn.includes(message?.account ?? -1)
        onEditClicked: root.compose.undo(message.id, root.compose, "outbox")
        onDeleteClicked: root.compose.deleteOutbox(message.id)
        onRetryClicked: Composer.retry(message.id)
        onSendNowClicked: {
            root.compose.showToast({ message: qsTr("Sending “%1”").arg(message.subject || qsTr("No subject")), icon: "send" })
            Composer.retry(message.id)
        }
        onRescheduled: at => Composer.reschedule(message.id, Math.floor(at.getTime() / 1000))
        onSignInClicked: root.openAccountSettings(message.account)
        Connections {
            target: outboxReader.toolbar
            function onBackClicked() { root.leaveReader() }
            function onFullViewClicked() { root.toggleFullView() }
        }
    }
    KeyAction {
        action: "mail.delete"
        enabled: root.mailKeys && root.outboxView && outboxReader.message !== null && !outboxReader.busy
        onActivated: root.compose.deleteOutbox(outboxReader.message.id)
    }

    // The reader keeps its place when no Thread is open (an empty reader, as the SearchEmpty
    // artboard shows), so the panes never shift.
    ThreadPane {
        id: pane
        shell: root
        reader: reader
        reading: reading
        actions: actions
        threadId: root.currentThread
        thread: root.thread
        messages: root.messages
        enabled: root.mailContentActive
        onUsed: root.readerUsed()
        Layout.row: root.below ? 1 : 0
        Layout.column: root.below ? 1 : 2
        Layout.minimumHeight: root.below ? root.belowMinimumHeight : 0
        Layout.preferredHeight: root.below ? root.belowMinimumHeight : -1
        Layout.topMargin: root.below ? 0 : root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        visible: root.readerSlot && !root.addedWanted && !root.showSummary && !root.outboxView
        Layout.minimumWidth: root.readerMinimumWidth
        Layout.preferredWidth: root.readerMinimumWidth
        readerPad: root.tight ? 24 : 40
        // The open thread's newest message, once its cards show (not the last thread's).
        anchor: root.threadShown === root.currentThread ? messageStack.newestCard : null
        // The reader page lays out again when it shows.
        onVisibleChanged: place()
        toolbar.back: root.paged
        toolbar.closable: !root.paged
        toolbar.fullViewAvailable: root.fullViewAvailable
        toolbar.fullView: root.fullView
        toolbar.buttonsRoom: root.below ? 0 : WindowFrame.buttonsRoom
        toolbar.steps: root.paged && !root.compact && !root.draftsView
        toolbar.canStepBack: list.currentIndex > 0
        toolbar.canStepOn: list.currentIndex < list.listView.count - 1 || root.moreThreads
        stack.instantMotion: root.paged
        stack.menusOpen: !root.mailContentActive || actions.menusOpen || root.globalMenusOpen || compose.sheet.visible
        stack.replyMessage: compose.replyMessage
        stack.replyLine: compose.replyLine
        stack.outgoing: compose.sends.outgoingFor(root.threadShown)
        stack.sends: compose.sends

        Connections {
            target: pane.toolbar
            function onBackClicked() { root.leaveReader() }
            function onFullViewClicked() { root.toggleFullView() }
            function onStepBackClicked() { root.previous() }
            function onStepOnClicked() { root.next() }
        }
        Connections {
            target: pane.stack
            function onComposeRequested(kind, message) {
                Analytics.count(({reply: "reply", replyAll: "reply_all", replyList: "reply_all", forward: "forward"})[kind] ?? "", "message_card")
                compose.isReply(kind) ? compose.answer(kind, message) : compose.open(kind, message)
            }
            function onReplyLineOpened() { compose.openLine() }
            function onReplyLineDiscarded() { compose.discardLine() }
            function onDraftEditRequested(message) { compose.editDraftMessage(message) }
            function onDraftDiscardRequested(message) { compose.discardDraftMessage(message) }
            function onReplyCloseRequested() { compose.closeReply() }
            function onReplyRevealed() { pane.stay() }
            function onSenderSearchRequested(address) { root.searchSender(address) }
            function onSenderComposeRequested(address) { compose.newMessageTo(address) }
            function onSendRetryRequested(outbox) { compose.retrySend(outbox) }
            function onSendEditRequested(outbox) { compose.undo(outbox, compose, "card") }
            function onAccountRequested(account) { root.openAccountSettings(account) }
            function onOriginalRequested(message) { root.openOriginal(message, root.currentThread) }
            function onCopied(text) { compose.showToast({ message: text }) }
            function onNotice(text) { compose.notify(text) }
            function onToast(options, action) { compose.showToast(options, action) }
            function onMailtoRequested(link) { compose.newMessageFromLink(link) }
            function onCalendarRequested() { root.calendarRequested(Qt.OtherFocusReason) }
        }
        // One reply box per thread: the bar hides while the thread has a box, a reply draft or a
        // draft card, and while a reply of yours there has not settled: it comes back once the
        // reply has left.
        Item {
            id: replyBarSlot
            function trails() { return bar.trails() }
            readonly property bool wanted: root.thread !== null && !compose.replying && compose.replyLine === null
                && !messageStack.messages.some(m => m.draft) && !compose.sends.holdsReplyBar(root.currentThread)
            // The bar answers your own message on its way when it is the thread's newest, else the
            // newest message that is no draft. It names who the reply goes to: the sender, or the
            // first recipient of your own message.
            readonly property var replyTargetView: {
                const newest = messageStack.items[messageStack.items.length - 1]
                const own = newest?.kind === "outgoing" ? messageStack.messageOf(compose.sends.replyTarget(root.currentThread)) : null
                return own ?? root.newestSent
            }
            readonly property string name: {
                const m = replyTargetView
                if (!m) return ""
                const to = m.to?.[0]
                const who = m.from !== "You" ? m.from : to ? (to.name || to.email.split("@")[0]) : ""
                return who.split(" ")[0]
            }
            Layout.fillWidth: true
            Layout.topMargin: 6
            implicitHeight: bar.implicitHeight
            visible: shown
            // In the layout from its entrance until its exit's fade ends.
            property bool shown: false
            // The thread the bar last came in with. Back in the same thread (a box closed, a reply
            // settled), it comes in with its own motion; in a thread that opens, the reader places
            // it with the thread.
            property real barThread: -1
            Component.onCompleted: {
                shown = wanted
                bar.opacity = wanted ? 1 : 0
                if (wanted) barThread = root.currentThread
            }
            onWantedChanged: wanted ? enter() : leave()
            // It takes its place at once, and its look rises in; it fades out before it leaves its
            // place. A fade both ways: `wanted` can be true for a moment while the box moves to a
            // draft line. The reader keeps its place, and a reader at its end takes the new end with a
            // glide, so the bar shows. It comes back only when no reply of the thread is on its way
            // (holdsReplyBar), so its stay() never meets one of the send stage's.
            function enter() {
                exitFade.stop()
                const again = barThread === root.currentThread
                barThread = root.currentThread
                const f = pane.flickable
                keepEnd = again && f.atYEnd
                if (again) pane.stay()
                shown = true
                if (!again) entranceFade.restart()
                else if (Theme.motionScale === 0) reducedEntrance.restart()
                else entrance.restart()
            }
            function leave() {
                entrance.stop()
                entranceFade.stop()
                reducedEntrance.stop()
                keepEnd = false
                exitFade.restart()
            }
            property bool keepEnd: false
            Connections {
                target: replyBarSlot.keepEnd ? pane.flickable : null
                function onContentHeightChanged() {
                    replyBarSlot.keepEnd = false
                    const f = pane.flickable
                    const end = Math.max(f.originY, f.originY + f.contentHeight - f.height)
                    const by = end - f.contentY
                    if (by <= 0) return
                    f.contentY = end
                    pane.glide(by, Theme.spring.snappy.curve, Theme.spring.snappy.duration * Theme.motionScale)
                }
            }
            ParallelAnimation {
                id: entrance
                OpacityAnimator {
                    target: bar; from: 0; to: 1; duration: Theme.spring.snappy.duration
                    easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.spring.snappy.curve
                }
                YAnimator {
                    target: bar; from: 4; to: 0; duration: Theme.spring.snappy.duration
                    easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.spring.snappy.curve
                }
            }
            OpacityAnimator { id: reducedEntrance; target: bar; from: 0; to: 1; duration: 200 }
            OpacityAnimator {
                id: entranceFade
                target: bar; from: 0; to: 1; duration: Theme.fade(Theme.duration.exit)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
            }
            NumberAnimation {
                id: exitFade
                target: bar; property: "opacity"; to: 0; duration: Theme.fade(Theme.duration.exit)
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
                onFinished: replyBarSlot.shown = false
            }
            ReplyBar {
                id: bar
                width: parent.width
                enabled: replyBarSlot.wanted
                name: replyBarSlot.name
                canReplyAll: replyBarSlot.replyTargetView?.can_reply_all === true
                replyAllFirst: root.defaultReplyAll
                forwardOffline: replyBarSlot.replyTargetView !== null && messageStack.forwardBlocked(replyBarSlot.replyTargetView.id) !== ""
                onReplyClicked: compose.reply(false)
                onReplyAllClicked: compose.reply(true)
                onForwardClicked: compose.forward()
            }
        }
    }
}
