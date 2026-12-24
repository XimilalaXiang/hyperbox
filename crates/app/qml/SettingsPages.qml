import QtCore
import QtQuick
import QtQuick.Layouts
import Hyperbox
import Hyperbox.Ui

// The pages of Settings (Hyperbox Screens, page Settings: SettingsLayout): General, Appearance,
// Accounts, Notifications, Privacy, Booking and About, an account's page over Accounts, and in a
// narrow window the section list as a page of its own. Each page is a centered column of groups,
// each group a card of rows. Changes apply at once and show no toast (except turning usage data
// off); an error shows an error toast.
//
// Not shown until the app can honor them (no dead controls): Accent and Quiet mode, "Allowed
// senders", the account page's "Edit" server and "Change password" (no flows yet), and the
// "no notification service" warning (the app cannot see that state yet).
Item {
    id: root

    // Islands: each page is an island (rounded corners).
    property bool island: false
    // A narrow window: the section list is the first page, and a section opens over it.
    property bool narrow: false
    // { mode: system | dark | light, theme, themeLight, density: compact | comfortable,
    //   motion: system | full | reduced, hideTitleBar, smoothScrolling, sidebarCounts: new | unread } (QtCore Settings in Main.qml).
    required property QtObject appearance
    // The theme engine's state (Main.qml); the Theme group shows when there is one.
    property ThemeState themeState: null
    // Sender lookups and remote content settings (QtCore Settings in Main.qml; the reader reads it).
    required property QtObject privacy
    required property QtObject notifications
    required property QtObject desktop
    // What the desktop allows Hyperbox (SystemSetup, read again each time the app comes to the
    // front): each check is ok, needsYou, unasked, unknown or unsupported, and a row shows only
    // where its check is not unsupported.
    property QtObject system: noSystem
    QtObject {
        id: noSystem
        readonly property string defaultMail: "unsupported"
        readonly property string login: "unsupported"
        readonly property bool loginItem: false
        readonly property string notifications: "unsupported"
        readonly property string badge: "unsupported"
        readonly property string tray: "unsupported"
        readonly property bool opensSettings: false
        function refresh() {}
    }
    // A change of the login item can wait for the person's approval: read the system again.
    Connections {
        target: root.notifications
        enabled: root.system.login !== "unsupported"
        function onLoginChanged() { root.system.refresh() }
    }
    // The person can remove Hyperbox from the system's login items: the switch follows. Not while
    // a request runs (its answer sets the choice), and never for a test or demo profile, which
    // keeps its own choice and does not touch the login items.
    function followLoginItem() {
        if (system.login !== "unsupported" && desktop.liveProfile && desktop.backgroundReady
                && notifications.login !== system.loginItem)
            notifications.login = system.loginItem
    }
    Connections {
        target: root.system
        function onLoginItemChanged() { root.followLoginItem() }
        function onLoginChanged() { root.followLoginItem() }
    }
    // Reader, search and text editor settings from Main.qml.
    required property QtObject advanced
    // { defaultReply: reply | replyAll } (QtCore Settings in Main.qml; the mail reads it).
    required property QtObject compose
    // { enabled, tool, model } (QtCore Settings in Main.qml): Settings › AI › AI in Hyperbox.
    required property QtObject ai
    // UpdateFlow (Main.qml): Settings › General.
    required property QtObject updates
    // The section to show: one of `sections`.
    property string section: sections[0]
    // Narrow: the section list shows, not `section`.
    property bool listOpen: true
    // "Add account" runs in place of the section.
    property bool adding: false
    // The account whose page shows; -1 for none.
    property real accountId: -1
    // The account whose Gmail addresses are read; -1 for none.
    property real importingFor: -1
    // Settings › AI: the page over the section ("" | agent | new | command), its agent, and the
    // command made for it ({ agent, name, kind, key }: the key lives only on this page).
    property string aiView: ""
    property real agentId: -1
    property var agentCommand: null
    readonly property var aiAgents: JSON.parse(Agents.agentsJson)
    readonly property var aiColumns: {
        const tones = {}
        for (const a of accounts) tones[a.id] = a.tone
        return JSON.parse(Agents.columnsJson).map(c => Object.assign({ tone: tones[c.id] ?? 1 }, c))
    }
    readonly property var agent: aiAgents.find(a => a.id === agentId) ?? null

    SettingsSections { id: settingsSections }
    readonly property var sections: settingsSections.names
    readonly property var icons: settingsSections.icons
    readonly property var summaries: settingsSections.summaries
    readonly property var accounts: JSON.parse(MailService.accountsJson)
    readonly property var states: JSON.parse(MailService.accountStatesJson)
    readonly property var account: accounts.find(a => a.id === accountId) ?? null
    // Every account has the same sync window; the first one's shows.
    readonly property string syncWindow: accounts.length > 0 ? accounts[0].syncWindow : "14"
    // The window chosen in this run: the running syncs keep the old one until a restart.
    property string windowChosen: ""
    // The account in the remove dialog: { id, name, tone, address }.
    property var removing: null
    // The account that signs in again in the browser; -1 for none.
    property real signingIn: -1
    // That sign-in's page is open in the browser, at `signInUrl`.
    property bool signInWaiting: false
    property string signInUrl
    // Seams for tests (no browser opens, no sign-in starts): a page of a provider, and a
    // browser sign-in again.
    property var openUrl: url => Qt.openUrlExternally(url)
    property var reconnectAccount: id => MailService.reconnectAccount(id)
    property var cancelSignIn: () => MailService.cancelSignIn()
    property var openBridge: () => MailService.openBridge()
    // The card whose new password or "Try again" runs, for its toast: the account's state
    // may change before the answer comes.
    property string fixing
    // Something here wants the keyboard: Esc and the mail's keys stay here.
    readonly property bool busy: adding || removeDialog.visible || agentPage.removeDialog.visible
        || accountDrag.active
        || stack.currentItem === keyboardPage && keyboardPage.wantsEsc
        || stack.currentItem === bookingPage && bookingPage.busy

    // For the tests.
    readonly property alias themeControl: themeControl
    readonly property alias styleControl: styleControl
    readonly property alias layoutControl: layoutControl
    readonly property alias densityControl: densityControl
    readonly property alias accountStyleControl: accountStyleControl
    readonly property alias motionControl: motionControl
    readonly property alias windowControl: windowControl
    readonly property alias remoteImages: remoteImages
    readonly property alias loginSwitch: loginSwitch
    readonly property alias accountList: accountList
    readonly property alias accountDrag: accountDrag
    readonly property alias accountPage: accountPage
    readonly property alias removeDialog: removeDialog
    readonly property alias toast: toast
    readonly property alias stack: stack
    readonly property alias listPage: listPage
    readonly property alias aboutPage: aboutPage
    readonly property alias updateStatus: updateStatus
    readonly property alias bookingPage: bookingPage
    readonly property alias aiPage: aiPage
    readonly property alias agentPage: agentPage
    readonly property alias connectPage: connectPage
    readonly property alias commandPage: commandPage
    readonly property alias snippetSettings: snippetSettings
    readonly property alias keyboardPage: keyboardPage
    readonly property var sectionPages: [generalPage, appearancePage, keyboardPage, accountsPage, notificationsPage, privacyPage, bookingPage, aiPage, advancedPage, aboutPage]

    // An account was added from Settings, with the calendars it connected.
    signal added(string name, var calendars)
    // "Open Outbox" in the remove dialog.
    signal openOutbox()
    // "Back to mail" on the narrow section list.
    signal closed()
    // The bookings list in Calendar ("bookings").
    signal bookingRequested(string view)
    // Settings › Booking: back to the reply that started the setup; to the mail; a new message
    // with a text; Share times in a message.
    signal bookingBackToReply()
    signal bookingClosed()
    signal bookingCompose(string text)
    signal bookingShareTimes()
    // Settings › Appearance › Theme: the editor opens for `entry` (null: a new theme); `copy` makes
    // a new theme from it.
    signal themeEditRequested(var entry, bool copy)
    // The signature window for one address (artboard Signatures).
    signal signatureWindowRequested(real account, int tone, string address, string name)
    // Import from "file" or "clipboard".
    signal themeImportRequested(string source)
    // The shell shows the new layout with its pane open (Main.qml).
    signal readingPaneChosen(string value)

    function openSection(name) {
        sectionPages[sections.indexOf(name)].scrollTop()
        section = name
        listOpen = false
        adding = false
        accountId = -1
        closeAi()
    }
    function openAgent(id) {
        agentPage.scrollTop()
        agentPage.allActivity = false
        agentId = id
        aiView = "agent"
        Agents.loadActivity(id, 4)
    }
    function connectAgent() {
        connectPage.reset()
        aiView = "new"
    }
    // Leaves the AI pages; a key that showed is gone with its page.
    function closeAi() {
        aiView = ""
        agentId = -1
        agentCommand = null
    }
    function showList() {
        accountId = -1
        listOpen = true
    }
    function openAccount(id) {
        if (accountId !== id) accountPage.fixStep = ""
        accountPage.scrollTop()
        accountId = id
        MailService.requestServices(id)
        requestBridge()
    }

    // From the More menu, the palette and the toasts (updates.md, focus): "updateNow" starts the
    // download with the focus on the status; "check" starts a check; "restart" and "notes" put
    // the focus on "Restart to update" or "All release notes".
    function focusUpdates(focus) {
        const name = focus === "notes" ? qsTr("About") : qsTr("General")
        if (section !== name || (narrow && listOpen)) openSection(name)
        if (focus === "updateNow") {
            updates.updateNow()
            updateStatus.statusItem.forceActiveFocus(Qt.TabFocusReason)
        } else if (focus === "check") {
            updates.check()
            updateStatus.checkButton.forceActiveFocus(Qt.TabFocusReason)
        } else if (focus === "command") {
            updateStatus.commandField.button.forceActiveFocus(Qt.TabFocusReason)
        } else if (focus === "restart") {
            updateStatus.primaryButton.forceActiveFocus(Qt.TabFocusReason)
        } else if (focus === "notes") {
            allNotes.forceActiveFocus(Qt.TabFocusReason)
        }
    }

    // The stack follows `narrow`, `listOpen`, `section` and `account`. Wide: the section's page,
    // and an account's page over Accounts. Narrow: the list, the section over it, an account over
    // that. A section from the menu replaces the stack (show); a page over another opens (open)
    // and goes back (back); a change of window width sets the stack at once.
    property bool wasNarrow: narrow
    function syncStack() {
        const page = sectionPages[sections.indexOf(section)]
        const want = narrow ? (listOpen ? [listPage] : [listPage, page]) : [page]
        if (section === qsTr("Accounts") && account !== null && !(narrow && listOpen)) want.push(accountPage)
        if (section === qsTr("AI") && !(narrow && listOpen)) {
            const over = ({ agent: agent !== null ? agentPage : null, new: connectPage, command: agentCommand ? commandPage : null })[aiView]
            if (over) want.push(over)
        }
        const have = stack.pages
        const same = (a, b) => a.length === b.length && a.every((p, i) => p === b[i])
        if (same(want, have)) return
        if (narrow !== wasNarrow || have.length === 0) stack.set(want)
        else if (want.length === have.length + 1 && same(want.slice(0, -1), have)) stack.open(want[want.length - 1])
        else if (want.length === have.length - 1 && same(want, have.slice(0, -1))) stack.back()
        else if (want.length === 1) stack.show(want[0])
        else stack.set(want)
        wasNarrow = narrow
    }
    onNarrowChanged: syncStack()
    onListOpenChanged: syncStack()
    onSectionChanged: syncStack()
    onAccountChanged: syncStack()
    onAiViewChanged: syncStack()
    onAgentChanged: syncStack()
    Component.onCompleted: syncStack()

    // The account's "Archive folder" choice: read when its page opens and after each change.
    function requestArchive(fresh) {
        if (fresh) accountPage.archiveFacts = null
        if (account?.archivePicker) MailService.archiveFolders(account.id)
    }
    onAccountIdChanged: requestArchive(true)

    // FixBridgeCert: the certificates, whenever the card shows.
    function requestBridge() {
        accountPage.bridgeFacts = null
        if (states.find(a => a.id === accountId)?.fix === "bridgeCert") MailService.bridgeCertificates(accountId)
    }
    // After openAccount: the focus on the card's first action, once the page is laid out.
    function focusFix() {
        Qt.callLater(() => { if (accountPage.visible) accountPage.focusFix() })
    }

    // "Sign in again" for an account that signs in in the browser (Google or Microsoft).
    function reconnect() {
        if (!["google", "microsoft"].includes(account?.signIn) || signingIn >= 0) return
        signingIn = account.id
        root.reconnectAccount(account.id)
    }
    // A step of that sign-in: the browser opens; the end comes back as a toast.
    function signInStep(account, state, text, url) {
        if (signingIn < 0 || account !== signingIn) return
        if (state === "browser") {
            signInUrl = url
            root.openUrl(url)
            return
        }
        if (state === "waiting") {
            signInWaiting = true
            return
        }
        signingIn = -1
        signInWaiting = false
        if (state === "cancelled") return
        // The sign-in worked, but the account still cannot read mail: the card says why.
        if (state === "refused" || (state === "done" && accountPage.fix !== "")) {
            accountPage.fixAnswered(state === "done" ? "done" : "refused")
            if (state === "refused") return
        }
        showToast(text, state !== "done")
        if (accountPage.visible && accountPage.signInButton?.visible) accountPage.signInButton.forceActiveFocus(Qt.OtherFocusReason)
    }

    // An account's sync health in the words of triage.md: [status, detail].
    function health(id) {
        const s = states.find(a => a.id === id)
        // The short cause of a card.
        const fix = ({ outlookImap: qsTr("IMAP is off"), fastmailPlan: qsTr("Password not accepted"),
                       adminConsent: qsTr("Mail needs approval"), bridgeCert: qsTr("Bridge certificate changed") })[s?.fix ?? ""]
        if (fix) return ["error", fix]
        switch (s ? s.state : "syncing") {
        case "idle": return ["synced", qsTr("Synced just now")]
        case "offline": return ["error", qsTr("Offline")]
        case "busy": return ["error", qsTr("Server busy")]
        case "signIn": return ["error", qsTr("Sign-in expired")]
        case "failed": return ["error", qsTr("Could not sync")]
        default: return ["syncing", qsTr("Syncing…")]
        }
    }
    // The names of the notification choices.
    readonly property var scopeNames: ({ all: qsTr("All new mail"), people: qsTr("Mail from people"), nothing: qsTr("Nothing") })

    function askRemove(account) {
        removing = account
        MailService.countUnsent(account.id)
    }
    function showToast(message, error) {
        toast.tone = error ? "error" : ""
        toast.icon = error ? "alert" : "check"
        toast.message = message
        toast.show()
    }

    Connections {
        target: MailService
        function onUnsentCounted(account, count) {
            if (!root.removing || root.removing.id !== account) return
            removeDialog.unsent = count
            removeDialog.busy = false
            removeDialog.open()
        }
        function onAccountRemoved(account, error) {
            if (!root.removing || root.removing.id !== account) return
            const name = root.removing.name
            removeDialog.close()
            root.removing = null
            if (error === "" && root.accountId === account) root.accountId = -1
            root.showToast(error === "" ? qsTr("%1 removed").arg(name) : error, error !== "")
            // The last account: first-run setup (Welcome) takes over in Main.qml.
            if (error === "") AccountSetup.refresh()
        }
        function onArchiveFoldersFound(account, json) {
            if (account === root.accountId) accountPage.archiveFacts = JSON.parse(json)
        }
        function onAccountUpdated(account, error) {
            if (account === root.accountId) root.requestArchive(false)
            if (account === root.importingFor) {
                root.importingFor = -1
                if (error === "") {
                    root.showToast(qsTr("Hyperbox read your addresses from Gmail"), false)
                    return
                }
            }
            if (error !== "") root.showToast(error, true)
        }
        function onSyncWindowSaved(error) {
            if (error !== "") root.showToast(error, true)
        }
        function onAccountOrderSaved(error) {
            accountDrag.onSaved(error)
        }
        // A card's new app password or "Try again".
        function onFixFinished(account, state, text) {
            const name = root.accounts.find(a => a.id === account)?.name ?? ""
            if (account === root.accountId) {
                if (state === "changed") root.requestBridge()
                accountPage.fixAnswered(state)
            }
            if (state === "done")
                root.showToast((root.fixing === "adminConsent" ? qsTr("%1 mail is syncing again") : qsTr("%1 is syncing again")).arg(name), false)
            root.fixing = ""
        }
        function onBridgeCertificatesFound(account, json) {
            if (account === root.accountId) accountPage.bridgeFacts = JSON.parse(json)
        }
        function onServicesReady(account, json) {
            if (account === root.accountId) accountPage.calendars = JSON.parse(json).calendars
        }
        // "Sign in again" on an account's page.
        function onGoogleSignIn(account, state, text, url) {
            root.signInStep(account, state, text, url)
        }
        function onMicrosoftSignIn(account, state, json) {
            const step = JSON.parse(json)
            root.signInStep(account, state, step.text, step.url)
        }
    }

    // The account chooser inside Settings. Cancel returns to the account list. A new flow
    // each time.
    Loader {
        anchors.fill: parent
        active: root.adding
        sourceComponent: AddAccount {
            firstRun: false
            onClosed: root.adding = false
            onAdded: (name, calendars) => {
                root.adding = false
                root.added(name, calendars)
                root.showToast(qsTr("%1 added").arg(name), false)
            }
        }
    }

    NavStack {
        id: stack
        anchors.fill: parent
        visible: !root.adding
        // A swipe took the top page off: the state follows, so syncStack finds nothing to do.
        onSwipedBack: {
            if (root.aiView !== "" && ![agentPage, connectPage, commandPage].some(p => pages.includes(p))) root.closeAi()
            else if (root.accountId >= 0 && !pages.includes(accountPage)) root.accountId = -1
            else if (root.narrow && currentItem === listPage) root.listOpen = true
        }
    }

    // A section's page: in a narrow window, "‹ Settings" goes back to the list.
    component Section: SettingsPage {
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        back: root.narrow ? qsTr("Settings") : ""
        onBackClicked: root.showList()
    }

    // Narrow: the section list, each section with its icon and what it holds.
    SettingsPage {
        id: listPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        title: qsTr("Settings")
        back: qsTr("Back to mail")
        onBackClicked: root.closed()

        SettingCard {
            Repeater {
                model: root.sections
                delegate: SettingRow {
                    id: sectionRow
                    required property string modelData
                    title: modelData
                    description: root.summaries[modelData]
                    clickable: true
                    onClicked: root.openSection(modelData)
                    leading: RowIcon { name: root.icons[sectionRow.modelData] }
                }
            }
        }
    }

    Section {
        id: generalPage
        title: qsTr("General")
        lede: qsTr("How Hyperbox starts, shows senders and stays up to date on this computer.")

        readonly property QtObject flow: root.updates
        readonly property string kind: flow.kind
        readonly property bool settling: flow.status === "checking" || flow.status === "restarting"

        SettingGroup {
            visible: root.system.defaultMail !== "unsupported"
            title: qsTr("Email links")
            SettingCard {
                SettingRow {
                    title: qsTr("Default email app")
                    description: root.system.defaultMail === "ok"
                        ? qsTr("Email links open a new message in Hyperbox.")
                        : qsTr("%1 opens email links now.").arg(root.system.mailHandler || qsTr("Another app"))
                    Button {
                        objectName: "systemDefaultMail"
                        visible: root.system.defaultMail === "needsYou"
                        text: qsTr("Use Hyperbox")
                        onClicked: root.system.makeDefaultMail()
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Startup")
            SettingCard {
                SettingRow {
                    id: loginRow
                    // A system can register the login item at once but run it only after the
                    // person allows it (macOS: System Settings › General › Login Items).
                    readonly property bool waits: root.system.login === "needsYou"
                    title: qsTr("Start Hyperbox at login")
                    status: waits ? "warning" : ""
                    description: waits ? qsTr("Your system waits for your approval in Login Items.")
                        : qsTr("Hyperbox runs in the background after you log in.")
                    Button {
                        objectName: "systemLoginItems"
                        visible: loginRow.waits
                        text: qsTr("Open Login Items")
                        trailingIcon: "external"
                        onClicked: root.system.openSettings("login")
                    }
                    Switch {
                        id: loginSwitch
                        text: qsTr("Start Hyperbox at login")
                        hideLabel: true
                        property bool requested: false
                        enabled: !root.desktop.liveProfile || root.desktop.backgroundReady
                        checked: enabled ? root.notifications.login : requested
                        onToggled: {
                            if (root.desktop.liveProfile) {
                                requested = checked
                                root.desktop.requestBackground(checked)
                            } else {
                                root.notifications.login = checked
                            }
                        }
                    }
                }
                // Where Hyperbox shows while it runs, where it can leave the Dock (macOS: Apple's
                // guidelines ask for the choice of a menu bar extra). It is never in neither
                // place, so it always has a way back.
                SettingRow {
                    visible: Platform.dockOptional
                    title: qsTr("Show Hyperbox in")
                    description: ({
                        dockAndMenuBar: qsTr("The menu bar icon fills with paper when new mail waits and is empty when the inbox is clear."),
                        dock: qsTr("Hyperbox stays in the Dock while it runs, with no menu bar icon."),
                        menuBar: qsTr("Hyperbox leaves the Dock when you close its last window. The menu bar icon opens it again.")
                    })[root.notifications.showIn] ?? ""
                    // The system can hide the item (macOS: System Settings › Menu Bar) and does not
                    // tell the app.
                    details: TextLink {
                        visible: root.system.tray === "unknown" && root.notifications.showIn !== "dock"
                        text: qsTr("Not in the menu bar? Open Menu Bar settings")
                        onClicked: root.system.openSettings("tray")
                    }
                    Select {
                        objectName: "showIn"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Show Hyperbox in")
                        hideLabel: true
                        options: [
                            { value: "dockAndMenuBar", label: qsTr("Dock and menu bar") },
                            { value: "dock", label: qsTr("Dock only") },
                            { value: "menuBar", label: qsTr("Menu bar only") }
                        ]
                        value: root.notifications.showIn
                        onActivated: v => root.notifications.showIn = v
                    }
                }
            }
        }
        // What closing the main window does, where the person chooses (Linux, Windows). macOS
        // keeps its own convention: a closed window leaves Hyperbox running, and Quit ends it.
        SettingGroup {
            visible: Platform.closeCanQuit
            title: qsTr("Background")
            SettingCard {
                SettingRow {
                    title: qsTr("When you close the window")
                    description: root.notifications.closeAction === "quit"
                        ? qsTr("Hyperbox quits and gets no new mail until you open it again.")
                        : qsTr("Hyperbox gets new mail and shows notifications with no window open.")
                    Select {
                        objectName: "closeAction"
                        Layout.preferredWidth: Theme.px(280)
                        label: qsTr("When you close the window")
                        hideLabel: true
                        options: [{ value: "background", label: qsTr("Keep running in the background") },
                                  { value: "quit", label: qsTr("Quit Hyperbox") }]
                        value: root.notifications.closeAction
                        onActivated: v => root.notifications.closeAction = v
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Sender photos")
            SettingCard {
                SettingRow {
                    title: qsTr("Gravatar photos")
                    description: qsTr("Hyperbox sends a hash of each sender address to Gravatar.")
                    Switch {
                        objectName: "gravatarSwitch"
                        text: qsTr("Gravatar photos")
                        hideLabel: true
                        checked: root.privacy.gravatar
                        onToggled: root.privacy.gravatar = checked
                    }
                }
                SettingRow {
                    title: qsTr("Company logos")
                    description: AppInfo.logoDevAvailable ? qsTr("Hyperbox sends sender domains to Logo.dev, and to Google (t1.gstatic.com) for site icons.")
                        : qsTr("Hyperbox sends sender domains to Google (t1.gstatic.com) for site icons.")
                    Switch {
                        objectName: "companyLogosSwitch"
                        text: qsTr("Company logos")
                        hideLabel: true
                        checked: root.privacy.companyLogos
                        onToggled: root.privacy.companyLogos = checked
                    }
                }
                SettingRow {
                    title: qsTr("Senders with no photo")
                    description: root.privacy.senderFaces === "initials" ? qsTr("Hyperbox shows their initials.")
                        : qsTr("DiceBear draws a picture from a hash of each sender address.")
                    details: [
                        FaceStyleChoice {
                            objectName: "senderFacesChoice"
                            Layout.fillWidth: true
                            Layout.topMargin: 6
                            value: root.privacy.senderFaces
                            onActivated: v => root.privacy.senderFaces = v
                        }
                    ]
                }
            }
        }
        SettingGroup {
            title: qsTr("Updates")
            SettingCard {
                // The update status and its one control, in the row's place.
                Item {
                    Layout.fillWidth: true
                    implicitHeight: Math.max(64, updateStatus.implicitHeight + 24)
                    UpdateStatus {
                        id: updateStatus
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; leftMargin: 16; rightMargin: 16 }
                        flow: generalPage.flow
                        openUrl: root.openUrl
                    }
                }
                SettingRow {
                    visible: generalPage.kind !== "source"
                    title: qsTr("Check for updates automatically")
                    description: qsTr("Hyperbox asks GitHub for a new version every few hours.")
                    Switch {
                        objectName: "checkAutomaticallySwitch"
                        text: qsTr("Check for updates automatically")
                        hideLabel: true
                        checked: generalPage.flow.prefs.checkAutomatically
                        enabled: !generalPage.settling
                        onToggled: generalPage.flow.prefs.checkAutomatically = checked
                    }
                }
                SettingRow {
                    visible: generalPage.flow.selfUpdating
                    title: qsTr("Install updates automatically")
                    description: qsTr("Hyperbox installs a new version when you quit.")
                    Switch {
                        objectName: "installAutomaticallySwitch"
                        text: qsTr("Install updates automatically")
                        hideLabel: true
                        checked: generalPage.flow.prefs.installAutomatically
                        enabled: !generalPage.settling
                        onToggled: generalPage.flow.prefs.installAutomatically = checked
                    }
                }
            }
        }
        // Usage analytics (docs/adr/0026): on by default, one switch turns them off. The
        // environment (HYPERBOX_NO_ANALYTICS, DO_NOT_TRACK) can block them; the switch then shows
        // off and cannot change.
        SettingGroup {
            title: qsTr("Usage data")
            SettingCard {
                SettingRow {
                    id: usageRow
                    objectName: "usageDataRow"
                    property bool listOpen: false
                    title: qsTr("Send anonymous usage data")
                    description: Analytics.blocked
                        ? qsTr("HYPERBOX_NO_ANALYTICS or DO_NOT_TRACK is set, so Hyperbox sends no usage data.")
                        : Analytics.enabled
                            ? qsTr("Hyperbox sends which features and settings you use, crashes and system details to find what to fix.")
                            : qsTr("Hyperbox sends no usage data.")
                    details: ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0
                        Button {
                            objectName: "usageDataToggle"
                            Layout.alignment: Qt.AlignLeft
                            Layout.leftMargin: -leftPadding
                            variant: "ghost"; size: "sm"
                            text: qsTr("What Hyperbox sends")
                            icon.name: "chevron-right"
                            iconRotation: 90 * usageList.progress
                            Accessible.description: usageRow.listOpen ? qsTr("Expanded") : qsTr("Collapsed")
                            onClicked: usageRow.listOpen = !usageRow.listOpen
                        }
                        Disclosure {
                            id: usageList
                            objectName: "usageDataList"
                            Layout.fillWidth: true
                            expanded: usageRow.listOpen
                            topInset: 4
                            sourceComponent: ColumnLayout {
                                spacing: 6
                                Repeater {
                                    model: [
                                        qsTr("The app version and your system: Linux, macOS or Windows, its version and architecture, the desktop, the screen scale and the GPU maker."),
                                        qsTr("A random install ID that is not linked to any account. Hyperbox makes a new one each time you turn this on again."),
                                        qsTr("Your country. The server reads it, then drops your IP address."),
                                        qsTr("The type of each account you add (Gmail, Microsoft, IMAP), never its address or domain."),
                                        qsTr("Which features you use and how you reach them (a button, a menu, a shortcut), as you use them."),
                                        qsTr("Your settings as choices, switches and counts, never their text."),
                                        qsTr("Start time, sync times, crashes, hangs and error types, never error text. Crashes and errors go to the error tracker with the file and line in Hyperbox's own code."),
                                        qsTr("When you turn this off: one last event that says so, then nothing.")
                                    ]
                                    delegate: RowLayout {
                                        required property string modelData
                                        Layout.fillWidth: true
                                        Layout.maximumWidth: 560
                                        spacing: 8
                                        Rectangle {
                                            Layout.alignment: Qt.AlignTop
                                            Layout.topMargin: 8
                                            implicitWidth: 4; implicitHeight: 4; radius: 2
                                            color: Theme.fgSubtle
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            style: Theme.text.row
                                            color: Theme.fgSubtle
                                            wrapMode: Text.WordWrap
                                            text: modelData
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Switch {
                        objectName: "usageDataSwitch"
                        text: qsTr("Send anonymous usage data")
                        hideLabel: true
                        enabled: !Analytics.blocked
                        checked: Analytics.enabled && !Analytics.blocked
                        onToggled: {
                            Analytics.setEnabled(checked, "settings")
                            if (!checked) root.showToast(qsTr("Hyperbox stopped sending usage data"), false)
                        }
                    }
                }
                SettingRow {
                    title: qsTr("Hyperbox never sends")
                    description: qsTr("Addresses, names, domains, subjects, mail text, search words, folder or label names, contacts, calendar events or your IP address.")
                    ExternalLink {
                        objectName: "privacyPolicyLink"
                        text: qsTr("Privacy policy")
                        onClicked: root.openUrl("https://hyperbox.email/privacy")
                    }
                }
            }
        }
    }

    Section {
        id: appearancePage
        title: qsTr("Appearance")
        lede: qsTr("How Hyperbox looks on this computer.")

        SettingGroup {
            title: qsTr("Interface")
            SettingCard {
                SettingRow {
                    title: qsTr("Mode")
                    description: qsTr("System follows your desktop.")
                    Segmented {
                        id: themeControl
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Mode")
                        options: [
                            { value: "system", label: qsTr("System") },
                            { value: "dark", label: qsTr("Dark") },
                            { value: "light", label: qsTr("Light") }
                        ]
                        value: root.appearance.mode
                        onActivated: v => root.appearance.mode = v
                    }
                }
                SettingRow {
                    id: sidebarCountsRow
                    readonly property bool unread: root.appearance.sidebarCounts === "unread"
                    title: qsTr("Sidebar counts")
                    description: unread ? qsTr("Counts every unread thread in each inbox and folder.")
                        : qsTr("Counts new mail from people since you last looked at your inbox.")
                    Select {
                        objectName: "sidebarCounts"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Sidebar counts")
                        hideLabel: true
                        options: [{ value: "new", label: qsTr("New mail") }, { value: "unread", label: qsTr("All unread mail") }]
                        value: sidebarCountsRow.unread ? "unread" : "new"
                        onActivated: v => root.appearance.sidebarCounts = v
                    }
                }
                // The window buttons in the app, or the system's title bar.
                SettingRow {
                    visible: Platform.contentUnderTitleBar
                    title: qsTr("Hide the title bar")
                    description: Platform.appWindowFrame
                        ? qsTr("The window buttons sit at the top right. Turn off to show the title bar of your desktop.")
                        : Platform.appWindowButtons
                        ? qsTr("The window buttons sit at the top right. Turn off to show the Windows title bar.")
                        : qsTr("The window buttons sit at the top of the rail. Turn off to show the macOS title bar.")
                    Switch {
                        objectName: "hideTitleBarSwitch"
                        text: qsTr("Hide the title bar")
                        hideLabel: true
                        checked: root.appearance.hideTitleBar
                        onToggled: root.appearance.hideTitleBar = checked
                    }
                }
                SettingRow {
                    title: qsTr("Motion")
                    description: qsTr("Reduced stops movement.")
                    Segmented {
                        id: motionControl
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Motion")
                        options: [
                            { value: "system", label: qsTr("System") },
                            { value: "full", label: qsTr("Full") },
                            { value: "reduced", label: qsTr("Reduced") }
                        ]
                        value: root.appearance.motion
                        onActivated: v => root.appearance.motion = v
                    }
                }
                SettingRow {
                    title: qsTr("Smooth scrolling")
                    description: qsTr("Each turn of the mouse wheel glides. Turn off to move at once.")
                    Switch {
                        objectName: "smoothScrollingSwitch"
                        text: qsTr("Smooth scrolling")
                        hideLabel: true
                        checked: root.appearance.smoothScrolling
                        onToggled: root.appearance.smoothScrolling = checked
                    }
                }
            }
        }
        // Where the thread pane sits, and the look of the panes (artboard LayoutSettings).
        SettingGroup {
            title: qsTr("Layout")
            SettingCard {
                ChoiceCards {
                    id: layoutControl
                    Layout.fillWidth: true
                    Layout.margins: 12
                    label: qsTr("Layout")
                    choices: [
                        { value: "right", label: qsTr("Right"), detail: qsTr("The thread beside the list") },
                        { value: "bottom", label: qsTr("Bottom"), detail: qsTr("The thread below the list") }
                    ]
                    value: root.appearance.readingPane
                    preview: Component {
                        LayoutPreview {
                            property string choice: "right"
                            readingPane: choice
                            look: root.appearance.layout
                        }
                    }
                    onActivated: v => root.readingPaneChosen(v)
                }
            }
        }
        SettingGroup {
            title: qsTr("Style")
            SettingCard {
                ChoiceCards {
                    id: styleControl
                    Layout.fillWidth: true
                    Layout.margins: 12
                    label: qsTr("Style")
                    columns: 3
                    choices: [
                        { value: "classic", label: qsTr("Classic"), detail: qsTr("Panes with thin lines") },
                        { value: "islands", label: qsTr("Islands"), detail: qsTr("Panes set apart") },
                        { value: "inverted", label: qsTr("Inverted"), detail: qsTr("Lighter ground in dark") }
                    ]
                    value: root.appearance.layout
                    preview: Component {
                        LayoutPreview {
                            property string choice: "classic"
                            look: choice
                            small: true
                        }
                    }
                    onActivated: v => root.appearance.layout = v
                }
            }
        }
        // The interface font and text size (artboard FontPicker).
        SettingGroup {
            title: qsTr("Text")
            subtitle: qsTr("For menus, lists and buttons. Mail keeps the fonts its sender chose.")
            SettingCard {
                SettingRow {
                    title: qsTr("Font")
                    description: fontControl.missing
                        ? qsTr("%1 is not on this computer, so Hyperbox uses Geist. Pick another font or install it again.").arg(root.appearance.font)
                        : qsTr("Any font on this computer.")
                    FontChoice {
                        id: fontControl
                        objectName: "fontChoice"
                        Layout.preferredWidth: Theme.px(240)
                        value: root.appearance.font
                        onActivated: v => root.appearance.font = v
                    }
                }
                SettingRow {
                    title: qsTr("Size")
                    description: qsTr("Changes all text in Hyperbox.")
                    Segmented {
                        id: textSizeControl
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Size")
                        options: [
                            { value: "smaller", label: qsTr("Smaller") },
                            { value: "default", label: qsTr("Default") },
                            { value: "larger", label: qsTr("Larger") }
                        ]
                        value: root.appearance.textSize
                        onActivated: v => root.appearance.textSize = v
                    }
                }
            }
        }
        // The theme picker (artboard ThemePicker): its own grid of theme rows.
        SettingGroup {
            visible: root.themeState !== null
            title: qsTr("Theme")
            subtitle: qsTr("Every theme has a dark and a light version. Mode picks which one shows.")
            Loader {
                Layout.fillWidth: true
                active: root.themeState !== null
                sourceComponent: ThemeSection {
                    themes: root.themeState
                    appearance: root.appearance
                    onEditRequested: (entry, copy) => root.themeEditRequested(entry, copy)
                    onImportRequested: source => root.themeImportRequested(source)
                }
            }
        }
        SettingGroup {
            title: qsTr("Mail list")
            SettingCard {
                SettingRow {
                    title: qsTr("Density")
                    description: qsTr("Comfortable adds a subject line.")
                    Segmented {
                        id: densityControl
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Density")
                        options: [
                            { value: "compact", label: qsTr("Compact") },
                            { value: "comfortable", label: qsTr("Comfortable") }
                        ]
                        value: root.appearance.density
                        onActivated: v => root.appearance.density = v
                    }
                }
                SettingRow {
                    title: qsTr("Account in the list")
                    description: qsTr("How lists with more than one account show each thread’s account.")
                    details: [
                        AccountStyleChoice {
                            id: accountStyleControl
                            Layout.fillWidth: true
                            Layout.topMargin: 6
                            value: root.appearance.accountStyle ?? "bar"
                            accounts: root.accounts
                            density: root.appearance.density ?? "compact"
                            onActivated: v => root.appearance.accountStyle = v
                        }
                    ]
                }
                SettingRow {
                    title: qsTr("Relative timestamps")
                    description: qsTr("Hover shows the exact time.")
                    Switch {
                        objectName: "relativeTimestampsSwitch"
                        text: qsTr("Relative timestamps")
                        hideLabel: true
                        checked: root.appearance.relativeTimestamps
                        onToggled: root.appearance.relativeTimestamps = checked
                    }
                }
                SettingRow {
                    title: qsTr("Dim read threads")
                    description: qsTr("Read threads get lighter.")
                    Switch {
                        objectName: "dimReadThreadsSwitch"
                        text: qsTr("Dim read threads")
                        hideLabel: true
                        checked: root.appearance.dimReadThreads
                        onToggled: root.appearance.dimReadThreads = checked
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Messages")
            SettingCard {
                SettingRow {
                    title: qsTr("Match HTML mail to the theme")
                    description: qsTr("Formatted mail uses theme colors.")
                    Switch {
                        objectName: "matchHtmlMailSwitch"
                        text: qsTr("Match HTML mail to the theme")
                        hideLabel: true
                        checked: root.appearance.matchHtmlMail !== false
                        onToggled: root.appearance.matchHtmlMail = checked
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Compose")
            SettingCard {
                SettingRow {
                    title: qsTr("Compose in plain text")
                    description: qsTr("New messages have no formatting. Change it for one message in its More menu.")
                    Switch {
                        objectName: "composePlainTextSwitch"
                        text: qsTr("Compose in plain text")
                        hideLabel: true
                        checked: composePrefs.plainText
                        // The composer reads the file when a message starts: write it now.
                        onToggled: {
                            composePrefs.plainText = checked
                            composePrefs.setValue("plainText", checked)
                        }
                    }
                }
                SettingRow {
                    title: qsTr("Undo send")
                    description: qsTr("How long sent mail waits, so you can take it back.")
                    Select {
                        objectName: "undoSendSelect"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Undo send")
                        hideLabel: true
                        options: [{ value: "0", label: qsTr("Off") }].concat([5, 10, 20, 30].map(n => ({ value: String(n), label: qsTr("%n seconds", "", n) })))
                        value: String(composePrefs.undoSend)
                        // The composer reads the file at each send: write it now, and tell the engine.
                        onActivated: v => {
                            composePrefs.undoSend = Number(v)
                            composePrefs.setValue("undoSend", Number(v))
                            Composer.setUndoWindow(Number(v))
                        }
                    }
                }
                SettingRow {
                    title: qsTr("Default reply")
                    description: qsTr("What %1 and the reply button do. %2 does the other.").arg(KeyLabel.text(Keymap.hint("mail.reply"))).arg(KeyLabel.text(Keymap.hint("mail.replyAll")))
                    Segmented {
                        objectName: "defaultReplyControl"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Default reply")
                        options: [
                            { value: "reply", label: qsTr("Reply") },
                            { value: "replyAll", label: qsTr("Reply all") }
                        ]
                        value: root.compose.defaultReply
                        onActivated: v => root.compose.defaultReply = v
                    }
                }
                SettingRow {
                    title: qsTr("Mark addresses outside my domains")
                    description: qsTr("Recipients at other domains show in the warning color, and Hyperbox asks before it sends to them.")
                    Switch {
                        objectName: "markExternalSwitch"
                        text: qsTr("Mark addresses outside my domains")
                        hideLabel: true
                        checked: root.compose.markExternal
                        onToggled: root.compose.markExternal = checked
                    }
                }
                SettingRow {
                    visible: root.compose.markExternal
                    title: qsTr("My domains")
                    description: qsTr("Separate them with commas. Empty: the domains of your accounts, without public mail services such as gmail.com.")
                    TextField {
                        id: domainsField
                        objectName: "internalDomainsField"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("My domains")
                        hideLabel: true
                        text: root.compose.internalDomains
                        // The default: the accounts' own domains.
                        placeholderText: JSON.parse(Composer.internalDomains("")).join(", ") || qsTr("example.com")
                        Connections {
                            target: domainsField.input
                            function onAccepted() { root.compose.internalDomains = domainsField.text.trim() }
                            function onActiveFocusChanged() { if (!domainsField.input.activeFocus) root.compose.internalDomains = domainsField.text.trim() }
                        }
                    }
                }
            }
        }
        SnippetSettings {
            id: snippetSettings
        }
    }

    // Settings › Keyboard: the keys of every action, and keys of one's own. Made the first time
    // it shows, then kept.
    Section {
        id: keyboardPage
        title: qsTr("Keyboard")
        groupsTop: 0
        readonly property bool wantsEsc: keyboardLoader.item?.wantsEsc ?? false
        property bool made: false
        onVisibleChanged: if (visible) made = true
        ledeContent: KeyText {
            Layout.fillWidth: true
            Layout.maximumWidth: 600
            style: Theme.text.body
            lineHeight: Theme.px(22)
            color: Theme.fgSubtle
            keyColor: Theme.surfaceHover
            text: qsTr("These keys run the actions in Hyperbox. Built-in keys always stay. To add a key of your own, select an action and press %1, or point to its row and select %2.")
                .arg("⟦Enter⟧").arg("⟦+⟧")
        }
        header: Button {
            id: keyboardReset
            visible: opacity > 0
            opacity: (keyboardLoader.item?.ownCount ?? 0) > 0 ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 120 * Theme.motionScale } }
            icon.name: "undo"
            text: qsTr("Reset all")
            onClicked: keyboardLoader.item.askReset(keyboardReset)
        }
        Loader {
            id: keyboardLoader
            Layout.fillWidth: true
            active: keyboardPage.made
            sourceComponent: KeyboardSettings {
                overlay: keyboardPage
                narrow: keyboardPage.narrow
            }
        }
    }

    AccountOrder {
        id: accountDrag
        accounts: root.accounts
        repeater: accountRepeater
        shown: root.visible && root.section === qsTr("Accounts") && root.accountId < 0
            && !root.adding && !(root.narrow && root.listOpen)
        onSaveFailed: error => root.showToast(error, true)
    }

    Section {
        id: accountsPage
        title: qsTr("Accounts")
        lede: qsTr("Your mail stays on this computer, and passwords stay in the system keyring.")

        SettingGroup {
            title: qsTr("Your accounts")
            SettingCard {
                id: accountList
                // A count, not the accounts array: reordering or editing an account keeps every
                // row delegate alive instead of tearing down and rebuilding its AccountAvatar.
                Repeater {
                    id: accountRepeater
                    model: root.accounts.length
                    onItemAdded: (index, item) => accountDrag.restoreFocus(item)
                    delegate: SettingRow {
                        id: accountRow
                        required property int index
                        readonly property var modelData: root.accounts[index] ?? ({ id: -1, tone: 1, name: "", address: "", signIn: "", avatar: "" })
                        readonly property var health: root.health(modelData.id)
                        readonly property var state: root.states.find(a => a.id === modelData.id) ?? null
                        readonly property string fix: state?.fix ?? ""
                        // The one fix that works from the list: a fix card, or a browser sign-in again.
                        readonly property string action: fix === "bridgeCert" ? qsTr("Review") : fix ? qsTr("Fix")
                            : state?.state === "signIn" && ["google", "microsoft"].includes(modelData.signIn) ? qsTr("Sign in again") : ""
                        readonly property bool isMovedRow: accountDrag.holding && accountDrag.fromIndex === index
                        readonly property bool isDragged: accountDrag.active && accountDrag.fromIndex === index
                        readonly property alias dragHandleItem: dragHandleControl
                        objectName: "accountRow"
                        title: modelData.name
                        description: health[0] === "error" ? health[1] + " · " + modelData.address : modelData.address
                        status: health[0] === "error" ? "danger" : ""
                        clickable: true
                        dragHandleVisible: root.accounts.length > 1
                        dragActive: accountDrag.active
                        dragged: isDragged
                        dropEdge: accountDrag.rowDropEdge(index)
                        divider: !isDragged && index > 0
                        z: isMovedRow ? 10 : 0
                        opacity: isDragged ? 0.96 : 1
                        onClicked: root.openAccount(modelData.id)
                        transform: Translate {
                            y: accountDrag.rowOffset(accountRow.index)
                            Behavior on y {
                                enabled: accountDrag.active && !accountRow.isMovedRow && Theme.motionScale > 0
                                NumberAnimation {
                                    duration: Theme.duration.fast * Theme.motionScale
                                    easing.type: Easing.BezierSpline
                                    easing.bezierCurve: Theme.easing.standard
                                }
                            }
                        }
                        dragHandle: Item {
                            id: dragHandleControl
                            objectName: "accountDragHandle"
                            visible: root.accounts.length > 1
                            implicitWidth: 24
                            implicitHeight: 32
                            activeFocusOnTab: visible
                            Accessible.role: Accessible.Button
                            Accessible.name: qsTr("Reorder %1, %2 of %3").arg(accountRow.modelData.name).arg(accountRow.index + 1).arg(root.accounts.length)
                            Accessible.description: qsTr("Drag or press Up or Down to change account order")
                            Rectangle {
                                anchors.fill: parent
                                radius: Theme.radiusSm
                                color: accountRow.isDragged || handleMouse.pressed ? Theme.surfaceCardPressed
                                    : handleMouse.containsMouse ? Theme.surfaceCardHover : "transparent"
                                StateFade on color { instant: () => handleMouse.containsMouse || handleMouse.pressed }
                                FocusRing { visible: dragHandleControl.activeFocus && !accountRow.isDragged && !handleMouse.pressed; radius: Theme.radiusSm }
                            }
                            Icon {
                                anchors.centerIn: parent
                                name: "grip-vertical"
                                size: 14
                                color: accountRow.isDragged || handleMouse.pressed ? Theme.fg
                                    : handleMouse.containsMouse ? Theme.fgMuted : Theme.fgSubtle
                            }
                            MouseArea {
                                id: handleMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                preventStealing: true
                                cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                                property real pressY: 0
                                property real pressInRowY: 0
                                property bool started: false
                                onPressed: mouse => {
                                    dragHandleControl.forceActiveFocus(Qt.MouseFocusReason)
                                    pressY = handleMouse.mapToItem(accountList, mouse.x, mouse.y).y
                                    pressInRowY = handleMouse.mapToItem(accountRow, mouse.x, mouse.y).y
                                    started = false
                                    mouse.accepted = true
                                }
                                onPositionChanged: mouse => {
                                    if (!pressed) return
                                    const currentY = handleMouse.mapToItem(accountList, mouse.x, mouse.y).y
                                    const deltaY = currentY - pressY
                                    if (!started && Math.abs(deltaY) >= 4) {
                                        started = true
                                        accountDrag.begin(accountRow.index, accountRow, pressInRowY)
                                    }
                                    if (started) accountDrag.update(deltaY)
                                }
                                onReleased: {
                                    if (started) accountDrag.commit()
                                    started = false
                                }
                                onCanceled: {
                                    if (started) accountDrag.cancel()
                                    started = false
                                }
                            }
                            Keys.onPressed: event => {
                                if (event.key === Qt.Key_Up) {
                                    accountDrag.moveBy(accountRow.modelData.id, -1)
                                    event.accepted = true
                                } else if (event.key === Qt.Key_Down) {
                                    accountDrag.moveBy(accountRow.modelData.id, 1)
                                    event.accepted = true
                                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                                    event.accepted = true
                                } else if (event.key === Qt.Key_Escape && accountDrag.active) {
                                    accountDrag.cancel()
                                    event.accepted = true
                                }
                            }
                        }
                        leading: AccountAvatar {
                            name: accountRow.modelData.name
                            tone: accountRow.modelData.tone
                            photoSource: accountRow.modelData.avatar ?? ""
                        }

                        RowLayout {
                            visible: accountRow.health[0] !== "error"
                            spacing: 6
                            Icon {
                                visible: accountRow.health[0] === "synced"
                                name: "check"
                                size: 14
                                color: Theme.fgSubtle
                            }
                            Spinner {
                                visible: accountRow.health[0] === "syncing"
                                size: 12
                                decorative: true
                            }
                            Label {
                                style: Theme.text.row
                                color: Theme.fgSubtle
                                text: accountRow.health[1]
                            }
                        }
                        Button {
                            objectName: "accountAction"
                            visible: accountRow.action !== ""
                            text: accountRow.action
                            Accessible.name: accountRow.action + " " + accountRow.modelData.name
                            onClicked: {
                                root.openAccount(accountRow.modelData.id)
                                if (accountRow.fix) root.focusFix()
                                else root.reconnect()
                            }
                        }
                    }
                }
                SettingAddRow {
                    objectName: "addAccount"
                    text: qsTr("Add account")
                    onClicked: root.adding = true
                }
            }
        }
        SettingGroup {
            title: qsTr("Sync")
            subtitle: qsTr("Older mail loads when you scroll to the end of a list.")
            SettingCard {
                SettingRow {
                    readonly property var words: ({ "14": qsTr("14 days"), "30": qsTr("30 days"), "90": qsTr("90 days"),
                                                    "365": qsTr("1 year"), "all": qsTr("all mail") })
                    title: qsTr("Sync window")
                    description: qsTr("Applies to all accounts.")
                    // The engine keeps a running sync's window: say when the new one applies.
                    note: root.windowChosen !== "" ? qsTr("Hyperbox uses %1 from its next start. You do not need to do anything.").arg(words[root.windowChosen]) : ""
                    Select {
                        id: windowControl
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Sync window")
                        hideLabel: true
                        options: [
                            { value: "14", label: qsTr("14 days") },
                            { value: "30", label: qsTr("30 days") },
                            { value: "90", label: qsTr("90 days") },
                            { value: "365", label: qsTr("1 year") },
                            { value: "all", label: qsTr("All mail") }
                        ]
                        value: root.syncWindow
                        onActivated: v => {
                            if (v === root.syncWindow) return
                            root.windowChosen = v
                            MailService.setSyncWindow(v)
                        }
                    }
                }
            }
        }
    }

    // One account, over Accounts.
    AccountPage {
        id: accountPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        account: root.account ?? { id: -1, tone: 1, name: "", address: "", provider: "", signIn: "", server: "" }
        accounts: root.accounts
        gravatar: root.privacy.gravatar
        notifyText: {
            if (root.account?.unified === false) return qsTr("Off · the account is not in Unified Inbox")
            const scope = root.account ? root.notifications.scopeFor(root.account) : "same"
            return scope === "same" ? qsTr("Default · %1 · set in Notifications").arg(root.scopeNames[root.notifications.scope])
                : qsTr("%1 · set in Notifications").arg(root.scopeNames[scope])
        }
        signingIn: root.signingIn >= 0 && root.signingIn === root.accountId
        onBackClicked: root.accountId = -1
        onRenamed: name => MailService.updateAccount(root.account.id, name, root.account.tone)
        onColorChosen: tone => MailService.updateAccount(root.account.id, root.account.name, tone)
        onIconChosen: name => MailService.setAccountIcon(root.account.id, name)
        onAvatarUsed: MailService.useAccountAvatar(root.account.id)
        onAvatarFileChosen: file => MailService.setAccountAvatarFile(root.account.id, file)
        onAvatarCleared: MailService.clearAccountAvatar(root.account.id)
        onAvatarFetchRequested: {
            accountPage.avatarFetching = true
            MailService.fetchAccountAvatar(root.account.id, root.privacy.gravatar)
        }
        Connections {
            target: MailService
            function onAccountAvatarResult(account, ok, message) {
                if (account !== root.accountId) return
                accountPage.avatarFetching = false
                accountPage.avatarNote = ok ? "" : message
            }
        }
        onUnifiedToggled: on => MailService.setAccountUnified(root.account.id, on)
        onArchiveFolderChosen: id => MailService.setArchiveFolder(root.account.id, id)
        iconSearch: query => JSON.parse(MailService.searchIcons(query))
        onSenderNameSaved: name => MailService.setSenderName(root.account.id, name)
        onIdentitySaved: (address, name) => MailService.saveIdentity(root.account.id, address, name)
        onIdentityRemoved: address => MailService.removeIdentity(root.account.id, address)
        onSignatureSwitchesSaved: (address, forReplies, aboveQuote) => MailService.setSignatureSwitches(root.account.id, address, forReplies, aboveQuote)
        onSignatureRemoved: address => MailService.saveSignature(root.account.id, address, "null")
        onSignatureWindowRequested: (address, name) => root.signatureWindowRequested(root.account.id, root.account.tone, address, name)
        onImportClicked: {
            root.importingFor = root.account.id
            MailService.importGmailIdentities(root.account.id)
        }
        importing: root.importingFor >= 0 && root.importingFor === root.accountId
        signInExpired: root.states.some(a => a.id === root.accountId && a.state === "signIn")
        syncState: root.states.find(a => a.id === root.accountId) ?? null
        signInWaiting: root.signInWaiting && root.signingIn === root.accountId
        signInUrl: root.signInUrl
        onSignInAgain: root.reconnect()
        onOpenUrl: url => root.openUrl(url)
        onCancelSignIn: root.cancelSignIn()
        onChangePassword: password => {
            root.fixing = fix
            MailService.changePassword(root.account.id, password)
        }
        onRetryBlocked: {
            root.fixing = fix
            MailService.retryBlocked(root.account.id)
        }
        onTrustCertificate: fingerprint => {
            root.fixing = fix
            MailService.trustCertificate(root.account.id, fingerprint)
        }
        onDeclineCertificate: MailService.declineCertificate(root.account.id)
        onOpenBridge: root.openBridge()
        onFixChanged: if (fix === "bridgeCert" && root.accountId >= 0) MailService.bridgeCertificates(root.accountId)
        onRemoveClicked: root.askRemove(root.account)
        onOpenNotifications: root.openSection(qsTr("Notifications"))
    }

    Section {
        id: notificationsPage
        title: qsTr("Notifications")
        lede: qsTr("Hyperbox tells you about new mail and bookings.")

        // What the system allows: Hyperbox can ask once; after that only the system's settings
        // change it.
        SettingGroup {
            visible: root.system.notifications !== "unsupported"
            title: qsTr("System")
            SettingCard {
                SettingRow {
                    id: systemNotifyRow
                    objectName: "systemNotifyRow"
                    readonly property string state: root.system.notifications
                    title: qsTr("Notifications")
                    status: state === "needsYou" || state === "unknown" ? "warning" : ""
                    description: state === "unasked" ? qsTr("Your system asks you once. Until then, new mail shows no banner.")
                        : state === "ok" ? qsTr("Your system shows Hyperbox banners and plays their sound.")
                        : state === "needsYou" && root.system.bannersOff ? qsTr("Allowed, but your system shows no banners for Hyperbox.")
                        : state === "needsYou" ? qsTr("Turned off in System Settings. New mail shows no banner.")
                        : state === "unknown" ? qsTr("Hyperbox could not read the notification setting. Check System Settings.")
                        : ""
                    Button {
                        objectName: "systemAllowNotifications"
                        visible: systemNotifyRow.state === "unasked"
                        variant: "primary"
                        text: qsTr("Allow notifications")
                        onClicked: root.system.askNotifications()
                    }
                    Button {
                        objectName: "systemNotificationSettings"
                        visible: systemNotifyRow.state !== "unasked" && root.system.opensSettings
                        text: qsTr("Open System Settings")
                        trailingIcon: "external"
                        onClicked: root.system.openSettings("notifications")
                    }
                }
                SettingRow {
                    id: systemBadgeRow
                    readonly property string state: root.system.badge
                    // The badge depends on notifications: it waits until they are on.
                    readonly property bool allowed: root.system.notifications === "ok"
                    visible: state !== "unsupported"
                    title: qsTr("Badge on the Dock icon")
                    paused: !allowed
                    status: allowed && state === "needsYou" ? "warning" : ""
                    description: !allowed ? qsTr("Shows when notifications are on.")
                        : state === "needsYou" ? qsTr("Turned off in System Settings.")
                        : root.notifications.dockCount === "unread" ? qsTr("Counts every unread thread in your inboxes.")
                        : qsTr("Counts new mail from people since you last looked at your inbox.")
                    Button {
                        visible: systemBadgeRow.allowed && systemBadgeRow.state === "needsYou" && root.system.opensSettings
                        text: qsTr("Open System Settings")
                        trailingIcon: "external"
                        onClicked: root.system.openSettings("notifications")
                    }
                    Select {
                        objectName: "dockCount"
                        visible: systemBadgeRow.allowed && systemBadgeRow.state !== "needsYou"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Badge counts")
                        hideLabel: true
                        options: [{ value: "new", label: qsTr("New mail") }, { value: "unread", label: qsTr("All unread mail") }]
                        value: root.notifications.dockCount
                        onActivated: v => root.notifications.dockCount = v
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Mail")
            SettingCard {
                SettingRow {
                    title: qsTr("Notify about")
                    description: ({
                        all: qsTr("Every new message in your inboxes."),
                        people: qsTr("Mail from people skips receipts, alerts and mailing lists."),
                        nothing: qsTr("Problems that stop your mail still notify you.")
                    })[root.notifications.scope]
                    Select {
                        objectName: "notifyScope"
                        Layout.preferredWidth: Theme.px(240)
                        label: qsTr("Notify about")
                        hideLabel: true
                        options: ["all", "people", "nothing"].map(v => ({ value: v, label: root.scopeNames[v] }))
                        value: root.notifications.scope
                        onActivated: v => root.notifications.scope = v
                    }
                }
            }
        }
        SettingGroup {
            visible: root.accounts.length > 1
            title: qsTr("By account")
            subtitle: qsTr("Set a different choice for one account.")
            SettingCard {
                Repeater {
                    model: root.accounts.length
                    delegate: SettingRow {
                        id: scopeRow
                        required property int index
                        readonly property var modelData: root.accounts[index] ?? ({ id: -1, tone: 1, name: "", address: "" })
                        title: modelData.name
                        description: modelData.address
                        leading: AccountAvatar { name: scopeRow.modelData.name; tone: scopeRow.modelData.tone }
                        Select {
                            objectName: "accountScope"
                            Layout.preferredWidth: Theme.px(240)
                            label: qsTr("Notify about, %1").arg(scopeRow.modelData.name)
                            hideLabel: true
                            options: [{ value: "same", label: qsTr("Default"), hint: root.scopeNames[root.notifications.scope] }]
                                .concat(["all", "people", "nothing"].map(v => ({ value: v, label: root.scopeNames[v] })))
                            value: root.notifications.scopeFor(scopeRow.modelData)
                            onActivated: v => root.notifications.setScope(scopeRow.modelData, v)
                        }
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Booking")
            SettingCard {
                SettingRow {
                    visible: !BookingKit.turnedOn
                    title: qsTr("Booking is off")
                    description: qsTr("Set up booking to get booking notifications.")
                    Button {
                        objectName: "notifySetUpBooking"
                        text: qsTr("Set up booking")
                        onClicked: root.openSection(qsTr("Booking"))
                    }
                }
                SettingRow {
                    visible: BookingKit.turnedOn
                    title: qsTr("Desktop notifications")
                    description: qsTr("Hyperbox tells you when someone books, cancels or moves a booking.")
                    Switch {
                        objectName: "bookingNotifyHere"
                        text: qsTr("Desktop notifications")
                        hideLabel: true
                        checked: bookingPrefs.notify
                        onToggled: {
                            bookingPrefs.notify = checked
                            Booking.setNotify(checked)
                        }
                    }
                }
                SettingRow {
                    visible: BookingKit.turnedOn
                    title: qsTr("Email notifications")
                    description: qsTr("The booking service sends the same news to %1.").arg(BookingKit.host?.email ?? "")
                    Switch {
                        objectName: "bookingNotifyEmail"
                        text: qsTr("Email notifications")
                        hideLabel: true
                        checked: BookingKit.host?.notifyEmail ?? true
                        onToggled: Booking.edit(JSON.stringify({ op: "patchHost", patch: { notifyEmail: checked } }))
                    }
                }
            }
        }
    }
    Settings {
        id: composePrefs
        location: AppInfo.settingsFile
        category: "compose"
        property bool plainText: false
        property int undoSend: 5
    }

    Settings {
        id: bookingPrefs
        location: AppInfo.settingsFile
        category: "booking"
        property bool notify: true
    }
    // An agent changed settings that this page keeps its own copy of (docs/adr/0023).
    function reloadSettings(category) {
        if (category === "compose") {
            composePrefs.plainText = String(composePrefs.value("plainText", false)) === "true"
            composePrefs.undoSend = Number(composePrefs.value("undoSend", 5))
            snippetSettings.reload()
        } else if (category === "booking") {
            bookingPrefs.notify = String(bookingPrefs.value("notify", true)) === "true"
        }
    }

    Section {
        id: privacyPage
        title: qsTr("Privacy")
        lede: qsTr("What Hyperbox loads from the web when it shows your mail.")

        SettingGroup {
            title: qsTr("Remote content")
            SettingCard {
                SettingRow {
                    title: qsTr("Load remote images")
                    description: remoteImages.checked ? qsTr("Senders can see when Hyperbox loads their images.")
                        : qsTr("Hyperbox blocks them. A message offers “Show images”.")
                    Switch {
                        id: remoteImages
                        text: qsTr("Load remote images")
                        hideLabel: true
                        checked: !root.privacy.blockRemoteImages
                        onToggled: root.privacy.blockRemoteImages = !checked
                    }
                }
            }
        }
    }

    // Settings › AI: the person's own AI backend (docs/adr/0024) and agents over MCP (docs/adr/0023).
    AiPage {
        id: aiPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        back: root.narrow ? qsTr("Settings") : ""
        onBackClicked: root.showList()
        prefs: root.ai
        backends: JSON.parse(AiBackends.backendsJson)
        looking: AiBackends.looking
        looked: AiBackends.looked
        openUrl: url => root.openUrl(url)
        onLookRequested: {
            AiBackends.commands = root.ai.commands
            AiBackends.refresh()
        }
        onModelsRequested: id => AiBackends.loadModels(id)
        agents: root.aiAgents
        columns: root.aiColumns
        allowed: Agents.allowed
        onAllowChanged: allowed => Agents.setAllowed(allowed)
        onOpenAgent: id => root.openAgent(id)
        onConnectClicked: root.connectAgent()
    }
    AgentPage {
        id: agentPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        agent: root.agent ?? { id: -1, name: "", access: { accounts: {}, later: [] }, used: 0, made: 0, keyMade: 0, connected: false }
        columns: root.aiColumns
        allowed: Agents.allowed
        onBackClicked: root.closeAi()
        onAccessEdited: access => Agents.setAccess(root.agentId, JSON.stringify(access))
        onAllowClicked: Agents.setAllowed(true)
        onNewKeyClicked: Agents.newKey(root.agentId)
        onRemoveConfirmed: {
            const name = root.agent?.name ?? ""
            Agents.remove(root.agentId)
            root.closeAi()
            root.showToast(qsTr("%1 removed").arg(name), false)
        }
        onUndoClicked: id => Agents.undo(id)
        onOpenClicked: target => {
            const kind = target.startsWith("drf_") ? "draft" : target.startsWith("evt_") ? "event" : ""
            if (kind) Agents.openRequested(kind, -1, target.slice(4))
        }
        onMoreActivity: {
            allActivity = true
            Agents.loadActivity(root.agentId, 500)
        }
    }
    AgentConnectPage {
        id: connectPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        columns: root.aiColumns
        onBackClicked: root.closeAi()
        onCancelClicked: root.closeAi()
        onMakeClicked: (name, kind, access) => {
            root.pendingCommand = { name: name, kind: kind }
            Agents.connectAgent(name, kind, JSON.stringify(access))
        }
    }
    AgentCommandPage {
        id: commandPage
        visible: false
        radius: root.island ? Theme.radiusMd : 0
        name: root.agentCommand?.name ?? ""
        kind: root.agentCommand?.kind ?? "claude"
        command: root.agentCommand ? Agents.command(kind, root.agentCommand.key) : ""
        json: root.agentCommand ? Agents.command("other", root.agentCommand.key) : ""
        plain: root.agentCommand ? Agents.executable + " mcp --key " + root.agentCommand.key : ""
        connected: root.agentCommand ? (root.aiAgents.find(a => a.id === root.agentCommand.agent)?.connected ?? false) : false
        onBackClicked: root.closeAi()
        onCloseClicked: root.closeAi()
    }
    // The agent and kind whose command is being made.
    property var pendingCommand: null
    Connections {
        target: Agents
        function onKeyMade(agent, key) {
            // A new agent, or a new key on an agent's page: its command shows once.
            const known = root.aiAgents.find(a => a.id === agent)
            const named = root.pendingCommand ?? { name: known?.name ?? "", kind: known?.kind ?? "other" }
            root.pendingCommand = null
            root.agentCommand = { agent: agent, name: named.name, kind: named.kind, key: key }
            root.aiView = "command"
            root.agentId = -1
            commandPage.oneCommand = false
            commandPage.scrollTop()
        }
        function onActivityReady(agent, json) {
            if (agent === root.agentId) agentPage.activity = JSON.parse(json)
        }
        function onUndone(activity, error) {
            if (error !== "") root.showToast(error, true)
        }
        function onFailed(text) {
            connectPage.making = false
            root.showToast(text, true)
        }
        // New activity, a new last use: the open page reads its lines again.
        function onAgentsJsonChanged() {
            if (root.aiView === "agent" && root.agentId >= 0)
                Agents.loadActivity(root.agentId, agentPage.allActivity ? 500 : 4)
        }
    }

    // Settings › Advanced: message loading, server search and the text editor.
    Section {
        id: advancedPage
        title: qsTr("Advanced")
        lede: qsTr("Choose how Hyperbox loads messages, searches mail and opens your text editor. Changes apply right away.")

        SettingGroup {
            title: qsTr("Messages")
            SettingCard {
                SettingRow {
                    title: qsTr("Prepare messages")
                    description: qsTr("Hyperbox prepares the messages you are likely to open next, so they open at once. Each prepared message uses about 40 MB of memory.")
                    Segmented {
                        objectName: "preparedPagesControl"
                        label: qsTr("Prepare messages")
                        options: [
                            { value: 0, label: qsTr("Off") },
                            { value: 2, label: qsTr("2 messages") },
                            { value: 4, label: qsTr("4 messages") }
                        ]
                        value: root.advanced.preparedPages
                        onActivated: v => root.advanced.preparedPages = v
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Search")
            SettingCard {
                SettingRow {
                    title: qsTr("Search on server")
                    description: qsTr("Hyperbox sends search requests to your mail server. When this is off, messages that Hyperbox has not downloaded do not appear in search results.")
                    Switch {
                        objectName: "searchOnServerSwitch"
                        text: qsTr("Search on server")
                        hideLabel: true
                        checked: root.advanced.searchOnServer
                        onToggled: root.advanced.searchOnServer = checked
                    }
                }
            }
        }
        TextEditorSettings {
            advanced: root.advanced
        }
    }

    // Settings › About: the version, what is new in it, and the source code.
    Section {
        id: aboutPage
        title: qsTr("About")
        lede: qsTr("The version of Hyperbox on this computer, and where its code lives.")

        readonly property QtObject flow: root.updates
        readonly property string kind: flow.kind
        readonly property string tag: kind === "selfUpdating" ? flow.installLabel
            : kind === "package" ? (flow.source.packageLabel !== "" ? flow.source.packageLabel : qsTr("distribution package"))
            : qsTr("source build")
        readonly property var notes: flow.installedNotes

        SettingGroup {
            title: qsTr("This version")
            SettingCard {
                SettingRow {
                    title: qsTr("Version %1").arg(aboutPage.flow.version)
                    description: qsTr("Give this number when you report a problem.")
                    leading: RowIcon { name: "info" }
                    // The kit CopyField swap: "Copied" with a check for duration-copied, at the
                    // same width, the focus kept; no toast.
                    Button {
                        id: copyVersion
                        objectName: "copyVersion"
                        Layout.minimumWidth: 140
                        readonly property bool copied: copiedTimer.running
                        icon.name: copied ? "check" : "copy"
                        text: copied ? qsTr("Copied") : qsTr("Copy version")
                        Accessible.description: copied ? qsTr("Copied") : ""
                        onClicked: {
                            versionClipboard.text = qsTr("Hyperbox %1 (%2)").arg(aboutPage.flow.version).arg(aboutPage.tag)
                            versionClipboard.selectAll()
                            versionClipboard.copy()
                            versionClipboard.clear()
                            copiedTimer.restart()
                        }
                        Timer { id: copiedTimer; interval: Theme.timing.durationCopied }
                        TextEdit { id: versionClipboard; visible: false }
                    }
                }
                SettingRow {
                    title: qsTr("What is new in %1").arg(aboutPage.flow.version)
                    description: aboutPage.notes.length === 0 ? qsTr("The release notes are on GitHub.") : ""
                    leading: RowIcon { name: "book-open" }
                    details: Repeater {
                        model: aboutPage.notes.length
                        RowLayout {
                            required property int index
                            Layout.fillWidth: true
                            spacing: 0
                            Item {
                                Layout.alignment: Qt.AlignTop
                                implicitWidth: 12
                                implicitHeight: 18
                                Rectangle { x: 2; y: 8; width: 3; height: 3; radius: 1.5; color: Theme.fgSubtle }
                            }
                            Label {
                                Layout.fillWidth: true
                                style: Theme.text.caption
                                lineHeight: Theme.px(18)
                                color: Theme.fgSubtle
                                wrapMode: Text.WordWrap
                                text: aboutPage.notes[index]
                            }
                        }
                    }
                    ExternalLink {
                        id: allNotes
                        text: qsTr("All release notes")
                        onClicked: root.openUrl(updateStatus.releasesUrl)
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Source code")
            SettingCard {
                SettingRow {
                    title: qsTr("Free software")
                    description: qsTr("Hyperbox is under the GNU General Public License, version 3 or later.")
                    leading: RowIcon { name: "code" }
                    ExternalLink {
                        logo: "github"
                        text: "github.com/daedlock/hyperbox"
                        onClicked: root.openUrl("https://github.com/daedlock/hyperbox")
                    }
                }
                SettingRow {
                    title: qsTr("Report a problem")
                    description: qsTr("Hyperbox opens a GitHub page where you can report the problem. Attach the log files from %1.").arg(AppInfo.logsFolder)
                    leading: RowIcon { name: "alert" }
                    ExternalLink {
                        text: qsTr("New issue")
                        onClicked: root.openUrl(AppInfo.reportUrl.toString())
                    }
                }
            }
        }
        SettingGroup {
            title: qsTr("Community")
            SettingCard {
                SettingRow {
                    title: qsTr("Star Hyperbox on GitHub")
                    description: qsTr("Hyperbox is free and open source. A star helps more people find it.")
                    leading: RowIcon { name: "star-fill" }
                    Button {
                        objectName: "starOnGitHub"
                        icon.name: "star"
                        trailingIcon: "external"
                        text: qsTr("Star")
                        onClicked: root.openUrl("https://github.com/daedlock/hyperbox")
                    }
                }
                SettingRow {
                    title: qsTr("Discord")
                    description: qsTr("Ask a question, or talk with other people who use Hyperbox.")
                    leading: RowIcon { name: "discord" }
                    Button {
                        objectName: "joinDiscord"
                        trailingIcon: "external"
                        text: qsTr("Join")
                        onClicked: root.openUrl("https://discord.gg/SWndJDP7tn")
                    }
                }
            }
        }
    }
    // A row's leading icon on a tile, as in the narrow section list.
    component RowIcon: Rectangle {
        property string name
        anchors.fill: parent
        radius: Theme.radiusMd
        color: Theme.islands ? (Theme.current.endsWith("light") ? Theme.chrome : Theme.island) : Theme.surfaceSelected
        Icon {
            anchors.centerIn: parent
            name: parent.name
            size: 16
            color: Theme.fgMuted
        }
    }
    // A link that opens the browser: the site's logo when it has one, the text and the external mark.
    component ExternalLink: RowLayout {
        id: link
        property alias text: linkText.text
        property string logo
        signal clicked()
        function forceActiveFocus(reason) { linkText.forceActiveFocus(reason) }
        spacing: 4
        Icon { visible: link.logo !== ""; name: link.logo; size: 14; color: Theme.fg; Layout.rightMargin: 2 }
        TextLink { id: linkText; onClicked: link.clicked() }
        Icon { name: "external"; size: 12; color: Theme.accent }
    }

    // Settings › Booking (owner, 2026-11-28): off, the setup, the booking settings and their
    // pages (BookingSettingsPage). The page is made only while it shows; what must stay (the
    // setup's choices, the copy) is in the booking service. `open()` before it shows names the
    // page it starts on.
    Rectangle {
        id: bookingPage
        visible: false
        color: Theme.pageGround
        radius: root.island ? Theme.radiusMd : 0
        property string page: "auto"
        property string itemId: ""
        property string reply: ""
        readonly property bool busy: bookingLoader.item?.busy ?? false
        function scrollTop() { bookingLoader.item?.scrollTop() }
        function open(page, id = "") {
            bookingPage.page = page
            bookingPage.itemId = id
            bookingLoader.item?.open(page, id)
        }
        Loader {
            id: bookingLoader
            anchors.fill: parent
            active: bookingPage.visible
            focus: true
            onActiveChanged: if (!active) {
                bookingPage.page = "auto"
                bookingPage.itemId = ""
                bookingPage.reply = ""
            }
            sourceComponent: BookingSettingsPage {
                page: bookingPage.page
                itemId: bookingPage.itemId
                reply: bookingPage.reply
                radius: bookingPage.radius
                back: root.narrow ? qsTr("Settings") : ""
                onBackClicked: root.showList()
                onBackToReply: root.bookingBackToReply()
                onClosed: root.bookingClosed()
                onCompose: text => root.bookingCompose(text)
                onOpenBookings: root.bookingRequested("bookings")
                onShareTimes: root.bookingShareTimes()
                onOpenNotifications: root.openSection(qsTr("Notifications"))
            }
        }
    }

    Toast {
        id: toast
    }

    // Says what is lost; Cancel has the focus, Ctrl Enter removes. "Open Outbox" closes the dialog
    // with no change.
    Dialog {
        id: removeDialog
        property int unsent: 0
        // Drafts only on this computer: none until drafts are saved.
        property int localDrafts: 0
        readonly property string name: root.removing ? root.removing.name : ""
        title: qsTr("Remove %1?").arg(name)
        body: qsTr("Hyperbox deletes %1’s mail from this computer and its sign-in details from the keyring. Mail on the server stays.").arg(name)
        details: [
            ...(unsent === 1 ? [qsTr("1 unsent message in the Outbox will be deleted.")]
                : unsent > 1 ? [qsTr("%1 unsent messages in the Outbox will be deleted.").arg(unsent)] : []),
            ...(localDrafts === 1 ? [qsTr("One draft that is only on this computer will be deleted.")]
                : localDrafts > 1 ? [qsTr("%1 drafts that are only on this computer will be deleted.").arg(localDrafts)] : [])
        ]
        extraText: unsent > 0 ? qsTr("Open Outbox") : ""
        confirmText: qsTr("Remove account")
        danger: true
        closeOnConfirm: false
        busyText: qsTr("Removing…")
        onAccepted: {
            busy = true
            MailService.removeAccount(root.removing.id)
        }
        onRejected: root.removing = null
        onExtraClicked: {
            root.removing = null
            root.openOutbox()
        }
    }
}
