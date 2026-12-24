import QtQuick
import Hyperbox.Ui

// The thread pane opens, closes and takes the list's place (Full view) in one motion: the reader's
// near edge moves from where it is to where it goes, over the list. The change resizes the list
// and lays out the open mail again, which no frame has room for, so the app does it once under
// stills of the panes, and only the stills move, on the render thread (Animators).
//     PaneMotion { id: motion; list: listPane; reader: shownReader; able: true }
//     motion.run(() => paneOpen = true)
// A run in the middle of another one goes on from what is on the screen.
// Its time and its ease are the sidebar's (WorkspaceDockMotion): both are panes that open and close.
Rectangle {
    id: root

    required property ListPane list
    // The pane in the reader's place, or null when the list is alone.
    required property Item reader
    // The reader is under the list, not beside it.
    property bool vertical: false
    // The panes are on the screen, and a motion may show.
    property bool able: true
    property bool islands: false
    property real gap: 0

    readonly property bool running: phase !== ""
    readonly property color ground: islands ? Theme.island : Theme.canvas
    readonly property real corner: islands ? Theme.radiusMd : 0

    // "": at rest. stills: the panes' pictures are being taken. layout: the change is done, and
    // the panes take their new sizes. moving.
    property string phase: ""
    property var change: null
    property real startedAt: 0

    // Not seen, but drawn: Qt takes no picture of a hidden item, and a picture that comes late
    // shows the panes after the change, or nothing.
    readonly property real unseen: 0.004

    // The list's pictures: before the change, after it, and one for a run in the middle of this
    // one, which still shows the first two when it needs the next.
    property list<PaneStill> stills: [still1, still2, still3]
    readonly property PaneStill oldList: stills[0]
    readonly property PaneStill newList: stills[1]
    // The reader's, the same way.
    property list<PaneStill> readers: [reader1, reader2, reader3]
    readonly property PaneStill oldReader: readers[0]
    readonly property PaneStill newReader: readers[1]
    // The list shows before and after the change.
    property bool stays: false

    visible: running
    clip: true

    function run(apply, moving = true) {
        settle()
        if (!moving || !able || Theme.motionScale === 0) {
            finish()
            apply()
            return
        }
        if (!running) {
            const edge = edgeOf(reader)
            cover.x = vertical ? 0 : edge
            cover.y = vertical ? edge : 0
            // The panes themselves show until their pictures are there.
            opacity = unseen
            oldList.opacity = oldReader.opacity = 1
        }
        change = apply
        // A pane that is going out stays in the picture when it comes back in. A picture that is
        // on the screen stays there; it stops at what it shows.
        if (newList.sourceItem) newList.freeze()
        else if (list.visible) oldList.take(list)
        if (newReader.sourceItem) newReader.freeze()
        else if (reader) oldReader.take(reader)
        phase = "stills"
        late.restart()
    }
    // Does the change that waits for the stills.
    function settle() {
        if (phase !== "stills") return
        if (motion.running) {
            const at = a => Motion.value(a.from, a.to, Theme.easing.standard, startedAt, a.duration)
            const edgeX = at(coverX), edgeY = at(coverY), listX = at(asideX)
            motion.stop()
            cover.x = edgeX
            cover.y = edgeY
            asideX.target.x = listX
        }
        stays = list.visible
        if (stays) morph.hold()
        if (newList.sourceItem) stills = [stills[1], stills[2], stills[0]]
        readerMorph.hold(placesOf(reader))
        if (newReader.sourceItem) readers = [readers[1], readers[2], readers[0]]
        const apply = change
        change = null
        phase = "layout"
        opacity = 1
        apply()
        stays = stays && list.visible
        oldList.opacity = 1
        newList.opacity = unseen
        if (list.visible) newList.take(list, true)
        // The parts on the screen stand for the picture they were cut from.
        oldReader.opacity = readerMorph.running ? unseen : 1
        newReader.opacity = unseen
        if (reader) newReader.take(reader, true)
        late.restart()
    }
    function begin() {
        phase = "moving"
        const time = Theme.fade(Theme.duration.slow)
        const edge = edgeOf(reader)
        coverX.from = cover.x
        coverX.to = vertical ? 0 : edge
        coverY.from = cover.y
        coverY.to = vertical ? edge : 0
        stills[2].sourceItem = null
        readers[2].sourceItem = null
        if (stays) morph.start(oldList, newList, time)
        else morph.stop()
        const both = oldReader.sourceItem !== null && newReader.sourceItem !== null
        if (both) readerMorph.start(oldReader, newReader, placesOf(reader), time)
        else readerMorph.rest()
        oldReader.opacity = !both && oldReader.sourceItem ? 1 : unseen
        newReader.opacity = !both && newReader.sourceItem ? 1 : unseen
        // The list goes a little aside under a reader that takes its place, and comes back.
        const shown = newList.sourceItem ? newList : oldList
        asideX.target = shown
        asideX.from = stays || vertical ? 0 : oldList.sourceItem ? oldList.x : -Theme.pushOffset
        asideX.to = newList.sourceItem || vertical ? 0 : -Theme.pushOffset
        oldList.opacity = shown === oldList ? 1 : unseen
        shown.x = asideX.from
        shown.opacity = 1
        for (const a of [coverX, coverY, asideX]) a.duration = time
        startedAt = Date.now()
        motion.start()
    }
    // To the end at once.
    function finish() {
        settle()
        motion.stop()
        end()
    }
    function end() {
        phase = ""
        late.stop()
        morph.stop()
        readerMorph.stop()
        for (const still of [...stills, ...readers]) {
            still.sourceItem = null
            still.x = 0
        }
    }
    function next() {
        if (phase === "stills") settle()
        else if (phase === "layout") begin()
    }

    function placesOf(item) { return item?.places?.() ?? null }
    // Where the reader begins; past the end when there is none.
    function edgeOf(item) {
        if (!item) return (vertical ? height : width) + gap
        const at = item.mapToItem(root, 0, 0)
        return Math.round(vertical ? at.y : at.x)
    }
    onWidthChanged: if (phase === "moving") finish()
    onHeightChanged: if (phase === "moving") finish()
    onAbleChanged: if (!able) finish()

    // A frame takes the stills, or gives the panes their new sizes; the next one goes on, when
    // no still is on its way: Qt can take one a frame late, and it would show the change. The
    // signal comes on this thread before each frame is taken over by the render thread; an
    // animation's tick can come twice before the first one is.
    property bool framed: false
    readonly property bool taking: still1.taking || still2.taking || still3.taking
        || reader1.taking || reader2.taking || reader3.taking
    onPhaseChanged: {
        framed = false
        Window.window?.update()
    }
    Connections {
        target: root.Window.window
        enabled: root.phase === "stills" || root.phase === "layout"
        function onAfterAnimating() {
            if (root.framed && (!root.taking || root.phase === "layout")) return root.next()
            root.framed = true
            root.Window.window.update()
        }
    }
    // A window that draws no frames.
    Timer {
        id: late
        interval: 150
        onTriggered: root.next()
    }

    component Still: ShaderEffectSource {
        // Its picture is asked for and not taken yet.
        property bool taking: false
        function grab() {
            taking = true
            scheduleUpdate()
        }
        onScheduledUpdateCompleted: taking = false
        onSourceItemChanged: if (!sourceItem) taking = false
    }
    component PaneStill: Still {
        // The pane as it is, at its own size: one picture, or one that follows it.
        function take(item, following = false) {
            live = following
            sourceItem = item
            width = following ? Qt.binding(() => item.width) : item.width
            height = following ? Qt.binding(() => item.height) : item.height
            if (!following) grab()
        }
        // Stays as it is when the pane changes.
        function freeze() {
            live = false
            width = width
            height = height
        }
    }
    PaneStill { id: still1 }
    PaneStill { id: still2 }
    PaneStill { id: still3 }
    // The list shows before and after the change: its parts move.
    ListMorph { id: morph; anchors.fill: parent; z: 1; list: root.list }
    Rectangle {
        id: cover
        width: root.width
        height: root.height
        z: 2
        color: root.ground
        radius: root.corner
        // A page wider than its place never lies over the list.
        Item {
            anchors.fill: parent
            clip: true
            PaneStill { id: reader1 }
            PaneStill { id: reader2 }
            PaneStill { id: reader3 }
            // The reader shows before and after the change: its parts move.
            ReaderMorph { id: readerMorph; width: root.width; height: root.height; ground: root.ground }
        }
        // The line, or the gap between two islands, before the reader.
        Rectangle {
            x: root.vertical ? 0 : -width
            y: root.vertical ? -height : 0
            width: root.vertical ? parent.width : root.islands ? root.gap : 1
            height: !root.vertical ? parent.height : root.islands ? root.gap : 1
            color: root.islands ? root.color : Theme.line
        }
    }
    // The islands' round corners at the stage's sides.
    Rectangle {
        anchors { fill: parent; margins: -border.width }
        z: 3
        visible: root.islands
        color: "transparent"
        radius: root.corner + border.width
        border { width: root.corner; color: root.color }
    }

    component Move: XAnimator { easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
    component MoveY: YAnimator { easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
    ParallelAnimation {
        id: motion
        onFinished: if (root.phase === "moving") root.end()
        Move { id: coverX; target: cover }
        MoveY { id: coverY; target: cover }
        Move { id: asideX; target: still1 }
    }
}
