import QtQuick
import QtQuick.Templates as T
import QtTest
import Hyperbox.Ui
import "support"

// Run by crates/app/tests/qml.rs. Menu, Dialog, CommandPalette, ShortcutSheet and ComposeSheet:
// colors per theme (bundle.css), roles, the keyboard (real key events through QtTest's TestEvent),
// focus into the overlay and back on close, and animators that move the card, not the popup.
// A step waits until the overlays of the step before have closed (their exit transitions take a
// few frames offscreen).
Item {
    id: root

    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function same(a, b) {
        return Qt.colorEqual(a, b)
    }
    function make(qml) {
        return Qt.createQmlObject("import QtQuick; import Hyperbox.Ui; " + qml, root)
    }
    // The first item under `item` (itself included) for which `pred` is true.
    function find(item, pred) {
        if (pred(item)) return item
        for (const child of item.children) {
            const found = find(child, pred)
            if (found) return found
        }
        return null
    }
    // The animators of an animation tree.
    function animators(animation) {
        if (animation.animations === undefined)
            return animation.target !== undefined && animation.duration !== undefined && animation.from !== undefined ? [animation] : []
        return Array.from(animation.animations).reduce((all, a) => all.concat(animators(a)), [])
    }

    // The PaletteItems of a palette, in order.
    function paletteItems(picker) {
        const found = []
        const walk = item => {
            if (item.iconName !== undefined && item.query !== undefined) found.push(item)
            for (const child of item.children) walk(child)
        }
        walk(picker.contentItem)
        return found
    }
    function focused() {
        return root.Window.activeFocusItem
    }
    function key(k, modifiers) {
        events.keyClick(k, modifiers ?? Qt.NoModifier, -1)
    }
    // The dimmer of the open modal popup.
    function scrim(popup) {
        return Array.from(popup.T.Overlay.overlay.children).find(c => c.color !== undefined && same(c.color, Theme.scrim))
    }

    TestEvent { id: events }

    // Where the focus is before an overlay opens; it must come back here.
    Item {
        id: home
        focus: true
    }

    property var menu
    property var log: []

    function setUp() {
        // Menu: .hb-menu is a raised popover card, radius-lg; items use the raised fills.
        for (const id of Theme.themes) {
            Theme.current = id
            const m = make(`Menu {
                MenuItem { text: "Archive"; icon.name: "archive"; kbd: "E" }
                MenuItem { text: "Forward"; forceState: "hover" }
                MenuItem { text: "Reply"; forceState: "active" }
                MenuItem { text: "Delete"; icon.name: "trash"; danger: true }
                MenuSeparator {}
            }`)
            check(same(m.background.color, Theme.surfaceRaised) && m.background.level === Theme.shadow.popover && m.background.radius === Theme.radiusLg, `${id} menu is a raised popover, radius-lg`)
            const [archive, forward, reply, del, sep] = [0, 1, 2, 3, 4].map(i => m.itemAt(i))
            check(same(archive.background.color, "transparent") && same(forward.background.color, Theme.surfaceRaisedHover) && same(reply.background.color, Theme.surfaceRaisedSelected), `${id} menu item fills: rest, hover, pressed`)
            const icon = find(archive.contentItem, i => i.name === "archive")
            const label = find(archive.contentItem, i => i.text === "Archive")
            check(same(icon.color, Theme.fgMuted) && same(label.color, Theme.fg), `${id} menu item: fg-muted icon, fg label`)
            check(same(find(del.contentItem, i => i.name === "trash").color, Theme.danger) && same(find(del.contentItem, i => i.text === "Delete").color, Theme.danger), `${id} a destructive item is danger`)
            check(find(archive.contentItem, i => i.keys === "E").keyColor === Theme.surfaceRaisedHover, `${id} menu keys use the raised key face`)
            check(same(sep.contentItem.color, Theme.line) && sep.implicitHeight === 9, `${id} separator: 1 px line with 4 px above and below`)
            m.destroy()

            // Dialog: a raised popover card, radius-xl, 420 px wide.
            const d = make(`Dialog { title: "Delete?"; body: "Gone."; confirmText: "Delete"; danger: true }`)
            check(same(d.contentItem.background.color, Theme.surfaceRaised) && d.contentItem.background.level === Theme.shadow.popover && d.contentItem.background.radius === Theme.radiusXl, `${id} dialog is a raised popover, radius-xl`)
            check(d.implicitWidth === 420, `${id} dialog is 420 px wide, got ${d.implicitWidth}`)
            d.destroy()

            // CommandPalette: a raised popover; the active item has the raised selected fill and an
            // accent bar; a disabled item is fg-subtle; a match has the highlight fill. Rows exist
            // only while the palette shows, so it opens.
            const p = make(`CommandPalette { query: "ar"; groups: [{ title: "Folders", items: [{ label: "Archive", account: 2 }, { label: "Travel", current: true }] }] }`)
            p.open()
            check(same(p.contentItem.background.color, Theme.surfaceRaised) && p.contentItem.background.level === Theme.shadow.popover && p.contentItem.background.radius === Theme.radiusXl, `${id} palette is a raised popover, radius-xl`)
            const [found, travel] = paletteItems(p)
            const bar = find(found.background, i => i.width === 2 && i.radius === 1)
            check(found.active && same(found.background.color, Theme.surfaceRaisedSelected) && same(bar.color, Theme.accentSolid), `${id} the active item: raised selected fill, accent bar`)
            check(!travel.active && same(travel.background.color, "transparent"), `${id} other items: no bar, no fill`)
            const mark = find(found.contentItem, i => i.marked === true)
            check(mark && same(mark.background.color, Theme.highlight) && mark.background.radius === 2 && same(mark.contentItem.color, Theme.fg), `${id} a match has the highlight fill`)
            check(!travel.enabled && same(find(travel.contentItem, i => i.text === "Travel").color, Theme.fgSubtle), `${id} a current folder is disabled and fg-subtle`)
            check(find(travel.contentItem, i => i.name === "check").color === Theme.fgSubtle, `${id} a current folder shows an fg-subtle check`)
            p.close()
            p.destroy()

            // ShortcutSheet: a raised popover, radius-xl, 1024 px wide with its four groups (within the
            // window); keys on the raised key face.
            // Rows exist only while the sheet shows, so it opens.
            const k = make(`ShortcutSheet {}`)
            k.open()
            check(same(k.contentItem.background.color, Theme.surfaceRaised) && k.contentItem.background.level === Theme.shadow.popover && k.implicitWidth === Math.min(1024, k.parent.width - 32), `${id} shortcut sheet is a raised popover, 1024 px wide within the window`)
            check(find(k.contentItem, i => i.keys === "Ctrl K").keyColor === Theme.surfaceRaisedHover, `${id} shortcut keys use the raised key face`)
            k.close()
            k.destroy()

            // ComposeSheet: a raised popover; chips on surface-selected, raised selected when
            // selected; an invalid one has a danger ring and danger text, and the error line.
            const c = make(`ComposeSheet { recipients: [{ name: "Dana Fikri" }, { name: "Lina" }, { name: "karim@example", invalid: true }]; selectedRecipient: 1 }`)
            check(same(c.contentItem.background.color, Theme.surfaceRaised) && c.contentItem.background.level === Theme.shadow.popover && c.contentItem.background.radius === Theme.radiusXl, `${id} composer is a raised popover, radius-xl`)
            const [dana, lina, karim] = ["Dana Fikri", "Lina", "karim@example"].map(n => find(c.contentItem, i => i.name === n && i.invalid !== undefined))
            check(same(dana.background.color, Theme.surfaceSelected) && same(lina.background.color, Theme.surfaceRaisedSelected), `${id} chips: surface-selected, raised selected when selected`)
            check(lina.showRemove && !dana.showRemove && karim.showRemove, `${id} a selected or invalid chip shows its remove button`)
            check(same(karim.background.color, "transparent") && karim.background.border.width === 1 && same(karim.background.border.color, Theme.danger) && same(find(karim.contentItem, i => i.text === "karim@example").color, Theme.danger), `${id} an invalid chip: no fill, danger ring and text`)
            const error = find(c.contentItem, i => i.text === "“karim@example” is not a valid address. Edit it or remove it to send.")
            check(error && same(error.color, Theme.danger) && error.Accessible.role === Accessible.AlertMessage, `${id} the invalid address has a danger alert line`)
            check(same(find(c.contentItem, i => i.text === "Subject" && i.style === Theme.text.row).color, Theme.fgSubtle), `${id} field labels are fg-subtle`)
            check(same(find(c.contentItem, i => i.text === "Cc" && i.style === Theme.text.caption).color, Theme.fgSubtle), `${id} Cc is fg-subtle`)
            c.destroy()

            // Inside an overlay, buttons use the raised hover and pressed fills (.hb-pop scope).
            for (const qml of [`Dialog { title: "Delete?"; confirmText: "Delete" }`, `CommandPalette {}`, `ShortcutSheet {}`, `ComposeSheet {}`]) {
                const o = make(qml)
                const raised = []
                const walk = item => {
                    if (item.hoverFill !== undefined) raised.push(same(item.hoverFill, Theme.surfaceRaisedHover) && same(item.pressedFill, Theme.surfaceRaisedSelected))
                    for (const child of item.children) walk(child)
                }
                walk(o.contentItem)
                check(raised.length > 0 && raised.every(r => r), `${id} ${qml.split(" ")[0]}: every button uses the raised fills`)
                o.destroy()
            }
        }
        Theme.current = "dark"

        // Menu items: names, keys and roles.
        menu = make(`Menu {
            MenuItem { text: "Archive"; icon.name: "archive"; kbd: "E" }
            MenuItem { text: "Forward"; kbd: "F" }
            MenuSeparator {}
            MenuItem { text: "Omar"; hint: "omar@example.com"; person: true }
        }`)
        const archive = menu.itemAt(0)
        check(archive.Accessible.role === Accessible.MenuItem && archive.Accessible.name === "Archive" && archive.Accessible.description === "E", "a menu item is a named menu item that describes its key")
        check(menu.itemAt(2).Accessible.role === Accessible.Separator, "a menu separator is a separator")
        check(menu.itemAt(3).Accessible.description === "omar@example.com", "a person's address is in the description")
        check(find(menu.itemAt(3).contentItem, i => i.name === "Omar" && i.size === 20 && i.radius === 10) !== null, "a person shows a 20 px avatar")

        // Keyboard: the menu takes the focus; Down makes the first item current (the active fill),
        // Down again the next; Return triggers it and closes the menu; the focus comes back.
        menu.itemAt(1).triggered.connect(() => log.push("forward"))
        home.forceActiveFocus()
        menu.open()
        check(focused() && focused().parent !== home && menu.activeFocus, "an open menu has the focus")
        key(Qt.Key_Down)
        check(focused() === archive && same(archive.background.color, Theme.surfaceRaisedSelected), "Down makes the first item current, with the active fill")
        key(Qt.Key_Down)
        check(focused() === menu.itemAt(1) && same(archive.background.color, "transparent"), "Down moves to the next item")
        key(Qt.Key_Return)
        check(log.join() === "forward", "Return triggers the current item, got " + log)
    }

    property var dialog

    // No overlay is open or closing.
    function allClosed() {
        return Array.from(home.T.Overlay.overlay.children).every(c => !c.visible)
    }

    StepDriver {
        id: driver
        interval: 5
        steps: [
            { what: "colors per theme, menu roles and keys", then: () => root.setUp() },
            { what: "Esc on the menu", until: () => root.allClosed(), then: () => root.step1() },
            { what: "a destructive dialog", until: () => root.allClosed(), then: () => root.step2() },
            { what: "Enter cancels a destructive dialog", until: () => root.allClosed(), then: () => root.step3() },
            { what: "Esc cancels; a non-destructive dialog opens", until: () => root.allClosed(), then: () => root.step4() },
            { what: "Enter confirms a non-destructive dialog", until: () => root.dialog.opened, then: () => root.step5() },
            { what: "the Move palette", until: () => root.allClosed(), then: () => root.step6() },
            { what: "typing in the palette", until: () => root.allClosed(), then: () => root.step7() },
            { what: "the shortcut sheet", until: () => root.allClosed(), then: () => root.step8() },
            { what: "the compose sheet keys", until: () => root.allClosed(), then: () => root.step9() },
            { what: "a draft with recipients", until: () => root.allClosed(), then: () => root.step10() },
            { what: "popups make their transitions", until: () => root.allClosed(), then: () => root.step11() },
            { what: "animators target the card", until: () => root.allClosed(), then: () => root.step12() },
        ]
    }

    function step1() {
        check(!menu.visible && focused() === home, "a triggered item closes the menu and the focus comes back")
        // Esc closes the menu.
        menu.open()
        key(Qt.Key_Escape)
    }

    function step2() {
        check(!menu.visible && focused() === home, "Esc closes the menu and the focus comes back")

        // Dialog: focus starts on Cancel, which shows it in a destructive dialog; Tab moves to the
        // confirm and stays inside; Ctrl Enter confirms.
        dialog = make(`Dialog { title: "Delete 3 threads forever?"; body: "They can’t be restored."; confirmText: "Delete forever"; danger: true }`)
        dialog.accepted.connect(() => log.push("accepted"))
        dialog.rejected.connect(() => log.push("rejected"))
        check(dialog.contentItem.Accessible.role === Accessible.AlertMessage && dialog.contentItem.Accessible.name === "Delete 3 threads forever?" && dialog.contentItem.Accessible.description === "They can’t be restored.", "a dialog is an alert named by its title, described by its body")
        log = []
        dialog.open()
        const cancel = focused()
        check(cancel && cancel.text === "Cancel", "focus starts on Cancel, got " + (cancel && cancel.text))
        check(cancel.forceState === "focus", "a destructive dialog shows the focus on Cancel")
        key(Qt.Key_Tab)
        const confirm = focused()
        check(confirm.text === "Delete forever" && confirm.variant === "danger" && confirm.Accessible.description === "Ctrl Enter", "Tab moves to the destructive confirm, which names Ctrl Enter")
        check(cancel.forceState === "", "Cancel shows no focus once it has none")
        key(Qt.Key_Return)
        check(dialog.visible && log.length === 0, "a plain Enter never confirms a destructive dialog, got " + log)
        key(Qt.Key_Tab)
        check(focused() === cancel, "Tab stays inside the dialog")
        key(Qt.Key_Return, Qt.ControlModifier)
        check(log.join() === "accepted", "Ctrl Enter confirms, got " + log)
    }

    function step3() {
        check(!dialog.visible && focused() === home, "the dialog closed and the focus came back")
        // A plain Enter cancels where the dialog put the focus; Esc cancels too.
        log = []
        dialog.open()
        check(scrim(dialog) !== undefined, "a modal dialog has the scrim")
        key(Qt.Key_Return)
        check(log.join() === "rejected", "a plain Enter on Cancel cancels, got " + log)
    }

    function step4() {
        check(!dialog.visible && focused() === home, "the focus came back after a cancel")
        log = []
        dialog.open()
        key(Qt.Key_Escape)
        check(log.join() === "rejected", "Esc cancels, got " + log)
        dialog.destroy()
        // A non-destructive dialog: no focus shows, and Enter confirms.
        dialog = make(`Dialog { title: "Sign out of Gmail?"; confirmText: "Sign out" }`)
        dialog.accepted.connect(() => log.push("accepted"))
        log = []
        dialog.open()
        check(focused().text === "Cancel" && focused().forceState === "" && !focused().visualFocus, "a non-destructive dialog starts on Cancel without showing it")
        check(find(dialog.contentItem, i => i.text === "Sign out").Accessible.description === "Enter", "a non-destructive confirm names Enter")
    }

    function step5() {
        check(dialog.contentItem.opacity === 1, "the enter animator brought the card back")
        check(scrim(dialog).opacity === 1, "the scrim faded in")
        key(Qt.Key_Enter)
        check(log.join() === "accepted", "Enter confirms a non-destructive dialog, got " + log)
    }

    property var picker

    function step6() {
        check(!dialog.visible && focused() === home, "the focus came back after a confirm")
        dialog.destroy()
        menu.destroy()

        // CommandPalette (the Move picker): it starts on the first item that can be picked; Down
        // and Up move the active item and skip the current folder; Enter picks it and closes.
        picker = make(`CommandPalette {
            prefix: "Move to"
            groups: [{ title: "Gmail", items: [{ label: "Travel", current: true }] },
                     { title: "Other accounts", items: [{ label: "Trips", account: 2 }, { label: "Trash", icon: "trash", kbd: "#" }] }]
        }`)
        picker.activated.connect(item => log.push(item.label))
        log = []
        picker.open()
        const input = focused()
        check(input === picker.input && input.Accessible.role === Accessible.ComboBox && input.Accessible.name === "Move to", "the focus is in the input, a combobox named by the prefix")
        check(picker.activeIndex === 1 && input.Accessible.description === "Trips", "it starts on the first item that can be picked, not the current folder")
        check(scrim(picker) !== undefined, "a palette has the scrim")
        const items = paletteItems(picker)
        check(items[1].Accessible.role === Accessible.ListItem && items[1].Accessible.selected && !items[2].Accessible.selected, "items are list items; the active one is selected")
        key(Qt.Key_Down)
        check(picker.activeIndex === 2 && focused() === input, "Down moves the active item; the focus stays in the input")
        key(Qt.Key_Down)
        check(picker.activeIndex === 1, "Down from the last item wraps and skips the current folder")
        key(Qt.Key_Up)
        check(picker.activeIndex === 2, "Up wraps back and skips the current folder")
        items[0].clicked()
        check(log.length === 0 && picker.visible, "a click on the current folder does nothing")
        key(Qt.Key_Return)
        check(log.join() === "Trash", "Enter picks the active item, got " + log)
    }

    function step7() {
        check(!picker.visible && focused() === home, "picking closes the palette and the focus comes back")
        // Typing goes into the query; new results start on their first item; Esc closes.
        picker.query = ""
        picker.open()
        key(Qt.Key_T)
        key(Qt.Key_R)
        check(picker.query === "tr", "typing goes into the query, got " + picker.query)
        picker.groups = [{ title: "Folders", items: [{ label: "Trips" }, { label: "Travel" }] }]
        check(picker.activeIndex === 0, "new results start on their first item")
        picker.groups = []
        check(find(picker.contentItem, i => i.text === "No matches for “tr”" && i.visible) !== null, "no results: the no-match message names the query")
        picker.loading = true
        check(find(picker.contentItem, i => i.lines !== undefined && i.visible && same(i.color, Theme.surfaceRaisedSelected)) !== null, "searching: skeleton bars in the raised selected fill")
        key(Qt.Key_Escape)
    }

    property var sheet

    function step8() {
        check(!picker.visible && focused() === home, "Esc closes the palette and the focus comes back")
        picker.destroy()

        // ShortcutSheet: the design's groups and the composer's keys; Tab reaches Close; Esc closes it.
        sheet = make(`ShortcutSheet {}`)
        check(sheet.groups.map(g => g.title + " " + g.rows.length).join() === "Navigate 14,Act 10,Write 11,Format 13", "four groups: Navigate, Act, Write, Format")
        const keys = [].concat(...sheet.groups.map(g => g.rows)).map(r => r[0] + " " + r[1])
        for (const want of ["Next / previous J K", "Go to account 1–9 G 1–9", "Delete # Delete", "View original Ctrl U", "Reply to list Ctrl Shift L", "Send later Ctrl Shift L", "Send and archive Ctrl Alt Enter", "Bold Ctrl B", "Strikethrough Ctrl Shift X",
                            "Link Ctrl K", "Remove formatting Ctrl \\", "Quote Ctrl Shift 9", "Paste as text Ctrl Shift V"])
            check(keys.includes(want), "the sheet lists " + want)
        sheet.open()
        check(sheet.activeFocus && sheet.contentItem.Accessible.role === Accessible.Dialog && sheet.contentItem.Accessible.name === "Keyboard shortcuts", "the sheet has the focus and is a dialog named Keyboard shortcuts")
        check(scrim(sheet) !== undefined, "the sheet has the scrim")
        key(Qt.Key_Tab)
        check(focused().text === "Close" && focused().Accessible.description === "Esc", "Tab reaches the Close button, which names Esc")
        key(Qt.Key_Escape)
    }

    property var compose

    function step9() {
        check(!sheet.visible && focused() === home, "Esc closes the sheet and the focus comes back")
        sheet.destroy()

        // ComposeSheet: a new message starts in To. Typing goes there; Up and Down move the active
        // suggestion and wrap; Tab accepts it and keeps the focus.
        compose = make(`ComposeSheet {}`)
        for (const name of ["sendClicked", "popOutClicked"])
            compose[name].connect(() => log.push(name))
        compose.suggestionAccepted.connect(i => log.push("suggestion " + i))
        compose.recipientRemoved.connect(i => log.push("removed " + i))
        compose.recipientEntered.connect(text => log.push("entered " + text))
        log = []
        compose.open()
        const to = compose.toInput
        check(focused() === to && to.Accessible.role === Accessible.ComboBox && to.Accessible.name === "To", "a new message starts in To, a combobox")
        check(compose.contentItem.Accessible.role === Accessible.Dialog && compose.contentItem.Accessible.name === "New message", "the composer is a dialog named New message")
        key(Qt.Key_O)
        key(Qt.Key_M)
        check(compose.recipientText === "om", "typing goes into To, got " + compose.recipientText)
        compose.suggestions = [{ label: "Omar Farouk", hint: "omar@example.com" }, { label: "Omar Said" }, { label: "Notion" }]
        check(compose.suggesting && compose.activeSuggestion === 0, "suggestions show under To, the first active")
        key(Qt.Key_Down)
        check(compose.activeSuggestion === 1 && focused() === to, "Down moves the active suggestion; the focus stays in To")
        key(Qt.Key_Up)
        key(Qt.Key_Up)
        check(compose.activeSuggestion === 2, "Up from the first wraps to the last")
        key(Qt.Key_Tab)
        check(log.join() === "suggestion 2" && !compose.suggesting && focused() === to, "Tab accepts the active suggestion and stays in To, got " + log)
        // Esc closes the list first, then the sheet.
        compose.suggestions = [{ label: "Omar Farouk" }]
        key(Qt.Key_Escape)
        check(!compose.suggesting && compose.visible, "Esc closes the suggestions and keeps the sheet")
        // A comma with no list turns the text into a recipient.
        compose.recipientText = "nour@example.com"
        log = []
        key(Qt.Key_Comma)
        check(log.join() === "entered nour@example.com", "a comma enters the typed address, got " + log)
        // Backspace in the empty field selects the last recipient, then removes it.
        compose.recipientText = ""
        compose.recipients = [{ name: "Dana Fikri" }, { name: "karim@example", invalid: true }]
        log = []
        key(Qt.Key_Backspace)
        check(compose.selectedRecipient === 1 && log.length === 0, "the first Backspace selects the last recipient")
        key(Qt.Key_Backspace)
        check(log.join() === "removed 1" && compose.selectedRecipient === -1, "the second Backspace removes it, got " + log)
        // Ctrl Enter: an invalid recipient is selected instead of sending; then it sends.
        log = []
        key(Qt.Key_Return, Qt.ControlModifier)
        check(log.length === 0 && compose.selectedRecipient === 1 && focused() === to, "Ctrl Enter selects the invalid recipient instead of sending")
        compose.recipients = [{ name: "Dana Fikri" }]
        key(Qt.Key_Return, Qt.ControlModifier)
        key(Qt.Key_Return, Qt.ControlModifier | Qt.ShiftModifier)
        check(log.join() === "sendClicked,popOutClicked", "Ctrl Enter sends, Ctrl Shift Enter pops out, got " + log)
        // Tab order: To, Cc, Bcc, Subject, the body, then the footer.
        const order = []
        for (let i = 0; i < 5; i++) {
            key(Qt.Key_Tab)
            order.push(focused().Accessible.name)
        }
        check(order.join() === "Add Cc,Add Bcc,Subject,Message,Attach files", "Tab order, got " + order)
        check(focused().visualFocus, "Tab shows the focus")
        key(Qt.Key_Escape)
    }

    function step10() {
        check(!compose.visible && focused() === home, "Esc closes the sheet (the draft stays) and the focus comes back")
        compose.destroy()
        // A draft with recipients starts at the end of its text.
        compose = make(`ComposeSheet { recipients: [{ name: "Lina Haddad" }]; body: "<p>Hi Lina,</p>" }`)
        compose.open()
        check(focused() === compose.bodyEditor && compose.bodyEditor.cursorPosition === compose.bodyEditor.length, "a draft with recipients starts at the end of the body")
        check(compose.bodyEditor.Accessible.role === Accessible.EditableText && compose.bodyEditor.Accessible.name === "Message", "the body is an editable text named Message")
        compose.close()
    }

    property var transitionChecks: []

    function step11() {
        check(!compose.visible && focused() === home, "close() gives the focus back")
        compose.destroy()
        // A popup makes its transitions when it first opens and closes.
        for (const qml of [`Menu {}`, `Dialog {}`, `CommandPalette {}`, `ShortcutSheet {}`, `ComposeSheet {}`]) {
            const o = make(qml)
            o.open()
            o.close()
            transitionChecks.push(o)
        }
    }

    // Every animator in an enter or exit transition targets an Item of the popup (its card, or the
    // menu's card and list): one with no target gets the Popup, which is not an Item, and does
    // nothing.
    function step12() {
        for (const o of transitionChecks) {
            const parts = [o.contentItem, o.background].filter(i => i)
            for (const name of ["enter", "exit"]) {
                const list = animators(o[name])
                check(list.length > 0 && list.every(a => parts.includes(a.target)), `${o} ${name}: every animator targets the card, got ${list.map(a => a.target)}`)
            }
            o.destroy()
        }
    }
}
