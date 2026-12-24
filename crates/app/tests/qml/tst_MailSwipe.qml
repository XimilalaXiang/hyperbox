import QtQuick
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The mail's two-finger swipe, through Qt's platform input path
// (WheelInput): on a wide window a swipe walks the history with a BackChevron that arms at
// gesture-commit and runs the history step on release; a short slow one does nothing; with no
// history that way the chevron never arms. On a compact window a swipe on the thread page goes
// back to the list; a short slow one keeps the thread. Full view swipes the same on a wide window.
Item {
    id: test
    readonly property bool busy: driver.busy
    property real first: -1
    property real digest: -1
    property real clock: 1000
    AppShell { id: shell; width: parent.width; height: parent.height; commandCenter: commands }
    CommandCenter { id: commands; sources: shell.commandSources; keysEnabled: shell.paletteKeys }
    NavRouter { anchors.fill: parent; z: 10; surface: shell }

    function find(item, matches, hidden = false) {
        if (!item || (!hidden && !item.visible)) return null
        if (matches(item)) return item
        for (const child of item.children) {
            const hit = find(child, matches, hidden)
            if (hit) return hit
        }
        return null
    }
    function click(item) {
        const p = item.mapToItem(null, item.width / 2, Math.min(32, item.height / 2))
        WheelInput.click(p.x, p.y, Qt.LeftButton)
    }
    function row(subject) {
        return find(shell.listPane, item => item.subject === subject && item.clicked !== undefined)
    }
    function chevron() { return find(shell, i => i.armed !== undefined && i.forward !== undefined, true) }
    function stills() { return find(shell, i => i.dragging !== undefined && i.settling !== undefined, true) }
    function check(ok, message) { if (!ok) console.error("FAIL: " + message) }

    function rowSwipe() { return find(shell.listPane, i => i.objectName === "rowSwipe", true) }

    // Over the reader, or over `over`. `count` updates of `dx` finger px 10 ms apart (each 2.5 × dx content px),
    // the end `pause` ms after the last one.
    property Item over: null
    function at() {
        const item = over ?? shell.readerPane
        return item.mapToItem(null, item.width / 2, item.height / 2)
    }
    function begin() { const p = at(); WheelInput.sendAt(p.x, p.y, 0, 0, 0, 0, Qt.ScrollBegin, true, 0, clock) }
    function moves(dx, count) {
        const p = at()
        for (let i = 0; i < count; i++) {
            clock += 10
            WheelInput.sendAt(p.x, p.y, dx, 0, 12 * dx, 0, Qt.ScrollUpdate, true, 0, clock)
        }
    }
    function end(pause) {
        const p = at()
        clock += pause
        WheelInput.sendAt(p.x, p.y, 0, 0, 0, 0, Qt.ScrollEnd, true, 0, clock)
        clock += 1000
    }
    // Updates of 4 finger px (10 content px) to `part` of the shell's width.
    function countFor(part) { return Math.ceil(shell.width * part / 10) }

    StepDriver {
        id: driver
        interval: 30
        timeout: 4000
        steps: [
            { what: "the digest row shows", until: () => shell.thread && row("Your weekly digest"), then: () => {
                test.first = shell.currentThread
                click(row("Your weekly digest"))
            } },
            { what: "the digest opens", until: () => shell.thread?.subject === "Your weekly digest", then: () => {
                test.digest = shell.currentThread
                begin()
                moves(4, countFor(0.2))
                check(chevron().visible && !chevron().armed, "the chevron comes in, not armed short of gesture-commit")
                check(chevron().x > -chevron().width && chevron().x < Theme.touchTarget + Theme.controlMd, "it comes in from the left edge: " + chevron().x)
                moves(4, countFor(0.25))
                check(chevron().armed, "past gesture-commit it arms")
                check(shell.currentThread === test.digest, "the page stays while the fingers move")
                end(200)
            } },
            { what: "a release when armed goes back", until: () => shell.currentThread === test.first && !chevron().visible, then: () => {
                begin()
                moves(-4, countFor(0.1))
                check(chevron().forward && chevron().x > shell.width - Theme.touchTarget - Theme.controlMd - chevron().width,
                      "forward: the chevron comes in from the right edge: " + chevron().x)
                end(200)
            } },
            { what: "a short slow forward swipe does nothing", until: () => !chevron().visible, then: () => {
                check(shell.currentThread === test.first, "still the first thread")
                begin()
                moves(-4, 4)
                end(0)
            } },
            { what: "a forward flick goes forward", until: () => shell.currentThread === test.digest && !chevron().visible, then: () => {
                begin()
                moves(-4, countFor(0.6))
                check(!chevron().armed, "no history forward: the chevron never arms")
                end(200)
            } },
            { what: "nothing forward: nothing happens", until: () => !chevron().visible, then: () => {
                check(shell.currentThread === test.digest, "still the digest")
                shell.width = 600
            } },
            { what: "the compact reader page shows", until: () => shell.page === 2, then: () => {
                begin()
                moves(4, countFor(0.5))
                end(200)
            } },
            { what: "a slow release past gesture-commit goes back to the list", until: () => shell.page === 1 && !stills().visible, then: () => {
                click(row("Your weekly digest"))
            } },
            { what: "the reader page shows again", until: () => shell.page === 2 && !stills().visible, then: () => {
                begin()
                moves(4, countFor(0.1))
                end(200)
            } },
            { what: "a short slow swipe keeps the thread", until: () => !stills().visible, then: () => {
                check(shell.page === 2 && shell.currentThread === test.digest, "the thread page again: " + shell.page)
                const p = at()
                WheelInput.click(p.x, p.y, Qt.BackButton)
            } },
            { what: "the Back button goes to the list", until: () => shell.page === 1, then: () => {
                shell.width = 1280
            } },
            { what: "the wide window has both panes", until: () => !shell.paged && !!row("Your weekly digest"), then: () => {
                click(row("Your weekly digest"))
                shell.toggleFullView()
            } },
            { what: "full view shows the thread", until: () => shell.page === 2 && shell.fullView && !stills().visible, then: () => {
                begin()
                moves(4, countFor(0.5))
                end(200)
            } },
            { what: "a swipe goes back to the list in full view", until: () => shell.page === 1 && !stills().visible, then: () => {
                check(shell.fullView && shell.listPane.visible && !shell.readerPane.visible, "the list has the window")
                test.over = row("Your weekly digest")
                begin()
                moves(-4, 12)
                end(200)
            } },
            { what: "a swipe on a row of the wide list shows its actions", until: () => rowSwipe().open, then: () => {
                check(rowSwipe().row?.subject === "Your weekly digest" && rowSwipe().offset < 0, "Archive and Delete show")
                check(shell.page === 1, "the page stays")
                rowSwipe().close()
                shell.toggleFullView()
            } }
        ]
    }
}
