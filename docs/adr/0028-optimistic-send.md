# 0028: Optimistic send: the engine's truth, one record per send, and a card that is your message

Date: 2026-12-16. Status: accepted. Relates to 0003 (QML component rules), 0006 (mail core architecture: the contracts), 0026 (usage analytics: Via names).

## Context
Before this, a send showed only as a toast. ComposeFlow kept the sends in plain JS maps (`pending`, `queued`, `sendOptions`, `archivedBy`) and one global `sendingKey`, and it timed the undo toast with its own clock. These defects came from it:
- The toast and the engine counted the undo window from different times, so an Undo near the end of the toast came too late for the engine.
- A late, early or lost signal changed what showed. `delivered` can come before `sent`, and a lagged event stream loses it; a Message sent with no undo window then stayed in `queued` for good.
- A second Send from another composer was dropped with no word, and a quit before the ack did not count the send.
- A hold of the countdown (the pointer on the toast) did not reach the engine after the window, and the quit question did not hold the countdown at all.
- The maps changed in place and sent no change signal, so no binding could follow them.

The approved design (v13, canvas `SendStates`) shows the person's own message at once: the composer folds into a pill that counts down, and the pill rises into an outgoing card at the end of the thread (a reply) or carries the send to Sent (a new message). This ADR records what stays true in the code for that design.

## Decision

### 1. The engine is the only truth
- An Outbox row (queued, sending or failed) carries its Message-ID, the local Message it answers, its undo window, its deadline (`sendAtMs`, Unix ms), the rest of a held window (`heldMs`) and the Date header of its last try. No field changes with time: only the engine moves the deadline (a hold, a resume, a claim, a reschedule, Send now). A read of an Outbox that did not change is equal to the last one, and QML hears of nothing.
- How each Message of this run left the Outbox (sent with its Date, or undone) is an outcome. It is recorded in the same store call that removes or claims the row, under the one store lock, and one call reads the rows and the outcomes. The bridge sets `outboxDoneJson` before `outboxJson` in the same step, so QML never sees a row go with no outcome. The engine keeps the newest 64 outcomes of the last day.
- Each send carries its own undo window: the person's setting plus the fold of its composer (940 ms for the reply box and the sheet, 470 ms at reduced motion, none for a compose window), so the countdown lands with the whole time the person chose. With Undo send off it is 0. The global window stays the setting, which only invitation answers read.
- Nothing that only the app expects goes into the store or the queue file. The one new stored data is a cache: the preview and the attachment list of the bytes that left (`sent_parts`), so the server's copy shows what the person sent.
- The engine's clock is the system's wall clock, the same as QML's `Date.now()`: a deadline needs no conversion. Only the Date header of the demo's mail differs: the demo shows its mail and its clock at a fixed time (`DEMO_NOW`), and what the person sends there is dated then too (`Engine::date_mail_at`); its deadlines stay on wall time.

