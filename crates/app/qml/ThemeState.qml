import QtQuick
import Hyperbox.Ui
import Hyperbox

// The theme in use (docs/adr/0019): Mode (system, dark, light) picks the version; the theme (and,
// for the light version, an optional other theme) picks the colors. Hyperbox is Theme.qml's own
// Dark and Light; every other theme puts its two palettes in Theme.systemPalettes, so the
// system-dark and system-light ids (and their shadow images) serve every theme the engine makes.
// The editor's draft wins while the editor is open.
QtObject {
    id: state

    // QtCore Settings in Main.qml: { mode, theme, themeLight }.
    required property QtObject appearance
    // What the last run showed, in QtCore Settings too: { dark, palettes }, the version and, as JSON,
    // { dark: { id, palette }, light: { id, palette } }. The engine needs seconds for the themes and
    // the desktop's answer takes a moment: until then the window shows these.
    required property QtObject lastShown

    readonly property var list: Themes.listJson ? JSON.parse(Themes.listJson) : []
    readonly property var desktopPalettes: DesktopTheme.palettesJson ? JSON.parse(DesktopTheme.palettesJson) : null
    readonly property bool desktopFound: DesktopTheme.origin !== ""
    // The version on show.
    readonly property string scheme: appearance.mode !== "system" ? appearance.mode
        : (DesktopTheme.ready ? DesktopTheme.dark : lastShown.dark) ? "dark" : "light"
    readonly property string activeId: idFor(scheme)
    // The editor's draft: { dark: { palette }, light: { palette }, version }, or null.
    property var draft: null

    // A short result for a theme's card in Settings ("Saved", "Imported").
    signal result(string id, string text)

    // A theme by id as the picker and the editor read it: { id, kind, name, origin, theme?, dark,
    // light }, each version holding a `palette`. Null while the list is still loading.
    function entry(id) {
        if (id === "hyperbox")
            return { id, kind: "builtin", name: "Hyperbox", origin: qsTr("Built-in"),
                     dark: { palette: Theme._palettes.dark }, light: { palette: Theme._palettes.light } }
        if (id === "desktop")
            return { id, kind: "desktop", name: qsTr("Desktop"), origin: DesktopTheme.origin,
                     dark: { palette: desktopPalettes?.["system-dark"] ?? Theme._palettes.dark },
                     light: { palette: desktopPalettes?.["system-light"] ?? Theme._palettes.light } }
        return list.find(e => e.id === id) ?? null
    }

    function idFor(version) {
        return version === "light" && appearance.themeLight !== "" ? appearance.themeLight : appearance.theme
    }

    // The palettes of the theme in use as Theme.systemPalettes takes them; null for Hyperbox, and
    // for a theme that is gone or not made yet and that the last run did not show.
    function activePalettes() {
        if (activeId === "hyperbox") return null
        if (activeId === "desktop" ? DesktopTheme.ready : Themes.listJson !== "") {
            const e = entry(activeId)
            return e && { "system-dark": e.dark.palette, "system-light": e.light.palette }
        }
        const last = JSON.parse(lastShown.palettes)[scheme]
        return last?.id === activeId ? { ["system-" + scheme]: last.palette } : null
    }

    // Keeps what is on show for the next start: both versions, as the desktop can change between
    // light and dark while Hyperbox is closed.
    function remember() {
        const palettes = JSON.parse(lastShown.palettes)
        for (const version of ["dark", "light"]) {
            const id = idFor(version)
            if (id === "hyperbox") delete palettes[version]
            else if (id === "desktop" ? DesktopTheme.ready : Themes.listJson !== "") {
                const e = entry(id)
                if (e) palettes[version] = { id, palette: e[version].palette }
                else delete palettes[version]
            }
        }
        lastShown.palettes = JSON.stringify(palettes)
        if (appearance.mode !== "system" || DesktopTheme.ready) lastShown.dark = scheme === "dark"
    }

    // The theme in use has the colors that are on show already: a change needs no fade.
    function onShow() {
        const palettes = activePalettes()
        if (!palettes) return Theme.current === scheme
        const id = "system-" + scheme
        return Theme.current === id && JSON.stringify(Theme.systemPalettes[id]) === JSON.stringify(palettes[id])
    }

    // Puts the theme in use (or the draft) on Theme. Main runs it inside the ThemeStage fade.
    function applyNow() {
        if (draft) {
            Theme.systemPalettes = { "system-dark": draft.dark.palette, "system-light": draft.light.palette }
            Theme.current = "system-" + draft.version
            return
        }
        const palettes = activePalettes()
        if (palettes) Theme.systemPalettes = palettes
        Theme.current = palettes ? "system-" + scheme : scheme
        remember()
    }

    // Runs a Themes op on its worker; `done(answer)` gets the JSON answer ({ error } on failure).
    property int _request: 0
    property var _pending: ({})
    function call(op, args, done) {
        const id = ++_request
        _pending[id] = done
        Themes.call(id, op, JSON.stringify(args ?? {}))
    }
    readonly property Connections _answers: Connections {
        target: Themes
        function onAnswered(request, json) {
            const done = state._pending[request]
            delete state._pending[request]
            if (done) done(JSON.parse(json))
        }
    }

    // The settings of releases before the theme engine: theme was system | dark | light.
    function migrate() {
        const old = appearance.theme
        if (old === "system" || old === "dark" || old === "light") {
            appearance.mode = old
            appearance.theme = old === "system" ? "desktop" : "hyperbox"
        }
    }
}
