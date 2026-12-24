import QtQuick

// The Settings sections: their order, icons and one-line summaries. The Settings pages show them
// in the nav; the command palette lists them and finds a section by its summary ("theme" finds
// Appearance), also while Settings is closed. A plain object, made where it is used.
QtObject {
    readonly property var names: [qsTr("General"), qsTr("Appearance"), qsTr("Keyboard"), qsTr("Accounts"), qsTr("Notifications"),
        qsTr("Privacy"), qsTr("Booking"), qsTr("AI"), qsTr("Advanced"), qsTr("About")]
    readonly property var icons: ({ [qsTr("General")]: "sliders", [qsTr("Appearance")]: "droplet", [qsTr("Keyboard")]: "keyboard", [qsTr("Accounts")]: "people",
        [qsTr("Notifications")]: "bell", [qsTr("Privacy")]: "shield", [qsTr("Booking")]: "link", [qsTr("AI")]: "bot", [qsTr("Advanced")]: "settings",
        [qsTr("About")]: "info" })
    readonly property var summaries: ({ [qsTr("General")]: qsTr("Startup, sender photos, updates and usage data"),
        [qsTr("Appearance")]: qsTr("Theme, style, layout, mail list and messages"), [qsTr("Keyboard")]: qsTr("Keys for each action, and keys of your own"),
        [qsTr("Accounts")]: qsTr("Your accounts and sync"),
        [qsTr("Notifications")]: qsTr("New mail and bookings"), [qsTr("Privacy")]: qsTr("Remote images"),
        [qsTr("Booking")]: qsTr("Link, event types and hours"), [qsTr("AI")]: qsTr("Agents that use your mail and calendar"),
        [qsTr("Advanced")]: qsTr("Message loading, search and editor"),
        [qsTr("About")]: qsTr("Version, what is new and source code") })
}
