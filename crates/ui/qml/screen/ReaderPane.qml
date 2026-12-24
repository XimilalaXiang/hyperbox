import QtQuick
import QtQml.Models
import QtQuick.Layouts
import QtQuick.Templates as T
import Hyperbox.Ui

// The reading pane: the toolbar, then a page that scrolls. Its children stack in a column on the
// page, with the reader padding (--reader-pad) on both sides, so they line up with the toolbar.
//
//     ReaderPane {
//         ThreadHeader { Layout.fillWidth: true; … }
//         MessageCard { Layout.fillWidth: true; … }
//     }
ColumnLayout {
    id: root

    default property alias content: page.data
    property alias toolbar: toolbar
    // The scrolling page, for content that depends on what is on screen (HTML mail views).
    readonly property alias flickable: scroll
    // The person used the page: a press anywhere on it (not a right press), or a scroll.
    signal used()
    // Pinch and Ctrl+wheel over the page ask the owner for a text zoom.
    property bool zoomable: false
    signal zoomStepped(int steps)
    signal zoomRequested(real scale)
    // The pinch's fixed point, in the page's coordinates.
    property point pinchOrigin
    // The pinch's scale so far; under reduced motion the column does not show it.
    property real pinchScale: 1
    function beginPinch(center) {
        pinchSettle.stop()
        stopGlide()
        pinchScale = 1
        pinchOrigin = Qt.point(center.x + scroll.contentX, center.y + scroll.contentY)
    }
    // The column scales around the fixed point: x and y follow the scale, so Animators that run
    // the same curve keep the point where it is.
    function pinchTo(scale) {
        pinchScale = scale
        if (Theme.motionScale === 0) return
        frame.scale = scale
        frame.x = pinchOrigin.x * (1 - scale)
        frame.y = pinchOrigin.y * (1 - scale)
    }
    // `zoomed`: the text took a new zoom and lays out at it, so the column goes back at once;
    // else it springs back from the scale on screen.
    function endPinch(zoomed) {
        if (zoomed || frame.scale === 1 || Theme.motionScale === 0) {
            pinchSettle.stop()
            frame.scale = 1
            frame.x = 0
            frame.y = 0
            return
        }
        const ms = GestureMotion.settleDuration(frame.y, 0)
        pinchShrink.from = frame.scale
        pinchX.from = frame.x
        pinchY.from = frame.y
        pinchSettle.duration = ms
        pinchSettle.restart()
    }
    property bool toolbarVisible: true
    // --reader-pad: 40 px; narrow windows use 24 px.
    property int readerPad: 40
    // The thread column stops at 820 px and centers in a wide reader (README "Reader in a wide
    // window"); the toolbar uses the same inset, so its buttons line up with the column.
    readonly property int columnPad: Math.max(readerPad, Math.floor((width - Theme.readerColumnMax) / 2))
    // The thread header's subject line (ThreadHeader.title): once it has scrolled under the
    // toolbar, the toolbar shows the subject.
    property Item subjectItem: null
    readonly property bool subjectPassed: {
        scroll.contentY; scroll.contentHeight // mapToItem is not tracked
        return !!subjectItem && subjectItem.visible
            && subjectItem.mapToItem(scroll.contentItem, 0, subjectItem.height).y <= scroll.contentY
    }

    // Where each part of the pane is now, for the motion between two of its sizes (ReaderMorph): the
    // column's sides and the page's top, the toolbar's `parts`, and the page's `blocks` from the top
    // of the view. A block's `trails` ({ item, x, y, height }, from the top down) are what hangs on
    // its right end; a child of the page tells its own by `trails()`. The children of one with
    // `holdsBlocks` are blocks too.
    function places() {
        const top = toolbar.visible ? toolbar.height : 0
        const blocks = []
        const add = item => {
            if (!item.visible || item.height <= 0) return
            if (item.holdsBlocks) return [...item.children].forEach(add)
            blocks.push({ item, y: item.mapToItem(root, 0, 0).y - top, height: item.height, trails: item.trails?.() ?? [] })
        }
        for (const item of [...page.children]) add(item)
        return { width, height, top, left: columnPad, right: width - columnPad, parts: toolbar.visible ? toolbar.places() : {}, blocks }
    }

    // An opened thread shows its newest message (owner, 2026-11-12). `follow()` keeps `anchor`
    // in view while the content grows (bodies that show over several frames, HTML views that
    // measure late), until the user scrolls by hand: the anchor's top stays at the top of the
    // pane when the rest of the page below it is taller than the pane, else the page stays at
    // its bottom. An anchor that starts in the top half of the pane shows with the page's top
    // (the subject, the account and the folders), not at the top of the pane.
    property Item anchor: null
    property bool following: false
    function follow() {
        // A scroll of the last thread neither moves nor ends in this one.
        scroller.halt()
        scroll.cancelFlick()
        scroll.contentY = scroll.originY
        held = null
        following = true
        place()
        // The bar shows how long the thread is (it stays hidden when the thread fits).
        bar.peek()
    }
    // The page stays where the person is: it holds the item at the top of the pane, so cards
    // made above it later (the older cards of a long thread) do not push the page down.
    // `topItem(y)` gives that item for a place on the page.
    property var topItem: null
    function stay() {
        following = false
        held = null
        const item = topItem ? topItem(scroll.contentY) : null
        if (item) hold(item)
    }
    // `held` keeps its place on screen while content above it grows (an open card whose body
    // measures late), until the user scrolls or `stay()` (a fold's step: rule 5, the reader
    // never jumps).
    property Item held: null
    property real heldTop: 0
    // `held` and the items it is in (a row in a fold's block): a move of any of them moves it.
    readonly property var heldChain: {
        const chain = []
        for (let item = held; item && item !== scroll.contentItem; item = item.parent) chain.push(item)
        return chain
    }
    // How far the page's bounds moved contentY since `held` was last placed: a page that gets
    // shorter clamps contentY at once, before the layout moves `held`, and keep() must not count
    // that move twice. It lasts one layout pass.
    property real boundsFix: 0
    function hold(item) {
        following = false
        held = item
        heldTop = item.mapToItem(scroll.contentItem, 0, 0).y
        boundsFix = 0
    }
    function keep() {
        if (!held) return
        const top = held.mapToItem(scroll.contentItem, 0, 0).y
        const bottom = Math.max(scroll.originY, scroll.originY + scroll.contentHeight - scroll.height)
        scroll.contentY = Math.max(scroll.originY, Math.min(bottom, scroll.contentY - boundsFix + top - heldTop))
        heldTop = top
        boundsFix = 0
    }
    function endBoundsFix() { boundsFix = 0 }
    // Content that takes the place of a loading state the person saw comes in over duration-base
    // (Skeleton: "the host crossfades real content in").
    function fadeIn() { contentFade.restart() }
    OpacityAnimator {
        id: contentFade
        target: frame
        from: 0
        to: 1
        duration: Theme.fade(Theme.duration.base)
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
    }
    ParallelAnimation {
        id: pinchSettle
        property int duration: 0
        ScaleAnimator { id: pinchShrink; target: frame; to: 1; duration: pinchSettle.duration; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
        XAnimator { id: pinchX; target: frame; to: 0; duration: pinchSettle.duration; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
        YAnimator { id: pinchY; target: frame; to: 0; duration: pinchSettle.duration; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
    }
    // The page shows `dy` px off its place and glides back on the render thread: a step that
    // changes the page's height at once (a send's fold, a card that rises) keeps what the person
    // sees, and the page moves after it with no layout pass per frame. A glide that runs takes
    // over from where the page is. A pinch stops it, and so does a window that hides (it does not
    // draw, and the glide would wait there).
    function glide(dy, curve, duration) {
        if (frame.scale !== 1 || pinchSettle.running) return
        glideMotion.stop() // writes back where the page is
        const from = frame.y + dy
        frame.y = 0
        if (Math.abs(from) < 0.5 || duration <= 0) return
        glideMotion.from = from
        glideMotion.duration = duration
        glideMotion.easing.bezierCurve = curve
        glideMotion.start()
    }
    function stopGlide() {
        if (!glideMotion.running) return
        glideMotion.stop()
        frame.y = 0
    }
    // The next change of the page's height that moves the scroll position (a page that gets
    // shorter at its end) glides instead of jumping: the content keeps its place on screen.
    function glideNextClamp(curve, duration) {
        clampGlide = { curve, duration }
    }
    // Until the next frame's layout, which brings that change.
    property var clampGlide: null
    Connections {
        target: root.Window.window
        enabled: root.clampGlide !== null
        function onAfterAnimating() { root.clampGlide = null }
    }
    YAnimator {
        id: glideMotion
        target: frame
        to: 0
        easing.type: Easing.BezierSpline
    }
    Connections {
        target: root.Window.window
        enabled: glideMotion.running
        function onVisibleChanged() { if (!root.Window.window.visible) root.stopGlide() }
    }
    // A Tab or Shift+Tab onto a part of the page out of view scrolls it in, with 24 px around
    // it; a part taller than the view shows its top. A click does not move the page.
    function reveal(item) {
        if (item === scroll || !inPage(item)) return
        if (item.focusReason !== Qt.TabFocusReason && item.focusReason !== Qt.BacktabFocusReason) return
        const top = item.mapToItem(scroll.contentItem, 0, 0).y - 24
        const below = top + item.height + 48 - (scroll.contentY + scroll.height)
        if (top < scroll.contentY) scroller.scrollBy(scroll.contentY - top)
        else if (below > 0) scroller.scrollBy(-Math.min(below, top - scroll.contentY))
    }
    function inPage(item) {
        for (let p = item; p; p = p.parent)
            if (p === scroll) return true
        return false
    }
    // A part of the page with the focus that goes away (its card closes, E, #, J or K changes the
    // thread) leaves the focus on the page, not on the window: the next Tab and the reading keys
    // go on from here.
    property bool focusInPage: false
    Connections {
        target: root.Window.window
        function onActiveFocusItemChanged() {
            const item = root.Window.activeFocusItem
            // The focus goes to the nearest scope: the window, or the page's own Pane.
            const lost = !item || item === root.Window.contentItem || item === frame
            if (root.focusInPage && lost && root.visible && root.Window.window.active) {
                scroll.forceActiveFocus()
                return
            }
            root.focusInPage = !!item && root.inPage(item)
            root.reveal(item)
        }
    }
    function place() {
        if (!following || !anchor || !anchor.visible) return
        const top = anchor.mapToItem(scroll.contentItem, 0, 0).y
        if (top - scroll.originY < scroll.height / 2) {
            scroll.contentY = scroll.originY
            return
        }
        const bottom = Math.max(scroll.originY, scroll.originY + scroll.contentHeight - scroll.height)
        scroll.contentY = Math.max(scroll.originY, Math.min(top, bottom))
    }
    // The wheel or touchpad, a touch drag and the scroll bar end it.
    readonly property bool scrolledByHand: scroller.scrolling || scroll.dragging || scroll.flicking || bar.pressed
    // A scroll by hand ends following; when it stops, the page holds the new top item.
    onScrolledByHandChanged: if (scrolledByHand || !following) stay()
    onAnchorChanged: place()
    Connections {
        target: root.anchor
        function onYChanged() { root.place() }
        function onHeightChanged() { root.place() }
        function onVisibleChanged() { root.place() }
    }
    // An int model: an array of items as the model made every delegate again on each hold (10 ms).
    Instantiator {
        model: root.heldChain.length
        delegate: Connections {
            required property int index
            target: root.heldChain[index] ?? null
            function onYChanged() { root.keep() }
        }
    }

    Layout.fillWidth: true
    Layout.fillHeight: true
    // reader-width-min: the 52ch body plus padding. Preferred = minimum, so the reader has nothing
    // to give back when space runs short: the list gives way first. It grows into free space.
    Layout.minimumWidth: Theme.readerWidthMin
    Layout.preferredWidth: Theme.readerWidthMin
    spacing: 0

    ReaderToolbar {
        id: toolbar
        Layout.fillWidth: true
        visible: root.toolbarVisible
        readerPad: root.columnPad
        subjectShown: root.subjectPassed
    }

    Flickable {
        id: scroll
        Layout.fillWidth: true
        Layout.fillHeight: true
        onContentHeightChanged: root.place()
        onHeightChanged: root.place()
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        // A mouse drag selects text, it does not move the page (touch still does). The wheel and
        // the touchpad scroll it natively, also over HTML mail (WheelScroller, docs/adr/0008).
        acceptedButtons: Qt.NoButton
        // F6 gives the page the focus; the reading keys scroll it, also from a button in a card
        // that does not use the key. Content that takes the keys first (an HTML mail page) hands
        // them here.
        Keys.onPressed: event => scroller.key(event)
        function readingKey(event) { scroller.key(event) }

        WheelScroller {
            id: scroller
            flickable: scroll
            overscroll: true
            onUsed: root.used()
        }
        // Reader zoom: a pinch scales the column on the GPU around the fingers while they move;
        // the owner picks the zoom step on release (zoomRequested) and calls endPinch().
        Gestures.zoom: root.zoomable
        Gestures.onZoomBegan: center => root.beginPinch(center)
        Gestures.onZoomMoved: (scale, center) => root.pinchTo(scale)
        Gestures.onZoomEnded: velocity => root.zoomRequested(root.pinchScale)
        Gestures.onZoomStepped: (steps, center) => root.zoomStepped(steps)
        T.ScrollBar.vertical: ScrollBar {
            id: bar
            scrolling: scroller.scrolling
            onPressedChanged: if (pressed) root.used()
        }

        // .hb-reader__scroll: padding 4px var(--reader-pad) 24px, gap 6px. The thread column stops at
        // 820 px and centers in a wide reader (README "Reader in a wide window").
        T.Pane {
            id: frame
            transformOrigin: Item.TopLeft
            width: scroll.width // scroll content is as wide as its viewport
            // T.Pane has no implicit size of its own: the page is as tall as its content, so the
            // reader scrolls when the thread is taller than the pane.
            implicitHeight: Math.round(implicitContentHeight + topPadding + bottomPadding)
            // contentHeight follows it here, so that keep() knows how far the bounds moved the page.
            Component.onCompleted: scroll.contentHeight = implicitHeight
            onImplicitHeightChanged: {
                const y = scroll.contentY
                scroll.contentHeight = implicitHeight
                if (root.clampGlide) {
                    const glide = root.clampGlide
                    root.clampGlide = null
                    if (scroll.contentY !== y) root.glide(scroll.contentY - y, glide.curve, glide.duration)
                }
                if (!root.held || scroll.contentY === y) return
                root.boundsFix += scroll.contentY - y
                Qt.callLater(root.endBoundsFix)
            }
            topPadding: 4
            leftPadding: root.columnPad
            rightPadding: leftPadding
            bottomPadding: 24

            contentItem: ColumnLayout {
                id: page
                spacing: 6
            }
        }
    }
}
