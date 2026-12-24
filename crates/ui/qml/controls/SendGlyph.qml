import QtQuick
import Hyperbox.Ui

// The send plane or the check of Icons.paths, drawn by a shader so that it can draw itself in,
// turn round and fly off on the render thread: a Shape whose dash moves strokes again on the CPU
// on every frame, and a mirror (xScale) has no animator. At rest the check is the Icon of the
// same size, stroke and color, pixel for pixel; the plane differs from it in a few edge pixels
// only (sendglyph.frag).
//     SendGlyph { name: "check"; color: Theme.success }
//     glyph.draw(80); glyph.pop(120)   // the Sent check
// Its parts move inside a fixed box, so a layout that places it never fights an animator. At
// motion scale 0 nothing moves: draw and pop show the glyph whole at once, flipBack and launch
// leave it as it is.
Item {
    id: root

    // send | check
    property string name: "send"
    property int size: 16
    property color color: Theme.fgMuted
    // Stroke width on the 24 px grid, as Icon's.
    property real stroke: 1.75
    // Each stroke shows its first `drawn` units of the 24 grid, as CSS draws a stroke with
    // stroke-dasharray 24 and stroke-dashoffset 24 - drawn. The default shows every stroke whole.
    property alias drawn: effect.drawn
    // 1 → -1: the glyph turned round, about its box's center and 2 px to the left at -1.
    property alias flip: effect.flip
    // True from draw(), flipBack(), pop() or launch() until the motion ends.
    readonly property bool moving: drawing.running || turning.running || popping.running || leaving.running

    implicitWidth: size
    implicitHeight: size
    Accessible.ignored: true

    // The check draws in over 240 ms after `delay` ms (curve 0, 0, 0, 1). It shows nothing until
    // then.
    function draw(delay = 0) {
        drawing.stop()
        if (!animates()) {
            effect.drawn = whole
            return
        }
        effect.drawn = 0
        drawing.duration = delay + 240
        drawing.easing.bezierCurve = Motion.delayed(root.decelerate, delay, delay + 240)
        drawing.start()
    }
    // The plane turns to point back (Undo, 220 ms, curve 0.2, 0, 0, 1), or forward again with
    // flipBack(false) (an Undo that came too late).
    function flipBack(back = true) {
        turning.stop()
        turning.from = effect.flip
        turning.to = back ? -1 : 1
        if (Theme.motionScale === 0 || turning.from === turning.to) return
        if (visible) turning.start()
        else effect.flip = turning.to
    }
    // Comes in from 0.6 of its size on the bouncy spring after `delay` ms, at 0.6 until then.
    function pop(delay = 0) {
        popping.stop()
        if (!animates()) {
            body.scale = 1
            return
        }
        const spring = Theme.spring.bouncy
        popping.duration = delay + spring.duration
        popping.easing.bezierCurve = Motion.delayed(spring.curve, delay, delay + spring.duration)
        popping.start()
    }
    // The plane leaves: up and to the right, turning and fading (220 ms, curve 0.3, 0, 0.8, 0.15).
    // rest() brings it back.
    function launch() {
        if (Theme.motionScale === 0) return
        if (visible) leaving.start()
        else gone()
    }
    // Whole, pointing forward, in its place: as a new sentence shows it.
    function rest() {
        for (const motion of [drawing, turning, popping, leaving])
            motion.stop()
        effect.drawn = whole
        effect.flip = 1
        body.x = 0
        body.y = 0
        body.rotation = 0
        body.opacity = 1
        body.scale = 1
    }
    // Every motion that runs, at its end at once.
    function finish() {
        if (drawing.running) {
            drawing.stop()
            effect.drawn = whole
        }
        if (turning.running) {
            turning.stop()
            effect.flip = turning.to
        }
        if (popping.running) {
            popping.stop()
            body.scale = 1
        }
        if (leaving.running) {
            leaving.stop()
            gone()
        }
    }

    // More than the longest stroke (the plane's outline, 61.6 units).
    readonly property real whole: 1000
    readonly property var decelerate: [0, 0, 0, 1, 1, 1]
    readonly property var leave: [0.3, 0, 0.8, 0.15, 1, 1]
    function animates() { return Theme.motionScale > 0 && visible }
    function gone() {
        body.x = 9
        body.y = -9
        body.rotation = -12
        body.opacity = 0
    }

    // A motion does not wait in a hidden glyph: it ends at once.
    onVisibleChanged: if (!visible) finish()

    Item {
        id: body
        width: root.size
        height: root.size

        Icon {
            visible: !Graphics.shaders
            name: root.name
            size: root.size
            stroke: root.stroke
            color: root.color
        }
        ShaderEffect {
            id: effect

            // Room for the stroke's half width, its edge's antialiasing, and the 2 px of the flip.
            readonly property real inset: 3
            x: -inset
            y: -inset
            width: root.size + 2 * inset
            height: root.size + 2 * inset

            readonly property color color: root.color
            readonly property size itemSize: Qt.size(width, height)
            readonly property real box: root.size
            readonly property real stroke: root.stroke
            property real drawn: root.whole
            property real flip: 1
            readonly property real shape: root.name === "check" ? 1 : 0

            fragmentShader: Qt.resolvedUrl("../foundation/shaders/sendglyph.frag.qsb")
        }
    }

    UniformAnimator {
        id: drawing
        target: effect
        uniform: "drawn"
        from: 0
        to: 24
        easing.type: Easing.BezierSpline
    }
    UniformAnimator {
        id: turning
        target: effect
        uniform: "flip"
        duration: 220
        easing.type: Easing.BezierSpline
        easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
    }
    ScaleAnimator {
        id: popping
        target: body
        from: 0.6
        to: 1
        easing.type: Easing.BezierSpline
    }
    ParallelAnimation {
        id: leaving
        // The same ends as gone().
        XAnimator { target: body; from: 0; to: 9; duration: 220; easing.type: Easing.BezierSpline; easing.bezierCurve: root.leave }
        YAnimator { target: body; from: 0; to: -9; duration: 220; easing.type: Easing.BezierSpline; easing.bezierCurve: root.leave }
        RotationAnimator { target: body; from: 0; to: -12; duration: 220; easing.type: Easing.BezierSpline; easing.bezierCurve: root.leave }
        OpacityAnimator { target: body; from: 1; to: 0; duration: 220; easing.type: Easing.BezierSpline; easing.bezierCurve: root.leave }
    }
}
