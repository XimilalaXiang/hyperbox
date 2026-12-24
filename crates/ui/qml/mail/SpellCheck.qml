import QtQuick
import Hyperbox.Ui

// Spell check for a RichTextArea, as in a mail app: a wavy line in danger under each misspelled
// word, and on a right click on one (or the Menu key, Shift F10 at the caret) a menu with up to
// five corrections, "Add to dictionary" and "Ignore" (for this message).
//     RichTextArea {
//         id: body
//         SpellCheck { editor: body; engine: Spelling }
//     }
// `engine` is the app's checker; it works off the GUI thread: check(text, ignoredJson) returns a
// request number, then checked(request, "[[start, end, word]]") in UTF-16 positions;
// suggest(word) returns one, then suggested(request, "[word]"); addWord(word); wordsChanged()
// when the dictionary or the word list changes; `language` is "" while it is off.
// The text is checked when the editor shows and 300 ms after the typing stops; between two checks
// the lines follow the edits. The word being typed gets no line until the caret leaves it. Quote
// blocks are not checked (the engine leaves out "> " lines of plain text), nor is the attribution
// line over a quote.
Item {
    id: root

    required property RichTextArea editor
    property QtObject engine: null
    // The words "Ignore" took, for this message. The host empties it for a new message.
    property var ignored: []
    readonly property bool active: engine !== null && engine.language !== ""
    // The misspelled words on show: { start, end, word }.
    readonly property alias misses: misses
    readonly property alias menuLoader: menuLoader
    // The misspelled word of the open menu, { start, end, word }, and its corrections.
    property var target: null
    property var suggestions: []

    anchors.fill: editor

    // A check of the whole text; unchanged paragraphs cost the engine almost nothing.
    function recheck() {
        idle.stop()
        if (!engine || !editor.visible) return
        memo.request = engine.check(editor.getText(0, editor.length), JSON.stringify(ignored))
    }
    function inQuote(position) {
        const y = editor.positionToRectangle(position).y
        return editor.format.quoteBars.some(bar => y >= editor.topPadding + bar.y && y < editor.topPadding + bar.y + bar.height)
    }
    // Whether `position` in `text` (the editor's) is on a quote's attribution line ("On …, Lina
    // Haddad wrote:"): a line that ends with a colon right above a quote block, or above "> "
    // lines in plain text. The names in it are no misspelled words.
    function attribution(text, position) {
        const breaks = /[\n\u2028\u2029]/
        let start = position
        while (start > 0 && !breaks.test(text[start - 1])) start--
        let end = position
        while (end < text.length && !breaks.test(text[end])) end++
        if (!/:\s*$/.test(text.slice(start, end)) || end >= text.length) return false
        return editor.plainText ? text.slice(end + 1).startsWith(">") : inQuote(end + 1)
    }
    // Changes only the rows that differ: an answer after a pause in typing is mostly the same,
    // and a row that stays keeps its line. New lines are made 25 at a time, one batch per turn
    // of the event loop: a long draft full of misspelled words would hold the GUI thread for
    // tens of milliseconds at once.
    function apply(found) {
        const quotes = editor.format.quoteBars.length > 0
        const text = found.length ? editor.getText(0, editor.length) : ""
        memo.rows = active ? found.filter(([start, end]) => end <= editor.length && !(quotes && inQuote(start))
            && !attribution(text, start)) : []
        memo.applied = 0
        if (misses.count > memo.rows.length) misses.remove(memo.rows.length, misses.count - memo.rows.length)
        applyRows()
    }
    function applyRows() {
        const rows = memo.rows
        const stop = Math.min(rows.length, memo.applied + 25)
        for (let i = memo.applied; i < stop; i++) {
            const [start, end, word] = rows[i]
            if (i >= misses.count) {
                misses.append({ start: start, end: end, word: word })
                continue
            }
            const row = misses.get(i)
            if (row.start !== start || row.end !== end || row.word !== word)
                misses.set(i, { start: start, end: end, word: word })
        }
        memo.applied = stop
        if (stop < rows.length) batch.start()
    }
    // An edit at the caret: the lines after it move with the text, the line of the word it touches
    // goes until the next check.
    function edited() {
        const length = editor.length
        const delta = length - memo.length
        memo.length = length
        // The rows still to make are of the text before this edit.
        batch.stop()
        memo.rows = []
        if (delta !== 0) {
            const at = delta > 0 ? editor.cursorPosition - delta : editor.cursorPosition
            const after = at + Math.max(0, -delta)
            // Typed spaces or punctuation next to a word leave the word as it is.
            const apart = delta > 0 && at >= 0 && at + delta <= length && !/[\w\u00c0-\uffff']/.test(editor.getText(at, at + delta))
            // An edit away from the caret (a load) moves every word: the next check draws them.
            if (at < 0 || after > length - Math.min(0, delta)) misses.clear()
            for (let i = misses.count - 1; i >= 0; i--) {
                const miss = misses.get(i)
                if (miss.end < at || apart && miss.end === at) continue
                if (miss.start > after || apart && miss.start === after) {
                    misses.setProperty(i, "start", miss.start + delta)
                    misses.setProperty(i, "end", miss.end + delta)
                } else {
                    misses.remove(i)
                }
            }
        }
        // One typed or erased character is typing; a paste or a load is not.
        memo.typing = Math.abs(delta) === 1
        memo.layout++
        idle.restart()
    }
    function missAt(position) {
        for (let i = 0; i < misses.count; i++) {
            const miss = misses.get(i)
            if (position >= miss.start && position <= miss.end)
                return { start: miss.start, end: miss.end, word: miss.word }
        }
        return null
    }
    // Opens the menu of the misspelled word at `position`, at `point` ({ x, y } in the editor), or
    // under the word for the keyboard. False when no misspelled word is there.
    function openAt(position, point) {
        const miss = active ? missAt(position) : null
        if (!miss) return false
        target = miss
        memo.point = point ?? null
        memo.suggestRequest = engine.suggest(miss.word)
        return true
    }
    function showMenu(words) {
        suggestions = words
        menuLoader.active = true
        const menu = menuLoader.item
        if (memo.point) menu.popup(root, memo.point.x, memo.point.y)
        else menu.popupFromKeyboard(wordMark)
    }
    // The word is still the one the menu is for: the text can change while it is open.
    function targetHolds() {
        return target !== null && target.end <= editor.length && editor.getText(target.start, target.end) === target.word
    }
    function correct(word) {
        if (targetHolds()) {
            editor.cursorPosition = editor.format.insertPlain(word, target.start, target.end)
            recheck()
        }
        editor.forceActiveFocus(Qt.PopupFocusReason)
    }
    function forget(word) {
        for (let i = misses.count - 1; i >= 0; i--)
            if (misses.get(i).word === word) misses.remove(i)
    }
    function ignore(word) {
        ignored = ignored.concat([word])
        forget(word)
        editor.forceActiveFocus(Qt.PopupFocusReason)
    }
    function addWord(word) {
        engine.addWord(word)
        forget(word)
        editor.forceActiveFocus(Qt.PopupFocusReason)
    }

    QtObject {
        id: memo
        property int request: -1
        // The answer being made into lines, and how many rows of it are done.
        property var rows: []
        property int applied: 0
        property int suggestRequest: -1
        property var point: null
        property int length: 0
        property bool typing: false
        property int lengthAtCaret: 0
        // Changes when the text's layout may have moved a word.
        property int layout: 0
    }
    Component.onCompleted: {
        memo.length = editor.length
        memo.lengthAtCaret = editor.length
        recheck()
    }
    onEngineChanged: recheck()

    Timer {
        id: batch
        interval: 0
        onTriggered: root.applyRows()
    }
    Timer {
        id: idle
        interval: 300
        onTriggered: root.recheck()
    }
    Connections {
        target: root.editor
        function onTextChanged() { root.edited() }
        function onCursorPositionChanged() {
            if (root.editor.length === memo.lengthAtCaret) memo.typing = false
            memo.lengthAtCaret = root.editor.length
        }
        function onActiveFocusChanged() { if (!root.editor.activeFocus) memo.typing = false }
        function onVisibleChanged() { if (root.editor.visible) root.recheck() }
        function onWidthChanged() { memo.layout++ }
        function onContentHeightChanged() { memo.layout++ }
    }
    Connections {
        target: root.engine
        ignoreUnknownSignals: true
        function onChecked(request, found) { if (request === memo.request) root.apply(JSON.parse(found)) }
        function onSuggested(request, words) { if (request === memo.suggestRequest) root.showMenu(JSON.parse(words)) }
        function onWordsChanged() { root.recheck() }
        function onLanguageChanged() { if (!root.active) misses.clear() }
    }
    onIgnoredChanged: if (ignored.length === 0) recheck()

    ListModel { id: misses }

    // The lines: one short GPU-drawn wave per word, placed where the text layout puts the word.
    Repeater {
        model: misses
        delegate: ShaderEffect {
            required property int start
            required property int end
            // Clamped: the layout can change before the edit that moves the words is known.
            readonly property rect from: { memo.layout; return root.editor.positionToRectangle(Math.min(start, root.editor.length)) }
            readonly property rect to: { memo.layout; return root.editor.positionToRectangle(Math.min(end, root.editor.length)) }
            readonly property bool typed: memo.typing && start <= root.editor.cursorPosition && root.editor.cursorPosition <= end
            // A word the line wraps inside (a long one) is marked to the end of its first line.
            x: from.x
            y: Math.round(from.y + from.height - 2)
            width: Math.max(2, (to.y === from.y ? to.x : root.editor.width - root.editor.rightPadding) - from.x)
            height: 4
            visible: root.active && !typed
            readonly property color color: Theme.danger
            readonly property size size: Qt.size(width, height)
            readonly property real period: 4
            readonly property real thickness: 1.25
            fragmentShader: "qrc:/qt/qml/Hyperbox/Ui/qml/foundation/shaders/spellwave.frag.qsb"
            Rectangle {
                visible: !Graphics.shaders
                anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                height: 1
                color: parent.color
            }
        }
    }

    // A right click on a misspelled word; elsewhere it does what it did before.
    TapHandler {
        acceptedButtons: Qt.RightButton
        onTapped: point => root.openAt(root.editor.positionAt(point.position.x, point.position.y), { x: point.position.x, y: point.position.y })
    }
    Shortcut {
        sequences: ["Menu", "Shift+F10"]
        enabled: root.active && root.editor.activeFocus && root.missAt(root.editor.cursorPosition) !== null
        onActivated: root.openAt(root.editor.cursorPosition, null)
    }

    // Where the keyboard's menu opens: under the word.
    Item {
        id: wordMark
        readonly property rect at: root.target ? root.editor.positionToRectangle(Math.min(root.target.start, root.editor.length)) : Qt.rect(0, 0, 0, 0)
        x: at.x
        y: at.y
        width: 1
        height: at.height
    }
    // Made on first use: most drafts have no menu open.
    Loader {
        id: menuLoader
        active: false
        sourceComponent: Menu {
            objectName: "spellingMenu"
            implicitWidth: 220
            MenuText {
                visible: root.suggestions.length === 0
                height: visible ? implicitHeight : 0
                text: qsTr("No suggestions")
            }
            Repeater {
                model: root.suggestions
                delegate: MenuItem {
                    required property string modelData
                    objectName: "spellingSuggestion"
                    text: modelData
                    onTriggered: root.correct(modelData)
                }
            }
            MenuSeparator {}
            MenuItem {
                objectName: "spellingAdd"
                text: qsTr("Add to dictionary")
                onTriggered: root.addWord(root.target.word)
            }
            MenuItem {
                objectName: "spellingIgnore"
                text: qsTr("Ignore")
                onTriggered: root.ignore(root.target.word)
            }
        }
    }
}
