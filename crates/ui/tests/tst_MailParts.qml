import QtQuick
import Hyperbox.Ui

// Run by crates/app/tests/qml.rs. The mail parts: the state colors, texts and accessible
// properties that pixels cannot prove, against the rules in the Hyperbox UI bundle.css.
Item {
    id: root

    width: 1280
    height: 800

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function same(a, b) {
        return Qt.colorEqual(a, b)
    }
    function make(qml) {
        return Qt.createQmlObject("import Hyperbox.Ui; " + qml, root)
    }
    // The first item under `item` (depth first) for which `test` is true.
    function find(item, test) {
        for (const child of item.children) {
            if (test(child)) return child
            const hit = find(child, test)
            if (hit) return hit
        }
        return null
    }
    function labelWith(item, text) {
        return find(item, c => c.text === text && c.style !== undefined)
    }

    function threadRows() {
        const row = `from: "Lina Haddad"; subject: "Flight"; snippet: "Moved"; time: "09:41"; width: 420`
        for (const id of Theme.themes) {
            Theme.current = id
            // .hb-thread: hover, pressed, selected and checked fills; --row-bg, the row's own fill.
            const states = [
                ["", false, false, "transparent", Theme.surface],
                ["hover", false, false, Theme.surfaceHover, Theme.surfaceHover],
                ["active", false, false, Theme.surfacePressed, Theme.surfacePressed],
                ["", true, false, Theme.surfaceSelected, Theme.surfaceSelected],
                ["", false, true, Theme.surfaceSelected, Theme.surfaceSelected],
                ["active", false, true, Theme.surfacePressed, Theme.surfacePressed],
            ]
            for (const [state, selected, checked, fill, ring] of states) {
                const r = make(`ThreadRow { ${row}; density: "comfortable"; multiselect: true; forceState: "${state}"; highlighted: ${selected}; checked: ${checked} }`)
                check(same(r.background.color, fill), `${id} row "${state}" selected=${selected} checked=${checked} fill`)
                check(same(r.rowFill, ring), `${id} row "${state}" selected=${selected} checked=${checked} row fill`)
                r.destroy()
            }
            // Color ladder: unread fg at 600, read subject fg-muted, automated fg-subtle at 400.
            const unread = make(`ThreadRow { ${row}; unread: true }`)
            check(same(unread.subjectColor, Theme.fg) && unread.nameWeight === 600, `${id} unread subject fg at 600`)
            const read = make(`ThreadRow { ${row}; dimReadThreads: false }`)
            check(same(read.subjectColor, Theme.fgMuted) && read.nameWeight === 400, `${id} read subject fg-muted at 400`)
            // .hb-thread--dim-read (on by default): a resting read row's text is fg at the
            // palette's --read-opacity; under the pointer it is fg-subtle at full strength.
            const readOpacity = { "dark": 0.625, "system-dark": 0.635, "light": 0.69, "system-light": 0.745 }[id]
            const dim = make(`ThreadRow { ${row} }`)
            check(same(dim.nameColor, Theme.fg) && same(dim.subjectColor, Theme.fg) && dim.textOpacity === readOpacity && dim.nameWeight === 400,
                  `${id} dimmed read sender and subject fg at ${readOpacity} opacity, 400`)
            const dimHover = make(`ThreadRow { ${row}; forceState: "hover" }`)
            check(same(dimHover.subjectColor, Theme.fgSubtle) && dimHover.textOpacity === 1, `${id} dimmed read row under the pointer: subject fg-subtle at full strength`)
            const automated = make(`ThreadRow { ${row}; unread: true; automated: true }`)
            check(same(automated.subjectColor, Theme.fgSubtle) && same(automated.nameColor, Theme.fgSubtle) && automated.nameWeight === 400,
                  `${id} automated sender and subject fg-subtle at 400`)
            // Failed: "Not sent" in danger at 500 replaces the time.
            const failed = make(`ThreadRow { ${row}; status: "failed" }`)
            const notSent = labelWith(failed, "Not sent")
            check(notSent && same(notSent.color, Theme.danger) && notSent.font.weight === 500, `${id} failed row shows "Not sent" in danger at 500`)
            check(!labelWith(failed, "09:41"), `${id} failed row hides the time`)
            // Draft: the label in fg-subtle at 500.
            const draft = make(`ThreadRow { ${row}; status: "draft" }`)
            const draftLabel = labelWith(draft, "Draft")
            check(draftLabel && same(draftLabel.color, Theme.fgSubtle) && draftLabel.font.weight === 500, `${id} draft label fg-subtle at 500`)
            for (const r of [unread, read, automated, failed, draft]) r.destroy()
        }
        Theme.current = "dark"

        // Heights: row-compact and row-comfortable.
        const compact = make(`ThreadRow { ${row} }`)
        const comfortable = make(`ThreadRow { ${row}; density: "comfortable" }`)
        check(compact.height === Theme.rowCompact, "a compact row is row-compact high, got " + compact.height)
        check(comfortable.height === Theme.rowComfortable, "a comfortable row is row-comfortable high, got " + comfortable.height)
        check(!find(compact, c => c.size === 32 && c.name === "Lina Haddad"), "a compact row has no avatar")
        check(find(comfortable, c => c.size === 32 && c.name === "Lina Haddad"), "a comfortable row has a 32 px avatar")

        // Multi-select: the checkbox replaces the unread dot; aria-selected follows checked.
        const off = make(`ThreadRow { ${row}; unread: true; multiselect: true }`)
        const box = find(off, c => c.objectName === "rowCheckbox")
        check(box && box.visible && same(box.borderColor, Theme.controlOff) && same(box.fill, "transparent"), "an unchecked box has a control-off border")
        check(!find(off, c => c.width === 8 && c.radius === 4 && c.visible), "multi-select hides the unread dot")
        check(off.Accessible.selected === false, "an unchecked row is not selected for screen readers")
        off.checked = true
        check(box.checked && same(box.fill, Theme.primary) && same(box.borderColor, Theme.primary), "a checked box is filled with primary")
        // The pointer on a row shows its checkbox in the dot's place (ActionBar README).
        const pointed = make(`ThreadRow { ${row}; unread: true; forceState: "hover" }`)
        check(find(pointed, c => c.objectName === "rowCheckbox"), "a row under the pointer shows its checkbox")
        pointed.destroy()
        check(off.Accessible.selected === true, "a checked row is selected for screen readers")
        const plain = make(`ThreadRow { ${row}; highlighted: true }`)
        check(plain.Accessible.selected === true, "outside multi-select, the open thread is the selected option")

        // Accessible names carry the unread state and the status.
        check(plain.Accessible.name === "Lina Haddad, Flight", "row name, got " + plain.Accessible.name)
        const names = { failed: ". Not sent", sending: ". Sending", draft: ". Draft" }
        for (const status in names) {
            const r = make(`ThreadRow { ${row}; unread: true; status: "${status}" }`)
            check(r.Accessible.name === "Unread. Lina Haddad, Flight" + names[status], `${status} row name, got ${r.Accessible.name}`)
            r.destroy()
        }
        for (const r of [compact, comfortable, off, plain]) r.destroy()
    }

    function skeletons() {
        // Shown only after delay-skeleton, so fast loads never flash.
        const late = make(`ThreadRowSkeleton { width: 420; rows: 3 }`)
        check(!late.visible, "a skeleton is hidden until delay-skeleton passes")
        skeletonCheck.late = late
        // Bars at the real column widths: 64% of the 112 px name column on the first row.
        const now = make(`ThreadRowSkeleton { width: 420; rows: 6; delay: 0 }`)
        check(now.visible && now.implicitHeight === 6 * Theme.rowCompact + 5 * now.spacing, "six rows of row-compact, got " + now.implicitHeight)
        const bar = find(now, c => c.radius === 4 && c.height === 8)
        check(bar && Math.abs(bar.width - 112 * 0.64) < 0.01, "the first name bar is 64% of 112 px, got " + (bar && bar.width))
        check(same(bar.color, Theme.surfaceSelected), "bars use --skeleton (surface-selected) in a list")
        // Reduced motion (the test host's): the rows are static at 0.8.
        check(now.children[1].opacity === 0.8, "reduced motion: rows are static at 0.8, got " + now.children[1].opacity)
        now.destroy()
        skeletonCheck.start()
    }

    function selectionBars() {
        const bar = make(`SelectionBar { count: 3 }`)
        check(bar.height === 48 && same(bar.background.color, Theme.canvas), "the selection bar is 48 px on canvas")
        check(bar.Accessible.role === Accessible.ToolBar && bar.Accessible.name === "3 selected", "a toolbar named by its count, got " + bar.Accessible.name)
        check(labelWith(bar, "3 selected").font.weight === 600, "the count is set at 600")
        // Each action emits its own signal; the key is in the tooltip and the accessible description.
        const want = { "Archive": ["archiveClicked", "E"], "Move": ["moveClicked", "V"], "Mark as read": ["markClicked", "U"], "Delete": ["deleteClicked", "#"], "Clear selection": ["clearClicked", "Esc"] }
        const fired = []
        for (const name in want) bar[want[name][0]].connect(() => fired.push(name))
        for (const name in want) {
            const b = find(bar, c => c.kbd !== undefined && c.text === name)
            check(b && b.variant === "ghost" && b.size === "sm" && b.Accessible.description === want[name][1], `"${name}" is a small ghost button with key ${want[name][1]}`)
            if (b) b.clicked()
        }
        check(fired.join() === Object.keys(want).join(), "each action emits its signal, got " + fired.join())
        // Compact: icon buttons named by the action; Clear selection keeps its text.
        const compact = make(`SelectionBar { count: 12; compact: true; markLabel: "Mark as unread" }`)
        const icons = ["Archive", "Move to folder", "Mark as unread", "Delete"]
        for (const name of icons) {
            const b = find(compact, c => c.kbd !== undefined && c.text === name)
            check(b instanceof IconButton && b.size === "sm", `compact "${name}" is a small icon button`)
        }
        check(find(compact, c => c.text === "Clear selection" && c.visible), "compact keeps Clear selection as text")
        bar.destroy()
        compact.destroy()
    }

    function syncProgress() {
        const sync = make(`SyncProgress { tone: 2; title: "Downloading Fastmail"; done: 2340; total: 18200 }`)
        check(labelWith(sync, "2,340 of 18,200"), "the count groups thousands: 2,340 of 18,200")
        const progress = find(sync, c => c.Accessible.role === Accessible.ProgressBar)
        check(progress && Math.abs(progress.position - 2340 / 18200) < 1e-6 && progress.Accessible.name === "Downloading Fastmail", "a progress bar at 2340 of 18200, named by the title")
        check(progress.height === 4 && same(progress.background.color, Theme.surfaceCardPressed), "a 4 px track in --skeleton on a card")
        check(same(progress.contentItem.children[0].color, Theme.accentSolid), "the fill is accent-solid")
        const unknown = make(`SyncProgress {}`)
        check(!find(unknown, c => c.visible && c.text !== undefined && / of /.test(c.text)), "no count while the total is not known")
        check(labelWith(unknown, "Downloading your mail"), "the default title")
        sync.destroy()
        unknown.destroy()
    }

    function folders() {
        for (const id of Theme.themes) {
            Theme.current = id
            // .hb-folders__item: fg-muted; hover fg on surface-hover; current fg at 600 on
            // surface-selected; pressed surface-pressed over both.
            const states = [
                ["", false, Theme.fgMuted, "transparent", 400],
                ["hover", false, Theme.fg, Theme.surfaceHover, 400],
                ["active", false, Theme.fgMuted, Theme.surfacePressed, 400],
                ["", true, Theme.fg, Theme.surfaceSelected, 600],
                ["hover", true, Theme.fg, Theme.surfaceSelected, 600],
                ["active", true, Theme.fg, Theme.surfacePressed, 600],
            ]
            for (const [state, current, fg, fill, weight] of states) {
                const f = make(`FolderItem { text: "Work"; forceState: "${state}"; current: ${current} }`)
                const name = labelWith(f, "Work")
                check(same(f.foreground, fg) && same(name.color, fg) && name.font.weight === weight, `${id} folder "${state}" current=${current} text`)
                check(same(f.background.color, fill), `${id} folder "${state}" current=${current} fill`)
                f.destroy()
            }
        }
        Theme.current = "dark"
        const inbox = make(`FolderItem { icon.name: "inbox"; text: "Inbox"; count: 12; current: true }`)
        check(inbox.height === 30 && inbox.leftPadding === 10, "a folder is 30 px high with 10 px padding")
        check(inbox.Accessible.name === "Inbox, 12 unread, current", "folder name, got " + inbox.Accessible.name)
        check(labelWith(inbox, "12") && same(labelWith(inbox, "12").color, Theme.fgSubtle), "the unread count is fg-subtle")
        const quiet = make(`FolderItem { text: "Sent"; child: true }`)
        check(!find(quiet, c => c.text === "0" && c.visible), "no number without unread mail")
        check(quiet.leftPadding === 34, "a child folder is indented 24 px")
        check(quiet.focusPolicy & Qt.TabFocus, "a folder takes Tab focus")
        quiet.forceActiveFocus(Qt.TabFocusReason)
        const ring = find(quiet.background, c => c.rings !== undefined)
        check(ring && ring.visible, "Tab focus shows the focus ring")
        inbox.destroy()
        quiet.destroy()

        // The panel: headings between the accounts; Up and Down skip them; a click names the folder.
        const panel = make(`FolderPanel {
            height: 400
            pinned: [{ name: "Unified Inbox", icon: "inbox", count: 2 }, { name: "Outbox", icon: "clock" }]
            accounts: [{ tone: 1, name: "Gmail", address: "me@example.com", folders: [{ name: "Inbox", icon: "inbox" }, { name: "Work", current: true }] }]
        }`)
        check(panel.width === 248, "the panel is 248 px wide, got " + panel.width)
        const items = []
        const collect = item => { for (const c of item.children) { if (c instanceof FolderItem) items.push(c); collect(c) } }
        collect(panel)
        check(items.map(i => i.text).join() === "Unified Inbox,Outbox,Inbox,Work", "folders in order, got " + items.map(i => i.text).join())
        check(find(panel, c => c.Accessible.role === Accessible.Heading && c.Accessible.name === "Gmail, me@example.com"), "each account has a heading")
        items[1].forceActiveFocus(Qt.TabFocusReason)
        panel.moveFocus(items[1], 1)
        check(items[2].activeFocus, "Down from Outbox goes to the Gmail Inbox, past the heading")
        panel.moveFocus(items[2], -1)
        check(items[1].activeFocus, "Up goes back to Outbox")
        items[3].forceActiveFocus(Qt.TabFocusReason)
        panel.moveFocus(items[3], 1)
        check(items[3].activeFocus, "Down on the last folder keeps focus there")
        let chosen = null
        panel.folderClicked.connect(f => chosen = f)
        items[3].clicked()
        check(chosen && chosen.name === "Work", "a click names the chosen folder")
        panel.destroy()
    }

    // A sidebar row's number: short over 999, exact in its name and tooltip, and never on the label.
    function sidebarCounts() {
        const long = "Newsletters and digests from everybody"
        const cases = [[1, "1"], [42, "42"], [999, "999"], [1234, "1.2k+"], [14321, "14k+"]]
        for (const [n, want] of cases) {
            const row = make(`SidebarItem { width: 200; icon.name: "folder"; text: "${long}"; count: ${n}; countUnread: true; unread: true }`)
            const number = find(row, c => c instanceof RollingNumber), name = labelWith(row, long)
            check(number && number.visible && number.text === want, n + " shows as " + want + ", got " + (number && number.text))
            const right = number.mapToItem(row, number.width, 0).x
            check(right <= row.width - row.rightPadding + 0.5, n + ": the number ends inside the row")
            check(number.width >= number.implicitWidth, n + ": the number is not clipped")
            check(name.truncated && name.mapToItem(row, name.width, 0).x < number.mapToItem(row, 0, 0).x, n + ": the name ends before the number")
            check(row.Accessible.name.endsWith(", " + n + " unread"), n + ": the exact number is in the name, got " + row.Accessible.name)
            const tip = row.exactCount
            check(n < 1000 ? tip === "" : tip === Format.exactCount(n) + " unread", n + ": the tooltip has the exact number, got " + tip)
            row.destroy()
        }
        const fresh = make(`SidebarItem { text: "Inbox"; count: 3 }`)
        check(fresh.Accessible.name.includes("3 new"), "new mail is named new, got " + fresh.Accessible.name)
        fresh.destroy()
        const none = make(`SidebarItem { text: "Inbox"; countUnread: true }`)
        check(!find(none, c => c instanceof RollingNumber && c.visible), "no number for 0")
        none.destroy()

        railCounts()
    }

    // The rail: the Mail button and each account's mark show their number, short over 999; the
    // tooltip has the exact one.
    function railCounts() {
        const rail = make(`AppRail { height: 600; mailCount: 14321; countUnread: true; accounts: [
            { tone: 1, name: "Work", new: 0, unread: 1234 }, { tone: 2, name: "Home", new: 2, unread: 0 }] }`)
        const mail = find(rail, c => c.objectName === "railMail")
        check(find(mail, c => c instanceof RollingNumber).text === "14k+", "the Mail button shows a short number")
        check(mail.text === "Mail · 14,321 unread", "the Mail button names the exact number, got " + mail.text)
        const mark = name => find(rail, c => c.pill !== undefined && c.text.startsWith(name))
        check(mark("Work").pill.visible && mark("Work").pill.text === "1.2k+" && mark("Work").text === "Work · 1,234 unread", "a mark shows its unread mail, got " + mark("Work").text)
        check(!mark("Home").pill.visible && mark("Home").text === "Home", "no unread mail, no number, got " + mark("Home").text)
        rail.countUnread = false
        check(!mark("Work").pill.visible && mark("Home").pill.visible && mark("Home").pill.text === "2" && mark("Home").text === "Home · 2 new", "a mark shows its new mail by default")

        // The number is whole on the chosen account: over its ring, inside the list that clips it,
        // and inside the rail, at every length.
        const ring = find(rail, c => c.objectName === "railRing")
        rail.countUnread = true
        rail.scopeIndex = 0
        for (const n of [1, 42, 999, 9999, 999999]) {
            rail.accounts = [{ tone: 1, name: "Work", new: 0, unread: n }, { tone: 2, name: "Home", new: 2, unread: 0 }]
            const pill = mark("Work").pill, list = ring.parent
            check(pill.text === Format.count(n), n + ": the mark's number, got " + pill.text)
            check(mark("Work").corners.parent === list && mark("Work").corners.z > ring.z, n + ": the number is over the ring")
            const left = pill.mapToItem(rail, 0, 0).x, right = left + pill.implicitWidth
            const clip = list.parent.mapToItem(rail, 0, 0).x
            check(left >= clip && right <= clip + list.parent.width && right <= rail.width - 2, n + ": the number is not cut, " + left + " to " + right)
            check(find(pill, c => c instanceof RollingNumber).implicitWidth + 8 <= pill.implicitWidth, n + ": the pill holds its number")
        }
        rail.accounts = [{ tone: 1, name: "Work", new: 0, unread: 5, health: "signIn", healthText: "Sign-in expired" }, { tone: 2, name: "Home" }]
        check(!mark("Work").pill.visible, "a problem replaces the number")
        rail.destroy()
    }

    function messageDetails() {
        const details = make(`MessageDetails { width: 600; rows: [
            { label: "From", value: { name: "<b>Lina</b> & co", email: "lina@example.com" }, copy: true },
            { label: "To", value: [{ name: "Hossam", email: "me@example.com" }, { name: "Omar Farouk" }], more: 12 },
            { label: "Signed by", value: "example.com", verified: "Verified" },
            { label: "Security", value: "Not encrypted", warning: "Sent without TLS" } ] }`)
        // Header values from mail are text, never markup; people are joined by commas.
        const from = find(details, c => c.textFormat === Text.StyledText && /Lina/.test(c.text))
        check(from && from.text.indexOf("&lt;b&gt;Lina&lt;/b&gt;&nbsp;&amp;&nbsp;co") === 0, "a name with markup is escaped, got " + (from && from.text))
        const to = find(details, c => c.textFormat === Text.StyledText && /Hossam/.test(c.text))
        check(to && /me@example\.com<\/font>, Omar&nbsp;Farouk$/.test(to.text), "people are joined by commas, got " + (to && to.text))
        check(find(details, c => c.text === "+12 more" && c.visible), "a long list ends in +12 more")
        // Trust words: Verified in success, warnings in warning, both at 500.
        const verified = labelWith(details, "Verified")
        check(verified && same(verified.color, Theme.success) && verified.font.weight === 500, "Verified is success at 500")
        const warning = labelWith(details, "Sent without TLS")
        check(warning && same(warning.color, Theme.warning) && warning.font.weight === 500, "a warning is in warning at 500")
        // Copy: hidden until the row is under the pointer; a copy shows "Copied" in its place.
        const copy = find(details, c => c.text === "Copy from")
        check(copy && copy.opacity === 0, "the copy button is hidden at rest")
        details.forceHoverRow = 0
        check(copy.opacity === 1, "the copy button shows on hover of its row")
        let copied = ""
        details.copyClicked.connect(label => copied = label)
        copy.clicked()
        check(copied === "From", "Copy emits the row label, got " + copied)
        const done = labelWith(details, "Copied")
        check(done && done.parent.visible && same(done.color, Theme.success), "after a copy the row shows Copied in success")
        check(!copy.parent.visible, "Copied replaces the copy button")
        // Footer: View original (no key yet: the reader has no original view) and Copy message ID.
        const original = find(details, c => c.text === "View original")
        check(original && original.kbd === "" && original.variant === "ghost", "View original is a ghost button with no key")
        let viewed = false
        details.viewOriginalClicked.connect(() => viewed = true)
        original.clicked()
        check(viewed, "View original emits its signal")
        check(details.Accessible.name === "Message details", "the details region is named")
        detailsCheck.details = details
        detailsCheck.start()
    }

    Timer {
        id: detailsCheck
        property var details
        interval: Theme.timing.durationCopied + 100
        onTriggered: {
            check(!labelWith(details, "Copied").parent.visible, "Copied goes after duration-copied")
            details.destroy()
        }
    }

    function senderCards() {
        const known = make(`SenderCard { name: "Lina Haddad"; email: "lina@example.com"; meta: "In Gmail · 23 threads" }`)
        check(known.width === 320 && known.Accessible.role === Accessible.Dialog && known.Accessible.name === "Lina Haddad", "a 320 px dialog named by the sender")
        check(known.firstAction.text === "New message" && known.firstAction.kbd === "C", "New message (C) is the first action")
        check(find(known, c => c.text === "All mail from Lina" && c.kbd !== undefined), "a known sender offers All mail from the first name")
        check(!find(known, c => c.text === "Block sender"), "a known sender is not offered Block sender")
        check(same(labelWith(known, "In Gmail · 23 threads").color, Theme.fgSubtle), "the meta line is fg-subtle")
        const copy = find(known, c => c.text === "Copy address")
        let copied = false
        known.copyClicked.connect(() => copied = true)
        copy.clicked()
        check(copied, "Copy address emits its signal")
        const unknown = make(`SenderCard { name: "Nadia Karam"; email: "nadia@example.org"; unknown: true }`)
        const block = find(unknown, c => c.text === "Block sender" && c.kbd !== undefined)
        let blocked = false
        unknown.blockClicked.connect(() => blocked = true)
        block.clicked()
        check(blocked && block.icon.name === "shield-off", "a first-time sender offers Block sender")
        const loading = make(`SenderCard { name: "Omar Farouk"; email: "omar@example.com"; meta: "In Gmail"; loading: true }`)
        check(!labelWith(loading, "In Gmail").visible, "the meta line hides while it loads")
        check(find(loading, c => c.height === 8 && c.color !== undefined && same(c.color, Theme.surfaceRaisedSelected) && c.visible), "a skeleton bar in --skeleton on a popover")
        for (const c of [known, unknown, loading]) c.destroy()
    }

    function inlineReplies() {
        const reply = make(`InlineReply { width: 640; to: ["Lina Haddad"] }`)
        reply.editor.load("", "Yes please")
        const ring = reply.background.children[0]
        check(ring.rings[0].width === 1 && same(ring.rings[0].color, Theme.accentSolid), "the focus ring is 1 px accent-solid")
        check(!ring.visible, "no accent ring while the reply is not focused")
        const body = find(reply, c => c.Accessible.name === "Message")
        body.forceActiveFocus()
        check(ring.visible && body.cursorVisible, "the accent ring and the caret show while the body has focus")
        check(body.cursorPosition === body.length, "the caret starts after the draft text")
        check(labelWith(reply, "Lina Haddad") && labelWith(reply, "To"), "the recipients follow To")
        // Reply / Reply all: one is checked; a click switches the mode.
        const all = find(reply, c => c.Accessible.role === Accessible.RadioButton && c.text === "Reply all")
        const one = find(reply, c => c.Accessible.role === Accessible.RadioButton && c.text === "Reply")
        check(one.selected && !all.selected, "Reply is selected first")
        all.clicked()
        check(reply.mode === "replyAll" && all.selected && !one.selected, "a click on Reply all switches the mode")
        // Status: fg-subtle; danger when the draft could not be saved.
        const status = labelWith(reply, "Draft saved")
        check(status && same(status.color, Theme.fgSubtle), "Draft saved is fg-subtle")
        reply.status = "Couldn't save draft"
        reply.statusError = true
        check(same(status.color, Theme.danger), "Couldn't save draft is danger")
        // Send: primary with Ctrl Enter; loading while sending.
        const send = find(reply, c => c.text === "Send" && c.kbd !== undefined)
        check(send.variant === "primary" && send.kbd === "Ctrl Enter" && !send.loading, "Send is primary with Ctrl Enter")
        reply.sending = true
        check(send.loading && send.loadingLabel === "Sending…", "Send shows Sending… while sending")
        const names = ["Attach files", "Pop out", "Discard draft", "Send later"]
        for (const name of names) check(find(reply, c => c.Accessible.name === name && c.Accessible.role === Accessible.Button), name + " is a named button")
        let sent = false
        reply.sendClicked.connect(() => sent = true)
        send.clicked()
        check(sent, "Send emits its signal")
        reply.destroy()
    }

    Timer {
        id: skeletonCheck
        property var late
        property bool again: false
        interval: Theme.timing.delaySkeleton + 100
        onTriggered: {
            if (again) {
                check(late.visible, "a kept skeleton shows again after delay-skeleton")
                late.destroy()
                return
            }
            check(late.visible, "a skeleton shows after delay-skeleton")
            // A kept skeleton (the list end's): off hides it at once; on waits the delay again.
            late.active = false
            check(!late.visible, "an inactive skeleton hides at once")
            late.active = true
            check(!late.visible, "a kept skeleton waits delay-skeleton again")
            again = true
            start()
        }
    }

    Component.onCompleted: {
        threadRows()
        skeletons()
        selectionBars()
        syncProgress()
        folders()
        sidebarCounts()
        messageDetails()
        senderCards()
        inlineReplies()
    }
}
