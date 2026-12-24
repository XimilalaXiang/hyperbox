import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// Settings: the section list in the sidebar column and the section's page (SettingsPages). In a
// narrow window there is one column: the section list is a page, and a section opens over it.
// Esc, Ctrl , or "Back to mail" goes back to the mail; in a narrow window Esc on a section goes
// back to the list first.
AppFrame {
    id: root

    // Islands: the section list on the chrome, the pages as one island.
    islands: Theme.islands && width >= Theme.widthMedium
    readonly property bool narrow: Window.width > 0 && Window.width < Theme.widthMedium

    // QtCore Settings in Main.qml: { theme, density, motion } and { blockRemoteImages }.
    required property QtObject appearance
    required property QtObject privacy
    required property QtObject notifications
    required property QtObject desktop
    // Reader, search and text editor settings from Main.qml.
    required property QtObject advanced
    // { defaultReply: reply | replyAll } (QtCore Settings in Main.qml; the mail reads it).
    required property QtObject compose
    // { enabled, tool, model } (QtCore Settings in Main.qml): Settings › AI › AI in Hyperbox.
    required property QtObject ai
    // UpdateFlow (Main.qml): Settings › General.
    required property QtObject updates
    // SystemSetup (Main.qml): read again when Settings opens and each time the window comes to the
    // front, so a row changes as soon as the person comes back from the system's settings.
    property QtObject system: null
    Binding { target: pages; property: "system"; value: root.system; when: root.system !== null }
    Connections {
        target: root.Window.window
        enabled: root.system !== null
        function onActiveChanged() { if (root.Window.window.active) root.system.refresh() }
    }
    // The theme engine's state (Main.qml); null in tests that drive Settings alone.
    property ThemeState themeState: null

    readonly property alias section: pages.section
    onSectionChanged: if (section) Analytics.settingsPage(section)
    readonly property alias pages: pages

    // For tst_Settings.qml.
    readonly property alias nav: nav
    readonly property alias themeControl: pages.themeControl
    readonly property alias styleControl: pages.styleControl
    readonly property alias layoutControl: pages.layoutControl
    readonly property alias densityControl: pages.densityControl
    readonly property alias accountList: pages.accountList
    readonly property alias removeDialog: pages.removeDialog

    signal closed()
    signal themeEditRequested(var entry, bool copy)
    // The signature window for one address (artboard Signatures).
    signal signatureWindowRequested(real account, int tone, string address, string name)
    signal themeImportRequested(string source)
    signal readingPaneChosen(string value)
    // An account was added from Settings, with the calendars it connected.
    signal added(string name, var calendars)
    // "Open Outbox" in the remove dialog.
    signal openOutbox()
    // The bookings list in Calendar, from Settings › Booking.
    signal bookingRequested(string view)
    signal bookingBackToReply()
    signal bookingCompose(string text)
    signal bookingShareTimes()
    // Opens Settings › Booking at `page` ("setup", "editor" with `id`…); `reply`: the recipient
    // of the reply that started a setup.
    function openBooking(page, id = "", reply = "") {
        pages.openSection(qsTr("Booking"))
        pages.bookingPage.reply = reply
        pages.bookingPage.open(page, id)
    }

    // Each time Settings shows (Main keeps it while it is hidden): the system is read again, and
    // the keyboard starts on the current section. The mail's one-key shortcuts (E, J, R…) stay in
    // the hidden mail: a Shortcut does not follow its item's visibility, so Settings takes them.
    function opened() {
        root.system?.refresh()
        if (!narrow) nav.focusCurrent()
    }
    onVisibleChanged: if (visible) opened()
    Component.onCompleted: if (visible) opened()
    Keys.onShortcutOverride: event => event.accepted = event.text >= " " && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))

    // NavRouter's surface: Back goes one page back (an account to Accounts, a narrow section to the
    // list), then to the mail. There is no forward.
    readonly property bool canNavigateBack: visible && enabled && !pages.busy
    readonly property bool canNavigateForward: false
    function navigateBack() {
        if (!canNavigateBack) return
        if (pages.accountId >= 0) pages.accountId = -1
        else if (narrow && !pages.listOpen) pages.showList()
        else closed()
    }
    function navigateForward() {}

    Shortcut {
        sequence: "Esc"
        enabled: root.visible && root.enabled && !pages.busy
        onActivated: {
            if (root.narrow && !pages.listOpen) pages.showList()
            else root.closed()
        }
    }

    SettingsNav {
        id: nav
        visible: !root.narrow
        sections: pages.sections
        icons: pages.icons
        attention: BookingKit.paused ? { [qsTr("Booking")]: qsTr("Booking is paused") }
            : BookingKit.brokenConnection ? { [qsTr("Booking")]: qsTr("A calendar needs you to sign in again") } : ({})
        current: pages.section
        // No mark for a new version: the rail's More dot is the one mark.
        onSectionActivated: name => pages.openSection(name)
        onBackClicked: root.closed()
    }

    SettingsPages {
        id: pages
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.topMargin: root.islandGap
        Layout.bottomMargin: root.islandGap
        Layout.rightMargin: root.islandGap
        Layout.leftMargin: root.narrow ? root.islandGap : 0
        island: root.islands
        narrow: root.narrow
        onClosed: root.closed()
        appearance: root.appearance
        privacy: root.privacy
        notifications: root.notifications
        desktop: root.desktop
        advanced: root.advanced
        compose: root.compose
        ai: root.ai
        updates: root.updates
        themeState: root.themeState
        onThemeEditRequested: (entry, copy) => root.themeEditRequested(entry, copy)
        onSignatureWindowRequested: (account, tone, address, name) => root.signatureWindowRequested(account, tone, address, name)
        onThemeImportRequested: source => root.themeImportRequested(source)
        onReadingPaneChosen: v => root.readingPaneChosen(v)
        onAdded: (name, calendars) => root.added(name, calendars)
        onOpenOutbox: root.openOutbox()
        onBookingRequested: view => root.bookingRequested(view)
        onBookingBackToReply: root.bookingBackToReply()
        onBookingClosed: root.closed()
        onBookingCompose: text => root.bookingCompose(text)
        onBookingShareTimes: root.bookingShareTimes()
    }
}
