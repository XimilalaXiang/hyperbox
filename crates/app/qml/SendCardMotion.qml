import QtQuick
import QtQuick.Templates as T
import Hyperbox.Ui

// The motions of your own reply in the reader (send.html v13), one step at a time as SendStage
// asks for it: the pill launches, then rises into your card at the end of the thread, or the card
// arrives with a fade; with Undo send off the reply box rises straight into the card; a card
// shows a new status; the Sent moment; a failed card fades out for Edit; a card that goes fades
// out. The stage decides every step and its order: this part plays it and says when it landed.
// It never asks the engine, the tracker or the flow for anything, and never calls pane.stay().
//
// A card (OutgoingCard) is touched only so: `pinned`, assigned whole, holds what a step shows; its
// surface and content are veiled through hideSource, never by opacity or visible; `card` moves on
// Y animators; the OutgoingCard fades on an OpacityAnimator; the reader glides. At a step's end
// the card shows its record (pinned {}, opacity 1, card.y 0, no veil), with two exceptions: a
// card that goes stays faded until the stack drops it, and a card whose message left or failed
// during its entrance keeps the look of its entrance until the stage's next step takes it (the
// time never shows before the Sent moment, and a note never comes without its glide). A card can
// be destroyed while a step holds it (a thread change): the step then leaves it alone and lands.
//
// Every motion is a render-thread animator: transform and opacity, the shell's one uniform, the
// reader's glide. Stills are taken in the prepare frame and their sources hide in the next one,
// so no frame is empty or doubled. Reduced motion: 200 ms linear crossfades, no shell (none is
// made), no glide, no lift. Nothing moves in a hidden window: a step there ends at once.
Item {
    id: root

    // The reader (ReaderPane) the cards are in.
    property Item pane: null

    // A step ended: `step` is its function's name. Once per started step, also after finish().
    signal landed(string key, string step)
    // The reader holds its updates while a still of the card rides the shell, and during the
    // seal and the lift of the Sent moment: a rebuild then would show under the motion. Every on
    // has its off.
    signal holdReader(string key, bool on)

    readonly property bool busy: run.count > 0

    parent: pane ? pane.T.Overlay.overlay : null
    width: parent ? parent.width : 0
    height: parent ? parent.height : 0
    enabled: false
    // Above the toasts: the shell takes the pill's place.
    z: 1
    // Only while it draws or takes a still: a visible child of the overlay under the pointer keeps
    // the swipes and Ctrl+wheel from the items under it, as an open popup does. The steps that
    // move the card itself (a fade, the lift) and the waits draw nothing here. A veil hides its
    // card through hideSource, which needs no visible veil.
    visible: run.shellStep !== null || run.readies.length > 0 || run.boxStep !== null

    // Veils a card just inserted (stack.outgoingCardAdded) until a step shows it. Its edge light
    // sits over the card, outside the veils: it stays empty until then.
    function adopt(record, card) {
        if (!card || veilOf(card)) return
        const veil = takeVeil(card)
        veil.pins = { edge: "" }
        card.pinned = veil.pins
    }
    // A veiled card that no step will show (its send took the pill's way): it shows its record at
    // once. No step, no `landed`.
    function reveal(card) {
        const veil = card ? veilOf(card) : null
        if (!veil) return
        if (card.pinned === veil.pins) card.pinned = ({})
        unveil(card)
    }
    // A card that no step brings in (a compose window's reply) fades in over 200 ms where it is,
    // with no step of its send; in a hidden window it is there at once.
    function appear(card) {
        if (!card || veilOf(card) || !shown()) return
        card.opacity = 0
        const m = fadeMaker.createObject(run, { target: card, from: 0, to: 1, duration: Theme.motionScale > 0 ? Math.round(200 * Theme.motionScale) : 200 })
        m.finished.connect(() => m.destroy())
        m.start()
    }

    // The countdown ended: the pill's plane leaves and its track fades; lands at 200 ms. The card
    // path and the pill path both start with it.
    function launch(record, toast) {
        const s = begin(record, "launch", null)
        s.toast = toast
        if (!shown()) return later(s)
        if (moving() && toast) {
            s.launched = true
            toast.launch()
        }
        after(s, moving() ? Math.round(200 * Theme.motionScale) : 0, () => end(s))
    }

    // The pill rises into your card at the end of the thread. One shell from the pill to the
    // card, radius 16 to 12, raised to card, popover to card; the pill's content goes by 0.25 and
    // the card's comes in over 0.18 to 0.50, both at their own size from the top left. When the
    // reader was at its end it glides to the new end with the shell. The card shows at the
    // landing with the status of its still; the light comes 372 ms later.
    function rise(record, card, toast, atEnd) {
        const s = begin(record, "rise", card)
        s.toast = toast
        s.atEnd = atEnd
        s.slot = record?.slot ?? null
        s.outbox = record?.outbox
        if (!s.card) return later(s, () => closePill(s))
        if (!shown()) return later(s, () => jump(s))
        if (!moving() || !shellFree() || !toast?.visible || !toast.contentLayer || !sized(card)) return crossfadeIn(s)
        hold(s, true)
        freeze(s, { edge: "", carried: true })
        placeReader()
        s.glide = s.atEnd ? Math.max(0, endOfPage() - pane.flickable.contentY) : 0
        const layer = toast.contentLayer
        takeStill(leaving, layer, Qt.rect(0, 0, layer.width, layer.height), s)
        s.part = cardPart(card, s.glide)
        const veil = takeVeil(card)
        takeStill(veil.content, card.content, s.part, null)
        ready(s, [leaving, veil.content], () => riseGo(s))
    }

    // Undo send off: the reply box rises straight into your card, which waits inserted and
    // veiled with its page. One shell with the card's look at both ends (radius 12) goes from the
    // box to the card; the box goes by 0.25, scaled with the shell's width from its top left, and
    // the card comes in over 0.18 to 0.50. `go()` lets the composer go in the go frame (the card
    // it answered closes then); the shell starts in the next layout, toward the card's place once
    // that card has closed. The light comes 372 ms after the landing.
    function directRise(record, card, box, atEnd, go) {
        const s = begin(record, "directRise", card)
        s.atEnd = atEnd
        s.go = go ?? null
        if (!s.card || !box) return later(s, () => letGo(s))
        if (!shown()) return later(s, () => jump(s))
        placeReader()
        const from = visiblePart(box)
        if (from.width < 1 || from.height < 1) {
            letGo(s)
            return crossfadeIn(s)
        }
        s.from = from
        const carry = moving() && shellFree() && sized(card)
        // Another card's motion holds the box's still: this card comes with a plain fade.
        if (!carry && leaving.owner !== null && !leaving.owner.ended) {
            letGo(s)
            return crossfadeIn(s)
        }
        hold(s, true)
        freeze(s, { edge: "", carried: true })
        // The box's still shrinks with the shell when the card is narrower: it takes mipmaps.
        leaving.mipmap = card.card.width < from.width
        takeStill(leaving, box, box.mapFromItem(reader, from), s)
        if (!carry) return ready(s, [leaving], () => crossfadeBox(s))
        s.part = cardPart(card, null)
        const veil = takeVeil(card)
        takeStill(veil.content, card.content, s.part, null)
        ready(s, [leaving, veil.content], () => directGo(s))
    }

    // A card that does not rise fades in over 200 ms and settles from 4 px below on the snappy
    // spring.
    function arrive(record, card) {
        const s = begin(record, "arrive", card)
        if (!s.card) return later(s)
        if (!shown()) return later(s, () => jump(s))
        freeze(s, {})
        card.opacity = 0
        unveil(card)
        fade(s, card, 0, 1)
        if (moving()) slide(s, card.card, 4, Theme.spring.snappy)
        whenDone(s, () => {
            handOver(s)
            end(s)
        })
    }

    // A card that shows takes a new state (sending, queued, failed, Try again): it shows its record
    // (SendStatus, SendEdge and the banner change by their own fades). When the reader was at its end, a banner
    // that came glides the page to its new end, and one that went closes the end with a glide.
    function restate(record, card, atEnd) {
        const s = begin(record, "restate", card)
        if (!s.card) return later(s)
        card.pinned = ({})
        unveil(card)
        if (!atEnd || !shown()) return later(s)
        s.height = pane.flickable.contentHeight
        s.measured = s.height
        if (moving()) pane.glideNextClamp(Theme.spring.smooth.curve, duration(Theme.spring.smooth))
        afterLayout(s, () => restateMeasure(s))
    }

    // Sent: the light fades where it is and the seal plays (SendEdge's sent mode), the status says
    // Sent, and the card lifts 2 px and settles (30 % of the bouncy spring's time up, the rest
    // back, linear). The reader holds during the seal and the lift. 1900 ms later the status shows
    // the time, and the step lands.
    function sentCard(record, card) {
        const s = begin(record, "sentCard", card)
        if (!s.card) return later(s)
        if (!shown()) return later(s, () => jump(s))
        unveil(card)
        pin(s, { status: "sent", edge: "sent" })
        if (moving()) {
            hold(s, true)
            lift(s, card.card, () => hold(s, false))
        }
        after(s, 1900, () => end(s))
    }

    // Edit on a failed card: the card fades out in 200 ms while the box opens in the card it
    // answers (the flow's own motion).
    function failedEdit(record, card) { fadeAway(record, card, "failedEdit") }
    // A card that goes fades out in 200 ms, then the stack drops it.
    function removeCard(record, card) { fadeAway(record, card, "removeCard") }

    // Every running step at its end state now: cards shown, pills gone, holds released, the
    // reader at its place; each lands. A card whose message has not launched stays veiled.
    function finish() {
        for (const s of Object.values(run.steps)) jump(s)
        for (const h of run.handoffs)
            if (h.card && h.card.pinned === h.pins) h.card.pinned = ({})
        run.handoffs = []
        for (const veil of run.veils) {
            const card = veil.card
            if (!veil.taken || !card || !((card.record?.launchedAt ?? 0) > 0)) continue
            if (card.pinned === veil.pins) card.pinned = ({})
            unveil(card)
        }
    }

    // ---- Steps ----

    function begin(record, name, card) {
        const key = record?.key ?? ""
        if (run.steps[key]) jump(run.steps[key])
        const s = {
            key, name, card: card ?? null, toast: null, go: null, atEnd: false, ended: false,
            motions: [], holding: false, pins: null, handoff: false, fading: false, launched: false,
            // The rises: the stills' rects, the glide to the page's new end, the pill (its slot
            // and send), the go and the card that the box leaves.
            from: null, part: null, glide: 0, glided: false, scrolled: false, went: false,
            slot: null, outbox: undefined, pillClosed: false, answered: null,
            // restate: the page's height before, as last measured, and the layouts since.
            height: 0, measured: 0, quiet: 0, frames: 0
        }
        if (s.card) run.handoffs = run.handoffs.filter(h => h.card !== s.card)
        run.steps = Object.assign({}, run.steps, { [key]: s })
        run.count = Object.keys(run.steps).length
        return s
    }
    // The end of `s` where it is: its motions stop, the card shows its record, it lands.
    function end(s) {
        if (s.ended) return
        s.ended = true
        if (run.steps[s.key] === s) {
            const steps = Object.assign({}, run.steps)
            delete steps[s.key]
            run.steps = steps
            run.count = Object.keys(steps).length
        }
        for (const m of s.motions) {
            m.stop()
            m.destroy()
        }
        s.motions = []
        hold(s, false)
        if (run.shellStep === s) {
            run.shellStep = null
            shellLoader.item.visible = false
        }
        if (leaving.owner === s) release(leaving)
        if (run.boxStep === s) run.boxStep = null
        const card = alive(s)
        if (card) {
            card.opacity = s.fading ? 0 : 1
            card.card.y = 0
            unveil(card)
            // A message that left keeps its status for the Sent moment, which takes these pins.
            if (card.pinned === s.pins && s.handoff) run.handoffs = run.handoffs.concat([{ card, pins: s.pins }])
            else if (card.pinned === s.pins && Object.keys(card.pinned).length) card.pinned = ({})
        }
        root.landed(s.key, s.name)
    }
    // `s` at its end state at once: finish(), or a new step for its record.
    function jump(s) {
        if (s.ended) return
        if (s.launched) {
            s.toast.glyph.finish()
            s.toast.track.opacity = 0
        }
        if (s.name === "rise" || s.name === "directRise") {
            letGo(s)
            if (run.shellStep === s && shellLoader.item.running) shellLoader.item.finish()
            if (s.ended) return
            closePill(s)
            if (s.glided) pane.stopGlide()
            if (s.atEnd && !s.scrolled && pane) pane.flickable.contentY = endOfPage()
            settle(s)
        }
        if (s.name === "restate" && s.glided) pane.stopGlide()
        end(s)
    }
    // A step with no motion lands on the next turn: the stage never hears of it inside its own
    // call. `before` runs first.
    function later(s, before) {
        Qt.callLater(() => {
            if (s.ended) return
            before?.()
            end(s)
        })
    }
    // The shell and the leaving still carry one card at a time: another one crossfades.
    function shellFree() { return !!shellLoader.item && run.shellStep === null && (leaving.owner === null || leaving.owner.ended) }
    // A card the layout has placed: a still of it can be taken.
    function sized(card) { return card.card.width >= 1 && card.card.height >= 1 }
    // The card of `s` while it lives. A card can go during a step (a thread change); the wrapper of
    // a destroyed object reads every property as undefined, and is never written.
    function alive(s) { return s.card && s.card.card !== undefined ? s.card : null }
    function shown() { return root.Window.window?.visible ?? false }
    function moving() { return Theme.motionScale > 0 && shown() }
    function duration(spring) { return spring.duration * Theme.motionScale }

    // The card shows these fields, whatever its record says.
    function pin(s, fields) {
        const card = alive(s)
        if (!card) return
        s.pins = fields
        card.pinned = fields
    }
    // Pins what the card shows now (the look of its still), with `fields` over it.
    function freeze(s, fields) {
        const card = alive(s)
        if (card) pin(s, Object.assign({ status: card.status, edge: card.edge, banner: card.banner }, fields))
    }
    // At the landing the card shows its record's status and banner, the edge still empty, unless
    // the message's fate came during the entrance (handOver).
    function settle(s) {
        if (!handOver(s)) pin(s, { edge: "" })
    }
    // A message that left, or failed with a note, during its card's entrance: the card keeps the
    // still's status and note, with no light, and lands at once. The stage's next step takes these
    // pins: the Sent moment (so the time never shows before it), or the new state with the reader
    // held at its place (so the note that comes keeps the reader's end).
    function handOver(s) {
        const card = alive(s)
        if (!card) return false
        const phase = card.record?.phase
        const failed = phase === "failed" || phase === "auth" || phase === "blocked"
        if (phase !== "sent" && !failed) return false
        s.handoff = true
        const kept = { status: s.pins?.status ?? card.status, edge: "" }
        if (failed) kept.banner = s.pins && "banner" in s.pins ? s.pins.banner : card.banner
        pin(s, kept)
        return true
    }

    function hold(s, on) {
        if (s.holding === on) return
        s.holding = on
        root.holdReader(s.key, on)
    }

    // ---- Rise ----

    function riseGo(s) {
        const card = alive(s)
        if (!card || !s.toast.visible) return jump(s)
        if (s.glide > 0.5) {
            pane.flickable.contentY += s.glide
            s.scrolled = true
        }
        const pill = s.toast.contentItem.mapToItem(reader, 0, 0, s.toast.contentItem.width, s.toast.contentItem.height)
        const to = card.card.mapToItem(reader, 0, 0, card.card.width, card.card.height)
        leaving.hideSource = true
        s.toast.surfaceShown = false
        shell(s, {
            from: pill, to,
            fromRadius: Theme.radiusXl, toRadius: Theme.radiusLg,
            fromColor: Theme.surfaceRaised, toColor: Theme.surfaceCard,
            fromLevel: Theme.shadow.popover, toLevel: Theme.shadow.card,
            outgoingSize: Qt.size(pill.width, pill.height), outgoingPlace: "topLeft",
            incoming: veilOf(card).content, incomingSize: Qt.size(s.part.width, s.part.height)
        })
        if (s.glide > 0.5) {
            s.glided = true
            pane.glide(s.glide, Theme.spring.shell.curve, duration(Theme.spring.shell))
        }
        shellLoader.item.start()
    }
    // The pill took the card's place: it closes with no motion, unless another toast took the
    // slot meanwhile (the countdown of the next reply to the thread says the same words); that
    // one shows as it is.
    function closePill(s) {
        const toast = s.toast
        if (!toast || s.pillClosed) return
        s.pillClosed = true
        if (leaving.owner === s) release(leaving)
        if (toast.visible && s.slot?.toastOutbox === s.outbox) toast.quietClose()
        toast.surfaceShown = true
    }

    // ---- Direct rise ----

    function directGo(s) {
        if (!alive(s)) return jump(s)
        leaving.hideSource = true
        shell(s, {
            from: s.from, to: s.from,
            fromRadius: Theme.radiusLg, toRadius: Theme.radiusLg,
            fromColor: Theme.surfaceCard, toColor: Theme.surfaceCard,
            fromLevel: Theme.shadow.card, toLevel: Theme.shadow.card,
            outgoingSize: Qt.size(s.from.width, s.from.height), outgoingPlace: "scaleWidth",
            incoming: veilOf(s.card).content, incomingSize: Qt.size(s.part.width, s.part.height)
        })
        letGo(s)
        afterLayout(s, () => directMove(s))
    }
    function directMove(s) {
        const card = alive(s)
        if (!card) return jump(s)
        const f = pane.flickable
        const glide = s.atEnd ? endOfPage() - f.contentY : 0
        if (glide > 0.5) {
            f.contentY += glide
            s.scrolled = true
        }
        shellLoader.item.to = landing(card, s.answered)
        if (glide > 0.5) {
            s.glided = true
            pane.glide(glide, Theme.spring.shell.curve, duration(Theme.spring.shell))
        }
        shellLoader.item.start()
    }
    // Where `card` lands, in the reader layer: below the card the box left, whose height closes
    // on its own spring (shorter than the shell's) as the shell flies. The page keeps its end, or
    // its place where the page stays long enough.
    function landing(card, answered) {
        const to = card.card.mapToItem(reader, 0, 0, card.card.width, card.card.height)
        const shrink = answered?.finalHeight !== undefined ? Math.max(0, answered.height - answered.finalHeight) : 0
        if (shrink < 0.5) return to
        const f = pane.flickable
        const end = Math.max(f.originY, f.originY + f.contentHeight - shrink - f.height)
        return Qt.rect(to.x, to.y - shrink + Math.max(0, f.contentY - end), to.width, to.height)
    }
    // The composer lets the composition go, once; `go()` gives the card that the box leaves.
    function letGo(s) {
        if (s.went || !s.go) return
        s.went = true
        s.answered = s.go() ?? null
    }

    // The shell landed: the card shows in its place in the same GUI step; the light comes later.
    function shellLanded(s) {
        if (s.ended) return
        if (s.name === "rise") closePill(s)
        const card = alive(s)
        run.shellStep = null
        shellLoader.item.visible = false
        if (leaving.owner === s) release(leaving)
        if (card) unveil(card)
        hold(s, false)
        settle(s)
        if (s.handoff || !card) return end(s)
        after(s, Math.round(0.6 * duration(Theme.spring.smooth)), () => {
            handOver(s)
            end(s)
        })
    }

    // ---- Crossfades ----

    // The card fades in where it is, with no shell: reduced motion, or no pill to rise from.
    function crossfadeIn(s) {
        const card = alive(s)
        if (!card) return later(s)
        closePill(s)
        if (s.atEnd) {
            pane.flickable.contentY = endOfPage()
            s.scrolled = true
        }
        hold(s, false)
        freeze(s, {})
        card.opacity = 0
        unveil(card)
        fade(s, card, 0, 1)
        whenDone(s, () => {
            handOver(s)
            end(s)
        })
    }
    // Undo send off at reduced motion: the box's still stays where the box was and fades out
    // while the card fades in.
    function crossfadeBox(s) {
        const card = alive(s)
        if (!card) return jump(s)
        boxView.x = s.from.x
        boxView.y = s.from.y
        boxView.width = s.from.width
        boxView.height = s.from.height
        boxView.opacity = 1
        run.boxStep = s
        leaving.hideSource = true
        letGo(s)
        if (s.atEnd) afterLayout(s, () => {
            pane.flickable.contentY = endOfPage()
            s.scrolled = true
        })
        hold(s, false)
        card.opacity = 0
        unveil(card)
        fade(s, card, 0, 1)
        fade(s, boxView, 1, 0)
        whenDone(s, () => {
            handOver(s)
            end(s)
        })
    }
    function fadeAway(record, card, name) {
        const s = begin(record, name, card)
        if (!s.card) return later(s)
        s.fading = true
        // A card that never showed has nothing to fade.
        if (veilOf(card) || !shown()) {
            card.opacity = 0
            unveil(card)
            return later(s)
        }
        fade(s, card, card.opacity, 0)
        whenDone(s, () => end(s))
    }

    // ---- Restate ----

    // The banner's place comes in the next layout, or the one after; a card that eases its height
    // takes a few more. The page glides once its height holds.
    function restateMeasure(s) {
        const f = pane.flickable
        if (Math.abs(f.contentHeight - s.measured) > 0.5) {
            s.measured = f.contentHeight
            s.quiet = 0
        } else {
            s.quiet++
        }
        const grew = f.contentHeight - s.height
        if (++s.frames < 30 && (s.quiet < 1 || (Math.abs(grew) < 0.5 && s.quiet < 2)))
            return afterLayout(s, () => restateMeasure(s))
        // Also for a banner that had its place before the step's start: the page has grown, but not
        // since `height`.
        const glide = endOfPage() - f.contentY
        if (glide > 0.5) {
            f.contentY += glide
            if (moving()) {
                s.glided = true
                pane.glide(glide, Theme.spring.smooth.curve, duration(Theme.spring.smooth))
            }
        }
        // A page that got shorter at its end glides with the clamp (glideNextClamp).
        after(s, moving() && (s.glided || Math.abs(grew) > 0.5) ? duration(Theme.spring.smooth) : 0, () => end(s))
    }

    // ---- Motions ----

    // `fn` `ms` later on the animation clock, unless the step ended; next turn for 0.
    function after(s, ms, fn) {
        if (ms <= 0) {
            Qt.callLater(() => { if (!s.ended) fn() })
            return
        }
        const m = waitMaker.createObject(run, { duration: ms })
        s.motions.push(m)
        m.finished.connect(() => { if (!s.ended) fn() })
        m.start()
    }
    function fade(s, target, from, to) {
        const m = fadeMaker.createObject(run, {
            target, from, to, duration: Theme.motionScale > 0 ? Math.round(200 * Theme.motionScale) : 200
        })
        s.motions.push(m)
        m.start()
    }
    function slide(s, target, from, spring) {
        const m = slideMaker.createObject(run, { target, from, duration: duration(spring) })
        m.easing.bezierCurve = spring.curve
        s.motions.push(m)
        m.start()
    }
    // `done` when the lift has had its time, on the steps' clock.
    function lift(s, target, done) {
        const total = duration(Theme.spring.bouncy)
        const up = Math.round(0.3 * total)
        const m = liftMaker.createObject(run)
        m.animations[0].target = target
        m.animations[0].duration = up
        m.animations[1].target = target
        m.animations[1].duration = total - up
        s.motions.push(m)
        m.start()
        after(s, total, done)
    }
    // `fn` when the motions of `s` have had their time, on the same clock: an animator's own end
    // reaches the GUI thread a frame later. end() then stops them where they end.
    function whenDone(s, fn) {
        after(s, Math.max(0, ...s.motions.map(m => m.duration)), fn)
    }
    // `fn` in the next frame, once its layout ran (the window's afterAnimating comes after the
    // polish, before the sync): what it changes shows in that frame.
    function afterLayout(s, fn) {
        run.layoutWaits = run.layoutWaits.concat([{ s, fn }])
        root.Window.window?.update()
    }
    // `fn` after the next frame on screen.
    function afterFrame(fn) {
        run.frameWaits = run.frameWaits.concat([fn])
        root.Window.window?.update()
    }

    // ---- Shell ----

    function shell(s, spec) {
        const sh = shellLoader.item
        run.shellStep = s
        sh.from = spec.from
        sh.to = spec.to
        sh.fromRadius = spec.fromRadius
        sh.toRadius = spec.toRadius
        sh.fromColor = spec.fromColor
        sh.toColor = spec.toColor
        sh.fromLevel = spec.fromLevel
        sh.toLevel = spec.toLevel
        sh.spring = Theme.spring.shell
        sh.outgoing = leaving
        sh.outgoingSize = spec.outgoingSize
        sh.outgoingPlace = spec.outgoingPlace
        sh.outgoingWindow = Qt.point(0, 0.25)
        sh.incoming = spec.incoming
        sh.incomingSize = spec.incomingSize
        sh.incomingPlace = "topLeft"
        sh.incomingWindow = Qt.point(0.18, 0.5)
        sh.t = 0
        sh.visible = true
    }

    // ---- Stills and veils ----

    // `source` takes a still of `rect` of `item` in the next frame, for `owner` (the leaving still)
    // or its card (a veil); a veil stays hidden, the leaving source shows until the go frame.
    function takeStill(source, item, rect, owner) {
        if (owner) source.owner = owner
        source.sourceItem = item
        source.sourceRect = rect
        source.taken = false
        source.scheduleUpdate()
    }
    // `go` once every still in `sources` is taken (frame N + 1). A still that does not come within
    // a second (the window stopped drawing) ends the step at once.
    function ready(s, sources, go) {
        run.readies = run.readies.concat([{ s, sources, go }])
        readyLimit.restart()
    }
    function checkReadies(late) {
        const waiting = []
        for (const r of run.readies) {
            if (r.s.ended) continue
            if (r.sources.every(source => source.taken)) r.go()
            else if (late) jump(r.s)
            else waiting.push(r)
        }
        run.readies = waiting
    }
    // The leaving still's source shows again now; the source item is let go after the next frame,
    // never inside a resize.
    function release(source) {
        source.owner = null
        source.hideSource = false
        source.mipmap = false
        const item = source.sourceItem
        afterFrame(() => Qt.callLater(() => {
            if (source.owner === null && source.sourceItem === item) source.sourceItem = null
        }))
    }
    function veilOf(card) { return run.veils.find(v => v.taken && v.card === card) ?? null }
    // The card's surface and content hide until unveil(card).
    function takeVeil(card) {
        let veil = veilOf(card)
        if (veil) return veil
        veil = run.veils.find(v => !v.taken && !v.surface.sourceItem && !v.content.sourceItem)
        if (!veil) {
            veil = veilMaker.createObject(stills)
            run.veils = run.veils.concat([veil])
        }
        veil.card = card
        veil.pins = null
        veil.taken = true
        veil.surface.hideSource = true
        veil.content.hideSource = true
        veil.surface.sourceItem = card.surface
        veil.content.sourceItem = card.content
        veil.content.sourceRect = Qt.rect(0, 0, 0, 0)
        return veil
    }
    // The card shows now; its veils let it go after the next frame.
    function unveil(card) {
        const veil = veilOf(card)
        if (!veil) return
        veil.taken = false
        veil.card = null
        veil.surface.hideSource = false
        veil.content.hideSource = false
        const surface = veil.surface.sourceItem, content = veil.content.sourceItem
        afterFrame(() => Qt.callLater(() => {
            if (veil.taken) return
            if (veil.surface.sourceItem === surface) veil.surface.sourceItem = null
            if (veil.content.sourceItem === content) veil.content.sourceItem = null
        }))
    }

    // ---- Geometry ----

    // The reader layer covers the reader's viewport: what it draws is cut where the page is.
    function placeReader() {
        const f = pane.flickable
        const r = f.mapToItem(root, 0, 0, f.width, f.height)
        reader.x = r.x
        reader.y = r.y
        reader.width = r.width
        reader.height = r.height
    }
    function endOfPage() {
        const f = pane.flickable
        return Math.max(f.originY, f.originY + f.contentHeight - f.height)
    }
    // The part of `item` inside the reader's viewport, in the reader layer.
    function visiblePart(item) {
        const r = item.mapToItem(reader, 0, 0, item.width, item.height)
        const top = Math.max(0, r.y), bottom = Math.min(reader.height, r.y + r.height)
        return Qt.rect(r.x, top, r.width, Math.max(0, bottom - top))
    }
    // The card's still: from its top to the viewport's bottom where it lands once the page moved
    // `glide` (null: all of it), inside the GPU's texture limit. The shell places it at the top
    // left, so it always starts at the card's top.
    function cardPart(card, glide) {
        const c = card.card
        const limit = Math.floor(16384 / (root.Window.window?.devicePixelRatio ?? 1))
        let h = Math.min(c.height, limit)
        if (glide !== null) h = Math.min(h, Math.max(1, reader.height - (c.mapToItem(reader, 0, 0).y - glide)))
        return Qt.rect(0, 0, c.width, h)
    }

    // ---- Parts ----

    // The internals: the stage's own names never resolve to these.
    Item {
        id: run
        visible: false
        property var steps: ({})
        property int count: 0
        property var veils: []
        // Cards whose message left during their entrance, with the pins the Sent moment takes.
        property var handoffs: []
        property var shellStep: null
        // The box's still shows where the box was (a reduced direct rise).
        property var boxStep: null
        property var readies: []
        property var layoutWaits: []
        property var frameWaits: []
    }

    // The reader's viewport: the shell is cut where the page is.
    Item {
        id: reader
        clip: true

        Loader {
            id: shellLoader
            // Made once motion is on, then kept: no shell at reduced motion.
            property bool made: false
            active: Theme.motionScale > 0 || made
            onLoaded: made = true
            sourceComponent: SendShell { visible: false }
        }
    }
    Connections {
        target: shellLoader.item
        function onFinished() { if (run.shellStep) root.shellLanded(run.shellStep) }
    }

    // The stills: a source takes its still only while it is on screen, so each one shows, 1 px
    // wide, in this empty clip, and draws nothing.
    Item {
        id: stills
        width: 0
        height: 0
        clip: true

        // What leaves: the pill's content, or the reply box. A still taken in the prepare frame,
        // its source hidden from the go frame on.
        ShaderEffectSource {
            id: leaving
            property var owner: null
            property bool taken: false
            width: 1
            height: 1
            live: false
            hideSource: false
            onScheduledUpdateCompleted: {
                taken = true
                root.checkReadies(false)
            }
        }
    }
    // The box's still where the box was, while it crossfades into the card (reduced motion).
    ShaderEffect {
        id: boxView
        parent: reader
        visible: run.boxStep !== null
        property Item source: leaving
    }

    Component {
        id: veilMaker
        Item {
            property bool taken: false
            property Item card: null
            // What adopt() pinned on the card, until a step takes the card.
            property var pins: null
            readonly property alias surface: surfaceVeil
            readonly property alias content: contentVeil
            // A destroyed card frees its veils (its sources let it go by themselves).
            onCardChanged: if (!card) taken = false
            ShaderEffectSource {
                id: surfaceVeil
                visible: false
                live: false
                hideSource: true
            }
            // Also the card's still when a shell carries it.
            ShaderEffectSource {
                id: contentVeil
                property bool taken: false
                width: 1
                height: 1
                live: false
                hideSource: true
                onScheduledUpdateCompleted: {
                    taken = true
                    root.checkReadies(false)
                }
            }
        }
    }
    Component {
        id: waitMaker
        PauseAnimation {}
    }
    Component {
        id: fadeMaker
        OpacityAnimator {
            easing.type: Easing.Linear
        }
    }
    // The made motions declare nothing of their own (QTBUG-152364): the steps set their Qt
    // properties.
    Component {
        id: slideMaker
        YAnimator {
            to: 0
            easing.type: Easing.BezierSpline
        }
    }
    Component {
        id: liftMaker
        SequentialAnimation {
            YAnimator { from: 0; to: -2; easing.type: Easing.Linear }
            YAnimator { from: -2; to: 0; easing.type: Easing.Linear }
        }
    }

    Timer {
        id: readyLimit
        interval: 1000
        onTriggered: root.checkReadies(true)
    }
    Connections {
        target: root.Window.window
        enabled: run.layoutWaits.length > 0
        function onAfterAnimating() {
            const waits = run.layoutWaits
            run.layoutWaits = []
            for (const w of waits) if (!w.s.ended) w.fn()
        }
    }
    Connections {
        target: root.Window.window
        enabled: run.frameWaits.length > 0
        function onFrameSwapped() {
            const waits = run.frameWaits
            run.frameWaits = []
            for (const fn of waits) fn()
        }
    }
}
