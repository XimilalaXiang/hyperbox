import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. View original, with real clicks and keys. The message's menu, its
// details and Ctrl U open one window per message. Source: find with its steps, a match that is out
// of view, a selection that is copied, a fold that opens, the wrap switch,
// a save and a save that fails. Parts: the tree opens
// and closes, a part shows its facts and its text decoded and as sent, Show in source goes to it,
// Preview opens a file. Authentication and Delivery path: Show in source; a message whose checks
// fail can go to Spam. Esc closes the find, then the window.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var windows: shell.originalWindows
    readonly property var actions: shell.readerActions
    readonly property var view: shell.listPane.listView
    readonly property var win: windows[0] ?? null
    readonly property var frame: win?.frame ?? null
    readonly property var lines: frame?.lines ?? null
    readonly property var source: frame?.source ?? null
    readonly property var parts: named(frame, "originalParts")?.item ?? null
    property real message: -1
    property real falseThread: -1
    property int closed: 0
    readonly property string folder: StandardPaths.writableLocation(StandardPaths.TempLocation)
    property int before: 0

    TestEvent { id: input }
    TextEdit { id: clipboard; function read() { clear(); paste(); return text } }
    AppShell { id: shell; anchors.fill: parent; onReaderWindowClosed: test.closed++ }

    function check(ok, what) { if (!ok) console.error("FAIL: " + what) }
    function find(item, match) {
        if (!item || !item.visible) return null
        if (match(item)) return item
        for (const child of item.children) {
            const found = find(child, match)
            if (found) return found
        }
        return null
    }
    function named(item, name) { return find(item, c => c.objectName === name) }
    function button(item, name) { return find(item, c => c.clicked !== undefined && (c.text === name || c.Accessible.name === name)) }
    function tab(name) { return find(named(frame, "originalTabs"), c => c.modelData?.label === name) }
    function node(name) { return find(named(parts, "originalTree"), c => c.clicked !== undefined && c.text === name) }
    function card() { return find(shell.messageStack, c => c.messageId === message) }
    function choice(id) {
        if (!actions.menu.visible) return null
        for (let i = 0; i < actions.menu.count; i++)
            if (actions.menu.itemAt(i).entry?.id === id) return actions.menu.itemAt(i)
        return null
    }
    function click(item) { input.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function key(k, modifiers = Qt.NoModifier) { input.keyClick(k, modifiers, -1) }
    function ready() { return (frame?.ready ?? false) && lines.rowCount() > 0 && win.active }
    // The text of the row that the view shows first.
    function topRow() { return source.view.itemAt(20, source.view.contentY + 12) }
    function current() { return source.view.itemAtIndex(lines.currentPlace().x) }

    StepDriver {
        id: driver
        windows: test.windows
        timeout: 5000
        steps: [
            { what: "a thread", until: () => shell.messages.length > 0 && button(shell.messageStack, "More actions"), then: () => {
                test.message = shell.messages[shell.messages.length - 1].id
                click(button(card(), "More actions"))
            } },
            { what: "the message's menu has it", until: () => choice("viewOriginal"), then: () => click(choice("viewOriginal")) },
            { what: "the window opens on the source", until: () => ready() && !actions.menusOpen, then: () => {
                check(win.messageId === test.message && win.title === "Original: Re: Flight change for Friday", "its message and title: " + win.title)
                check(source.activeFocus, "the source has the keys")
                shell.openOriginal(test.message, shell.currentThread)
                check(test.windows.length === 1, "a message is one window")
                key(Qt.Key_F, Qt.ControlModifier)
            } },
            { what: "Ctrl F goes to the find field", until: () => frame.findField.input.activeFocus,
              then: () => frame.findField.input.insert(0, "ITINERARY") },
            { what: "it finds the file, out of view", until: () => lines.matches === 1 && current(), then: () => {
                const row = current()
                check(row.y >= source.view.contentY && row.y + row.height <= source.view.contentY + source.view.height, "the match is in view")
                check(source.view.contentY > 0, "the view went to it")
                frame.findField.input.text = "example.com"
            } },
            { what: "more matches", until: () => lines.matches > 3 && lines.current === 1, then: () => {
                key(Qt.Key_Return)
                check(lines.current === 2, "Enter goes to the next")
                key(Qt.Key_F3)
                check(lines.current === 3, "F3 too")
                key(Qt.Key_Return, Qt.ShiftModifier)
                check(lines.current === 2, "Shift Enter goes back")
                click(button(frame, "Previous match"))
                click(button(frame, "Previous match"))
                check(lines.current === lines.matches, "it goes around the start: " + lines.current)
                click(button(frame, "Next match"))
                check(lines.current === 1, "and around the end")
                frame.findField.input.text = "no such text"
            } },
            { what: "no match", until: () => lines.matches === 0 && find(frame, c => c.text === "No matches"), then: () => {
                frame.findField.input.forceActiveFocus()
                key(Qt.Key_Escape)
            } },
            { what: "Esc clears the find first", until: () => lines.query === "", then: () => {
                check(test.windows.length === 1, "the window stays")
                source.toTop()
            } },
            { what: "the top", until: () => source.view.itemAtIndex(1) && topRow()?.index === 0, then: () => {
                const a = source.view.itemAtIndex(0), b = source.view.itemAtIndex(1)
                const from = a.line.mapToItem(source, 1, 10), to = b.line.mapToItem(source, 2000, 10)
                input.mousePress(source, from.x, from.y, Qt.LeftButton, Qt.NoModifier, -1)
                input.mouseMove(source, from.x + 40, from.y + 4, -1, Qt.LeftButton, Qt.NoModifier)
                input.mouseMove(source, source.width - 5, to.y, -1, Qt.LeftButton, Qt.NoModifier)
                input.mouseRelease(source, source.width - 5, to.y, Qt.LeftButton, Qt.NoModifier, -1)
                check(source.hasSelection && a.line.selectedText !== "" && b.line.selectedText !== "", "a drag selects over lines")
                key(Qt.Key_C, Qt.ControlModifier)
                const copy = clipboard.read()
                check(/^Received: by [^\n]*\n\s+Tue, [^\n]*$/.test(copy), "Ctrl C copies the source: " + copy)
                key(Qt.Key_End)
            } },
            { what: "the fold", until: () => find(source.view, c => c.clicked !== undefined && /^Show [\d,]+ more lines/.test(c.text)), then: () => {
                test.before = lines.rowCount()
                click(find(source.view, c => c.clicked !== undefined && /^Show [\d,]+ more lines/.test(c.text)))
                check(lines.rowCount() > test.before + 1000, "it opens: " + lines.rowCount())
                click(named(frame, "wrapLines"))
                check(!frame.wrap && !source.wrap, "the switch turns the wrap off")
                source.view.positionViewAtEnd()
                frame.findField.input.text = "Subject:"
            } },
            { what: "a match far away", until: () => lines.matches === 1, then: () => {
                const row = current()
                check(row && row.y >= source.view.contentY && row.y + row.height <= source.view.contentY + source.view.height, "comes into view")
                click(named(frame, "copySource"))
            } },
            { what: "Copy source says so", until: () => frame.toast.visible && frame.toast.message === "Source copied", then: () => {
                check(clipboard.read().split("\n").length > 1500, "all of it is on the clipboard")
                frame.message.save(test.folder + "/hyperbox-tst-original.eml")
            } },
            { what: "a save says so", until: () => frame.toast.message === "Saved hyperbox-tst-original.eml", then: () => {
                check(frame.toast.action === "Show in folder", "with its folder")
                frame.message.savePart(99, test.folder + "/hyperbox-tst-part.txt")
            } },
            { what: "a part that is not there is an error", until: () => frame.toast.tone === "error", then: () => {
                check(frame.toast.message.includes("hyperbox-tst-part.txt"), frame.toast.message)
                click(tab("Parts"))
            } },
            { what: "the parts", until: () => parts?.part && named(parts, "partText").lines.rowCount() > 0, then: () => {
                check(parts.part.mime === "text/plain" && parts.part.shown, "the part that the reader shows is first")
                test.before = named(parts, "originalTree").count
                click(node("multipart/mixed"))
                check(named(parts, "originalTree").count === 1, "a multipart closes")
            } },
            { what: "closed", until: () => !node("Plain text"), then: () => click(node("multipart/mixed")) },
            { what: "open again", until: () => node("Plain text"), then: () => {
                const text = named(parts, "partText").lines
                check(!/=\n/.test(text.text(0, 0, 99, 0)), "decoded")
                click(named(parts, "wrapLines"))
                check(frame.wrap && named(parts, "partText").wrap, "its wrap switch is the window's")
                click(button(parts, "As sent"))
            } },
            { what: "as sent", until: () => /=\n/.test(named(parts, "partText").lines.text(0, 0, 99, 0)), then: () => click(node("itinerary-updated.pdf")) },
            { what: "a file has its facts", until: () => parts.facts.some(f => f.label === "SHA-256" && f.value.length === 64), then: () => {
                check(find(parts, c => c.title === "This part is not text"), "no text for a PDF")
                click(named(parts, "partPreview"))
            } },
            { what: "Preview", until: () => frame.previewer.visible, then: () => frame.previewer.close() },
            { what: "the preview is gone", until: () => !frame.previewer.visible, then: () => click(named(parts, "partSource")) },
            { what: "Show in source goes to the part", until: () => frame.tab === "source" && topRow(), then: () => {
                check(/pdf|--/.test(topRow().line.getText(0, 200)), "its headers are at the top: " + topRow().line.getText(0, 200))
                click(tab("Authentication"))
            } },
            { what: "the checks", until: () => named(frame, "originalChecks")?.item, then: () => {
                check(named(frame, "originalChecks").item.checks.verdict === "proven", "this message is proven")
                check(!named(frame, "originalSpam"), "no Mark as spam")
                click(named(frame, "headerInSource"))
            } },
            { what: "the checks in the source", until: () => frame.tab === "source" && topRow(), then: () => {
                check(/^Authentication-Results/.test(topRow().line.getText(0, 200)), "at the header: " + topRow().line.getText(0, 200))
                click(tab("Delivery path"))
            } },
            { what: "the path", until: () => named(frame, "originalPath")?.item, then: () => {
                check(named(frame, "originalPath").item.nodes.length === 5, "five steps")
                click(named(frame, "headerInSource"))
            } },
            { what: "the path in the source", until: () => frame.tab === "source" && topRow(), then: () => {
                check(/^Received/.test(topRow().line.getText(0, 200)), "at a Received header")
                win.width = 480
            } },
            { what: "a narrow window hides the find field", until: () => frame.narrow && button(frame, "Find in source"),
              then: () => click(button(frame, "Find in source")) },
            { what: "its icon shows it", until: () => frame.finding && frame.findField.input.activeFocus, then: () => {
                check(frame.findField.text === "Subject:", "with the text of the wide one")
                click(button(frame, "Find in source"))
            } },
            { what: "the icon hides it and ends the find", until: () => !frame.finding && source.activeFocus && lines.query === "", then: () => click(tab("Parts")) },
            { what: "a narrow window shows one part", until: () => button(parts, "Back to the parts"), then: () => click(button(parts, "Back to the parts")) },
            { what: "the tree again", until: () => node("Plain text"), then: () => key(Qt.Key_Escape) },
            { what: "Esc closes the window", until: () => test.windows.length === 0 && test.closed === 1, then: () => {
                test.Window.window.requestActivate()
                shell.messageStack.forceActiveFocus()
            } },
            { what: "the main window has the keys", until: () => test.Window.window.active, then: () => key(Qt.Key_U, Qt.ControlModifier) },
            { what: "Ctrl U opens it", until: () => ready(), then: () => win.close() },
            { what: "the window's own close", until: () => test.windows.length === 0 && test.closed === 2,
              then: () => shell.messageStack.toggleDetails(test.message) },
            { what: "the details have the button", until: () => button(card(), "View original"), then: () => click(button(card(), "View original")) },
            { what: "it opens it too", until: () => ready(), then: () => {
                win.close()
                view.currentIndex = 10
            } },
            { what: "a message with a false sender", until: () => shell.thread?.subject === "Your storage is 80% full" && shell.messages.length && test.windows.length === 0, then: () => {
                test.falseThread = shell.currentThread
                shell.openOriginal(shell.messages[0].id, shell.currentThread)
            } },
            { what: "its window", until: () => ready() && win.canMarkSpam, then: () => click(tab("Authentication")) },
            { what: "Mark as spam", until: () => named(frame, "originalSpam"), then: () => click(named(frame, "originalSpam")) },
            { what: "the thread goes, and its window", until: () => test.windows.length === 0 && shell.threads.rowOf(test.falseThread) < 0 },
        ]
    }
}
