import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Settings › Appearance › Text › Font (artboard FontPicker): the
// trigger opens a picker with its search field focused; Geist (Default) and System font come
// first, then the computer's families; typing filters them, Down moves the current row and the
// preview follows it, Enter picks; Esc closes with no change, and the window's own Esc does not
// run. A saved family that is gone is `missing`. The text scale reaches every text style.
Item {
    id: test
    width: 700
    height: 700
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    TestEvent { id: events }
    // The window behind the picker has an Esc of its own, as Settings has.
    property int windowEscapes: 0
    Shortcut { sequence: "Esc"; onActivated: test.windowEscapes++ }

    property string chosen: ""
    property int activations: 0

    FontChoice {
        id: choice
        x: 400
        y: 40
        width: 240
        value: test.chosen
        onActivated: v => { test.chosen = v; test.activations++ }
    }
    FontChoice {
        id: gone
        value: "No Such Family Anywhere"
    }

    readonly property var picker: choice.list
    function field() { return picker.contentItem.children.find(c => c.objectName === "fontSearch") }
    function rows() { return picker.rows }
    function type(text) { for (const c of text) events.keyClick(c.charCodeAt(0) - 32, Qt.NoModifier, -1) }

    Component.onCompleted: {
        check(gone.missing, "a family that is not installed is missing")
        check(!choice.missing, "the default font is never missing")
        const size = Theme.text.row.font.pixelSize
        Theme.textScale = 1.125
        check(Theme.text.row.font.pixelSize === Math.round(size * 1.125), "the scale reaches the text styles: " + Theme.text.row.font.pixelSize)
        check(Theme.px(16) === 18, "px() scales a size outside the styles")
        Theme.textScale = 1
        Theme.uiFont = "Geist Mono"
        check(Theme.text.body.font.family === "Geist Mono", "uiFont is the styles' family")
        Theme.uiFont = ""
    }

    StepDriver {
        id: driver
        timeout: 5000
        steps: [
            { what: "open", until: () => FontCatalog.ready || true,
              then: () => events.mouseClick(choice.trigger, 20, 10, Qt.LeftButton, Qt.NoModifier, -1) },
            { what: "the picker opens with the search focused and the pinned rows first",
              until: () => test.picker && test.picker.opened && FontCatalog.ready,
              then: () => {
                  check(test.field().input.activeFocus, "the search field has the focus")
                  const r = test.rows()
                  check(r[0].value === "" && r[0].hint === "Default", "Geist (Default) is first")
                  check(r[1].value === "system" && r[1].family === FontCatalog.systemFamily, "System font is second")
                  check(r.length > 2, "the computer's families follow: " + r.length)
                  check(test.picker.currentIndex === 0, "the current row is the value")
                  events.keyClick(Qt.Key_Escape, Qt.NoModifier, -1)
                  check(test.windowEscapes === 0, "Esc is the picker's, not the window's")
              } },
            { what: "Esc closes with no change", until: () => !test.picker.visible,
              then: () => {
                  check(test.activations === 0, "Esc picks nothing")
                  check(choice.trigger.activeFocus, "the focus is back on the trigger")
                  events.keyClick(Qt.Key_Down, Qt.NoModifier, -1)
              } },
            { what: "typing filters; Down moves the preview", until: () => test.picker.opened,
              then: () => {
                  test.type("mono")
                  const r = test.rows()
                  check(r.length > 0 && r.every(x => x.label.toLowerCase().includes("mono")), "only matching families: " + r.map(x => x.label))
                  check(!r.some(x => x.value === "system"), "the pinned rows hide while searching")
                  check(test.picker.previewFamily === r[0].family, "the preview shows the first match")
                  if (r.length > 1) {
                      events.keyClick(Qt.Key_Down, Qt.NoModifier, -1)
                      check(test.picker.previewFamily === r[1].family, "the preview follows Down")
                  }
                  events.keyClick(Qt.Key_Return, Qt.NoModifier, -1)
              } },
            { what: "Enter picks the current family", until: () => !test.picker.visible,
              then: () => {
                  check(test.activations === 1 && test.chosen.toLowerCase().includes("mono"), "the family is chosen: " + test.chosen)
                  events.mouseClick(choice.trigger, 20, 10, Qt.LeftButton, Qt.NoModifier, -1)
              } },
            { what: "no match says so", until: () => test.picker.opened,
              then: () => {
                  test.type("zzqqxx")
                  const empty = test.picker.contentItem.children.find(c => c.objectName === "fontEmpty")
                  check(test.rows().length === 0 && empty.visible && empty.text.indexOf("zzqqxx") >= 0, "the empty line names the query")
                  events.keyClick(Qt.Key_Escape, Qt.NoModifier, -1)
              } },
            { what: "closed", until: () => !test.picker.visible, then: () => {} },
        ]
    }
}
