import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"

// Ctrl K on the real window (the capture tool's demo account): one palette on every page, with
// the page's actions first and the whole app's after them.
Item {
    id: test
    readonly property bool busy: driver.busy
    property var main
    property var shell
    property var calendar
    property var settings
    readonly property var box: main?.contentItem.children.find(c => c.commandPalette !== undefined)?.commandPalette ?? null
    property bool emptied: false
    Connections {
        target: test.box
        function onGroupsChanged() { if (test.box.visible && !test.box.groups.length) test.emptied = true }
    }
    Component { id: windowComponent; Main {} }
    Component.onCompleted: main = windowComponent.createObject(test)
    TestEvent { id: input }

    function find(item, predicate) {
        if (!item) return null
        if (predicate(item)) return item
        for (const child of item.children) {
            const found = find(child, predicate)
            if (found) return found
        }
        return null
    }
    function check(ok, message) { if (!ok) throw Error(message) }
    function key(code, modifiers = Qt.NoModifier) { input.keyClick(code, modifiers, -1) }
    function type(text) { for (const c of text) input.keyClickChar(c, Qt.NoModifier, -1) }
    function titles() { return box.groups.map(g => g.title).join(",") }

    StepDriver {
        id: driver
        windows: test.main ? [test.main] : []
        interval: 35
        timeout: 5000
        steps: [
            { what: "mail starts", until: () => {
                test.shell = find(main.contentItem, item => item.item?.listPane)?.item
                // "New event" shows once the calendar page (built after the mail) has a calendar.
                test.calendar = find(main.contentItem, item => item.objectName === "calendarLoader")?.item
                return !!shell?.mailboxChosen && shell.currentThread >= 0 && shell.mailKeys && !!calendar?.defaultCalendar
            }, then: () => {
                Theme.motionScale = 0
                shell.listPane.listView.forceActiveFocus()
                key(Qt.Key_K, Qt.ControlModifier)
            } },
            { what: "Mail: the thread's actions, Mail, then the app", until: () => box.opened && box.groups.length > 0 && box.groups[0].title === "Actions", then: () => {
                check(titles().startsWith("Actions,Mail,Folders,Workspace,Appearance"), "Mail groups, got " + titles())
                check(box.items.find(i => i.label === "Go to Mail").current, "Mail is the page on show")
                type("new event")
                key(Qt.Key_Return)
            } },
            { what: "New event opens Calendar with a new event", until: () => !box.visible && main.displayingCalendar && calendar.creating, then: () => key(Qt.Key_Escape) },
            { what: "the new event closes", until: () => !calendar.creating && calendar.paletteKeys, then: () => key(Qt.Key_K, Qt.ControlModifier) },
            { what: "Calendar: Calendar, then the app", until: () => box.opened && box.groups.length > 0, then: () => {
                check(titles().startsWith("Calendar,Workspace,Appearance"), "Calendar groups, got " + titles())
                check(box.items.find(i => i.label === "Go to Calendar").current, "Calendar is the page on show")
                key(Qt.Key_Escape)
            } },
            { what: "Settings opens", until: () => !box.visible, then: () => key(Qt.Key_Comma, Qt.ControlModifier) },
            { what: "Settings: its sections, then the app", until: () => {
                test.settings = find(main.contentItem, item => item.pages?.sections !== undefined && item.visible)
                return main.settingsOpen && !!settings
            }, then: () => key(Qt.Key_K, Qt.ControlModifier) },
            { what: "the Settings palette", until: () => box.opened && box.groups.length > 0, then: () => {
                check(titles().startsWith("Settings,Workspace,Appearance"), "Settings groups, got " + titles())
                type("notifications")
                key(Qt.Key_Return)
            } },
            { what: "the palette opens a section", until: () => !box.visible && settings.pages.section === "Notifications", then: () => {
                key(Qt.Key_Comma, Qt.ControlModifier)
            } },
            { what: "Settings closes to Calendar", until: () => !main.settingsOpen && main.displayingCalendar && calendar.paletteKeys,
              then: () => key(Qt.Key_K, Qt.ControlModifier) },
            { what: "Go to Mail", until: () => box.opened && box.groups.length > 0, then: () => {
                type("go to mail")
                key(Qt.Key_Return)
            } },
            { what: "the palette opens Mail", until: () => !box.visible && !main.calendarOpen && shell.mailKeys, then: () => key(Qt.Key_K, Qt.ControlModifier) },
            { what: "Mail's palette, with its fade", until: () => box.opened && box.groups.length > 0, then: () => {
                Theme.motionScale = 1
                type("below the list")
                check(box.items.length === 1, "one command, got " + box.items.length)
                emptied = false
                key(Qt.Key_Return)
            } },
            // The command leaves the list when it runs; the palette is still on screen then.
            { what: "the picked command stays until the palette is gone", until: () => !box.visible && shell.readingPane === "bottom", then: () => {
                Theme.motionScale = 0
                check(!emptied, "the palette showed no matches while it closed")
            } }
        ]
    }
}
