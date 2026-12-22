import QtQuick
import Hyperbox.Ui

// The time slot of your own message on its way (MessageCard `sendStatus`):
//     SendStatus { status: "sending" }
// sending and retrying: the plane and the word; queued: a clock; failed: an alert and "Not sent",
// in danger; sent: a check that draws itself in success, and "Sent"; time: a MailTimestamp of
// `time` with the `exactTime` tooltip, so at rest the slot is the card's own time.
// A change: the words before fade where they are (the plane leaves up and to the right), the new
// words rise 3 px into place, and the slot's width follows on the smooth spring, so the buttons
// beside it glide. That width is the one part that moves the layout on each frame; the rest runs
// on the render thread. Reduced motion: a 200 ms crossfade, and the width changes at once.
// Screen readers hear each status once when it shows (Not sent at once), never the time.
Item {
    id: root

    // "" | sending | retrying | queued | failed | sent | time
    property string status: ""
    property string time
    property string exactTime
    // The pointer is over the time of a collapsed card, whose click target covers it.
    property bool hoveredThroughCard: false
    // The plane holds still: the light's loop is capped while the window idles, or a shell carries
    // the card (its bob starts at the landing).
    property bool capped: false

    // Each announcement, as screen readers hear it; `assertive` when it interrupts them.
    signal announced(string text, bool assertive)

    readonly property var words: ({
        sending: qsTr("Sending"), retrying: qsTr("Retrying"), queued: qsTr("Queued"),
        failed: qsTr("Not sent"), sent: qsTr("Sent")
    })
    // The words of a status, or the time.
    function label(of) { return of === "time" ? time : words[of] ?? "" }

    // The face on show; the other one fades out of the last change.
    property Item shown: faceA
    readonly property bool moving: Theme.motionScale > 0 && !capped && visible && WindowExposure.exposed

    // The width that the layout gives the slot: the shown face's, or the motion between two faces.
    property real shownWidth: 0
    implicitWidth: shownWidth
    implicitHeight: Theme.text.caption.lineHeight

    Accessible.role: Accessible.StaticText
    Accessible.name: label(status)
    // The time speaks for itself: it is the card's own MailTimestamp.
    Accessible.ignored: status === "" || status === "time"

    function restWidth() { shownWidth = Qt.binding(() => root.shown.implicitWidth) }
    // The status that screen readers heard last: a status is heard once, until another one shows.
    property string spoken: ""
    function speak() {
        if (!(status in words)) {
            spoken = ""
            return
        }
        if (status === spoken) return
        spoken = status
        const assertive = status === "failed"
        Accessible.announce(words[status], assertive ? Accessible.Assertive : Accessible.Polite)
        announced(words[status], assertive)
    }

    property bool ready: false
    Component.onCompleted: {
        faceA.status = status
        restWidth()
        ready = true
        // Once the card that holds it is in place.
        Qt.callLater(speak)
    }
    onStatusChanged: if (ready) change()

    function change() {
        const old = shown, next = shown === faceA ? faceB : faceA
        old.finish()
        next.finish()
        widthMotion.stop()
        const from = shownWidth
        next.status = status
        shown = next
        speak()
        const planeLeaves = old.plane && !next.plane
        old.leave(planeLeaves)
        next.enter(status === "sent" || status === "failed" ? 140 : status === "time" ? 80 : 0)
        if (Theme.motionScale === 0) {
            restWidth()
            return
        }
        shownWidth = from
        widthMotion.to = next.implicitWidth
        widthMotion.restart()
    }

    // Layout.preferredWidth on the smooth spring, after 60 ms.
    NumberAnimation {
        id: widthMotion
        target: root
        property: "shownWidth"
        duration: (60 + Theme.spring.smooth.duration) * Theme.motionScale
        easing.type: Easing.BezierSpline
        easing.bezierCurve: Motion.delayed(Theme.spring.smooth.curve, 60, 60 + Theme.spring.smooth.duration)
        onFinished: root.restWidth()
    }

    component Face: Item {
        id: face

        property string status: ""
        property string text
        property string time
        property string exactTime
        property bool hoveredThroughCard: false
        // The plane bobs while this face is on show and motion may run.
        property bool bobbing: false
        readonly property bool plane: status === "sending" || status === "retrying"
        readonly property bool reduced: Theme.motionScale === 0

        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        // Known at once, not after a layout pass: the width motion reads it in the same step.
        implicitWidth: status === "time" ? stamp.implicitWidth : text !== "" ? mark.width + 5 + word.implicitWidth : 0
        implicitHeight: Theme.text.caption.lineHeight
        width: implicitWidth
        height: implicitHeight
        visible: status !== ""

        // The words come in after `delay` ms: they rise 3 px and fade in over 200 ms; a check
        // draws itself in over 240 ms with them and pops from 0.6 on the bouncy spring 60 ms after
        // them. Reduced motion: a 200 ms fade.
        property int delay: 0
        function enter(after) {
            delay = reduced ? 0 : after * Theme.motionScale
            if (status === "") return
            fadeIn.restart()
            if (reduced) return
            rise.restart()
            if (status === "sent") {
                check.draw(delay)
                check.pop(delay + 60 * Theme.motionScale)
            }
        }
        // The words fade where they are (80 ms; 40 ms later when the plane leaves), and the plane
        // flies up and to the right. Reduced motion: a 200 ms fade.
        property bool planeLeaves: false
        property bool leaving: false
        function leave(withPlane) {
            if (status === "") return
            leaving = true
            planeLeaves = withPlane && !reduced
            fadeOut.restart()
            if (planeLeaves) planeOut.restart()
        }
        // Every motion at its end, at once: the next change starts from rest, and a face that left
        // is empty.
        function finish() {
            fadeIn.stop()
            rise.stop()
            fadeOut.stop()
            planeOut.stop()
            check.finish()
            opacity = 1
            lift.y = 0
            planeWrap.x = 0
            planeWrap.y = 0
            planeWrap.rotation = 0
            planeWrap.opacity = 1
            if (leaving) status = ""
            leaving = false
        }

        Item {
            id: lift
            width: face.width
            height: face.height

            Label {
                id: word
                visible: face.status !== "time"
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                style: Theme.text.caption
                color: face.status === "failed" ? Theme.danger : face.status === "sent" ? Theme.fgMuted : Theme.fgSubtle
                font.features: { "tnum": 1 }
                text: face.text
                Accessible.ignored: true
            }
            Item {
                id: mark
                visible: face.status !== "time"
                anchors.right: word.left
                anchors.rightMargin: 5
                anchors.verticalCenter: parent.verticalCenter
                width: 13
                height: 13
                // The plane's own place: it leaves from here, and bobs inside it.
                Item {
                    id: planeWrap
                    visible: face.plane
                    width: 13
                    height: 13
                    Icon {
                        id: planeIcon
                        name: "send"
                        size: 13
                        color: Theme.fgSubtle
                    }
                }
                Icon {
                    visible: face.status === "queued"
                    name: "clock"
                    size: 13
                    color: Theme.fgSubtle
                }
                Icon {
                    visible: face.status === "failed"
                    name: "alert"
                    size: 13
                    color: Theme.danger
                }
                SendGlyph {
                    id: check
                    visible: face.status === "sent"
                    name: "check"
                    size: 13
                    stroke: 2
                    color: Theme.success
                }
            }
            MailTimestamp {
                id: stamp
                visible: face.status === "time"
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                hoveredThroughCard: face.hoveredThroughCard
                exactTime: face.exactTime
                style: Theme.text.caption
                color: Theme.fgSubtle
                font.features: { "tnum": 1 }
                text: face.time
            }
        }

        // The motions' values live on the face, an item: Qt 6.12.0's collector can drop what QML
        // declares on an animation.
        readonly property int enterTime: reduced ? 200 : delay + 200 * Theme.motionScale
        readonly property var enterCurve: reduced ? Theme.easing.linear : Motion.delayed([0, 0, 0, 1, 1, 1], delay, enterTime)
        readonly property int fadeWait: planeLeaves ? 40 * Theme.motionScale : 0
        readonly property int leaveTime: 220 * Theme.motionScale
        readonly property var leaveCurve: [0.3, 0, 0.8, 0.15, 1, 1]
        readonly property var bobCurve: [0.42, 0, 0.58, 1, 1, 1]
        OpacityAnimator {
            id: fadeIn
            target: face
            from: 0
            to: 1
            duration: face.enterTime
            easing.type: Easing.BezierSpline
            easing.bezierCurve: face.enterCurve
        }
        YAnimator {
            id: rise
            target: lift
            from: 3
            to: 0
            duration: face.enterTime
            easing.type: Easing.BezierSpline
            easing.bezierCurve: face.enterCurve
        }
        OpacityAnimator {
            id: fadeOut
            target: face
            from: 1
            to: 0
            duration: face.reduced ? 200 : face.fadeWait + 80 * Theme.motionScale
            easing.type: Easing.BezierSpline
            easing.bezierCurve: face.fadeWait > 0 ? Motion.delayed(Theme.easing.linear, face.fadeWait, face.fadeWait + 80 * Theme.motionScale)
                                                  : Theme.easing.linear
            onFinished: face.finish()
        }
        ParallelAnimation {
            id: planeOut
            XAnimator { target: planeWrap; from: 0; to: 12; duration: face.leaveTime; easing.type: Easing.BezierSpline; easing.bezierCurve: face.leaveCurve }
            YAnimator { target: planeWrap; from: 0; to: -9; duration: face.leaveTime; easing.type: Easing.BezierSpline; easing.bezierCurve: face.leaveCurve }
            RotationAnimator { target: planeWrap; from: 0; to: -6; duration: face.leaveTime; easing.type: Easing.BezierSpline; easing.bezierCurve: face.leaveCurve }
            OpacityAnimator { target: planeWrap; from: 1; to: 0; duration: face.leaveTime; easing.type: Easing.BezierSpline; easing.bezierCurve: face.leaveCurve }
        }
        // The plane bobs 1 px across and 1.5 px up and back, 1400 ms each way.
        SequentialAnimation {
            id: bob
            running: face.bobbing && face.plane
            loops: Animation.Infinite
            ParallelAnimation {
                XAnimator { target: planeIcon; from: 0; to: 1; duration: 1400; easing.type: Easing.BezierSpline; easing.bezierCurve: face.bobCurve }
                YAnimator { target: planeIcon; from: 0.5; to: -1; duration: 1400; easing.type: Easing.BezierSpline; easing.bezierCurve: face.bobCurve }
            }
            ParallelAnimation {
                XAnimator { target: planeIcon; from: 1; to: 0; duration: 1400; easing.type: Easing.BezierSpline; easing.bezierCurve: face.bobCurve }
                YAnimator { target: planeIcon; from: -1; to: 0.5; duration: 1400; easing.type: Easing.BezierSpline; easing.bezierCurve: face.bobCurve }
            }
        }
    }

    Face {
        id: faceA
        text: root.words[status] ?? ""
        time: root.time
        exactTime: root.exactTime
        hoveredThroughCard: root.hoveredThroughCard && root.shown === faceA
        bobbing: root.moving && root.shown === faceA
    }
    Face {
        id: faceB
        text: root.words[status] ?? ""
        time: root.time
        exactTime: root.exactTime
        hoveredThroughCard: root.hoveredThroughCard && root.shown === faceB
        bobbing: root.moving && root.shown === faceB
    }
}
