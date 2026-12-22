import QtQuick
import Hyperbox
import "../../../ui/tests/support"

// Run by crates/app/tests/qml.rs. Settings › Notifications tells an unanswered system query apart
// from notifications that are on or off.
Item {
    id: test
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    function findIn(item, match) {
        if (!item) return null
        if (match(item)) return item
        for (const child of item.children ?? []) {
            const found = findIn(child, match)
            if (found) return found
        }
        return null
    }
    function named(name) {
        return findIn(main.contentItem, c => c.objectName === name)
    }
    function pages() {
        return findIn(main.contentItem, c => c.sectionPages !== undefined && c.openAccount !== undefined)
    }
    property var row: null

    Main { id: main; width: 1280; height: 860 }

    QtObject {
        id: fakeSystem
        property string defaultMail: "ok"
        readonly property string mailHandler: "Mail"
        property string login: "ok"
        readonly property bool loginItem: false
        property string notifications: "unknown"
        property bool bannersOff: false
        property string badge: "unknown"
        readonly property string tray: "unknown"
        readonly property bool opensSettings: true
        function refresh() {}
        function askNotifications() {}
        function makeDefaultMail() {}
        function openSettings(check) {}
    }

    StepDriver {
        id: driver
        windows: [main]
        timeout: 5000
        steps: [
            { what: "the app is up", until: () => main.visible && main.mailOpen,
              then: () => main.openSettingsSection(qsTr("Notifications")) },
            { what: "Notifications shows", until: () => main.settingsOpen && !!test.pages() && test.pages().section === "Notifications",
              then: () => {
                  test.pages().system = fakeSystem
                  fakeSystem.notifications = "unknown"
                  test.row = test.named("systemNotifyRow")
              } },
            { what: "an unanswered query is unknown, not off or on", until: () => test.row && test.row.state === "unknown",
              then: () => {
                  check(test.row.status === "warning", "unknown has a warning mark, got " + test.row.status)
                  check(test.row.description === "Hyperbox cannot determine the notification status. Check System Settings.",
                        "unknown description, got " + test.row.description)
                  check(test.named("systemNotificationSettings").visible, "System Settings can still open")
                  fakeSystem.notifications = "needsYou"
              } },
            { what: "a disabled app says it is turned off", until: () => test.row.state === "needsYou",
              then: () => {
                  check(test.row.status === "warning", "off has a warning mark, got " + test.row.status)
                  check(test.row.description === "Turned off in System Settings. New mail shows no banner.",
                        "off description, got " + test.row.description)
                  fakeSystem.notifications = "ok"
              } },
            { what: "an allowed app says it shows banners", until: () => test.row.state === "ok",
              then: () => {
                  check(test.row.status === "", "on has no warning mark, got " + test.row.status)
                  check(test.row.description === "Your system shows Hyperbox banners and plays their sound.",
                        "on description, got " + test.row.description)
                  check(!test.named("systemAllowNotifications").visible, "no Allow button after the answer")
              } }
        ]
    }
}
