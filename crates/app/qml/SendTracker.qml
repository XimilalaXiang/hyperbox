import QtQuick
import Hyperbox.Ui

// The sends of this run, one record each (docs/adr/0028). ComposeFlow makes a record at Send,
// Send later too, and hands it the engine's answers. Each record's phase comes from the engine's
// facts only: the Outbox rows, how each Message left the Outbox (outboxDoneJson), the Accounts'
// states and the wall clock, which is the engine's clock too. A signal that comes late, early or
// never changes nothing: the next read gives the same phase. The tracker never calls the engine:
// it asks the flow (`undoWanted`, `holdWanted`), which acts only for a person's action.
// `records` is never changed in place: each change sets a new array and counts `revision`, so
// every binding that reads it hears of the change. The outputs that heavy bindings read are set
// only when their value changes. An Item, not a QtObject: Qt 6.12.0's garbage collector can drop
// the declared properties of a non-visual object (QTBUG-152364).
Item {
    id: tracker

    // The Outbox rows that are not scheduled (Composer.outboxJson), how this run's Messages left
    // the Outbox (Composer.outboxDoneJson), the Accounts' states (MailService.accountStatesJson)
    // and the Accounts (MailService.accountsJson).
    property var rows: []
    property var done: []
    property var accountStates: []
    property var accounts: []
    // The Outbox Message whose pill the pointer or the focus holds, -1 for none.
    property real hoverOutbox: -1
    // The quit question shows: every countdown waits for the person's answer.
    property bool quitHold: false

    // One record per send:
    //   key, mode (now | later), origin (reply | sheet | window), slot (the flow or a window),
    //   kind, account, thread, replyTo, draftId, state (the composition as sent),
    //   options { archive, at }, undoMs (0: Undo send is off), outbox (-1 until the ack),
    //   newerThan (the newest Outbox row at Send), deadline and heldMs (the row's sendAtMs and
    //   heldMs, -1 for none), held (the hold this run asked the engine for),
    //   undoing ("" | toast | z | card | outbox | delete), undoneDraft, refusedText, seenRow,
    //   rowState, sendingSince, attempts, launchedAt, messageId, reply (the row's), sentDate,
    //   deliveredAt, archived, detached (the composer let the composition go), phase (ep),
    //   shown (what the window shows of it), lastLook (its card's status before it left),
    //   presented ("" | card | pill: where it shows after its countdown), preview (the reader's parse of what leaves) and previewFailed, the copy
    //   the thread showed (seenCopy, seenCopyLoading) and the thread's messages at Send
    //   (baseIds), the server's copy once the sync named it (copyId, copyThread, copyLoading:
    //   its body is not in yet).
    property var records: []
    property int revision: 0
    // Undo requests of Outbox Messages that no record has (an earlier run's), by Outbox id.
    property var asked: ({})

    // By thread: the send status its list row shows, { status: countdown | sending | queued |
    // notSent, seconds } (seconds only for a countdown that runs).
    property var rowStatus: ({})
    // By thread: the person's own messages on their way, as the reader's stack items.
    property var outgoing: ({})

    // The newest send whose countdown this run holds, -1 for none.
    readonly property real heldOutbox: {
        for (let i = records.length - 1; i >= 0; --i)
            if (records[i].held && records[i].phase === "pending") return records[i].outbox
        return -1
    }
    // What Z takes back when no toast offers an undo: the newest send that counts down or is on
    // its way to the Outbox, or null.
    readonly property var undoable: {
        for (let i = records.length - 1; i >= 0; --i) {
            const r = records[i]
            if (r.mode === "now" && !r.undoing && target(r) === "pending") return r
        }
        return null
    }
    // Sends on their way to the Outbox that its rows do not show yet: the quit question counts
    // them. A row that is not linked yet may be one of them.
    readonly property int unackedWaiting: {
        const live = records.filter(r => r.mode === "now")
        const acked = live.filter(r => r.outbox >= 0 && r.phase === "submitting").length
        const unacked = live.filter(r => r.outbox < 0)
        return acked + Math.max(0, unacked.length - unlinkedRows(unacked).length)
    }
    // Outbox rows that the sidebar leaves out: a send that counts down or leaves shows itself.
    // A row that is not linked yet is one of the sends on their way, up to their number.
    readonly property int quietCount: {
        const quiet = rows.filter(row => {
            const r = records.find(x => x.outbox === row.id)
            return !!r && ["pending", "sending"].includes(target(r))
        }).length
        const unacked = records.filter(r => r.mode === "now" && r.outbox < 0)
        return quiet + Math.min(unacked.length, unlinkedRows(unacked).length)
    }
    // Offline, each try of the backoff shows Sending for a moment: a Sending shorter than this is
    // such a probe, not a send on its way, and it is no new try.
    readonly property int offlineProbe: 400

    // The flow takes the send back (Composer.undo), or holds or resumes its undo window
    // (Composer.setUndoHeld).
    signal undoWanted(real outbox)
    signal holdWanted(real outbox, bool held)
    // A record went: it left, was taken back elsewhere or was refused. `record` is its last state.
    signal released(var record)

    // With no send, the facts change nothing: each sync phase of an Account costs no work.
    onRowsChanged: if (records.length) schedule()
    onDoneChanged: if (records.length) schedule()
    onAccountStatesChanged: if (records.length) schedule()
    onAccountsChanged: if (records.length) schedule()
    onHoverOutboxChanged: if (records.length) schedule()

    // Undo analytics' Via names (docs/adr/0026). A Delete draft is no undo: it counts nothing.
    function viaFor(how) {
        return { toast: "toast", z: "shortcut", card: "message_card", outbox: "button" }[how] ?? ""
    }
    function isReply(kind) { return kind === "reply" || kind === "replyAll" || kind === "replyList" }

    // The engine phase of `r`, from its Outbox row, its outcome, its Account's state (null when
    // the Account is gone) and the time `at`. The first rule that holds wins.
    function ep(r, row, outcome, account, at) {
        if (r.refusedText) return "refused"
        if (outcome?.how === "undone" || r.undoneDraft !== null || account === null) return "undone"
        if (outcome?.how === "sent" || r.deliveredAt > 0) return "sent"
        if (r.mode === "later") return r.outbox < 0 ? "submitting" : "scheduled"
        if (r.outbox < 0) return "submitting"
        // A row seen once and gone with no outcome left in this run: its outcome was pruned.
        if (!row) return r.seenRow && !r.undoing ? "sent" : "submitting"
        if (row.state === "failed") return "failed"
        const offline = account.state === "offline"
        if (row.state === "sending") return offline && at - r.sendingSince < offlineProbe ? "queued" : "sending"
        if (r.undoMs > 0 && row.undoWindow && (heldOf(row) >= 0 || at < row.sendAtMs)) return "pending"
        // Past its window. The Account's loop sends nothing while it waits for a sign-in or for a
        // blocked submission, and says nothing of the row.
        if (account.state === "signIn") return "auth"
        if (account.blocked?.submit) return "blocked"
        if (offline) return "queued"
        if (r.attempts >= 1) return "retrying"
        // The loop sends due mail between the pages of a sync: a healthy send can wait a moment.
        return r.undoMs > 0 ? "overdue" : "waiting"
    }
    // What shows for a record's phase. With Undo send off a send leaves the Outbox at once: from
    // its ack it is on its way, also before its row is listed.
    function target(r) {
        switch (r.phase) {
        case "submitting": return r.outbox >= 0 && r.undoMs <= 0 ? "sending" : "pending"
        case "pending": case "overdue": return "pending"
        case "waiting": case "sending": case "retrying": return "sending"
        case "queued": return "queued"
        case "auth": case "blocked": case "failed": return "failed"
        case "sent": return "delivered"
        case "undone": return r.undoing ? "unfolding" : "removed"
        case "scheduled": return "scheduled"
        default: return "gone"
        }
    }
    function heldOf(row) { return row.heldMs === null || row.heldMs === undefined ? -1 : row.heldMs }
    // How long `r`'s undo window has left now, in ms: its held rest, else until its deadline. The
    // engine's clock is the wall clock too.
    function leftMs(r) {
        if (r.undoMs <= 0) return 0
        return r.heldMs >= 0 ? r.heldMs : Math.max(0, r.deadline - Date.now())
    }
    // The seconds a countdown shows, as its pill counts them: at most the seconds the person chose.
    // The engine's window also holds the fold, which is under a second (ComposeFlow.foldMs).
    function secondsLeft(r) { return Math.min(Math.floor(r.undoMs / 1000), Math.ceil(leftMs(r) / 1000)) }

    function recordFor(key) { return records.find(r => r.key === key) ?? null }
    function recordOf(outbox) { return outbox >= 0 ? records.find(r => r.outbox === outbox) ?? null : null }
    function tracks(outbox) { return recordOf(outbox) !== null }
    // The composition with `key` is on its way and its composer still holds it: a second Send of
    // it, an edit's save or a close waits.
    function submitting(key) { return records.some(r => r.key === key && !r.detached) }
    // The send whose pill `slot` shows: its newest countdown, or its newest send on the pill path
    // that its pill still has to show (sending, queued, failed, or Sent before it showed).
    function pillFor(slot) {
        for (let i = records.length - 1; i >= 0; --i) {
            const r = records[i]
            if (r.slot !== slot || r.mode !== "now" || r.undoing) continue
            if (r.phase === "pending") return r
            if (r.presented === "pill" && ["sending", "queued", "failed", "delivered"].includes(target(r))
                && r.shown !== "delivered" && r.shown !== "removed") return r
        }
        return null
    }
    function outgoingFor(thread) { return outgoing[thread] ?? [] }
    // A same-account reply shows as your own message in its thread from its launch: an outgoing
    // card (OutgoingCard), made from the send's preview, which the reader reads at the ack. While
    // it lives, it covers its copy and its mirror there. It goes only where nobody sees it go.
    // The thread in the main window's reader (AppShell.currentThread), its messages
    // (view::MessageView), and the reader of its previews (ThreadReader).
    property real thread: -1
    property var messages: []
    property var reader: null
    onMessagesChanged: messagesFollow()
    onThreadChanged: if (records.length) schedule()
    // `messages` with the copies and mirrors that the sends cover left out, as the reader shows
    // them. It changes with `messages` at once, and with the covered ids.
    property var shownMessages: []
    property var shownFrom: null
    // The messages that the sends cover, as their sorted ids ("3,17").
    property string coveredIds: ""
    // The previews asked of the reader, by Outbox id.
    property var previewsAsked: ({})
    // The same for a thread in a window of its own (ReaderWindow), which adds it while it is open.
    component View: Item {
        property real thread: -1
        property var messages: []
        property var reader: null
        property var shownMessages: []
        property var shownFrom: null
        property string coveredIds: ""
        property var previewsAsked: ({})
    }
    // Every thread on screen: the tracker itself stands for the main reader's.
    property var views: [tracker]
    // A window's reader needs each preview before its card is made: it asks at once.
    function addView(view) {
        views = views.concat([view])
        view.messagesChanged.connect(tracker.messagesFollow)
        messagesFollow()
        askPreviews()
    }
    function removeView(view) {
        view.messagesChanged.disconnect(tracker.messagesFollow)
        views = views.filter(v => v !== view)
        if (records.length) schedule()
    }
    // The readers' messages follow at once, sends or none: a copy that syncs never shows beside
    // its card, not even for one turn.
    function messagesFollow() {
        publishCover()
        if (records.length) schedule()
    }
    // Message `id` as a reader shows it, or null.
    function messageIn(id) {
        for (const view of views) {
            const message = view.messages.find(m => m.id === id)
            if (message) return message
        }
        return null
    }
    // A card retires off screen this long after its message left, if its copy never came.
    property int retireAfter: 24 * 3600 * 1000
    // The copies told, by Outbox id.
    property var copiesTold: ({})
    // A send's copy is known: compositions that answer its pending id take the copy's id.
    signal copyFound(real pendingId, real copyId)
    Connections {
        target: tracker.reader
        function onOutboxPreviewed(outbox, json) { tracker.previewed(outbox, json) }
    }
    // A card that stays after its message left: each hour, look whether it may go.
    Timer {
        interval: 3600 * 1000
        repeat: true
        running: tracker.records.some(r => r.phase === "sent")
        onTriggered: tracker.sync()
    }

    // The preview of `outbox` came (ThreadReader.outboxPreviewed): { outbox, pendingId,
    // messageId, thread, view }, or { outbox, error }.
    function previewed(outbox, json) {
        const r = recordOf(outbox)
        if (!r) return
        const answer = JSON.parse(json)
        if (!answer.view) return change(r, { previewFailed: true })
        change(r, { preview: { pendingId: answer.pendingId, messageId: answer.messageId, thread: answer.thread, view: answer.view } })
    }
    // Each reply asks for its preview at the ack, so its card and page are there at the launch; the
    // preview goes with its send. The main reader asks for all, and its answer is the record's; a
    // window's reader asks for its own thread's, for the page of the card it shows.
    function askPreviews() {
        for (const view of views) askPreviewsOf(view)
    }
    function askPreviewsOf(view) {
        const reader = view.reader
        if (!reader) return
        const asked = Object.assign({}, view.previewsAsked)
        let changed = false
        for (const r of records) {
            if (r.mode !== "now" || !isReply(r.kind) || r.outbox < 0 || asked[r.outbox]) continue
            if (view !== tracker && r.thread !== view.thread) continue
            asked[r.outbox] = true
            changed = true
            reader.previewOutbox(r.outbox)
        }
        for (const outbox of Object.keys(asked)) {
            if (records.some(r => r.outbox === Number(outbox))) continue
            delete asked[outbox]
            changed = true
            reader.forgetPreview(Number(outbox))
        }
        if (changed) view.previewsAsked = asked
    }
    // `r` shows as its own card: a same-account reply that left its countdown and whose preview
    // came. The row or the preview names the message it answers: a fast server can take the row
    // away before the first read of it.
    function hasCard(r) {
        return r.mode === "now" && isReply(r.kind) && r.launchedAt > 0 && !!r.preview
            && (r.reply >= 0 || r.preview.thread >= 0)
    }
    // `r` never shows as a card: no reply, a reply to another account's message, or a preview that
    // did not come. A reply whose preview has not answered yet may still get one.
    function cardless(r) {
        if (r.mode !== "now" || !isReply(r.kind) || r.previewFailed || !reader) return true
        return !!r.preview && r.reply < 0 && r.preview.thread < 0
    }

    // A card's time slot at rest (SendStatus). A message that left keeps the look it had until
    // the stage starts its Sent moment (shown "delivering"), says Sent during it, and shows its
    // time once it has shown (`delivered`): the stage's step starts a turn after the change and
    // lets go a turn before the tracker hears it landed, and a look that changed in between would
    // show the time before Sent, or the plane after it.
    function statusOf(r) {
        switch (r.phase) {
        case "sending": return r.attempts >= 1 ? "retrying" : "sending"
        case "retrying": return "retrying"
        case "queued": return "queued"
        case "auth": case "blocked": case "failed": return "failed"
        case "sent": return r.shown === "delivered" ? "time" : r.shown === "delivering" ? "sent" : r.lastLook
        case "undone": return r.rowState === "failed" ? "failed" : "sending"
        default: return "sending"
        }
    }
    // A card's light at rest (SendEdge). A message that left seals its light once, on the change
    // into "sent" as its Sent moment starts, and a card made after it has none.
    function edgeOf(r) {
        if (r.phase === "sent" && (r.shown === "delivering" || r.shown === "delivered")) return "sent"
        return { sending: "sending", retrying: "sending", queued: "queued", failed: "failed" }[statusOf(r)] ?? ""
    }
    // A failed card's note, or null: { kind: recipient | rejected | tooLarge | other | auth |
    // blocked, account, address (the refused recipient), reason (blocked: the submission's),
    // waits (blocked: an approval or a trust that the person gives first) }.
    function bannerOf(r) {
        if (r.phase === "auth") return { kind: "auth", account: r.account }
        if (r.phase === "blocked") {
            const reason = accountFor(r.account)?.blocked?.submit?.reason ?? ""
            return { kind: "blocked", account: r.account, reason, waits: reason === "adminConsent" || reason === "trustChanged" }
        }
        if (r.phase !== "failed") return null
        const failure = rows.find(row => row.id === r.outbox)?.failure ?? null
        return { kind: failure?.kind ?? "other", account: r.account, address: failure?.address ?? "" }
    }
    // The copy of `r` once known, else -1: the sync's (by Message-ID, or the engine's own match),
    // else the one the thread showed.
    function copyOf(r) {
        if (!r) return -1
        return (r.copyId ?? -1) >= 0 ? r.copyId : r.seenCopy ?? -1
    }
    // A message id as compositions keep it: a pending id is its copy's once the copy is known.
    function resolve(id) {
        if (id > -2) return id
        const copy = copyOf(recordOf(-id - 1))
        return copy >= 0 ? copy : id
    }
    // What R and the reply bar answer when your own message on its way is the newest of `thread`:
    // the newest card's copy, else its pending id; -1 with no card.
    function replyTarget(thread) {
        const items = outgoingFor(thread)
        return items.length ? resolve(items[items.length - 1].messageId) : -1
    }
    // A reply of `thread` has not settled: the reply bar waits.
    function holdsReplyBar(thread) {
        return records.some(r => r.mode === "now" && isReply(r.kind) && r.thread === thread
            && r.shown !== "delivered" && r.shown !== "removed")
    }
    // A card goes only where nobody sees it go: with its thread in no reader, once the thread can
    // show the copy instead (the copy and its body are here, or it landed in another thread), or
    // a day after its message left.
    function retired(r) {
        if (views.some(v => v.thread === r.thread)) return false
        if ((r.copyThread ?? -1) >= 0 && r.copyThread !== r.thread) return true
        const loaded = (r.copyId ?? -1) >= 0 ? !r.copyLoading : !r.seenCopyLoading
        if (copyOf(r) >= 0 && loaded) return true
        return Date.now() - (r.deliveredAt || r.launchedAt) >= retireAfter
    }
    // What the sends cover in each thread on screen: each send's mirror draft, and a card's copy.
    // A copy is the message with the send's Message-ID that is no draft (a large send through
    // Graph goes through a hidden draft with that ID: covered, never the copy), else, for a send
    // whose ID a server rewrote or that left with no Sent copy, a new message of yours dated within
    // 5 minutes of the Date that left: the oldest such message for the oldest such send. The copy
    // the thread showed stays with the record, for when the thread is off screen.
    function publishCover() {
        const live = records.filter(r => r.mode === "now")
        const matches = views.map(view => matchIn(view, live))
        // Two readers of one thread can hold its copy at different times: one that has the body
        // counts, so that the two never take turns.
        const seen = {}
        for (const match of matches)
            for (const key of Object.keys(match.seen)) {
                const copy = match.seen[key]
                if (!seen[key] || (seen[key].id === copy.id && seen[key].loading && !copy.loading)) seen[key] = copy
            }
        if (records.some(r => seen[r.key] && (seen[r.key].id !== r.seenCopy || seen[r.key].loading !== r.seenCopyLoading)))
            setRecords(records.map(r => seen[r.key] ? Object.assign({}, r, { seenCopy: seen[r.key].id, seenCopyLoading: seen[r.key].loading }) : r))
        for (const { view, cards, covered } of matches) {
            for (const r of cards) {
                const copy = copyOf(recordFor(r.key))
                if (copy >= 0) covered.add(copy)
            }
            const ids = view.messages.filter(m => covered.has(m.id)).map(m => m.id).sort((a, b) => a - b).join(",")
            if (ids === view.coveredIds && view.shownFrom === view.messages) continue
            view.shownFrom = view.messages
            view.shownMessages = view.messages.filter(m => !covered.has(m.id))
            if (ids !== view.coveredIds) view.coveredIds = ids
        }
        tellCopies()
    }
    // The cards of `view`'s thread, the ids they and the `live` sends' mirrors cover there, and the
    // copy it shows of each, by key.
    function matchIn(view, live) {
        const messages = view.messages
        const covered = new Set()
        for (const m of messages)
            if (m.draft && !!m.draft_key && live.some(r => r.draftId === m.draft_key)) covered.add(m.id)
        const cards = live.filter(r => hasCard(r) && r.thread === view.thread)
        const seen = {}
        const unmatched = []
        for (const r of cards) {
            const same = r.messageId ? messages.filter(m => m.message_id === r.messageId) : []
            for (const m of same) covered.add(m.id)
            const exact = same.find(m => !m.draft)
            if (exact) seen[r.key] = exact
            else if ((r.copyId ?? -1) >= 0) covered.add(r.copyId)
            else if (r.sentDate > 0) unmatched.push(r)
        }
        const candidates = messages.filter(m => m.from === "You" && !m.draft && !covered.has(m.id)).sort((a, b) => a.date - b.date)
        for (const r of unmatched.sort((a, b) => a.sentDate - b.sentDate)) {
            const at = candidates.findIndex(m => !(r.baseIds ?? []).includes(m.id) && Math.abs(m.date - r.sentDate) <= 300)
            if (at >= 0) seen[r.key] = candidates.splice(at, 1)[0]
        }
        return { view, cards, covered, seen }
    }
    // Each copy that a send learns, once.
    function tellCopies() {
        const told = {}
        for (const r of records) {
            const copy = copyOf(r)
            if (r.outbox < 0 || copy < 0) continue
            told[r.outbox] = copy
            if (copiesTold[r.outbox] === undefined) copyFound(-(r.outbox + 1), copy)
        }
        if (JSON.stringify(told) !== JSON.stringify(copiesTold)) copiesTold = told
    }
    // The Outbox rows that no record has and that came after the oldest of `unacked` began: one
    // of them may be the row of a send whose ack has not come.
    function unlinkedRows(unacked) {
        if (!unacked.length) return []
        const after = Math.min(...unacked.map(r => r.newerThan))
        return rows.filter(row => row.id > after && !records.some(r => r.outbox === row.id))
    }

    // `state` leaves its composer for the Outbox: in `undoMs` ms (0: at once), or at `options.at`
    // (Send later).
    function begin(state, options, origin, slot, undoMs) {
        const r = {
            key: state.key, mode: options.at ? "later" : "now", origin, slot,
            kind: state.kind, account: state.account, thread: state.thread ?? -1,
            replyTo: isReply(state.kind) ? state.message : -1, draftId: state.draftId ?? "", state,
            options: { archive: !!options.archive, at: options.at ?? null },
            undoMs: options.at ? 0 : undoMs, outbox: -1,
            newerThan: rows.reduce((n, row) => Math.max(n, row.id), -1),
            deadline: -1, heldMs: -1, held: false,
            undoing: "", undoneDraft: null, refusedText: "",
            seenRow: false, rowState: "", sendingSince: 0, attempts: 0, launchedAt: 0,
            messageId: "", reply: -1, sentDate: 0, deliveredAt: 0, archived: false,
            detached: false, phase: "submitting", shown: "submitting", presented: "", lastLook: "sending",
            preview: null, previewFailed: false, seenCopy: -1, seenCopyLoading: true,
            baseIds: state.thread >= 0 ? views.find(v => v.thread === state.thread && v.messages.length)?.messages.map(m => m.id) ?? [] : [],
            copyId: -1, copyThread: -1, copyLoading: false
        }
        setRecords(records.concat([r]))
        return r
    }
    // The ack: the send is Outbox Message `outbox`, which leaves at `sendAtMs`. An Undo asked
    // before the ack goes now. Null for a key this run did not send, or a second ack.
    function acked(key, outbox, sendAtMs) {
        const r = recordFor(key)
        if (!r || r.outbox >= 0) return null
        change(r, { outbox, deadline: sendAtMs })
        if (r.undoing) undoWanted(outbox)
        return recordFor(key)
    }
    // The send never reached the Outbox: its record goes. Null for an unknown key.
    function refused(key, text) {
        const r = recordFor(key)
        if (!r) return null
        const last = Object.assign({}, r, { refusedText: text, phase: "refused" })
        retire(last)
        return last
    }
    // Takes Outbox Message `outbox` back for `via`. False when it is on its way back already.
    function undo(outbox, via) {
        const r = recordOf(outbox)
        if (r) {
            if (r.undoing) return false
            change(r, { undoing: via })
        } else {
            if (asked[outbox] !== undefined) return false
            asked = Object.assign({}, asked, { [outbox]: via })
        }
        undoWanted(outbox)
        return true
    }
    // Takes back the send with `key` that has no Outbox id yet: at its ack.
    function undoSubmitting(key, via) {
        const r = recordFor(key)
        if (!r || r.undoing || r.outbox >= 0) return false
        change(r, { undoing: via })
        return true
    }
    // Outbox Message `outbox` is a draft again (`draft`: its JSON): { record, via }.
    function undone(outbox, draft) {
        const r = recordOf(outbox)
        if (!r) {
            const via = asked[outbox] ?? ""
            forget(outbox)
            return { record: null, via }
        }
        change(r, { undoneDraft: draft })
        return { record: recordFor(r.key), via: r.undoing }
    }
    // Taking back, retrying or rescheduling `outbox` failed: an undo that was on its way is over.
    // The record as it was, or null.
    function undoFailed(outbox) {
        forget(outbox)
        const r = recordOf(outbox)
        if (r?.undoing) change(r, { undoing: "" })
        return r
    }
    // `outbox` left Hyperbox. False for an Outbox Message no record has.
    function delivered(outbox) {
        const r = recordOf(outbox)
        if (!r) return false
        change(r, { deliveredAt: Date.now() })
        return true
    }
    function detach(key) { change(recordFor(key), { detached: true }) }
    function markShown(key, shown) { change(recordFor(key), { shown }) }
    function markArchived(key) { change(recordFor(key), { archived: true }) }
    // How the window shows the send after its countdown: "card" (its own card in the reader) or
    // "pill".
    function markPresented(key, presented) { change(recordFor(key), { presented }) }
    // The send's pill, its Undo and its failures show in `slot` from now on.
    function moveSlot(key, slot) {
        change(recordFor(key), { slot })
        return recordFor(key)
    }
    // The composition is back in its composer, or the flow is done with the send.
    function release(key) {
        const r = recordFor(key)
        if (r) setRecords(records.filter(x => x !== r))
    }
    // The quit question holds every countdown, also one that starts while it shows.
    function holdForQuit() {
        quitHold = true
        sync()
    }
    // The quit question closed: the countdowns it held go on. The releases go out now, before
    // the quit's own wait for the engine. Returns the sends that count down again.
    function releaseQuitHolds() {
        if (!quitHold) return []
        quitHold = false
        const held = records.filter(r => r.held && r.phase === "pending" && r.outbox !== hoverOutbox)
        sync()
        return held.map(r => recordFor(r.key)).filter(r => r !== null)
    }
    function heldOutboxes() { return records.filter(r => r.held && r.phase === "pending").map(r => r.outbox) }

    function setRecords(list) {
        records = list
        revision++
        schedule()
    }
    function change(r, fields) {
        const current = r ? recordFor(r.key) : null
        if (!current) return
        const next = Object.assign({}, current, fields)
        if (Object.keys(fields).every(k => next[k] === current[k])) return
        setRecords(records.map(x => x === current ? next : x))
    }
    function retire(last) {
        setRecords(records.filter(r => r.key !== last.key))
        released(last)
    }
    function forget(outbox) {
        if (asked[outbox] === undefined) return
        const rest = Object.assign({}, asked)
        delete rest[outbox]
        asked = rest
    }
    function schedule() { Qt.callLater(tracker.sync) }

    function accountFor(id) {
        if (!accounts.some(a => a.id === id)) return null
        return accountStates.find(s => s.id === id) ?? {}
    }
    // `r` with what the rows, the outcomes and the Accounts say at `at`; `r` itself when nothing
    // changed.
    function observe(r, at) {
        const row = r.outbox >= 0 ? rows.find(x => x.id === r.outbox) ?? null : null
        const outcome = r.outbox >= 0 ? done.find(o => o.id === r.outbox) ?? null : null
        const account = accountFor(r.account)
        const u = {}
        if (row) {
            if (!r.seenRow) u.seenRow = true
            if (row.sendAtMs !== r.deadline) u.deadline = row.sendAtMs
            if (heldOf(row) !== r.heldMs) u.heldMs = heldOf(row)
            if (row.messageId !== r.messageId) u.messageId = row.messageId
            if (row.reply !== r.reply) u.reply = row.reply
            if (row.sentDate && row.sentDate !== r.sentDate) u.sentDate = row.sentDate
            if (row.state !== r.rowState) {
                u.rowState = row.state
                if (row.state === "sending") u.sendingSince = at
                // A try that ended back in the queue, unless it was an offline probe.
                else if (r.rowState === "sending" && row.state === "queued"
                         && !(account?.state === "offline" && at - r.sendingSince < offlineProbe))
                    u.attempts = r.attempts + 1
            }
        }
        if (outcome?.how === "sent" && outcome.date && outcome.date !== r.sentDate) u.sentDate = outcome.date
        const copy = outcome?.copy ?? null
        if ((copy?.message ?? -1) !== r.copyId) u.copyId = copy?.message ?? -1
        if ((copy?.thread ?? -1) !== r.copyThread) u.copyThread = copy?.thread ?? -1
        if ((copy?.loading ?? false) !== r.copyLoading) u.copyLoading = copy?.loading ?? false
        const seen = Object.keys(u).length ? Object.assign({}, r, u) : r
        const phase = ep(seen, row, outcome, account, at)
        // It launches as its target leaves the countdown: with Undo send off at its ack, before
        // its row is listed.
        const launches = !seen.launchedAt && ["sending", "queued", "failed", "delivered"].includes(target(Object.assign({}, seen, { phase })))
        if (phase === seen.phase && !launches) return seen
        const next = Object.assign({}, seen, { phase })
        // The look the message had before it left: its card keeps it until its Sent moment.
        if (phase === "sent" && seen.phase !== "sent") next.lastLook = statusOf(seen)
        if (launches) next.launchedAt = at
        return next
    }
    // A countdown waits while its pill is held, or while the quit question shows. The engine
    // hears of a change only while the send counts down: after its window a hold means nothing.
    function withHolds(r) {
        if (r.mode !== "now" || r.outbox < 0) return r
        if (r.phase !== "pending") return r.held ? Object.assign({}, r, { held: false }) : r
        const want = r.outbox === hoverOutbox || quitHold
        if (want === r.held) return r
        holdWanted(r.outbox, want)
        return Object.assign({}, r, { held: want })
    }
    // A send that left, or that left the Outbox while this run did not take it back, needs
    // nothing more of the flow once what shows it is done: a sent reply's card stays until it
    // retires off screen, and a send taken back elsewhere goes once its card or pill has gone.
    function over(r) {
        if (r.mode !== "now") return r.phase === "sent" || (r.phase === "undone" && !r.undoing)
        if (r.phase === "undone") return !r.undoing && (r.shown === "removed" || !r.detached)
        return r.phase === "sent" && r.shown === "delivered" && (cardless(r) || (hasCard(r) && retired(r)))
    }

    function sync() {
        const at = Date.now()
        if (records.length) {
            const seen = records.map(r => withHolds(observe(r, at)))
            if (seen.some((r, i) => r !== records[i])) {
                records = seen
                revision++
            }
            for (const r of records.filter(over)) retire(r)
        }
        publish()
        plan()
    }

    // The outputs, each set only when its value changed.
    function publish() {
        const live = records.filter(r => r.mode === "now")
        publishCover()
        const status = rowsOf(live)
        if (JSON.stringify(status) !== JSON.stringify(rowStatus)) rowStatus = status
        // A card lives as long as its send; `at` places it among the thread's messages.
        const out = {}
        for (const r of live.filter(hasCard)) {
            if (!out[r.thread]) out[r.thread] = []
            out[r.thread].push({ kind: "outgoing", key: "o" + r.outbox, messageId: -(r.outbox + 1), at: r.launchedAt })
        }
        if (JSON.stringify(out) !== JSON.stringify(outgoing)) outgoing = out
        askPreviews()
    }
    // A reply's thread shows the strongest status of its sends: not sent, sending, queued, then
    // the countdown that ends first. A countdown taken back keeps its clock, with the seconds it
    // showed, until the stage fades it out after Undo's press (shown "unfolding").
    function rowsOf(live) {
        const rank = { notSent: 4, sending: 3, queued: 2, countdown: 1 }
        const names = { pending: "countdown", sending: "sending", queued: "queued", failed: "notSent" }
        const out = {}
        for (const r of live) {
            const back = target(r) === "unfolding" && r.shown === "pending"
            const status = back ? "countdown" : names[target(r)]
            if (!status || !isReply(r.kind) || r.thread < 0 || r.phase === "submitting") continue
            const item = status !== "countdown" ? { status }
                : { status, seconds: r.phase === "pending" ? secondsLeft(r) : back ? rowStatus[r.thread]?.seconds ?? null : null }
            const old = out[r.thread]
            const sooner = old?.status === "countdown" && status === "countdown" && (item.seconds ?? 0) < (old.seconds ?? 0)
            if (!old || rank[status] > rank[old.status] || sooner) out[r.thread] = item
        }
        return out
    }

    // The next time a phase changes with no event: a countdown's end, or the end of an offline
    // probe. A countdown that runs ticks on each of its seconds; the tick changes no record.
    function plan() {
        const at = Date.now()
        let edge = Infinity
        let tick = Infinity
        for (const r of records) {
            if (r.mode !== "now" || r.outbox < 0) continue
            if (r.phase === "pending" && r.heldMs < 0) {
                edge = Math.min(edge, r.deadline)
                const left = Math.max(0, r.deadline - at)
                tick = Math.min(tick, left - (Math.ceil(left / 1000) - 1) * 1000)
            }
            if (r.rowState === "sending" && r.phase === "queued") edge = Math.min(edge, r.sendingSince + offlineProbe)
        }
        if (edge < Infinity) {
            edges.interval = Math.max(1, edge - at + 1)
            edges.restart()
        } else {
            edges.stop()
        }
        if (tick < Infinity) {
            ticks.interval = Math.max(16, tick)
            ticks.restart()
        } else {
            ticks.stop()
        }
    }
    Timer { id: edges; onTriggered: tracker.sync() }
    Timer {
        id: ticks
        onTriggered: {
            tracker.publish()
            tracker.plan()
        }
    }

    // Your replies on their way in the list (ThreadListModel.setSending), from their launch: each
    // one's thread shows as the store will list it once the reply's copy is in. An entry stays
    // after its record went, until the list says that the store lists the thread so
    // (listConverged), a day at most: the copy keeps the preview and files that left, so the row
    // does not change when the sync brings it.
    property string listSending: "[]"
    // By Outbox id: { entry, at, known } (at: its launch, ms; known: the preview that left is in),
    // kept past their records.
    property var listKept: ({})
    // By Outbox id: the preview and files of what left, from the reader's parse of the bytes the
    // send built ({ snippet, files }); the parses asked for; the entries the list is done with.
    property var listParts: ({})
    property var listAsked: ({})
    property var listDone: ({})
    readonly property int listLife: 24 * 60 * 60 * 1000
    // A launched reply waits this long at most for the preview that left (asked for at the ack,
    // so it is in by then unless Undo send is off): its row moves once, with that preview.
    readonly property int listWait: 400
    // The reader is to parse what left (ThreadReader.previewOutbox).
    signal listPreviewWanted(real outbox)

    Connections {
        target: tracker
        function onRecordsChanged() { tracker.listSync() }
        function onDoneChanged() { tracker.listSync() }
    }
    Timer {
        id: listTimer
        onTriggered: tracker.listSync()
    }
    // A reply of this account that launched, once the stage showed its launch: the list moves its
    // thread with the motion the stage asked for.
    function listed(r) {
        return (r.reply >= 0 || r.replyTo >= 0) && r.thread >= 0 && r.launchedAt > 0 && !listDone[r.outbox]
            && !["submitting", "pending"].includes(r.shown)
    }
    // The preview and files of what `r` left with, from the reader's parse of the bytes the send
    // built: the copy gets the same preview. Null until the parse is in.
    function partsOf(r) {
        const view = r.preview?.view ?? null
        return listParts[r.outbox] ?? (view ? { snippet: view.snippet ?? "", files: (view.attachments ?? []).length > 0 } : null)
    }
    // What the list shows of the launched reply `r`. Its date is its launch until it left, then the
    // Date it left with: a new try does not move its row. The launch is on the clock the list
    // shows (the demo's own, as the engine dates the demo's mail).
    function listEntry(r) {
        const parts = partsOf(r)
        const outcome = done.find(o => o.id === r.outbox) ?? null
        return {
            thread: r.thread, account: r.account,
            date: r.phase === "sent" && r.sentDate > 0 ? r.sentDate : Math.floor((Format.now ?? r.launchedAt) / 1000),
            snippet: parts?.snippet ?? "",
            files: parts ? parts.files : (r.state.attachments ?? []).length > 0,
            messageId: r.messageId || (outcome?.messageId ?? ""),
            draftKey: r.draftId
        }
    }
    function listSync() {
        const at = Date.now()
        const kept = Object.assign({}, listKept)
        const asked = []
        for (const r of records) {
            if (r.outbox < 0 || r.mode !== "now" || !isReply(r.kind)) continue
            // Taken back, refused, or its account went: the thread's row is the store's again.
            if (r.phase === "undone" || r.phase === "refused") {
                delete kept[r.outbox]
                continue
            }
            if (!partsOf(r) && !listAsked[r.outbox]) asked.push(r.outbox)
            if (listed(r)) kept[r.outbox] = { entry: listEntry(r), at: r.launchedAt, known: !!partsOf(r) }
        }
        let next = Infinity
        const shown = []
        for (const id of Object.keys(kept)) {
            const outcome = done.find(o => o.id === Number(id))
            // The list is done with it, it is a day old, or the sync put its copy in another
            // thread: the thread's row is the store's again.
            if (listDone[id] || at - kept[id].at >= listLife || outcome?.how === "undone"
                    || (outcome?.copy && outcome.copy.thread !== kept[id].entry.thread)) {
                delete kept[id]
                continue
            }
            // The parse can come after the record went.
            const parts = listParts[id]
            if (parts && !kept[id].known)
                kept[id] = { entry: Object.assign({}, kept[id].entry, parts), at: kept[id].at, known: true }
            if (kept[id].known || at - kept[id].at >= listWait) shown.push(kept[id].entry)
            else next = Math.min(next, kept[id].at + listWait)
            next = Math.min(next, kept[id].at + listLife)
        }
        const live = new Set(records.map(r => String(r.outbox)))
        const keep = map => {
            const out = {}
            for (const id of Object.keys(map)) if (kept[id] || live.has(id)) out[id] = map[id]
            return Object.keys(out).length === Object.keys(map).length ? map : out
        }
        listParts = keep(listParts)
        listDone = keep(listDone)
        if (asked.length) {
            const more = {}
            for (const id of asked) more[id] = true
            listAsked = Object.assign({}, keep(listAsked), more)
        } else {
            listAsked = keep(listAsked)
        }
        if (JSON.stringify(kept) !== JSON.stringify(listKept)) listKept = kept
        const json = JSON.stringify(shown)
        if (json !== listSending) listSending = json
        if (next < Infinity) {
            listTimer.interval = Math.max(1, next - at)
            listTimer.restart()
        } else {
            listTimer.stop()
        }
        for (const id of asked) listPreviewWanted(id)
    }
    // The reader parsed what left: the list shows its preview.
    function listPreviewed(outbox, json) {
        const view = JSON.parse(json).view
        if (!view || listParts[outbox]) return
        const parts = { snippet: view.snippet ?? "", files: (view.attachments ?? []).length > 0 }
        listParts = Object.assign({}, listParts, { [outbox]: parts })
        listSync()
    }
    // The store lists `thread` as the send `messageId` shows it: its entry is no longer needed.
    function listConverged(thread, messageId) {
        const id = Object.keys(listKept).find(k => listKept[k].entry.thread === thread && listKept[k].entry.messageId === messageId)
        if (id === undefined) return
        listDone = Object.assign({}, listDone, { [id]: true })
        listSync()
    }
}
