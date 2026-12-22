import QtQuick
import Hyperbox.Ui
import Hyperbox.Render

// The signature window's preview, which is also the editor (artboard Signatures): a mail on the
// paper of a mail program, white or dark, with a short message above the signature. Each part
// that holds a field (`data-hb`, the marks MailDocument measures in its layout thread) takes a
// hover outline, a click or Enter or Space (it opens that part in the inspector), and keyboard
// focus (Tab). The paper is the app's own reading surface in the theme's light or dark palette (the
// one on show, or its pair), so the preview looks like mail in Hyperbox; the selection colours
// follow the paper.
// A new signature crossfades in: the old one leaves first (duration-exit, from the busy dim when
// AI changed it), the new one starts 40 ms later; a change of shape rises 3 px once the paper's
// height is 60% grown, a change of paint fades in place. The paper's height follows the page.
// After an AI change, each changed part shows a held tint that fades over duration-pulse.
Rectangle {
    id: root

    required property QtObject editor
    property bool dark: false
    property bool phone: false
    // The part open in the inspector, and the part hovered in the inspector's list.
    property string selected: ""
    property string hovered: ""
    // While AI writes: the signature dims (`busy`), or the skeleton stands in for a first one.
    property bool busy: false
    property bool skeleton: false
    property bool logoFailed: false
    // Clicks and keys pick parts (off while AI works).
    property bool interactive: true
    // For tests: the part with keyboard focus, the marks on show and the shown layer.
    readonly property string focusedPart: marks.focused
    readonly property var shownMarks: front.marks
    readonly property Item front: layerA.isFront ? layerA : layerB
    readonly property bool settled: front.loaded === front.html && front.html !== "" && !inAnim.running && !outAnim.running

    signal picked(string part)

    // The theme's palette for this paper: the one on show when it matches, else its light or dark
    // pair (a System theme's pair is the other System palette).
    readonly property var pal: {
        const shownDark = Theme.surface.hslLightness < 0.5
        if (shownDark === dark) return Theme._palette
        const id = (Theme.current.startsWith("system-") ? "system-" : "") + (dark ? "dark" : "light")
        return Theme.systemPalettes[id] ?? Theme._palettes[id] ?? Theme._palettes[dark ? "dark" : "light"]
    }
    readonly property color paper: pal.surface
    readonly property color sel: dark ? Oklch.color(0.74, 0.17, 280) : Oklch.color(0.48, 0.2058, 280)
    readonly property color err: dark ? Oklch.color(0.72, 0.16, 25) : Oklch.color(0.50, 0.19, 27)
    readonly property int padTop: phone ? 26 : 34
    readonly property int padX: phone ? 22 : 38
    readonly property int padBottom: phone ? 30 : 38
    readonly property string currentHtml: dark ? editor.previewDark : editor.previewLight

    // The inspector names a part "role" for its title and company, whatever the design marks.
    function paneOf(mark) { return mark === "title" || mark === "company" ? "role" : mark }

    implicitWidth: phone ? 340 : 600
    implicitHeight: padTop + message.implicitHeight + 16 + sigBox.height + padBottom
    radius: Theme.radiusLg
    color: paper
    border.width: 1
    border.color: pal.line
    Behavior on color { ColorAnimation { duration: Theme.duration.base * Theme.motionScale } }

    // A click on the paper off every part leaves the part that is open.
    TapHandler {
        enabled: root.interactive
        onTapped: eventPoint => {
            const p = eventPoint.position
            if (root.front.markAt(p.x - sigBox.x, p.y - sigBox.y, 4) === "") root.picked("")
        }
    }

    MailDocument {
        id: message
        x: root.padX
        y: root.padTop
        width: root.width - 2 * root.padX
        height: implicitHeight
        enabled: false
        html: "<html><body style=\"margin:0\"><div style=\"font-family:-apple-system,'Segoe UI',Helvetica,Arial,sans-serif;font-size:14px;line-height:21px;color:"
              + root.pal.fgMuted + "\"><p style=\"margin:0 0 10px\">" + qsTr("Hi Sam,") + "</p><p style=\"margin:0 0 10px\">"
              + qsTr("Thanks for the notes. I will send the new draft on Friday.") + "</p><p style=\"margin:0\">" + qsTr("Best,") + "</p></div></body></html>"
        Accessible.ignored: true
    }

    // The signature: two layers that take turns, so the old one stays while the new one lays out.
    Item {
        id: sigBox
        x: root.padX
        y: message.y + message.implicitHeight + 16
        width: root.width - 2 * root.padX
        height: root.skeleton ? skeletonShape.implicitHeight : Math.max(1, root.front.pageHeight)
        Behavior on height {
            id: grow
            NumberAnimation { duration: Theme.duration.base * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard }
        }

        component Layer: MailDocument {
            property bool isFront: false
            width: sigBox.width
            height: implicitHeight
            enabled: false
            markAttribute: "data-hb"
            transform: Translate { id: rise }
            property alias rise: rise
            Accessible.ignored: true
        }
        Layer { id: layerA; isFront: true }
        Layer { id: layerB }

        // The skeleton of a first signature, from the first frame until AI's design comes: a logo,
        // a divider, the name, two quieter lines and a row of links, in the paper's palette. The
        // bars pulse one after another and a sheen sweeps across them, so the wait reads as work.
        Item {
            id: skeletonShape
            objectName: "signatureSkeleton"
            implicitHeight: 64
            width: parent.width
            height: implicitHeight
            clip: true
            visible: opacity > 0
            opacity: root.skeleton ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: Theme.duration.exit * Theme.motionScale; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard } }
            readonly property color bar: root.pal.surfaceSelected
            readonly property color strong: root.pal.surfacePressed
            readonly property bool moving: visible && root.visible && Theme.motionScale > 0 && root.WindowExposure.exposed

            component Bar: Rectangle {
                id: bar
                property int order: 0
                radius: Math.min(4, height / 2)
                color: skeletonShape.bar
                SequentialAnimation on opacity {
                    loops: Animation.Infinite
                    running: skeletonShape.moving
                    PauseAnimation { duration: bar.order * Theme.timing.staggerSkeleton }
                    NumberAnimation { to: 0.45; duration: Theme.duration.pulse / 2; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                    NumberAnimation { to: 1; duration: Theme.duration.pulse / 2; easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.pulse }
                }
            }
            Bar { x: 0; y: 8; width: 48; height: 48; radius: Theme.radiusMd; order: 0 }
            Rectangle { x: 62; y: 8; width: 1; height: 48; color: root.pal.line }
            Bar { x: 76; y: 8; width: 132; height: 12; order: 1; color: skeletonShape.strong }
            Bar { x: 76; y: 27; width: 188; height: 9; order: 2 }
            Bar { x: 76; y: 42; width: 104; height: 9; order: 3 }
            Row {
                x: 196; y: 42
                spacing: 6
                Repeater {
                    model: 3
                    Bar { required property int index; width: 9; height: 9; radius: 2; order: 3 + index }
                }
            }
            // The sheen: a soft band of the paper's own colour that crosses the bars. Over the paper it
            // is the paper, so it shows only on the bars, on the light paper and on the dark one.
            Rectangle {
                id: sheen
                width: 120
                height: parent.height
                visible: skeletonShape.moving
                opacity: 0.6
                gradient: Gradient {
                    orientation: Gradient.Horizontal
                    GradientStop { position: 0; color: Qt.alpha(root.paper, 0) }
                    GradientStop { position: 0.5; color: root.paper }
                    GradientStop { position: 1; color: Qt.alpha(root.paper, 0) }
                }
                XAnimator on x {
                    from: -sheen.width
                    to: 300
                    duration: 1400
                    loops: Animation.Infinite
                    running: skeletonShape.moving
                    easing.type: Easing.InOutQuad
                }
            }
            Accessible.role: Accessible.StaticText
            Accessible.name: qsTr("Writing a signature")
        }
    }

    // The crossfade. A new revision or the other paper goes to the back layer; once it is laid out,
    // the layers swap.
    property var pendingKind: "fresh"
    property Item back: null
    function show(kind) {
        const next = layerA.isFront ? layerB : layerA
        // Read from `dark` here: a change handler can run before `currentHtml` follows it.
        const html = root.dark ? root.editor.previewDark : root.editor.previewLight
        root.pendingKind = kind
        root.back = next
        if (next.html === html && next.loaded === next.html) swap()
        else next.html = html
    }
    function swap() {
        const next = root.back
        if (!next) return
        root.back = null
        const old = root.front
        dim.stop()
        outAnim.stop()
        inAnim.stop()
        const kind = root.pendingKind
        // The leaving layer starts where it stands (the busy dim).
        outAnim.from = old.opacity
        outAnim.target = old
        inAnim.target = next
        inAnim.riseFrom = kind === "paint" ? 0 : 3
        inAnim.delay = Theme.duration.exit * 0.4 + (kind === "shape" ? Theme.duration.base * 0.6 : 0)
        next.opacity = 0
        old.isFront = false
        next.isFront = true
        old.z = 1
        next.z = 0
        const level = root.skeleton ? 0 : root.busy ? 0.4 : 1
        inTo.to = level
        if (Theme.motionScale === 0 || !root.visible) {
            old.opacity = 0
            next.opacity = level
        } else {
            outAnim.start()
            inAnim.start()
        }
        if (root.editor.marked !== "" && root.flashRevision !== root.editor.revision) {
            root.flashRevision = root.editor.revision
            flash.restart()
        }
    }
    property int flashRevision: -1
    Connections {
        target: root.back
        function onLoadedChanged() { if (root.back && root.back.loaded === root.back.html) root.swap() }
    }
    Connections {
        target: root.editor
        function onRevisionChanged() { root.show(root.editor.changeKind) }
    }
    onDarkChanged: show("paint")
    Component.onCompleted: if (currentHtml !== "") { layerA.html = currentHtml }

    NumberAnimation {
        id: outAnim
        property: "opacity"
        to: 0
        duration: Theme.duration.exit * Theme.motionScale
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Theme.easing.standard
        onFinished: if (target && !target.isFront) target.opacity = 0
    }
    SequentialAnimation {
        id: inAnim
        property Item target
        property real riseFrom: 3
        property int delay: 40
        readonly property int duration: Theme.duration.slow
        ScriptAction { script: if (inAnim.target) inAnim.target.rise.y = inAnim.riseFrom }
        PauseAnimation { duration: inAnim.delay * Theme.motionScale }
        ParallelAnimation {
            NumberAnimation {
                id: inTo
                target: inAnim.target; property: "opacity"
                duration: inAnim.duration * Theme.motionScale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
            NumberAnimation {
                target: inAnim.target?.rise ?? null; property: "y"; to: 0
                duration: inAnim.duration * Theme.motionScale
                easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.enter
            }
        }
    }
    // The busy dim on the shown signature. The dim lifts after a short wait: when AI's answer comes,
    // the old signature leaves from the dim instead (the swap stops this). The skeleton of a first
    // suggestion takes the signature's place.
    onBusyChanged: if (!inAnim.running && !root.back) fadeTo(busy ? 0.4 : 1, busy ? 0 : 60)
    onSkeletonChanged: if (skeleton) fadeTo(0, 0); else if (!root.back) fadeTo(busy ? 0.4 : 1, 60)
    function fadeTo(level, wait) {
        dim.stop()
        dimWait.duration = wait
        dimTo.target = root.front
        dimTo.to = level
        if (Theme.motionScale === 0 || !root.visible) root.front.opacity = level
        else dim.start()
    }
    SequentialAnimation {
        id: dim
        PauseAnimation { id: dimWait }
        NumberAnimation {
            id: dimTo
            property: "opacity"
            duration: Theme.duration.base * Theme.motionScale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        }
    }

    // The mark after an AI change: held for 30% of duration-pulse, then fading; with reduced motion
    // it shows for 1.2 s with no fade.
    property real flashLevel: 0
    SequentialAnimation {
        id: flash
        PropertyAction { target: root; property: "flashLevel"; value: 1 }
        PauseAnimation { duration: Theme.motionScale === 0 ? Theme.duration.pulse : inAnim.delay + Theme.duration.pulse * 0.3 * Theme.motionScale }
        NumberAnimation {
            target: root; property: "flashLevel"; to: 0
            duration: Theme.duration.pulse * 0.7 * Theme.motionScale
            easing.type: Easing.BezierSpline; easing.bezierCurve: Theme.easing.standard
        }
        PropertyAction { target: root; property: "flashLevel"; value: 0 }
    }

    // The marks: one item per marked part, over the drawn page.
    Item {
        id: marks
        x: sigBox.x
        y: sigBox.y
        width: sigBox.width
        height: sigBox.height
        visible: !root.skeleton && root.front.measured
        property string focused: ""
        readonly property var list: root.front.marks
        readonly property var flashed: root.editor.marked.split(" ").filter(s => s !== "")

        Repeater {
            model: marks.list.length
            Item {
                id: mark
                required property int index
                readonly property var box: marks.list[index] ?? ({ name: "", x: 0, y: 0, width: 0, height: 0 })
                readonly property string pane: root.paneOf(box.name)
                readonly property bool image: box.name === "logo"
                // Each line has 2 px by 4 px of room, so the outline never touches the text.
                readonly property real padX: image ? 2 : 4
                readonly property real padY: image ? 2 : 2
                readonly property bool isSelected: root.selected !== "" && root.selected === pane
                readonly property bool isHovered: hover.hovered || root.hovered === pane
                readonly property bool isFocused: activeFocus
                readonly property bool isFlashed: marks.flashed.indexOf(box.name) >= 0
                x: box.x - padX
                y: box.y - padY
                width: box.width + 2 * padX
                height: box.height + 2 * padY
                activeFocusOnTab: root.interactive
                onActiveFocusChanged: if (activeFocus) marks.focused = pane; else if (marks.focused === pane) marks.focused = ""
                Accessible.role: Accessible.Button
                Accessible.name: ({ name: qsTr("Name"), role: qsTr("Title and company"), phone: qsTr("Phone"), links: qsTr("Links"), logo: qsTr("Logo") })[pane] ?? pane
                Keys.onPressed: event => {
                    if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                        root.picked(mark.pane)
                        event.accepted = true
                    }
                }
                HoverHandler { id: hover; enabled: root.interactive; cursorShape: Qt.PointingHandCursor }
                TapHandler { enabled: root.interactive; onTapped: root.picked(mark.pane) }

                // The AI change tint.
                Rectangle {
                    anchors.fill: parent
                    radius: mark.image ? 10 : 4
                    visible: mark.isFlashed && root.flashLevel > 0
                    opacity: root.flashLevel
                    color: Qt.alpha(root.sel, 0.14)
                    border.width: 1
                    border.color: Qt.alpha(root.sel, 0.5)
                }
                // A logo that did not upload: the picture at 40% (paper over it) and the error ring.
                Rectangle {
                    x: mark.padX; y: mark.padY
                    width: mark.box.width; height: mark.box.height
                    visible: mark.image && root.logoFailed
                    radius: 10
                    color: Qt.alpha(root.paper, 0.6)
                }
                Rectangle {
                    anchors.fill: parent
                    anchors.margins: -2
                    visible: mark.image && root.logoFailed
                    radius: 12
                    color: "transparent"
                    border.width: 2
                    border.color: root.err
                }
                // Hover 1 px, selected 1.5 px with a 5% fill, keyboard focus 2 px. On a failed logo
                // the ring sits 3 px outside the error ring.
                Rectangle {
                    readonly property real out: mark.image && root.logoFailed ? 7 : mark.isFocused ? 1 : 0
                    anchors.fill: parent
                    anchors.margins: -out
                    radius: (mark.image ? 10 : 4) + out
                    color: mark.isSelected && !(mark.image && root.logoFailed) ? Qt.alpha(root.sel, 0.05) : "transparent"
                    border.width: mark.isFocused ? 2 : mark.isSelected ? 1.5 : mark.isHovered ? 1 : 0
                    border.color: root.sel
                    visible: border.width > 0
                }
            }
        }
    }
}
