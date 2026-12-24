import QtQuick
import Hyperbox
import Hyperbox.Ui

// The one command palette (Ctrl K) of the window. Each page and the window give CommandSource
// items; the palette shows the groups of the active ones in rank order: the focus and the
// selection first, then the page, then the actions of the whole app.
Item {
    id: center

    property var sources: []
    // Ctrl K opens the palette: the page on show lets it (not while a dialog or a compose sheet
    // takes the keys).
    property bool keysEnabled: false
    readonly property bool opened: box.visible
    readonly property alias commandPalette: box

    // The active sources by rank; sources of one rank keep their order.
    readonly property var activeSources: sources.map((source, index) => ({source, index}))
        .filter(entry => entry.source?.active)
        .sort((a, b) => a.source.rank - b.source.rank || a.index - b.index)
        .map(entry => entry.source)

    // The groups of `sources` (in rank order) whose items match `query`, each `id` once: the source
    // of the lowest rank keeps it, whether or not it matches.
    function collect(sources, query) {
        const text = query.trim().toLocaleLowerCase()
        // `keywords`: words the item answers to but does not show (a Settings section's summary).
        const matches = item => (item.label + " " + (item.hint ?? "") + " " + (item.keywords ?? "")).toLocaleLowerCase().includes(text)
        const taken = new Set()
        const result = []
        for (const source of sources) {
            const groups = source.groups()
            const own = new Set()
            for (const group of groups) {
                const items = group.items.filter(item => !item.id || !taken.has(item.id))
                for (const item of items) if (item.id) own.add(item.id)
                const shown = items.filter(matches)
                if (shown.length) result.push({title: group.title, items: shown})
            }
            for (const id of own) taken.add(id)
        }
        return result
    }
    // `via`: the path that opened it (Ctrl K by default), for the usage count.
    function open(via = "shortcut") {
        Analytics.count("palette", via)
        for (const source of activeSources) source.prepare?.()
        box.query = ""
        box.open()
        box.input.forceActiveFocus()
    }
    function showShortcuts() {
        box.close()
        activeSources.find(source => source.showShortcuts)?.showShortcuts("palette")
    }

    KeyAction { action: "app.commandPalette"; firstKeyInMenu: Platform.nativeMenuBar; enabled: center.keysEnabled && !box.visible; onActivated: center.open() }

    CommandPalette {
        id: box
        objectName: "commandPalette"
        prefix: center.activeSources.find(source => source.prefix)?.prefix ?? ""
        placeholder: center.activeSources.find(source => source.placeholder)?.placeholder ?? qsTr("Type a command")
        shortcutLink: center.activeSources.some(source => source.showShortcuts)
        // The groups on show when the palette starts to close: the picked command can change what
        // the sources list, and the list must not change while it fades out.
        property var leaving: null
        groups: leaving ?? (visible ? center.collect(center.activeSources, query) : [])
        onAboutToHide: leaving = groups
        onAboutToShow: leaving = null
        onClosed: leaving = null
        onActivated: item => Qt.callLater(item.run)
        onShortcutsRequested: center.showShortcuts()
    }
}
