import QtQuick
import QtQuick.Effects
import QtQuick.Shapes
import Hyperbox.Ui

// The onboarding scene (artboards CalendarOnboard, MailOnboard): the Hyperbox box as dashed line
// art, with three cards that fall into it, for a page that has nothing to show yet.
//     OnboardScene { mode: "idle" }
//     OnboardScene { kind: "mail"; mode: "rest"; size: 132 }
// `kind`: event (calendar event cards) or mail (mail rows in miniature, one with an unread dot).
// `mode`: idle (a steady stream: a card lands every 2 s, the opening glows and the box gives a 2%
// squash), waiting (the person acts somewhere else: the cards float, the dashes march), syncing
// (the stream at double speed), rest (an empty list: the cards float, the dashes stay still) or
// done (the dashes join, the real brand mark takes the box's place and its inner card rises into
// the opening, in 1.7 s). `cards: false` shows the empty box alone (no search results).
// The drawing is the 128-unit brand geometry in the artboard's 160 × 182 view, scaled to fit;
// `size` is its width. Every loop runs from one clock, so a mode change never makes a seam; at
// motion scale 0 nothing moves and done shows the brand mark at once. Nothing runs while the scene
// or its window is hidden.
Item {
    id: root

    property string mode: "idle"
    property string kind: "event"
    property bool cards: true
    property real size: 176
    // The color around the scene: the box's opening is a hole of this color.
    property color ground: Theme.pageGround

    implicitWidth: size
    implicitHeight: Math.round(size * 182 / 160)
    Accessible.ignored: true

    readonly property bool running: visible && WindowExposure.exposed
    readonly property bool still: Theme.motionScale === 0
    // One unit of the view in pixels, and where the view's (0, 0) sits.
    readonly property real u: Math.min(width / 160, height / 182)
    readonly property real ox: (width - 160 * u) / 2 + 16 * u
    readonly property real oy: (height - 182 * u) / 2 + 48 * u

    // The clocks, in seconds: the stream (cards falling), the float and the march (waiting).
    property real streamTime: 0
    property real floatTime: 0
    property real marchTime: 0
    // 0 while the cards stream, 1 while they float in place.
    property real floatMix: still || mode === "waiting" || mode === "rest" ? 1 : 0
    Behavior on floatMix {
        enabled: !root.still
        NumberAnimation { duration: Theme.duration.slow; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
    }
    FrameAnimation {
        running: root.running && !root.still && root.mode !== "done" && root.mode !== "rest"
        onTriggered: {
            const step = frameTime / Theme.motionScale
            if (root.mode === "idle" || root.mode === "syncing")
                root.streamTime += root.mode === "syncing" ? 2 * step : step
            root.floatTime += step
            if (root.mode === "waiting") root.marchTime += step
        }
    }
    // At rest only the float moves, about 2 px a second: 30 steps a second look the same, and the
    // window then draws 30 frames a second, not one for each refresh of the display. An empty
    // list can stay on screen for hours.
    Timer {
        interval: 33
        repeat: true
        running: root.running && !root.still && root.mode === "rest" && root.cards
        property real last: 0
        onRunningChanged: last = Date.now()
        onTriggered: {
            const now = Date.now()
            root.floatTime += Math.min(0.1, (now - last) / 1000) / Theme.motionScale
            last = now
        }
    }

    // CSS cubic-bezier(x1, y1, x2, y2) at progress p.
    function bezier(x1, y1, x2, y2, p) {
        if (p <= 0) return 0
        if (p >= 1) return 1
        const ax = 3 * x1 - 3 * x2 + 1, bx = 3 * x2 - 6 * x1, cx = 3 * x1
        const ay = 3 * y1 - 3 * y2 + 1, by = 3 * y2 - 6 * y1, cy = 3 * y1
        let t = p
        for (let i = 0; i < 6; i++) {
            const x = ((ax * t + bx) * t + cx) * t - p
            const dx = (3 * ax * t + 2 * bx) * t + cx
            if (Math.abs(x) < 1e-5 || Math.abs(dx) < 1e-6) break
            t = Math.min(1, Math.max(0, t - x / dx))
        }
        return ((ay * t + by) * t + cy) * t
    }
    function ease(p) { return bezier(0.25, 0.1, 0.25, 1, p) }
    function easeInOut(p) { return bezier(0.42, 0, 0.58, 1, p) }
    function fract(v) { return v - Math.floor(v) }

    // A card lands every third of the 6 s cycle: the opening glows and the box squashes 2%.
    readonly property real landing: fract(streamTime / 2)
    readonly property real glow: (1 - floatMix) * (landing < 0.1 ? ease(landing / 0.1)
        : landing < 0.55 ? 1 - ease((landing - 0.1) / 0.45) : 0)
    readonly property real squash: (1 - floatMix) * (landing < 0.06 ? ease(landing / 0.06)
        : landing < 0.22 ? 1 - ease((landing - 0.06) / 0.16) : 0)

    // The done sequence, one pass of 1.7 s (the artboard's ob-join, ob-out, ob-in, ob-rise, ob-halo).
    property real join: 0
    property real boxOpacity: 1
    property real brandShown: 0
    property real cardRise: 0
    property real haloShown: 0
    function settleDone() {
        join = 1; boxOpacity = 0; brandShown = 1; cardRise = 1; haloShown = 0
    }
    function resetDone() {
        doneRun.stop()
        join = 0; boxOpacity = 1; brandShown = 0; cardRise = 0; haloShown = 0
    }
    onModeChanged: {
        if (mode !== "done") return resetDone()
        if (still) settleDone()
        else doneRun.restart()
    }
    Component.onCompleted: if (mode === "done") settleDone()
    ParallelAnimation {
        id: doneRun
        readonly property real scale: Theme.motionScale
        NumberAnimation {
            target: root; property: "join"; from: 0; to: 1; duration: 450 * doneRun.scale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        }
        SequentialAnimation {
            PauseAnimation { duration: 450 * doneRun.scale }
            NumberAnimation {
                target: root; property: "boxOpacity"; from: 1; to: 0; duration: 350 * doneRun.scale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
            }
        }
        SequentialAnimation {
            PauseAnimation { duration: 450 * doneRun.scale }
            NumberAnimation {
                target: root; property: "brandShown"; from: 0; to: 1; duration: 550 * doneRun.scale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
        }
        SequentialAnimation {
            PauseAnimation { duration: 700 * doneRun.scale }
            NumberAnimation {
                target: root; property: "cardRise"; from: 0; to: 1; duration: 550 * doneRun.scale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
        }
        SequentialAnimation {
            PauseAnimation { duration: 800 * doneRun.scale }
            NumberAnimation {
                target: root; property: "haloShown"; from: 0; to: 1; duration: 360 * doneRun.scale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse
            }
            NumberAnimation {
                target: root; property: "haloShown"; to: 0; duration: 540 * doneRun.scale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse
            }
        }
    }

    // The silhouette, the top face and the opening, in units of the 128 grid.
    readonly property string silhouette: "M54.47 19.50 Q64.00 14.00 73.53 19.50 L104.47 37.37 Q114.00 42.87 114.00 53.87 L114.00 85.87 Q114.00 96.87 104.47 102.37 L73.53 120.24 Q64.00 125.74 54.47 120.24 L23.53 102.37 Q14.00 96.87 14.00 85.87 L14.00 53.87 Q14.00 42.87 23.53 37.37 Z"
    readonly property string opening: "M56.38 24.17 Q64.00 19.77 71.62 24.17 L96.38 38.47 Q104.00 42.87 96.38 47.27 L66.60 64.46 Q64.00 65.96 61.40 64.46 L31.62 47.27 Q24.00 42.87 31.62 38.47 Z"

    // The accent halo behind the brand mark: a blurred ellipse (blur 18 units) as a radial falloff.
    // Gradients take pixels: ShapePath.scale moves the path only.
    Loader {
        anchors.fill: parent
        active: root.haloShown > 0
        sourceComponent: Shape {
            x: root.ox; y: root.oy
            opacity: 0.35 * root.haloShown
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillTransform: PlanarTransform.fromScale(1, 62 / 70, 64 * root.u, 66 * root.u)
                fillGradient: RadialGradient {
                    centerX: 64 * root.u; centerY: 66 * root.u; centerRadius: 115 * root.u
                    focalX: centerX; focalY: centerY
                    GradientStop { position: 0; color: Theme.accentSolid }
                    GradientStop { position: 0.35; color: Qt.alpha(Theme.accentSolid, 0.95) }
                    GradientStop { position: 0.53; color: Qt.alpha(Theme.accentSolid, 0.69) }
                    GradientStop { position: 0.61; color: Qt.alpha(Theme.accentSolid, 0.5) }
                    GradientStop { position: 0.69; color: Qt.alpha(Theme.accentSolid, 0.31) }
                    GradientStop { position: 0.77; color: Qt.alpha(Theme.accentSolid, 0.16) }
                    GradientStop { position: 0.84; color: Qt.alpha(Theme.accentSolid, 0.07) }
                    GradientStop { position: 1; color: Qt.alpha(Theme.accentSolid, 0) }
                }
                PathSvg { path: "M-51 66 A115 101.86 0 1 0 179 66 A115 101.86 0 1 0 -51 66 Z" }
            }
        }
    }

    // The shadow on the ground.
    Shape {
        x: root.ox; y: root.oy
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            scale: Qt.size(root.u, root.u)
            strokeColor: "transparent"
            fillColor: Theme.markFaceLeft
            PathSvg { path: "M26 124 A38 4 0 1 0 102 124 A38 4 0 1 0 26 124 Z" }
        }
    }

    // The dashed box. Its squash is a transform: no path changes while the cards land.
    Item {
        id: box
        x: root.ox; y: root.oy
        opacity: root.boxOpacity
        visible: opacity > 0
        transform: Scale {
            origin.x: 64 * root.u; origin.y: 125.74 * root.u
            xScale: 1 + 0.01 * root.squash; yScale: 1 - 0.02 * root.squash
        }
        Shape {
            preferredRendererType: Shape.CurveRenderer
            // The left face under the whole silhouette, the right half over it: no seam between them.
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillColor: Theme.markFaceLeft
                PathSvg { path: root.silhouette }
            }
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillColor: Theme.markFaceRight
                PathSvg { path: "M64 16.75 Q68.765 16.75 73.53 19.50 L104.47 37.37 Q114 42.87 114 53.87 L114 85.87 Q114 96.87 104.47 102.37 L73.53 120.24 Q68.765 122.99 64 122.99 Z" }
            }
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillColor: Theme.markFaceTop
                PathSvg { path: "M54.47 19.50 Q64.00 14.00 73.53 19.50 L104.47 37.37 Q114.00 42.87 104.47 48.37 L67.46 69.74 Q64.00 71.74 60.54 69.74 L23.53 48.37 Q14.00 42.87 23.53 37.37 Z" }
            }
            // The opening: a hole of the ground's color, with no outline.
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillColor: root.ground
                PathSvg { path: root.opening }
            }
            // The hidden inner edges, cut where they leave the opening.
            ShapePath {
                scale: Qt.size(root.u, root.u)
                fillColor: "transparent"
                strokeColor: Qt.alpha(Theme.markStroke, 0.8)
                strokeWidth: 1
                strokeStyle: ShapePath.DashLine
                dashPattern: [2, 4]
                capStyle: ShapePath.RoundCap
                PathSvg { path: "M64 21.97 V55.77 L55.18 60.86 M64 55.77 L72.82 60.86" }
            }
        }
        // The landing glow inside the opening.
        Shape {
            opacity: root.glow
            visible: opacity > 0
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(root.u, root.u)
                strokeColor: "transparent"
                fillTransform: PlanarTransform.fromScale(1, 16 / 34, 64 * root.u, 44 * root.u)
                fillGradient: RadialGradient {
                    centerX: 64 * root.u; centerY: 44 * root.u; centerRadius: 34 * root.u
                    focalX: centerX; focalY: centerY
                    GradientStop { position: 0; color: Qt.alpha(Theme.fg, 0.22) }
                    GradientStop { position: 1; color: Qt.alpha(Theme.fg, 0) }
                }
                PathSvg { path: root.opening }
            }
        }
        // The dashed edges: 1.5 px, dash 4 gap 5 (Qt counts dashes in stroke widths). They march
        // two dash periods per 2 s while waiting, and join to solid lines when done.
        Shape {
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                id: dashes
                scale: Qt.size(root.u, root.u)
                fillColor: "transparent"
                strokeColor: Theme.markStroke
                strokeWidth: 1.5
                strokeStyle: root.join < 1 ? ShapePath.DashLine : ShapePath.SolidLine
                dashPattern: [(4 + 5 * root.join) / 1.5, (5 - 5 * root.join) / 1.5]
                dashOffset: 12 * (1 - root.fract(root.marchTime / 2))
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                PathSvg { path: root.silhouette }
            }
            ShapePath {
                scale: dashes.scale
                fillColor: "transparent"
                strokeColor: dashes.strokeColor
                strokeWidth: dashes.strokeWidth
                strokeStyle: dashes.strokeStyle
                dashPattern: dashes.dashPattern
                dashOffset: dashes.dashOffset
                capStyle: dashes.capStyle
                joinStyle: dashes.joinStyle
                PathSvg { path: "M17 45 L60.54 69.74 Q64 71.74 67.46 69.74 L111 45" }
            }
            ShapePath {
                scale: dashes.scale
                fillColor: "transparent"
                strokeColor: dashes.strokeColor
                strokeWidth: dashes.strokeWidth
                strokeStyle: dashes.strokeStyle
                dashPattern: dashes.dashPattern
                dashOffset: dashes.dashOffset
                capStyle: dashes.capStyle
                joinStyle: dashes.joinStyle
                PathSvg { path: "M64 72 V124" }
            }
        }
    }

    // The brand mark (Hyperbox Brand hand-off): the empty box from the brand assets, and its bright
    // inner card, which rises into the opening.
    Loader {
        anchors.fill: parent
        active: root.brandShown > 0
        sourceComponent: Item {
            opacity: root.brandShown
            transform: Scale {
                origin.x: root.ox + 64 * root.u; origin.y: root.oy + 70 * root.u
                xScale: 0.96 + 0.04 * root.brandShown; yScale: xScale
            }
            Image {
                x: root.ox; y: root.oy
                width: 128 * root.u; height: 128 * root.u
                source: "../images/hyperbox-empty@2x.png"
                mipmap: true
                smooth: true
            }
            Item {
                id: inner
                anchors.fill: parent
                visible: false
                layer.enabled: true
                Shape {
                    id: innerCard
                    x: root.ox; y: root.oy + 22 * root.u * (1 - root.cardRise)
                    opacity: root.cardRise
                    preferredRendererType: Shape.CurveRenderer
                    readonly property string card: "M57.90 38.52 Q64.00 35.00 70.10 38.52 L97.50 54.35 Q103.60 57.87 97.50 61.39 L70.10 77.21 Q64.00 80.73 57.90 77.21 L30.50 61.39 Q24.40 57.87 30.50 54.35 Z"
                    ShapePath {
                        scale: Qt.size(root.u, root.u)
                        strokeColor: Qt.rgba(1, 1, 1, 0.9)
                        strokeWidth: 1.2 * root.u
                        fillGradient: LinearGradient {
                            x1: 40.24 * root.u; y1: 35 * root.u; x2: 87.76 * root.u; y2: 80.73 * root.u
                            GradientStop { position: 0; color: "#ffffff" }
                            GradientStop { position: 0.55; color: "#ecebff" }
                            GradientStop { position: 1; color: "#d6d3fb" }
                        }
                        PathSvg { path: innerCard.card }
                    }
                    ShapePath {
                        scale: Qt.size(root.u, root.u)
                        strokeColor: "transparent"
                        fillTransform: PlanarTransform.fromScale(1, 12 / 30, 64 * root.u, 55.9 * root.u)
                        fillGradient: RadialGradient {
                            centerX: 64 * root.u; centerY: 55.9 * root.u; centerRadius: 30 * root.u
                            focalX: centerX; focalY: centerY
                            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.28) }
                            GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0) }
                        }
                        PathSvg { path: "M34 55.9 A30 12 0 1 0 94 55.9 A30 12 0 1 0 34 55.9 Z" }
                    }
                }
            }
            OpeningMask { id: innerMask; scene: root; path: root.opening }
            MultiEffect {
                anchors.fill: parent
                source: inner
                maskEnabled: true
                maskSource: innerMask
            }
        }
    }

    // The cards, above the box. One mask keeps what is above the opening's front rim: a card that
    // falls past it is inside the box.
    readonly property bool mail: kind === "mail"
    readonly property real cardWidth: mail ? 38 : 36
    Loader {
        anchors.fill: parent
        active: root.boxOpacity > 0 && root.cards
        sourceComponent: Item {
            opacity: root.mode === "done" ? 0 : 1
            Behavior on opacity { NumberAnimation { duration: Theme.duration.exit; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.exit } }
            Item {
                id: cards
                anchors.fill: parent
                visible: false
                layer.enabled: true
                Repeater {
                    // x: where the card starts; y: where it floats; turn: its sway at the start (deg);
                    // offset: its place in the cycle; drift: its place in the float.
                    // tone: the event card's calendar; dot: the mail card that is unread.
                    model: root.mail ? [
                        { x: 16, y: -16, turn: -6, offset: 4 / 6, drift: 1.3 },
                        { x: 45, y: -34, turn: 3, offset: 0, drift: 0, dot: true },
                        { x: 74, y: -16, turn: 6, offset: 2 / 6, drift: 2.6 }
                    ] : [
                        { tone: 1, x: 16, y: -16, turn: -6, offset: 4 / 6, drift: 1.3 },
                        { tone: 2, x: 46, y: -34, turn: 3, offset: 0, drift: 0 },
                        { tone: 3, x: 76, y: -16, turn: 6, offset: 2 / 6, drift: 2.6 }
                    ]
                    // One card: an event card (36 × 14 units: the calendar's fill, its bar and two
                    // lines of "text") or a mail card (38 × 15). It fades in high up, drifts to the
                    // center (x and y on separate curves, so its speed never jumps) and its sway
                    // settles by three quarters of the fall.
                    Item {
                        id: card
                        required property var modelData
                        readonly property int tone: modelData.tone ?? 1
                        readonly property real p: root.fract(root.streamTime / 6 + modelData.offset)
                        readonly property real drift: root.fract((root.floatTime + modelData.drift) / 4)
                        readonly property real bob: root.still ? 0 : drift < 0.5 ? -2 + 4.5 * root.easeInOut(drift / 0.5)
                                                                                   : 2.5 - 4.5 * root.easeInOut((drift - 0.5) / 0.5)
                        readonly property real m: root.floatMix
                        readonly property real fallX: modelData.x + (64 - root.cardWidth / 2 - modelData.x) * root.bezier(0.45, 0, 0.55, 1, p)
                        readonly property real fallY: -58 + 120 * root.bezier(0.5, 0, 0.8, 0.6, p)
                        x: root.ox + root.u * (fallX + (modelData.x - fallX) * m)
                        y: root.oy + root.u * (fallY + (modelData.y + bob - fallY) * m)
                        width: root.cardWidth * root.u
                        height: (root.mail ? 15 : 14) * root.u
                        rotation: (1 - m) * (p < 0.75 ? modelData.turn * (1 - root.easeInOut(p / 0.75)) : 0)
                        opacity: m + (1 - m) * (p < 0.14 ? root.bezier(0.45, 0, 0.55, 1, p / 0.14) : 1)
                        antialiasing: true

                        Item {
                            anchors.fill: parent
                            visible: !root.mail
                            Rectangle {
                                anchors.fill: parent
                                radius: 3 * root.u
                                antialiasing: true
                                color: [Theme.cal1Fill, Theme.cal2Fill, Theme.cal3Fill][card.tone - 1]
                            }
                            Rectangle {
                                width: 2.5 * root.u; height: parent.height
                                radius: width / 2
                                antialiasing: true
                                color: [Theme.cal1Bar, Theme.cal2Bar, Theme.cal3Bar][card.tone - 1]
                            }
                            Repeater {
                                model: [{ y: 4, w: 20, a: 0.75 }, { y: 8.5, w: 10, a: 0.4 }]
                                Rectangle {
                                    required property var modelData
                                    x: 7 * root.u; y: modelData.y * root.u
                                    width: modelData.w * root.u; height: 2 * root.u
                                    radius: root.u
                                    antialiasing: true
                                    opacity: modelData.a
                                    color: [Theme.cal1Ink, Theme.cal2Ink, Theme.cal3Ink][card.tone - 1]
                                }
                            }
                        }
                        // A mail row in miniature: the card, the sender's avatar, the sender and
                        // the subject, and the unread dot in the accent.
                        Item {
                            anchors.fill: parent
                            visible: root.mail
                            Rectangle {
                                anchors.fill: parent
                                radius: 3 * root.u
                                antialiasing: true
                                color: Theme.surfaceCard
                                border.width: 0.75 * root.u
                                border.color: Theme.markStroke
                            }
                            Rectangle {
                                x: 3.3 * root.u; y: 4.3 * root.u
                                width: 6.4 * root.u; height: width
                                radius: width / 2
                                antialiasing: true
                                color: Theme.markStroke
                            }
                            Repeater {
                                model: [{ y: 4, w: 16, h: 2, a: 0.9 }, { y: 8.6, w: 20, h: 1.8, a: 0.45 }]
                                Rectangle {
                                    required property var modelData
                                    x: 12.5 * root.u; y: modelData.y * root.u
                                    width: modelData.w * root.u; height: modelData.h * root.u
                                    radius: height / 2
                                    antialiasing: true
                                    opacity: modelData.a
                                    color: Theme.fgMuted
                                }
                            }
                            Rectangle {
                                visible: card.modelData.dot === true
                                x: 31.4 * root.u; y: 2.4 * root.u
                                width: 3.2 * root.u; height: width
                                radius: width / 2
                                antialiasing: true
                                color: Theme.accentSolid
                            }
                        }
                    }
                }
            }
            OpeningMask {
                id: above
                scene: root
                path: "M-60 -120 H190 V42.87 H104 L64 65.96 L24 42.87 H-60 Z"
            }
            // The cards' soft shadow (2 units down, blur 3) and the mask, in one pass.
            MultiEffect {
                anchors.fill: parent
                source: cards
                shadowEnabled: true
                shadowColor: Qt.rgba(0, 0, 0, 0.18)
                shadowVerticalOffset: 2 * root.u
                shadowHorizontalOffset: 0
                blurMax: 8
                shadowBlur: 3 * root.u / 8
                maskEnabled: true
                maskSource: above
            }
        }
    }

    // A white region in units of `scene`, as a mask over the whole scene.
    component OpeningMask: Item {
        id: mask
        required property Item scene
        property string path
        anchors.fill: parent
        visible: false
        layer.enabled: true
        Shape {
            x: mask.scene.ox; y: mask.scene.oy
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(mask.scene.u, mask.scene.u)
                strokeColor: "transparent"
                fillColor: "white"
                PathSvg { path: mask.path }
            }
        }
    }
}
