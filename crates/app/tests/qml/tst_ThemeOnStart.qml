import QtCore
import QtQuick
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. The first frame has the theme in use, from what the last run
// showed: the engine makes the themes' colors after the window is up. Then the engine's own colors
// replace them, and Main keeps those for the next start.
Item {
    id: test
    readonly property bool busy: driver.busy
    readonly property var main: mainWindow.item
    property string firstCanvas

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }

    Settings { id: saved; location: AppInfo.settingsFile }
    Loader { id: mainWindow; active: false; source: "qrc:/qt/qml/Hyperbox/qml/Main.qml" }
    Connections {
        target: test.main
        function onVisibleChanged() {
            if (test.main.visible && test.firstCanvas === "") test.firstCanvas = Theme.canvas.toString()
        }
    }
    Component.onCompleted: {
        // A color no theme has, so it can only come from the last run.
        const palette = Object.assign({}, Theme._palettes.light, { canvas: "#f0e1d2" })
        saved.setValue("appearance/mode", "light")
        saved.setValue("appearance/theme", "stock:everforest")
        saved.setValue("lastShownTheme/palettes", JSON.stringify({ light: { id: "stock:everforest", palette } }))
        saved.sync()
        mainWindow.active = true
    }

    function stored(version) { return JSON.parse(saved.value("lastShownTheme/palettes", "{}"))[version] }
    function made(version) { return JSON.parse(Themes.listJson).find(e => e.id === "stock:everforest")[version].palette }

    StepDriver {
        id: driver
        windows: [test.main]
        timeout: 12000
        steps: [
            { what: "the window shows", until: () => test.firstCanvas !== "",
              then: () => test.check(test.firstCanvas === "#f0e1d2", "the first frame has the last run's colors, got " + test.firstCanvas) },
            { what: "the engine's colors replace them", until: () => Themes.listJson !== "" && Theme.current === "system-light"
                      && Qt.colorEqual(Theme.canvas, test.made("light").canvas) },
            { what: "both versions are kept for the next start", until: () => test.stored("light")?.palette.canvas === test.made("light").canvas
                      && test.stored("dark")?.palette.canvas === test.made("dark").canvas }
        ]
    }
}
