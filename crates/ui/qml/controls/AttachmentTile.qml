import QtQuick
import QtQuick.Layouts
import QtQuick.Effects
import QtQuick.Templates as T
import Hyperbox.Ui

// A file on a message as a tile with a thumbnail (components/AttachmentPreview README
// "Tiles", attachments.md C1–C16):
//     AttachmentTile { name: "balcony.jpg"; size: "29 KB"; kind: "image"; source: localCopy }
// `source` is the file on this computer: an image or a PDF then shows its thumbnail, made off the
// GUI thread, crossfading in over the type icon at the same size. The preview icon, Space or Enter
// opens the previewer (`previewClicked`); a click elsewhere focuses the tile. Left and Right ask
// the row for the next tile (`stepRequested`). The composer keeps the 32 px Attachment chip.
T.Control {
    id: root

    property string name
    property string size
    // image | pdf | text | code | audio | video | mail | program | other (AttachmentFiles.kind)
    property string kind: "other"
    // The file on this computer (a file URL), else empty.
    property url source
    // Its cached thumbnail (a PNG made on this computer), else empty: shown even when
    // the file itself is not here.
    property url thumbnailSource
    // rest | downloading | saved | failed | gone (named `phase`, as `state` is Item's own)
    property string phase: "rest"
    // 0 … 100 while downloading; -1 while the size of the transfer is not known.
    property int progress: -1
    // Not on this computer and no network: Preview, Save and the drag wait.
    property bool offline: false
    // A file the desktop could run (.sh, .exe, …): never a thumbnail, never Open in app.
    property bool runsCode: false
    // The "…" menu is open: its button shows active.
    property bool menuOpen: false
    property bool dragging: false
    // One tile per row at the card's width, with a 140 px thumbnail (C16).
    property bool narrow: false
    // A file inside an attached message (P6): Preview only; the previewer saves it.
    property bool previewOnly: false
    // The file is shown only, with no actions, menu, keys or drag: the Outbox, whose files are
    // not on this computer to open or save. At rest it looks the same.
    property bool inert: false
    // Why a tile that is shown only does nothing, as its tooltip: your own message on its way,
    // whose files open once its copy is on the server.
    property string note
    // Draws a state without input, for the gallery and the state matrix: hover | focus.
    property string forceState: ""

    // Text files that can run a program still preview, as text.
    readonly property bool textPreview: kind === "text" || kind === "code"
    readonly property string unavailable: offline ? qsTr("Connect to the internet to download this file.")
        : phase === "gone" ? qsTr("This file is no longer on the server.") : ""
    readonly property bool canPreview: (!runsCode || textPreview) && unavailable === ""
    readonly property bool showHover: (hovered && !inert) || forceState === "hover"
    readonly property bool focusWithin: activeFocus || previewButton.activeFocus || saveButton.activeFocus
        || moreButton.activeFocus || forceState === "focus"
    readonly property bool thumbnailShown: thumbnail.status === Loader.Ready && thumbnail.item.ready
    readonly property string extension: {
        const dot = name.lastIndexOf(".")
        return dot > 0 ? name.slice(dot + 1).toUpperCase() : ""
    }
    readonly property string typeIcon: runsCode ? "shield" : ({
        image: "image", pdf: "file", text: "file", code: "code", audio: "volume", video: "play",
        mail: "mail", program: "shield"
    })[kind] ?? "file"

    signal previewClicked()
    signal saveClicked()
    signal moreClicked(Item anchor)
    // A right click (at x, y) or the Menu key.
    signal contextRequested(real x, real y, bool keyboard)
    signal retryClicked()
    signal showClicked()
    signal copyRequested()
    signal openInAppRequested()
    // Left (-1) or Right (+1): the row moves the focus.
    signal stepRequested(int delta)
    // A drag out started (C15): a file that is not here starts its download at once. Its drop is
    // refused until it is here (the drag carries no file yet).
    signal dragStarted()

    // .hb-tile: 168 to 320 px: a long name takes the room it needs before it is cut, so a file
    // alone in a wide card shows its whole name. .hb-tiles-stack: the card's width.
    implicitWidth: Math.max(168, Math.min(320, Math.ceil(foot.implicitWidth + 20)))
    implicitHeight: thumbArea.height + 36
    padding: 0
    hoverEnabled: !inert || note !== ""
    focusPolicy: inert ? Qt.NoFocus : Qt.StrongFocus
    opacity: dragging || draggingOut ? 0.6 : 1 // .hb-tile--dragging
    Accessible.role: Accessible.Grouping
    Accessible.name: name + ", " + size + (offline ? ", " + qsTr("not on this computer") : "")
    Accessible.description: why
    // What the tooltip and a screen reader say of a tile that cannot act now.
    readonly property string why: inert && note !== "" ? note
        : unavailable !== "" ? unavailable
        : runsCode ? qsTr("Hyperbox does not open files that can run programs.") : ""

    // Its keymap keys are the tile's while it has the focus, before any shortcut of the window.
    Keys.onShortcutOverride: event => event.accepted = !root.inert
        && ["attachment.save", "attachment.copy", "attachment.openInApp"].some(a => Keymap.matches(a, event))
    Keys.onPressed: event => {
        if (root.inert) return
        const plain = event.modifiers === Qt.NoModifier || event.modifiers === Qt.KeypadModifier
        if ((event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && plain) {
            if (canPreview) previewClicked()
        } else if (event.key === Qt.Key_Left && plain) {
            stepRequested(-1)
        } else if (event.key === Qt.Key_Right && plain) {
            stepRequested(1)
        } else if (Keymap.matches("attachment.save", event)) {
            if (unavailable === "") saveClicked()
        } else if (Keymap.matches("attachment.copy", event)) {
            if (unavailable === "") copyRequested()
        } else if (Keymap.matches("attachment.openInApp", event)) {
            if (unavailable === "" && !runsCode) openInAppRequested()
        } else if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && event.modifiers === Qt.ShiftModifier)) {
            contextRequested(0, height, true)
        } else {
            return
        }
        event.accepted = true
    }

    // Drag out (C15): the file to the file manager or another app, by its URL. The tile stays in
    // place at 60%; offline and not here, no drag starts.
    DragHandler {
        id: dragOut
        target: null
        enabled: !root.inert && !root.offline && root.phase !== "gone"
        onActiveChanged: if (active) root.dragStarted()
    }
    readonly property bool draggingOut: dragOut.active
    Drag.active: dragOut.active
    Drag.dragType: Drag.Automatic
    Drag.supportedActions: Qt.CopyAction
    Drag.mimeData: String(root.source) !== "" ? { "text/uri-list": String(root.source) + "\r\n" } : ({})

    // A click on the body focuses the tile and shows its actions; it opens nothing.
    TapHandler {
        enabled: !root.inert
        onTapped: root.forceActiveFocus(Qt.MouseFocusReason)
    }
    TapHandler {
        enabled: !root.inert
        acceptedButtons: Qt.RightButton
        onTapped: eventPoint => root.contextRequested(eventPoint.position.x, eventPoint.position.y, false)
    }

    Tooltip {
        visible: text !== "" && root.hovered && !root.previewButton.hovered && !root.saveButton.hovered && !root.moreButton.hovered
        text: root.why
    }
    readonly property alias previewButton: previewButton
    readonly property alias saveButton: saveButton
    readonly property alias moreButton: moreButton

    background: Surface {
        // .hb-tile--failed: a 1 px danger ring instead of the card shadow.
        level: root.phase === "failed" ? null : Theme.shadow.card
        radius: Theme.radiusMd
        color: root.showHover ? Theme.surfaceCardHover : Theme.surfaceCard

        Rings {
            visible: root.phase === "failed"
            rings: [{ width: 1, color: Theme.danger }]
            radius: Theme.radiusMd
        }
        FocusRing {
            visible: root.visualFocus || root.forceState === "focus"
            radius: Theme.radiusMd
        }
    }

    contentItem: ColumnLayout {
        spacing: 0

        // .hb-tile__thumb: 104px (140px narrow), surface-card-pressed, a 1px line under it. The
        // thumbnail is cut to the tile's top corners by one mask for the tile's whole life. A
        // mask turned on only while a thumbnail showed crashed Qt in
        // QQuickShaderEffectSource::itemGeometryChanged when the window was resized across
        // width-medium with a file open (the owner's crash, tst_PreviewResize).
        Item {
            id: thumbArea
            Layout.fillWidth: true
            Layout.preferredHeight: root.narrow ? 140 : 104
            height: Layout.preferredHeight

            Item {
                id: thumbClip
                anchors.fill: parent
                layer.enabled: Graphics.shaders
                layer.effect: MultiEffect {
                    maskEnabled: true
                    maskSource: corners
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1
                }

                Rectangle {
                    anchors.fill: parent
                    color: Theme.surfaceCardPressed
                }
                // The type icon and the extension; "Download failed" in danger after a failed fetch.
                ColumnLayout {
                    anchors.centerIn: parent
                    spacing: 6
                    opacity: root.thumbnailShown ? 0 : 1
                    Icon {
                        Layout.alignment: Qt.AlignHCenter
                        name: root.typeIcon
                        size: 24
                        color: root.unavailable !== "" ? Theme.fgSubtle : Theme.fgMuted
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        style: Theme.text.labelSm
                        font.letterSpacing: root.phase === "failed" ? 0 : 0.48 // .hb-tile__ext: 0.04em
                        color: root.phase === "failed" ? Theme.danger : Theme.fgSubtle
                        text: root.phase === "failed" ? qsTr("Download failed") : root.extension
                    }
                }
                Loader {
                    id: thumbnail
                    anchors.fill: parent
                    active: (String(root.source) !== "" || String(root.thumbnailSource) !== "")
                        && !root.runsCode && root.phase !== "failed"
                        && (root.kind === "image" || root.kind === "pdf")
                    sourceComponent: root.kind === "pdf" ? pdfThumb : imageThumb
                }
            }
            Rectangle {
                id: corners
                anchors.fill: parent
                visible: false
                layer.enabled: true
                topLeftRadius: Theme.radiusMd
                topRightRadius: Theme.radiusMd
            }
            Rectangle {
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                height: 1
                color: Theme.line
            }

            // .hb-tile__badge: "Saved" and Show in folder, at the bottom left (C7).
            Surface {
                visible: root.phase === "saved"
                anchors { left: parent.left; bottom: parent.bottom; leftMargin: 6; bottomMargin: 6 }
                implicitWidth: badgeRow.implicitWidth + 14
                implicitHeight: 20
                width: implicitWidth
                height: implicitHeight
                level: Theme.shadow.popover
                radius: height / 2
                color: Theme.surfaceRaised
                Accessible.role: Accessible.StaticText
                Accessible.name: qsTr("Saved")
                RowLayout {
                    id: badgeRow
                    anchors { left: parent.left; leftMargin: 6; verticalCenter: parent.verticalCenter }
                    spacing: 4
                    Icon { name: "check"; size: 12; color: Theme.fg }
                    Label { style: Theme.text.labelSm; text: qsTr("Saved") }
                    TextLink {
                        Layout.leftMargin: 4
                        text: qsTr("Show in folder")
                        onClicked: root.showClicked()
                    }
                }
            }

            // .hb-tile__acts: Preview, Save and "…" at the top right, on hover or focus. In at once,
            // out over duration-fast.
            Surface {
                id: actions
                anchors { top: parent.top; right: parent.right; margins: 6 }
                width: actionRow.implicitWidth
                height: actionRow.implicitHeight
                level: Theme.shadow.popover
                radius: Theme.radiusMd
                color: Theme.surfaceRaised
                opacity: 0
                visible: opacity > 0
                states: State {
                    name: "shown"
                    when: !root.inert && (root.showHover || root.focusWithin || root.menuOpen)
                    PropertyChanges { actions.opacity: 1 }
                }
                transitions: Transition {
                    from: "shown"
                    to: ""
                    NumberAnimation {
                        property: "opacity"
                        duration: Theme.duration.fast * Theme.motionScale
                        easing.type: Easing.BezierSpline
                        easing.bezierCurve: Theme.easing.standard
                    }
                }
                RowLayout {
                    id: actionRow
                    spacing: 0
                    IconButton {
                        id: previewButton
                        visible: !root.runsCode || root.textPreview
                        enabled: root.canPreview
                        size: "sm"
                        icon.name: "eye"
                        text: qsTr("Preview")
                        kbd: "Space"
                        tooltip: root.unavailable
                        onClicked: root.previewClicked()
                    }
                    IconButton {
                        id: saveButton
                        visible: !root.previewOnly
                        enabled: root.unavailable === ""
                        size: "sm"
                        icon.name: "download"
                        text: qsTr("Save")
                        kbd: Keymap.hint("attachment.save")
                        tooltip: root.unavailable
                        onClicked: root.saveClicked()
                    }
                    IconButton {
                        id: moreButton
                        visible: !root.previewOnly
                        size: "sm"
                        icon.name: "more"
                        text: qsTr("More actions")
                        active: root.menuOpen
                        onClicked: root.moreClicked(moreButton)
                    }
                }
            }

            // .hb-tile__bar: a 2px accent line on a line track while the file downloads for the
            // person (C6). Real progress, never eased.
            ProgressLine {
                visible: root.phase === "downloading"
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                height: 2
                radius: 0
                value: root.progress >= 0 ? root.progress / 100 : -1
                Accessible.name: qsTr("Downloading %1").arg(root.name)
            }
        }

        // .hb-tile__foot: 36px, padding 0 10px, gap 8px: the name (cut in the middle, so the
        // extension stays) and the size, the percent, "Try again" or "Not on the server".
        RowLayout {
            id: foot
            Layout.fillWidth: true
            Layout.preferredHeight: 36
            Layout.leftMargin: 10
            Layout.rightMargin: 10
            spacing: 8
            Label {
                Layout.fillWidth: true
                style: Theme.text.row
                elide: Text.ElideMiddle
                text: Format.fileName(root.name)
            }
            Label {
                visible: root.phase !== "failed"
                style: Theme.text.caption
                color: Theme.fgSubtle
                font.features: { "tnum": 1 }
                text: root.phase === "gone" ? qsTr("Not on the server")
                    : root.phase === "downloading" && root.progress >= 0 ? qsTr("%1%").arg(root.progress) : root.size
            }
            TextLink {
                visible: root.phase === "failed"
                text: qsTr("Try again")
                enabled: !root.offline
                onClicked: root.retryClicked()
            }
        }
    }

    // An image: cover the area, decoded off the GUI thread at the tile's size.
    Component {
        id: imageThumb
        Image {
            readonly property bool ready: status === Image.Ready
            asynchronous: true
            fillMode: Image.PreserveAspectCrop
            source: String(root.thumbnailSource) !== "" ? root.thumbnailSource : root.source
            sourceSize: Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(height * Screen.devicePixelRatio))
            opacity: ready ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.duration.base * Theme.motionScale
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
            }
        }
    }

    // A PDF: the top of its first page, inset 12px 28px 0 with a 1px line around it
    // (.hb-tile__pdf, .hb-tile__page): the file, rendered off the GUI thread at the tile's size by
    // Qt PDF's image plugin, which opens its own copy of the file and its own document for each
    // job; the cached thumbnail when the file is not here. Never PdfPageImage with a PdfDocument here: it hands that document and its
    // file to the image reader thread, which went on reading both after a tile that went at once
    // (a card that binds the file, then its thumbnail) had freed them.
    Component {
        id: pdfThumb
        Item {
            readonly property bool ready: page.ready
            opacity: ready ? 1 : 0
            Behavior on opacity {
                NumberAnimation {
                    duration: Theme.duration.base * Theme.motionScale
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
            }
            Item {
                anchors { fill: parent; topMargin: 12; leftMargin: 28; rightMargin: 28 }
                clip: true
                // The page's own paper (content, not a theme color): Qt PDF renders it clear.
                Rectangle {
                    anchors.fill: page
                    color: "white"
                }
                Image {
                    id: page
                    readonly property bool ready: status === Image.Ready
                    anchors { left: parent.left; right: parent.right; top: parent.top }
                    asynchronous: true
                    fillMode: Image.PreserveAspectFit
                    sourceSize.width: Math.ceil(width * Screen.devicePixelRatio)
                    source: String(root.source) !== "" ? root.source : root.thumbnailSource
                }
                Rectangle {
                    anchors.fill: parent
                    color: "transparent"
                    border.width: 1
                    border.color: Theme.line
                }
            }
        }
    }
}
