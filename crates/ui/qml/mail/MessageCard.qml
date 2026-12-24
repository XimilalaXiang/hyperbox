import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// One message of a thread. Collapsed: sender, one line, time; click to expand. Open: the header
// with sender, recipients, time, Reply and More, then the body: a `bodyComponent` (the app's mail
// page, plain text and HTML alike: docs/adr/0015). `reply`: the reply box (or its draft line) joined to the bottom
// of the card, under a 1px line (InlineReply README).
T.Control {
    id: root

    property url photoSource
    property string from
    // The recipient line under the sender, such as "to you, Omar".
    property string email: qsTr("to you")
    property string time
    property string exactTime
    // ---- Send status: your own message on its way (SendStatus in the time slot) ----
    // "" shows the time as every card does; sending | retrying | queued | failed | sent | time show
    // SendStatus in its place. It is made the first time a card has one and kept, so a thread of
    // other mail makes nothing more per card.
    property string sendStatus: ""
    // The Date that left, in Unix seconds: the time status shows it as every card shows its time
    // (`time` and `exactTime` when it is 0).
    property real sendTime: 0
    // The status's plane holds still (a shell carries the card: its bob starts at the landing). It
    // also stops when the edge's light is capped (an idle window).
    property bool sendCapped: false
    property Item sendStatusItem: null
    function showSendStatus() {
        headerTime.visible = sendStatus === ""
        if (sendStatus !== "" && sendStatusItem === null)
            sendStatusItem = sendStatusView.createObject(headerTime.parent)
    }
    onSendStatusChanged: if (ready) showSendStatus()
    Component {
        id: sendStatusView
        SendStatus {
            objectName: "sendStatus"
            visible: root.sendStatus !== ""
            // Its exact width, as the time's Label asks: a layout rounds an implicit width up.
            Layout.preferredWidth: implicitWidth
            status: root.sendStatus
            time: root.sendTime > 0 ? Format.displayTime(root.sendTime) : root.time
            exactTime: root.sendTime > 0 ? Format.exactTime(root.sendTime) : root.exactTime
            capped: root.sendCapped || (edgeLight.item?.capped ?? false)
            hoveredThroughCard: root.collapsed && compactHit.containsMouse
                && contains(mapFromItem(compactHit, compactHit.mouseX, compactHit.mouseY))
        }
    }
    // ---- end of send status ----
    property bool collapsed: false
    // Closed, keep the body: the one that the last open made, or one the host prepares before a
    // click (the host keeps a few: each HTML page is a Chromium renderer).
    property bool keepBody: false
    // The pointer or the keyboard focus is on the collapsed card: it may open next.
    readonly property bool mayOpen: collapsed && (compactHit.containsMouse || disclosure.activeFocus)
    // The message has a star: a filled star before the time.
    property bool starred: false
    // A collapsed row that was unread when the thread opened: a 6 px accent-solid dot
    // before the time, until you leave the thread.
    property bool unread: false
    // The one line a collapsed card shows.
    property string snippet
    // [{ name, size, kind, source, phase, progress, offline, runsCode, menuOpen, dragging }]:
    // AttachmentTile's properties.
    property var attachments: []
    // One tile per row at the card's width, with a 140px thumbnail (a window under width-medium).
    property bool narrowFiles: false
    // The tile of file `index`, for the previewer's motion and the focus after it closes.
    function attachmentTile(index) { return filesRow ? filesRow.tiles.itemAt(index) : null }
    property Item filesRow: null
    // A notice between the header and the body, such as a Banner for blocked remote images. An
    // item with `shown: false` takes no place (an invitation card that found no invitation).
    property Component notice: null
    // The body.
    property Component bodyComponent: null
    // The body is not on this computer (README "Body not on this computer", old-mail.md R2–R6):
    // downloading | offline | failed | busy | deleted. The card shows the snippet and a line
    // about the body in place of `bodyComponent`.
    property string bodyState: ""
    // downloading: the size after the slow line ("1.2 MB of 4.0 MB", no-break spaces); empty
    // when it is not known.
    property string bodyProgress: ""
    // busy: who asked to wait, and when the message downloads (Unix ms).
    property string bodyProvider: "Gmail"
    property real bodyRetryAt: 0
    // failed: "Try again".
    signal bodyRetryClicked()
    // The body is an HTML mail: edge to edge under a 1px line; last in the
    // card, it takes the card's bottom corners (.hb-msg__body--html). The app no longer uses it
    // (every body sits in the card padding); the designer updates the README.
    property bool html: false
    // Your own unsent mail (the Outbox): no Reply, Reply all, More or details; its files are shown
    // only (not on this computer to open or save).
    property bool readOnly: false
    // An unsent draft (artboard ThreadDraft, step card): flat with a 1px line, the accent "Draft"
    // badge after the sender, and Edit draft and Discard in place of Reply, Reply all and More.
    // The host gives `time` as when it was saved ("Saved 09:40").
    property bool draft: false
    property bool canReplyAll: false
    // Settings › Compose › Default reply is Reply all: the key hints swap (R replies to all).
    property bool replyAllFirst: false
    // The reply box or the draft line of this message. The card takes it as its bottom part: it
    // grows in, and fades then collapses when it is set back to null. One item can move between
    // cards; the card it left only collapses.
    property Item reply: null
    // The box is open here: the Reply button shows its active state.
    property bool replying: false
    // Focus is in the box: the accent ring goes round the whole card.
    property bool replyFocus: false
    readonly property bool hasReply: reply !== null
    function focusReplyButton() { actions.item?.replyButton.forceActiveFocus(Qt.OtherFocusReason) }
    // Keyboard focus on the card: its disclosure, which a collapsed card rings as a whole. `quiet`:
    // the app moved it (a fold handed its place to this card), so no tooltip comes with it.
    function focusHeader(reason, quiet) {
        disclosure.quietFocus = quiet === true
        disclosure.forceActiveFocus(reason)
    }
    // The controls of an open card are made when it opens: a thread makes all its cards at once,
    // and a collapsed card that made them cost the reader 80 ms per thread on real mail.
    readonly property bool opening: !collapsed || openness > 0 || headerOpenness > 0
    // Draws a state without input, for the gallery and the state matrix: hover | active.
    property string forceState: ""

    signal expandClicked()
    signal collapseClicked()
    signal replyClicked()
    signal replyAllClicked()
    signal editDraftClicked()
    signal discardDraftClicked()
    signal moreClicked(Item anchor)
    signal senderClicked(Item anchor)
    signal detailsClicked()
    property Component details: null
    signal contextRequested(Item anchor, real x, real y, bool keyboard)

    // Children (including attachments) can handle a right click first. Left clicks go
    // straight to the expand button, text links and header controls.
    MouseArea {
        z: -0.5
        anchors.fill: parent
        acceptedButtons: Qt.RightButton
        onClicked: event => root.contextRequested(root, event.x, event.y, false)
    }
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && event.modifiers === Qt.ShiftModifier)) {
            event.accepted = true
            root.contextRequested(root, root.inset, root.collapsed ? root.height : root.headerInset, true)
        }
    }
    // A link in the plain text, for the desktop's browser.
    signal linkActivated(string link)
    // The file at `index`: its tile's Preview (the eye, Space), Save, "…" and right click, Show in
    // folder (a saved file), Try again, Ctrl C and Ctrl O. Save all, with 2 or more files.
    signal attachmentPreviewClicked(int index)
    signal attachmentDownloadClicked(int index)
    signal attachmentShowClicked(int index)
    signal attachmentRetryClicked(int index)
    signal attachmentCopyRequested(int index)
    signal attachmentOpenInAppRequested(int index)
    signal attachmentMenuRequested(int index, Item anchor, real x, real y, bool keyboard)
    signal saveAllClicked()
    signal attachmentDragStarted(int index)

    // The header stays mounted. Only the height below it changes. The body can report
    // a new measured height while it is opening, for example when an HTML page loads.
    readonly property int inset: 18
    readonly property int headerInset: 12
    readonly property int bodyGap: 14
    readonly property int bodyBottom: html && attachments.length === 0 && !hasReply ? 0 : 18
    property bool ready: false
    property real openness: 0
    // Drives the header handover (snippet -> recipients, actions, chevron). Starts immediately on
    // click even when a cold HTML body is still measuring, so the click never feels dead.
    property real headerOpenness: 0
    // Decoupled body opacity while opening; uses delayCardBody + base fade so the body unfolds
    // smoothly instead of snapping in while the card is barely open.
    property real bodyOpacity: 0
    // Optional scrolling viewport for tall cards: caps the animated travel to the visible span and
    // attaches the off-screen remainder once the card edge clears the viewport bottom.
    property Flickable viewport: null
    // The header's open parts (recipients, Reply, More) and its collapsed snippet share their
    // places: the one goes out by this point of the motion, the other comes in after it.
    readonly property real handOver: 0.35
    property real spaceBelowHeader: headerInset
    readonly property real naturalSpace: collapsed ? headerInset : bodyGap + (bodyLoader.item ? bodyLoader.item.implicitHeight : 0) + bodyBottom
    // Opens and resizes without motion: in a compact window the page push is the only motion
    // (owner, 2026-11-12).
    property bool instantMotion: false
    readonly property int motionDuration: (collapsed ? Theme.duration.base : Theme.duration.slow) * Theme.motionScale
    // A body that was not here has come: the snippet and the skeleton stay while its page
    // prepares under them (hidden, no height), so the card never shows an empty space between the
    // skeleton and the page. `holdingStatus` reads only values that keep their value when the body
    // comes: a binding that also read `bodyState` saw the hold false for an instant, and the
    // skeleton started its delay again (200-500 ms with nothing on screen).
    property bool hydrating: false
    readonly property bool pageReady: bodyLoader.item?.pageReady ?? false
    // The body made from `bodyComponent`, while it shows: the app asks its page for the selection.
    readonly property Item bodyItem: bodyLoader.item?.content ?? null
    readonly property bool holdingStatus: hydrating && !pageReady
    // After the bindings of the change settle: a body with no page to wait for ends the hold too.
    function checkHydrated() {
        if (bodyState === "" && (bodyComponent === null || pageReady)) hydrating = false
    }
    onPageReadyChanged: Qt.callLater(checkHydrated)
    property bool heightCapped: false
    readonly property real bodySlideOffset: Theme.motionScale === 0 || instantMotion ? 0
        : (collapsed ? -4 : -8) * (1 - openness)
    readonly property real bodyRevealOpacity: Theme.motionScale === 0 || instantMotion
        ? Motion.incoming(openness, collapsed ? 0.6 : 0.22)
        : (collapsed ? Math.min(bodyOpacity, Motion.incoming(openness, 0.6)) : bodyOpacity)

    function targetSpace() {
        return collapsed ? headerInset : bodyGap + (bodyLoader.item ? bodyLoader.item.implicitHeight : 0) + bodyBottom
    }
    function visibleSpaceCap() {
        if (!viewport || viewport.height <= 0) return Number.POSITIVE_INFINITY
        const topInViewport = mapToItem(viewport, 0, 0).y
        const headerHeight = headerInset + header.implicitHeight
        // Let the card's bottom edge travel 36 px past the viewport bottom before attaching any
        // off-screen remainder so the full animation curve plays in view.
        const remaining = viewport.height - (topInViewport + headerHeight) + 36
        return Math.max(headerInset + 120, remaining)
    }
    function cappedTarget(space) {
        if (collapsed || Theme.motionScale === 0 || root.instantMotion) {
            heightCapped = false
            return space
        }
        const cap = visibleSpaceCap()
        if (space > cap && spaceBelowHeader < cap) {
            heightCapped = true
            return cap
        }
        heightCapped = false
        return space
    }

    // Animate from the current frame on reversal or remeasurement. Standalone animations
    // can be stopped synchronously when the desktop switches to reduced motion.
    function moveTo(animation, value, customDuration) {
        const targetDuration = customDuration !== undefined
            ? customDuration
            : (collapsed ? Theme.duration.base : Theme.duration.slow) * Theme.motionScale
        if (Theme.motionScale === 0 || root.instantMotion) {
            animation.stop()
            root[animation.property] = value
            return
        }
        if (animation.running && animation.to === value && animation.duration === targetDuration) return
        animation.stop()
        if (root[animation.property] === value) return
        animation.duration = targetDuration
        animation.to = value
        animation.start()
    }
    function startBodyFadeIn() {
        bodyFadeIn.stop()
        if (Theme.motionScale === 0 || root.instantMotion) {
            bodyOpacity = 1
            return
        }
        if (bodyOpacity >= 1) return
        // Brief pause on a fresh open so the card starts unfolding before the body fades in;
        // resume immediately with no pause on a mid-flight reversal.
        const pauseMs = bodyOpacity <= 0.01 ? Math.round(Theme.duration.delayCardBody * 0.7 * Theme.motionScale) : 0
        const fadeMs = Math.max(1, Theme.duration.slow * Theme.motionScale - pauseMs)
        bodyFadePause.duration = pauseMs
        bodyFadeAnim.duration = fadeMs
        bodyFadeIn.start()
    }
    function beginOpen() {
        const target = cappedTarget(targetSpace())
        moveTo(heightMotion, target)
        moveTo(disclosureMotion, 1)
        moveTo(headerMotion, 1)
        startBodyFadeIn()
    }
    Component.onCompleted: {
        if (sendStatus !== "") showSendStatus()
        hydrating = bodyState !== ""
        openness = collapsed ? 0 : 1
        headerOpenness = openness
        bodyOpacity = openness
        spaceBelowHeader = naturalSpace
        if (reply) {
            shownReply = reply
            reply.parent = replyColumn
            replyOpacity = 1
            replySpace = Qt.binding(() => root.replyTarget)
        }
        ready = true
    }
    onOpennessChanged: {
        // Keep direct openness stepping (tests and reduced motion) synchronized.
        if (!headerMotion.running)
            headerOpenness = openness
        // Fully open: a tall body's off-screen remainder comes now, with the last step of the motion.
        if (openness === 1 && heightCapped && !collapsed) {
            heightMotion.stop()
            heightCapped = false
            spaceBelowHeader = naturalSpace
        }
        if (collapsed && openness === 0)
            bodyOpacity = 0
    }
    onBodyStateChanged: {
        if (bodyState !== "") hydrating = true
        else Qt.callLater(checkHydrated)
    }
    onCollapsedChanged: {
        if (!ready) return
        if (collapsed) {
            hydrating = false
            heightCapped = false
            bodyFadeIn.stop()
            if (Theme.motionScale > 0 && !instantMotion) {
                const cap = visibleSpaceCap()
                if (spaceBelowHeader > cap)
                    spaceBelowHeader = cap
            }
            moveTo(headerMotion, 0)
            moveTo(disclosureMotion, 0)
            moveTo(heightMotion, headerInset)
            return
        }
        // The click opens the card at once, to the body's last known height or its skeleton; the
        // page fades in over the skeleton when it is ready, and the card takes its height then
        // (owner, 2026-12-01: a header that waited for the page felt like a dead click).
        beginOpen()
    }
    // While the card's width moves (a live window resize), the body lays out again at each
    // width, and the card takes each height at once: an eased motion ran behind the pointer.
    onWidthChanged: if (ready) resizing.restart()
    Timer { id: resizing; interval: 150 }
    onNaturalSpaceChanged: {
        if (!ready) return
        if (resizing.running && !collapsed) {
            heightMotion.stop()
            heightCapped = false
            spaceBelowHeader = naturalSpace
            return
        }
        const target = cappedTarget(naturalSpace)
        moveTo(heightMotion, target)
    }
    onInstantMotionChanged: {
        if (!ready || !instantMotion) return
        heightCapped = false
        if (heightMotion.running || disclosureMotion.running || headerMotion.running || bodyFadeIn.running) {
            bodyFadeIn.stop()
            moveTo(headerMotion, collapsed ? 0 : 1)
            moveTo(disclosureMotion, collapsed ? 0 : 1)
            moveTo(heightMotion, naturalSpace)
            bodyOpacity = collapsed ? 0 : 1
        }
    }
    Connections {
        target: Theme
        function onMotionScaleChanged() {
            if (root.ready && Theme.motionScale === 0) {
                root.heightCapped = false
                bodyFadeIn.stop()
                root.moveTo(headerMotion, root.collapsed ? 0 : 1)
                root.moveTo(disclosureMotion, root.collapsed ? 0 : 1)
                root.moveTo(heightMotion, root.naturalSpace)
                root.bodyOpacity = root.collapsed ? 0 : 1
            }
        }
    }
    NumberAnimation {
        id: headerMotion
        target: root
        property: "headerOpenness"
        duration: root.motionDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
    }
    NumberAnimation {
        id: disclosureMotion
        target: root
        property: "openness"
        duration: root.motionDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
    }
    NumberAnimation {
        id: heightMotion
        target: root
        property: "spaceBelowHeader"
        duration: root.motionDuration
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
        onFinished: {
            if (root.heightCapped && !root.collapsed) {
                root.heightCapped = false
                root.spaceBelowHeader = root.naturalSpace
            }
        }
    }
    SequentialAnimation {
        id: bodyFadeIn
        PauseAnimation { id: bodyFadePause; duration: 0 }
        NumberAnimation {
            id: bodyFadeAnim
            target: root
            property: "bodyOpacity"
            to: 1
            duration: Theme.duration.base * Theme.motionScale
            easing.type: Easing.BezierSpline
            easing.bezierCurve: Theme.easing.enter
        }
    }

    readonly property bool showHover: collapsed && (compactHit.containsMouse || forceState === "hover")
    readonly property bool showActive: collapsed && (compactHit.pressed || forceState === "active")
    padding: 0
    implicitWidth: implicitContentWidth
    implicitHeight: Math.round(headerInset + header.implicitHeight + spaceBelowHeader + replySpace)

    // .hb-msg__reply: 18px under the body, a 1px line, then the box to the card's bottom edge.
    readonly property real replyTarget: hasReply ? 1 + replyColumn.implicitHeight : 0
    // The height when the running motions end, for a reader that scrolls in the same motion.
    readonly property real finalHeight: Math.round(headerInset + header.implicitHeight + naturalSpace + replyTarget)
    property real replySpace: 0
    property real replyOpacity: 0
    readonly property bool replyInstant: Theme.motionScale === 0 || instantMotion
    // The item in the slot now; it stays while it fades out.
    property Item shownReply: null
    onReplyChanged: {
        replyClose.stop()
        replyOpen.stop()
        replyResize.stop()
        if (reply) {
            // The box becomes its draft line (Esc) or the line the box: the slot changes height
            // over duration-base.
            const swap = shownReply !== null && shownReply !== reply && shownReply.parent === replyColumn && replyOpacity > 0
            if (shownReply && shownReply !== reply && shownReply.parent === replyColumn) shownReply.parent = null
            shownReply = reply
            reply.parent = replyColumn
            if (replyInstant) {
                replyOpacity = 1
                replySpace = Qt.binding(() => root.replyTarget)
            } else if (swap) {
                replyOpacity = 1
                replySpace = replySpace
                replyResize.start()
            } else {
                replyOpen.start()
            }
            return
        }
        replySpace = replySpace
        // The box went to another card: only the space collapses here.
        if (replyColumn.children.length < 2) replyOpacity = 0
        if (replyInstant) {
            replyOpacity = 0
            replySpace = 0
        } else {
            replyClose.start()
        }
    }
    NumberAnimation {
        id: replyResize
        target: root; property: "replySpace"; to: root.replyTarget
        duration: Theme.duration.base * Theme.motionScale
        easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        onFinished: root.replySpace = Qt.binding(() => root.replyTarget)
    }
    // Grows over duration-slow on the entrance curve, so most of the box shows early and its
    // end (Send) is cut only briefly; the box fades in over duration-base from the first frame,
    // so the space never shows empty.
    ParallelAnimation {
        id: replyOpen
        NumberAnimation {
            target: root; property: "replySpace"; to: root.replyTarget
            duration: Theme.duration.slow * Theme.motionScale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
        }
        NumberAnimation {
            target: root; property: "replyOpacity"; to: 1
            duration: Theme.duration.base * Theme.motionScale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        }
        onFinished: root.replySpace = Qt.binding(() => root.replyTarget)
    }
    // Fades over duration-exit, then collapses over duration-base.
    SequentialAnimation {
        id: replyClose
        NumberAnimation {
            target: root; property: "replyOpacity"; to: 0
            duration: Theme.fade(Theme.duration.exit)
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit
        }
        NumberAnimation {
            target: root; property: "replySpace"; to: 0
            duration: Theme.duration.base * Theme.motionScale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        }
    }

    // Sending: your own message's edge light, and the reply slot's fold into the send pill and
    // back, where the layout changes at once and only the card's surface moves.

    // Your own message on its way: SendEdge's mode ('' | sending | queued | still | failed |
    // sent). Its light is made from a change to a mode until it has gone, so a send that leaves
    // while the card shows plays its seal.
    property string edge: ""
    onEdgeChanged: if (edge !== "") edgeLight.active = true
    // The card's surface moves on its own, over its Surface.
    readonly property bool surfaceMoving: surfaceShell.active
    // The box went into the send pill (a stage carries it): the slot goes at once, and the
    // card's surface closes from the height it had on the smooth spring, behind content already
    // at its end. Call it in the step that sets `reply` to null. `inFlow`: content sits below
    // the card, so its height closes on the smooth spring instead and that content moves up with
    // it.
    function foldReply(inFlow) {
        const from = surfaceShell.item?.running ? surfaceShell.item.rectNow().height : height
        replyOpen.stop()
        replyResize.stop()
        replyClose.stop()
        slotMotion.stop()
        replyRingOut = true
        replyOpacity = 0
        if (inFlow && Theme.motionScale > 0) {
            slotMotion.to = 0
            slotMotion.start()
            return
        }
        replySpace = 0
        moveSurface(from)
    }
    // The box is back from the send pill (Undo): the slot is there at once, and the surface grows
    // from `fromHeight`, the card's height before the box came back. Call it in the step that sets
    // `reply` to the box. `inFlow` as in foldReply.
    function unfoldReply(fromHeight, inFlow) {
        const from = surfaceShell.item?.running ? surfaceShell.item.rectNow().height : fromHeight
        replyOpen.stop()
        replyResize.stop()
        replyClose.stop()
        slotMotion.stop()
        replyOpacity = 1
        if (inFlow && Theme.motionScale > 0) {
            slotMotion.to = replyTarget
            slotMotion.start()
            return
        }
        replySpace = Qt.binding(() => root.replyTarget)
        moveSurface(from)
    }
    function moveSurface(from) {
        surfaceShell.active = false
        if (Theme.motionScale === 0 || Math.round(from) === finalHeight) {
            ringBack()
            return
        }
        surfaceShell.from = from
        surfaceShell.active = true
    }
    // A fold takes the box away at once: its focus ring goes with it, not over the ring's fade,
    // and comes back with the focus, or when the box has landed with the focus still in it.
    property bool replyRingOut: false
    onReplyFocusChanged: if (replyFocus) replyRingOut = false
    function ringBack() { if (hasReply && replyFocus) replyRingOut = false }
    NumberAnimation {
        id: slotMotion
        target: root
        property: "replySpace"
        duration: Theme.spring.smooth.duration * Theme.motionScale
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.spring.smooth.curve
        onFinished: {
            if (to === 0) return
            root.replySpace = Qt.binding(() => root.replyTarget)
            root.ringBack()
        }
    }
    Connections {
        target: Theme
        function onMotionScaleChanged() { if (Theme.motionScale === 0) surfaceShell.item?.finish() }
    }
    Loader {
        id: edgeLight
        anchors.fill: parent
        z: 2
        active: false
        sourceComponent: SendEdge {
            mode: root.edge
            radius: Theme.radiusLg
            viewport: root.viewport
            onDarkChanged: if (dark) Qt.callLater(edgeLight.release)
        }
        onLoaded: if (item.dark) Qt.callLater(release)
        function release() { if (item?.dark) active = false }
        Component.onCompleted: active = root.edge !== "" && root.edge !== "sent"
    }

    // Its buttons, its time and its chevron, at the end of its header (ReaderPane.places).
    function trails() {
        return [{ item: headerEnd, x: headerEnd.mapToItem(root, 0, 0).x, y: header.mapToItem(root, 0, 0).y, height: header.height }]
    }

    background: Item {
        // .hb-msg.is-focus: a collapsed card is one control, so its focus ring goes round the
        // whole card, outside the card shadow (shadow-card paints over it, as in CSS).
        FocusRing {
            visible: (root.collapsed && disclosure.visualFocus) || root.forceState === "focus"
            radius: Theme.radiusLg
        }
        // The ring is drawn first, under the card shadow, as CSS paints it. It comes in at once
        // and goes out over duration-fast.
        Rings {
            rings: [{ width: 1, color: Theme.accentSolid }]
            radius: Theme.radiusLg
            opacity: root.replyFocus ? 1 : 0
            visible: opacity > 0 && !root.replyRingOut
            Behavior on opacity {
                NumberAnimation {
                    id: ringFade
                    duration: ringFade.targetValue === 1 ? 0 : Theme.duration.fast * Theme.motionScale
                }
            }
        }
        // The card's surface while it moves on its own (foldReply, unfoldReply): from the height it
        // had to the one it has, with the card look at both ends.
        Loader {
            id: surfaceShell
            property real from: 0
            active: false
            // After the shell's own signal; a newer motion keeps its shell.
            function release(shell) {
                if (!shell || item !== shell || shell.running) return
                active = false
                root.ringBack()
            }
            sourceComponent: SendShell {
                id: shell
                from: Qt.rect(0, 0, root.width, surfaceShell.from)
                to: Qt.rect(0, 0, root.width, root.finalHeight)
                fromRadius: Theme.radiusLg
                toRadius: Theme.radiusLg
                fromColor: Theme.surfaceCard
                toColor: Theme.surfaceCard
                fromLevel: Theme.shadow.card
                toLevel: Theme.shadow.card
                spring: Theme.spring.smooth
                onFinished: Qt.callLater(surfaceShell.release, shell)
                Component.onCompleted: start()
            }
        }
        Surface {
            anchors.fill: parent
            visible: !root.surfaceMoving
            level: root.draft ? null : Theme.shadow.card
            radius: Theme.radiusLg
            color: root.showActive ? Theme.surfaceCardPressed : root.showHover ? Theme.surfaceCardHover : Theme.surfaceCard
            Behavior on color {
                enabled: root.ready && Theme.motionScale > 0 && !root.instantMotion
                ColorAnimation {
                    duration: Theme.duration.fast * Theme.motionScale
                    easing.type: Easing.BezierSpline
                    easing.bezierCurve: Theme.easing.standard
                }
            }
        }
        // A draft is not in the conversation yet: no shadow, a 1px line-strong ring inside.
        Rectangle {
            visible: root.draft
            anchors.fill: parent
            radius: Theme.radiusLg
            color: "transparent"
            border.width: 1
            border.color: Theme.lineStrong
        }
    }

    // Clicking anywhere on the short card uses the same disclosure as keyboard navigation. Hidden
    // on an open card, not only off: Qt's cursor search does not skip a disabled item, and this
    // one, over the whole card, gave the arrow over every link in the mail.
    MouseArea {
        id: compactHit
        z: 1
        anchors.fill: parent
        enabled: root.collapsed
        visible: enabled
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton
        onClicked: {
            disclosure.forceActiveFocus(Qt.MouseFocusReason)
            root.expandClicked()
        }
    }

    contentItem: Item {
        implicitWidth: header.implicitWidth + 2 * root.inset
        clip: true

        RowLayout {
            id: header
            anchors {
                left: parent.left; right: parent.right; top: parent.top
                leftMargin: root.inset; rightMargin: root.inset; topMargin: root.headerInset
            }
            spacing: 10
            Avatar {
                photoSource: root.photoSource
                name: root.from
                size: 32
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: false
                Layout.minimumWidth: 0
                spacing: 1
                RowLayout {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    spacing: 8
                    InlineAction {
                        Layout.fillWidth: true
                        Layout.leftMargin: -4
                        Layout.maximumWidth: Math.ceil(implicitWidth)
                        Layout.minimumWidth: 0
                        enabled: !root.collapsed
                        Accessible.ignored: root.collapsed
                        style: Theme.text.row
                        weight: 600
                        restColor: Theme.fg
                        hoverColor: Theme.fg
                        text: root.from
                        Accessible.description: qsTr("Show sender")
                        onClicked: root.senderClicked(this)
                    }
                    Badge {
                        objectName: "messageDraftBadge"
                        visible: root.draft
                        tone: "accent"
                        icon: "pencil"
                        text: qsTr("Draft")
                    }
                    Item { Layout.fillWidth: true }
                }
                Item {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    implicitHeight: Theme.text.caption.lineHeight
                    Label {
                        // As wide as when collapsed: the column widens while Reply and More go,
                        // and the elision would move along the line.
                        anchors { fill: parent; rightMargin: -actionSlot.width }
                        style: Theme.text.caption
                        color: Theme.fgMuted
                        elide: Text.ElideRight
                        text: root.snippet || root.email
                        opacity: Motion.outgoing(root.headerOpenness, root.handOver)
                        visible: opacity > 0
                        Accessible.ignored: true
                    }
                    Loader {
                        anchors { fill: parent; leftMargin: -4 }
                        active: root.opening
                        opacity: Motion.incoming(root.headerOpenness, root.handOver)
                        visible: opacity > 0
                        enabled: !root.collapsed
                        sourceComponent: RowLayout {
                        spacing: 0
                        InlineAction {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            Layout.maximumWidth: Math.ceil(implicitWidth)
                            style: Theme.text.caption
                            restColor: Theme.fgSubtle
                            hoverColor: Theme.fgMuted
                            enabled: !root.readOnly
                            text: root.email
                            trailingIcon: root.readOnly ? "" : "chevron-down"
                            trailingIconFlipped: root.details !== null
                            Accessible.checkable: true
                            Accessible.checked: root.details !== null
                            Accessible.description: root.details ? qsTr("Hide details") : qsTr("Show details")
                            onClicked: root.detailsClicked()
                        }
                        Item { Layout.fillWidth: true }
                        }
                    }
                }
            }
            // Reply and More reveal into the space after the sender. The timestamp and
            // disclosure keep the same position at the trailing edge throughout.
            RowLayout {
                id: headerEnd
                spacing: 0
                Item {
                    id: actionSlot
                    Layout.preferredWidth: root.headerOpenness * (actions.implicitWidth + header.spacing)
                    Layout.minimumWidth: Layout.preferredWidth
                    Layout.maximumWidth: Layout.preferredWidth
                    implicitHeight: actions.implicitHeight
                    clip: true
                    Loader {
                        id: actions
                        anchors { right: parent.right; rightMargin: header.spacing; verticalCenter: parent.verticalCenter }
                        active: root.opening
                        opacity: Motion.incoming(root.headerOpenness, root.handOver)
                        visible: opacity > 0
                        enabled: !root.collapsed
                        sourceComponent: RowLayout {
                        readonly property alias replyButton: replyButton
                        spacing: header.spacing
                        Button {
                            objectName: "messageEditDraftButton"
                            visible: root.draft
                            variant: "ghost"
                            size: "sm"
                            onCard: true
                            icon.name: "pencil"
                            text: qsTr("Edit draft")
                            onClicked: root.editDraftClicked()
                        }
                        IconButton {
                            objectName: "messageDiscardDraftButton"
                            visible: root.draft
                            size: "sm"
                            onCard: true
                            icon.name: "trash"
                            text: qsTr("Discard draft")
                            onClicked: root.discardDraftClicked()
                        }
                        IconButton {
                            id: replyButton
                            objectName: "messageReplyButton"
                            visible: !root.readOnly && !root.draft
                            active: root.replying
                            size: "sm"
                            onCard: true
                            icon.name: "reply"
                            text: qsTr("Reply")
                            kbd: Keymap.hint(root.replyAllFirst && root.canReplyAll ? "mail.replyAll" : "mail.reply")
                            onClicked: root.replyClicked()
                        }
                        IconButton {
                            visible: !root.readOnly && !root.draft && root.canReplyAll
                            size: "sm"
                            onCard: true
                            icon.name: "reply-all"
                            text: qsTr("Reply all")
                            kbd: Keymap.hint(root.replyAllFirst ? "mail.reply" : "mail.replyAll")
                            onClicked: root.replyAllClicked()
                        }
                        IconButton {
                            visible: !root.readOnly && !root.draft
                            size: "sm"
                            onCard: true
                            icon.name: "more"
                            text: qsTr("More actions")
                            onClicked: root.moreClicked(this)
                        }
                        }
                    }
                }
                Icon {
                    visible: root.starred
                    Layout.rightMargin: 6
                    name: "star-fill"
                    size: 13
                }
                // .hb-msg__unread
                Rectangle {
                    visible: root.collapsed && root.unread
                    Layout.rightMargin: 8
                    implicitWidth: 6
                    implicitHeight: 6
                    radius: 3
                    color: Theme.accentSolid
                    Accessible.role: Accessible.Graphic
                    Accessible.name: qsTr("Unread")
                }
                // SendStatus takes its place in this row (showSendStatus).
                MailTimestamp {
                    id: headerTime
                    // The compact card's click target sits above its header.
                    hoveredThroughCard: root.collapsed && compactHit.containsMouse
                        && contains(mapFromItem(compactHit, compactHit.mouseX, compactHit.mouseY))
                    exactTime: root.exactTime
                    style: Theme.text.caption
                    color: Theme.fgSubtle
                    font.features: { "tnum": 1 }
                    text: root.time
                }
            }
            IconButton {
                id: disclosure
                objectName: "messageDisclosure"
                size: "sm"
                onCard: true
                implicitWidth: 28
                implicitHeight: 28
                icon.name: "chevron-right"
                contentItem.rotation: 90 * root.headerOpenness
                ownFocusRing: !root.collapsed
                text: root.collapsed ? qsTr("Expand message from %1").arg(root.from)
                                     : qsTr("Collapse message from %1").arg(root.from)
                Accessible.checkable: true
                Accessible.checked: !root.collapsed
                Accessible.description: root.collapsed ? [root.snippet || root.email, root.exactTime || root.time].filter(Boolean).join(", ") : (root.exactTime || root.time)
                onClicked: root.collapsed ? root.expandClicked() : root.collapseClicked()
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
        }

        Loader {
            id: bodyLoader
            objectName: "messageBodyLoader"
            anchors {
                top: header.bottom; topMargin: root.bodyGap
                left: parent.left; right: parent.right
            }
            // A closed card with `keepBody` keeps its body: open again, it has its page, its
            // selection and its loaded images. Closed, it is transparent and takes no input.
            active: !root.collapsed || root.openness > 0 || root.keepBody
            enabled: !root.collapsed
            transform: Translate {
                y: root.bodySlideOffset
            }
            // Opening, fades in after a brief pause while unfolding; closing, gone before the
            // snippet comes back so the snippet never shows over its own first line.
            opacity: root.bodyRevealOpacity
            sourceComponent: bodyView
        }

        // The reply slot sits outside the body's Loader, so a box that moves or closes is never
        // destroyed with a body.
        ColumnLayout {
            id: replyColumn
            anchors {
                top: bodyLoader.bottom; topMargin: 18
                left: parent.left; right: parent.right
            }
            visible: root.hasReply || replyClose.running
            opacity: root.replyOpacity
            spacing: 0
            Separator {}
        }
    }

    Component {
        id: bodyView

        Item {
            implicitHeight: column.implicitHeight
            // The page has its final height (`HtmlBody.ready`), or the body is not a page.
            readonly property bool pageReady: bodyContent.item !== null && (bodyContent.item.ready ?? true)
            readonly property Item content: bodyContent.item

            ColumnLayout {
                id: column
                anchors {
                    left: parent.left; right: parent.right; top: parent.top
                    leftMargin: root.inset; rightMargin: root.inset
                }
                spacing: root.bodyGap

                Loader {
                    active: root.details !== null
                    visible: active
                    Layout.fillWidth: true
                    sourceComponent: root.details
                }

                Loader {
                    active: root.notice !== null
                    visible: active && item?.shown !== false
                    Layout.fillWidth: true
                    sourceComponent: root.notice
                }

                Loader {
                    active: root.bodyState !== "" || root.holdingStatus
                    visible: active
                    Layout.fillWidth: true
                    sourceComponent: bodyStatus
                }

                Loader {
                    id: bodyContent
                    active: root.bodyComponent !== null && root.bodyState === ""
                    visible: active
                    // Under the held skeleton: it prepares hidden and takes no height.
                    opacity: root.holdingStatus ? 0 : 1
                    Behavior on opacity {
                        enabled: Theme.motionScale > 0 && !root.instantMotion
                        NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.OutCubic }
                    }
                    Layout.preferredHeight: root.holdingStatus ? 0 : -1
                    Layout.fillWidth: true
                    Layout.leftMargin: root.html ? -root.inset : 0
                    Layout.rightMargin: root.html ? -root.inset : 0
                    sourceComponent: root.html ? htmlFrame : root.bodyComponent
                }

                // .hb-msg__tilerow: the tiles wrap in a row, 8px apart, and never grow; "Save all (n)"
                // sits at the right, 10px above the bottom, with 2 or more files. Narrow:
                // one tile per row at the card's width (.hb-tiles-stack).
                GridLayout {
                    id: files
                    readonly property alias tiles: tiles
                    Component.onCompleted: root.filesRow = files
                    visible: root.attachments.length > 0
                    Layout.fillWidth: true
                    Layout.fillHeight: false
                    flow: root.narrowFiles ? GridLayout.TopToBottom : GridLayout.LeftToRight
                    columns: root.narrowFiles ? 1 : 2
                    columnSpacing: 12
                    rowSpacing: 8
                    Flow {
                        id: tileFlow
                        Layout.fillWidth: true
                        spacing: 8
                        Repeater {
                            id: tiles
                            // By count: a change of a file's state updates its tile, never makes a
                            // new one (focus, an open menu and thumbnails stay).
                            model: root.attachments.length
                            delegate: AttachmentTile {
                                id: tile
                                required property int index
                                readonly property var modelData: root.attachments[index] ?? ({ name: "", size: "" })
                                width: root.narrowFiles ? tileFlow.width : implicitWidth
                                narrow: root.narrowFiles
                                inert: root.readOnly || (modelData.inert ?? false)
                                note: modelData.note ?? ""
                                name: modelData.name
                                size: modelData.size
                                kind: modelData.kind ?? "other"
                                source: modelData.source ?? ""
                                thumbnailSource: modelData.thumbnail ?? ""
                                phase: modelData.phase ?? "rest"
                                progress: modelData.progress ?? -1
                                offline: modelData.offline ?? false
                                runsCode: modelData.runsCode ?? false
                                menuOpen: modelData.menuOpen ?? false
                                dragging: modelData.dragging ?? false
                                onPreviewClicked: root.attachmentPreviewClicked(index)
                                onSaveClicked: root.attachmentDownloadClicked(index)
                                onShowClicked: root.attachmentShowClicked(index)
                                onRetryClicked: root.attachmentRetryClicked(index)
                                onCopyRequested: root.attachmentCopyRequested(index)
                                onOpenInAppRequested: root.attachmentOpenInAppRequested(index)
                                onMoreClicked: anchor => root.attachmentMenuRequested(index, anchor, 0, anchor.height + Theme.space1, anchor.visualFocus)
                                onContextRequested: (x, y, keyboard) => root.attachmentMenuRequested(index, tile, x, y, keyboard)
                                onStepRequested: delta => tiles.itemAt(index + delta)?.forceActiveFocus(Qt.TabFocusReason)
                                onDragStarted: root.attachmentDragStarted(index)
                            }
                        }
                    }
                    TextLink {
                        objectName: "saveAll"
                        visible: root.attachments.length > 1 && !root.readOnly
                        Layout.alignment: root.narrowFiles ? Qt.AlignRight : Qt.AlignRight | Qt.AlignBottom
                        Layout.bottomMargin: root.narrowFiles ? 0 : 10
                        text: qsTr("Save all (%1)").arg(root.attachments.length)
                        onClicked: root.saveAllClicked()
                    }
                }
            }
        }
    }

    // A body that is not here: the snippet (.hb-msg__pending, fg-muted, none when deleted), then
    // 12 px under it the skeleton lines (after delay-skeleton) and the slow line (after
    // delay-slow-status), or the status line (.hb-msg__status: 13/18, a 14 px icon, gap 8).
    Component {
        id: bodyStatus

        ColumnLayout {
            id: pending
            spacing: 12
            readonly property var line: ({
                offline: ["wifi-off", qsTr("This message is not on this computer yet. Connect to the internet to read it."), ""],
                failed: ["alert", qsTr("This message did not download."), qsTr("Try again")],
                busy: ["clock", qsTr("%1 asked Hyperbox to wait. The message downloads at %2.").arg(root.bodyProvider)
                    .arg(new Date(root.bodyRetryAt).toLocaleTimeString(Format.locale, Locale.ShortFormat)), ""],
                deleted: ["trash", qsTr("This message was deleted on the server."), ""]
            })[root.bodyState] ?? null

            Label {
                objectName: "bodySnippet"
                visible: root.bodyState !== "deleted" && text !== ""
                Layout.fillWidth: true
                style: Theme.text.body
                color: Theme.fgMuted
                wrapMode: Text.WordWrap
                text: root.snippet === "" ? "" : root.snippet.endsWith("…") ? root.snippet : root.snippet + "…"
            }
            // .hb-msg__fetch: the skeleton lines, then the slow line. Each download waits its own
            // delays: delay-skeleton for the lines, delay-slow-status for the slow line.
            ColumnLayout {
                id: fetch
                objectName: "bodyFetch"
                // The skeleton also stays while the page that came prepares (`holdingStatus`).
                readonly property bool downloading: root.bodyState === "downloading" || root.bodyState === "" && root.holdingStatus
                readonly property string label: root.bodyProgress !== ""
                    ? qsTr("Downloading the message · %1").arg(root.bodyProgress) : qsTr("Downloading the message…")
                visible: downloading
                Layout.fillWidth: true
                spacing: 12
                Skeleton {
                    Layout.fillWidth: true
                    // Its bars' maximum follows its width: without this, its own maximum is 0.
                    Layout.maximumWidth: Number.POSITIVE_INFINITY
                    lines: [92, 100, 64]
                    color: Theme.surfaceCardPressed
                    // At once: the card opened on the click, and its body area is never empty.
                    delay: 0
                    pending: fetch.downloading
                    label: fetch.label
                }
                Label {
                    objectName: "bodySlow"
                    visible: slow.done
                    Layout.fillWidth: true
                    style: Theme.text.row
                    color: Theme.fgSubtle
                    wrapMode: Text.WordWrap
                    font.features: { "tnum": 1 }
                    Accessible.ignored: true
                    text: fetch.label
                }
                Timer {
                    id: slow
                    property bool done: false
                    interval: Theme.timing.delaySlowStatus
                    running: root.bodyState === "downloading"
                    onRunningChanged: if (running) done = false
                    onTriggered: done = true
                }
            }
            RowLayout {
                objectName: "bodyStatusLine"
                visible: pending.line !== null
                Layout.fillWidth: true
                spacing: 8
                Accessible.role: Accessible.StatusBar
                Accessible.name: statusText.text
                Icon {
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 2
                    name: pending.line?.[0] || "alert"
                    size: 14
                    color: Theme.fgMuted
                }
                Label {
                    id: statusText
                    // As wide as its text, wrapping when the card is narrower; the link follows it.
                    Layout.fillWidth: true
                    Layout.maximumWidth: Math.ceil(implicitWidth)
                    style: Theme.text.row
                    color: Theme.fgMuted
                    wrapMode: Text.WordWrap
                    font.features: { "tnum": 1 }
                    text: pending.line?.[1] ?? ""
                }
                TextLink {
                    id: statusLink
                    objectName: "bodyRetry"
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 1
                    Layout.leftMargin: -2
                    visible: text !== ""
                    text: pending.line?.[2] ?? ""
                    onClicked: root.bodyRetryClicked()
                }
                Item { Layout.fillWidth: true }
            }
        }
    }

    // .hb-msg__body--html: a 1px line, then the page. Last in the card, the page is cut to the
    // card's bottom corners (a mask on this one item; the reader is not a list, docs/adr/0002).
    Component {
        id: htmlFrame

        ColumnLayout {
            readonly property bool ready: page.item !== null && (page.item.ready ?? true)
            spacing: 0
            Separator {}
            Loader {
                id: page
                readonly property bool last: root.attachments.length === 0 && !root.hasReply
                Layout.fillWidth: true
                sourceComponent: root.bodyComponent
                // On for the page's life: a layer that turns on or off while the window resizes
                // crashes Qt in QQuickShaderEffectSource::itemGeometryChanged (AttachmentTile).
                layer.enabled: Graphics.shaders
                layer.effect: MultiEffect {
                    maskEnabled: true
                    maskSource: corners
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1
                }
                Rectangle {
                    id: corners
                    anchors.fill: parent
                    visible: false
                    layer.enabled: true
                    topLeftRadius: 0
                    topRightRadius: 0
                    bottomLeftRadius: page.last ? Theme.radiusLg : 0
                    bottomRightRadius: page.last ? Theme.radiusLg : 0
                }
            }
        }
    }
}