### 2. One record per send (`SendTracker`)
- ComposeFlow makes a record for each send, Send later too, before it asks the engine. The record holds the composition as sent, its slot (the app's toast or a compose window's), its undo window, and what the engine said of it. A composition on its way to the Outbox goes there once: the guard is per composition, not global.
- `records` is never changed in place. Each change sets a new array and counts `revision`.
- The phase of a record is a pure function of its row, its outcome, its Account's state, the record and the time. The first rule that holds wins: refused; undone (an undone outcome, the undone draft, or the Account is gone); sent (a sent outcome, or `delivered`); submitting (no ack, or no row seen yet); sent again for a row seen once that is gone with no outcome left; failed; sending (offline, a try that shows Sending for less than 400 ms is a probe and shows as queued); pending (in its undo window, or held); then, past the window, auth (the Account waits for a sign-in), blocked (its submission is blocked), queued (offline), retrying (after a try), or overdue (waiting, with Undo send off). With Undo send off a send shows as on its way from its ack, also while its row is not listed yet: nothing counts down. The tracker reads the phase again on every change of its inputs and at each time a phase can change with no event (a deadline, the end of an offline probe). So the order in which signals come changes nothing.
- The tracker never calls the engine. The flow does, and only for the person's own action: Undo, Delete draft, Edit, and a hold of a countdown. A hold (the pointer or the focus on the pill, or the quit question) goes to the engine only while the send counts down. The quit question holds every countdown, also one that starts while it shows; Cancel, Quit anyway and Send now and quit release them, the quits before their own wait for the engine.
- The outputs that heavy bindings read (the covered ids, the outgoing cards, the list rows' status) are set only when their value changes, so an Account's sync phase rebuilds nothing. A one-second tick moves the countdown's seconds and changes no record. With no send, the tracker reads nothing and costs nothing.
- The sidebar's Outbox count leaves out the sends that show themselves (counting down or leaving). A failed or queued send stays in it. A row that came before its ack counts as one of the sends on their way, up to their number; the quit question counts those sends once.
- Undo has one entry (`ComposeFlow.undo`), with a Via name for analytics (docs/adr/0026): the pill's Undo is `toast`, Z is `shortcut`, the card's is `message_card`, the Outbox's Edit is `button`. Delete draft is no undo and counts nothing.

### 3. The outgoing card covers its copy, and retires off screen
- A same-account reply shows as its own card at the end of the thread from its launch: its own stack item, outside the thread's messages and never the reader's anchor. It acts as the person's message: keys, buttons, a reply to it, its quote. Its pending id (`-(outbox + 1)`) never reaches the store, the page heights or a saved draft that outlives the run.
- While it lives, the card covers its synced copy and the server copy of the reply's draft, also while the send is taken back, until the composer has the draft again. The copy is the message with the same Message-ID that is not a draft and not in Drafts, the Sent copy first. A server can give the copy a new Message-ID: then it is a message from the person that was not in the thread at the send and is dated within 300 s of the Date that left, the oldest such message for the oldest send.
- A thread can show in the main reader and in a window of its own. Each one is a view of the tracker: the card, what it covers and the Reply bar's wait are the same in both. The send's motion plays in the main window only; the window shows the card at its phase, and stays at its end if it was there.
- It retires only off screen, when no reader shows its thread: once its copy and the copy's body are in; once off screen when the copy landed in another thread; 24 hours after delivery. An Undo retires it when the composer has the composition back; the removal of the send or of its Account at once. Nothing is adopted in place: the next visit draws the store's copy as any card.

### 4. The thread list's virtual row
From the launch until the store's row is the same, the thread list shows the replied thread as it will be after the sync: the launch time (the sent Date once it left), the sent preview, the exact count (the mirror drafts left out), the senders and the flags. A thread outside the loaded page is put in. A newer real message wins by itself. Never in a search or in Drafts. Retries do not move the row.

### 5. The motion's geometry is an exception to ADR 0003
The send motion (`SendStage`) moves stills of the composer, the pill and the card between their places: it maps rects between items, gives stills their source rect and texture size in device pixels, and places its quads by those rects, snapped to device pixels. This is the second exception to ADR 0003's rule 1, beside a modal: hand-computed geometry only in the stage's own overlay parts, only while a step runs, and never for a real item. The layout places every real item at its final place from the first frame; the stage only draws over it. A resize, a change of the device pixel ratio, theme or motion, a hidden window, a thread change or a modal popup ends a step at once (`finish()`). Nothing shows while the main window hides: a window that shows again shows each send as it is then, with no motion.

## Why
- The countdown and the engine agree because the countdown is the engine's deadline, not a second clock.
- A record that is a pure function of the engine's facts cannot be made wrong by the order of signals; tests feed the facts in every order (`tst_SendTrackerOrder`).
- The card and the row look the same before and after the sync, so the sync changes nothing on screen, and nothing jumps.

## Consequences
- An existing test that read the maps reads the record (`tst_ReplyUnderMessage`). `heldOutbox` stays, as the tracker's.
- A toast that comes while the last one closes waits for its exit, as a confirmation waits behind an error: a popup that closes does not open again, and such a toast was lost before.
- Delete draft and Edit in the Outbox go through the one undo entry.
