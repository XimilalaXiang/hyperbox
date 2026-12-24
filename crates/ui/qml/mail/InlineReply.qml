import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The reply box (R, Shift R, F): the recipients with a Reply / Reply all / Reply to list / Forward switch, the body,
// and a footer with attach, pop out, discard, the draft status and Send (SendButton: Send later,
// and Send and archive with `canSendAndArchive`). `joined`: it is
// the bottom part of the MessageCard it answers, so the card draws the surface and the ring.
// InlineReply { to: ["Lina Haddad"]; status: qsTr("Draft saved") }; reply.editor.load(html, text)
// With more than one address to send from (`senders`), a From line above To picks one, as the
// ComposeSheet's From: a choice sends `fromChanged(address)`.
// Keys in the body: Ctrl Enter sends, Ctrl Alt Enter sends and archives, Ctrl Shift Enter pops out,
// Ctrl Shift L opens Send later, Esc closes and keeps the draft. ";" at the start of a word or
// Ctrl ; opens the person's `snippets` (SnippetPicker): a choice sends `snippetChosen`.
T.Control {
    id: root

    // The addresses to send from, [{ name, address, tone }], and the one it is from.
    property var senders: []
    property string fromAddress
    readonly property alias fromSelect: fromSelect
    readonly property bool showFrom: senders.length > 1
    signal fromChanged(string address)
    // The recipients' names, shown as chips.
    property var to: []
    property var recipients: to.map(name => ({ name: name, field: "to" }))
    property alias suggestions: fields.suggestions
    readonly property alias recipientEditor: fields
    readonly property bool narrow: width < 420
    // reply | replyAll | replyList | forward
    property string mode: "reply"
    property bool canReplyAll: true
    // The answered message came through a mailing list: Reply to list.
    property bool canReplyList: false
    property bool canForward: false
    // Inside a MessageCard (`MessageCard.reply`): no surface or ring of its own.
    property bool joined: false
    // Forward: the forwarded message's sender and date, as in "Lina Haddad · Tue 09:41".
    property string forwarded
    // The quote (a forward: the forwarded message) waits folded under the text ("•••", or the
    // forwarded message's card and "•••"): `quoteOpened` asks to put it in the text, where the
    // person can trim or delete it. Left folded, it is sent as it is.
    property bool quoteFolded: false
    signal quoteOpened()
    // The answered message's body is not downloaded and the account is offline (old-mail.md
    // Part 2): a note says the reply is sent without the quote.
    property bool quoteMissing: false
    // The signature: the app's block (a Component), under the text and above the folded quote, or
    // after the quote (`signatureBelow`). It is not text in the editor.
    property Component signatureBlock: null
    property bool signatureBelow: false
    readonly property var signatureItem: signatureAbove.item ?? signatureAfter.item
    // Forward needs the body and its files: offline without them, the Forward option is
    // disabled with its reason.
    property bool forwardOffline: false
    // Plain text mode: no formats and no formatting bar.
    property alias plainText: body.plainText
    // The formatting bar over the footer; the Formatting button shows and hides it.
    property bool formatBarShown: false
    // Clipboard HTML → the editor's HTML (RichTextArea.cleanHtml).
    property alias cleanHtml: body.cleanHtml
    // The app's spell checker (SpellCheck.engine); null: no spell check. A reply box is one message.
    property QtObject spelling: null
    readonly property alias spellCheck: spellCheck
    // "Draft saved", "Saving…" or "Couldn't save draft" (with statusError).
    property string status: qsTr("Draft saved")
    property bool statusError: false
    // Send was pressed: the button shows its spinner ("Sending…" under reduced motion).
    property bool sending: false
    // The parts that the app has: false hides the control until it is built.
    property bool canSend: true
    property bool canAttach: true
    // Returns true only when clipboard file URLs or an image were consumed.
    property var pasteAttachment: null
    readonly property bool attachmentDropActive: dropTarget.active
    function attachmentChipAt(index) { return fileTray.chipAt(index) }
    signal filesDropped(var urls)
    // Image files dropped on the text, at the body's text `position`.
    signal imagesDropped(var urls, int position)
    signal attachmentOpened(int index)
    signal attachmentOpenExternal(int index)
    property var attachments: []
    signal attachmentRemoved(int index)

    // The person's snippets, [{ name, hint }], and a choice: put snippet `index` in place of the
    // body's text from `from` to `to`.
    property var snippets: []
    readonly property alias snippetPicker: snippetPicker
    signal snippetChosen(int index, int from, int to)

    property bool canSendLater: true
    property bool canSendAndArchive: false
    // Draws the focused look without input, for the gallery: focus.
    property string forceState: ""

    readonly property bool hasModes: canReplyAll || canReplyList || canForward
    readonly property bool showFocus: body.activeFocus || fields.activeRow.input.activeFocus || forceState === "focus" || focusHeld
    // How far the box's end is below the reader's: the row with Send moves up by it, over the text,
    // so it stays in view in a long reply. It never covers the recipients.
    property real below: 0
    readonly property real footLift: Math.max(0, Math.min(below, foot.y - fields.y - fields.height))
    readonly property alias foot: foot
    // The body, to focus it when the reply opens.
    readonly property alias editor: body
    readonly property alias sendButton: sendButton
    // The folded quote's "•••": the reader keeps it in view when the box opens.
    readonly property alias quoteFold: quoteFold

    signal recipientEntered(string text, string field)
    signal recipientRemoved(int index)
    signal suggestionAccepted(int index, string field)
    // Send, Send later (`at`: the time) and Send and archive check the recipients first. True when
    // the send goes.
    function send(at, archive) {
        if (!canSend || sendReason !== "" || inert) return false
        fields.commitPending()
        if (fields.selectInvalid()) return false
        if (at) sendLaterChosen(at)
        else if (archive) sendAndArchiveClicked()
        else sendClicked()
        return true
    }
    function openSendMenu() { sendButton.openMenu(true) }
    signal sendClicked()
    signal sendLaterChosen(date when)
    signal sendAndArchiveClicked()
    signal attachClicked()
    signal popOutClicked()
    signal discardClicked()
    // Esc: close the reply and keep the draft.
    signal closeRequested()
    // The "…" button and its menu (Insert booking link, Share times): shown when the app has them.
    property bool canMore: false
    signal moreClicked(Item anchor)
    readonly property alias moreButton: replyMore
    // The text written in the person's own editor: Ctrl Shift E asks for it.
    property bool canUseEditor: false
    signal editorRequested()
    // A banner at the top of the body (the text in another editor, or why it could not open):
    // its text, tone and icon, and its one action.
    property string notice
    property string noticeTone
    property string noticeIcon: "square-code"
    property string noticeAction
    signal noticeActionClicked()
    readonly property alias noticeBanner: noticeBanner
    // The text is written elsewhere: it shows, muted, and takes no typing.
    property bool bodyLocked: false
    // Send was pressed and the app has not taken the message yet: no input reaches the box, and
    // its look stays as it was (unlike bodyLocked), so what folds away is what was sent. Keys go to
    // a sink that drops them, as the editor would; the focus comes back when it ends.
    property bool inert: false
    // The item that had the focus when the box went inert.
    property Item heldFocus: null
    readonly property bool focusHeld: heldFocus !== null && inertKeys.activeFocus
    onInertChanged: {
        if (inert) {
            for (let item = Window.activeFocusItem; item; item = item.parent) {
                if (item !== root) continue
                heldFocus = Window.activeFocusItem
                inertKeys.forceActiveFocus()
                return
            }
        } else if (heldFocus) {
            const back = heldFocus
            heldFocus = null
            if (inertKeys.activeFocus) back.forceActiveFocus()
        }
    }
    // Why Send waits, as its tooltip; Send is disabled while it is set.
    property string sendReason
    // Puts plain `text` at the body's caret; links stay links.
    function insertText(text) { body.insertText(text) }
    // Replaces the text from `start` to `end` with plain `text`: a block that changes as it is
    // made (Share times). The body's caret position, for where that block starts.
    function replaceText(start, end, text) { body.replaceText(start, end, text) }
    function caret() { return body.cursorPosition }

    implicitWidth: Math.round(Math.max(implicitBackgroundWidth + leftInset + rightInset, implicitContentWidth + leftPadding + rightPadding))
    implicitHeight: Math.round(Math.max(implicitBackgroundHeight + topInset + bottomInset, implicitContentHeight + topPadding + bottomPadding))
    padding: 0
    Accessible.role: Accessible.Grouping
    Accessible.name: qsTr("Reply")

    // shadow-card plus a 1 px accent-solid ring while focused. CSS paints the ring last (under the
    // card shadow), so it is drawn first.
    background: Item {
        visible: !root.joined
        Rings {
            visible: root.showFocus
            rings: [{ width: 1, color: Theme.accentSolid }]
            radius: Theme.radiusLg
        }
        Surface {
            anchors.fill: parent
            level: Theme.shadow.card
            radius: Theme.radiusLg
            color: Theme.surfaceCard
        }
    }

    // While inert: typing goes nowhere (a letter is no shortcut, as in the editor), and a press
    // reaches no control.
    Item {
        id: inertKeys
        Keys.onShortcutOverride: event => event.accepted = event.key === Qt.Key_Escape
            || event.text.length > 0 && event.text >= " " && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))
        Keys.onPressed: event => event.accepted = true
    }
    MouseArea {
        objectName: "inertCover"
        anchors.fill: parent
        z: 1
        enabled: root.inert
        visible: enabled
        acceptedButtons: Qt.AllButtons
    }

    component ModeSwitch: Segmented {
        label: qsTr("Reply mode")
        options: [{ value: "reply", label: qsTr("Reply") }].concat(
            root.canReplyAll ? [{ value: "replyAll", label: qsTr("Reply all") }] : [],
            root.canReplyList ? [{ value: "replyList", label: qsTr("Reply to list") }] : [],
            root.canForward ? [{ value: "forward", label: qsTr("Forward"), disabled: root.forwardOffline && root.mode !== "forward",
                                 reason: qsTr("Connect to the internet to forward this message.") }] : [])
        value: root.mode
        onActivated: v => root.mode = v
    }

    // Esc: the drop target first, then the reply closes.
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape && dropTarget.active)
            dropTarget.cancel()
        else if (event.key === Qt.Key_Escape)
            root.closeRequested()
        else
            return
        event.accepted = true
    }
    // The composer's keys (the keymap's compose.*) while the focus is in the reply. Shortcuts, not
    // a key handler: a field takes every key that types a character first, and Alt S typed an "s".
    readonly property bool keysOn: !inert && visible && holdsFocus(Window.activeFocusItem)
    function holdsFocus(item) {
        for (let i = item; i; i = i.parent)
            if (i === root) return true
        return false
    }
    KeyAction { action: "compose.attach"; enabled: root.keysOn && root.canAttach; onActivated: root.attachClicked() }
    KeyAction { action: "compose.externalEditor"; enabled: root.keysOn && root.canUseEditor; onActivated: root.editorRequested() }
    KeyAction { action: "compose.sendLater"; enabled: root.keysOn && root.canSendLater; onActivated: root.openSendMenu() }
    KeyAction { action: "compose.popOut"; enabled: root.keysOn; onActivated: root.popOutClicked() }
    KeyAction { action: "compose.sendAndArchive"; enabled: root.keysOn; onActivated: if (root.canSendAndArchive && root.send(null, true)) sendButton.pulse() }
    KeyAction { action: "compose.send"; enabled: root.keysOn; onActivated: if (root.send()) sendButton.pulse() }

    contentItem: ColumnLayout {
        spacing: 0

        // The From line: the same columns as To under it.
        ComposeField {
            visible: root.showFrom
            Layout.fillWidth: true
            label: qsTr("From")
            labelFor: fromSelect.trigger
            labelWidth: fields.labelWidth
            leftPadding: 18
            rightPadding: 12

            Select {
                id: fromSelect
                variant: "inline"
                label: qsTr("From")
                // Room for a name and its address.
                listWidth: 360
                options: root.senders.map(a => ({ value: a.address, label: a.name || a.address, hint: a.name ? a.address : "", account: a.tone }))
                value: root.fromAddress
                onActivated: address => { if (address !== root.fromAddress) root.fromChanged(address) }
            }
        }
        RecipientFields {
            id: fields
            Layout.fillWidth: true
            inline: true
            labelWidth: root.showFrom ? 40 : 28
            recipients: root.recipients
            trailing: ModeSwitch { visible: root.hasModes && !root.narrow }
            showBelowTo: root.hasModes && root.narrow
            belowTo: ModeSwitch {}
            onRecipientEntered: (text, field) => root.recipientEntered(text, field)
            onRecipientRemoved: index => root.recipientRemoved(index)
            onSuggestionAccepted: (index, field) => root.suggestionAccepted(index, field)
        }
        // The editor notice: 8 px from the card's edges, above the text.
        Banner {
            id: noticeBanner
            objectName: "editorNotice"
            visible: root.notice !== ""
            Layout.fillWidth: true
            Layout.leftMargin: 8
            Layout.rightMargin: 8
            Layout.topMargin: 8
            tone: root.noticeTone
            icon: root.noticeIcon
            text: root.notice
            action: root.noticeAction
            onActionClicked: root.noticeActionClicked()
        }
        // .hb-reply__body: padding 12px 18px, at most 52ch + 36px wide, at least 72px high, 14px/22px.
        Item {
            Layout.fillWidth: true
            implicitHeight: body.implicitHeight
            RichTextArea {
                id: body
                anchors { left: parent.left; top: parent.top }
                height: parent.height
                width: Math.min(parent.width, Math.round(52 * bodyMetrics.ch + leftPadding + rightPadding))
                pasteAttachment: root.canAttach ? root.pasteAttachment : null
                // Fills the card up to its maximum: a wrapped text's own width follows the width it is
                // given, so it cannot also set the implicit width. The height follows contentHeight, as
                // the Qt styles do; implicitContentHeight gave a polish loop.
                implicitWidth: leftPadding + rightPadding
                implicitHeight: Math.max(root.mode === "forward" && length === 0 ? 52 : 72, Math.round(contentHeight + topPadding + bottomPadding))
                placeholderText: root.mode === "forward" ? qsTr("Add a message") : ""

                Label {
                    anchors { left: parent.left; top: parent.top; leftMargin: body.leftPadding; topMargin: body.topPadding - body.halfLeading }
                    visible: body.length === 0 && body.preeditText === "" && body.placeholderText !== ""
                    style: Theme.text.body
                    color: Theme.fgSubtle
                    text: body.placeholderText
                    Accessible.ignored: true
                }
                // A TextEdit has no line height: the CSS half-leading of the 22 px line is added to the
                // padding, so the first line sits where CSS puts it. Wrapped lines keep the font's spacing.
                readonly property int halfLeading: Math.floor((Theme.text.body.lineHeight - Math.round(bodyFont.ascent) - Math.round(bodyFont.descent)) / 2)
                topPadding: 12 + halfLeading
                bottomPadding: 12 + Theme.text.body.lineHeight - Math.round(bodyFont.ascent) - Math.round(bodyFont.descent) - halfLeading
                leftPadding: 18
                rightPadding: 18
                wrapMode: TextEdit.Wrap
                font.family: Theme.text.body.font.family
                font.pixelSize: Theme.text.body.font.pixelSize
                font.weight: Theme.text.body.font.weight
                readOnly: root.bodyLocked
                color: root.bodyLocked ? Theme.fgMuted : Theme.fg
                selectionColor: Theme.accentSoft
                selectedTextColor: Theme.accentOnSoft
                renderType: Text.NativeRendering
                cursorVisible: (activeFocus || root.forceState === "focus" || root.focusHeld && root.heldFocus === body) && !root.bodyLocked
                Accessible.name: qsTr("Message")
                Component.onCompleted: cursorPosition = length

                keyHandler: snippetPicker
                SpellCheck {
                    id: spellCheck
                    editor: body
                    engine: root.spelling
                }
                SnippetPicker {
                    id: snippetPicker
                    editor: body
                    snippets: root.snippets
                    onChosen: (index, from, to) => root.snippetChosen(index, from, to)
                }
                // .hb-reply__caret: 1 px × 18 px in fg. It blinks only with motion on.
                cursorDelegate: Rectangle {
                    width: 1
                    color: Theme.fg
                    visible: body.cursorVisible && (blink.on || Theme.motionScale === 0)
                    Timer {
                        id: blink
                        property bool on: true
                        running: body.cursorVisible && Theme.motionScale > 0
                        repeat: true
                        interval: Qt.styleHints.cursorFlashTime / 2
                        onRunningChanged: on = true
                        onTriggered: on = !on
                    }
                }

                StyleMetrics {
                    id: bodyMetrics
                    style: Theme.text.body
                }
                FontMetrics {
                    id: bodyFont
                    font: body.font
                }
            }

            ComposeDropArea {
                id: dropTarget
                anchors.fill: parent
                reply: true
                enabled: root.canAttach && !root.inert
                editor: body
                onFilesDropped: urls => root.filesDropped(urls)
                onImagesDropped: (urls, position) => root.imagesDropped(urls, position)
            }
        }

        // The signature above the quote (.sb-csig: 8 px of its own padding past the text's edge).
        Loader {
            id: signatureAbove
            objectName: "signatureBlock"
            active: root.signatureBlock !== null && !root.signatureBelow
            visible: active
            sourceComponent: root.signatureBlock
            Layout.fillWidth: true
            Layout.maximumWidth: body.width - 20
            Layout.leftMargin: 10
            Layout.bottomMargin: 12
        }
        // .hb-reply__fwd: the forwarded message, margin 0 18px 12px, padding 10px 12px. Folded only:
        // unfolded, the message is in the text.
        Rectangle {
            visible: root.mode === "forward" && root.forwarded !== "" && root.quoteFolded
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.bottomMargin: 12
            implicitHeight: forwardText.implicitHeight + 20
            radius: Theme.radiusMd
            color: Theme.surfaceCardHover
            ColumnLayout {
                id: forwardText
                anchors { fill: parent; leftMargin: 12; rightMargin: 12; topMargin: 10; bottomMargin: 10 }
                spacing: 4
                Label {
                    style: Theme.text.caption
                    font.weight: 500
                    color: Theme.fgMuted
                    text: qsTr("Forwarded message")
                }
                Label {
                    Layout.fillWidth: true
                    style: Theme.text.caption
                    color: Theme.fgMuted
                    elide: Text.ElideRight
                    text: root.forwarded
                }
            }
        }
        // The folded quote, under the text (margin -4px 18px 8px).
        QuoteFold {
            id: quoteFold
            objectName: "quoteFold"
            visible: root.quoteFolded && !(root.quoteMissing && root.mode !== "forward")
            Layout.leftMargin: 18
            Layout.topMargin: -4
            Layout.bottomMargin: 8
            text: root.mode === "forward" ? qsTr("Show forwarded message") : qsTr("Show quoted text")
            onClicked: root.quoteOpened()
        }
        Loader {
            id: signatureAfter
            objectName: "signatureBlock"
            active: root.signatureBlock !== null && root.signatureBelow
            visible: active
            sourceComponent: root.signatureBlock
            Layout.fillWidth: true
            Layout.maximumWidth: body.width - 20
            Layout.leftMargin: 10
            Layout.bottomMargin: 12
        }
        // .hb-reply__note: 12/16 fg-subtle, margin -4px 18px 4px.
        Label {
            objectName: "quoteMissing"
            visible: root.quoteMissing && root.mode !== "forward"
            Layout.fillWidth: true
            Layout.leftMargin: 18
            Layout.rightMargin: 18
            Layout.topMargin: -4
            Layout.bottomMargin: 4
            style: Theme.text.caption
            color: Theme.fgSubtle
            wrapMode: Text.WordWrap
            text: qsTr("The quoted message is not downloaded. The reply is sent without it.")
        }

        ComposeFileTray {
            id: fileTray
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            files: root.attachments
            onOpened: index => root.attachmentOpened(index)
            onOpenExternal: index => root.attachmentOpenExternal(index)
            onRemoved: index => root.attachmentRemoved(index)
        }

        // The formatting bar and the row with Send. Lifted, only their drawing moves: the text and the
        // page keep their layout.
        T.Control {
            id: foot
            Layout.fillWidth: true
            implicitHeight: implicitContentHeight
            transform: Translate { y: -root.footLift }
            background: Rectangle {
                visible: root.footLift > 0
                color: Theme.surfaceCard
                // The text under it takes no press here.
                MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons }
            }
            contentItem: ColumnLayout {
                spacing: 0
                FormatBar {
                    objectName: "formatBar"
                    visible: root.formatBarShown && !root.plainText
                    editor: body
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    Layout.topMargin: 4
                }
                // .hb-reply__foot: height 48px, padding 0 10px 0 12px, gap 2px.
                RowLayout {
                    Layout.fillWidth: true
                    Layout.fillHeight: false
                    Layout.preferredHeight: 48
                    Layout.leftMargin: 12
                    Layout.rightMargin: 10
                    spacing: 2
                    IconButton {
                        visible: root.canAttach
                        size: "sm"
                        onCard: true
                        icon.name: "paperclip"
                        text: qsTr("Attach files")
                        kbd: Keymap.hint("compose.attach")
                        onClicked: root.attachClicked()
                    }
                    IconButton {
                        objectName: "formatToggle"
                        visible: !root.plainText
                        size: "sm"
                        onCard: true
                        icon.name: "type"
                        text: root.formatBarShown ? qsTr("Hide formatting") : qsTr("Formatting")
                        active: root.formatBarShown
                        onClicked: root.formatBarShown = !root.formatBarShown
                    }
                    IconButton {
                        size: "sm"
                        onCard: true
                        icon.name: "external"
                        text: qsTr("Pop out")
                        kbd: Keymap.hint("compose.popOut")
                        onClicked: root.popOutClicked()
                    }
                    IconButton {
                        size: "sm"
                        onCard: true
                        icon.name: "trash"
                        text: qsTr("Discard draft")
                        onClicked: root.discardClicked()
                    }
                    IconButton {
                        id: replyMore
                        objectName: "replyMore"
                        visible: root.canMore
                        size: "sm"
                        onCard: true
                        icon.name: "more"
                        text: qsTr("More")
                        onClicked: root.moreClicked(replyMore)
                    }
                    // .hb-reply__status: 400 12px/16px, fg-subtle (danger when saving failed), margin 0 8px 0 4px.
                    Label {
                        Layout.leftMargin: 4
                        Layout.rightMargin: 8
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        style: Theme.text.caption
                        color: root.statusError ? Theme.danger : Theme.fgSubtle
                        elide: Text.ElideRight
                        text: root.status
                        Accessible.role: Accessible.StaticText
                        Accessible.name: text
                    }
                    Item { Layout.fillWidth: true }
                    SendButton {
                        id: sendButton
                        Layout.leftMargin: 8
                        canSend: root.canSend && root.sendReason === ""
                        reason: root.sendReason
                        sending: root.sending
                        canSendLater: root.canSendLater
                        canArchive: root.canSendAndArchive
                        onSendClicked: root.send()
                        onSendLaterChosen: when => root.send(when)
                        onSendAndArchiveClicked: root.send(null, true)
                    }
                }
            }
        }
    }
}
