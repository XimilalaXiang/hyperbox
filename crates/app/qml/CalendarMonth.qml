import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Templates as T
import QtQuick.Layouts
import Hyperbox.Ui

// The Month view: the weeks as rows on one continuous vertical list, under the weekday names
// (calendar.md M1–M3, M13; ADR 0012). Rows above and below the screen are kept built, so a swipe,
// a wheel step or J and K move the list and land without building anything: a landing changes
// only `anchor`, the week at the top. Rows that leave the kept range take other weeks while the
// view rests, one per turn. Sideways, the month beside slides in: a group of six rows for each
// side is built ahead. Every motion is an Animator.
//   frame: { start (the week at the top), viewDate (a day of the focus month), data: { events } }
//   show, update, slide, jump, fadeOver, adopt, prepareLater   (CalendarRangeController)
//   follow(px), snap(v)                                         a vertical swipe
//   followAcross(px), settleAcross(v), slideAcross(side)        sideways
Item {
    id: month

    required property date today
    required property var paletteData
    property int firstDay: 1
    // Which events show (the search); `filterKey` changes when its answer can change.
    property var matches: event => true
    property string filterKey: ""
    // The layout of the six weeks from a week start, or null while the model makes it (it asks
    // for it, and prepareLater follows).
    property var block: start => null
    // The frame of the month beside (1: the next, -1: the previous), for a sideways swipe.
    property var aside: side => null
    property var frame: null

    // A swipe settled `steps` week rows away; the owner answers with adopt(frame).
    signal snapped(int steps)
    // A sideways swipe slid the month on `side` into place; the owner adopts its frame.
    signal acrossSettled(int side)
    // The rows are at rest.
    signal settled()
    signal openEvent(Item anchor, var occurrence, var point)
    signal menuRequested(Item anchor, var occurrence, var point)
    signal deleteRequested(Item anchor, var occurrence)
    signal newEvent(date day, Item anchor, var point)
    signal openDay(date day)

    readonly property real headerHeight: 30
    // One week row.
    readonly property real unit: viewport.height / 6
    // Rows kept built above and below the six on the screen: a swipe moves at most this far.
    readonly property int margin: 6
    readonly property bool moving: swipe.active || travel.running || across.active || fades.running
    // The week at the top of the screen, as a week number (see weekOf).
    property int anchor: 0
    // Rows given a week (tests count them: a landing gives none).
    property int assigns: 0

    function wantsMenu(key) {
        return key.key === Qt.Key_Menu || (key.key === Qt.Key_F10 && key.modifiers === Qt.ShiftModifier)
    }
    function timeText(minute) {
        return new Date(2000, 0, 1, 0, minute).toLocaleTimeString(Format.locale, Locale.ShortFormat)
    }

    // Weeks are numbered from a fixed week start, so a row keeps its week while the list moves.
    function dayNumber(value) { return Date.UTC(value.getFullYear(), value.getMonth(), value.getDate()) / 86400000 }
    function startOfWeek(value) { return new Date(value.getFullYear(), value.getMonth(), value.getDate() - (value.getDay() - firstDay + 7) % 7, 12) }
    readonly property date epoch: startOfWeek(new Date(2001, 0, 1, 12))
    function weekOf(value) { return Math.round((dayNumber(value) - dayNumber(epoch)) / 7) }
    function weekDate(week) { return new Date(epoch.getFullYear(), epoch.getMonth(), epoch.getDate() + week * 7, 12) }
    readonly property real todayNumber: dayNumber(today)
    function focusRange(value) {
        return [dayNumber(new Date(value.getFullYear(), value.getMonth(), 1, 12)),
                dayNumber(new Date(value.getFullYear(), value.getMonth() + 1, 0, 12))]
    }

    // The events of a week, one sorted list per day: from `prefer` (a frame) when it holds the
    // week, else the frame on the screen, else the layout of the six weeks on the fixed grid.
    function source(start, prefer) {
        const n = dayNumber(start)
        for (const f of [prefer, frame]) {
            if (!f?.data?.events) continue
            const offset = n - dayNumber(f.start)
            if (offset >= 0 && offset + 7 <= 42) return { data: f.data, offset: offset }
        }
        const week = weekOf(start)
        const first = Math.floor(week / 6) * 6
        const data = block(weekDate(first))
        return data ? { data: data, offset: (week - first) * 7 } : null
    }
    function daysOf(src) {
        const days = [[], [], [], [], [], [], []]
        if (!src) return days
        for (const e of src.data.events ?? []) {
            if (!matches(e)) continue
            const from = Math.max(e.day, src.offset)
            const to = Math.min(e.day + e.span, src.offset + 7)
            for (let d = from; d < to; ++d) days[d - src.offset].push(e)
        }
        for (const day of days)
            day.sort((a, b) => Number(b.allDay) - Number(a.allDay) || a.startMinute - b.startMinute || a.title.localeCompare(b.title))
        return days
    }
    // A row takes `week` and its events. Only the view at rest calls this, or a jump.
    function assign(row, week, prefer = null) {
        const start = weekDate(week)
        const src = source(start, prefer)
        row.start = start
        row.firstNumber = dayNumber(start)
        row.days = daysOf(src)
        row.week = week
        row.pending = !src
        row.stamp = revision
        row.seen = dataEpoch
        assigns++
    }

    // The data changed (`revision`: a new frame or filter) or a layout became ready (`dataEpoch`).
    property int revision: 0
    property int dataEpoch: 0
    onFilterKeyChanged: { revision++; refreshScreen(); prepareLater() }
    onEpochChanged: { revision++; refreshScreen(); prepareLater() }

    function rowsOf(group) {
        const list = []
        for (let i = 0; i < group.rows.count; ++i) if (group.rows.itemAt(i)) list.push(group.rows.itemAt(i))
        return list
    }
    // A row that shows `week` now (current data), or null.
    function rowFor(group, week) {
        return rowsOf(group).find(r => r.week === week && r.stamp === revision && !r.pending) ?? null
    }
    // A row that holds `week` with current data.
    function current(r, week) { return r.week === week && r.stamp === revision && (!r.pending || r.seen === dataEpoch) }
    // The row of `list` to give `week`: the one that holds it already (old data, in its place),
    // else the one farthest from `centre`. Each week is then in one row only, so two rows never
    // lie on the same place.
    function spare(list, week, keep, centre) {
        return list.find(r => r.week === week && !keep.includes(r))
            ?? list.filter(r => !keep.includes(r)).sort((a, b) => Math.abs(b.week - centre) - Math.abs(a.week - centre))[0]
            ?? null
    }
    // The six weeks from `top` in `group` are given now (a show or a jump).
    function fill(group, top, prefer = null) {
        const all = rowsOf(group)
        const keep = []
        for (let w = top; w < top + 6; ++w) {
            const have = all.find(r => current(r, w))
            if (have) keep.push(have)
        }
        for (let w = top; w < top + 6; ++w) {
            if (keep.some(r => r.week === w)) continue
            const free = spare(all, w, keep, top + 2.5)
            if (!free) return
            assign(free, w, prefer)
            keep.push(free)
        }
    }
    function refreshScreen() {
        if (frame) fill(rows, anchor)
    }

    // At rest, one row per turn: the main rows take the weeks kept above and below the screen,
    // then each side group takes the month beside.
    function prepareLater() {
        dataEpoch++
        prepareSoon.restart()
    }
    function prepare() {
        if (!frame || moving || !visible) return
        const lo = anchor - margin, hi = anchor + 6 + margin
        const all = rowsOf(rows)
        const kept = all.filter(r => r.week >= lo && r.week < hi && current(r, r.week))
        const missing = []
        for (let w = lo; w < hi; ++w) if (!kept.some(r => r.week === w)) missing.push(w)
        missing.sort((a, b) => Math.abs(a - anchor - 2.5) - Math.abs(b - anchor - 2.5))
        if (missing.length) {
            const free = spare(all, missing[0], kept, anchor + 2.5)
            if (free) {
                assign(free, missing[0])
                prepareSoon.restart()
                return
            }
        }
        for (const side of [1, -1]) {
            const group = side > 0 ? next : previous
            const f = aside(side)
            if (!f) continue
            const top = weekOf(f.start)
            if (group.anchor !== top || group.focusKey !== f.viewDate.getTime()) {
                group.anchor = top
                group.focusKey = f.viewDate.getTime()
                setFocus(group, focusRange(f.viewDate))
            }
            const groupRows = rowsOf(group)
            const kept = groupRows.filter(r => r.week >= top && r.week < top + 6 && current(r, r.week))
            for (let w = top; w < top + 6; ++w) {
                if (kept.some(r => r.week === w)) continue
                const free = spare(groupRows, w, kept, top + 2.5)
                if (!free) break
                assign(free, w, f)
                prepareSoon.restart()
                return
            }
        }
    }
    Timer { id: prepareSoon; interval: 0; onTriggered: month.prepare() }
    onVisibleChanged: if (visible) prepareSoon.restart()

    // The focus month the main rows show: it changes when a motion lands, not when it starts.
    function showFocus(value) { setFocus(rows, focusRange(value)) }
    // One value, set only when it changes: each row reads it once (`focusFrom`, `focusTo`).
    function setFocus(group, range) {
        if (group.focusDays[0] !== range[0] || group.focusDays[1] !== range[1]) group.focusDays = range
    }

    // --- The controller's motions ---
    function show(f) {
        finish()
        frame = f
        anchor = weekOf(f.start)
        rows.anchor = anchor
        revision++
        showFocus(f.viewDate)
        fill(rows, anchor)
        rest()
    }
    function update(f) {
        frame = f
        revision++
        if (!moving) {
            showFocus(f.viewDate)
            fill(rows, anchor)
        }
        prepareLater()
    }
    // The frame of a landing the view made itself (a swipe, a sideways slide): nothing moves.
    // The rows show it already: the same weeks from the same model (a change of the data comes
    // as update).
    function adopt(f) {
        frame = f
        if (weekOf(f.start) !== anchor) {
            anchor = weekOf(f.start)
            fill(rows, anchor)
        }
        showFocus(f.viewDate)
        rest()
    }
    // M1: the list slides to the frame's weeks (J, K, a wheel notch over duration-base).
    function slide(f, px, ms = Theme.duration.push) {
        const target = weekOf(f.start)
        frame = f
        if (Theme.motionScale === 0 || target === anchor) {
            show(f)
            return
        }
        const from = travelOnScreen()
        travelY.stop()
        across.stop()
        swipe.active = false
        if (Math.abs(target - anchor) > margin) {
            show(f)
            return
        }
        travel.landing = { steps: target - anchor, frame: f }
        run(from, -(target - anchor) * unit, ms * Theme.motionScale)
    }
    // M2: a long jump: the six new weeks come push-offset from their side and fade in over the
    // old ones (the next group's rows), then the list takes them.
    function jump(f, side) { place(f, Theme.duration.exit, Theme.easing.exit, Theme.duration.push, Theme.easing.enter, side * Theme.pushOffset, false) }
    // M6: a new scope fades in over the old weeks, which stay below.
    function fadeOver(f) { place(f, Theme.duration.fast, Theme.easing.standard, Theme.duration.fast, Theme.easing.standard, 0, true) }
    function crossFade(f) { place(f, Theme.duration.base, Theme.easing.standard, Theme.duration.base, Theme.easing.standard, 0, false) }
    function place(f, outMs, outCurve, inMs, inCurve, offset, keepOld) {
        finish()
        if (Theme.motionScale === 0 || !frame) {
            show(f)
            return
        }
        const top = weekOf(f.start)
        revision++
        next.anchor = top
        setFocus(next, focusRange(f.viewDate))
        next.focusKey = -1
        fill(next, top, f)
        frame = f
        next.x = 0
        next.visible = true
        next.z = 2
        fadeOut.to = keepOld ? 1 : 0
        fadeOut.duration = Theme.fade(outMs)
        fadeOut.easing.bezierCurve = outCurve
        fadeIn.duration = Theme.fade(inMs)
        fadeIn.easing.bezierCurve = inCurve
        push.from = offset * Math.min(1, Theme.motionScale)
        push.duration = inMs * Theme.motionScale
        push.easing.bezierCurve = inCurve
        next.opacity = 0
        fades.start()
    }

    // --- A vertical swipe (M3) ---
    QtObject {
        id: swipe
        property bool active: false
    }
    function follow(px) {
        if (!frame) return
        if (!swipe.active) {
            const from = travelOnScreen()
            finish()
            track.y = from
            swipe.active = true
        }
        track.y = Math.max(-margin * unit, Math.min(margin * unit, track.y + px))
    }
    // The fingers lifted at `velocity` px/s: land on the week row the speed carries the list to.
    function snap(velocity = 0) {
        if (!swipe.active) return
        swipe.active = false
        const carried = -track.y - velocity * Theme.duration.pop / 1000
        const steps = Math.max(-margin, Math.min(margin, Math.round(carried / unit)))
        const to = -steps * unit
        const ms = GestureMotion.settleDuration(to - track.y, velocity)
        travel.landing = { steps: steps, frame: null }
        if (to === track.y || ms === 0) {
            track.y = to
            land()
        } else {
            run(track.y, to, ms)
        }
    }
    // The list came to rest `steps` rows on: only the anchor changes.
    function land() {
        const landing = travel.landing
        travel.landing = null
        track.y = 0
        if (!landing) return
        anchor += landing.steps
        if (landing.frame) {
            showFocus(landing.frame.viewDate)
            rest()
        } else if (landing.steps) {
            snapped(landing.steps)
        } else {
            rest()
        }
    }
    function run(from, to, ms) {
        travelY.from = from
        travelY.to = to
        travelY.duration = Math.max(1, ms)
        travel.startedAt = Date.now()
        travelY.start()
    }
    // The track's y on the screen (the travel runs on the render thread).
    function travelOnScreen() {
        return travelY.running ? Motion.value(travelY.from, travelY.to, travelY.easing.bezierCurve, travel.startedAt, travelY.duration) : track.y
    }
    // Ends every motion at its destination.
    function finish() {
        if (travelY.running) {
            travelY.stop()
            track.y = travelY.to
            land()
        }
        if (fades.running) {
            fades.stop()
            settleFade()
        }
        if (across.active) across.end()
        swipe.active = false
    }
    function rest() {
        settled()
        prepareSoon.restart()
    }

    // --- Sideways: the month beside slides in ---
    function groupFor(side) { return side > 0 ? next : side < 0 ? previous : rows }
    function followAcross(px) {
        if (!frame) return
        if (!across.active) {
            finish()
            across.active = true
        }
        across.stop()
        const width = viewport.width
        const side = px < 0 ? 1 : px > 0 ? -1 : 0
        const f = side ? aside(side) : null
        const group = f ? groupFor(side) : null
        if (group && (group.anchor !== weekOf(f.start) || !rowFor(group, weekOf(f.start)))) {
            group.anchor = weekOf(f.start)
            setFocus(group, focusRange(f.viewDate))
            group.focusKey = f.viewDate.getTime()
            fill(group, group.anchor, f)
        }
        for (const s of [-1, 1]) if (groupFor(s) !== group) groupFor(s).visible = false
        across.side = group ? side : 0
        if (group) {
            group.visible = true
            rows.x = Math.max(-width, Math.min(width, px))
            group.x = rows.x + side * width
        } else {
            rows.x = GestureMotion.rubberBand(px, width)
        }
    }
    function settleAcross(velocity) {
        if (!across.active) return
        const side = across.side
        const width = viewport.width
        const commit = side !== 0 && GestureMotion.commits(Math.abs(rows.x) / width, -velocity * side)
        const to = commit ? -side * width : 0
        across.run(side, to, commit ? side : 0, GestureMotion.settleDuration(to - rows.x, velocity))
    }
    // A step with no fingers (a tilt wheel or Shift+wheel notch): the month beside slides in.
    function slideAcross(side) {
        if (!frame || across.active) return
        followAcross(0)
        const f = aside(side)
        if (!f) { across.end(); return }
        followAcross(-side)
        const group = groupFor(side)
        rows.x = 0
        group.x = side * viewport.width
        across.run(side, -side * viewport.width, side, Theme.duration.push * Theme.motionScale)
    }
    QtObject {
        id: across
        property bool active: false
        property int side: 0
        property int committed: 0
        function stop() {
            acrossOut.stop()
            acrossIn.stop()
        }
        function run(side, to, committed, ms) {
            across.committed = committed
            acrossOut.from = rows.x
            acrossOut.to = to
            acrossOut.duration = Math.max(1, ms)
            const group = side ? month.groupFor(side) : null
            if (group && group.visible) {
                acrossIn.target = group
                acrossIn.from = group.x
                acrossIn.to = to + side * viewport.width
                acrossIn.duration = acrossOut.duration
                acrossIn.start()
            }
            acrossOut.start()
        }
        // The slide ended: a committed side becomes the main rows' place.
        function end() {
            stop()
            const side = committed
            committed = 0
            active = false
            rows.x = 0
            for (const s of [-1, 1]) {
                month.groupFor(s).visible = false
                month.groupFor(s).x = s * viewport.width
            }
            if (!side) {
                month.rest()
                return
            }
            const group = month.groupFor(side)
            month.anchor = group.anchor
            month.fill(rows, month.anchor)
            month.setFocus(rows, group.focusDays)
            month.acrossSettled(side)
            month.rest()
        }
    }

    function settleFade() {
        // The new weeks are on: the main rows take them, under the group, before it hides.
        month.anchor = next.anchor
        fill(rows, anchor)
        setFocus(rows, next.focusDays)
        rows.opacity = 1
        next.visible = false
        next.opacity = 1
        next.x = viewport.width
        next.z = 0
        rest()
    }

    // The weekday names stay above the rows.
    RowLayout {
        id: header
        width: month.width
        height: month.headerHeight
        spacing: 0
        Repeater {
            model: 7
            Label {
                required property int index
                Layout.fillWidth: true; Layout.preferredWidth: 1
                leftPadding: 8; style: Theme.text.caption; color: Theme.fgMuted
                text: Format.locale.toString(new Date(month.epoch.getFullYear(), month.epoch.getMonth(), month.epoch.getDate() + index, 12), "ddd")
            }
        }
    }

    Item {
        id: viewport
        y: month.headerHeight
        width: month.width
        height: month.height - month.headerHeight
        clip: true
        Item {
            id: track
            width: viewport.width
            height: viewport.height
            // The rows lie at their week from a base week that only a show changes: a landing
            // moves the group (one binding), not each row.
            Weeks { id: rows; month: month; y: (anchor - month.anchor) * month.unit; count: 6 + 2 * month.margin; named: true }
        }
        Weeks { id: previous; month: month; count: 6; visible: false; x: -viewport.width }
        Weeks { id: next; month: month; count: 6; visible: false; x: viewport.width }
    }

    QtObject {
        id: travel
        property real startedAt: 0
        property var landing: null
        readonly property bool running: travelY.running
    }
    YAnimator {
        id: travelY
        target: track
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.enter
        onFinished: month.land()
    }
    XAnimator {
        id: acrossOut
        target: rows
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.enter
        onFinished: if (across.active) across.end()
    }
    XAnimator { id: acrossIn; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
    ParallelAnimation {
        id: fades
        onFinished: month.settleFade()
        OpacityAnimator { id: fadeOut; target: rows; from: 1; easing.type: Easing.BezierSpline }
        OpacityAnimator { id: fadeIn; target: next; from: 0; to: 1; easing.type: Easing.BezierSpline }
        XAnimator { id: push; target: next; to: 0; easing.type: Easing.BezierSpline }
    }

    // A group of week rows: the main list (`named`: its cells carry the names tests look for) or
    // the six weeks of a month beside.
    component Weeks: Item {
        id: group
        // The view: an inline component does not see the file's ids.
        required property Item month
        property int count: 6
        property int anchor: 0
        // The first and last day numbers of the focus month.
        property var focusDays: [0, -1]
        property real focusKey: -1
        property bool named: false
        readonly property alias rows: repeater
        width: month.width
        height: month.height - month.headerHeight
        Repeater {
            id: repeater
            model: group.count
            delegate: Rectangle {
                id: row
                required property int index
                // Unassigned rows sit far off the screen.
                property int week: -100000 - index
                property date start
                property real firstNumber: 0
                property var days: [[], [], [], [], [], [], []]
                property bool pending: true
                property int stamp: -1
                property int seen: -1
                readonly property Item weeks: group
                // The cells of the focus month, from `focusFrom` to before `focusTo`: a cell
                // changes only when its row's part of the focus month changes.
                readonly property int focusFrom: Math.max(0, Math.min(7, group.focusDays[0] - firstNumber))
                readonly property int focusTo: Math.max(0, Math.min(7, group.focusDays[1] - firstNumber + 1))
                x: 0
                y: (week - group.anchor) * month.unit
                width: group.width
                height: month.unit
                // The grid lines are the line color between the cells: one rectangle a row.
                color: Theme.line
                RowLayout {
                    anchors { fill: parent; topMargin: 1 }
                    spacing: 1
                    Repeater {
                        model: 7
                        Rectangle {
                            id: cell
                            required property int index
                            // Remains live while event details are open, including after the day list closes.
                            property var occurrence: null
                            readonly property real dayNumber: row.firstNumber + index
                            readonly property date date: new Date(row.start.getFullYear(), row.start.getMonth(), row.start.getDate() + index, 12)
                            readonly property var entries: row.days[index]
                            readonly property int slots: Math.max(0, Math.floor((height - 30) / 21))
                            readonly property int shown: entries.length > slots ? Math.max(0, slots - 1) : entries.length
                            Layout.fillWidth: true; Layout.fillHeight: true; Layout.preferredWidth: 1
                            clip: true
                            color: index >= row.focusFrom && index < row.focusTo ? Theme.pageGround : Theme.surface
                            MouseArea { anchors.fill: parent; onClicked: mouse => month.newEvent(cell.date, cell, Qt.point(mouse.x, mouse.y)) }
                            ColumnLayout {
                                anchors { fill: parent; leftMargin: 3; rightMargin: 3; topMargin: 3 }
                                spacing: 1
                                Button {
                                    size: "sm"; variant: cell.dayNumber === month.todayNumber ? "primary" : "ghost"
                                    text: cell.date.getDate(); Accessible.name: Format.locale.toString(cell.date, Locale.LongFormat)
                                    onClicked: month.openDay(cell.date)
                                }
                                Repeater {
                                    model: cell.shown
                                    Rectangle {
                                        id: chip
                                        required property int index
                                        readonly property var occurrence: cell.entries[index]
                                        readonly property var colors: month.paletteData.eventColors(occurrence.tone, occurrence.shade, occurrence.calendarKey)
                                        Layout.fillWidth: true; implicitHeight: 20
                                        color: chipHover.hovered ? colors.hover : colors.fill
                                        radius: Theme.radiusXs
                                        activeFocusOnTab: true; Accessible.role: Accessible.Button; Accessible.name: eventLabel.text
                                        Accessible.onPressAction: month.openEvent(chip, occurrence, null)
                                        Keys.onPressed: event => {
                                            if (month.wantsMenu(event)) { month.menuRequested(chip, occurrence, null); event.accepted = true }
                                            else if (event.key === Qt.Key_Delete && occurrence.editable) { month.deleteRequested(chip, occurrence); event.accepted = true }
                                        }
                                        TapHandler { acceptedButtons: Qt.RightButton; onTapped: eventPoint => month.menuRequested(chip, chip.occurrence, eventPoint.position) }
                                        Keys.onReturnPressed: month.openEvent(chip, occurrence, null)
                                        Keys.onSpacePressed: month.openEvent(chip, occurrence, null)
                                        TapHandler { onTapped: eventPoint => month.openEvent(chip, chip.occurrence, eventPoint.position) }
                                        HoverHandler { id: chipHover }
                                        Label {
                                            id: eventLabel; anchors { fill: parent; leftMargin: 5; rightMargin: 3 }
                                            verticalAlignment: Text.AlignVCenter; elide: Text.ElideRight
                                            style: Theme.text.micro; color: chip.colors.ink
                                            text: (chip.occurrence.allDay ? "" : month.timeText(chip.occurrence.startMinute) + "  ") + chip.occurrence.title
                                        }
                                        FocusRing { visible: chip.activeFocus; radius: parent.radius }
                                    }
                                }
                                // Made for the first day that needs it, then kept: few days do.
                                Loader {
                                    readonly property bool wanted: cell.entries.length > cell.shown
                                    property bool made: false
                                    onWantedChanged: if (wanted) made = true
                                    active: made || wanted
                                    visible: wanted
                                    sourceComponent: Button {
                                        id: more
                                        objectName: row.weeks.named ? "monthMore_" + cell.dayNumber : ""
                                        size: "sm"; variant: "ghost"; text: qsTr("+%1 more").arg(cell.entries.length - cell.shown)
                                        tooltip: qsTr("Show all events for this day")
                                        Keys.onReturnPressed: month.showDay(cell, more)
                                        Keys.onEnterPressed: month.showDay(cell, more)
                                        Keys.onSpacePressed: month.showDay(cell, more)
                                        Accessible.onPressAction: month.showDay(cell, more)
                                        onClicked: month.showDay(cell, more, more.mapToItem(cell, pressX, pressY))
                                    }
                                }
                                Item { Layout.fillHeight: true }
                            }
                        }
                    }
                }
            }
        }
    }

    readonly property bool overflowOpen: overflow.item?.visible ?? false
    function closeOverflow() { if (overflowOpen) overflow.item.close() }
    function showDay(cell, trigger, point = null) {
        overflow.active = true
        overflow.item.show(cell, trigger, point)
    }
    onAnchorChanged: closeOverflow()
    Loader {
        id: overflow; active: false; visible: false
        sourceComponent: CalendarPopover {
            id: dayList
            objectName: "calendarMonthOverflow"
            anchorItem: anchorCell
            property Item anchorCell: null
            property Item trigger: null
            property bool openingEvent: false
            property bool keyboardFocus: false
            readonly property var rows: anchorCell?.entries ?? []
            function show(cell, button, point) {
                anchorPoint = point
                anchorCell = cell
                trigger = button
                openingEvent = false
                place()
                keyboardFocus = button.visualFocus
                list.currentIndex = 0
                list.positionViewAtBeginning()
                open()
            }
            function selectEvent(event, point = null, action = "open") {
                if (!anchorCell || !event) return
                const cell = anchorCell
                cell.occurrence = event
                openingEvent = true
                close()
                if (action === "menu") month.menuRequested(cell, event, point)
                else if (action === "delete") month.deleteRequested(cell, event)
                else month.openEvent(cell, event, point)
            }
            focus: true; padding: 0
            width: Math.min(348, (parent?.width ?? 364) - 16)
            height: Math.min(92 + 32 * rows.length, (parent?.height ?? 800) - 24)
            closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutside
            onOpened: list.forceActiveFocus(Qt.PopupFocusReason)
            onClosed: {
                if (!openingEvent && trigger?.visible) trigger.forceActiveFocus(Qt.PopupFocusReason)
                anchorCell = null; trigger = null
            }
            // M13: the day list comes 4 px from its cell and fades in; it fades out.
            enter: Transition {
                ParallelAnimation {
                    OpacityAnimator { from: 0; to: 1; duration: Theme.fade(Theme.duration.base); easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
                    YAnimator { target: dayList.contentItem; from: 4; to: 0; duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
                }
            }
            exit: Transition { OpacityAnimator { from: 1; to: 0; duration: Theme.fade(Theme.duration.exit); easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit } }
            background: Surface { radius: Theme.radiusLg; level: Theme.shadow.popover; color: Theme.surfaceRaised }
            contentItem: ColumnLayout {
                spacing: 0
                RowLayout {
                    Layout.fillWidth: true; Layout.leftMargin: 17; Layout.rightMargin: 12; Layout.topMargin: 10
                    Label {
                        Layout.fillWidth: true; style: Theme.text.caption; color: Theme.fgMuted
                        text: dayList.anchorCell ? Format.locale.toString(dayList.anchorCell.date, "MMMM yyyy") : ""
                    }
                    IconButton { size: "sm"; icon.name: "x"; text: qsTr("Close day events"); onClicked: dayList.close() }
                }
                Label {
                    Layout.fillWidth: true; Layout.leftMargin: 17; Layout.bottomMargin: 12; style: Theme.text.title
                    text: dayList.anchorCell ? Format.locale.toString(dayList.anchorCell.date, "dddd, MMMM d") : ""
                }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
                ListView {
                    id: list
                    objectName: "calendarMonthOverflowList"
                    Layout.fillWidth: true; Layout.fillHeight: true
                    Layout.margins: 5; clip: true
                    model: dayList.rows; reuseItems: true
                    keyNavigationWraps: true
                    Keys.onPressed: event => {
                        const selected = dayList.rows[currentIndex]
                        if (selected && month.wantsMenu(event)) { event.accepted = true; dayList.selectEvent(selected, null, "menu"); return }
                        if (selected?.editable && event.key === Qt.Key_Delete) { event.accepted = true; dayList.selectEvent(selected, null, "delete"); return }
                        if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) dayList.keyboardFocus = true
                        event.accepted = false
                    }
                    Keys.onReturnPressed: if (currentIndex >= 0) dayList.selectEvent(dayList.rows[currentIndex])
                    Keys.onSpacePressed: if (currentIndex >= 0) dayList.selectEvent(dayList.rows[currentIndex])
                    delegate: T.AbstractButton {
                        id: listRow
                        required property var modelData
                        objectName: "monthOverflowEvent_" + modelData.key
                        width: list.width; height: 32; hoverEnabled: true
                        leftPadding: 12; rightPadding: 12
                        Accessible.name: time.text + ", " + modelData.title
                        background: Rectangle {
                            radius: Theme.radiusSm
                            color: listRow.down ? Theme.surfacePressed : listRow.hovered ? Theme.surfaceRaisedHover : "transparent"
                            FocusRing { visible: listRow.ListView.isCurrentItem && list.activeFocus && dayList.keyboardFocus; radius: parent.radius }
                        }
                        contentItem: RowLayout {
                            spacing: 8
                            AccountMark { tone: listRow.modelData.tone; dotSize: 7 }
                            Label {
                                id: time; Layout.preferredWidth: 60; style: Theme.text.caption; color: Theme.fgMuted
                                text: listRow.modelData.allDay ? qsTr("All day")
                                    : month.timeText(listRow.modelData.startMinute)
                            }
                            Label {
                                Layout.fillWidth: true; style: Theme.text.label; elide: Text.ElideRight
                                text: listRow.modelData.title
                            }
                        }
                        Accessible.onPressAction: dayList.selectEvent(modelData)
                        TapHandler {
                            acceptedButtons: Qt.RightButton
                            onTapped: eventPoint => dayList.selectEvent(listRow.modelData, listRow.mapToItem(dayList.anchorCell, eventPoint.position.x, eventPoint.position.y), "menu")
                        }
                        onClicked: dayList.selectEvent(modelData, listRow.mapToItem(dayList.anchorCell, pressX, pressY))
                    }
                    WheelScroller { flickable: list; enabled: list.contentHeight > list.height }
                }
            }
        }
    }
}
