import QtQuick
import Hyperbox.Ui

// The thread list between two of its sizes: each part of the header, the rows' columns and the footer
// go from their place in the old layout to their place in the new one, and the rows scroll as far as
// the list did. The parts are cut out of the pictures of the two layouts (PaneMotion), so only
// pictures move, on the render thread.
//     morph.hold(); …the change, laid out…; morph.start(oldPicture, newPicture, duration)
Item {
    id: root

    required property ListPane list

    property bool running: false
    property var was: null
    property var now: null
    property Item oldPicture: null
    property Item newPicture: null
    // Where the parts are on the screen when a run starts in the middle of another one, by name.
    property var held: null
    // The rows of the two pictures share one coordinate; the new picture's rows begin here.
    property real shift: 0
    readonly property var movers: ({ title, count, eyebrow, refresh, view, chips, afterHead, searchStart, searchEnd, searchInset,
                                    body, scroll, text, centre, meta, foot, footStart, footEnd })

    // The field goes between its own line and the buttons' line: its end is clear of the buttons
    // while it is beside them.
    readonly property list<real> searchLeads: [0, 0.9, 0.1, 1, 1, 1]
    readonly property list<real> searchTrails: [0.7, 0, 0.3, 1, 1, 1]

    visible: running
    // Wider than any place of a part, for the parts that hang on their right edge.
    readonly property real span: width * 2

    // Notes the list before its change, and stops a run at what it shows.
    function hold() {
        held = null
        if (running) {
            const at = {}
            for (const name in movers) at[name] = movers[name].hold()
            at.scroll = Qt.point(0, at.scroll.y + shift - origin(now))
            at.narrow = Motion.value(narrowFade.from, narrowFade.to, narrowFade.curve, narrowFade.startedAt, narrowFade.duration)
            narrowFade.stop()
            narrowBase.opacity = narrowText.opacity = narrowMeta.opacity = at.narrow
            held = at
        }
        was = list.places()
    }
    function start(before, after, duration) {
        now = list.places()
        oldPicture = before
        newPicture = after
        if (now.kind !== was.kind) was.kind = now.kind = "skeleton"
        shift = shiftOf(was, now)
        const widens = now.width > was.width || (now.width === was.width && now.rowsHeight > was.rowsHeight)
        const first = Object.assign({ picture: before, from: origin(was) }, was), last = Object.assign({ picture: after, from: shift }, now)
        cut(widens ? last : first, widens ? first : last)
        searchInset.curve = widens ? searchLeads : searchTrails
        const from = tracks(was, origin(was)), to = tracks(now, shift)
        for (const name in movers) {
            const end = to[name] ?? from[name]
            if (end) movers[name].go(held?.[name] ?? from[name] ?? end, end, duration)
        }
        // The cut comes as the parts arrive, and is gone as they leave.
        narrowFade.stop()
        narrowFade.from = held?.narrow ?? (widens ? 1 : 0)
        narrowFade.to = widens ? 0 : 1
        narrowFade.curve = widens ? Theme.easing.standard : Theme.easing.exit
        narrowFade.duration = duration
        narrowFade.startedAt = Date.now()
        narrowBase.opacity = narrowText.opacity = narrowMeta.opacity = narrowFade.from
        narrowFade.start()
        running = true
    }
    function stop() {
        for (const name in movers) movers[name].stop()
        narrowFade.stop()
        running = false
        was = now = held = oldPicture = newPicture = null
        for (const pieces of [base, texts, metas, heads, tails, leads, narrowBase, narrowText, narrowMeta]) pieces.model = []
    }

    // The top of a picture's rows in the shared coordinate; an empty list's words hang on their middle.
    function origin(at) { return at.kind === "middle" ? -at.rowsHeight / 2 : 0 }
    function shiftOf(a, b) {
        if (b.kind !== "rows") return origin(b)
        for (const row of a.rows) {
            const same = b.rows.find(r => r.index === row.index)
            if (same) return row.y - same.y
        }
        // No row is in both: the new ones follow the old ones.
        return b.rows[0].index > a.rows[0].index ? a.rowsHeight : -b.rowsHeight
    }
    // The movers' places for one layout, `from` the top of its rows in the shared coordinate.
    function tracks(at, from) {
        const places = {
            body: Qt.point(0, at.top), scroll: Qt.point(0, -from), text: Qt.point(at.textX, 0),
            centre: Qt.point(at.width / 2, 0), meta: Qt.point(at.width, 0), foot: Qt.point(0, at.footTop)
        }
        for (const name of ["title", "count", "eyebrow", "refresh", "view", "chips", "afterHead"])
            if (at.parts[name]) places[name] = Qt.point(at.parts[name].x, at.parts[name].y)
        const search = at.parts.search, start = at.parts.footStart, end = at.parts.footEnd
        if (search) {
            // The field's end cuts what its start holds.
            places.searchEnd = Qt.point(at.width - span, search.y)
            places.searchInset = Qt.point(search.x + search.width - at.width, 0)
            places.searchStart = Qt.point(span - search.width, 3)
        }
        if (start) places.footStart = Qt.point(start.x, start.y - at.footTop)
        if (end) places.footEnd = Qt.point(end.x, end.y - at.footTop)
        return places
    }

    // The pieces of the rows. The wide picture lies under the narrow one, which also fills the
    // heights that the wide one does not have.
    function cut(wide, narrow) {
        const end = at => at.from + at.rowsHeight
        const spans = [{ at: wide, y: wide.from, end: end(wide) }]
        if (narrow.from < wide.from) spans.push({ at: narrow, y: narrow.from, end: Math.min(wide.from, end(narrow)) })
        if (end(narrow) > end(wide)) spans.push({ at: narrow, y: Math.max(end(wide), narrow.from), end: end(narrow) })
        const whole = { at: narrow, y: narrow.from, end: end(narrow) }
        const piece = (s, x, width, offset = 0) => ({ picture: s.at.picture, x, offset, width, y: s.y, height: s.end - s.y, top: s.at.top - s.at.from })
        // The pieces of some rows, as far as the span has them.
        const each = (s, list, make) => list.map(r => {
            const y = Math.max(s.y, s.at.from + r.y), last = Math.min(s.end, s.at.from + r.y + r.height)
            return last > y ? make({ at: s.at, y, end: last }, r) : null
        }).filter(p => p !== null)
        const all = make => [].concat(...spans.map(make))
        const centred = s => piece(s, 0, s.at.width, -s.at.width / 2)
        const rows = wide.kind === "rows", middle = wide.kind === "middle"
        base.model = middle ? [] : spans.map(s => piece(s, 0, s.at.width))
        narrowBase.model = middle ? [] : [piece(whole, 0, rows ? narrow.textX : narrow.width)]
        texts.model = rows ? spans.map(s => piece(s, s.at.textX, s.at.width - s.at.textX)) : []
        narrowText.model = rows ? each(whole, narrow.rows, (s, r) => piece(s, narrow.textX, r.metaX - narrow.textX)) : []
        // The row under the pointer is another one when the header's height changes.
        narrowMeta.model = rows ? each(whole, narrow.rows, (s, r) => piece(s, r.metaX, narrow.width - r.metaX, r.metaX - narrow.width)) : []
        const left = at => at.tail.filter(t => !t.centred)
        heads.model = rows ? all(s => each(s, [...s.at.heads, ...left(s.at)], s => piece(s, 0, s.at.width))) : []
        // An empty list's words, under the line that begins at the left; that line stays at the top.
        const under = at => ({ y: Math.max(0, ...left(at).map(t => t.y + t.height)), height: at.rowsHeight })
        tails.model = rows ? all(s => each(s, s.at.tail.filter(t => t.centred), centred)) : middle ? all(s => each(s, [under(s.at)], centred)) : []
        leads.model = middle ? left(wide).map(t => ({ picture: wide.picture, x: 0, offset: 0, width: wide.width, y: t.y, height: t.height, top: wide.top })) : []
        metas.model = rows ? all(s => each(s, s.at.rows, (s, r) => piece(s, r.metaX, s.at.width - r.metaX, r.metaX - s.at.width))) : []
    }

    // Pieces of the rows, in the shared coordinate.
    component Pieces: Item {
        property alias model: pieces.model
        Repeater {
            id: pieces
            PictureCrop {
                required property var modelData
                picture: modelData.picture
                x: modelData.offset
                y: modelData.y
                width: modelData.width
                height: modelData.height
                fromX: modelData.x
                fromY: modelData.y + modelData.top
            }
        }
    }
    // A part of the header or the footer, from the picture that has more of it. The 3 px around it
    // hold a focus ring.
    component Part: MorphMover {
        id: part
        property string name
        readonly property var before: root.was?.parts[name] ?? null
        readonly property var after: root.now?.parts[name] ?? null
        // Words that go to more lines, or to fewer, do it at the start, where the eye is not on them yet.
        readonly property bool fromOld: before !== null && after !== null && before.height === after.height && before.width > after.width
        readonly property rect place: fromOld ? before : after ?? Qt.rect(0, 0, 0, 0)
        readonly property Item picture: fromOld ? root.oldPicture : root.newPicture
        visible: after !== null
        PictureCrop {
            x: -3
            y: -3
            width: part.place.width + 6
            height: part.place.height + 6
            picture: part.picture
            fromX: part.place.x - 3
            fromY: part.place.y - 3
        }
    }

    Rectangle { anchors.fill: parent; color: root.list.ground }
    MorphMover {
        id: body
        width: root.width
        height: root.height
        Item {
            anchors.fill: parent
            clip: true
            MorphMover {
                id: scroll
                Pieces { id: base }
                Pieces { id: narrowBase }
                MorphMover {
                    id: text
                    Pieces { id: texts }
                    Pieces { id: narrowText }
                }
                Pieces { id: heads }
                MorphMover { id: centre; Pieces { id: tails } }
                MorphMover {
                    id: meta
                    Pieces { id: metas }
                    Pieces { id: narrowMeta }
                }
            }
            Pieces { id: leads }
        }
        // The header's line, right above the rows.
        Separator { anchors { left: parent.left; right: parent.right; bottom: parent.top } }
    }
    Part { id: afterHead; name: "afterHead" }
    Part { id: chips; name: "chips" }
    Part { id: eyebrow; name: "eyebrow" }
    Part { id: title; name: "title" }
    Part { id: count; name: "count" }
    Part { id: refresh; name: "refresh" }
    Part { id: view; name: "view" }
    // Over the buttons, so that nothing cuts its round end.
    MorphMover {
        id: searchEnd
        MorphMover {
            id: searchInset
            width: root.span + 3
            height: searchStart.place.height + 3
            Item {
                anchors { fill: parent; topMargin: -3 }
                clip: true
                Part { id: searchStart; name: "search" }
            }
            // The field's round end, with its clear button.
            PictureCrop {
                readonly property real share: 40
                x: root.span - share
                y: -3
                width: share + 3
                height: searchStart.place.height + 6
                visible: searchStart.visible
                picture: searchStart.picture
                fromX: searchStart.place.x + searchStart.place.width - share
                fromY: searchStart.place.y - 3
            }
        }
    }
    MorphMover {
        id: foot
        Rectangle { width: root.width; height: root.height; color: root.list.ground }
        Separator { width: root.width }
        Part { id: footStart; name: "footStart" }
        Part { id: footEnd; name: "footEnd" }
    }
    ParallelAnimation {
        id: narrowFade
        property real from: 0
        property real to: 0
        property int duration: 0
        property real startedAt: 0
        property list<real> curve: Theme.easing.enter
        component Fade: OpacityAnimator {
            from: narrowFade.from
            to: narrowFade.to
            duration: narrowFade.duration
            easing.type: Easing.BezierSpline
            easing.bezierCurve: narrowFade.curve
        }
        Fade { target: narrowBase }
        Fade { target: narrowText }
        Fade { target: narrowMeta }
    }
}
