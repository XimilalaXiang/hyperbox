import QtQuick
import Hyperbox.Ui

// The light of a message on its way, over its host: your card at the end of a thread, or the send
// pill. A 1 px ring inside the host's edge, a band of light that sweeps along the edge and,
// faintly, across the surface while the message sends, and the seal when it has left: the edge
// lights once with a soft halo and lets go. One ShaderEffect that reaches 16 px past the host for
// the halo; every motion runs on the render thread.
//
//     SendEdge { anchors.fill: card; mode: "sending"; radius: Theme.radiusLg }
Item {
    id: root

    // '' | sending | queued | still | failed | sent.
    // - sending: the ring (send-edge-base) and the band, one sweep every 1.8 s.
    // - queued: the ring and half the band, one sweep every 7 s.
    // - still: the ring alone in send-edge-still. Sending and queued show it at reduced motion,
    //   and once `capped`.
    // - failed: the ring in send-edge-failed.
    // - sent: the light fades where it is and the seal plays once (made in this mode, it plays at
    //   once); then nothing shows.
    // The light comes and goes over 300 ms (200 ms at reduced motion).
    property string mode: ""
    property real radius: Theme.radiusLg
    // The page the host scrolls in (the reader): the light runs only while the host is in view.
    property Flickable viewport: null
    // The window is not active and the band ran its laps since it stopped being active (16, or 2
    // when queued): the edge rests still until the window is active again. A loop that runs on
    // with nobody looking keeps the render loop busy (11-24 % CPU).
    readonly property bool capped: lapsRan
    // On the item, not on its Timer: Qt 6.12.0's collector can drop a non-visual object's own
    // properties.
    property bool lapsRan: false
    readonly property bool windowActive: Window.active
    onWindowActiveChanged: if (windowActive) lapsRan = false
    // Nothing shows and nothing runs: the light has gone and the seal has played.
    readonly property bool dark: (mode === "" || mode === "sent") && fx.ringOpacity === 0 && fx.band === 0
        && !ringFade.running && !bandFade.running && !sweep.running && !sealing.running

    // The light can be seen: the host shows, in a window on screen, inside the page's view.
    readonly property bool seen: visible && WindowExposure.exposed && inView
    readonly property bool inView: {
        if (!viewport) return true
        viewport.contentY; viewport.contentHeight; viewport.height; height // mapToItem is not tracked
        const top = mapToItem(viewport, 0, 0).y
        return top < viewport.height && top + height > 0
    }
    // The mode the ring and the band keep while they fade out.
    property string shown: ""

    onModeChanged: {
        sync()
        if (mode === "sent") seal()
    }
    onSeenChanged: sync()
    onCappedChanged: sync()
    Connections {
        target: Theme
        function onMotionScaleChanged() { root.sync() }
    }
    Component.onCompleted: {
        sync()
        if (mode === "sent") seal()
    }

    // Reads `mode` itself, not bindings on it: a change handler can run before them. Stopping an
    // animator reports its end at once, so a fade's own handler can call in again: it waits.
    property bool syncing: false
    function sync() {
        if (syncing) return
        syncing = true
        try {
            update()
        } finally {
            syncing = false
        }
    }
    function update() {
        const lit = mode !== "" && mode !== "sent"
        if (lit) shown = mode
        const motion = Theme.motionScale > 0
        const sweeping = (mode === "sending" || mode === "queued") && motion && !capped
        const ms = !seen ? 0 : motion ? 300 : 200
        fade(ringFade, lit ? 1 : 0, ms)
        if (lit) fade(stillFade, mode === "still" || (mode !== "failed" && !sweeping) ? 1 : 0, ms)
        fade(bandFade, sweeping ? (mode === "queued" ? 0.5 : 1) : 0, seen && motion ? 300 : 0)
        // The band moves while it shows, and while it fades where it is.
        const moving = seen && motion && (sweeping || bandFade.running)
        const period = shown === "queued" ? 7000 : 1800
        if (moving && !(sweep.running && sweep.duration === period)) {
            sweep.stop() // writes back where the band is
            const at = fx.phase % 1
            sweep.from = at
            sweep.to = at + 1
            sweep.duration = period
            sweep.start()
        } else if (!moving && sweep.running) {
            sweep.stop()
        }
    }
    // A fade from where the value is now: stop() writes back the value on screen. One that runs
    // to the same value runs on.
    function fade(animation, to, ms) {
        if (ms > 0 && animation.running && animation.to === to) return
        animation.stop()
        const now = fx[animation.uniform]
        if (now === to) return
        if (ms <= 0) {
            fx[animation.uniform] = to
            return
        }
        animation.from = now
        animation.to = to
        animation.duration = ms
        animation.start()
    }
    function seal() {
        sealing.stop()
        if (!seen || Theme.motionScale === 0) {
            fx.seal = 2
            return
        }
        fx.seal = 0
        sealing.start()
    }

    ShaderEffect {
        id: fx
        anchors.fill: parent
        anchors.margins: -16
        visible: !root.dark

        readonly property size size: Qt.size(width, height)
        readonly property rect box: Qt.rect(16, 16, root.width, root.height)
        readonly property real radius: root.radius
        readonly property color ring: root.shown === "failed" ? Theme.sendEdgeFailed : Theme.sendEdgeBase
        readonly property color still: Theme.sendEdgeStill
        property real stillness: 0
        property real ringOpacity: 0
        readonly property color accent: Theme.accent
        property real band: 0
        property real phase: 0
        property real seal: 0
        readonly property color sealColor: Theme.sendSeal
        readonly property color haloColor: Theme.sendHalo

        // Resolved here, from this file: an item of the module resolves a relative shader URL against
        // the built resources, which have no new shader until the crate builds.
        fragmentShader: Qt.resolvedUrl("../foundation/shaders/sendedge.frag.qsb")
    }

    UniformAnimator { id: ringFade; target: fx; uniform: "ringOpacity" }
    UniformAnimator { id: stillFade; target: fx; uniform: "stillness" }
    UniformAnimator {
        id: bandFade
        target: fx
        uniform: "band"
        onRunningChanged: if (!running) root.sync()
    }
    UniformAnimator {
        id: sweep
        target: fx
        uniform: "phase"
        loops: Animation.Infinite
    }
    // The seal: 96 ms linear to its peak, then 224 ms on (0.2, 0, 0, 1).
    SequentialAnimation {
        id: sealing
        UniformAnimator { target: fx; uniform: "seal"; from: 0; to: 1; duration: 96 }
        UniformAnimator {
            target: fx
            uniform: "seal"
            from: 1
            to: 2
            duration: 224
            easing.type: Easing.BezierSpline
            easing.bezierCurve: [0.2, 0, 0, 1, 1, 1]
        }
    }
    Timer {
        interval: root.mode === "queued" ? 2 * 7000 : 16 * 1800
        running: !root.windowActive && (root.mode === "sending" || root.mode === "queued") && !root.lapsRan
        onTriggered: root.lapsRan = true
    }
}
