import QtCore
import QtQuick
import QtQml.Models
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// The messages of the open thread as cards: plain text in QML, HTML mail in its own page
// (docs/adr/0007) with its remote images (or, with `blockRemoteImages`, blocked until the user
// allows them), and attachments that open and save. Put it in a ReaderPane; it keeps the pane's 6 px gap between cards.
ColumnLayout {
    id: root

    // ThreadReader's messages (view::MessageView), oldest first.
    property var messages: []
    property real accountId: -1
    // Who answers for the thread's server, in "Gmail asked Hyperbox to wait." (the account name
    // for IMAP).
    property string provider: "Gmail"
    property bool gravatar: false
    property bool companyLogos: false
    property string senderFaces: "initials"
    property ThreadReader reader
    // The reader's scrolling page: mail pages exist only near its visible part.
    property Flickable flickable
    // The thread's account is offline: its files cannot download now.
    property bool offline: false
    // The person's own messages on their way in this thread (SendTracker.outgoingFor): each is an
    // OutgoingCard after the messages older than it, and `sends` is the tracker they come from.
    property var outgoing: []
    property Item sends: null
    // The outgoing cards made, oldest first.
    property var outgoingCards: []
    // An outgoing card was made: the send's motion takes it before its first frame.
    signal outgoingCardAdded(real outbox, Item card)
    // A failed card's note: Try again, Edit (the composition goes back to its box), and the
    // account's page for a sign-in or an approval.
    signal sendRetryRequested(real outbox)
    signal sendEditRequested(real outbox)
    signal accountRequested(real account)
    onOutgoingChanged: rebuild()
    function outgoingCard(outbox) { return outgoingCards.find(card => card.outbox === outbox) ?? null }
    // The outgoing card that stands for message `id`: its pending id, or its copy's id once the
    // copy synced.
    function outgoingOf(id) {
        if (id === -1) return null
        return outgoingCards.find(card => card.messageId === id || card.target === id) ?? null
    }
    // A message of the thread (view::MessageView), or of an outgoing card: the preview of its
    // pending id, its copy's view for the copy's id.
    function messageOf(id) {
        if (byId[id]) return byId[id]
        const card = outgoingOf(id)
        if (!card) return null
        return id === card.messageId ? card.view : card.copy ?? card.view
    }
    function showSender(anchor, message) { senderPopup.show(anchor, message) }
    // Cards and HTML show without motion (a compact window: the page push is the motion).
    property bool instantMotion: false
    // One file tile per row: a compact window, or a reader window (ReaderWindow) as narrow.
    property bool narrowFiles: Window.width < Theme.widthMedium
    // Remote images wait until the user allows them. Off by default (owner decision 2026-11-11);
    // Settings › Accounts sets it.
    property bool blockRemoteImages: false
    // While blocked: domains and addresses (MessageView.images_from) whose remote images always
    // load; kept in the settings.
    property var imagesFrom: []

    // A short sentence for a toast.
    signal notice(string text)
    signal copied(string text)
    // Which messages show in full, by id (AppShell.openMessages); a click on a collapsed one asks.
    property var openMessages: ({})
    MessageBodies {
        id: messageBodies
        reader: root.reader
        flickable: root.flickable
        liveCards: root.liveCards
        openMessages: root.openMessages
        byId: root.byId
        offline: root.offline
        visible: root.visible
        firstId: root.firstId
    }
    // For the tests.
    readonly property alias failedBodies: messageBodies.failedBodies
    function requestExpandedBodies(allowWarm = false) { messageBodies.requestExpandedBodies(allowWarm) }

    signal expandClicked(real id)
    signal collapseClicked(real id)

    // The reply box: it joins the card of the message it answers (`replyMessage`). After
    // Esc, `replyLine` ({ message, to, text, mode }) shows as a 40 px draft line in that card.
    // The items live here, outside the cards, so a card that goes never takes them with it.
    readonly property InlineReply replyEditor: InlineReply {
        joined: true
        Layout.fillWidth: true
        // ComposeFlow turns on files for a reply that has its account. Pop out moves the reply to
        // the sheet.
        canAttach: false
        canForward: true
        quoteMissing: root.offline && root.messageOf(root.replyMessage)?.loading === true
        forwardOffline: root.forwardBlocked(root.replyMessage) !== ""
        below: root.replyMessage < 0 || !root.flickable ? 0
            : root.replyTop + height - root.flickable.contentY - root.flickable.height
    }
    // The box's place on the reader's page. mapToItem is not tracked: this follows each item the box
    // is in.
    readonly property real replyTop: {
        let y = 0
        for (let item = replyMessage < 0 ? null : replyEditor; item && item !== flickable?.contentItem; item = item.parent) y += item.y
        return y
    }
    // The page follows the caret of the reply, above the row with Send: 12 px around its line.
    function showCaret() {
        const editor = replyEditor.editor
        if (!editor.activeFocus || revealMotion.running || revealFollow.running) return
        const line = editor.mapToItem(flickable.contentItem, editor.cursorRectangle)
        const over = line.y - 12 - flickable.contentY
        const under = line.y + line.height + 12 - (flickable.contentY + flickable.height - replyEditor.foot.height)
        if (under > 0) flickable.contentY += Math.min(under, over)
        else if (over < 0) flickable.contentY = Math.max(flickable.originY, flickable.contentY + over)
    }
    Connections {
        target: root.replyEditor.editor
        function onCursorRectangleChanged() { Qt.callLater(root.showCaret) }
    }
    // Forward needs the body and its files (old-mail.md Part 2): offline without the body, it
    // waits for the network. The reason, or "" when Forward works.
    function forwardBlocked(id) {
        return offline && messageOf(id)?.loading === true ? qsTr("Connect to the internet to forward this message.") : ""
    }
    readonly property ReplyDraftLine draftLine: ReplyDraftLine {
        joined: true
        Layout.fillWidth: true
        to: root.replyLine?.to ?? []
        mode: root.replyLine?.mode ?? "reply"
        text: root.replyLine?.text ?? ""
        // Never "Saved in 2 min": a clock ahead of this one says "just now".
        saved: root.replyLine?.saved > 0
            ? qsTr("Saved %1").arg(Format.displayTime(Math.min(root.replyLine.saved, Math.floor((Format.now ?? Format.clockMs) / 1000)))) : ""
        onClicked: root.replyLineOpened()
        onDiscardClicked: root.replyLineDiscarded()
    }
    property real replyMessage: -1
    property var replyLine: null
    // Settings › Compose › Default reply is Reply all: the cards' key hints swap.
    property bool replyAllFirst: false
    signal replyLineOpened()
    signal replyLineDiscarded()
    // A draft card's Edit draft and Discard (artboard ThreadDraft, step card): `message` is its
    // view::MessageView.
    signal draftEditRequested(var message)
    signal draftDiscardRequested(var message)
    // Esc in the box with its card open: the card closes the box first.
    signal replyCloseRequested()
    readonly property bool replyFocus: replyEditor.showFocus
    // The message that R, Shift R and F answer: the one with keyboard focus, else the newest. Your
    // own message on its way is its copy once synced, else its pending id.
    function keyTarget() {
        for (let item = root.Window.activeFocusItem; item; item = item.parent) {
            if (item.messageStackCard === true) return item.messageId
            if (item.outgoingCard === true) return item.target
        }
        const newest = items.length ? items[items.length - 1] : null
        if (newest?.kind === "outgoing") return outgoingOf(newest.messageId)?.target ?? newest.messageId
        return messages.length ? messages[messages.length - 1].id : -1
    }
    // The kit card of message `id`, also of an outgoing card.
    function cardOf(id) {
        for (const card of liveCards)
            if (card.messageId === id) return card
        return outgoingOf(id)?.card ?? null
    }
    function focusReplyButton(id) { cardOf(id)?.focusReplyButton() }
    // The text selected in message `id`'s page, to `done` ("" for none): a reply quotes it alone.
    function selectionIn(id, done) {
        const body = cardOf(id)?.bodyItem
        if (body && body.selection) body.selection(done)
        else done("")
    }
    // The forwarded message's sender and date, for its card in the reply box.
    function forwardedOf(id) {
        const m = messageOf(id)
        return m ? [m.from, Format.mailTime(m.date)].filter(Boolean).join(" · ") : ""
    }
    // The box opened: the reader scrolls in the same motion, only as far as needed to show the
    // whole box, with at least 64 px of the message above it; a box taller than the reader puts
    // its top 64 px under the reader top, or higher to show the folded quote's "•••" (a draft with
    // a long text). A box already in view does not scroll.
    signal replyRevealed()
    // Reply on a collapsed message expands it; the box opens in the same motion.
    onReplyMessageChanged: {
        // An outgoing card opens itself, and its copy is no card of the reader's state.
        if (replyMessage < 0 || outgoingOf(replyMessage)) return
        if (openMessages[replyMessage] !== true) expandClicked(replyMessage)
    }
    function revealReply() {
        const target = replyRevealTarget()
        if (target < 0) return
        replyRevealed()
        revealMotion.stop()
        if (instantMotion || Theme.motionScale === 0) {
            flickable.contentY = target
        } else {
            revealMotion.to = target
            revealMotion.start()
        }
    }
    // The contentY that shows the whole box (revealReply), or -1 when the box shows. A send's
    // unfold moves the page there itself, with a glide.
    function replyRevealTarget() {
        const card = cardOf(replyMessage)
        const f = flickable
        if (!card || !f) return -1
        const top = card.mapToItem(f.contentItem, 0, 0).y
        const bottom = top + card.finalHeight
        const boxTop = bottom - card.replyTarget
        const viewTop = f.contentY
        if (boxTop >= viewTop && bottom <= viewTop + f.height) return -1
        let target = Math.max(f.originY, Math.min(bottom - f.height, boxTop - 64))
        const fold = replyEditor.quoteFold
        if (fold.visible) {
            const foldBottom = bottom - replyEditor.height + fold.mapToItem(replyEditor, 0, fold.height).y + 12
            // The row with Send lies over the box's part at the reader's bottom.
            const covered = replyEditor.foot.height
            if (foldBottom + covered > target + f.height) target = Math.min(bottom - f.height, foldBottom + covered - f.height)
        }
        return target
    }
    // A box that opens with its thread (Undo of Send and archive brings both back) opens while
    // the cards above it still take their heights: for a moment, each growth of the content
    // reveals it again.
    function followReply() {
        revealReply()
        revealFollow.restart()
    }
    Timer { id: revealFollow; interval: 800 }
    Connections {
        target: root.flickable
        enabled: revealFollow.running
        function onContentHeightChanged() { Qt.callLater(root.revealReply) }
        function onMovementStarted() { revealFollow.stop() }
    }
    NumberAnimation {
        id: revealMotion
        target: root.flickable
        property: "contentY"
        duration: Theme.duration.slow * Theme.motionScale
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
    }
    // "View original" of a message (AppShell.openOriginal).
    signal originalRequested(real message)
    // `page`: from a right-click in a mail page, its part of the menu (HtmlBody.contextRequested).
    signal messageMenuRequested(var message, Item anchor, real x, real y, bool keyboard, var page)
    signal composeRequested(string kind, real message)
    // A key showed or hid a message's details.
    signal detailsKeyUsed()
    signal senderSearchRequested(string address)
    signal senderComposeRequested(string address)
    property bool menusOpen: false
    readonly property bool senderOpen: senderPopup.visible
    property ReaderState history
    property var localDetails: ({})
    readonly property var expandedDetails: history ? (history.current?.details ?? {}) : localDetails
    function setDetails(id, visible) {
        if (history) history.setChoice("details", id, visible)
        else localDetails = copyWith(localDetails, id, visible)
    }
    function detailsVisible(id) { return expandedDetails[id] === true || (!byId[id] && outgoingOf(id)?.detailsShown === true) }
    // An outgoing card keeps its own details: the reader's state never holds a pending id.
    function toggleDetails(id) {
        const outgoing = byId[id] ? null : outgoingOf(id)
        if (outgoing) return outgoing.toggleDetails()
        if (!byId[id]) return
        if (!openMessages[id]) expandClicked(id)
        setDetails(id, !detailsVisible(id))
    }
    // The focused card wins. Otherwise the newest open message is the reader's keyboard target.
    function contextId() {
        for (let item = root.Window.activeFocusItem; item; item = item.parent) {
            if (item.messageStackCard === true) return item.messageId
            if (item.outgoingCard === true) return item.target
        }
        for (let i = messages.length - 1; i >= 0; --i)
            if (openMessages[messages[i].id]) return messages[i].id
        return -1
    }
    KeyAction {
        action: "mail.details"
        enabled: root.visible && !root.menusOpen && !senderPopup.visible && root.messages.length > 0
                 && root.Window.activeFocusItem?.cursorPosition === undefined
        onActivated: {
            root.detailsKeyUsed()
            root.toggleDetails(root.contextId())
        }
    }
    KeyAction {
        action: "mail.viewOriginal"
        enabled: root.visible && !root.menusOpen && !senderPopup.visible && root.contextId() > 0
                 && root.Window.activeFocusItem?.cursorPosition === undefined
        onActivated: root.originalRequested(root.contextId())
    }
    // The cards closed last keep their page, so a close and a reopen keep the selection and the
    // loaded images. Only the last three stay: a page holds its layout and its images.
    property var keptBodies: []
    readonly property int keptBodyCount: 3
    // How long a page that moved far from the visible part keeps its layout.
    property int farLife: 10000
    function bodyClosed(id, closed) {
        const rest = keptBodies.filter(kept => kept !== id)
        keptBodies = closed ? rest.concat([id]).slice(-keptBodyCount) : rest
        if (!closed) preparedBodies = preparedBodies.filter(prepared => prepared !== id)
    }
    // Collapsed messages that may open next (under the pointer, with the keyboard focus, the
    // newest unread one) load their page hidden, so a click shows it in the next frame at its
    // final height, with no skeleton. A page holds its layout and its images, so at most
    // `preparedPages` stay, the oldest goes first, and all go after `preparedLife` without a
    // click. 0 turns it off (Settings › Advanced).
    property int preparedPages: 2
    property var preparedBodies: []

    // The page pool: pages off their cards, on a hidden shelf at the reader's page width. A page
    // made for the newest message of the thread likely next (`prepareThread`: a neighbor read
    // ahead, the row under the pointer) and the page of the thread you left wait here; an HtmlBody
    // with the same document takes one, so the open shows the page in the next frame. Each is a
    // laid-out page with its images: at most `preparedPages` prepared pages and `keptPages` pages
    // of the thread you left stay, the oldest of each kind goes first. The page you leave never
    // pushes out the one prepared for where you go.
    property real pageWidth: 0
    readonly property int keptPages: 1
    // [{ message, page, prepared }], oldest first.
    property var shelfPages: []
    // The newest message of the thread that opens now (`pin`): its prepared page stays while the
    // new neighbors are prepared, until its card takes it.
    property real pinnedMessage: -1
    function pin(thread) {
        const json = reader ? reader.newestPage(thread) : ""
        pinnedMessage = json ? JSON.parse(json).message : -1
    }
    readonly property Item pageShelf: shelf
    Item {
        id: shelf
        width: root.pageWidth
        height: 1
        clip: true
        opacity: 0
    }
    // Every page of the stack is made here: a page keeps the context it was made in, and this one
    // outlives the cards.
    readonly property Component pageComponent: Component {
        MailPage {
            id: made
            textZoom: root.textZoom
            onReleased: root.dropShelved(made)
        }
    }
    // The app gives memory back (every window hidden for a while, the system short of memory): a
    // page on the shelf goes with its drawing and textures; the next open makes it again.
    function dropShelved(page) {
        const pending = Object.keys(pendingPages).find(id => pendingPages[id] === page)
        if (pending !== undefined) return forgetPending(Number(pending))
        if (!shelfPages.some(e => e.page === page)) return
        shelfPages = shelfPages.filter(e => e.page !== page)
        page.destroy()
    }
    // The reader's text zoom (Hyperbox UI "Reader zoom"): one of `zoomSteps`, for every page.
    property real textZoom: 1
    readonly property var zoomSteps: [0.9, 1, 1.1, 1.25, 1.5, 1.75, 2]
    // The step nearest to `zoom`, by ratio.
    function nearestZoom(zoom) {
        return zoomSteps.reduce((best, s) => Math.abs(Math.log(s / zoom)) < Math.abs(Math.log(best / zoom)) ? s : best)
    }
    // The step `steps` away from the current one, within the list.
    function stepZoom(steps) {
        const at = zoomSteps.indexOf(nearestZoom(textZoom))
        return zoomSteps[Math.max(0, Math.min(zoomSteps.length - 1, at + steps))]
    }
    // The page for `document`, laid out or still laying out (a long newsletter takes half a second
    // on the layout thread): the body waits for it rather than laying the same document out again.
    function takePage(message, document) {
        if (message < -1) {
            const page = pendingPages[message]
            if (!page || page.html !== document) return null
            pendingPages = without(pendingPages, message)
            return page
        }
        const entry = shelfPages.find(e => e.message === message && e.page.html === document && !e.page.failed)
        if (!entry) return null
        shelfPages = shelfPages.filter(e => e !== entry)
        return entry.page
    }
    function givePage(message, page, prepared) {
        if (message < -1) return keepPending(message, page)
        if (preparedPages <= 0 || page.failed) return page.destroy()
        // Off its card: its inputs no longer follow the body that showed it.
        for (const name of ["html", "images", "instant", "knownHeight"]) page[name] = page[name]
        // No body fetches for a page on the shelf: its image requests wait for the next one.
        page.listenForImages(false)
        page.parent = shelf
        page.width = page.width
        shelfPages = shelfPages.filter(e => {
            if (e.message !== message) return true
            e.page.destroy()
            return false
        }).concat([{ message, page, prepared: prepared === true }])
        for (const [kind, most] of [[true, preparedPages], [false, keptPages]]) {
            const ofKind = shelfPages.filter(e => e.prepared === kind && e.message !== pinnedMessage)
            const extra = ofKind.slice(0, Math.max(0, ofKind.length - most))
            for (const e of extra) e.page.destroy()
            shelfPages = shelfPages.filter(e => !extra.includes(e))
        }
    }
    // The pages a thread read ahead wants: its newest message, with the document its card will ask.
    property var preparing: ({})
    function prepareThread(thread) {
        if (preparedPages <= 0 || pageWidth <= 0 || !reader) return
        const json = reader.newestPage(thread)
        if (!json) return
        const newest = JSON.parse(json)
        const message = newest.message
        // As the card asks it (MessageStack htmlBody): a plain-text page runs into the card padding.
        const inset = cardInset()
        if (newest.plain && inset === 0) return
        const look = newest.plain ? root.look + ";--hb-bleed:" + inset + "px" : root.look
        const request = { message, plain: newest.plain, images: !root.blockRemoteImages, look, themed: root.themedFor(message) }
        preparing = Object.assign({}, preparing, { [message]: request })
        const document = reader.html(message, request.images, request.look, request.themed)
        if (document) shelve(request, document)
    }
    function shelve(request, document) {
        const next = Object.assign({}, preparing)
        delete next[request.message]
        preparing = next
        if (shelfPages.some(e => e.message === request.message && e.page.html === document)) return
        if (Array.from(liveCards).some(card => card.messageId === request.message)) return
        const width = pageWidth + (request.plain ? cardInset() : 0)
        // Over several frames, never in one with the reader's motion.
        const made = pageComponent.incubateObject(shelf, { html: document, width,
            images: request.images,
            knownHeight: PageHeights.height(request.message + "/" + Math.round(pageWidth) + (request.images ? "/images" : "")) },
            Qt.Asynchronous)
        const shelveMade = () => givePage(request.message, made.object, true)
        if (made.status === Component.Ready) shelveMade()
        else made.onStatusChanged = status => { if (status === Component.Ready) shelveMade() }
    }
    Connections {
        target: root.reader
        function onHtmlReady(message, images, look, themed, document) {
            const pending = root.pendingAsks[message]
            if (pending && pending.images === images && pending.look === look && pending.themed === themed && document)
                root.makePending(pending, document)
            const request = root.preparing[message]
            if (request && request.images === images && request.look === look && request.themed === themed && document)
                root.shelve(request, document)
        }
        function onOutboxPreviewed(outbox, json) {
            const r = root.sends?.recordOf(outbox) ?? null
            const answer = JSON.parse(json)
            if (r && r.mode === "now" && root.sends.isReply(r.kind) && answer.view) root.preparePending(answer.view)
        }
    }
    // The pages of your own messages on their way, by pending id: each is laid out at the reader's
    // width as soon as its preview comes, so its card has its final height in its first frame.
    // One page per send, outside every quota of the shelf, also with no prepared pages; it goes
    // with its send.
    property var pendingPages: ({})
    // The pending pages that wait for their document, by pending id.
    property var pendingAsks: ({})
    function without(object, key) {
        const copy = Object.assign({}, object)
        delete copy[key]
        return copy
    }
    function preparePending(view) {
        const message = view.id
        const inset = cardInset()
        const width = pageWidth > 0 ? pageWidth : root.width - 2 * inset
        // With no card on screen, the reader's width is not known: the card lays its page out.
        if (!reader || message > -2 || pendingPages[message] || inset === 0 || width <= 0) return
        const images = !root.blockRemoteImages || root.imagesFrom.includes(view.images_from)
        const look = view.plain ? root.look + ";--hb-bleed:" + inset + "px" : root.look
        const request = { message, images, look, themed: root.themedFor(message), width: width + (view.plain ? inset : 0) }
        pendingAsks = copyWith(pendingAsks, message, request)
        const document = reader.html(message, images, look, request.themed)
        if (document) makePending(request, document)
    }
    function makePending(request, document) {
        if (pendingAsks[request.message] !== request) return
        pendingAsks = without(pendingAsks, request.message)
        // Over several frames, never in one with the reader's motion.
        const made = pageComponent.incubateObject(shelf, { html: document, width: request.width, images: request.images },
            Qt.Asynchronous)
        const keep = () => keepPending(request.message, made.object)
        if (made.status === Component.Ready) keep()
        else made.onStatusChanged = status => { if (status === Component.Ready) keep() }
    }
    // A pending page made, or back from its card: it waits on the shelf while its send lives.
    function keepPending(message, page) {
        if (page.failed || !sends?.recordOf(-message - 1)) return page.destroy()
        // Off its card: its inputs no longer follow the body that showed it.
        for (const name of ["html", "images", "instant", "knownHeight"]) page[name] = page[name]
        page.listenForImages(false)
        page.parent = shelf
        page.width = page.width
        const old = pendingPages[message]
        if (old && old !== page) old.destroy()
        pendingPages = copyWith(pendingPages, message, page)
    }
    function forgetPending(message) {
        pendingAsks = without(pendingAsks, message)
        const page = pendingPages[message]
        if (!page) return
        pendingPages = without(pendingPages, message)
        page.destroy()
    }
    // The height of the page that waits for the card of `message`, 0 when it is not laid out yet.
    function pendingHeight(message) {
        const page = pendingPages[message]
        return page?.measured ? page.pageHeight : 0
    }
    // A send went: its page goes too.
    Connections {
        target: root.sends
        function onRevisionChanged() {
            for (const id of Object.keys(root.pendingPages).concat(Object.keys(root.pendingAsks)))
                if (!root.sends.recordOf(-Number(id) - 1)) root.forgetPending(Number(id))
        }
    }
    // The card padding a plain-text page runs into (MessageCard.inset), from a card on screen.
    function cardInset() {
        for (const card of liveCards) return card.inset
        return 0
    }
    readonly property int preparedLife: 30000
    function prepareBody(id) {
        if (preparedPages <= 0 || openMessages[id] === true || keptBodies.includes(id) || flickable?.moving) return
        // Only a card near the visible part has a page (HtmlBody.near); a row from a fold
        // downloads its body only when you open it (R11).
        if (!Array.from(liveCards).some(card => card.messageId === id && card.kept && !card.unfoldedRow)) return
        preparedBodies = preparedBodies.filter(prepared => prepared !== id).concat([id]).slice(-preparedPages)
        preparedRelease.restart()
    }
    function prepareLikely() {
        for (let i = messages.length - 1; i >= 0; --i) {
            const id = messages[i].id
            if (planUnread.has(id) && openMessages[id] !== true) {
                prepareBody(id)
                return
            }
        }
    }
    onPreparedPagesChanged: preparedBodies = preparedPages > 0 ? preparedBodies.slice(-preparedPages) : []
    Timer {
        id: preparedRelease
        interval: root.preparedLife
        onTriggered: root.preparedBodies = []
    }
    Timer {
        id: likelySettle
        interval: 400
        onTriggered: {
            if (root.flickable?.moving) restart()
            else root.prepareLikely()
        }
    }

    function copyText(text) {
        if (!text) return
        clipboard.text = text
        clipboard.selectAll()
        clipboard.copy()
        clipboard.clear()
    }
    function copyMessageId(id) {
        const header = messageOf(id)?.message_id
        if (!header) return
        copyText("<" + header + ">")
        copied(qsTr("Message ID copied."))
    }
    TextEdit {
        id: clipboard
        visible: false
        textFormat: TextEdit.PlainText
    }
    SenderPopover {
        id: senderPopup
        scroller: root.flickable
        onCopyAddress: { root.copyText(address); root.copied(qsTr("Address copied.")) }
        onCompose: root.senderComposeRequested(address)
        onSearch: root.senderSearchRequested(address)
    }
    // A link or an opened file, for the desktop (Qt.openUrlExternally).
    signal openUrl(url link)
    // A mailto: link in a mail: Hyperbox writes the message itself.
    signal mailtoRequested(url link)
    // "Open in calendar" on an invitation card.
    signal calendarRequested()
    // A toast over the reader ({ message, action, tone }); `action` runs on its action.
    signal toast(var options, var action)
    // A file that is here, for the desktop (the portal): its default app, or with `ask` the
    // app chooser ("Open with"). A saved file, shown selected in the file manager.
    signal launchRequested(url file, bool ask)
    signal folderRequested(url file)

    // Per thread: messages whose images load this time ("Show images").
    property var loadOnce: ({})

    spacing: 6 // .hb-reader__scroll gap

    Settings {
        location: AppInfo.settingsFile
        category: "privacy"
        property alias imagesFrom: root.imagesFrom
    }

    ListModel { id: cards }
    // Every card of the stack, also the rows shown from a fold.
    readonly property var liveCards: new Set()
    property var byId: ({})
    // Addresses that send for several people in this thread (notifications@github.com): their
    // photo is the relay's, the same for everyone, so these people show their own initial.
    property var relays: new Set()
    function photoEmail(message) {
        const email = message?.sender?.email ?? ""
        return relays.has(email) ? "" : email
    }
    readonly property real firstId: messages.length > 0 ? messages[0].id : -1

    onMessagesChanged: {
        const map = {}
        const names = new Map()
        for (const m of messages) {
            map[m.id] = m
            const email = m.sender?.email ?? ""
            if (!names.has(email)) names.set(email, new Set())
            names.get(email).add(m.from)
        }
        relays = new Set([...names].filter(([email, from]) => email && from.size > 1).map(([email]) => email))
        byId = map
        Qt.callLater(messageAttachments.lookupFiles)
        rebuild()
    }
    // reading.md R11: a long thread folds its read middle into ThreadFold rows. The plan
    // is ReaderState's for this visit (FoldRule); without a ReaderState every message shows.
    readonly property var plan: history ? history.plan : null
    readonly property var planUnread: new Set(plan?.unread ?? [])
    readonly property var planRows: new Set(plan?.rows ?? [])
    onPlanChanged: rebuild()
    // The stack, in thread order: { kind: "message" | "fold", key, messageId, foldIds }. Null while
    // the plan and the messages do not match yet (one changes before the other).
    function stackItems() {
        if (!messages.length) return []
        const message = id => ({ kind: "message", key: "m" + id, messageId: id, foldIds: "" })
        if (!history) return withOutgoing(messages.map(m => message(m.id)))
        if (!plan) return null
        const planned = new Set()
        const items = plan.items.map(item => {
            if (item.kind !== "fold") {
                planned.add(item.id)
                return message(item.id)
            }
            item.ids.forEach(id => planned.add(id))
            return { kind: "fold", key: "f" + item.ids[0] + "-" + item.ids.length + "-" + item.ids[item.ids.length - 1],
                     messageId: -1, foldIds: JSON.stringify(item.ids) }
        })
        if (planned.size !== messages.length || messages.some(m => !planned.has(m.id))) return null
        return withOutgoing(items)
    }
    // Each outgoing card after the items older than it (`at`: when it left, ms), before any newer
    // message.
    function withOutgoing(stacked) {
        const out = stacked.slice()
        for (const o of outgoing.slice().sort((a, b) => a.at - b.at)) {
            let at = out.length
            while (at > 0 && out[at - 1].kind === "message" && (byId[out[at - 1].messageId]?.date ?? 0) * 1000 > o.at) at--
            out.splice(at, 0, { kind: "outgoing", key: o.key, messageId: o.messageId, foldIds: "" })
        }
        return out
    }
    // The newest item that is a message of the thread, not your own on its way: the reader's anchor.
    function newestOf() {
        for (let i = cards.count - 1; i >= 0; i--)
            if (cards.get(i).kind !== "outgoing") return cardItems.itemAt(i)
        return null
    }
    property var items: []
    // The stack is items[firstCard…]: a new thread makes its newest cards in the first frame and
    // the older ones above them over the next frames (the pane follows the newest card, so
    // nothing on the screen moves). Made all at once, 29 cards took 70 ms on real mail. One
    // collapsed card takes about 1.8 ms (release, real mail): 6 per frame gave 12 frames over
    // 16.7 ms on a thread of 100 unread messages, 1 per frame doubled the time to make them all,
    // 3 per frame gave 20% more time in long frames on J/K. A reload (read, starred) keeps the
    // cards and only updates their data, so open cards keep their page.
    function rebuild() {
        const next = stackItems()
        if (next === null) return
        items = next
        const index = new Map(items.map((item, i) => [item.key, i]))
        const keys = Array.from({ length: cards.count }, (_, i) => cards.get(i).key)
        if (!keys.some(key => index.has(key))) {
            cards.clear()
            firstCard = Math.max(0, items.length - firstFrameCards)
        } else {
            // The same thread changed (a message came, went, or joined a fold): only the cards
            // that changed go or come, so open cards keep their page and the pane keeps its
            // place (it holds a card).
            for (let i = keys.length - 1; i >= 0; i--) if (!index.has(keys[i])) cards.remove(i)
            firstCard = index.get(cards.get(0).key)
        }
        for (let i = firstCard; i < items.length; i++)
            if (i - firstCard >= cards.count || cards.get(i - firstCard).key !== items[i].key) cards.insert(i - firstCard, items[i])
        newestCard = newestOf()
        olderCards.running = firstCard > 0
    }
    property int firstCard: 0
    readonly property int firstFrameCards: 12
    FrameAnimation {
        id: olderCards
        onTriggered: {
            const from = Math.max(0, root.firstCard - 2)
            for (let i = root.firstCard - 1; i >= from; i--) cards.insert(0, root.items[i])
            root.firstCard = from
            running = from > 0
        }
    }
    // A new thread: "Show images" was for the last one.
    onFirstIdChanged: {
        loadOnce = {}
        localDetails = {}
        senderPopup.close()
        // Its newest unread message is prepared once the reader is still.
        if (preparedPages > 0) likelySettle.restart()
    }

    // The card's look for HTML mail that is only text (html::document): theme colors, the body
    // font and the quote label, as CSS custom properties. A theme change reloads the pages.
    readonly property string look: {
        const rgb = c => `rgb(${Math.round(c.r * 255)} ${Math.round(c.g * 255)} ${Math.round(c.b * 255)} / ${c.a})`
        const quoted = text => `"${text.replace(/["\\]/g, "\\$&")}"`
        const body = Theme.text.body
        return [
            `--hb-surface:${rgb(Theme.surfaceCard)}`, `--hb-fg:${rgb(Theme.fg)}`, `--hb-muted:${rgb(Theme.fgMuted)}`, `--hb-subtle:${rgb(Theme.fgSubtle)}`,
            `--hb-link:${rgb(Theme.accent)}`, `--hb-quote:${rgb(Theme.controlOff)}`, `--hb-hover:${rgb(Theme.surfaceCardHover)}`, `--hb-pressed:${rgb(Theme.surfaceCardPressed)}`,
            `--hb-font:${quoted(body.font.family)}, sans-serif`, `--hb-size:${body.font.pixelSize}px`,
            `--hb-line:${body.lineHeight}px`, `--hb-scheme:${Theme.current.endsWith("dark") ? "dark" : "light"}`,
            `--hb-show:${quoted(qsTr("… Show quoted text"))}`
        ].join(";")
    }

    property bool matchHtmlMail: true
    property real activeThreadId: -1
    property var mailColorOverrides: ({})
    onActiveThreadIdChanged: {
        mailColorOverrides = ({})
        keptBodies = []
        preparedBodies = []
    }
    onMatchHtmlMailChanged: mailColorOverrides = ({})
    function themedFor(messageId) {
        return mailColorOverrides[messageId] ?? matchHtmlMail
    }
    function toggleMailColors(messageId) {
        mailColorOverrides = copyWith(mailColorOverrides, messageId, !themedFor(messageId))
    }

    function copyWith(object, key, value) {
        const copy = Object.assign({}, object)
        copy[key] = value
        return copy
    }
    function link(url) {
        const scheme = url.toString().split(":")[0].toLowerCase()
        if (scheme === "mailto") root.mailtoRequested(url)
        else if (["http", "https"].includes(scheme)) root.openUrl(url)
    }
    function allowImagesFrom(who) {
        if (who !== "" && !root.imagesFrom.includes(who)) root.imagesFrom = root.imagesFrom.concat([who])
    }

    MessageAttachments {
        id: messageAttachments
        stack: root
        messages: root.messages
        offline: root.offline
    }
    // The files of the outgoing cards' copies act through the stack's attachments.
    readonly property alias attachmentActions: messageAttachments
    // For AppShell and the tests.
    readonly property alias previewer: messageAttachments.previewer
    readonly property alias saveDialog: messageAttachments.saveDialog
    readonly property alias folderDialog: messageAttachments.folderDialog
    readonly property alias fileMenu: messageAttachments.fileMenu
    function fileState(message, part) { return messageAttachments.fileState(message, part) }
    function preview(message, index) { messageAttachments.preview(message, index) }
    function save(message, part, name, target) { messageAttachments.save(message, part, name, target) }
    function saveAllTo(message, folder) { messageAttachments.saveAllTo(message, folder) }
    function folderOf(file) { return messageAttachments.folderOf(file) }

    // Brings an item of the reader into view at once (no animation): the tile focus returns to.
    function revealItem(item) {
        const f = root.flickable
        if (!f || !item) return
        const top = item.mapToItem(f.contentItem, 0, 0).y
        if (top < f.contentY) f.contentY = top - 12
        else if (top + item.height > f.contentY + f.height) f.contentY = top + item.height - f.height + 12
    }

    // Each card is a block of the pane (ReaderPane.places).
    readonly property bool holdsBlocks: true
    // The card of the newest message, which an opened thread shows (ReaderPane.anchor).
    property Item newestCard: null
    // The card, fold or row (in a fold's block) at `y` of the flickable's content, or the first
    // one below it.
    function itemAt(y) {
        if (!flickable || cardItems.count === 0) return null
        const top = y - root.mapToItem(flickable.contentItem, 0, 0).y
        let low = 0
        let high = cardItems.count - 1
        while (low < high) {
            const mid = (low + high) >> 1
            const item = cardItems.itemAt(mid)
            if (item.y + item.height > top) high = mid
            else low = mid + 1
        }
        const item = cardItems.itemAt(low)
        return item.rowAt ? item.rowAt(top - item.y) : item
    }
    Repeater {
        id: cardItems
        model: cards
        onItemAdded: (index, item) => {
            if (item.outgoingCard === true) {
                root.outgoingCards = root.outgoingCards.concat([item])
                root.outgoingCardAdded(item.outbox, item)
                return
            }
            if (index === cards.count - 1 || root.newestOf() === item) root.newestCard = item
        }
        onItemRemoved: (index, item) => {
            if (item === root.newestCard) root.newestCard = null
            if (item.outgoingCard === true) root.outgoingCards = root.outgoingCards.filter(card => card !== item)
        }
        delegate: DelegateChooser {
            role: "kind"
            DelegateChoice { roleValue: "message"; delegate: cardComponent }
            DelegateChoice { roleValue: "fold"; delegate: foldGroup }
            DelegateChoice { roleValue: "outgoing"; delegate: outgoingComponent }
        }
    }
    Component {
        id: outgoingComponent
        OutgoingCard { stack: root }
    }

    // One message: a card in the stack, or a row shown from a fold.
    Component {
        id: cardComponent
        MessageCard {
            id: card
            instantMotion: root.instantMotion

            required property real messageId
            required property int index
            readonly property bool messageStackCard: true
            // The rows of a fold's block, when this card is one of them.
            readonly property Item rows: parent?.foldRows === true ? parent : null
            // A row shown from a fold, on this visit or an earlier one (R11): its body waits until
            // you open it.
            readonly property bool unfoldedRow: rows !== null || root.planRows.has(messageId)
            Component.onCompleted: {
                root.liveCards.add(card)
                kept = near
            }
            Component.onDestruction: root.liveCards.delete(card)
            readonly property var message: root.byId[messageId] ?? null
            readonly property bool images: message !== null && (!root.blockRemoteImages
                || root.loadOnce[messageId] === true || root.imagesFrom.includes(message.images_from))
            function viewportTop() {
                const f = root.flickable
                return f ? card.mapToItem(f.contentItem, 0, 0).y - f.contentY : 0
            }
            // A card of the stack follows the scroll itself. A row asks its block, which works out
            // the rows that show once for all of them (Show all can make hundreds).
            readonly property real stackTop: {
                if (!root.flickable || rows) return 0
                card.y; root.y // mapToItem does not track layout changes
                return viewportTop()
            }
            readonly property bool inViewport: !root.flickable || (rows ? index >= rows.shownFrom && index < rows.shownTo
                : stackTop < root.flickable.height && stackTop + height > 0)
            readonly property bool near: !root.flickable || (rows ? index >= rows.nearFrom && index < rows.nearTo
                : stackTop < 2 * root.flickable.height && stackTop + height > -root.flickable.height)
            onInViewportChanged: messageBodies.viewportChanged()
            // The page and the photo go only when the card stays far for `farLife`. `near` can
            // read false for one layout pass while the reader keeps its place (cards above get
            // their new y before ReaderPane.keep() moves the page), and a card that opens above
            // pushes this one far until it closes: a view made again loads its page cold, and the
            // reader showed the placeholder, then an empty frame, then the page.
            property bool kept: false
            onNearChanged: {
                if (near) {
                    farDrop.stop()
                    kept = true
                } else {
                    farDrop.restart()
                }
            }
            Timer {
                id: farDrop
                interval: root.farLife
                onTriggered: if (!card.near) card.kept = false
            }
            // The rows of the step that empties a fold show their words only after the fold's
            // went out, all together, so the second row never shows before the first.
            contentItem.opacity: rows ? rows.firstFade : 1
            // A step's rows come in while its block grows (FoldBlock rows.reveal). Rows past the
            // reader's end are not read each frame.
            opacity: rows && rows.growing && index <= rows.shownTo ? rows.reveal(index, y, height) : 1

            Layout.fillWidth: true
            viewport: root.flickable
            visible: message !== null
            collapsed: root.openMessages[messageId] !== true
            keepBody: root.keptBodies.includes(messageId) || root.preparedBodies.includes(messageId)
            // A short rest, so a pointer that passes over the cards prepares none of them.
            Timer {
                interval: 80
                running: card.mayOpen && root.preparedPages > 0
                onTriggered: root.prepareBody(card.messageId)
            }
            // Not while the card is made: its first `collapsed` is no close, and a page kept for it
            // would load hidden for a message nobody opened.
            onCollapsedChanged: if (ready) root.bodyClosed(messageId, collapsed)
            unread: root.planUnread.has(messageId)
            from: message ? message.from : ""
            photoSource: senderPhoto.source
            SenderPhoto {
                id: senderPhoto
                accountId: root.accountId
                email: card.kept ? root.photoEmail(card.message) : ""
                gravatar: root.gravatar
                companyLogos: root.companyLogos
                faces: root.senderFaces
            }
            email: message ? message.to_line : ""
            draft: message?.draft === true
            time: !message ? "" : draft ? qsTr("Saved %1").arg(Format.displayTime(message.date)) : Format.displayTime(message.date)
            exactTime: message ? Format.exactTime(message.date) : ""
            starred: message?.starred ?? false
            snippet: message ? message.snippet : ""
            attachments: message ? message.attachments.map(a => messageAttachments.tileOf(messageId, a)) : []
            narrowFiles: root.narrowFiles
            readonly property bool imagesBlocked: !!message && message.html && message.remote_content && !images
            // The invitation card over the body, and the blocked images banner.
            notice: message && !message.loading ? notices : imagesBlocked ? imagesNotice : null
            // A body not here yet (old-mail.md R2–R6): the snippet and a line about it.
            readonly property string bodyFailure: message?.loading
                ? (root.offline ? "offline" : messageBodies.failedBodies[messageId] ?? "") : ""
            bodyState: !message?.loading ? "" : bodyFailure || "downloading"
            bodyProvider: root.provider
            bodyRetryAt: messageBodies.bodyWaits[messageId] ?? 0
            onBodyRetryClicked: messageBodies.retryBody(messageId)
            // Every body, plain text too, is a page in the card's padding (docs/adr/0015); a wide
            // page is scaled to fit (HtmlBody).
            bodyComponent: !message || message.loading ? null : message.html ? htmlBody : message.body.length === 0 ? noText : null

            details: message && root.detailsVisible(messageId) ? detailPanel : null
            onDetailsClicked: root.toggleDetails(messageId)
            onSenderClicked: anchor => senderPopup.show(anchor, message)
            onMoreClicked: anchor => root.messageMenuRequested(message, anchor, 0, anchor.height, anchor.visualFocus, null)
            onContextRequested: (anchor, x, y, keyboard) => root.messageMenuRequested(message, anchor, x, y, keyboard, null)
            canReplyAll: message?.can_reply_all === true
            replyAllFirst: root.replyAllFirst
            onReplyClicked: root.composeRequested("reply", messageId)
            onReplyAllClicked: root.composeRequested("replyAll", messageId)
            onEditDraftClicked: root.draftEditRequested(message)
            onDiscardDraftClicked: root.draftDiscardRequested(message)
            replying: messageId === root.replyMessage
            replyFocus: replying && root.replyFocus
            reply: collapsed ? null : replying ? root.replyEditor
                : root.replyLine?.message === messageId ? root.draftLine : null
            onReplyChanged: if (reply === root.replyEditor) Qt.callLater(root.followReply)
            onExpandClicked: {
                messageBodies.priorityMessage = messageId
                root.expandClicked(messageId)
            }
            onCollapseClicked: {
                if (replying) root.replyCloseRequested()
                if (root.detailsVisible(messageId))
                    root.setDetails(messageId, false)
                root.collapseClicked(messageId)
            }
            onLinkActivated: link => root.link(link)
            onAttachmentPreviewClicked: i => messageAttachments.preview(messageId, i)
            onAttachmentDownloadClicked: i => messageAttachments.saveFile(messageId, message.attachments[i])
            onAttachmentRetryClicked: i => messageAttachments.retry(messageId, message.attachments[i])
            onAttachmentShowClicked: i => messageAttachments.showInFolder(messageId, message.attachments[i].part)
            onAttachmentOpenInAppRequested: i => messageAttachments.openFile(messageId, message.attachments[i])
            onAttachmentMenuRequested: (i, anchor, x, y, keyboard) => messageAttachments.fileMenu.show(messageId, i, anchor, x, y, keyboard)
            onSaveAllClicked: messageAttachments.saveAll(messageId)
            onAttachmentCopyRequested: i => messageAttachments.copyFile(messageId, message.attachments[i])
            onAttachmentDragStarted: i => messageAttachments.fetchFile(messageId, message.attachments[i], "fetch")

            Component {
                id: detailPanel
                MessageDetails {
                    id: info
                    readonly property var msg: card.message
                    property var expanded: ({})
                    // A message on its way has no bytes on the server yet.
                    canViewOriginal: card.messageId > 0
                    onViewOriginalClicked: root.originalRequested(card.messageId)
                    canCopyId: !!msg?.message_id
                    function people(label, addresses) {
                        const shown = expanded[label] ? addresses.length : Math.min(addresses.length, 3)
                        return { label, value: addresses.slice(0, shown), more: addresses.length - shown,
                                 copy: true, full: addresses.map(a => a.email).join(", ") }
                    }
                    rows: {
                        if (!msg) return []
                        const output = []
                        if (msg.sender) output.push(people(qsTr("From"), [msg.sender]))
                        if (msg.to?.length) output.push(people(qsTr("To"), msg.to))
                        if (msg.cc?.length) output.push(people(qsTr("Cc"), msg.cc))
                        if (msg.bcc?.length) output.push(people(qsTr("Bcc"), msg.bcc))
                        if (msg.date) {
                            const date = new Date(msg.date * 1000)
                            output.push({ label: qsTr("Date"), value: qsTr("%1 at %2").arg(date.toLocaleDateString(Format.locale, Locale.LongFormat)).arg(date.toLocaleTimeString(Format.locale, Locale.ShortFormat)) })
                        }
                        if (msg.account_name) output.push({ label: qsTr("In"), value: [msg.account_name, (msg.folders ?? []).join(", ")].filter(Boolean).join(" · ") })
                        return output
                    }
                    onCopyClicked: label => root.copyText(rows.find(row => row.label === label)?.full)
                    onMoreClicked: label => expanded = root.copyWith(expanded, label, true)
                    onCopyIdClicked: root.copyMessageId(card.messageId)
                }
            }

            Component {
                id: notices
                ColumnLayout {
                    id: noticeColumn
                    readonly property Item messageCard: card
                    readonly property bool shown: invitation.shown || card.imagesBlocked
                    spacing: card.bodyGap
                    InvitationView {
                        id: invitation
                        Layout.fillWidth: true
                        // .inv: 18 px to the body under it.
                        Layout.bottomMargin: 18 - noticeColumn.messageCard.bodyGap
                        visible: shown
                        messageId: noticeColumn.messageCard.messageId ?? -1
                        accountId: root.accountId
                        offline: root.offline
                        onLinkActivated: link => root.link(link)
                        onOpenCalendarRequested: root.calendarRequested()
                    }
                    Loader {
                        Layout.fillWidth: true
                        active: card.imagesBlocked
                        visible: active
                        sourceComponent: imagesNotice
                    }
                }
            }
            Component {
                id: imagesNotice
                Banner {
                    icon: "image"
                    text: qsTr("Remote images are blocked.")
                    action: qsTr("Show images")
                    // No "Always from" for a sender without an address.
                    secondaryAction: card.message && card.message.images_from !== ""
                        ? qsTr("Always from %1").arg(card.message.images_from) : ""
                    onActionClicked: root.loadOnce = root.copyWith(root.loadOnce, card.messageId, true)
                    onSecondaryActionClicked: root.allowImagesFrom(card.message.images_from)
                }
            }
            // A message with no text at all (reading.md R9).
            Component {
                id: noText
                Label {
                    style: Theme.text.body
                    color: Theme.fgMuted
                    text: qsTr("This message has no text.")
                }
            }
            Component {
                id: htmlBody
                HtmlBody {
                    instant: root.instantMotion
                    textZoom: root.textZoom
                    reader: root.reader
                    messageId: card.message?.html && !card.message.loading ? card.messageId : -1
                    look: root.look
                    themed: root.themedFor(card.messageId)
                    images: card.images
                    plain: card.message?.plain ?? false
                    // A plain-text diff box scrolls up to the card edge (.hb-plain__diff).
                    bleed: plain ? card.inset : 0
                    near: card.kept
                    // A responsive page has a different height at each width, and remote images
                    // change it. The saved height (also after a restart) opens the card at once to
                    // the page's final height.
                    readonly property string heightKey: card.messageId + "/" + Math.round(width) + (card.images ? "/images" : "")
                    knownHeight: (PageHeights.revision, PageHeights.height(heightKey))
                    bytes: card.message ? card.message.size : 0
                    pool: root
                    onWidthChanged: if (width > 0 && !plain) root.pageWidth = width
                    onContextRequested: (anchor, x, y, page) => root.messageMenuRequested(card.message, anchor, x, y, false, page)
                    // The heights file keeps the store's messages only.
                    onMeasured: height => { if (card.messageId >= 0) PageHeights.remember(heightKey, height) }
                    onLinkActivated: url => root.link(url)
                    onReadingKey: event => root.flickable?.readingKey?.(event)
                }
            }
        }
    }

    // Rows shown from a fold, in its blocks; rule 5 (the reader never jumps) for each step: the
    // reader holds `fold` (the fold group) where it is.
    signal unfolded(Item fold)

    // A fold (ThreadFold README): the fold row over its place in the stack, and under it the
    // block of rows each step showed, the newest step first. A step's block grows from height 0
    // directly under the fold and fades in, as one block, and the cards below move down with it.
    // Nothing above the fold moves: its top is the scroll anchor. The step that empties the fold
    // starts its block at the fold's height, so its first row takes the fold's place while the
    // fold crossfades into it.
    Component {
        id: foldGroup
        Item {
            id: group

            required property string foldIds
            readonly property var ids: JSON.parse(foldIds)
            // The newest `shown` of `ids` are rows; the rest are folded.
            property int shown: 0
            readonly property int hidden: ids.length - shown
            readonly property bool instant: root.instantMotion || Theme.motionScale === 0
            // What the fold says. It keeps its last count and names while it fades out.
            property int foldCount: 0
            property var foldSenders: []
            function describe() {
                if (hidden <= 0) return
                foldCount = hidden
                const senders = []
                for (const id of ids.slice(0, hidden)) {
                    const m = root.byId[id]
                    if (m && !senders.some(s => s.name === m.from)) senders.push({ name: m.from, email: root.photoEmail(m) })
                }
                foldSenders = senders
            }
            onHiddenChanged: describe()
            // What the fold and the rows that show in the reader have at their end (ReaderPane.places).
            function trails() {
                const list = fold.visible ? fold.trails() : []
                for (let i = 0; i < blockItems.count; i++) {
                    const block = blockItems.itemAt(i)
                    for (const row of block.shownRows()) {
                        const top = row.mapToItem(group, 0, 0).y
                        for (const t of row.trails()) list.push({ item: t.item, x: t.x, y: top + t.y, height: t.height })
                    }
                }
                return list
            }
            // The row at `y` of the group, or the group (its fold).
            function rowAt(y) {
                for (let i = 0; i < blockItems.count; i++) {
                    const block = blockItems.itemAt(i)
                    const top = block.mapToItem(group, 0, 0).y
                    if (y >= top && y < top + block.height) return block.rowAt(y - top) ?? group
                }
                return group
            }
            Component.onCompleted: {
                // Rows you showed earlier in this visit (the stack was made again).
                const unfolded = root.history?.current?.unfolded ?? {}
                let n = 0
                while (n < ids.length && unfolded[ids[ids.length - 1 - n]]) n++
                shown = n
                describe()
                if (n > 0) blocks.append({ first: ids.length - n, count: n, last: hidden === 0, from: 0, animate: false })
            }

            Layout.fillWidth: true
            implicitHeight: column.implicitHeight

            // The step that empties the fold crossfades it into the first new row, inside
            // duration-base. The fold goes out over the first `handOver` of it; the block (the row
            // surfaces) fades in from the first frame; the rows' words wait for the fold's to go,
            // then come in fast over the rest (the entrance curve). So two texts never share the
            // place, and the focus ring is around an empty row for one frame at most.
            readonly property real handOver: 0.2
            readonly property int foldOutTime: Math.round(Theme.duration.base * handOver)
            readonly property int wordsInTime: Theme.duration.base - foldOutTime

            // Shows the next `step` (or every) folded message as rows under the fold.
            function unfold(all) {
                if (hidden <= 0) return
                const count = all || !fold.partial ? hidden : fold.step
                const first = hidden - count
                const last = count === hidden
                const focused = fold.button.activeFocus || fold.showAllButton.activeFocus
                const keyboard = fold.button.visualFocus || fold.showAllButton.visualFocus
                const f = root.flickable
                // A fold out of view (focus left on it, then a scroll) comes into view first: the
                // step shows where the person can see it.
                const at = () => f ? group.mapToItem(f.contentItem, 0, 0).y - f.contentY : 0
                if (f && (at() + fold.height < 0 || at() > f.height)) root.revealItem(fold)
                // The fold's top on screen, before anything moves.
                const top = at()
                root.unfolded(group)
                root.history?.unfold(ids.slice(first, hidden))
                shown += count
                blocks.insert(0, { first: first, count: count, last: last, from: last ? fold.height : 0, animate: !instant })
                const block = blockItems.itemAt(0)
                // A step during the last one's motion: only the new block scrolls the reader.
                for (let i = 1; i < blockItems.count; i++) blockItems.itemAt(i).scrollBy = 0
                // One exception to the anchor: a fold in the reader's bottom 64 px scrolls only so far
                // that the first new row shows, in the same motion.
                let scrollBy = 0
                if (f && top > f.height - 64)
                    scrollBy = Math.max(0, (last ? top : top + fold.height + 6) + block.rowHeight - f.height)
                block.start(scrollBy, last && focused && keyboard)
                if (last) {
                    guard.restart()
                    if (instant) fold.opacity = 0
                    else foldOut.start()
                    if (focused) block.focusFirst(keyboard ? Qt.TabFocusReason : Qt.MouseFocusReason)
                }
                fold.button.Accessible.announce(last ? qsTr("All %1 messages shown.").arg(count)
                    : qsTr("%1 messages shown. %2 are still folded.").arg(count).arg(fold.countText.replace("\u00a0", " ")))
            }

            ThreadFold {
                id: fold
                anchors { left: parent.left; right: parent.right; top: parent.top }
                z: 1
                visible: group.hidden > 0 || opacity > 0
                enabled: group.hidden > 0
                count: group.foldCount
                senders: group.foldSenders.map(s => s.name)
                photos: [face0.source, face1.source, face2.source]
                onUnfoldClicked: group.unfold(false)
                onUnfoldAllClicked: group.unfold(true)
            }
            SenderPhoto { id: face0; accountId: root.accountId; email: group.foldSenders[0]?.email ?? ""; gravatar: root.gravatar; companyLogos: root.companyLogos; faces: root.senderFaces }
            SenderPhoto { id: face1; accountId: root.accountId; email: group.foldSenders[1]?.email ?? ""; gravatar: root.gravatar; companyLogos: root.companyLogos; faces: root.senderFaces }
            SenderPhoto { id: face2; accountId: root.accountId; email: group.foldSenders[2]?.email ?? ""; gravatar: root.gravatar; companyLogos: root.companyLogos; faces: root.senderFaces }
            NumberAnimation {
                id: foldOut
                target: fold
                property: "opacity"
                to: 0
                duration: group.foldOutTime * Theme.motionScale
                easing.type: Easing.BezierSpline
                easing.bezierCurve: Theme.easing.standard
            }
            // A double click on the fold that empties it does not open the row in its place.
            MouseArea {
                anchors.fill: fold
                z: 2
                enabled: guard.running
                visible: enabled
                acceptedButtons: Qt.AllButtons
            }
            Timer {
                id: guard
                interval: Qt.styleHints.mouseDoubleClickInterval
            }

            ListModel { id: blocks }
            ColumnLayout {
                id: column
                anchors { left: parent.left; right: parent.right; top: parent.top }
                spacing: 0
                // The fold's place; the fold draws over it.
                Item {
                    Layout.fillWidth: true
                    implicitHeight: fold.implicitHeight
                    visible: group.hidden > 0
                }
                Repeater {
                    id: blockItems
                    model: blocks
                    delegate: foldBlock
                }
            }

            Component {
                id: foldBlock
                Item {
                    id: block

                    required property int first
                    required property int count
                    // This step emptied the fold: no gap above, the first row in the fold's place.
                    required property bool last
                    // The height it starts from: the fold's, when it takes the fold's place.
                    required property real from
                    required property bool animate
                    readonly property int pad: last ? 0 : 6
                    // The motion, 0 … 1: the height grows with it, so one eased value drives the
                    // block, the cards below it and the reader's scroll.
                    property real progress: 1
                    property real fade: 1
                    property real firstFade: 1
                    // While rows are still being made, the height they will take.
                    property real planned: 0
                    readonly property real rowHeight: rowItems.count > 0 ? rowItems.itemAt(0).implicitHeight : 0
                    readonly property real full: pad + Math.max(rows.implicitHeight, planned)
                    property bool handoff: false

                    Layout.fillWidth: true
                    implicitHeight: Math.round(from + (full - from) * progress)

                    function make(n) {
                        const end = Math.min(count, rowModel.count + n)
                        for (let i = rowModel.count; i < end; i++) rowModel.append({ messageId: group.ids[first + i] })
                    }
                    // The row at `y` of the block, or the first one below it.
                    function rowAt(y) {
                        const top = rows.mapToItem(block, 0, 0).y
                        return rowItems.itemAt(firstRow(row => top + row.y + row.height > y))
                    }
                    // The first row for which `test(row)` holds, or the count: the rows are in order.
                    function firstRow(test) {
                        let low = 0
                        let high = rowItems.count
                        while (low < high) {
                            const mid = (low + high) >> 1
                            if (test(rowItems.itemAt(mid))) high = mid
                            else low = mid + 1
                        }
                        return low
                    }
                    // The rows in the reader, and near it (a reader's height above and below), as
                    // index ranges [from, to): worked out here once, not by each row.
                    readonly property var span: {
                        const f = root.flickable
                        if (!f) return [0, count, 0, count]
                        root.y; group.y; block.y; rows.implicitHeight // mapToItem and the rows' places are not tracked
                        const top = rows.mapToItem(f.contentItem, 0, 0).y - f.contentY
                        const after = at => firstRow(row => row.y + row.height > at)
                        const before = at => firstRow(row => row.y >= at)
                        return [after(-top), before(f.height - top), after(-top - f.height), before(2 * f.height - top)]
                    }
                    readonly property int shownFrom: span[0]
                    readonly property int shownTo: span[1]
                    function shownRows() {
                        const list = []
                        for (let i = shownFrom; i < Math.min(shownTo, rowItems.count); i++) list.push(rowItems.itemAt(i))
                        return list
                    }
                    readonly property int nearFrom: span[2]
                    readonly property int nearTo: span[3]
                    // The rows that can show in the reader are made at once; the rest over the next
                    // frames (Show all on 300 messages). Each is a collapsed card of the same height.
                    Component.onCompleted: {
                        const f = root.flickable
                        make(f ? Math.max(1, Math.ceil((f.height - Math.max(0, group.mapToItem(f, 0, 0).y)) / 65) + 1) : count)
                        if (rowModel.count < count) {
                            planned = count * rowHeight + (count - 1) * rows.spacing
                            making.running = true
                        }
                    }
                    // At most 1.5 ms of each frame (a third of a 240 Hz frame), and one row at least.
                    FrameAnimation {
                        id: making
                        onTriggered: {
                            const start = Clock.micros()
                            do block.make(1)
                            while (rowModel.count < block.count && Clock.micros() - start < 1500)
                            if (rowModel.count < block.count) return
                            running = false
                            block.planned = 0
                        }
                    }

                    // The step's scroll so far: it adds to the page's own moves (ReaderPane keeps
                    // its place when a card above grows), never sets a place.
                    property real scrollDone: 0
                    property real scrollBy: 0
                    function start(by, ring) {
                        const f = root.flickable
                        scrollDone = 0
                        scrollBy = by
                        handoff = ring
                        if (!animate) {
                            if (f && by > 0) f.contentY += by
                            return
                        }
                        progress = 0
                        fade = 0
                        firstFade = last ? 0 : 1
                        grow.start()
                    }
                    // The page grows after the layout runs, later in the same frame: the scroll is
                    // set again then, or the reader would clamp it to the old page height.
                    function scroll() {
                        const f = root.flickable
                        if (scrollBy <= 0 || !f) return
                        // The person took the page during the motion: it is theirs.
                        if (f.dragging || f.flicking) {
                            scrollBy = 0
                            return
                        }
                        // A part the page's end held back is owed, and moves when the page grows.
                        // In whole pixels: the Flickable rounds contentY when the page height
                        // changes, and that move is not counted, so fractions would add up.
                        const before = f.contentY
                        f.contentY = Math.round(before + scrollBy * progress - scrollDone)
                        scrollDone += f.contentY - before
                        // The motion ended and the page holds it: later changes of the page (a card
                        // that opens) are not this step's.
                        if (progress === 1 && scrollDone >= scrollBy - 0.5) scrollBy = 0
                    }
                    onProgressChanged: scroll()
                    Connections {
                        target: block.scrollBy > 0 ? root.flickable : null
                        function onContentHeightChanged() { block.scroll() }
                    }
                    // The app moves the focus here, under a pointer that did not move: no tooltip.
                    function focusFirst(reason) { rowItems.itemAt(0)?.focusHeader(reason, true) }

                    ParallelAnimation {
                        id: grow
                        NumberAnimation {
                            target: block; property: "progress"; to: 1
                            duration: Theme.duration.slow * Theme.motionScale
                            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
                        }
                        // The last step is a crossfade with the fold, over duration-base.
                        NumberAnimation {
                            target: block; property: "fade"; to: 1
                            duration: (block.last ? Theme.duration.base : Theme.duration.slow) * Theme.motionScale
                            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
                        }
                        SequentialAnimation {
                            PauseAnimation { duration: (block.last ? group.foldOutTime : 0) * Theme.motionScale }
                            NumberAnimation {
                                target: block; property: "firstFade"; to: 1
                                duration: (block.last ? group.wordsInTime : 0) * Theme.motionScale
                                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
                            }
                        }
                    }

                    // The rows show only inside the block's height while it grows. The clip reaches
                    // past the sides and the top, so card shadows and focus rings stay whole, and
                    // past the bottom by the card shadow as the motion ends.
                    Item {
                        anchors { fill: parent; topMargin: -8; leftMargin: -8; rightMargin: -8; bottomMargin: -3 * block.progress }
                        clip: block.progress < 1
                        // The step that empties the fold crossfades as one; other steps fade by row.
                        opacity: block.last ? block.fade : 1
                        ColumnLayout {
                            id: rows
                            anchors { left: parent.left; right: parent.right; top: parent.top; leftMargin: 8; rightMargin: 8; topMargin: 8 + block.pad }
                            spacing: 6
                            readonly property bool foldRows: true
                            // While a step's block grows, a row comes in as it gets fully inside
                            // the block, so the clip never cuts through a row's words; and the
                            // first rows come in turn, stagger-enter apart, so a long step (Show
                            // all) shows where its rows come from.
                            readonly property bool growing: block.progress < 1 && !block.last
                            readonly property int staggered: 4
                            function reveal(index, y, height) {
                                const inside = Math.max(0, Math.min(1, (block.height - block.pad - y) / Math.max(1, height)))
                                const lead = Math.min(index, staggered) * Theme.duration.staggerEnter
                                const span = Theme.duration.slow - staggered * Theme.duration.staggerEnter
                                const turn = Math.max(0, Math.min(1, (block.fade * Theme.duration.slow - lead) / span))
                                return inside * turn
                            }
                            readonly property real firstFade: block.firstFade
                            readonly property int shownFrom: block.shownFrom
                            readonly property int shownTo: block.shownTo
                            readonly property int nearFrom: block.nearFrom
                            readonly property int nearTo: block.nearTo
                            Repeater {
                                id: rowItems
                                model: ListModel { id: rowModel }
                                delegate: cardComponent
                            }
                        }
                    }
                    // The fold's focus ring becomes the first row's at the same place. While the fold
                    // crossfades into the row, the ring hugs the part of the row that shows.
                    Item {
                        anchors { left: parent.left; right: parent.right; top: parent.top }
                        height: Math.min(block.height, block.rowHeight)
                        visible: block.handoff && block.fade < 1
                        FocusRing { radius: Theme.radiusLg }
                    }
                }
            }
        }
    }
}
