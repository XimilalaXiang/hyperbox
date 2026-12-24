import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"
import "../../../ui/tests/support/reveal.js" as Scroll

// Run by crates/app/tests/qml.rs. Settings › Keyboard in the real window, with real clicks and
// keys: the + opens the recorder; each press is checked at once (G starts other keys, Ctrl K is
// refused and runs nothing, nor does Ctrl , which would close Settings); Esc ends the recording
// and the focus goes to the row; Enter on the row opens it again, Enter keeps G then U and the
// focus stays on the row; the × of Archive's Y removes it and the toast's Undo puts it back; Y on
// Delete offers Move it here, which moves it; Cancel ends a recording; the keyboard button
// searches by pressed keys, and Clear search keeps a key that found nothing waiting; Reset all
// asks, removes every key of one's own, and Undo brings them back. The preset: the arrows and Enter
// pick Superhuman; a key of one's own that it needs is listed first, Cancel changes nothing, Switch
// sets it aside, and Undo puts both back. Gmail is the third: its names fit in the row, also in the
// narrowest window with the larger text.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property string demo: JSON.stringify([
        { action: "app.commandPalette", keys: "Ctrl+P" }, { action: "mail.archive", keys: "Y" },
        { action: "mail.goStarred", keys: "G,G" }, { action: "mail.star", keys: "Ctrl+S" }])

    function check(ok, what) { if (!ok) driver.fail(what) }
    function findBy(item, match) {
        for (const c of item.children) {
            if (c.visible && match(c)) return c
            const found = findBy(c, match)
            if (found) return found
        }
        return null
    }
    function button(item, text) {
        return findBy(item, c => c.clicked !== undefined && (c.text === text || c.Accessible.name === text))
    }
    function click(item) {
        check(item !== null && item !== undefined, "a control to click")
        if (!item) return
        Scroll.reveal(item)
        events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function key(k, modifiers = Qt.NoModifier) { events.keyClick(k, modifiers, -1) }
    function hints(action) { return JSON.stringify(Keymap.hints(action)) }
    function row(action) { return test.page.rowFor[action] }
    function inView(item) {
        const flick = test.pages.keyboardPage.flickable
        const y = item.mapToItem(flick, 0, 0).y
        return y >= 0 && y + item.height <= flick.height
    }
    // The × of a key of one's own on a row.
    function removeX(action, keys) {
        return findBy(row(action), c => c.isPart === true && c.keysText === keys)?.removeButton ?? null
    }
    // The preset's control is inside its row, with its whole name.
    function presetFits() {
        const trigger = page.presetControl.trigger
        const row = findBy(page, c => c.title === "Preset" && c.stacked !== undefined)
        const right = trigger.mapToItem(row, trigger.width, 0).x
        if (right > row.width - 16) return "the control ends at " + right + " in a row of " + row.width
        const name = findBy(trigger, c => c.text === Keymap.presets.find(p => p.id === Keymap.preset).name)
        if (name.truncated) return name.text + " has " + name.width + " of " + name.implicitWidth
        return ""
    }
    // What the dialog and the card both say.
    readonly property string asideText: "Command palette (app): Pop out uses this key."
    readonly property bool presetsOpen: page?.presetControl.list?.opened ?? false
    readonly property bool presetsClosed: page !== null && !page.presetControl.list?.visible && page.presetControl.trigger.activeFocus
    function presetOption(id) { return findBy(page.presetControl.list.contentItem, c => c.modelData?.value === id) }
    function line(action) { return row(action).words.recorderLine(row(action).recorder.status, action, row(action).recorder.presses) }
    TestEvent { id: events }

    Main { id: main; width: 1280; height: 900 }

    readonly property var shell: main.contentItem.children[0].children.find(c => c.item && c.item.compose)?.item ?? null
    readonly property var settings: main.contentItem.children[0].children.find(c => c.item && c.item.removeDialog)?.item ?? null
    readonly property var pages: settings?.pages ?? null
    readonly property var page: pages ? findBy(pages.keyboardPage, c => c.recordingAction !== undefined && c.rowFor !== undefined) : null

    StepDriver {
        id: driver
        windows: [main]
        timeout: 4000
        steps: [
            { what: "the inbox loads", until: () => test.shell !== null && main.visible && JSON.parse(MailService.accountsJson).length > 0,
              then: () => {
                  KeymapEngine.load(false, "", test.demo)
                  main.openSettingsSection(qsTr("Keyboard"))
              } },
            { what: "the Keyboard page shows its rows", until: () => test.page !== null && !!test.row("mail.toggleRead") && !test.pages.stack.busy,
              then: () => {
                  check(test.hints("mail.archive") === '["E","Y"]', "Archive has E and Y, got " + test.hints("mail.archive"))
                  check(test.removeX("mail.archive", "Y") !== null, "Y on Archive has its ×")
                  check(findBy(test.row("mail.archive"), c => c.isPart === true && c.keysText === "E")?.removeButton.visible === false,
                        "a built-in key has no ×")
                  check(test.row("mail.toggleRead").recorder === null, "a row makes its recorder only when it records")
              } },
            // A new page's rows can settle over a few frames on a loaded runner: scroll to the +
            // until it stays in view, then click it.
            { what: "the + is in view", until: () => { Scroll.reveal(test.row("mail.toggleRead").plus); return test.inView(test.row("mail.toggleRead").plus) },
              then: () => test.click(test.row("mail.toggleRead").plus) },
            { what: "the + opens the recorder", until: () => test.page.recordingAction === "mail.toggleRead" && test.row("mail.toggleRead").recorder.activeFocus,
              then: () => {
                  check(test.line("mail.toggleRead").text.startsWith("Press the keys"), "the open line, got " + test.line("mail.toggleRead").text)
                  test.key(Qt.Key_G)
              } },
            { what: "G starts other keys and stays", until: () => test.row("mail.toggleRead").recorder.presses.length === 1,
              then: () => {
                  check(test.row("mail.toggleRead").recorder.status.kind === "prefix", "the prefix state, got " + test.row("mail.toggleRead").recorder.status.kind)
                  check(test.line("mail.toggleRead").text.includes("starts other keys"), "the prefix line, got " + test.line("mail.toggleRead").text)
                  test.key(Qt.Key_Backspace)
                  test.key(Qt.Key_K, Qt.ControlModifier)
              } },
            { what: "Ctrl K is refused and opens no palette", until: () => test.row("mail.toggleRead").recorder.status.kind === "refused",
              then: () => {
                  const status = test.row("mail.toggleRead").recorder.status
                  check(status.check.clashes[0].action === "app.commandPalette", "it names the command palette")
                  check(test.row("mail.toggleRead").recorder.presses.length === 0, "the field clears")
                  check(test.line("mail.toggleRead").tone === "danger", "a refusal's tone")
                  check(test.row("mail.toggleRead").recorder.activeFocus, "the recorder keeps the keys")
                  test.key(Qt.Key_Comma, Qt.ControlModifier)
              } },
            { what: "Ctrl , does not close Settings", until: () => test.row("mail.toggleRead").recorder.status.kind === "refused",
              then: () => {
                  check(test.settings.visible && test.page.recordingAction === "mail.toggleRead", "Settings stays and records")
                  test.key(Qt.Key_Tab)
              } },
            { what: "Tab is refused and keeps the focus", until: () => test.row("mail.toggleRead").recorder.status.kind === "tab",
              then: () => {
                  check(test.row("mail.toggleRead").recorder.activeFocus, "Tab did not move the focus")
                  check(test.line("mail.toggleRead").text.includes("moves between controls"), "the Tab line, got " + test.line("mail.toggleRead").text)
                  test.key(Qt.Key_Escape)
              } },
            { what: "Esc ends the recording, the focus on the row", until: () => test.page.recordingAction === "",
              then: () => {
                  check(test.settings.visible, "Esc did not close Settings")
                  check(test.row("mail.toggleRead").activeFocus && test.row("mail.toggleRead").visualFocus, "the row has the visible focus")
                  test.key(Qt.Key_Return)
              } },
            { what: "Enter on the row opens the recorder", until: () => test.page.recordingAction === "mail.toggleRead" && test.row("mail.toggleRead").recorder.activeFocus,
              then: () => {
                  test.key(Qt.Key_G)
                  test.key(Qt.Key_U)
              } },
            { what: "G then U can be kept", until: () => test.row("mail.toggleRead").recorder.presses.length === 2,
              then: () => {
                  check(test.line("mail.toggleRead").text.includes("keeps"), "the keep line, got " + test.line("mail.toggleRead").text)
                  test.key(Qt.Key_Return)
              } },
            { what: "Enter keeps the key; the focus is on the row", until: () => test.hints("mail.toggleRead") === '["U","G U"]' && test.page.recordingAction === "",
              then: () => check(test.row("mail.toggleRead").activeFocus, "the row has the focus, not a ×") },
            { what: "the new key has its ×", until: () => test.removeX("mail.toggleRead", "G,U") !== null,
              then: () => test.click(test.removeX("mail.archive", "Y")) },
            { what: "the × removes Y with a toast", until: () => test.hints("mail.archive") === '["E"]' && test.page.toast.opened,
              then: () => {
                  check(test.page.toast.message.includes("removed Y from Archive"), "the toast names the key, got " + test.page.toast.message)
                  test.click(test.page.toast.actionItem)
              } },
            { what: "Undo puts Y back", until: () => test.hints("mail.archive") === '["E","Y"]' && !KeymapEngine.canUndo,
              then: () => {
                  test.row("mail.delete").forceActiveFocus(Qt.TabFocusReason)
                  test.key(Qt.Key_Return)
              } },
            { what: "Delete records", until: () => test.page.recordingAction === "mail.delete" && test.row("mail.delete").recorder.activeFocus,
              then: () => test.key(Qt.Key_Y) },
            { what: "Y offers Move it here", until: () => test.row("mail.delete").recorder.status.kind === "offer",
              then: () => {
                  check(test.line("mail.delete").text.includes("already your key for Archive"), "the move line, got " + test.line("mail.delete").text)
                  test.click(test.button(test.row("mail.delete"), qsTr("Move it here")))
              } },
            { what: "Move it here moves Y", until: () => test.hints("mail.delete").includes('"Y"') && test.hints("mail.archive") === '["E"]',
              then: () => {
                  check(test.page.toast.message.includes("moved Y to Delete"), "the move toast, got " + test.page.toast.message)
                  check(test.row("mail.delete").activeFocus, "the focus goes to Delete's row")
                  test.page.record(test.row("mail.star"), false)
              } },
            // The recorder line opens with its height: Cancel shows once the line is open.
            { what: "Star records", until: () => test.page.recordingAction === "mail.star" && test.row("mail.star").recorder.activeFocus
                  && test.button(test.row("mail.star"), qsTr("Cancel")) !== null,
              then: () => test.click(test.button(test.row("mail.star"), qsTr("Cancel"))) },
            { what: "Cancel ends it", until: () => test.page.recordingAction === "",
              then: () => test.click(test.button(test.page.search, qsTr("Search by keys"))) },
            { what: "the keyboard button starts a key search", until: () => test.page.keySearch && test.page.searchRecorder.activeFocus,
              then: () => test.key(Qt.Key_M, Qt.ControlModifier | Qt.ShiftModifier) },
            { what: "a key no action has finds nothing", until: () => test.page.shownCount === 0,
              then: () => test.click(test.button(test.page, qsTr("Clear search"))) },
            { what: "Clear search keeps the key waiting", until: () => !test.page.keySearch && test.page.waiting.length === 1,
              then: () => {
                  check(test.page.search.input.activeFocus, "the focus is in the search field")
                  test.key(Qt.Key_Escape)
              } },
            { what: "Esc clears the waiting key", until: () => test.page.waiting.length === 0,
              then: () => {
                  check(test.settings.visible, "Esc did not close Settings")
                  test.click(test.button(test.pages.keyboardPage, qsTr("Reset all")))
              } },
            { what: "Reset all asks", until: () => test.page.resetDialog.opened,
              then: () => test.click(test.button(test.page.resetDialog.contentItem, qsTr("Remove 5 keys"))) },
            { what: "every key of one's own goes", until: () => test.page.ownCount === 0 && test.page.toast.opened && !test.page.resetDialog.visible,
              then: () => {
                  check(test.page.toast.message === "Hyperbox removed 5 keys of your own", "the reset toast, got " + test.page.toast.message)
                  test.click(test.page.toast.actionItem)
              } },
            // A toast that still fades out does not open again for a new act: wait until it is gone.
            { what: "Undo brings them back", until: () => test.page.ownCount === 5 && !test.page.toast.visible,
              then: () => {
                  check(test.hints("mail.goStarred") === '["G S","G G"]', "Go to Starred has its key again")
                  // With no key it needs, the preset changes at once: G E is its Go to Archive too.
                  check(Keymap.add("mail.goArchive", "G,E").ok, "a key of one's own that Superhuman has for the same action")
                  // macOS moves Tab to a button only with its own keyboard navigation on.
                  check(test.page.presetControl.trigger.activeFocusOnTab, "Tab can reach the preset")
                  test.page.presetControl.trigger.forceActiveFocus(Qt.TabFocusReason)
                  test.key(Qt.Key_Down)
              } },
            { what: "an arrow opens the presets", until: () => test.presetsOpen,
              then: () => {
                  test.key(Qt.Key_Down)
                  check(test.page.presetControl.list.currentIndex === 1, "an arrow moves to Superhuman")
                  check(Keymap.preset === "hyperbox", "and picks nothing")
                  test.key(Qt.Key_Escape)
              } },
            { what: "Esc closes them", until: () => test.presetsClosed,
              then: () => {
                  check(Keymap.preset === "hyperbox", "with no change")
                  check(test.settings.visible, "and Settings stays")
                  test.key(Qt.Key_Return)
              } },
            { what: "Enter opens them", until: () => test.presetsOpen,
              then: () => {
                  test.key(Qt.Key_Down)
                  test.key(Qt.Key_Return)
              } },
            { what: "Enter picks Superhuman, with a toast", until: () => Keymap.preset === "superhuman" && test.page.toast.opened,
              then: () => {
                  check(!test.page.presetDialog.visible, "nothing to ask")
                  check(test.page.toast.message === "Hyperbox switched to the Superhuman keys", "the toast, got " + test.page.toast.message)
                  check(test.hints("compose.popOut") === '["Ctrl Shift P"]', "Pop out has Superhuman's key, got " + test.hints("compose.popOut"))
                  check(test.page.ownCount === 6, "every key of one's own stays, got " + test.page.ownCount)
                  check(test.page.problems.length === 0 && !test.page.problemsCard.visible, "no card: each of them works")
                  check(test.page.resetList.some(l => l.text === "Go to Archive" && l.presses.join(" ") === "G E"), "Reset all lists the one that is built in now")
                  check(test.row("mail.goArchive").caption === "⟦G‖E⟧ is also a key of your own.", "so does its row, got " + test.row("mail.goArchive").caption)
                  check(test.row("mail.goSent").caption === "", "a built-in key has no such note, got " + test.row("mail.goSent").caption)
                  const longer = { reason: "clash", action: "mail.star", presses: ["G", "E", "X"],
                                   clash: { kind: "prefix", shorter: false, builtIn: true, action: "mail.goArchive", presses: ["G", "E"] } }
                  check(test.page.words.problemLine(longer).text === "Star (mail): ⟦G‖E⟧ runs Go to Archive first.", "a longer key, got " + test.page.words.problemLine(longer).text)
                  test.click(test.page.toast.actionItem)
              } },
            { what: "Undo takes the preset back", until: () => Keymap.preset === "hyperbox" && test.presetsClosed && !test.page.toast.visible,
              then: () => {
                  check(Keymap.add("app.commandPalette", "Ctrl+Shift+P").ok, "a key that Superhuman's Pop out needs")
                  check(!test.row("mail.goArchive").caption.includes("also"), "with the Hyperbox keys the row shows it as Yours")
                  test.key(Qt.Key_Return)
              } },
            { what: "the presets open for a clash", until: () => test.presetsOpen,
              then: () => {
                  for (const k of [Qt.Key_Down, Qt.Key_Down, Qt.Key_Up]) {
                      test.key(k)
                      check(!test.page.presetDialog.visible, "the arrows ask nothing")
                  }
                  check(test.page.presetControl.list.currentIndex === 1, "they are on Superhuman")
                  test.key(Qt.Key_Return)
              } },
            { what: "a clash asks first", until: () => test.page.presetDialog.opened,
              then: () => {
                  check(Keymap.preset === "hyperbox", "nothing changed yet")
                  check(!test.settings.canNavigateBack, "Back does not leave the page while the dialog asks")
                  const dialog = test.page.presetDialog
                  check(dialog.title === "Switch to the Superhuman keys?", "the title, got " + dialog.title)
                  check(test.findBy(dialog.contentItem, c => c.text === test.asideText) !== null, "it names the key's action and what takes it")
                  test.key(Qt.Key_Escape)
              } },
            { what: "Esc changes nothing", until: () => !test.page.presetDialog.visible && test.presetsClosed,
              then: () => {
                  check(Keymap.preset === "hyperbox" && test.page.ownCount === 7, "the preset and the keys are as before")
                  check(test.settings.visible, "Esc did not close Settings")
                  test.click(test.page.presetControl.trigger)
              } },
            { what: "a click opens the presets", until: () => test.presetsOpen,
              then: () => test.click(test.presetOption("superhuman")) },
            { what: "it asks again", until: () => test.page.presetDialog.opened,
              then: () => test.click(test.button(test.page.presetDialog.contentItem, qsTr("Switch"))) },
            { what: "Switch sets the key aside", until: () => Keymap.preset === "superhuman" && test.page.toast.opened && !test.page.presetDialog.visible,
              then: () => {
                  check(test.page.toast.message === "Hyperbox switched to the Superhuman keys and set 1 key aside", "the toast, got " + test.page.toast.message)
                  check(test.page.ownCount === 6 && test.page.problems.length === 1 && test.page.problemsCard.visible, "the card lists it, and no other")
                  check(test.findBy(test.page.problemsCard, c => c.text === "1 of your keys is set aside") !== null, "its title")
                  check(test.findBy(test.page.problemsCard, c => c.text === test.asideText) !== null, "it says what the dialog said")
                  const reset = test.page.resetDialog
                  check(reset.title === "Remove your 6 keys and the 1 that is set aside?", "so does Reset all, got " + reset.title)
                  check(test.page.resetList.some(l => l.text === "Command palette (set aside)"), "and its list")
                  check(KeymapEngine.saved.includes("Ctrl+Shift+P"), "it stays saved")
                  test.click(test.page.toast.actionItem)
              } },
            { what: "Undo puts back the preset and the key", until: () => Keymap.preset === "hyperbox" && test.page.ownCount === 7 && !test.page.toast.visible,
              then: () => {
                  check(test.page.problems.length === 0, "no key is aside")
                  Keymap.setPreset("superhuman")
                  test.page.removeProblem(0)
              } },
            { what: "the toast says that the removed key was set aside", until: () => test.page.toast.opened && test.page.problems.length === 0,
              then: () => {
                  check(/^Hyperbox removed .+, a key that was set aside$/.test(test.page.toast.message), "the toast, got " + test.page.toast.message)
                  check(!KeymapEngine.saved.includes("Ctrl+Shift+P"), "it is gone")
                  check(Keymap.add("mail.star", "A").ok, "a key that Gmail's Reply all needs")
              } },
            { what: "the old toast is gone", until: () => { test.page.toast.close(); return !test.page.toast.visible },
              then: () => {
                  check(test.presetFits() === "", "the preset fits, but " + test.presetFits())
                  test.click(test.page.presetControl.trigger)
              } },
            { what: "Gmail is in the list", until: () => test.presetsOpen,
              then: () => test.click(test.presetOption("gmail")) },
            { what: "Gmail asks about its own clash", until: () => test.page.presetDialog.opened,
              then: () => {
                  const dialog = test.page.presetDialog
                  check(dialog.title === "Switch to the Gmail keys?", "the title, got " + dialog.title)
                  check(test.findBy(dialog.contentItem, c => c.text === "Star (mail): Reply all uses this key.") !== null, "it names what takes A")
                  test.click(test.button(dialog.contentItem, qsTr("Switch")))
              } },
            { what: "Switch takes Gmail's keys", until: () => Keymap.preset === "gmail" && test.page.toast.opened && !test.page.presetDialog.visible,
              then: () => {
                  check(test.page.toast.message === "Hyperbox switched to the Gmail keys and set 1 key aside", "the toast, got " + test.page.toast.message)
                  check(test.hints("mail.selectAll") === '["* A","Ctrl A"]', "Select all has Gmail's key, got " + test.hints("mail.selectAll"))
                  test.page.resetAll()
                  check(Keymap.preset === "gmail" && KeymapEngine.saved === "", "Reset all keeps the preset and takes the keys of one's own")
                  main.width = main.minimumWidth
                  Theme.textScale = 1.125
              } },
            // The mail behind Settings lays itself out again too: the test ends after that.
            { what: "the narrowest window has the larger text", until: () => main.width === main.minimumWidth && test.page !== null && test.page.narrow && driver.waited > 300,
              then: () => check(test.presetFits() === "", "the preset fits there too, but " + test.presetFits()) }
        ]
    }
}
