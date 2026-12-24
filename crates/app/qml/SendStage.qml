import QtQuick
import QtQuick.Templates as T
import Hyperbox.Ui

// The motion director of the sends (docs/adr/0028). For each send it plays one step at a time,
// from what the window shows of it (`shown`) to what its engine phase asks for
// (`tracker.target`). It decides no state and never calls the engine: a step that cannot play, or
// that finish() ends, leaves its end state, and the next sync() goes on from there.
// Its own steps: the fold of the reply box or the sheet into the pill (into "Sending" with Undo
// send off), the countdown, the Undo press and the unfold back into the composer. It picks the
// path of each send (its card in the reader, or its pill) and calls `cards` and `pills` for their
// steps, in the order the reader and the list need: the page holds its place before each change
// of its height, and the tracker hears what showed only after the signal that brought the change.
// It lies over the window's overlay, above the toasts, and takes no input. A step reads its
// geometry and takes its snapshot in one frame, and moves (its "go") once the snapshot holds that
// frame: no frame shows a composer gone before its snapshot, and none shows it twice.
Item {
    id: stage

    // ComposeFlow and its SendTracker; the ReaderPane and its MessageStack; the ListPane and its
    // ThreadListModel; the ThreadReader; the app's SendToast.
    property Item flow: null
    property Item tracker: null
    property Item pane: null
    property Item stack: null
    property Item list: null
    property QtObject inbox: null
    property QtObject reader: null
    property T.Popup toast: null
    // The thread on screen, and whether the reader shows (the compact reader page).
    property real thread: -1
    property bool readerShows: false
    // The parts that play the outgoing card's steps and the pill's own. Each lies over its window's
    // overlay by itself; a compose window's pill has its own part (ComposeWindow.pills).
    property Item cards: SendCardMotion { pane: stage.pane }
    property Item pills: SendPillMotion { flow: stage.flow }
    // No step plays here or in a part, and none waits to start: a capture waits for it.
    readonly property bool idle: running === 0 && !due && !wake.running && !cards.busy && !pills.busy

    // What the stage did of each send, by key: { step, shown, ackAt, undoAt, ... }.
    // Its `shown` runs ahead of the record's until the tracker takes it.
    property var plays: ({})
    // The steps that play now, here and in the parts.
    property int running: 0
    // The steps that keep the reader's updates waiting: a fold, an unfold, a card's holds.
    property int readerHolds: 0
    // The list keeps its updates while its rows slide.
    property bool inboxHeld: false
    // The fold or the unfold that the shell carries now: { key, go, land, ... }.
    property var carried: null
    // A card's page waits this long at most; then the card comes with a fade.
    readonly property int pageWait: 400

    parent: T.Overlay.overlay
    anchors.fill: parent
    z: 1
    enabled: false
    // It shows only while it carries a fold or an unfold: a visible child of the overlay under the
    // pointer keeps the swipes and Ctrl+wheel from the items under it, as an open popup does.
    visible: carried !== null

    // S0: Send was pressed for `record` (ComposeFlow.send, once its record began). Send plays its
    // press for a click and its composer for the keys; `pulse` plays it for a send that came
    // another way (the checks before a send). The fold starts as soon as the engine has the send.
    function press(record, pulse) {
        if (pulse) composer(record)?.sendButton.pulse()
    }

    // Starts the next step of each send that has none.
    function sync() {
        due = false
        // Each sync asks again for the waits it still has: a wait whose fact came keeps no wake.
        wake.stop()
        if (!tracker) return
        const live = new Set()
        for (const r of tracker.records) {
            live.add(String(r.key))
            if (r.mode === "now") advance(r)
        }
        for (const key of Object.keys(plays))
            if (!live.has(key) && !plays[key].step) delete plays[key]
    }

    // A sync in the next turn: until it has run, a step may be about to start (`idle`).
    property bool due: false
    function soon() {
        due = true
        Qt.callLater(sync)
    }

    // Every motion to its end state now, its holds released. The next sync() shows each send's
    // phase with no motion.
    function finish() {
        for (const key of Object.keys(plays)) {
            const p = plays[key]
            p.jump = true
            const step = p.step
            if (step) ending(p)
            // A pill's entrance cut short has shown the send as it would have landed: the send's
            // composer let it go, and it does not come in again.
            if (step === "enter") entered(p.key)
        }
        cards.finish()
        pills.finish()
        pane?.stopGlide()
        while (readerHolds > 0) holdReader(false)
        letInbox()
        // The end states show with no motion: the stage is idle from here.
        Qt.callLater(sync)
    }

    // ---- What each send needs next ----

    function play(key) {
        const id = String(key)
        if (!plays[id])
            plays[id] = { key, step: "", shown: "", ackAt: 0, undoAt: 0, reversed: false, jump: false,
                          card: null, atEnd: false, launchAt: 0, showing: "", waitsRestore: false, host: null, restored: false }
        return plays[id]
    }
    // What the window shows of `r`: what the stage set last, until the tracker has it.
    function shownOf(r) { return plays[String(r.key)]?.shown || r.shown }
    function advance(r) {
        const p = play(r.key)
        if (p.step) return
        const target = tracker.target(r)
        const shown = shownOf(r)
        if (p.jump) {
            p.jump = false
            if (jump(r, p, target, shown)) return
        }
        if (shown === "submitting") submitted(r, p, target)
        else if (shown === "pending" || shown === "unfolding") counting(r, p, target)
        else if (shown !== "removed") afterLaunch(r, p, target, shown)
    }

    // The ack came for a send its composer still holds: it folds, or a window shows its pill.
    function submitted(r, p, target) {
        if (r.outbox < 0 || r.undoing || !["pending", "sending", "queued", "failed", "delivered"].includes(target)) return
        if (r.origin === "window") return windowPill(r, p, target)
        // A reply learns its place in the thread from the engine's next Outbox read, a moment after
        // the ack: wait for that fact (not for any motion), at most pageWait.
        if (!p.ackAt) p.ackAt = Date.now()
        if (r.origin !== "window" && tracker.isReply(r.kind) && r.reply < 0 && (r.preview?.thread ?? -1) < 0
                && Date.now() < p.ackAt + pageWait)
            return wakeAt(p.ackAt + pageWait)
        if (target !== "pending" && cardPath(r)) return directRise(r, p)
        fold(r, p, target !== "pending")
    }

    // The pill counts down.
    function counting(r, p, target) {
        // Taking it back came too late: the press turns back, and the send goes on.
        if (p.undoAt && !p.reversed && !r.undoing && target !== "unfolding" && target !== "removed") reverse(r, p)
        if (target === "pending") {
            if (r.undoing && r.undoing !== "delete" && !p.undoAt) undoPress(r, p)
            return
        }
        // A window has its form back from the flow, in the window. Undo's press plays while the
        // composer has the composition back at once.
        if (target === "unfolding" && r.origin !== "window") {
            if (!p.undoAt) undoPress(r, p)
            if (shownOf(r) !== "unfolding") mark(r.key, "unfolding")
            return unfold(r, p)
        }
        if (target === "removed") return pillStep(r, p, "leave", target)
        launch(r, p, target)
    }

    // After the launch: the card or the pill shows each new phase.
    function afterLaunch(r, p, target, shown) {
        if (target === shown || target === "gone") return
        // Edit on a failed send that its pill shows (a window has its form back from the flow).
        if (target === "unfolding" && r.presented !== "card") return r.origin === "window" ? undefined : unfold(r, p)
        const card = r.presented === "card" ? cardOf(r) : null
        // Edit on a failed card: the composition is back in its box, which opens in the card it
        // answers (the flow's own motion) while the card fades out. With no card on screen (Edit
        // in the Outbox) it is back at once. A fade that finish() cut short has given it back
        // already: a second restore would take the box from the person.
        if (target === "unfolding") {
            if (p.restored) return restoreNow(r, p, p.host)
            p.restored = true
            p.host = flow.restoreSend(r)
            if (!card) return restoreNow(r, p, p.host)
            return partStep(p, "failedEdit", target, () => cards.failedEdit(r, card))
        }
        if (card) {
            // The card says Sent from the step's start (SendTracker.statusOf).
            if (target === "delivered") {
                mark(r.key, "delivering")
                return partStep(p, "sentCard", target, () => cards.sentCard(r, card))
            }
            if (target === "removed") {
                pane.stay()
                return partStep(p, "removeCard", target, () => cards.removeCard(r, card))
            }
            const banner = (target === "failed") !== (shown === "failed")
            if (banner) pane.stay()
            // A failure or a queue that the person may not see in the card (scrolled away, or
            // another window in front) shows in the pill too.
            if (news(target) && (!onScreen(card) || !Window.window?.active)) newsPill(r, target)
            return partStep(p, "restate", target, () => cards.restate(r, card, banner && p.atEnd))
        }
        // A failure or a queue that no card shows waits until the app can show it.
        if ((target === "failed" || target === "queued") && r.slot === flow && !flow.canShowFailures) return
        pillStep(r, p, pillStepFor(target), target)
    }

    // ---- The path: the card in the reader, or the pill ----

    // A same-account reply in the thread on screen, in a reader that shows: it has its own card.
    // Its row or its preview names the message it answers (SendTracker.hasCard).
    function cardPath(r) {
        return r.origin !== "window" && tracker.isReply(r.kind) && (r.reply >= 0 || (r.preview?.thread ?? -1) >= 0)
            && !r.options.archive && r.thread === thread && readerShows && !!Window.window?.visible
    }
    // `r`'s outgoing card while it lives. A card goes with its thread, and the wrapper of a destroyed
    // item is no null: it reads every property as undefined.
    function cardOf(r) {
        const kept = plays[String(r.key)]?.card ?? null
        return (kept && kept.card !== undefined ? kept : null) ?? stack?.outgoingCard?.(r.outbox) ?? null
    }
    // The slot's toast shows `r`'s pill.
    function pillShows(r) {
        const slot = r.slot
        return !!slot?.toast && slot.toast.visible && slot.toastOutbox === r.outbox
    }
    // The pill motions of `r`'s slot: the app's, or its compose window's, whose steps the stage
    // hears too.
    function partsOf(r) {
        const parts = r.slot === flow ? pills : r.slot?.pills ?? null
        if (parts && parts !== pills && !heard.includes(parts)) {
            parts.landed.connect(partLanded)
            heard = heard.concat([parts])
        }
        return parts
    }
    property var heard: []
    // Motion can show now; else a step shows its end state at once.
    function motion() { return !!Window.window?.visible && !modalShows() }
    function pillStepFor(target) {
        return { sending: "retext", queued: "queuedPill", failed: "failPill", delivered: "sentPill", removed: "leave" }[target] ?? ""
    }

    // S5, then S6 or S16 for a card, or the pill's step.
    function launch(r, p, target) {
        if (r.slot !== flow) return pillStep(r, p, pillStepFor(target), target)
        if (!p.launchAt) {
            p.launchAt = Date.now()
            if (pillShows(r) && motion() && !p.reversed) return partStep(p, "launch", "", () => cards.launch(r, toast))
        }
        if (!cardPath(r)) return launchPill(r, p, target)
        const card = cardOf(r)
        if ((!card || !card.pageReady) && Date.now() < p.launchAt + pageWait) return wakeAt(p.launchAt + pageWait)
        if (!card) return launchPill(r, p, target)
        present(r, "card")
        const next = tracker.pillFor(flow)
        const owns = !next || next.key === r.key
        if (owns && pillShows(r) && card.pageReady && !p.reversed && motion() && (p.atEnd || inView(card))) {
            launched(r)
            pane.stay()
            return partStep(p, "rise", target, () => cards.rise(r, card, toast, p.atEnd))
        }
        // The pill leaves, or shows the next send that wants the slot as that send is now; the card
        // comes with a fade.
        if (pillShows(r)) {
            if (next && next.key !== r.key) pills.jump(next, toast, tracker.target(next))
            else pills.leave(r, toast, false)
        }
        arrive(r, p, card, target)
    }
    // The pill carries the launch: a card that waited to rise shows its send at once, and a
    // failure or a queue waits until the app can show it.
    function launchPill(r, p, target) {
        if (p.card) cards.reveal(p.card)
        if (news(target) && !flow.canShowFailures) return
        pillStep(r, p, pillStepFor(target), target)
    }
    function arrive(r, p, card, target) {
        launched(r)
        pane.stay()
        partStep(p, "arrive", target, () => cards.arrive(r, card))
    }
    // S1b: with Undo send off, the box goes straight into its card.
    function directRise(r, p) {
        if (!p.launchAt) p.launchAt = Date.now()
        const card = cardOf(r)
        if ((!card || !card.pageReady) && Date.now() < p.launchAt + pageWait) return wakeAt(p.launchAt + pageWait)
        present(r, "card")
        const target = tracker.target(r)
        if (!card || !card.pageReady || !motion()) {
            // No page in time: the box goes with its card's fold, and the card comes with a fade.
            // No card at all: the send shows in the pill, as a send with no card path.
            leaveAnswered(r)
            if (card) return arrive(r, p, card, target)
            flow.showPill(r, true)
            launched(r)
            return launchPill(r, p, target)
        }
        launched(r)
        pane.stay()
        partStep(p, "directRise", target, () => cards.directRise(r, card, flow.replyEditor, p.atEnd, () => leaveAnswered(r)))
    }
    // A step of the pill in the send's slot, while the pill shows the send, or when a failure or a
    // queue comes after it closed: that news always reaches the person. With no motion, or while
    // another toast holds the slot, the pill takes its end state with none (pillEnd).
    function pillStep(r, p, name, target) {
        present(r, "pill")
        if (handsOver(r, target)) return
        const slot = r.slot
        const parts = partsOf(r)
        const shows = slot.toast.visible && slot.toastOutbox === r.outbox
        if (!name || !parts || !(shows || (news(target) && !slot.toast.visible)) || !motionIn(slot)) {
            if (pillEnd(r, target)) mark(r.key, target)
            return
        }
        const slotToast = slot.toast
        if (name === "retext") launched(r)
        if (name === "retext") partStep(p, name, target, () => parts.retext(r, slotToast, target))
        else if (name === "leave") partStep(p, name, target, () => parts.leave(r, slotToast, true))
        else partStep(p, name, target, () => parts[name](r, slotToast))
    }
    // What the person must see of a send even when its pill has closed.
    function news(target) { return target === "failed" || target === "queued" }
    // A card's failure or queue in the app's pill too, at once; the send stays with its card. Not
    // over another toast: the card says it.
    function newsPill(r, target) {
        if (!flow.canShowFailures || (toast.visible && flow.toastOutbox !== r.outbox)) return
        pills.jump(r, toast, target)
    }
    // A compose window that closed during its send hands a failure or a queue to the app's slot,
    // which shows it once it can. True when it did.
    function handsOver(r, target) {
        if (r.slot === flow || r.slot.visible || !news(target)) return false
        later(() => { if (tracker.recordFor(r.key)) tracker.moveSlot(r.key, flow) })
        return true
    }
    // Motion can show in `slot`'s window: the app's (no modal popup over it), or a compose
    // window's.
    function motionIn(slot) { return slot === flow ? motion() : !!slot.visible }
    // `r`'s pill as `target` leaves it, at once, in a window that shows: the pill that shows the
    // send, or news that comes after it closed. While another toast holds the slot, news shows
    // when that toast closes (ComposeFlow.toastClosedIn). False while the main window hides:
    // nothing showed, and the send's phase shows when the window shows again (finish()). A
    // compose window that closed shows nothing again.
    function pillEnd(r, target) {
        const slot = r.slot
        if (slot === flow && !Window.window?.visible) return false
        if (slot !== flow && !slot.visible) return true
        const toast = slot.toast
        if (toast.visible && slot.toastOutbox !== r.outbox) {
            if (news(target)) slot.pillCovered = true
        } else if (toast.visible || news(target)) {
            partsOf(r)?.jump(r, toast, target)
        }
        return true
    }
    function partStep(p, name, target, start) {
        p.showing = target
        begin(p, name)
        start()
    }
    // A part's step ended (a part names the send by its key as text).
    function partLanded(key, name) {
        const p = plays[String(key)]
        if (!p || p.step !== name) return
        end(p)
        const r = tracker.records.find(x => String(x.key) === String(key)) ?? null
        if (r && name !== "launch") {
            if (name === "enter") entered(r.key)
            else if (name === "failedEdit") restoreNow(r, p, p.host)
            else if (name === "leave" || name === "removeCard") mark(r.key, "removed")
            // An entrance shows the card on its way: a message that left or failed before it
            // landed still has its Sent moment, or its note's glide, to come (the card keeps its
            // entrance's look until then).
            else if (["rise", "directRise", "arrive"].includes(name) && ["delivered", "failed"].includes(p.showing)) mark(r.key, "launched")
            else mark(r.key, p.showing)
        }
        soon()
    }
    // The pill came in: it counts down, or its send is already on its way.
    function entered(key) {
        const r = tracker.recordFor(key)
        if (r) mark(r.key, tracker.target(r) === "pending" ? "pending" : "launched")
    }
    // A card's insert (rule 2), in the same GUI step: at the launch the page holds its place,
    // keeps whether it was at its end, and a card that its send rises into waits under its veil
    // for the step that shows it. A card that no step brings (a compose window's reply, a
    // launch that its pill carries) comes with a plain fade. On a later visit the card shows its
    // send's phase; a pill that still carries the send leaves for it.
    function cardAdded(outbox, card) {
        const r = tracker?.recordOf(outbox) ?? null
        if (!r) return
        const p = play(r.key)
        p.card = card
        const shown = shownOf(r)
        const launching = shown === "submitting" || shown === "pending"
        // The card's own steps show it from here: an end state that a finish() left for the next
        // sync would skip them, and the veil or the entrance's look would stay.
        if (launching && cardPath(r)) {
            p.jump = false
            pane.stay()
            p.atEnd = pane.flickable.atYEnd
            cards.adopt(r, card)
            return
        }
        if (launching) return cards.appear(card)
        // A compose window's pill keeps its send.
        if (r.origin === "window" || r.presented !== "pill" || p.step) return
        if (!pillShows(r)) {
            // No pill carries it now: the card shows it at its phase, and its next steps play
            // there (its Sent moment, its note).
            present(r, "card")
        } else if (motion()) {
            p.jump = false
            pills.leave(r, toast, false)
            present(r, "card")
            arrive(r, p, card, tracker.target(r))
        }
    }
    // The end state of what `r` shows, with no motion: true when nothing more is to do now.
    function jump(r, p, target, shown) {
        if (shown === "submitting" || target === shown || ["pending", "unfolding"].includes(target)) return false
        if (cardPath(r) && cardOf(r)) {
            present(r, "card")
            // The pill that still showed its countdown (the window hid during it) gives way.
            if (pillShows(r)) pills.jump(r, toast, "gone")
        } else {
            present(r, "pill")
            if (handsOver(r, target)) return true
            if (!pillEnd(r, target)) return true
        }
        mark(r.key, target)
        return true
    }

    // ---- The stage's own steps ----

    // S1 (S1a with `sending`): the box or the sheet folds into the pill. The shell takes the
    // box's place with a still of it; then, in one step, the composer lets the composition go, the
    // answered card closes up behind it (the reader keeps its end with a glide) and the pill opens
    // under the shell; once the pill has been drawn, the shell carries the still to it, opaque all
    // the way. With no box on screen (the person went to another thread before the ack), the pill
    // comes with its own entrance.
    function fold(r, p, sending) {
        const from = composerRect(r)
        const moves = from !== null && motion()
        // Another fold or unfold has the shell, or the toast is on its way out: this one waits.
        if (moves && (carried !== null || flow.toastClosing)) return wakeAt(Date.now() + 50)
        if (!moves) {
            flow.leave(r)
            if (!from) {
                // No fold to cut short: Send and archive takes the thread away now.
                archive(r)
                return partStep(p, "enter", "", () => pills.enter(r, toast))
            }
            pills.jump(r, toast, sending ? "sending" : "pending")
            return folded(r.key, sending)
        }
        begin(p, sending ? "foldToSending" : "fold")
        carried = { key: r.key, origin: r.origin, sending, card: from.card, waits: false, went: false, held: false,
                    go: foldGo, land: foldLand }
        if (Theme.motionScale === 0) show(stillA, from.rect)
        else carry(from.rect, stillA, from.rect, "scaleWidth", Qt.point(0, 0.25), layerB, "center", Qt.point(0.18, 0.45))
        take(stillA, from.item, from.source, from.rect, true)
    }
    // The still holds the box: the composer lets the composition go, and the pill opens.
    function foldGo() {
        const c = carried
        const r = tracker.recordFor(c.key)
        // Taken back before it left its composer: it never folds.
        if (!r || r.undoing) return cancelFold()
        const reduced = Theme.motionScale === 0
        c.went = true
        if (c.origin === "reply") pane.stay()
        flow.leave(r)
        if (c.origin === "reply") {
            c.card?.foldReply(below(c.card))
            if (!reduced) pane.glideNextClamp(Theme.spring.smooth.curve, Theme.spring.smooth.duration * Theme.motionScale)
            c.held = true
            holdReader(true)
        } else {
            dim(1, 0, reduced)
        }
        flow.showPill(r, true)
        // An error that shows keeps the slot: the pill comes after it, and the fold ends here.
        if (!pillShows(r)) return c.land()
        if (reduced) {
            toast.contentItem.opacity = 0
            fade(fadeOut, stillA, 1, 0)
            fade(fadeIn, toast.contentItem, 0, 1)
            return
        }
        // The pill shows only through the shell until it lands.
        toast.surfaceShown = false
        cover(layerB, toast.contentLayer, null)
        c.go = foldMove
        c.waits = true
        grabbing = layerB
        layerB.scheduleUpdate()
        grabWait.restart()
    }
    // The pill is drawn where it is: the shell goes there.
    function foldMove() {
        const to = rectOf(toast.contentItem)
        shell.to = to
        shell.incomingSize = Qt.size(to.width, to.height)
        shell.start()
    }
    function foldLand() {
        const c = carried
        carried = null
        shell.visible = false
        hide(stillA)
        toast.surfaceShown = true
        toast.contentItem.opacity = 1
        uncover(layerB)
        scrim.visible = false
        if (c.held) holdReader(false)
        const p = plays[String(c.key)]
        if (p) end(p)
        folded(c.key, c.sending)
        soon()
    }
    function cancelFold() {
        const c = carried
        carried = null
        shell.visible = false
        hide(stillA)
        const p = plays[String(c.key)]
        if (p) end(p)
        soon()
    }
    // The pill shows the send: Send and archive takes its thread away now (the fold is over), and
    // the pill counts down, or the send is on its way.
    function folded(key, sending) {
        const r = tracker.recordFor(key)
        if (!r) return
        archive(r)
        if (sending) {
            present(r, "pill")
            launched(r)
        } else {
            mark(key, "pending")
        }
        countdown()
    }
    // A send taken back during its fold keeps its thread.
    function archive(r) {
        if (!r.options.archive || r.archived || r.undoing || tracker.target(r) === "unfolding") return
        later(() => { if (tracker.recordFor(r.key)) tracker.markArchived(r.key) })
        flow.archiveRequested(r.thread)
    }
    // S15's start: a window does not fold; its pill comes at the ack. A window that closed before
    // the ack shows nothing: the flow moved its send to the main window's pill when that window
    // showed (ComposeFlow.closeWindow), else the send goes on with none.
    function windowPill(r, p, target) {
        flow.leave(r)
        present(r, "pill")
        archive(r)
        if (r.slot !== flow && !r.slot.visible) return mark(r.key, target === "pending" ? "pending" : "launched")
        const parts = partsOf(r)
        if (motion()) return partStep(p, "enter", "", () => parts.enter(r, r.slot.toast))
        parts.jump(r, r.slot.toast, target === "pending" ? "pending" : "sending")
        mark(r.key, target === "pending" ? "pending" : "launched")
        countdown()
    }

    // S3: Undo, pressed while the pill counts down: it gives and comes back, the time comes back,
    // the plane turns round and the seconds go (SendToast.pressUndo). The composer has the
    // composition back after it (S4).
    function undoPress(r, p) {
        p.undoAt = Date.now()
        if (pillShows(r) && motion()) r.slot.toast.pressUndo()
    }
    // Undo came too late: the press turns back (the track fades, the plane points forward again)
    // and the send goes on, its card with a fade.
    function reverse(r, p) {
        p.reversed = true
        if (!pillShows(r) || !motion()) return
        r.slot.toast.track.fadeOut()
        r.slot.toast.glyph.flipBack(false)
    }

    // S4: the pill opens back into the box or the sheet, with the text as sent. A still of the
    // pill takes its place; then, in one step, the pill closes and the composer has the
    // composition again under a layer, the answered card's surface grows and the page shows the
    // whole box with a glide; once the composer has been drawn there, the shell carries the pill to
    // it. The focus and the caret come in the frame it lands.
    function unfold(r, p) {
        const moves = pillShows(r) && motion()
        if (moves && carried !== null) return wakeAt(Date.now() + 50)
        if (!moves) return restoreNow(r, p, flow.restoreSend(r))
        begin(p, "unfold")
        carried = { key: r.key, origin: "", host: null, waits: false, went: false, held: false, undim: false,
                    go: unfoldGo, land: unfoldLand }
        const from = onPixels(rectOf(toast.contentItem))
        if (Theme.motionScale === 0) show(stillB, from)
        else carry(from, stillB, from, "center", Qt.point(0, 0.2), layerA, "scaleWidth", Qt.point(0.35, 0.8))
        const inPill = stage.mapToItem(toast.contentLayer, from.x, from.y)
        take(stillB, toast.contentLayer, Qt.rect(inPill.x, inPill.y, from.width, from.height), from, false)
    }
    // The pill's still holds it: the composer takes the composition back in this step.
    function unfoldGo() {
        const c = carried
        const r = tracker.recordFor(c.key)
        c.went = true
        const reduced = Theme.motionScale === 0
        const answered = r && r.origin === "reply" && r.thread === thread ? stack?.cardOf(r.state.message) ?? null : null
        const before = answered?.height ?? 0
        if (answered) pane.stay()
        // A sheet that opens for it dims under the stage's scrim and takes its own as it lands.
        const undim = !flow.sheet.visible
        if (undim) flow.sheet.dim = false
        const host = r ? flow.restoreSend(r) : null
        if (undim && host !== flow.sheet) flow.sheet.dim = undefined
        toast.quietClose()
        // Send and archive: the reply waits for its thread, which comes back with the page.
        if (!host) {
            carried = null
            shell.visible = false
            hide(stillB)
            const p = plays[String(c.key)]
            if (p) {
                end(p)
                if (r) restoreNow(r, p, null)
            }
            return soon()
        }
        c.host = host
        c.origin = host === flow.sheet ? "sheet" : "reply"
        c.undim = c.origin === "sheet" && undim
        if (c.origin === "reply" && answered && answered === hostCard()) {
            answered.unfoldReply(before, below(answered))
            // The page shows the whole box: it is there now, and glides there with the shell.
            const target = stack.replyRevealTarget()
            if (target >= 0) {
                const f = pane.flickable
                const s = target - f.contentY
                f.contentY = target
                if (!reduced) pane.glide(s, Theme.spring.shell.curve, Theme.spring.shell.duration * Theme.motionScale)
            }
        }
        if (c.origin === "reply") {
            c.held = true
            holdReader(true)
        }
        if (c.undim) dim(0, 1, reduced)
        cover(layerA, c.origin === "sheet" ? flow.sheet.contentItem : flow.replyEditor, null)
        c.go = unfoldMove
        c.waits = true
        grabbing = layerA
        layerA.scheduleUpdate()
        grabWait.restart()
    }
    // The composer is drawn where it is now: the shell goes there.
    function unfoldMove() {
        const c = carried
        const item = c.origin === "sheet" ? flow.sheet.contentItem : flow.replyEditor
        const whole = rectOf(item)
        // The shell lands on the part of the box that the reader shows.
        const to = c.origin === "sheet" ? whole : clip(whole, viewport())
        cover(layerA, item, Qt.rect(to.x - whole.x, to.y - whole.y, to.width, to.height))
        if (Theme.motionScale === 0) {
            show(layerA, to)
            fade(fadeOut, stillB, 1, 0)
            fade(fadeIn, layerA, 0, 1)
            return
        }
        shell.to = to
        shell.incomingSize = Qt.size(to.width, to.height)
        shell.start()
    }
    function unfoldLand() {
        const c = carried
        carried = null
        shell.visible = false
        hide(stillB)
        hide(layerA)
        uncover(layerA)
        if (c.held) holdReader(false)
        // The sheet's own dim takes the scrim's place in this frame, at its full strength: its
        // fade in would show the window undimmed for a moment.
        if (c.undim) {
            flow.sheet.quiet = true
            flow.sheet.dim = undefined
            flow.sheet.quiet = false
        }
        scrim.visible = false
        const p = plays[String(c.key)]
        if (p) end(p)
        focusBack(c.host)
        mark(c.key, "removed")
        later(() => tracker.release(c.key))
        soon()
    }
    // The composition is back in `host` with no motion: no pill to open from, or Send and
    // archive's reply (no host yet), which comes back with its thread; the record goes once the
    // composer holds it.
    function restoreNow(r, p, host) {
        if (pillShows(r)) r.slot.toast.quietClose()
        mark(r.key, "removed")
        if (!host) {
            p.waitsRestore = true
            return
        }
        focusBack(host)
        later(() => tracker.release(r.key))
    }
    // The composer that holds `r`'s composition now: a restore gives it a new key, not a new draft.
    function holder(r) {
        if (flow.replyState?.draftId === r.draftId) return flow.replyEditor
        if (flow.sheetState?.draftId === r.draftId) return flow.sheet
        return null
    }
    function focusBack(host) {
        if (host === flow.sheet) {
            const body = flow.sheet.bodyEditor
            body.forceActiveFocus()
            body.cursorPosition = body.length
        } else {
            flow.focusReply(flow.replyEditor.editor.length)
        }
    }
    // The answered card that holds the reply box.
    function hostCard() {
        for (let item = flow.replyEditor.parent; item; item = item.parent)
            if (item.foldReply !== undefined) return item
        return null
    }
    // Content follows the card down the page: its height moves, and that content with it.
    function below(card) {
        const bottom = card.mapToItem(stack, 0, card.height).y
        return bottom < stack.height - 1
    }
    // S1b's go: the reply box leaves the answered card with the card's own fold. The card it left,
    // or null.
    function leaveAnswered(r) {
        const card = hostCard()
        pane.stay()
        flow.leave(r)
        if (!card) return null
        card.foldReply(below(card))
        if (Theme.motionScale > 0) pane.glideNextClamp(Theme.spring.smooth.curve, Theme.spring.smooth.duration * Theme.motionScale)
        return card
    }

    // S2: the pill of each slot counts down from its send's deadline, once a second of its time,
    // and holds while the quit question holds the sends (a hover holds it in the toast itself).
    // The pill shows the window full while more than the window is left: the fold is part of the
    // engine's window.
    function countdown() {
        if (!tracker || !flow) return
        let next = Infinity
        for (const slot of [flow].concat(flow.windowPool ?? [])) {
            const pill = slot.toast
            if (!pill?.visible || !pill.sendRecord) continue
            const r = tracker.recordOf(slot.toastOutbox)
            // Only a countdown waits for the quit question: a send that left it holds nothing.
            if (!r || r.undoMs <= 0 || r.undoing || tracker.target(r) !== "pending") {
                pill.held = false
                continue
            }
            const left = tracker.leftMs(r)
            pill.countdownWindow = r.undoMs - flow.foldMs(r.origin)
            pill.countdownLeft = left
            pill.held = tracker.quitHold
            if (left > 0 && r.heldMs < 0) next = Math.min(next, left % 1000 || 1000)
        }
        if (next === Infinity) return countdownTick.stop()
        countdownTick.interval = next + 1
        countdownTick.restart()
    }
    Timer { id: countdownTick; onTriggered: stage.countdown() }

    // ---- Bookkeeping ----

    function begin(p, name) {
        p.step = name
        running++
    }
    function end(p) {
        if (!p.step) return
        p.step = ""
        running--
    }
    // A step's end state, now (finish).
    function ending(p) {
        if (carried && String(carried.key) === String(p.key)) return endCarried()
        end(p)
    }
    // The tracker hears what showed in the next turn, never inside the signal that brought it.
    function later(fn) { Qt.callLater(fn) }
    function mark(key, shown) {
        const p = play(key)
        p.shown = shown
        later(() => {
            if (tracker.recordFor(key)) tracker.markShown(key, shown)
            if (plays[String(key)]?.shown === shown) plays[String(key)].shown = ""
        })
    }
    function present(r, how) {
        if (r.presented !== how) later(() => { if (tracker.recordFor(r.key)) tracker.markPresented(r.key, how) })
    }
    // The send leaves its countdown: the list moves its row with motion (rule 5), then the record
    // says so, which moves the row.
    function launched(r) {
        if (tracker.isReply(r.kind) && r.thread >= 0 && list && inbox) {
            list.rowMotion = true
            inboxHeld = true
            inbox.hold = true
            inboxHold.restart()
        }
        mark(r.key, "launched")
    }
    function letInbox() {
        inboxHold.stop()
        if (!inboxHeld) return
        inboxHeld = false
        inbox.hold = false
    }
    Timer { id: inboxHold; interval: 700; onTriggered: stage.letInbox() }
    function holdReader(on) {
        readerHolds = Math.max(0, readerHolds + (on ? 1 : -1))
        if (reader) reader.hold = readerHolds > 0
    }

    // The soonest time a waiting step can start.
    property real wakeDue: 0
    function wakeAt(at) {
        if (wake.running && wakeDue <= at) return
        wakeDue = at
        wake.interval = Math.max(1, at - Date.now())
        wake.restart()
    }
    Timer { id: wake; onTriggered: stage.sync() }

    // ---- Geometry ----

    function rectOf(item) {
        const at = item.mapToItem(stage, 0, 0)
        return Qt.rect(at.x, at.y, item.width, item.height)
    }
    function clip(rect, by) {
        const x = Math.max(rect.x, by.x), y = Math.max(rect.y, by.y)
        const right = Math.min(rect.x + rect.width, by.x + by.width), bottom = Math.min(rect.y + rect.height, by.y + by.height)
        return Qt.rect(x, y, Math.max(0, right - x), Math.max(0, bottom - y))
    }
    function viewport() { return pane ? rectOf(pane.flickable) : Qt.rect(0, 0, width, height) }
    // `rect` grown to whole device pixels of the window: a still taken there holds the window's
    // pixels with no resampling, at a desktop scale too.
    function onPixels(rect) {
        const k = Window.window?.devicePixelRatio ?? 1
        const x = Math.floor(rect.x * k) / k, y = Math.floor(rect.y * k) / k
        return Qt.rect(x, y, Math.ceil((rect.x + rect.width) * k) / k - x, Math.ceil((rect.y + rect.height) * k) / k - y)
    }
    function inView(item) {
        const r = rectOf(item), v = viewport()
        return r.y >= v.y && r.y + r.height <= v.y + v.height
    }
    // Some of `item` shows in the reader.
    function onScreen(item) {
        const r = rectOf(item), v = viewport()
        return r.y < v.y + v.height && r.y + r.height > v.y
    }
    // Where `r`'s composition shows now: the part of the reply box that the reader shows (a still
    // of its card there holds the card's surface too), or the sheet's form. Null when it does not
    // show.
    function composerRect(r) {
        if (r.origin === "sheet") {
            const form = flow.sheet.contentItem
            if (!flow.sheet.visible || flow.sheetState?.key !== r.key || !form) return null
            const rect = onPixels(rectOf(form))
            const inForm = stage.mapToItem(form, rect.x, rect.y)
            return { item: form, card: null, rect, source: Qt.rect(inForm.x, inForm.y, rect.width, rect.height) }
        }
        if (flow.replyState?.key !== r.key || r.thread !== thread || !readerShows) return null
        const card = hostCard()
        if (!card || !card.visible) return null
        const shown = clip(rectOf(flow.replyEditor), viewport())
        if (shown.width <= 0 || shown.height <= 0) return null
        const rect = onPixels(shown)
        const inCard = stage.mapToItem(card, rect.x, rect.y)
        return { item: card, card, rect, source: Qt.rect(inCard.x, inCard.y, rect.width, rect.height) }
    }
    // The composer of `r` while it holds the composition.
    function composer(r) {
        if (r.origin === "reply") return flow.replyEditor
        if (r.origin === "sheet") return flow.sheet
        return flow.windows.find(w => w.state?.key === r.key)?.form ?? null
    }
    // A modal popup other than the sheet shows: no shell draws over it. Each modal popup has its
    // dimmer in the overlay, beside the popups' own items and the motion parts (which have `busy`).
    function modalShows() {
        const overlay = stage.parent
        if (!overlay) return false
        let dims = 0
        for (const child of overlay.children)
            if (child !== stage && child.visible && child.busy === undefined && !String(child).startsWith("QQuickPopupItem"))
                dims++
        return dims > (flow?.sheet?.visible && flow.sheet.dim ? 1 : 0)
    }

    // ---- Snapshots, the shell and the scrim ----

    // `source` takes a still of `inItem` (the item's coordinates) of `item`, for `rect` on the
    // stage; the step moves once the still holds this frame.
    function take(source, item, inItem, rect, scaled) {
        const ratio = Window.window?.devicePixelRatio ?? 1
        source.sourceItem = item
        source.sourceRect = inItem
        source.textureSize = Qt.size(Math.round(rect.width * ratio), Math.round(rect.height * ratio))
        source.mipmap = scaled
        source.live = false
        carried.waits = true
        grabbing = source
        source.scheduleUpdate()
        grabWait.restart()
    }
    property Item grabbing: null
    Connections {
        target: stage.grabbing
        function onScheduledUpdateCompleted() { stage.grabbed() }
    }
    // A frame that never comes (a window that stopped drawing) holds no step back.
    Timer { id: grabWait; interval: 500; onTriggered: stage.grabbed() }
    function grabbed() {
        if (!grabbing) return
        grabbing = null
        grabWait.stop()
        // Out of the render thread's signal: the step moves in the next turn.
        Qt.callLater(stage.go)
    }
    function go() {
        if (!carried?.waits) return
        carried.waits = false
        carried.go()
    }
    // A live layer of `item` that hides it: only the shell shows it until the step lands. With no
    // part (`inItem`), its texture follows the item's size, which a pill that just opened has not
    // laid out yet.
    function cover(source, item, inItem) {
        const ratio = Window.window?.devicePixelRatio ?? 1
        source.sourceItem = item
        source.sourceRect = inItem ?? Qt.rect(0, 0, 0, 0)
        source.textureSize = inItem ? Qt.size(Math.round(inItem.width * ratio), Math.round(inItem.height * ratio)) : Qt.size(0, 0)
        source.mipmap = true
        source.live = true
        source.hideSource = true
    }
    function uncover(source) {
        source.hideSource = false
        clearLater(source)
    }
    function show(source, rect) {
        source.x = rect.x
        source.y = rect.y
        source.width = rect.width
        source.height = rect.height
        source.opacity = 1
        source.visible = true
    }
    function hide(source) {
        source.visible = false
        clearLater(source)
    }
    // The render thread may draw a source in the frame that ends a step: it lets its item go after
    // the next frame, out of the event that ended the step (a resize).
    function clearLater(source) {
        const taken = source.sourceItem
        clears = clears.concat([() => {
            if (source.sourceItem === taken && !source.hideSource && !source.visible && carried === null) source.sourceItem = null
        }])
    }
    property var clears: []
    Connections {
        target: stage.Window.window
        enabled: stage.clears.length > 0
        function onFrameSwapped() {
            const now = stage.clears
            stage.clears = []
            Qt.callLater(() => { for (const fn of now) fn() })
        }
    }

    ShaderEffectSource { id: stillA; objectName: "sendStillA"; visible: false; live: false }
    ShaderEffectSource { id: stillB; objectName: "sendStillB"; visible: false; live: false }
    ShaderEffectSource { id: layerA; objectName: "sendLayerA"; visible: false }
    ShaderEffectSource { id: layerB; objectName: "sendLayerB"; visible: false }

    // The sheet's dim while the shell carries the sheet: its own goes and comes at once. Under
    // the stills too: at reduced motion they show the form, undimmed, as the shell would.
    Rectangle {
        id: scrim
        objectName: "sendScrim"
        anchors.fill: parent
        z: -1
        color: Theme.scrim
        visible: false
    }
    OpacityAnimator { id: scrimFade; objectName: "sendScrimFade"; target: scrim; easing.type: Easing.BezierSpline }
    function dim(from, to, reduced) {
        scrim.opacity = from
        scrim.visible = true
        scrimFade.from = from
        scrimFade.to = to
        scrimFade.duration = reduced ? 200 : Theme.spring.smooth.duration * Theme.motionScale
        scrimFade.easing.bezierCurve = reduced ? Theme.easing.linear : Theme.spring.smooth.curve
        scrimFade.restart()
    }

    // One surface from `from` (the stage's coordinates) to the pill or the composer, raised with
    // the popover's shadow and 16 px corners at both ends (send.html). Its `to` is set as it goes.
    SendShell {
        id: shell
        objectName: "sendShell"
        visible: false
        fromRadius: Theme.radiusXl
        toRadius: Theme.radiusXl
        fromColor: Theme.surfaceRaised
        toColor: Theme.surfaceRaised
        fromLevel: Theme.shadow.popover
        toLevel: Theme.shadow.popover
        spring: Theme.spring.shell
        onFinished: if (stage.carried?.went) stage.carried.land()
    }
    function carry(from, outgoing, outgoingRect, outgoingPlace, outgoingWindow, incoming, incomingPlace, incomingWindow) {
        shell.from = from
        shell.to = from
        shell.outgoing = outgoing
        shell.outgoingSize = Qt.size(outgoingRect.width, outgoingRect.height)
        shell.outgoingPlace = outgoingPlace
        shell.outgoingWindow = outgoingWindow
        shell.incoming = incoming
        shell.incomingPlace = incomingPlace
        shell.incomingWindow = incomingWindow
        shell.t = 0
        // From this frame: at t = 0 it is what it covers, and it takes the still this frame.
        shell.visible = true
    }

    // Reduced motion: 200 ms linear crossfades. The step lands when what comes in is in.
    OpacityAnimator { id: fadeOut; objectName: "sendFadeOut"; duration: 200; easing.type: Easing.BezierSpline }
    OpacityAnimator {
        id: fadeIn
        objectName: "sendFadeIn"
        duration: 200
        easing.type: Easing.BezierSpline
        onFinished: if (stage.carried?.went) stage.carried.land()
    }
    function fade(animator, target, from, to) {
        animator.target = target
        animator.from = from
        animator.to = to
        animator.easing.bezierCurve = Theme.easing.linear
        animator.restart()
    }
    // The fold or the unfold ends now: a step that waits for its still goes on with no wait (the
    // composer lets the composition go, or has it back), and then lands at once.
    function endCarried() {
        const c = carried
        grabbing = null
        grabWait.stop()
        if (!c.went) c.go()
        if (carried !== c) return
        shell.finish()
        fadeOut.stop()
        fadeIn.stop()
        scrimFade.stop()
        if (carried === c) c.land()
    }

    // ---- What starts steps, and what ends them ----

    Connections {
        target: stage.tracker
        // In the turn of the change (rule 2): a banner that comes or goes on a card reads whether
        // the page was at its end. While a step runs, the answer from its start stays: the step
        // keeps the page at its end, and a banner may have its place before this turn.
        function onRevisionChanged() {
            for (const r of stage.tracker.records) {
                const p = stage.plays[String(r.key)]
                if (!p) continue
                const target = stage.tracker.target(r)
                if (p.card && !p.step && r.presented === "card" && (target === "failed") !== (stage.shownOf(r) === "failed"))
                    p.atEnd = stage.pane.flickable.atYEnd
            }
            stage.countdown()
            stage.soon()
        }
        function onQuitHoldChanged() { stage.countdown() }
    }
    Connections {
        target: stage.stack
        ignoreUnknownSignals: true
        function onOutgoingCardAdded(outbox, card) { stage.cardAdded(outbox, card) }
    }
    Connections {
        target: stage.cards
        ignoreUnknownSignals: true
        function onLanded(key, step) { stage.partLanded(key, step) }
        function onHoldReader(key, on) { stage.holdReader(on) }
    }
    Connections {
        target: stage.pills
        ignoreUnknownSignals: true
        function onLanded(key, step) { stage.partLanded(key, step) }
    }
    // A step that waited for the toast to close can go.
    Connections {
        target: stage.toast
        function onClosed() { stage.soon() }
    }
    // Send and archive's reply is back in its thread: its record can go.
    Connections {
        target: stage.flow
        function onReplyStateChanged() { stage.restored() }
        function onSheetStateChanged() { stage.restored() }
    }
    function restored() {
        for (const key of Object.keys(plays)) {
            const p = plays[key]
            const r = p.waitsRestore ? tracker.recordFor(p.key) : null
            if (!r || !holder(r)) continue
            p.waitsRestore = false
            later(() => tracker.release(p.key))
        }
    }

    // What ends every motion at once (rule 8): the size of the window or of the reader (a drag of
    // the divider, another layout), the ratio, theme or motion, a hidden window, another thread or
    // page, a hand scroll during a rise, a modal popup. A window that shows again shows each send
    // as it is now: what came while it hid shows no motion.
    readonly property real windowWidth: Window.window?.width ?? 0
    readonly property real windowHeight: Window.window?.height ?? 0
    readonly property real readerWidth: pane?.width ?? 0
    readonly property real readerHeight: pane?.height ?? 0
    readonly property real ratio: Window.window?.devicePixelRatio ?? 1
    readonly property bool shows: !!Window.window?.visible
    onWindowWidthChanged: finish()
    onWindowHeightChanged: finish()
    onReaderWidthChanged: finish()
    onReaderHeightChanged: finish()
    onRatioChanged: finish()
    onShowsChanged: finish()
    onThreadChanged: finish()
    onReaderShowsChanged: finish()
    Connections {
        target: Theme
        function onCurrentChanged() { stage.finish() }
        function onMotionScaleChanged() { stage.finish() }
    }
    Connections {
        target: stage.pane
        function onScrolledByHandChanged() {
            if (!stage.pane.scrolledByHand) return
            for (const key of Object.keys(stage.plays))
                if (["rise", "directRise"].includes(stage.plays[key].step)) return stage.finish()
        }
    }
    Connections {
        target: stage.parent
        function onChildrenChanged() { if (!stage.idle && stage.modalShows()) stage.finish() }
    }
}
