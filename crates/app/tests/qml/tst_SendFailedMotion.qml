// env: HYPERBOX_DEMO_STATE=send-reject
// env: QSG_USE_SIMPLE_ANIMATION_DRIVER=1
import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. A reply that the server refuses (the demo refuses every send for
// an unknown recipient), with motion on: the card comes, then shows Not sent with the failed edge
// and the tinted note with Try again and Edit; the reader keeps its end while the note takes its
// place. Edit (the real button) fades the card out in 200 ms while the box opens again in the
// card it answers, with its text; then the card goes. A resize during that fade gives the
// composition back once: what the person typed in the box meanwhile stays.
Item {
    id: test
    readonly property bool busy: driver.busy
    // The host's time limit: these steps run longer than its default on a loaded machine.
    readonly property int timeout: 40000
    readonly property var compose: shell.compose
    readonly property var reply: compose.replyEditor
    readonly property var toast: compose.toast
    readonly property var sends: compose.sends
    readonly property var cards: compose.stage?.cards ?? null
    readonly property var stack: shell.messageStack
    readonly property var flick: shell.readerPane.flickable

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    TestEvent { id: events }
    function key(k, modifiers) { events.keyClick(k, modifiers ?? Qt.NoModifier, -1) }
    function click(item) { events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    Settings { id: composeFile; location: AppInfo.settingsFile; category: "compose" }
    Item {
        width: 1280
        height: 800
        AppShell { id: shell; anchors.fill: parent }
    }

    function newest() { return sends.records.filter(r => r.mode === "now").slice(-1)[0] ?? null }
    function cardOf(r) { return r ? stack.outgoingCard(r.outbox) : null }
    // The first visible control under `item` whose text or accessible name is `text`.
    function control(item, text) {
        for (const c of item.children) {
            if (!c.visible || c.opacity === 0) continue
            if ((c.text === text || c.Accessible.name === text) && c.clicked !== undefined) return c
            const found = control(c, text)
            if (found) return found
        }
        return null
    }
    // The refused card, its note faded in (at its start the note is there at opacity 0) and the page
    // at its end.
    function noted() {
        const card = cardOf(sent)
        return card?.status === "failed" && control(card, "Edit") !== null && Math.abs(flick.contentY - endOfPage()) < 1
    }
    function endOfPage() { return Math.max(flick.originY, flick.originY + flick.contentHeight - flick.height) }

    // The send's step just after the reader took a new size.
    property string stepAtDrag
    Connections {
        target: shell.readerPane
        enabled: test.stepAtDrag === "none"
        function onWidthChanged() { Qt.callLater(() => test.stepAtDrag = test.compose.stage.plays[String(test.sent.key)]?.step ?? "") }
    }
    property var log: []
    property var at: ({})
    Connections {
        target: test.cards
        function onLanded(key, step) {
            test.log = test.log.concat([step + "@" + key])
            test.at = Object.assign({}, test.at, { [step + "@" + key]: Date.now() })
        }
    }
    property real lastFrame: 0
    property real longest: 0
    Connections {
        target: test.Window.window
        function onFrameSwapped() {
            const now = Date.now()
            if (test.lastFrame > 0) test.longest = Math.max(test.longest, now - test.lastFrame)
            test.lastFrame = now
        }
    }

    property var sent: null
    property Item card: null
    property real editAt: 0
    property real editKey: -1
    property string typed

    StepDriver {
        id: driver
        timeout: 8000
        steps: [
            { what: "motion on; the demo thread opens", until: () => shell.thread?.subject === "Flight change for Friday" && compose.message >= 0,
              then: () => {
                  composeFile.setValue("undoSend", 5)
                  test.key(Qt.Key_R)
              } },
            { what: "a reply", until: () => compose.replying && reply.editor.activeFocus, then: () => {
                  reply.editor.insert(0, "Thursday works for me.")
                  test.key(Qt.Key_Return, Qt.ControlModifier)
              } },
            { what: "its pill; Send now", until: () => test.newest()?.shown === "pending" && toast.opened, then: () => {
                  test.sent = test.newest()
                  Composer.retry(test.sent.outbox)
              } },
            { what: "the server refuses it: the card says Not sent, with its note, and the reader keeps its end", timeout: 8000,
              until: () => test.noted() && !test.cards.busy && test.log.includes("restate@" + test.sent.key),
              then: () => {
                  test.card = test.cardOf(test.sent)
                  test.check(test.card.edge === "failed", "the failed edge, got " + test.card.edge)
                  test.check(test.card.banner !== null, "the note shows")
                  test.check(test.card.opacity === 1 && JSON.stringify(test.card.pinned) === "{}", "the card shows its record")
                  test.check(test.control(test.card, "Try again") !== null, "the note offers Try again")
                  const edit = test.control(test.card, "Edit")
                  test.check(edit !== null, "the note offers Edit")
                  test.editAt = Date.now()
                  test.click(edit)
              } },
            { what: "Edit fades the card out in 200 ms while the box opens", until: () => test.log.includes("failedEdit@" + test.sent.key), timeout: 3000,
              then: () => {
                  const took = test.at["failedEdit@" + test.sent.key] - test.editAt
                  test.check(took >= 160 && took <= 260 + 3 * test.longest, "the fade lasts 200 ms: " + took + " ms")
                  // The stage lets the send go a turn after the landing, and its card with it.
                  test.check(test.card === null || test.card.opacity === 0, "the card stays faded until it goes")
              } },
            { what: "the box is back with its text, and the card goes",
              until: () => compose.replying && reply.editor.getText(0, reply.editor.length) === "Thursday works for me." && test.cardOf(test.sent) === null,
              then: () => {
                  test.check(!test.cards.busy, "no step runs")
                  reply.editor.forceActiveFocus()
                  test.key(Qt.Key_Return, Qt.ControlModifier)
              } },
            // A drag of the divider between the list and the reader during Edit's fade ends it: the
            // box keeps what the person typed in it meanwhile.
            { what: "sent again; Send now", until: () => test.newest()?.key !== test.sent.key && test.newest()?.shown === "pending" && toast.opened,
              then: () => {
                  test.sent = test.newest()
                  Composer.retry(test.sent.outbox)
              } },
            { what: "refused again", timeout: 8000,
              until: () => test.noted() && !test.cards.busy && test.log.includes("restate@" + test.sent.key),
              then: () => {
                  // A slow fade (800 ms), so a loaded machine's steps catch it.
                  test.click(test.control(test.cardOf(test.sent), "Edit"))
              } },
            { what: "the fade runs, the box is back", layout: false,
              until: () => compose.stage.plays[String(test.sent.key)]?.step === "failedEdit" && compose.replying, then: () => {
                  test.editKey = compose.replyState.key
                  reply.editor.insert(reply.editor.length, " Also 10.")
                  test.typed = reply.editor.getText(0, reply.editor.length)
                  test.stepAtDrag = "none"
                  shell.listPane.paneWidth = shell.listPane.width + 40
              } },
            { what: "the box keeps its text", until: () => compose.stage.idle && test.cardOf(test.sent) === null && compose.replying, then: () => {
                  test.check(test.stepAtDrag === "", "the drag ends the fade in the same turn, got " + test.stepAtDrag)
                  test.check(test.typed.endsWith("Also 10.") && reply.editor.getText(0, reply.editor.length) === test.typed,
                             "what was typed stays, got " + reply.editor.getText(0, reply.editor.length))
                  test.check(compose.replyState.key === test.editKey, "the composition came back once")
              } },
        ]
    }
}
