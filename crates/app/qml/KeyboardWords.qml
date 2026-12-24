import QtQuick
import Hyperbox.Ui

// The words of Settings › Keyboard: each action's label and note, the groups in page order, the
// place words of the scopes, and the sentences of the recorder, the problems, the toasts and the
// reset dialog. The keymap holds ids and keys only; these are app copy.
// A key in a sentence is KeyText markup: ⟦press‖press⟧, ⟦!…⟧ for a refused key (cap()).
QtObject {
    id: words

    // "linux", "macos" or "windows" (KeymapEngine.os).
    property string os: KeymapEngine.os

    // A key as KeyText markup: its presses (["G", "U"]), refused or not.
    function cap(presses, refused = false) {
        return "⟦" + (refused ? "!" : "") + presses.join("‖") + "⟧"
    }
    function capOf(keys, refused = false) {
        return cap(Keymap.pressesOf(keys), refused)
    }
    // The modifiers that make a key stop typing text: Ctrl or Alt; on macOS Command or Control.
    readonly property string typingMods: os === "macos" ? cap(["Ctrl"]) + " " + qsTr("or") + " " + cap(["Meta"])
        : cap(["Ctrl"]) + " " + qsTr("or") + " " + cap(["Alt"])
    // A key as a sentence says it, in the platform's words ("G then U").
    function spoken(presses) {
        return presses.map(p => KeyLabel.text(p)).join(" " + qsTr("then") + " ")
    }
    // A sentence's text with the keys in words, for screen readers.
    function plain(text) {
        return text.replace(/⟦!?([^⟧]*)⟧/g, (m, keys) => spoken(keys.split("‖")))
    }

    // Each action: its label, an optional note (the row's caption) and, for an action whose control
    // claims its keys, the verb phrase of a note about a key it takes ("makes text bold").
    readonly property var table: [
        { action: "app.quit", label: qsTr("Quit") },
        { action: "app.settings", label: qsTr("Settings") },
        { action: "app.commandPalette", label: qsTr("Command palette") },
        { action: "app.goMail", label: qsTr("Go to mail") },
        { action: "app.goCalendar", label: qsTr("Go to calendar") },
        { action: "app.back", label: qsTr("Back") },
        { action: "app.forward", label: qsTr("Forward") },
        { action: "app.focusNext", label: qsTr("Move the focus to the next pane"), note: qsTr("Sidebar, list, reader, then a toast.") },
        { action: "app.focusPrevious", label: qsTr("Move the focus to the previous pane") },
        { action: "app.undo", label: qsTr("Undo"), note: qsTr("Undoes the last change while its toast shows. It works in mail, in the calendar and in a message you write, when the focus is not in a text field.") },
        { action: "app.newMessage", label: qsTr("New message"), note: qsTr("In the menu bar."), verb: qsTr("opens a new message") },
        { action: "app.minimize", label: qsTr("Minimize"), note: qsTr("In the menu bar."), verb: qsTr("minimizes the window") },
        { action: "workspace.next", label: qsTr("Next") },
        { action: "workspace.previous", label: qsTr("Previous") },
        { action: "workspace.search", label: qsTr("Search") },
        { action: "workspace.toggleSidebar", label: qsTr("Show or hide the sidebar") },
        { action: "workspace.shortcuts", label: qsTr("Keyboard shortcuts"), note: qsTr("Opens the sheet of keys.") },
        { action: "view.zoomIn", label: qsTr("Zoom in"), note: qsTr("Also in the previewer.") },
        { action: "view.zoomOut", label: qsTr("Zoom out"), note: qsTr("Also in the previewer.") },
        { action: "view.zoomReset", label: qsTr("Reset zoom"), note: qsTr("In mail and the previewer.") },
        { action: "workspace.account1", label: qsTr("Go to account %1").arg(1), note: qsTr("One row for each account place in the rail, 1 to 9.") },
        { action: "workspace.account2", label: qsTr("Go to account %1").arg(2) },
        { action: "workspace.account3", label: qsTr("Go to account %1").arg(3) },
        { action: "workspace.account4", label: qsTr("Go to account %1").arg(4) },
        { action: "workspace.account5", label: qsTr("Go to account %1").arg(5) },
        { action: "workspace.account6", label: qsTr("Go to account %1").arg(6) },
        { action: "workspace.account7", label: qsTr("Go to account %1").arg(7) },
        { action: "workspace.account8", label: qsTr("Go to account %1").arg(8) },
        { action: "workspace.account9", label: qsTr("Go to account %1").arg(9) },
        { action: "mail.open", label: qsTr("Open") },
        { action: "mail.archive", label: qsTr("Archive") },
        { action: "mail.delete", label: qsTr("Delete") },
        { action: "mail.star", label: qsTr("Star") },
        { action: "mail.toggleRead", label: qsTr("Mark as read or unread") },
        { action: "mail.move", label: qsTr("Move to folder") },
        { action: "mail.select", label: qsTr("Select") },
        { action: "mail.selectDown", label: qsTr("Select the next") },
        { action: "mail.selectUp", label: qsTr("Select the previous") },
        { action: "mail.selectAll", label: qsTr("Select all"), note: qsTr("While the list has the focus.") },
        { action: "mail.details", label: qsTr("Message details") },
        { action: "mail.viewOriginal", label: qsTr("View original") },
        { action: "mail.viewOptions", label: qsTr("View options") },
        { action: "mail.togglePane", label: qsTr("Open or close the pane"), note: qsTr("In full view, from the list to the thread and back.") },
        { action: "mail.toggleFullView", label: qsTr("Full view") },
        { action: "mail.goInbox", label: qsTr("Go to Unified Inbox") },
        { action: "mail.goStarred", label: qsTr("Go to Starred") },
        { action: "mail.goSent", label: qsTr("Go to Sent") },
        { action: "mail.goDrafts", label: qsTr("Go to Drafts") },
        { action: "mail.goArchive", label: qsTr("Go to Archive") },
        { action: "mail.compose", label: qsTr("New message") },
        { action: "mail.reply", label: qsTr("Reply") },
        { action: "mail.replyAll", label: qsTr("Reply all") },
        { action: "mail.replyList", label: qsTr("Reply to list") },
        { action: "mail.forward", label: qsTr("Forward") },
        { action: "calendar.newEvent", label: qsTr("New event") },
        { action: "calendar.today", label: qsTr("Today") },
        { action: "calendar.dayView", label: qsTr("Day") },
        { action: "calendar.weekView", label: qsTr("Week") },
        { action: "calendar.monthView", label: qsTr("Month") },
        { action: "calendar.editEvent", label: qsTr("Edit event") },
        { action: "compose.send", label: qsTr("Send") },
        { action: "compose.sendAndArchive", label: qsTr("Send and archive") },
        { action: "compose.sendLater", label: qsTr("Send later") },
        { action: "compose.popOut", label: qsTr("Pop out") },
        { action: "compose.attach", label: qsTr("Attach files") },
        { action: "compose.externalEditor", label: qsTr("Write in your text editor") },
        { action: "editor.bold", label: qsTr("Bold"), verb: qsTr("makes text bold") },
        { action: "editor.italic", label: qsTr("Italic"), verb: qsTr("makes text italic") },
        { action: "editor.underline", label: qsTr("Underline"), verb: qsTr("underlines text") },
        { action: "editor.strikethrough", label: qsTr("Strikethrough"), verb: qsTr("strikes text through") },
        { action: "editor.code", label: qsTr("Code"), verb: qsTr("makes text code") },
        { action: "editor.link", label: qsTr("Link"), verb: qsTr("opens the link editor") },
        { action: "editor.numberedList", label: qsTr("Numbered list"), verb: qsTr("starts a numbered list") },
        { action: "editor.bulletedList", label: qsTr("Bulleted list"), verb: qsTr("starts a bulleted list") },
        { action: "editor.quote", label: qsTr("Quote"), verb: qsTr("makes a quote") },
        { action: "editor.indent", label: qsTr("Increase indent"), verb: qsTr("increases the indent") },
        { action: "editor.outdent", label: qsTr("Decrease indent"), verb: qsTr("decreases the indent") },
        { action: "editor.clearFormatting", label: qsTr("Remove formatting"), verb: qsTr("removes the formatting") },
        { action: "editor.pasteAsText", label: qsTr("Paste as text"), verb: qsTr("pastes as text") },
        { action: "editor.snippets", label: qsTr("Snippets"), verb: qsTr("opens the snippets") },
        { action: "attachment.save", label: qsTr("Save"), verb: qsTr("saves the file") },
        { action: "attachment.copy", label: qsTr("Copy"), verb: qsTr("copies the file") },
        { action: "attachment.openInApp", label: qsTr("Open in another app"), verb: qsTr("opens the file in another app") },
        { action: "preview.actualSize", label: qsTr("Actual size"), note: qsTr("In the previewer."), verb: qsTr("shows the actual size") },
        { action: "preview.playPause", label: qsTr("Play or pause"), note: qsTr("In the previewer."), verb: qsTr("plays or pauses") },
        { action: "preview.fullScreen", label: qsTr("Full screen"), note: qsTr("In the previewer."), verb: qsTr("shows the file in full screen") },
        { action: "preview.saveAll", label: qsTr("Save all"), note: qsTr("In the previewer."), verb: qsTr("saves every file") },
        { action: "signature.save", label: qsTr("Save") },
        { action: "signature.askAi", label: qsTr("Ask AI") },
        { action: "signature.toggleHtml", label: qsTr("HTML view") },
        { action: "original.find", label: qsTr("Find in source") },
        { action: "original.findNext", label: qsTr("Next match") },
        { action: "original.findPrevious", label: qsTr("Previous match") },
        { action: "original.save", label: qsTr("Save as .eml") },
        { action: "original.copySource", label: qsTr("Copy source") },
        { action: "dialog.confirm", label: qsTr("Confirm a dialog"), note: qsTr("Where a plain Enter is not safe."), verb: qsTr("confirms the dialog") },
        { action: "booking.save", label: qsTr("Save booking settings") },
        { action: "booking.confirm", label: qsTr("Confirm a booking") },
    ]
    readonly property var byAction: {
        const map = {}
        for (const entry of table) map[entry.action] = entry
        return map
    }
    function label(action) { return byAction[action]?.label ?? action }
    function verb(action) { return byAction[action]?.verb ?? qsTr("runs %1").arg(label(action)) }
    function note(action) {
        // Notes with keys in them: the keys come from the keymap.
        if (action === "editor.link")
            return qsTr("Here %1 opens the link editor, not the command palette.").arg(cap(Keymap.presses("editor.link")))
        if (action === "calendar.newEvent" && os === "macos")
            return qsTr("In the calendar, the menu bar's New message takes %1 first.").arg(cap(Keymap.presses("app.newMessage")))
        return byAction[action]?.note ?? ""
    }

    // The groups in page order: heading, sub line, the word of a problem line, and the actions.
    // The group of an action is a page choice, not a scope.
    readonly property var groups: [
        { name: qsTr("App"), word: qsTr("app"), sub: qsTr("In every page, unless a row says where."),
          actions: ["app.quit", "app.settings", "app.commandPalette", "app.goMail", "app.goCalendar", "app.back", "app.forward",
                    "app.focusNext", "app.focusPrevious", "app.undo", "app.newMessage", "app.minimize"] },
        { name: qsTr("Mail and calendar"), word: qsTr("mail and calendar"), sub: qsTr("In both the mail and the calendar page."),
          actions: ["workspace.next", "workspace.previous", "workspace.search", "workspace.toggleSidebar", "workspace.shortcuts",
                    "view.zoomIn", "view.zoomOut", "view.zoomReset", "workspace.account1", "workspace.account2", "workspace.account3",
                    "workspace.account4", "workspace.account5", "workspace.account6", "workspace.account7", "workspace.account8", "workspace.account9"] },
        { name: qsTr("Mail"), word: qsTr("mail"), sub: qsTr("In the mail list and the reader."),
          actions: ["mail.open", "mail.archive", "mail.delete", "mail.star", "mail.toggleRead", "mail.move", "mail.select", "mail.selectDown",
                    "mail.selectUp", "mail.selectAll", "mail.details", "mail.viewOriginal", "mail.viewOptions", "mail.togglePane", "mail.toggleFullView", "mail.goInbox", "mail.goStarred", "mail.goSent",
                    "mail.goDrafts", "mail.goArchive", "mail.compose", "mail.reply", "mail.replyAll", "mail.replyList", "mail.forward"] },
        { name: qsTr("Calendar"), word: qsTr("calendar"), sub: "",
          actions: ["calendar.newEvent", "calendar.today", "calendar.dayView", "calendar.weekView", "calendar.monthView", "calendar.editEvent"] },
        { name: qsTr("Composer"), word: qsTr("composer"), sub: qsTr("While you write a message. One press only. A key that types text needs %1.").arg(typingMods),
          actions: ["compose.send", "compose.sendAndArchive", "compose.sendLater", "compose.popOut", "compose.attach", "compose.externalEditor"] },
        { name: qsTr("Text editor"), word: qsTr("text editor"), sub: qsTr("Formats in a message you write. One press only. A key that types text needs %1.").arg(typingMods),
          actions: ["editor.bold", "editor.italic", "editor.underline", "editor.strikethrough", "editor.code", "editor.link", "editor.numberedList",
                    "editor.bulletedList", "editor.quote", "editor.indent", "editor.outdent", "editor.clearFormatting", "editor.pasteAsText", "editor.snippets"] },
        { name: qsTr("Attachments and the previewer"), word: qsTr("attachments"), sub: qsTr("On a focused attachment, and in the previewer. One press only."),
          actions: ["attachment.save", "attachment.copy", "attachment.openInApp", "preview.actualSize", "preview.playPause", "preview.fullScreen", "preview.saveAll"] },
        { name: qsTr("Signature editor"), word: qsTr("signature editor"), sub: qsTr("A key that types text needs %1.").arg(typingMods),
          actions: ["signature.save", "signature.askAi", "signature.toggleHtml"] },
        { name: qsTr("Original message"), word: qsTr("original message"), sub: qsTr("In the window of View original. A key that types text needs %1.").arg(typingMods),
          actions: ["original.find", "original.findNext", "original.findPrevious", "original.save", "original.copySource"] },
        { name: qsTr("Dialogs and booking"), word: qsTr("dialogs and booking"), sub: qsTr("In a dialog, one press only. In a booking form, a key that types text needs %1.").arg(typingMods),
          actions: ["dialog.confirm", "booking.save", "booking.confirm"] },
    ]
    function groupOf(action) { return groups.find(g => g.actions.includes(action)) ?? null }
    // A group's sub line; the Calendar's names a key, from the keymap.
    function groupSub(group) {
        if (group.name === qsTr("Calendar"))
            return qsTr("In the calendar page. Mail and calendar never take keys at the same time, so both can use %1.").arg(cap(Keymap.presses("calendar.editEvent")))
        return group.sub
    }

    // Where an action works, as "runs <label> <place>" says it ("in mail", "in the calendar").
    function runsPlace(action) {
        const scopes = Keymap.actions[action]?.scopes ?? []
        if (scopes.includes("app")) return ""
        if (scopes.includes("mail") && scopes.includes("calendar")) return qsTr("in mail and the calendar")
        const place = {
            mail: qsTr("in mail"), calendar: qsTr("in the calendar"), compose: qsTr("in a message you write"),
            editor: qsTr("in the text editor"), attachment: qsTr("on a focused attachment or in the previewer"),
            preview: qsTr("in the previewer"), dialog: qsTr("in a dialog"), signature: qsTr("in the signature editor"),
            original: qsTr("in the window of View original"),
            booking: qsTr("in a booking form"), menuBar: qsTr("in the menu bar")
        }
        return place[scopes[0]] ?? ""
    }
    // The place of a key note, for an action whose control claims its keys.
    function notePlace(action) {
        const scopes = Keymap.actions[action]?.scopes ?? []
        if (scopes.includes("attachment")) return qsTr("on a focused attachment or in the previewer")
        if (scopes.includes("editor")) return qsTr("in the text editor")
        if (scopes.includes("preview")) return qsTr("in the previewer")
        if (scopes.includes("dialog")) return qsTr("in a dialog")
        if (scopes.includes("menuBar")) return qsTr("in the menu bar")
        return runsPlace(action)
    }
    // The places that take one press, as the one-press line names them.
    readonly property var onePressPlaces: ({
        compose: { start: qsTr("A message you write"), inner: qsTr("a message you write"), types: true },
        editor: { start: qsTr("The text editor"), inner: qsTr("the text editor"), types: true },
        attachment: { start: qsTr("An attachment"), inner: qsTr("an attachment"), types: false },
        preview: { start: qsTr("The previewer"), inner: qsTr("the previewer"), types: false },
        dialog: { start: qsTr("A dialog"), inner: qsTr("a dialog"), types: false }
    })

    // The note of a key of one's own on `action`, from the places that take it there (the shadows
    // of `KeymapEngine.clashes`); "" for none. It names the key as "your [X]".
    function ownNote(action, keys) {
        const shadows = JSON.parse(KeymapEngine.clashes(action, keys)).filter(c => c.kind === "shadow")
        if (shadows.length === 0) return ""
        const s = shadows[0]
        const key = capOf(keys)
        if (s.narrower)
            return qsTr("Your %1 %2 %3, not %4.").arg(key).arg(verb(action)).arg(notePlace(action)).arg(label(s.action))
        return qsTr("Your %1 %2 %3.").arg(key).arg(verb(s.action)).arg(notePlace(s.action))
    }

    // The note of a key of one's own that the preset has built in for the same action: its line says
    // only "Built-in", and Reset all removes it.
    function savedNote(keys) { return qsTr("%1 is also a key of your own.").arg(capOf(keys)) }

    // The recorder's line for `status` (KeyRecorder.status) on `action`: { text, tone, offer }.
    function recorderLine(status, action, presses) {
        const keys = presses.map(p => p.hint)
        const enter = cap(["Enter"])
        switch (status.kind) {
        case "open":
            return { text: qsTr("Press the keys, then %1. Up to four presses, such as %2.").arg(enter).arg(cap(["G", "U"])), tone: "info" }
        case "empty":
            return { text: qsTr("Press a key first."), tone: "info" }
        case "modifiers":
            return { text: qsTr("Press a key with %1.").arg(cap([status.hint])), tone: "info" }
        case "unknown":
            return { text: qsTr("Hyperbox cannot use this key. Press another key."), tone: "danger" }
        case "tab":
            return { text: qsTr("%1 moves between controls. Press another key.").arg(cap(status.presses, true)), tone: "danger" }
        case "backspace":
            return { text: qsTr("Backspace took %1 away. Press the next key, then %2.").arg(spoken([status.removed])).arg(enter), tone: "info" }
        case "four":
            return { text: qsTr("A key can have four presses at most. %1 keeps %2.").arg(enter).arg(cap(keys)), tone: "info" }
        case "keys":
            if (keys.length === 4)
                return { text: qsTr("A key can have four presses at most. %1 keeps %2.").arg(enter).arg(cap(keys)), tone: "info" }
            if (keys.length === 3)
                return { text: qsTr("Press one more key, or %1 to keep these keys.").arg(enter), tone: "info" }
            return { text: qsTr("%1 keeps %2.").arg(enter).arg(cap(keys)), tone: "info" }
        case "prefix": {
            const c = status.check.clashes[0]
            const next = keys.length === 1 ? qsTr("Press a second key.") : qsTr("Press a third key.")
            return { text: qsTr("%1 starts other keys, such as %2 on %3.").arg(cap(keys)).arg(cap(c.presses)).arg(label(c.action)) + " " + next, tone: "info" }
        }
        case "offer":
            return offerLine(status, keys)
        case "refused":
            return refusedLine(status.check, action, status.presses)
        }
        return { text: "", tone: "info" }
    }
    function offerLine(status, keys) {
        const clashes = status.check.clashes
        const enter = cap(["Enter"])
        const c = clashes[0]
        if (status.offer === "move")
            return { text: qsTr("%1 is already your key for %2. %3 moves it here.").arg(cap(keys)).arg(label(c.action)).arg(enter), tone: "info", offer: qsTr("Move it here") }
        if (status.offer === "replace" && c.shorter)
            return { text: qsTr("%1 starts your key %2 for %3. %4 removes that key and keeps %1 here.").arg(cap(keys)).arg(cap(c.presses)).arg(label(c.action)).arg(enter), tone: "info", offer: qsTr("Replace it") }
        if (status.offer === "replace")
            return { text: qsTr("Your key %1 for %2 blocks %3. %4 removes %1 and keeps %3 here.").arg(cap(c.presses)).arg(label(c.action)).arg(cap(keys)).arg(enter), tone: "info", offer: qsTr("Replace it") }
        const names = [...new Set(clashes.map(x => label(x.action)))]
        const list = names.length === 2 ? qsTr("%1 and %2").arg(names[0]).arg(names[1])
            : qsTr("%1 and %2").arg(names.slice(0, -1).join(", ")).arg(names[names.length - 1])
        const what = clashes.every(x => x.kind === "prefix" && x.shorter)
            ? qsTr("%1 starts your keys for %2.").arg(cap(keys)).arg(list)
            : qsTr("%1 is in your keys for %2.").arg(cap(keys)).arg(list)
        const removes = clashes.length === 2 ? qsTr("%1 removes both and keeps %2 here.") : qsTr("%1 removes them and keeps %2 here.")
        return { text: what + " " + removes.arg(enter).arg(cap(keys)), tone: "info", offer: qsTr("Replace them") }
    }
    // The sentence of a refused key: what happened, then the next step.
    function refusedLine(check, action, presses) {
        const key = cap(presses, true)
        const another = qsTr("Press another key.")
        const danger = text => ({ text, tone: "danger" })
        switch (check.reason) {
        case "reserved":
            return danger(qsTr("%1 belongs to text fields and lists.").arg(key) + " " + another)
        case "system": {
            const meta = presses.some(p => p.split(" ").includes("Meta"))
            if (os === "macos") return danger(qsTr("macOS uses %1.").arg(key) + " " + another)
            if (meta) return danger(qsTr("Your desktop keeps keys with %1, such as %2.").arg(cap(["Meta"])).arg(key) + " " + another)
            if (os === "windows") return danger(qsTr("Windows uses %1.").arg(key) + " " + another)
            return danger(qsTr("Your desktop uses %1.").arg(key) + " " + another)
        }
        case "types_text":
            return danger(qsTr("%1 types text while you write. Add %2.").arg(key).arg(typingMods))
        case "one_step_only": {
            const scopes = Keymap.actions[action]?.scopes ?? []
            const placeScope = scopes.find(s => onePressPlaces[s] !== undefined)
            const place = onePressPlaces[placeScope] ?? onePressPlaces.dialog
            const steps = scopes.some(s => onePressPlaces[s] === undefined && s !== "menuBar")
            const next = place.types ? qsTr("Press one key with %1.").arg(typingMods) : qsTr("Press one key.")
            if (steps)
                return danger(qsTr("%1 also works in %2, which takes one press, not %3.").arg(label(action)).arg(place.inner).arg(key) + " " + next)
            return danger(qsTr("%1 takes one press, not %2.").arg(place.start).arg(key) + " " + next)
        }
        case "duplicate":
            return { text: qsTr("%1 has %2 already.").arg(label(action)).arg(cap(presses)) + " " + another, tone: "info" }
        case "too_many":
            return danger(qsTr("Hyperbox keeps 512 keys of your own at most, so it cannot add %1. Remove one first.").arg(key))
        case "clash":
            return clashLine(check.clashes, action, presses)
        }
        return danger(qsTr("Hyperbox cannot use this key.") + " " + another)
    }
    function clashLine(clashes, action, presses) {
        const key = cap(presses, true)
        const another = qsTr("Press another key.")
        const danger = text => ({ text, tone: "danger" })
        const own = clashes.find(c => c.action === action)
        if (own) {
            if (!own.builtIn && !own.shorter)
                return danger(qsTr("Your key %1 for %2 blocks %3. Remove that key first.").arg(cap(own.presses)).arg(label(action)).arg(key))
            if (own.shorter)
                return danger(qsTr("%1 starts %2, a key %3 has already.").arg(key).arg(cap(own.presses)).arg(label(action)) + " " + another)
            return danger(qsTr("%1 already runs %2, so %3 cannot finish.").arg(cap(own.presses)).arg(label(action)).arg(key) + " " + another)
        }
        const builtIn = clashes.find(c => c.builtIn)
        const mine = clashes.find(c => !c.builtIn)
        const place = runsPlace(builtIn.action)
        const runs = place === "" ? qsTr("%1 runs %2").arg(key).arg(label(builtIn.action))
            : qsTr("%1 runs %2 %3").arg(key).arg(label(builtIn.action)).arg(place)
        if (mine)
            return danger(qsTr("%1, and it is your key for %2.").arg(runs).arg(label(mine.action)) + " " + another)
        if (builtIn.kind === "prefix" && !builtIn.shorter)
            return danger(qsTr("%1 cannot finish, because %2 runs %3 first. Press another first key.").arg(cap(presses)).arg(cap(builtIn.presses, true)).arg(label(builtIn.action)))
        if (builtIn.kind === "prefix")
            return danger(qsTr("%1 starts other keys, such as %2 on %3.").arg(key).arg(cap(builtIn.presses)).arg(label(builtIn.action)) + " " + another)
        return danger(runs + ". " + another)
    }

    // The name of a preset: a product's, never translated.
    function presetName(id) { return Keymap.presets.find(p => p.id === id)?.name ?? "" }

    // What the problems have in common: "aside" (a preset's key blocks each), "load" (none loaded)
    // or "mixed".
    function problemKind(problems) {
        const aside = problems.filter(p => p.aside).length
        return aside === 0 ? "load" : aside === problems.length ? "aside" : "mixed"
    }
    // A problem line (a saved key that does not work, or that a preset would set aside): { presses
    // (empty for "Unreadable"), text }.
    function problemLine(problem) {
        if (problem.reason === "unreadable")
            return { presses: [], text: qsTr("Hyperbox cannot read this saved key.") }
        if (problem.reason === "unknown_action")
            return { presses: problem.presses, text: qsTr("An action this version of Hyperbox does not have.") }
        const group = groupOf(problem.action)
        const prefix = qsTr("%1 (%2):").arg(label(problem.action)).arg(group ? group.word : "")
        const say = text => ({ presses: problem.presses, text: prefix + " " + text })
        const c = problem.clash
        switch (problem.reason) {
        case "duplicate_built_in": return say(qsTr("this is now a built-in key."))
        case "duplicate": return say(qsTr("this key is saved two times. Hyperbox uses one."))
        case "clash":
            if (c && c.kind === "prefix" && c.shorter)
                return say(qsTr("this key starts other keys, such as %1 on %2.").arg(cap(c.presses)).arg(label(c.action)))
            if (c && c.kind === "prefix")
                return say(qsTr("%1 runs %2 first.").arg(cap(c.presses)).arg(label(c.action)))
            if (c && c.builtIn) return say(qsTr("%1 uses this key.").arg(label(c.action)))
            if (c) return say(qsTr("your key for %1 uses this key.").arg(label(c.action)))
            return say(qsTr("another key uses this key."))
        case "reserved": return say(qsTr("text fields and lists now keep this key."))
        case "system": return say(qsTr("your desktop uses this key."))
        case "one_step_only": return say(qsTr("this action now takes one press."))
        case "types_text": return say(qsTr("%1 types text where you write now.").arg(cap(problem.presses)))
        case "too_many": return say(qsTr("Hyperbox keeps 512 keys of your own at most."))
        }
        // A key that does not read: never show its text as caps.
        return { presses: [], text: prefix + " " + qsTr("Hyperbox cannot read this key.") }
    }
    // What a problem's × says to a screen reader.
    function problemRemoveName(problem) {
        if (problem.reason === "unreadable") return qsTr("Remove a saved key that did not load")
        if (problem.presses.length === 0) return qsTr("Remove a key for %1 that did not load").arg(label(problem.action))
        if (problem.aside) return qsTr("Remove %1, a key that is set aside").arg(spoken(problem.presses))
        return qsTr("Remove %1, a key that did not load").arg(spoken(problem.presses))
    }
}
