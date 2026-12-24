import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// Your own message while it leaves, at the end of its thread (MessageStack's outgoing items): the
// card of the send's preview, with the send's state in the time slot, the light on its edge and,
// when it did not go, a note with its fix. It is your message: its keys and buttons answer it, and
// once its copy synced they act on the copy, which it covers until it retires off screen.
// It never moves by itself: a send's motion moves `card` and fades this item, holds what it shows
// in `pinned`, and leaves it as it was. At rest a change shows only through the status's
// crossfade, the light's fade and the note's 200 ms fade.
Item {
    id: root

    // The pending id: -(outbox + 1).
    required property real messageId
    required property int index
    // The MessageStack this card is in.
    property Item stack: null

    readonly property Item sends: stack?.sends ?? null
    readonly property real outbox: -messageId - 1
    readonly property var record: sends ? sends.recordOf(outbox) : null
    readonly property bool outgoingCard: true
    readonly property bool messageStackCard: false
    // The message this card is: its copy once the sync named it, else the pending id.
    readonly property real copyId: record ? sends.copyOf(record) : -1
    readonly property real target: copyId >= 0 ? copyId : messageId
    // The preview of the send (view::MessageView), and the copy's view once the thread shows it.
    readonly property var view: record?.preview?.view ?? null
    readonly property var copy: copyId >= 0 && sends ? sends.messageIn(copyId) : null

    readonly property Item card: messageCard
    readonly property Item surface: messageCard.background
    readonly property Item content: messageCard.contentItem
    readonly property bool pageReady: messageCard.pageReady
    // What a send's motion holds while it runs: `status`, `edge` and `banner`.
    property var pinned: ({})
    readonly property string status: pinned.status ?? (record ? sends.statusOf(record) : "")
    readonly property string edge: pinned.edge ?? (record ? sends.edgeOf(record) : "")
    readonly property var banner: "banner" in pinned ? pinned.banner : record ? sends.bannerOf(record) : null

    readonly property bool replying: target === stack.replyMessage || messageId === stack.replyMessage
    onReplyingChanged: if (replying) collapsedHere = false
    property bool collapsedHere: false
    property bool detailsShown: false
    function toggleDetails() {
        collapsedHere = false
        detailsShown = !detailsShown
    }
    // The page's height: the one laid out before the card showed, then each measure. Bound while
    // the card is made, so the card takes it in its first layout, with no motion.
    property real knownHeight: stack.pendingHeight(messageId)
    // A card made at its phase (a revisit) shows its note at once, in its first layout; later notes
    // fade in, and out.
    property bool made: false
    Component.onCompleted: {
        shownBanner = banner
        made = true
    }
    readonly property bool images: view !== null && (!stack.blockRemoteImages || stack.loadOnce[messageId] === true
        || stack.imagesFrom.includes(view.images_from))
    readonly property bool imagesBlocked: !!view && view.html && view.remote_content && !images
    onCopyChanged: if (copy) stack.attachmentActions.lookupMessage(copy)

    Layout.fillWidth: true
    implicitHeight: messageCard.implicitHeight
    visible: view !== null

    // The files: shown only until the copy has each one (the same place and name), then they act
    // on the copy, as on any message.
    readonly property string fileNote: qsTr("This file opens once the message is sent.")
    readonly property var tiles: {
        const files = view?.attachments ?? []
        const copied = copy?.attachments ?? []
        const actions = stack.attachmentActions
        return files.map((file, i) => copied[i]?.name === file.name ? actions.tileOf(copyId, copied[i])
            : { name: file.name, size: Format.size(file.size), kind: actions.kindOf(file), inert: true, note: fileNote })
    }
    // The copy's file `i`, null while the tile is shown only.
    function copiedFile(i) {
        return tiles[i]?.inert === true ? null : copy?.attachments[i] ?? null
    }
    function onCopiedFile(i, act) {
        const file = copiedFile(i)
        if (file) act(file)
        else stack.notice(fileNote)
    }

    // The note of a card that did not go. It stays while it fades out.
    property var shownBanner: banner
    property Item noteItem: null
    onBannerChanged: {
        if (!made) return
        if (banner) {
            if (noteFade.running && noteFade.to === 0) fadeNote(1)
            shownBanner = banner
        } else if (shownBanner) {
            if (noteItem) fadeNote(0)
            else shownBanner = null
        }
    }
    function fadeNote(to) {
        noteFade.stop()
        noteFade.to = to
        noteFade.start()
    }
    OpacityAnimator {
        id: noteFade
        target: root.noteItem
        duration: 200
        onFinished: if (to === 0 && !root.banner) root.shownBanner = null
    }
    readonly property string noteText: {
        const b = shownBanner
        if (!b) return ""
        const provider = stack.provider
        switch (b.kind) {
        case "auth":
            return qsTr("%1 signed you out. Sign in and Hyperbox sends it.").arg(provider)
        case "blocked":
            if (b.reason === "adminConsent")
                return qsTr("Hyperbox cannot send from %1 until you or your admin approve it. Then Hyperbox sends it.").arg(view?.account_name ?? provider)
            if (b.reason === "trustChanged")
                return qsTr("Hyperbox cannot send from %1 until you trust the new certificate of Bridge. Then Hyperbox sends it.").arg(view?.account_name ?? provider)
            return qsTr("%1 does not take mail from Hyperbox now. Hyperbox kept the message in the Outbox.").arg(provider)
        case "recipient":
            if (b.address)
                return qsTr("%1 could not deliver to %2. Hyperbox kept the message in the Outbox.").arg(provider).arg(b.address)
            return qsTr("%1 rejected the message. Hyperbox kept it in the Outbox.").arg(provider)
        case "rejected":
            return qsTr("%1 rejected the message. Hyperbox kept it in the Outbox.").arg(provider)
        case "tooLarge":
            return qsTr("The message is too large for %1. Hyperbox kept it in the Outbox.").arg(provider)
        default:
            return qsTr("Hyperbox could not send the message. It is in the Outbox.")
        }
    }
    // A sign-in or an approval waits for the person: the account's page has the fix. A message that
    // is too large goes only after an edit. Anything else can go again now.
    readonly property string noteFix: {
        const b = shownBanner
        if (!b) return ""
        if (b.kind === "auth") return "account"
        if (b.kind === "blocked" && b.waits) return "account"
        if (b.kind === "tooLarge") return "edit"
        return "retry"
    }
    function fix() {
        if (noteFix === "account") stack.accountRequested(shownBanner.account)
        else if (noteFix === "edit") stack.sendEditRequested(outbox)
        else stack.sendRetryRequested(outbox)
    }

    // Until the copy is known, the menu acts on this card only: the page's text, Forward, the
    // details and the Message-ID. Then the message's own menu acts on the copy.
    readonly property alias menu: menu
    function showMenu(anchor, x, y, keyboard, page) {
        if (copy) {
            stack.messageMenuRequested(copy, anchor, x, y, keyboard, page)
            return
        }
        menu.page = page
        if (keyboard) menu.popupFromKeyboard(anchor)
        else menu.popup(anchor, x, y)
    }

    MessageCard {
        id: messageCard
        anchors { left: parent.left; right: parent.right }
        instantMotion: root.stack.instantMotion
        viewport: root.stack.flickable
        collapsed: root.collapsedHere
        keepBody: true
        from: root.view?.from ?? ""
        photoSource: senderPhoto.source
        SenderPhoto {
            id: senderPhoto
            accountId: root.stack.accountId
            email: root.view ? root.stack.photoEmail(root.view) : ""
            gravatar: root.stack.gravatar
            companyLogos: root.stack.companyLogos
            faces: root.stack.senderFaces
        }
        email: root.view?.to_line ?? ""
        time: root.view ? Format.displayTime(root.view.date) : ""
        exactTime: root.view ? Format.exactTime(root.view.date) : ""
        sendStatus: root.status
        sendTime: root.record?.sentDate ?? 0
        // The plane holds still while a shell carries the card: its bob starts at the landing.
        sendCapped: root.pinned.carried === true
        edge: root.edge
        starred: root.copy?.starred ?? false
        snippet: (root.copy ?? root.view)?.snippet ?? ""
        attachments: root.tiles
        narrowFiles: root.Window.width < Theme.widthMedium
        notice: root.shownBanner || root.imagesBlocked ? notices : null
        bodyComponent: !root.view ? null : root.view.html ? htmlBody : root.view.body.length === 0 ? noText : null
        details: root.detailsShown ? detailPanel : null
        canReplyAll: (root.copy ?? root.view)?.can_reply_all === true
        replyAllFirst: root.stack.replyAllFirst
        replying: root.replying
        replyFocus: replying && root.stack.replyFocus
        reply: collapsed ? null : replying ? root.stack.replyEditor
            : root.stack.replyLine?.message === root.target || root.stack.replyLine?.message === root.messageId ? root.stack.draftLine : null
        onReplyChanged: if (reply === root.stack.replyEditor) Qt.callLater(root.stack.followReply)

        onExpandClicked: root.collapsedHere = false
        onCollapseClicked: {
            if (replying) root.stack.replyCloseRequested()
            root.detailsShown = false
            root.collapsedHere = true
        }
        onDetailsClicked: root.toggleDetails()
        onSenderClicked: anchor => root.stack.showSender(anchor, root.copy ?? root.view)
        onMoreClicked: anchor => root.showMenu(anchor, 0, anchor.height, anchor.visualFocus, null)
        onContextRequested: (anchor, x, y, keyboard) => root.showMenu(anchor, x, y, keyboard, null)
        onReplyClicked: root.stack.composeRequested("reply", root.target)
        onReplyAllClicked: root.stack.composeRequested("replyAll", root.target)
        onLinkActivated: link => root.stack.link(link)
        onAttachmentPreviewClicked: i => root.onCopiedFile(i, () => root.stack.attachmentActions.preview(root.copyId, i))
        onAttachmentDownloadClicked: i => root.onCopiedFile(i, file => root.stack.attachmentActions.saveFile(root.copyId, file))
        onAttachmentRetryClicked: i => root.onCopiedFile(i, file => root.stack.attachmentActions.retry(root.copyId, file))
        onAttachmentShowClicked: i => root.onCopiedFile(i, file => root.stack.attachmentActions.showInFolder(root.copyId, file.part))
        onAttachmentOpenInAppRequested: i => root.onCopiedFile(i, file => root.stack.attachmentActions.openFile(root.copyId, file))
        onAttachmentMenuRequested: (i, anchor, x, y, keyboard) => root.onCopiedFile(i,
            () => root.stack.attachmentActions.fileMenu.show(root.copyId, i, anchor, x, y, keyboard))
        onAttachmentCopyRequested: i => root.onCopiedFile(i, file => root.stack.attachmentActions.copyFile(root.copyId, file))
        onAttachmentDragStarted: i => root.onCopiedFile(i, file => root.stack.attachmentActions.fetchFile(root.copyId, file, "fetch"))
        onSaveAllClicked: {
            if (root.tiles.every((tile, i) => root.copiedFile(i) !== null)) root.stack.attachmentActions.saveAll(root.copyId)
            else root.stack.notice(root.fileNote)
        }
    }

    // The send's note first, then the images choice, as the stack's cards stack their notices.
    Component {
        id: notices
        ColumnLayout {
            spacing: messageCard.bodyGap
            Loader {
                Layout.fillWidth: true
                active: !!root.shownBanner
                visible: active
                sourceComponent: note
            }
            Loader {
                Layout.fillWidth: true
                active: root.imagesBlocked
                visible: active
                sourceComponent: imagesNotice
            }
        }
    }
    Component {
        id: note
        Banner {
            id: banner
            tint: true
            tone: "danger"
            text: root.noteText
            action: root.noteFix === "account" ? (root.shownBanner?.kind === "auth" ? qsTr("Sign in") : qsTr("Open account"))
                : root.noteFix === "edit" ? qsTr("Edit") : qsTr("Try again")
            secondaryAction: root.noteFix === "edit" ? "" : qsTr("Edit")
            opacity: 0
            onActionClicked: root.fix()
            onSecondaryActionClicked: root.stack.sendEditRequested(root.outbox)
            Component.onCompleted: {
                root.noteItem = banner
                if (root.made) root.fadeNote(1)
                else opacity = 1
            }
            Component.onDestruction: if (root.noteItem === banner) root.noteItem = null
        }
    }
    // The same choice as on the stack's cards, while this card stands for the message.
    Component {
        id: imagesNotice
        Banner {
            icon: "image"
            text: qsTr("Remote images are blocked.")
            action: qsTr("Show images")
            readonly property string from: root.view?.images_from ?? ""
            secondaryAction: from !== "" ? qsTr("Always from %1").arg(from) : ""
            onActionClicked: root.stack.loadOnce = root.stack.copyWith(root.stack.loadOnce, root.messageId, true)
            onSecondaryActionClicked: root.stack.allowImagesFrom(from)
        }
    }
    Component {
        id: htmlBody
        HtmlBody {
            instant: root.stack.instantMotion
            textZoom: root.stack.textZoom
            reader: root.stack.reader
            messageId: root.messageId
            look: root.stack.look
            themed: root.stack.themedFor(root.messageId)
            images: root.images
            plain: root.view?.plain ?? false
            bleed: plain ? messageCard.inset : 0
            knownHeight: root.knownHeight
            bytes: root.view?.size ?? 0
            pool: root.stack
            onContextRequested: (anchor, x, y, page) => root.showMenu(anchor, x, y, false, page)
            onMeasured: height => root.knownHeight = height
            onLinkActivated: url => root.stack.link(url)
            onReadingKey: event => root.stack.flickable?.readingKey?.(event)
        }
    }
    Component {
        id: noText
        Label {
            style: Theme.text.body
            color: Theme.fgMuted
            text: qsTr("This message has no text.")
        }
    }
    Component {
        id: detailPanel
        MessageDetails {
            readonly property var msg: root.copy ?? root.view
            property var expanded: ({})
            canViewOriginal: (root.copy?.id ?? 0) > 0
            onViewOriginalClicked: root.stack.originalRequested(root.copy.id)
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
            onCopyClicked: label => root.stack.copyText(rows.find(row => row.label === label)?.full)
            onMoreClicked: label => expanded = root.stack.copyWith(expanded, label, true)
            onCopyIdClicked: root.stack.copyMessageId(root.target)
        }
    }

    Menu {
        id: menu
        objectName: "outgoingMenu"
        // The page's part of the menu, from a right click in the page: { text, link, selectAll() }.
        property var page: null
        MenuItem {
            visible: !!menu.page?.text
            height: visible ? implicitHeight : 0
            text: qsTr("Copy")
            icon.name: "copy"
            kbd: "Ctrl C"
            onTriggered: root.stack.copyText(menu.page.text)
        }
        MenuItem {
            visible: !!menu.page?.link
            height: visible ? implicitHeight : 0
            text: qsTr("Copy link address")
            icon.name: "link"
            onTriggered: root.stack.copyText(menu.page.link)
        }
        MenuItem {
            visible: menu.page !== null
            height: visible ? implicitHeight : 0
            text: qsTr("Select all")
            kbd: "Ctrl A"
            onTriggered: menu.page.selectAll()
        }
        MenuSeparator {
            visible: menu.page !== null
            height: visible ? implicitHeight : 0
        }
        MenuItem {
            text: qsTr("Forward")
            icon.name: "forward"
            kbd: Keymap.hint("mail.forward")
            onTriggered: root.stack.composeRequested("forward", root.target)
        }
        MenuItem {
            text: root.detailsShown ? qsTr("Hide details") : qsTr("Show details")
            icon.name: "info"
            kbd: Keymap.hint("mail.details")
            onTriggered: root.toggleDetails()
        }
        MenuItem {
            visible: !!root.view?.message_id
            height: visible ? implicitHeight : 0
            text: qsTr("Copy message ID")
            icon.name: "copy"
            onTriggered: root.stack.copyMessageId(root.messageId)
        }
    }
}
