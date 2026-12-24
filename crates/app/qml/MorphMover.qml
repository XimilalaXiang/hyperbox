import QtQuick
import Hyperbox.Ui

// An item that goes from one place to another on the render thread (ListMorph,
// ReaderMorph).
Item {
    id: mover
    property real startedAt: 0
    property list<real> curve: Theme.easing.standard
    function go(from, to, duration) {
        move.stop()
        across.duration = down.duration = duration
        across.from = x = from.x
        across.to = to.x
        down.from = y = from.y
        down.to = to.y
        startedAt = Date.now()
        move.start()
    }
    function stop() { move.stop() }
    // Stops where it is on the screen: an animator does not write its steps to the item.
    function hold() {
        const at = a => Motion.value(a.from, a.to, curve, startedAt, a.duration)
        const place = Qt.point(at(across), at(down))
        move.stop()
        x = place.x
        y = place.y
        return place
    }
    ParallelAnimation {
        id: move
        XAnimator { id: across; target: mover; easing.type: Easing.BezierSpline; easing.bezierCurve: mover.curve }
        YAnimator { id: down; target: mover; easing.type: Easing.BezierSpline; easing.bezierCurve: mover.curve }
    }
}
