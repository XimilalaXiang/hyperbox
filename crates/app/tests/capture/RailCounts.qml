import QtQuick
import Hyperbox.Ui

// Capture driver for the numbers in the app rail: no account chosen, then each kind of account
// chosen, with numbers of every length, a problem and no mail.
//   hb capture crates/app/tests/capture/RailCounts.qml /tmp/rail-dark.png 456 640 dark
Rectangle {
    id: test
    property bool busy: true
    color: Theme.canvas

    readonly property var accounts: [
        { tone: 1, name: "Gmail", unread: 1 }, { tone: 2, name: "Fastmail", unread: 42 },
        { tone: 3, name: "Work", unread: 128 }, { tone: 4, name: "Outlook", unread: 1234 },
        { tone: 5, name: "Lists", unread: 14321 }, { tone: 6, name: "Home", unread: 0 },
        { tone: 7, name: "Studio", unread: 3, health: "signIn", healthText: "Sign-in expired" }
    ]

    Row {
        Repeater {
            model: [{ mail: 3, chosen: -1 }, { mail: 42, chosen: 0 }, { mail: 128, chosen: 1 },
                { mail: 1234, chosen: 2 }, { mail: 14321, chosen: 4 }, { mail: 0, chosen: 6 }]
            delegate: AppRail {
                required property var modelData
                height: test.height
                countUnread: true
                mailCount: modelData.mail
                scopeIndex: modelData.chosen
                accounts: test.accounts
            }
        }
    }

    Timer {
        interval: 600
        running: true
        onTriggered: test.busy = false
    }
}
