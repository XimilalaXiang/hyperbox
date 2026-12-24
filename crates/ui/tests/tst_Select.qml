import QtQuick
import QtTest
import Hyperbox.Ui
import "support"

// Run by crates/app/tests/qml.rs. Select: every row of its README's interaction table
// with real clicks and keys: a click, Space, Enter, Up and Down open the list on the value; Up,
// Down, Home and End skip a disabled option; letters jump; Enter and a click choose and give the
// focus back; a disabled option ignores its click; Esc keeps the value and stays out of the window's
// own Esc; Tab closes and moves on.
// The field and inline looks per state, and a disabled Select does not open. The list is made on
// the first open, not before.
Item {
    id: test
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function same(a, b) {
        return Qt.colorEqual(a, b)
    }
    function click(item) {
        events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function key(k, modifiers) {
        events.keyClick(k, modifiers ?? Qt.NoModifier, -1)
    }
    function option(i) {
        return select.list.contentItem.itemAtIndex(i)
    }
    // The dot an AccountMark draws: its first visible part (a photo, an icon or a letter takes
    // the dot's place, hidden when the value has none).
    function dot(mark) {
        return Array.from(mark.children).find(c => c.visible)
    }
    function focused() {
        return test.Window.activeFocusItem
    }
    TestEvent { id: events }
    // The window behind the list has an Esc of its own, as Settings has.
    property int windowEscapes: 0
    Shortcut { sequence: "Esc"; onActivated: test.windowEscapes++ }

    property var chosen: []

    Column {
        x: 40
        y: 40
        spacing: 16

        Select {
            id: select
            width: 320
            label: "Sync window"
            value: 30
            options: [
                { value: 14, label: "14 days" }, { value: 30, label: "30 days" }, { value: 90, label: "90 days" },
                { value: 365, label: "1 year" }, { value: 0, label: "All mail", disabled: true, reason: "This server keeps 1 year of mail." }]
            onActivated: v => {
                test.chosen.push(v)
                value = v
            }
        }
        TextField { id: after; width: 320; label: "Name" }
        Select { id: off; width: 320; label: "Account"; options: ["Gmail", "Work"]; enabled: false }
        Select { id: inline; variant: "inline"; label: "From"; options: ["Gmail", "Work"]; value: "Gmail" }
        Select { id: shortValue; width: 330; label: "Short"; options: ["14 days"]; value: "14 days" }
        Select { id: placeholder; width: 330; label: "Empty"; options: ["Gmail"]; placeholder: "Choose an account" }
        Select { id: withHint; width: 330; label: "Hint"; options: [{ value: 1, label: "Work", hint: "work@example.com", account: 3 }]; value: 1 }
        // Calendars of one account: each option's mark has the calendar's own color, a
        // filled dot even for a ring tone.
        Select {
            id: colored; width: 330; label: "Calendar"; value: "c:1"
            options: [{ value: "c:1", label: "Launches", account: 6, color: "#e05a2b" },
                      { value: "c:2", label: "Subscriptions", account: 6, color: "#3a6fd8" }]
        }
        Select { id: longValue; width: 330; label: "Long"; options: ["A value much longer than the field can show in one line of text"]; value: "A value much longer than the field can show in one line of text" }
    }

    Component.onCompleted: {
        // Looks, from bundle.css: the field box, its border per state, and the inline fill.
        const box = select.trigger.background
        check(box.implicitHeight === Theme.controlMd && box.border.width === 1 && same(box.border.color, Theme.lineStrong) && box.color.a === 0, "field: 32 px, line-strong border, no fill")
        check(off.trigger.background.border.color !== undefined && same(off.trigger.background.color, Theme.surface) && same(off.trigger.background.border.color, Theme.line), "disabled: surface box, line border")
        check(inline.trigger.background.implicitHeight === 28 && inline.trigger.background.border.width === 0 && inline.trigger.leftInset === -8, "inline: 28 px, no border, its fill 8 px to the left")
        check(inline.trigger.Accessible.name === "From" && inline.trigger.Accessible.role === Accessible.ComboBox, "inline is named From")
        // The chevron follows the field, not the text: its right edge is 10 px inside the border
        // (.hb-select--field padding 0 10px 0 12px, plus the 1 px border) for a short value, a
        // placeholder, a value with a hint and a value too long for the field.
        for (const s of [shortValue, placeholder, withHint, longValue]) {
            const chevron = s.trigger.contentItem.children[s.trigger.contentItem.children.length - 1]
            const right = chevron.mapToItem(s.trigger, chevron.width, 0).x
            check(right === s.trigger.width - 10, `the chevron sits at the right padding for "${s.current ? s.current.label : s.placeholder}": ${right} of ${s.trigger.width}`)
        }
        // The list is made on the first open (a popup makes its content when it is made).
        check(select.list === null && inline.list === null, "no list before the first open")
        select.trigger.forceActiveFocus(Qt.TabFocusReason)
    }

    StepDriver {
        id: driver
        timeout: 3000
        steps: [
            { what: "a click on the trigger opens the list on the value",
              until: () => true,
              then: () => test.click(select.trigger) },
            { what: "the list opens", until: () => select.list.opened,
              then: () => {
                  check(select.list.currentIndex === 1, "the keyboard is on the value, 30 days")
                  check(same(select.trigger.background.border.color, Theme.accentSolid), "open: accent-solid border")
                  check(option(1).checked && !option(0).checked, "the value has the check")
                  check(same(option(1).background.color, Theme.surfaceRaisedSelected), "the current option has the palette's fill")
                  test.key(Qt.Key_Down)
                  test.key(Qt.Key_Down)
                  check(select.list.currentIndex === 3, "Down moves the current option")
                  test.key(Qt.Key_Down)
                  check(select.list.currentIndex === 3, "Down skips the disabled last option")
                  test.key(Qt.Key_Home)
                  check(select.list.currentIndex === 0, "Home goes to the first option")
                  test.key(Qt.Key_End)
                  check(select.list.currentIndex === 3, "End goes to the last option that can be chosen")
                  test.key(Qt.Key_9)
                  check(select.list.currentIndex === 2, "a typed letter moves to the option that starts with it")
                  test.key(Qt.Key_Return)
              } },
            { what: "Enter chooses and closes", until: () => !select.list.visible,
              then: () => {
                  check(test.chosen.length === 1 && test.chosen[0] === 90, "activated(90) once")
                  check(select.trigger.activeFocus, "the focus is back on the trigger")
                  test.key(Qt.Key_Down)
              } },
            { what: "Down on the closed trigger opens the list", until: () => select.list.opened,
              then: () => {
                  check(select.value === 90 && test.chosen.length === 1, "Down only opens")
                  test.key(Qt.Key_Up)
                  test.key(Qt.Key_Escape)
                  check(test.windowEscapes === 0, "Esc is the list's, not the window's")
              } },
            { what: "Esc closes with no change", until: () => !select.list.visible,
              then: () => {
                  check(select.value === 90 && test.chosen.length === 1, "Esc keeps the value")
                  check(select.trigger.activeFocus, "the focus is back on the trigger")
                  test.key(Qt.Key_Space)
              } },
            { what: "Space opens the list", until: () => select.list.opened,
              then: () => test.key(Qt.Key_Tab) },
            { what: "Tab closes the list and moves on", until: () => !select.list.visible,
              then: () => {
                  check(after.input.activeFocus, "the focus moved to the next field")
                  check(test.chosen.length === 1, "Tab chose nothing")
                  test.click(select.trigger)
              } },
            { what: "a click opens it again", until: () => select.list.opened,
              then: () => {
                  test.click(option(4))
                  check(select.list.visible && test.chosen.length === 1, "a click on the disabled option does nothing")
                  test.click(option(0))
              } },
            { what: "a click on an option chooses it", until: () => !select.list.visible,
              then: () => {
                  check(test.chosen.length === 2 && select.value === 14, "activated(14) on a click")
                  check(select.trigger.activeFocus, "the focus is back on the trigger")
                  test.click(off.trigger)
              } },
            { what: "a disabled Select does not open", until: () => true,
              then: () => {
                  check(!off.open && off.list === null, "the disabled Select stays closed and makes no list")
                  const mark = dot(colored.trigger.contentItem.children[0])
                  check(same(mark.color, "#e05a2b") && mark.border.width === 0, "the trigger's mark is the value's own color, filled")
                  test.click(colored.trigger)
              } },
            { what: "each option's mark has its own color", until: () => colored.list.opened,
              then: () => {
                  const marks = [0, 1].map(i => dot(colored.list.contentItem.itemAtIndex(i).contentItem.children[1]))
                  check(same(marks[0].color, "#e05a2b") && same(marks[1].color, "#3a6fd8"), "each option shows its calendar's color")
                  test.key(Qt.Key_Escape)
              } },
            { what: "Esc closes the colored list", until: () => !colored.list.visible,
              then: () => {} },
        ]
    }
}
