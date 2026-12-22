import QtQuick
import QtQuick.Layouts
import QtQuick.Templates as T
import QtCore
import Hyperbox
import Hyperbox.Ui

// The signature editor (artboard Signatures): one address's designed signature, in a modal sheet
// over the app, as large as the window allows (at most 1040 × 720, 24 px from each edge). The
// preview is the editor (click or Tab to a line, Enter opens it);
// the inspector is on the right, or under the preview in a window under 760 px; the AI bar floats
// under the preview, or is a footer across a small window. HTML shows the code beside the preview.
//     sheet.edit(accountId, tone, "lina@acme.example.com", "Lina Haddad")
// Esc steps back: it closes Ideas, then stops AI, then leaves a line, then cancels. Ctrl J goes to
// "Describe a change", Ctrl Z undoes, Ctrl Enter saves. Cancel with changes asks first. The sheet
// is kept for the next signature.
T.Popup {
    id: win

    // Settings › AI › AI in Hyperbox: { enabled, tool, model } (QtCore Settings in Main.qml).
    property QtObject ai: null
    property int tone: 1
    readonly property alias editor: editor
    readonly property alias paper: paper
    readonly property alias inspector: inspector
    readonly property alias aiBar: aiBar
    // The AI bar on show: under the preview, or the footer of a small window.
    readonly property Item activeBar: compact ? footBar : aiBar
    readonly property alias aiRow: aiRow
    readonly property alias discardDialog: discardDialog
    readonly property alias designAgainDialog: designAgainDialog
    readonly property alias noLogoDialog: noLogoDialog

    readonly property bool compact: width < 760
    readonly property bool aiOn: ai?.enabled ?? false
    // A new signature with AI on loads from the first frame: the sent-mail search, then AI's
    // design. The skeleton and the AI row's steps show it; Stop ends it.
    property bool firstStopped: false
    readonly property bool firstLoading: editor.isNew && aiOn && !firstStopped
                                         && (firstFrame.armed || editor.looking || editor.writingFirst)
    readonly property bool busy: editor.aiPhase === "suggesting" || editor.aiPhase === "changing" || firstLoading
    // What the window shows: the part open in the inspector, the paper, HTML mode.
    property string selected: ""
    property bool darkPaper: false
    property bool phone: false
    property bool html: false
    // The AI log panel (Log in the toolbar).
    property bool showLog: false
    // What the AI run does now, in words: the line above the preview and the AI bar show it.
    readonly property string stepText: aiStep.text
    readonly property AiStep aiStep: AiStep {
        step: editor.aiStep
        backendName: editor.backendName
        words: ({
            download: qsTr("Downloading an image"),
            layout: qsTr("Laying out the signature"),
            details: qsTr("Filling in your details"),
            drawing: qsTr("Drawing images"),
            images: qsTr("Getting the images")
        })
    }
    property string changedAsk: ""
    // The sent-mail line shows only when the search takes more than 200 ms.
    property bool lookingShown: false

    signal turnOnAiRequested()

    readonly property string title: editor.isNew ? qsTr("New signature") : qsTr("Signature")

    // A modal places itself (docs/adr/0003).
    parent: T.Overlay.overlay
    width: Math.min(1040, (parent ? parent.width : 1040) - 48)
    height: Math.min(720, (parent ? parent.height : 720) - 48)
    x: Math.round(((parent ? parent.width : 0) - width) / 2)
    y: Math.round(((parent ? parent.height : 0) - height) / 2)
    padding: 0
    modal: true
    focus: true
    // Esc goes through Cancel (`stepBack`), which asks before changes go; a click outside does
    // nothing (a handler on the scrim also takes clicks inside the sheet).
    closePolicy: T.Popup.NoAutoClose
    T.Overlay.modal: Scrim {}
    background: Surface {
        level: Theme.shadow.popover
        radius: Theme.radiusXl
        color: Theme.surface
    }
    // In: opacity, translateY 8 → 0 and scale 0.985 → 1 over duration-slow (ease-enter), as the
    // composer sheet.
    enter: Transition { PopIn { target: win.contentItem; fromY: 8; fromScale: 0.985; duration: Theme.duration.slow } }
    exit: Transition { PopOut { target: win.contentItem } }

    // The keys go to the sheet, never to the page under it.
    onAboutToShow: win.contentItem.forceActiveFocus()

    function edit(account, accountTone, address, name) {
        tone = accountTone
        selected = ""
        html = false
        phone = false
        darkPaper = Theme.surface.hslLightness < 0.5
        aiBar.prompt = ""
        changedAsk = ""
        lookingShown = false
        firstStopped = false
        editor.open(account, address, name)
        open()
        // The sent-mail search starts after the first frame: the sheet opens at once.
        if (editor.isNew) firstFrame.armed = true
    }
    // Closes the sheet; the editor keeps nothing that matters.
    function leave() {
        editor.stop()
        close()
    }
    function cancel() {
        if (editor.dirty && !editor.isNew || editor.isNew && editor.canUndo) discardDialog.open()
        else leave()
    }
    function save(withoutLogo) {
        const answer = editor.save(withoutLogo)
        if (answer === "logoFailed") noLogoDialog.open()
        else if (answer === "nothing" && !editor.dirty) leave()
    }
    function ask(words) {
        aiBar.prompt = ""
        editor.change(words)
    }
    function stopAi() {
        const words = editor.aiPhase === "changing" ? editor.aiAsked : ""
        if (firstLoading) firstStopped = true
        editor.stop()
        if (words !== "") aiBar.prompt = words
    }
    function pick(part) {
        if (busy) return
        selected = part
    }
    function stepBack() {
        if (aiBar.fieldFocus || footBar.fieldFocus) win.contentItem.forceActiveFocus()
        else if (busy) stopAi()
        else if (selected !== "") selected = ""
        else cancel()
    }
    function textHasFocus() {
        const item = win.contentItem.Window.activeFocusItem
        return !!item && (item instanceof TextInput || item instanceof TextEdit)
    }

    SignatureEditor {
        id: editor
        backend: win.ai?.backend ?? ""
        aiModel: win.ai?.model ?? ""
        commands: win.ai?.commands ?? ""
        onSaved: win.leave()
        onSaveFailed: message => {
            toast.message = message
            toast.show()
        }
        onLogoChoiceNeeded: noLogoDialog.open()
        onAiLabelChanged: if (aiLabel === "changed") win.changedAsk = aiAsked
        onLookingChanged: {
            if (looking) lookingDelay.restart()
            else {
                lookingDelay.stop()
                win.lookingShown = false
            }
        }
    }
    Timer { id: lookingDelay; interval: 200; onTriggered: win.lookingShown = editor.looking }
    Connections {
        id: firstFrame
        property bool armed: false
        target: win.contentItem.Window.window
        enabled: armed
        function onFrameSwapped() {
            firstFrame.armed = false
            editor.lookForSent(win.aiOn)
        }
    }
    Settings {
        id: prefs
        location: AppInfo.settingsFile
        category: "signature"
        property bool aiTipHidden: false
    }

    // Only while the sheet is open: the Main window keeps the same keys for itself otherwise.
    KeyAction { action: "signature.askAi"; enabled: win.opened && win.aiOn && !win.html; onActivated: win.activeBar.focusField() }
    Shortcut { sequences: ["Ctrl+Z"]; enabled: win.opened && !win.textHasFocus(); onActivated: editor.undo() }
    KeyAction { action: "signature.save"; enabled: win.opened; onActivated: if (editor.dirty && !win.busy) win.save(false) }
    KeyAction { action: "signature.toggleHtml"; enabled: win.opened; onActivated: { win.html = !win.html; win.selected = "" } }
    Shortcut { sequences: ["Escape"]; enabled: win.opened && !discardDialog.visible && !designAgainDialog.visible && !noLogoDialog.visible && !inspector.colourOpen; onActivated: win.stepBack() }

    // The sheet's ground, clipped to its corners: a grab of the content item has no background.
    Rectangle { anchors.fill: parent; color: Theme.surface; radius: Theme.radiusXl }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // The header: the title and the address, Undo, Cancel and Save.
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: 52
            Layout.leftMargin: win.compact ? 16 : 20
            Layout.rightMargin: 12
            spacing: 6
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 1
                Label { style: Theme.text.heading; text: win.title; elide: Text.ElideRight; Layout.fillWidth: true }
                RowLayout {
                    spacing: 6
                    Rectangle { implicitWidth: 8; implicitHeight: 8; radius: 4; color: Theme["acct" + Math.max(1, Math.min(4, win.tone))] }
                    Label { style: Theme.text.caption; color: Theme.fgMuted; text: editor.address; elide: Text.ElideRight; Layout.fillWidth: true }
                }
            }
            IconButton {
                objectName: "signatureUndo"
                size: "sm"
                icon.name: "undo"
                text: qsTr("Undo")
                kbd: "Ctrl Z"
                enabled: editor.canUndo && !win.busy
                onClicked: editor.undo()
            }
            Rectangle { implicitWidth: 1; implicitHeight: 20; color: Theme.line; Layout.leftMargin: 4; Layout.rightMargin: 4 }
            Button {
                objectName: "signatureCancel"
                variant: "ghost"
                size: win.compact ? "sm" : "md"
                text: qsTr("Cancel")
                kbd: "Esc"
                onClicked: win.cancel()
            }
            Button {
                id: saveButton
                objectName: "signatureSave"
                visible: !editor.saving
                variant: "primary"
                size: win.compact ? "sm" : "md"
                text: qsTr("Save")
                kbd: win.busy ? "" : Keymap.hint("signature.save")
                enabled: editor.dirty && !win.busy
                tooltip: win.busy ? qsTr("Stop the current change first") : ""
                onClicked: win.save(false)
            }
            // Saving: the word and a spinner; the button stays primary. With a logo on its way, it
            // saves when the upload ends.
            Rectangle {
                objectName: "signatureSaving"
                visible: editor.saving
                implicitWidth: savingRow.implicitWidth + 24
                implicitHeight: saveButton.implicitHeight
                radius: Theme.radiusMd
                color: Theme.primary
                Accessible.role: Accessible.Button
                Accessible.name: qsTr("Saving")
                Accessible.description: editor.logoState === "up" ? qsTr("Saves when the logo is uploaded") : ""
                HoverHandler { id: savingHover }
                Tooltip { text: qsTr("Saves when the logo is uploaded"); visible: savingHover.hovered && editor.logoState === "up" }
                RowLayout {
                    id: savingRow
                    anchors.centerIn: parent
                    spacing: 6
                    Spinner { size: 14; decorative: true; color: Theme.fgOnPrimary }
                    Label { style: Theme.text.label; color: Theme.fgOnPrimary; text: qsTr("Saving") }
                }
            }
        }
        Separator { Layout.fillWidth: true }

        // The body: the preview and the inspector side by side, or one under the other.
        Flickable {
            id: body
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: win.compact ? bodyColumn.implicitHeight : height
            interactive: win.compact
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            WheelScroller { flickable: body; enabled: win.compact }

            GridLayout {
                id: bodyColumn
                width: body.width
                height: win.compact ? implicitHeight : body.height
                columns: win.compact ? 1 : 2
                rowSpacing: 0
                columnSpacing: 0

                // The canvas: the toolbar and the paper (or the HTML split).
                Rectangle {
                    id: canvas
                    Layout.fillWidth: true
                    Layout.fillHeight: !win.compact
                    Layout.preferredHeight: win.compact ? implicitHeight : -1
                    implicitHeight: toolbar.implicitHeight + 12 + (win.html ? split.implicitHeight : stageColumn.implicitHeight + 36)
                    color: Theme.surface.hslLightness < 0.5 ? Theme.canvas : Theme.chrome
                    // The sheet's corner: the canvas meets it in a wide sheet.
                    bottomLeftRadius: win.compact ? 0 : Theme.radiusXl

                    RowLayout {
                        id: toolbar
                        anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 12; leftMargin: 16; rightMargin: 16 }
                        spacing: 8
                        Segmented {
                            objectName: "signaturePaperTheme"
                            label: qsTr("Preview")
                            options: [{ value: "light", label: qsTr("Light") }, { value: "dark", label: qsTr("Dark") }]
                            value: win.darkPaper ? "dark" : "light"
                            onActivated: v => win.darkPaper = v === "dark"
                        }
                        Segmented {
                            objectName: "signaturePaperWidth"
                            visible: !win.compact
                            label: qsTr("Width")
                            options: [{ value: "wide", label: qsTr("Computer") }, { value: "phone", label: qsTr("Phone") }]
                            value: win.phone ? "phone" : "wide"
                            onActivated: v => win.phone = v === "phone"
                        }
                        Item { Layout.fillWidth: true }
                        Button {
                            objectName: "signatureLog"
                            visible: win.aiOn
                            variant: win.showLog ? "secondary" : "ghost"
                            size: "sm"
                            icon.name: "list"
                            text: qsTr("Log")
                            tooltip: qsTr("What AI does, step by step")
                            checkable: true
                            checked: win.showLog
                            onClicked: win.showLog = !win.showLog
                        }
                        Button {
                            objectName: "signatureHtml"
                            variant: win.html ? "secondary" : "ghost"
                            size: "sm"
                            icon.name: "code"
                            text: qsTr("HTML")
                            tooltip: qsTr("Edit the HTML")
                            kbd: Keymap.hint("signature.toggleHtml")
                            checkable: true
                            checked: win.html
                            onClicked: {
                                win.html = !win.html
                                win.selected = ""
                            }
                        }
                    }

                    // The preview with the AI row above it.
                    Flickable {
                        id: stage
                        visible: !win.html
                        anchors { left: parent.left; right: parent.right; top: toolbar.bottom; bottom: parent.bottom }
                        contentHeight: stageColumn.implicitHeight + (win.compact ? 36 : 140)
                        interactive: !win.compact && contentHeight > height
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        WheelScroller { flickable: stage; enabled: !win.compact }
                        ColumnLayout {
                            id: stageColumn
                            x: Math.round((stage.width - width) / 2)
                            y: win.compact ? 16 : 28
                            width: Math.min(600, stage.width - (win.compact ? 32 : 64))
                            spacing: 10
                            SignatureAiRow {
                                id: aiRow
                                editor: editor
                                aiOn: win.aiOn
                                looking: win.lookingShown && !win.aiOn
                                stepText: win.stepText
                                loadingStep: win.firstLoading ? (editor.writingFirst ? "design" : "read") : ""
                                busy: win.busy
                                changedAsk: win.changedAsk
                                onSuggestRequested: editor.suggest()
                                onAnotherRequested: editor.suggest()
                                onUndoRequested: editor.undo()
                            }
                            SignaturePaper {
                                id: paper
                                objectName: "signaturePaper"
                                Layout.alignment: Qt.AlignHCenter
                                Layout.preferredWidth: win.phone ? 340 : stageColumn.width
                                editor: editor
                                dark: win.darkPaper
                                phone: win.phone
                                selected: win.selected
                                hovered: inspector.hovered
                                busy: win.busy && !win.firstLoading
                                skeleton: win.firstLoading
                                logoFailed: editor.logoState === "failed"
                                interactive: !win.busy
                                onPicked: part => win.pick(part)
                            }
                            UnderLine {
                                visible: editor.logoState === "failed"
                                objectName: "signatureLogoFailedLine"
                                icon: "alert"
                                iconColor: Theme.danger
                                text: qsTr("The logo did not upload. Mail you send now has no logo.")
                            }
                            UnderLine {
                                visible: win.darkPaper && inspector.custom
                                icon: "info"
                                iconColor: Theme.fgMuted
                                text: qsTr("Dark mail programs change the dark colours in your HTML. The preview shows how.")
                            }
                        }
                    }

                    // HTML: the code and the preview, side by side or one under the other.
                    GridLayout {
                        id: split
                        visible: win.html
                        anchors { left: parent.left; right: parent.right; top: toolbar.bottom; bottom: win.compact ? undefined : parent.bottom; margins: win.compact ? 12 : 16; topMargin: 12 }
                        columns: win.compact ? 1 : 2
                        columnSpacing: 16
                        rowSpacing: 16
                        Loader {
                            Layout.fillWidth: true
                            Layout.fillHeight: !win.compact
                            Layout.preferredWidth: 1
                            Layout.preferredHeight: win.compact ? 260 : -1
                            active: win.html
                            sourceComponent: SignatureCode { editor: win.editor; custom: inspector.custom }
                        }
                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: !win.compact
                            Layout.preferredWidth: 1
                            implicitHeight: sidePaper.implicitHeight
                            SignaturePaper {
                                id: sidePaper
                                width: parent.width
                                height: implicitHeight
                                editor: editor
                                dark: win.darkPaper
                                interactive: false
                                visible: win.html
                            }
                        }
                    }

                    SignatureAiBar {
                        id: aiBar
                        loading: win.firstLoading
                        stepText: win.stepText
                        visible: !win.html && !win.compact
                        editor: editor
                        aiOn: win.aiOn
                        tipHidden: prefs.aiTipHidden
                        anchors { bottom: parent.bottom; bottomMargin: 20; horizontalCenter: parent.horizontalCenter }
                        width: Math.min(600, parent.width - 48)
                        onAsked: words => win.ask(words)
                        onStopRequested: win.stopAi()
                        onRetryRequested: editor.aiAsked !== "" ? editor.change(editor.aiAsked) : editor.suggest()
                        onTurnOnAi: win.turnOnAiRequested()
                        onTipClosed: prefs.aiTipHidden = true
                    }

                    AiLog {
                        objectName: "signatureAiLog"
                        visible: win.showLog && !win.html
                        log: editor.aiLog
                        stream: editor.aiStream
                        anchors {
                            bottom: parent.bottom
                            bottomMargin: win.compact ? 12 : aiBar.height + 28
                            horizontalCenter: parent.horizontalCenter
                        }
                        width: Math.min(600, parent.width - 48)
                        height: Math.min(implicitHeight, parent.height - toolbar.height - 120)
                        onCloseRequested: win.showLog = false
                    }
                }

                SignatureInspector {
                    id: inspector
                    visible: !win.html
                    Layout.fillHeight: !win.compact
                    Layout.fillWidth: win.compact
                    Layout.preferredWidth: win.compact ? -1 : 300
                    Layout.minimumWidth: win.compact ? 0 : 300
                    Layout.maximumWidth: win.compact ? Number.POSITIVE_INFINITY : 300
                    Layout.preferredHeight: win.compact ? implicitHeight : -1
                    editor: editor
                    compact: win.compact
                    busy: win.busy
                    selected: win.selected
                    onSelect: part => win.pick(part)
                    onOpenHtml: win.html = true
                    onDesignAgainRequested: designAgainDialog.open()
                    Separator { visible: !win.compact; vertical: true; anchors { left: parent.left; top: parent.top; bottom: parent.bottom } }
                    Separator { visible: win.compact; anchors { left: parent.left; right: parent.right; top: parent.top } }
                }
            }
        }

        // A small window: the AI bar (or the tip) is a footer across the window.
        Rectangle {
            visible: win.compact && !win.html
            Layout.fillWidth: true
            implicitHeight: 56
            color: Theme.surface
            bottomLeftRadius: Theme.radiusXl
            bottomRightRadius: Theme.radiusXl
            Separator { anchors { left: parent.left; right: parent.right; top: parent.top } }
            SignatureAiBar {
                id: footBar
                loading: win.firstLoading
                stepText: win.stepText
                anchors { fill: parent; leftMargin: 12; rightMargin: 12; topMargin: 8; bottomMargin: 8 }
                footer: true
                compact: true
                editor: editor
                aiOn: win.aiOn
                tipHidden: prefs.aiTipHidden
                prompt: aiBar.prompt
                onPromptChanged: aiBar.prompt = prompt
                onAsked: words => win.ask(words)
                onStopRequested: win.stopAi()
                onRetryRequested: editor.aiAsked !== "" ? editor.change(editor.aiAsked) : editor.suggest()
                onTurnOnAi: win.turnOnAiRequested()
                onTipClosed: prefs.aiTipHidden = true
            }
        }
    }

    component UnderLine: RowLayout {
        property string icon
        property color iconColor
        property string text
        Layout.fillWidth: true
        Layout.topMargin: 2
        spacing: 6
        Icon { name: parent.icon; size: 13; color: parent.iconColor }
        Label { Layout.fillWidth: true; Layout.preferredWidth: 0; style: Theme.text.control; color: Theme.fg; wrapMode: Text.WordWrap; text: parent.text }
    }

    Dialog {
        id: discardDialog
        title: qsTr("Discard the changes to this signature?")
        body: qsTr("The signature stays as it was before you opened this window.")
        cancelText: qsTr("Keep editing")
        confirmText: qsTr("Discard")
        danger: true
        onAccepted: win.leave()
    }
    Dialog {
        id: designAgainDialog
        title: qsTr("Use a design again?")
        body: qsTr("Hyperbox removes your HTML changes and makes the signature from the last design again.")
        cancelText: qsTr("Keep my HTML")
        confirmText: qsTr("Use the design")
        danger: true
        onAccepted: editor.useDesignAgain()
    }
    Dialog {
        id: noLogoDialog
        title: qsTr("Save without the logo?")
        body: qsTr("Hyperbox could not upload the logo. You can save the signature now and add the logo later.")
        cancelText: qsTr("Keep editing")
        confirmText: qsTr("Save without logo")
        onAccepted: win.save(true)
    }
    Toast { id: toast; tone: "error"; icon: "alert" }
}
