import QtQuick
import Hyperbox.Ui

// The mail's two-finger swipe (Hyperbox UI README "Motion": Swipe back, History swipe). AppShell
// passes it the swipes that the content does not scroll with:
// - one page at a time, back from the thread or the list: the page follows the fingers (AppShell's stack
//   stills, `stack`);
// - otherwise, back or forward through the history: a BackChevron comes in from the edge and
//   arms at gesture-commit of the width; the page stays, and a release when armed runs the
//   normal history step. With no history that way the chevron comes half as far and never arms.
// Reduced motion: nothing moves; a committed swipe is the step's own change.
Item {
    id: root

    required property Item shell
    required property MailNavigation navigation
    // AppShell's push and pop stills: beginDrag(), drag(x), endDrag(velocity) and settling.
    required property Item stack

    // "stack", "history" or "" (no swipe).
    property string mode: ""
    property bool forward: false
    property bool available: false
    // Finger travel in px at the last move, positive toward the edge the chevron comes from.
    property real travel: 0
    property real base: 0
    readonly property real progress: Math.max(0, travel) / Math.max(1, width)
    // How far in the chevron may come: past the touch target by its own size.
    readonly property real reach: Theme.touchTarget + Theme.controlMd

    function begin(offset) {
        const back = offset > 0
        if (stack.settling || (back && navigation.backToParent)) {
            mode = "stack"
            base = stack.beginDrag()
            move(offset)
            return
        }
        mode = "history"
        // A chevron on its way out comes back from where it is on the screen.
        const shown = exit.running ? chevronTravel() : 0
        exit.stop()
        forward = !back
        available = back ? navigation.previous.length > 0 : navigation.canForward
        base = (forward ? -1 : 1) * unband(shown, bandSize()) - offset
        chevron.armed = false
        chevron.opacity = 1
        chevron.visible = true
        move(offset)
    }
    function move(offset) {
        if (mode === "stack") {
            stack.drag(base + offset)
            return
        }
        travel = (forward ? -1 : 1) * (base + offset)
        const t = Theme.motionScale === 0 ? reach : GestureMotion.rubberBand(Math.max(0, travel), bandSize())
        placeChevron(t)
        chevron.armed = available && progress >= Theme.gesture.commit
    }
    function end(velocity) {
        if (mode === "stack") {
            mode = ""
            stack.endDrag(velocity)
            return
        }
        mode = ""
        const speed = (forward ? -1 : 1) * velocity
        const commit = available && GestureMotion.commits(progress, speed)
        if (commit) {
            if (forward) navigation.forward()
            else navigation.back()
        }
        // The chevron fades and goes back to the edge from where it is.
        const from = chevron.x
        const to = forward ? width : -chevron.width
        slide.from = from
        slide.to = to
        slide.duration = Math.max(Theme.duration.exit * Theme.motionScale, GestureMotion.settleDuration(to - from, velocity))
        fade.duration = Theme.fade(Theme.duration.exit)
        slideStart = Date.now()
        exit.start()
    }

    // The chevron's travel in from its edge.
    function placeChevron(t) {
        chevron.x = forward ? width - t : t - chevron.width
    }
    function chevronTravel() {
        const x = Motion.value(slide.from, slide.to, Theme.easing.enter, slideStart, slide.duration)
        return forward ? width - x : x + chevron.width
    }
    // The stretch: the reach, or half of it with nothing that way.
    function bandSize() { return available ? reach : reach / 2 }
    // The finger travel that the rubber band turns into `t`.
    function unband(t, size) {
        return t <= 0 ? 0 : t * size / ((size - Math.min(t, size - 1)) * Theme.gesture.rubberBand)
    }
    property real slideStart: 0

    BackChevron {
        id: chevron
        anchors.verticalCenter: parent.verticalCenter
        visible: false
        forward: root.forward
    }
    ParallelAnimation {
        id: exit
        onFinished: {
            chevron.visible = false
            chevron.armed = false
        }
        XAnimator { id: slide; target: chevron; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter }
        OpacityAnimator { id: fade; target: chevron; to: 0; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit }
    }
}
