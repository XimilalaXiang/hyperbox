import QtCore
import QtQuick
import QtQuick.Dialogs
import Hyperbox
import Hyperbox.Ui

// Thread actions address the row that opened the menu. Reading its metadata never opens it
// in the reader. Message actions keep their own message ID, including on collapsed cards.
Item {
    id: actions
    required property var shell
    required property var stack
    // The actions of a thread's own window (ReaderWindow): no list there to select in, and no
    // second window.
    property bool windowed: false
    // Archive, Delete, a move or a spam mark took these threads from where they were.
    signal moved(var ids)
    readonly property alias menu: menu
    readonly property alias picker: picker
    readonly property alias pdfDialog: pdfDialog
    readonly property bool menusOpen: menu.visible || picker.visible
    readonly property real outlinedThread: menu.visible && !messageTarget && !fromBar ? menuThread : -1
    // The checked threads, in check order (ThreadListModel selection).
    readonly property var selected: shell.selection.ids ?? []
    // The open menu is the selection menu of the ActionBar's More button.
    property bool fromBar: false
    // The open menu and its action are for one thread, whatever is checked (the reader's toolbar).
    property bool alone: false
    // The path of the open menu, for the counts (docs/adr/0026).
    property string menuVia: "context_menu"
    property var current: null
    property var paletteItems: []
    property var pending: null
    property var targets: []
    property var messageTarget: null
    // A right-click in a mail page: its selection, its link and selectAll() (HtmlBody).
    property var pageTarget: null
    property real messageThread: -1
    property real menuThread: -1

    // A command that runs whichever of its two actions the threads offer (the keys and the swipes).
    readonly property var eitherOf: ({ archiveKey: ["archive", "inbox"], starKey: ["star", "unstar"], readKey: ["read", "unread"] })
    function action(id, label, icon, kbd = "", reason = "", danger = false) {
        return {id, label, icon, kbd, reason, danger}
    }
    // `forwardReason`: why Forward is disabled ("" when it works). R is the default reply
    // (Settings › Compose), Shift R the other one; `list`: the message came through a mailing
    // list. Forward as attachment sends the message as the server has it, so it needs the network.
    function replies(all, forwardReason = "", list = false) {
        const allFirst = all && shell.compose.defaultReplyAll
        const entries = [action("reply", qsTr("Reply"), "reply", Keymap.hint(allFirst ? "mail.replyAll" : "mail.reply"))]
        if (all) entries.push(action("replyAll", qsTr("Reply all"), "reply-all", Keymap.hint(allFirst ? "mail.reply" : "mail.replyAll")))
        if (list) entries.push(action("replyList", qsTr("Reply to list"), "people", Keymap.hint("mail.replyList")))
        entries.push(action("forward", qsTr("Forward"), "forward", Keymap.hint("mail.forward"), forwardReason))
        entries.push(action("forwardAttached", qsTr("Forward as attachment"), "paperclip", "",
                            shell.compose.offline ? qsTr("Connect to the internet to forward this message as an attachment.") : ""))
        return entries
    }
    function fromSender(name, address) {
        return action("fromSender", qsTr("All mail from %1").arg(name?.split(" ")[0] || address), "search")
    }
    function openWindow() { return action("openWindow", qsTr("Open in new window"), "external") }
    // Why Archive is off: the folder the person chose left the server, or the account has none.
    // Both point to the choice in Settings › Accounts.
    function archiveReason(rows) {
        if (rows.some(c => !c.canArchive && c.archiveGone)) return qsTr("The archive folder you chose is not on the server. Choose another in Settings › Accounts.")
        if (rows.some(c => !c.canArchive)) return qsTr("This account has no Archive folder. Choose one in Settings › Accounts.")
        return ""
    }
    function threadItems(rows, alone = false) {
        const first = rows[0], bulk = !alone && (rows.length > 1 || selected.includes(first.id))
        const entries = bulk ? [{title: qsTr("%n selected", "", rows.length)}] : replies(first.canReplyAll, "", first.canReplyList).concat([{separator:true}])
        const archive = rows.every(c => c.inInbox)
        const moveReason = rows.some(c => c.accountId !== first.accountId) ? qsTr("Pick threads from one account to move them.") : ""
        entries.push(archive
            ? action("archive", qsTr("Archive"), "archive", Keymap.hint("mail.archive"), archiveReason(rows))
            : action("inbox", qsTr("Move to Inbox"), "inbox", Keymap.hint("mail.archive"), rows.some(c => c.inboxId < 0) ? qsTr("This account has no Inbox folder.") : ""))
        entries.push(action("move", qsTr("Move to folder"), "move", Keymap.hint("mail.move"), moveReason))
        entries.push(rows.every(c => c.starred) ? action("unstar", qsTr("Unstar"), "star-fill", Keymap.hint("mail.star")) : action("star", qsTr("Star"), "star", Keymap.hint("mail.star")))
        entries.push(rows.some(c => c.unread) ? action("read", qsTr("Mark as read"), "mark-read", Keymap.hint("mail.toggleRead")) : action("unread", qsTr("Mark as unread"), "mark-unread", Keymap.hint("mail.toggleRead")))
        if (bulk) {
            if (rows.length === 1) entries.push(openWindow())
            // The selection menu (artboard MenuSelection): Clear selection, then Delete. Select
            // unread replaces the selection.
            if (shell.canSelectUnread) entries.push(action("selectUnread", qsTr("Select unread"), "check-square"))
            entries.push(action("clear", qsTr("Clear selection"), "x", "Esc"))
            if (rows.every(c => c.canDelete))
                entries.push({separator:true}, action("delete", qsTr("Delete"), "trash", Keymap.hint("mail.delete"), "", true))
            return entries
        } else {
            entries.push({separator:true})
            if (!windowed) entries.push(openWindow())
            if (first.fromAddress) entries.push(fromSender(first.fromName, first.fromAddress))
            entries.push(action("savePdf", qsTr("Save as PDF"), "download"))
            if (!windowed) entries.push(action("select", qsTr("Select"), "check-square", Keymap.hint("mail.select")))
        }
        entries.push({separator:true})
        entries.push(rows.every(c => c.inSpam)
            ? action("notSpam", qsTr("Not spam"), "inbox", "", rows.some(c => c.inboxId < 0) ? qsTr("This account has no Inbox folder.") : "")
            // Plain text: spam can be undone ("Not spam"), so only Delete is red (artboard MenuThread).
            : action("spam", qsTr("Mark as spam"), "spam", "", rows.some(c => c.spamId < 0) ? qsTr("This account has no Spam folder.") : ""))
        // Permanent deletion needs the provider operation and a confirmation first.
        if (rows.every(c => c.canDelete)) entries.push(action("delete", qsTr("Delete"), "trash", Keymap.hint("mail.delete"), "", true))
        return entries
    }
    // The page's part of a right-click in a mail: Copy for a selection, Copy link address on a
    // link, Select all; then the message's actions.
    function pageItems(page) {
        if (!page) return []
        const entries = []
        if (page.text) entries.push(action("copy", qsTr("Copy"), "copy", "Ctrl C"))
        if (page.link) entries.push(action("copyLink", qsTr("Copy link address"), "link"))
        entries.push(action("selectAll", qsTr("Select all"), "", "Ctrl A"))
        return entries.concat([{separator:true}])
    }
    function messageItems(m) {
        const entries = replies(m.can_reply_all, stack.forwardBlocked(m.id), m.can_reply_list)
        entries.push({separator:true}, action("unreadFrom", qsTr("Mark as unread from here"), "mark-unread"))
        if (m.sender.email) entries.push(fromSender(m.sender.name, m.sender.email))
        entries.push({separator:true},
                     action("details", stack.detailsVisible(m.id) ? qsTr("Hide details") : qsTr("Show details"), "info", Keymap.hint("mail.details")))
        // Only a mail with a design of its own: a plain-text page always has the card's colors
        // (docs/adr/0015), and a formatted mail that paints no ground reads in the theme too.
        if (m.html && !m.plain && stack.reader?.hasDesign(m.id))
            entries.push(action("mailColors", stack.themedFor(m.id) ? qsTr("Show as sent") : qsTr("Match theme"), "image"))
        entries.push(action("savePdf", qsTr("Save as PDF"), "download"))
        if (m.id > 0) entries.push(action("viewOriginal", qsTr("View original"), "code", Keymap.hint("mail.viewOriginal")))
        if (m.message_id) entries.push(action("copyId", qsTr("Copy message ID"), "copy"))
        return entries
    }
    // Save as PDF: the thread, or one of its messages, with the reader's look and image rule.
    function savePdf(thread, message, subject) {
        if (thread < 0 || !stack.reader) return
        const folder = StandardPaths.writableLocation(StandardPaths.DownloadLocation)
        pdfDialog.request = { thread, message, look: stack.look, font: Theme.text.body.font.family,
                              size: Theme.text.body.font.pixelSize, blockRemote: stack.blockRemoteImages,
                              allowed: stack.imagesFrom, once: Object.keys(stack.loadOnce).filter(id => stack.loadOnce[id]).map(Number) }
        pdfDialog.currentFolder = folder
        pdfDialog.selectedFile = stack.reader.pdfSuggestedFileUrl(folder, subject)
        pdfDialog.open()
    }
    function toggleSelection(id) {
        if (id >= 0) shell.threads.toggleChecked(shell.threads.rowOf(id))
    }
    function refreshCurrent() {
        if (current?.id !== shell.currentThread) current = null
        if (shell.currentThread >= 0) MailService.requestThreadMenu(shell.currentThread)
    }
    function dismiss() {
        pending = null
        menu.close()
        picker.close()
    }
    // `bulk`: act on the selection whatever `id` is (the bar, its keys, the palette).
    // `alone`: act on `id` only, also while it is checked.
    // `via`: the path the person took, for the usage count ("shortcut", "toolbar", "palette", "row_swipe"…).
    function request(id, kind, anchor, x, y, keyboard, command, bulk = false, above = false, via = "shortcut", alone = false) {
        if (id < 0) return
        const ids = !alone && (bulk || selected.includes(id)) ? selected.slice() : [id]
        pending = { id, ids, kind, point: anchor ? anchor.mapToItem(actions, x, y) : Qt.point(0, 0),
                    keyboard, command, above, via, alone, data: {} }
        for (const item of ids) MailService.requestThreadMenu(item)
    }
    function showThread(id, anchor, x, y, keyboard, via = "context_menu") {
        request(id, "menu", anchor, x, y, keyboard, "", false, false, via)
    }
    // The keys and the palette act on the selection, but on the thread itself where it is the page.
    readonly property bool onSelection: selected.length > 0 && !shell.readerPaged
    // The thread an action without a target acts on: the last checked one stands for the selection.
    readonly property real target: onSelection ? selected[selected.length - 1] : shell.currentThread
    function preparePalette() {
        dismiss()
        paletteItems = []
        request(target, "palette", null, 0, 0, false, "", onSelection, false, "palette", !onSelection)
    }
    function runCurrent(id, via = "shortcut") { request(target, "action", null, 0, 0, false, id, onSelection, false, via, !onSelection) }
    // The reader's toolbar: the thread it shows, never the selection.
    function runOpen(thread, id) { request(thread, "action", null, 0, 0, false, id, false, false, "toolbar", true) }
    function showOpen(thread, button) { request(thread, "menu", button, 0, button.height, false, "", false, false, "toolbar", true) }
    // The ActionBar's More: the selection menu above the bar, at its right edge.
    function showSelection(bar) {
        request(target, "menu", bar, bar.width, 0, false, "", true, true, "selection_bar")
    }
    Connections {
        target: MailService
        function onThreadMenuReady(id, json) {
            const value = JSON.parse(json)
            const row = value ? Object.assign({}, value, {id}) : null
            if (id === actions.shell.currentThread) actions.current = row
            const req = actions.pending
            if (!req || !req.ids.includes(id)) return
            if (!row) { actions.pending = null; return }
            req.data[id] = row
            if (!req.ids.every(key => req.data[key])) return
            actions.pending = null
            const rows = req.ids.map(key => req.data[key])
            const items = actions.threadItems(rows, req.alone)
            if (req.kind === "palette") {
                actions.paletteItems = items.filter(item => item.id && !item.reason && item.id !== "openWindow")
                return
            }
            actions.messageTarget = null
            actions.targets = rows
            actions.alone = req.alone
            if (req.kind === "menu") {
                actions.menuThread = req.id
                actions.fromBar = req.above
                actions.menuVia = req.via
                actions.show(items, req.point, req.keyboard, req.above)
            } else {
                const match = items.find(a => a.id === req.command || (actions.eitherOf[req.command] ?? []).includes(a.id))
                if (match?.reason) actions.shell.refuse(match)
                else if (match) actions.run(match.id, req.via)
            }
        }
    }
    function showMessage(m, anchor, x, y, keyboard, page) {
        pending = null
        fromBar = false
        menuVia = "context_menu"
        messageTarget = m
        pageTarget = page
        messageThread = shell.currentThread
        targets = []
        show(pageItems(page).concat(messageItems(m)), anchor.mapToItem(actions, x, y), keyboard)
    }
    function show(items, point, keyboard, above = false) {
        while (menu.count) menu.removeItem(menu.itemAt(menu.count - 1))
        for (const entry of items) {
            const item = entry.separator ? divider.createObject(menu.contentItem)
                : entry.title ? heading.createObject(menu.contentItem, {text: entry.title})
                : choice.createObject(menu.contentItem, {entry})
            menu.addItem(item)
        }
        menu.popup(actions, point.x, point.y)
        if (above) {
            menu.x = point.x - menu.width
            menu.y = point.y - menu.height - Theme.space2
        }
        if (keyboard && menu.navigable().length) menu.makeCurrent(menu.navigable()[0])
    }
    function sourceFolder(c) {
        if (!shell.threads.searching) {
            if (shell.folder) return c.folders.find(f => f.name === shell.folder)?.id ?? -1
            const active = c.folders.find(f => f.role === shell.mailbox && f.current)
            if (active) return active.id
        }
        return c.inInbox ? c.inboxId : -1
    }
    function move(rows, destination) {
        for (const c of rows) MailService.moveThread(c.id, destination, sourceFolder(c))
    }
    // The action is the selection's: its rows leave together.
    function onChecked(rows) { return !alone && selected.length > 0 && rows.every(row => selected.includes(row.id)) }
    // The usage count of each action (docs/adr/0026); the others count nothing.
    readonly property var features: ({reply: "reply", replyAll: "reply_all", replyList: "reply_all", forward: "forward",
        forwardAttached: "forward", archive: "archive", delete: "delete", inbox: "move", move: "move", spam: "spam",
        notSpam: "spam", star: "star", unstar: "star", read: "mark_read", unread: "mark_read", fromSender: "search"})
    function run(id, via = "context_menu") {
        const m = messageTarget, rows = targets, c = rows[0]
        if (m && messageThread !== shell.currentThread) return
        // An action uses the thread; a menu that closes with no choice does not.
        if (m || rows.some(row => row.id === shell.currentThread)) shell.readerUsed()
        if (features[id]) Analytics.count(features[id], via)
        switch (id) {
        case "reply": case "replyAll": case "replyList": case "forward": shell.compose.open(id, m ? m.id : c.newest); return
        case "forwardAttached": shell.compose.forwardAsAttachment(m ? m.id : c.newest); return
        case "mailColors": stack.toggleMailColors(m.id); return
        case "details": stack.toggleDetails(m.id); return
        case "savePdf": savePdf(m ? messageThread : c.id, m ? m.id : -1, m ? shell.thread?.subject ?? "" : c.subject); return
        case "viewOriginal": stack.originalRequested(m.id); return
        case "copyId": stack.copyMessageId(m.id); return
        case "copy": stack.copyText(pageTarget.text); return
        case "copyLink": stack.copyText(pageTarget.link); return
        case "selectAll": pageTarget.selectAll(); return
        case "unreadFrom": shell.stopAutoRead(messageThread); MailService.markUnreadFrom(messageThread, m.id); return
        case "fromSender": shell.searchSender(m ? m.sender.email : c.fromAddress); return
        case "move": picker.rows = rows.slice(); picker.bulk = onChecked(rows); picker.query = ""; picker.open(); picker.input.forceActiveFocus(); return
        case "openWindow": shell.openThreadWindow(c.id); return
        case "select": toggleSelection(c.id); return
        case "selectUnread": shell.selectUnread(); return
        case "clear": shell.threads.clearChecked(); return
        }
        // On the selection, the rows that leave go together (ActionBar README "Motion").
        if (onChecked(rows) && ["archive", "delete", "inbox"].includes(id)) {
            shell.removeTogether(rows, id)
            return
        }
        for (const row of rows) {
            switch (id) {
            case "archive": shell.threads.archive(row.id); break
            case "delete": shell.threads.trash(row.id); break
            case "spam": case "notSpam": case "inbox":
                if (id === "spam") move([row], row.spamId)
                else MailService.moveThread(row.id, row.inboxId, row.inSpam ? row.spamId : row.inTrash ? row.trashId : sourceFolder(row))
                break
            case "star": case "unstar": MailService.setStarred(row.id, id === "star"); break
            case "read": case "unread": shell.stopAutoRead(row.id); MailService.setUnread(row.id, id === "unread"); break
            }
        }
        const ids = rows.map(row => row.id)
        if (id === "archive") shell.offerUnarchive(ids)
        if (["archive", "delete", "spam", "notSpam", "inbox"].includes(id)) moved(ids)
    }
    Menu {
        id: menu
        objectName: "readerContextMenu"
    }
    FileDialog {
        id: pdfDialog
        objectName: "pdfDialog"
        property var request: null
        title: qsTr("Save as PDF")
        fileMode: FileDialog.SaveFile
        defaultSuffix: "pdf"
        nameFilters: [qsTr("PDF documents (*.pdf)")]
        onAccepted: {
            if (request && stack.reader) stack.reader.savePdf(JSON.stringify(Object.assign({ file: selectedFile.toString() }, request)))
        }
    }
    Connections {
        target: actions.stack?.reader ?? null
        function onPdfSaved(ok, detail) {
            if (ok) {
                actions.stack.toast({ message: qsTr("Saved as PDF"), action: qsTr("Show in folder") },
                                    () => actions.stack.folderRequested(detail))
            } else if (detail === "notDownloaded") {
                actions.stack.toast({ message: qsTr("Hyperbox has not downloaded every message yet, try again in a moment"), tone: "error" }, null)
            } else {
                actions.stack.toast({ message: qsTr("Hyperbox could not save the PDF"), tone: "error" }, null)
            }
        }
    }
    Component { id: divider; MenuSeparator {} }
    Component { id: heading; MenuText {} }
    Component {
        id: choice
        MenuItem {
            required property var entry
            text: entry.label
            icon.name: entry.icon
            kbd: entry.kbd
            reason: entry.reason
            enabled: !reason
            danger: entry.danger
            onTriggered: actions.run(entry.id, actions.menuVia)
        }
    }
    CommandPalette {
        id: picker
        objectName: "movePicker"
        property var rows: []
        property bool bulk: false
        title: qsTr("Move to folder")
        prefix: qsTr("Move to")
        placeholder: qsTr("Folder name")
        groups: {
            if (!rows.length) return []
            const c = rows[0]
            const matching = c.folders.filter(f => f.name.toLowerCase().includes(query.trim().toLowerCase()))
            const ordinary = matching.filter(f => f.role !== "trash" && f.role !== "spam")
                .sort((a, b) => a.name.localeCompare(b.name))
            const special = matching.filter(f => f.role === "spam" || f.role === "trash")
            function entry(f) {
                return {label: f.name, icon: f.role === "trash" || f.role === "spam" ? f.role : "folder",
                        folderId: f.id, current: rows.every(r => r.folders.some(d => d.id === f.id && d.current))}
            }
            return [{title:c.accountName, items:ordinary.map(entry)}, {title:qsTr("Spam and Trash"), items:special.map(entry)}]
                .filter(g => g.items.length)
        }
        shortcutLink: true
        onShortcutsRequested: { close(); shell.openShortcutSheet("palette") }
        onActivated: item => {
            if (bulk)
                actions.shell.removeTogether(rows, "move", item.folderId, item.label)
            else {
                actions.move(rows, item.folderId)
                actions.moved(rows.map(r => r.id))
            }
        }
    }
}
