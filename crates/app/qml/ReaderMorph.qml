import QtQuick
import Hyperbox.Ui

// The thread pane between two of its sizes (Full view): each button of the toolbar, each card and
// what stands at a card's end (its time, its buttons) go from their place in the old layout to
// their place in the new one. The parts are cut out of the pictures of the two layouts
// (PaneMotion), so only pictures move, on the render thread.
//     morph.hold(places); …the change, laid out…; morph.start(oldPicture, newPicture, places, duration)
// The places are ReaderPane.places(); a pane with none (a summary) has its content in the middle.
Item {
    id: root

    required property color ground

    property bool running: false
    property var was: null
    property var now: null
    // Where the parts are on the screen when a run starts in the middle of another one.
    property var held: null

    // The end of a card that has only its border: its round corners.
    readonly property int edge: 16
    // Half the gap between two cards: their shadows, and the line of a fold.
    readonly property int halo: 3
    // Empty space that a card's end keeps before it.
    readonly property int room: 8
    property real narrowWidth: 0
    property real pageTop: 0
    // Wider than any place of a part, for the parts that hang on their right edge.
    readonly property real span: width * 2

    visible: running

    // Notes the pane before its change, and stops a run at what it shows. A pane that is on its way
    // out keeps the places it had.
    function hold(places) {
        held = null
        if (running) {
            const blocks = [], parts = {}
            for (let i = 0; i < base.count; i++) blocks.push({ item: base.itemAt(i).modelData.item, y: base.itemAt(i).hold().y })
            for (const layer of [near, wideEnds, narrowEnds])
                for (let i = 0; i < layer.count; i++) layer.itemAt(i).hold()
            for (const buttons of [staying, leaving, arriving])
                for (let i = 0; i < buttons.count; i++) parts[buttons.itemAt(i).modelData.name] = buttons.itemAt(i).hold()
            held = { same: whole.count === 0, blocks, parts, column: column.hold(), end: end.hold(), clip: clip.hold(), unclip: unclip.hold(),
                     narrow: Math.max(narrowFade.hold(), narrowEndFade.hold()), arrive: arriveFade.hold(), leave: leaveFade.hold() }
        }
        if (places) was = places
    }
    // Nothing moves, and the places stay for a pane that comes back before it is gone.
    function rest() {
        const kept = was
        stop()
        was = kept
    }
    function start(before, after, places, duration) {
        now = places
        const same = !!was?.blocks && !!now?.blocks
        // Parts of another kind of page tell nothing about these.
        if (held?.same !== same) held = null
        pageTop = same ? now.top : 0
        const from = same ? was : centred(before), to = same ? now : centred(after)
        const widens = to.width > from.width || (to.width === from.width && to.height > from.height)
        const first = { picture: before, at: from }, last = { picture: after, at: to }
        const wide = widens ? last : first, narrow = widens ? first : last

        const column0 = from.right - from.left, column1 = to.right - to.left
        column.go(held?.column ?? Qt.point(from.left, 0), Qt.point(to.left, 0), duration)
        end.go(held?.end ?? Qt.point(column0, 0), Qt.point(column1, 0), duration)
        clip.go(held?.clip ?? Qt.point(column0 - edge - span, 0), Qt.point(column1 - edge - span, 0), duration)
        unclip.go(held?.unclip ?? Qt.point(span + edge - column0, 0), Qt.point(span + edge - column1, 0), duration)

        whole.model = same ? [] : [to.whole]
        narrowWidth = narrow.at.right - narrow.at.left
        cut(from, to, wide, narrow)
        for (const layer of [base, near, wideEnds, narrowEnds]) {
            for (let i = 0; i < layer.count; i++) {
                const block = layer.itemAt(i).modelData
                const y = held?.blocks.find(b => b.item === block.item)?.y ?? block.from
                layer.itemAt(i).go(Qt.point(0, y), Qt.point(0, block.to), duration)
            }
        }
        sort(first, last)
        for (const buttons of [staying, leaving, arriving]) {
            for (let i = 0; i < buttons.count; i++) {
                const part = buttons.itemAt(i).modelData
                buttons.itemAt(i).go(held?.parts[part.name] ?? part.from, part.to, duration)
            }
        }
        // The cut comes as the parts arrive, and is gone as they leave.
        for (const fade of [narrowFade, narrowEndFade])
            fade.go(held?.narrow ?? (widens ? 1 : 0), widens ? 0 : 1, widens ? Theme.easing.standard : Theme.easing.exit, duration)
        // The buttons that go back come from what is left of them.
        arriveFade.go(held?.leave ?? 0, 1, Theme.easing.standard, duration)
        leaveFade.go(held?.arrive ?? 1, 0, Theme.easing.enter, duration)
        held = null
        running = true
    }
    function stop() {
        for (const layer of [base, near, wideEnds, narrowEnds, whole, staying, leaving, arriving]) layer.model = []
        for (const mover of [column, end, clip, unclip]) mover.stop()
        for (const fade of [narrowFade, narrowEndFade, arriveFade, leaveFade]) fade.stop()
        running = false
        was = now = held = null
    }

    // A pane with no column: one picture that hangs on its middle.
    function centred(picture) {
        const half = picture.width / 2
        return { width: picture.width, height: picture.height, top: 0, left: half, right: half, parts: {}, blocks: [],
                 whole: { picture, x: -half, y: 0, width: picture.width, height: picture.height, fromX: 0, fromY: 0 } }
    }
    // The pieces of the blocks that show in one of the pictures. The wide picture lies under the
    // narrow one, which has the text as it ends or wraps there.
    function cut(from, to, wide, narrow) {
        const inView = (at, b) => b.y < at.height - at.top && b.y + b.height > 0
        const bases = [], nears = [], ends = [], edges = []
        for (const old of from.blocks) {
            const next = to.blocks.find(b => b.item === old.item)
            if (!next || !inView(from, old) && !inView(to, next)) continue
            const w = wide.at === from ? old : next, n = wide.at === from ? next : old
            const add = (list, pieces) => list.push({ item: old.item, from: old.y, to: next.y, pieces })
            add(bases, starts(wide, w))
            add(nears, starts(narrow, n))
            add(edges, edgesOf(narrow, n))
            // A time that the wide picture does not have, out of its view, comes from the other one.
            add(ends, edgesOf(wide, w).concat(w.trails.map(t => {
                const other = n.trails.find(o => o.item === t.item)
                const whole = w.y + t.y >= 0 && w.y + t.y + t.height <= wide.at.height - wide.at.top
                return whole || !other ? trail(wide, w, t) : trail(narrow, n, other)
            })))
        }
        base.model = bases
        near.model = nears
        wideEnds.model = ends
        narrowEnds.model = edges
    }
    // A rect of a block in a picture: `x` from the column's left edge, `hangs` when from its right one.
    function piece(shot, block, x, width, y, height, hangs = false) {
        const at = shot.at
        return { picture: shot.picture, x: hangs ? x - (at.right - at.left) : x, y, width, height, fromX: at.left + x, fromY: at.top + block.y + y }
    }
    // The spans of a block's height, with what stands at the end of each.
    function bands(block) {
        const list = []
        let y = -halo
        for (const t of block.trails) {
            if (t.y > y) list.push({ y, height: t.y - y, trail: null })
            list.push({ y: t.y, height: t.height, trail: t })
            y = t.y + t.height
        }
        if (block.height + halo > y) list.push({ y, height: block.height + halo - y, trail: null })
        return list
    }
    function starts(shot, block) {
        const end = shot.at.right - shot.at.left - edge
        return bands(block).map(b => piece(shot, block, -halo, (b.trail ? b.trail.x - room : end) + halo, b.y, b.height))
    }
    function edgesOf(shot, block) {
        const end = shot.at.right - shot.at.left
        return bands(block).filter(b => !b.trail).map(b => piece(shot, block, end - edge, edge + halo, b.y, b.height, true))
    }
    function trail(shot, block, t) {
        return piece(shot, block, t.x - room, shot.at.right - shot.at.left - t.x + room + halo, t.y, t.height, true)
    }
    // The toolbar's buttons: the ones that look the same in both layouts move; a button that comes,
    // goes or gets another look moves too, and fades. One with no other place keeps its distance to
    // the next button that has one.
    function sort(first, last) {
        const stay = [], leave = [], arrive = []
        const cutOf = (shot, name, part, from, to) => ({ name, picture: shot.picture, place: part, from, to })
        const spot = p => Qt.point(p.x, p.y)
        const olds = first.at.parts, news = last.at.parts
        // How far the buttons of one end go.
        const way = atEnd => {
            const name = Object.keys(news).find(n => olds[n] && news[n].atEnd === atEnd)
            return name ? news[name].x - olds[name].x : atEnd ? last.at.width - first.at.width : 0
        }
        const ways = { true: way(true), false: way(false) }
        for (const name in news) {
            const b = news[name], a = olds[name]
            const from = a ? spot(a) : Qt.point(b.x - ways[b.atEnd], b.y);
            (a?.look === b.look && a.width === b.width ? stay : arrive).push(cutOf(last, name, b, from, spot(b)))
        }
        for (const name in olds) {
            const a = olds[name], b = news[name]
            if (b && a.look === b.look && a.width === b.width) continue
            leave.push(cutOf(first, name, a, spot(a), b ? spot(b) : Qt.point(a.x + ways[a.atEnd], a.y)))
        }
        staying.model = stay
        leaving.model = leave
        arriving.model = arrive
    }

    component Pieces: Repeater {
        id: pieces
        property bool solid: false
        PictureCrop {
            required property var modelData
            picture: modelData.picture
            x: modelData.x
            y: modelData.y
            width: modelData.width
            height: modelData.height
            fromX: modelData.fromX
            fromY: modelData.fromY
            ground: pieces.solid ? root.ground : "transparent"
        }
    }
    // Blocks, each at its own place down the page.
    component Blocks: Repeater {
        id: blocks
        property bool solid: false
        MorphMover {
            id: block
            required property var modelData
            Pieces { model: block.modelData.pieces; solid: blocks.solid }
        }
    }
    // Fades as one picture: its ground and its words at once, or the words under it would go dim.
    component Cut: Item {
        id: part
        property real from: 0
        property real to: 0
        default property alias parts: inner.data
        x: from
        width: to - from
        height: root.height
        layer.enabled: root.running
        Item { id: inner; x: -part.from }
    }
    component Buttons: Repeater {
        MorphMover {
            id: button
            required property var modelData
            PictureCrop {
                x: -root.halo
                y: -root.halo
                width: button.modelData.place.width + 2 * root.halo
                height: button.modelData.place.height + 2 * root.halo
                picture: button.modelData.picture
                fromX: button.modelData.place.x - root.halo
                fromY: button.modelData.place.y - root.halo
            }
        }
    }
    component Fade: OpacityAnimator {
        property real startedAt: 0
        easing.type: Easing.BezierSpline
        function go(first, last, curve, time) {
            stop()
            from = target.opacity = first
            to = last
            duration = time
            easing.bezierCurve = curve
            startedAt = Date.now()
            start()
        }
        // Stops at what is on the screen, and tells it.
        function hold() {
            const value = Motion.value(from, to, easing.bezierCurve, startedAt, duration)
            stop()
            target.opacity = value
            return value
        }
    }

    Item {
        anchors { fill: parent; topMargin: root.pageTop }
        clip: true
        MorphMover {
            id: column
            // What a card holds up to its end, which cuts it.
            MorphMover {
                id: clip
                width: root.span
                height: root.height
                clip: true
                MorphMover {
                    id: unclip
                    Blocks { id: base }
                    Cut { id: narrow; from: -root.halo; to: root.narrowWidth + root.halo; Blocks { id: near; solid: true } }
                }
            }
            Pieces { id: whole }
            MorphMover {
                id: end
                Blocks { id: wideEnds; solid: true }
                Cut { id: narrowEnd; from: -root.edge; to: root.halo; Blocks { id: narrowEnds; solid: true } }
            }
        }
    }
    Buttons { id: staying }
    Item { id: leavers; Buttons { id: leaving } }
    Item { id: comers; Buttons { id: arriving } }
    Fade { id: narrowFade; target: narrow }
    Fade { id: narrowEndFade; target: narrowEnd }
    Fade { id: leaveFade; target: leavers }
    Fade { id: arriveFade; target: comers }
}
