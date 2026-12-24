import QtCore
import QtQuick
import Hyperbox
import Hyperbox.Ui

Window {
    id: window

    // Where the app draws the window buttons, the flags name them: Qt's Alt+Space system menu
    // (Windows) greys Minimize and Maximize for a window whose flags do not. Where it draws the
    // frame too (Linux), the desktop gives the window none.
    flags: !chrome.active ? Qt.Window
        : Qt.Window | (edge.active ? Qt.FramelessWindowHint : Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint)
            | (chrome.appButtons ? Qt.WindowTitleHint | Qt.WindowSystemMenuHint | Qt.WindowMinimizeButtonHint
                | Qt.WindowMaximizeButtonHint | Qt.WindowCloseButtonHint : 0)
    width: 1280
    height: 800
    // Shown when the desktop's appearance is applied, so the first frame is already in the System
    // theme; at the latest after `showAnyway` when the desktop does not answer.
    visible: false
    // The scope on screen (sidebar.md): "Inbox · Work · Hyperbox".
    title: displayingCalendar && !settingsOpen ? (calendar.item?.windowTitle ?? qsTr("Unified Calendar · Hyperbox")) : shell.item && !settingsOpen ? shell.item.windowTitle : qsTr("Hyperbox")

    // The window's round corners while the app draws its frame; 0 while it fills the screen or a
    // side of it, and where a window cannot be see-through (`cpp/window_chrome_linux.cpp` sets it).
    property real cornerRadius: 0

    minimumWidth: shell.item ? shell.item.windowMinimumWidth : 640

    // The mail store opens off the GUI thread (Startup). Nothing that uses the mail service
    // (MailService, AccountSetup, Booking, DesktopNotifications, the tray) is made before it is
    // open; a store that does not open shows why, never the demo.
    readonly property bool mailOpen: Startup.ready
    // Try again on the store's problem screen runs: Startup's problem is empty until it answers.
    property bool startupRetrying: false
    Connections {
        target: Startup
        function onProblemChanged() { if (Startup.problem !== "") window.startupRetrying = false }
        function onReadyChanged() { window.startupRetrying = false }
    }
    // First-run setup shows while there is no account.
    readonly property bool setupNeeded: mailOpen && AccountSetup.needed
    readonly property bool mailReady: mailOpen && !AccountSetup.needed
    // "Add account" opened from the app.
    property bool adding: false
    // Add account shows. `keepOpen` too: the first account is saved (`needed` turns false) before
    // `adding` turns true, and without it the page began to fade out and in again on the way back
    // from the browser sign-in.
    readonly property bool setupShown: setupNeeded || adding || setupHeld
    // The page's `keepOpen` until it hands off. Set by the page, not bound to `setup.item`: the
    // Loader makes and drops the page while `setupShown` changes, and a binding that read the item
    // then ran again inside its own change (a binding loop).
    property bool setupHeld: false
    function holdSetup() { setupHeld = !!setup.item?.keepOpen && !setup.item.handedOff }
    // Add account fades out: the keys go back to the workspace at once.
    onAddingChanged: if (!adding) Qt.callLater(restoreWorkspaceFocus)
    // The account just added, for the inbox's welcome.
    property string added: ""
    // The calendars it connected ([{ name, color }]): the welcome lists them (CalendarConnected).
    property var addedCalendars: []
    // Intent is separate from readiness: Mail can cancel a cold Calendar visit.
    property bool calendarOpen: false
    property bool calendarVisited: false
    readonly property bool displayingCalendar: calendarOpen && calendar.status === Loader.Ready
    readonly property bool calendarPending: calendarOpen && !displayingCalendar
    onCalendarOpenChanged: if (calendarOpen) {
        calendarVisited = true
        Analytics.count("calendar_open", workspaceFocusReason === Qt.MouseFocusReason ? "button" : "shortcut")
    }
    // Usage analytics (docs/adr/0026): the first frame, and what is on show for a hang report.
    readonly property string analyticsScreen: settingsOpen ? "settings" : displayingCalendar ? "calendar" : "mail"
    onAnalyticsScreenChanged: Analytics.screen(analyticsScreen)
    // The window closed to the tray or the menu bar, or back; the first show is `app.started`.
    onVisibleChanged: if (!firstFrame.enabled) Analytics.windowShown(visible)
    Connections {
        id: firstFrame
        target: window
        function onFrameSwapped() {
            firstFrame.enabled = false
            Analytics.started(window.devicePixelRatio)
            Analytics.screen(window.analyticsScreen)
        }
    }
    onDisplayingCalendarChanged: {
        if (!settingsOpen) Qt.callLater(restoreWorkspaceFocus)
        showCalendarTarget()
        showBookingTarget()
    }
    property var afterMailSwitch: null
    property int workspaceFocusReason: Qt.MouseFocusReason
    function inputFocusReason() {
        return activeFocusItem?.visualFocus ? Qt.TabFocusReason : Qt.MouseFocusReason
    }

    function restoreWorkspaceFocus() {
        if (!settingsOpen && !adding && !calendarPending)
            (displayingCalendar ? calendar.item : shell.item)?.restoreWorkspaceFocus(workspaceFocusReason)
    }
    function requestWorkspace(wantCalendar, reason = inputFocusReason()) {
        workspaceFocusReason = reason
        if (wantCalendar) {
            afterMailSwitch = null
            if (displayingCalendar) { calendar.item.cancelWorkspaceLeave(); return }
            if (!calendarOpen && shell.item && !shell.item.prepareWorkspaceLeave(reason)) return
            if (calendar.status === Loader.Error) return retryCalendar()
        } else if (displayingCalendar && !calendar.item.prepareWorkspaceLeave("mail", reason)) {
            return
        }
        calendarOpen = wantCalendar
        if (!wantCalendar) {
            if (afterMailSwitch) {
                const perform = afterMailSwitch
                afterMailSwitch = null
                Qt.callLater(perform)
            } else Qt.callLater(restoreWorkspaceFocus)
        }
    }
    function onMail(perform) {
        settingsOpen = false
        afterMailSwitch = perform
        requestWorkspace(false)
    }
    function retryCalendar() {
        // The QML engine caches failed URLs. Give a retry a fresh component key without
        // clearing the engine cache (which also owns the live Mail and Settings pages).
        calendar.retryCount++
        calendarOpen = true
    }
    function showSettings(reason = inputFocusReason()) {
        workspaceFocusReason = reason
        if (calendarPending) return
        if (displayingCalendar && !calendar.item.prepareWorkspaceLeave("settings", reason)) return
        settingsOpen = true
    }
    property bool settingsOpen: false
    property real settingsAccount: -1

    // The Appearance settings, kept between runs (settings.conf in the profile's home folder). One
    // object for the app, so a change in Settings reaches the mail at once.
    Settings {
        id: appearanceSettings
        location: AppInfo.settingsFile
        category: "appearance"
        // system (the desktop's choice) | dark | light: the version of the theme on show.
        property string mode: "system"
        // The theme (docs/adr/0019): hyperbox | desktop | stock:<id> | custom:<id>.
        property string theme: "desktop"
        // Another theme for the light version; empty: the same theme.
        property string themeLight: ""
        // classic | islands | inverted
        property string layout: "classic"
        property string readingPane: "right"
        // compact | comfortable
        property string density: "compact"
        // How lists with more than one account show each thread's account: bar | dot | icon.
        // An upgrade with no stored value takes the bar (AccountMark README).
        property string accountStyle: "bar"
        // The snippet line in the list (View options, Previews).
        property bool previews: true
        property bool dimReadThreads: true
        // What the sidebar counts: new (new mail since you last looked) | unread (every unread thread).
        property string sidebarCounts: "new"
        property bool relativeTimestamps: true
        property bool matchHtmlMail: true
        // system (the desktop's setting) | full | reduced
        property string motion: "system"
        // The app draws in the title bar's place, and the window buttons sit in the rail (macOS)
        // or at the top right; false keeps the system's title bar (WindowChrome).
        property bool hideTitleBar: true
        // false: a mouse wheel notch moves at once, with no easing (WheelScroller).
        property bool smoothScrolling: true
        // The interface font (Appearance › Text): "" (Geist), "system" (the desktop's), or a family.
        property string font: ""
        // smaller | default | larger: the scale of every text size.
        property string textSize: "default"
        onModeChanged: window.applyTheme()
        onThemeChanged: window.applyTheme()
        onThemeLightChanged: window.applyTheme()
    }
    Settings {
        id: lastShownTheme
        location: AppInfo.settingsFile
        category: "lastShownTheme"
        property bool dark: true
        property string palettes: "{}"
    }
    ThemeState { id: appTheme; appearance: appearanceSettings; lastShown: lastShownTheme }
    Binding { target: Format; property: "relativeTimestamps"; value: appearanceSettings.relativeTimestamps }
    Binding { target: Theme; property: "layout"; value: appearanceSettings.layout }
    Binding { target: Theme; property: "smoothScrolling"; value: appearanceSettings.smoothScrolling }
    // A saved family that is no longer installed draws in the default font.
    Binding {
        target: Theme
        property: "uiFont"
        value: appearanceSettings.font === "system" ? FontCatalog.systemFamily
            : appearanceSettings.font !== "" && FontCatalog.installed(appearanceSettings.font) ? appearanceSettings.font : ""
    }
    Binding { target: Theme; property: "textScale"; value: ({ smaller: 0.92, larger: 1.125 })[appearanceSettings.textSize] ?? 1 }
    Binding { target: Theme; property: "windowActive"; value: window.active }

    Settings {
        id: advancedSettings
        location: AppInfo.settingsFile
        category: "advanced"
        // Collapsed messages whose page loads before a click (MessageStack.preparedPages).
        property int preparedPages: 2
        // When off, only downloaded mail appears in search results.
        property bool searchOnServer: true
        // The message text in the person's own editor (TextEditorFlow): the switch, the command
        // (empty: $VISUAL, then $EDITOR), and whether every new message opens there first.
        property bool textEditor: false
        property string editorCommand: ""
        property bool editorEveryMessage: false
    }

    // Settings › Compose, for the mail: R and the reply buttons follow `defaultReply`.
    Settings {
        id: composeSettings
        location: AppInfo.settingsFile
        category: "compose"
        // reply | replyAll
        property string defaultReply: "reply"
        // Mark addresses outside my domains, and the domains (empty: those of the accounts).
        property bool markExternal: false
        property string internalDomains: ""
    }

    // Settings › AI › AI in Hyperbox (docs/adr/0024): off until the person turns it on; an empty
    // backend is the first one that is ready, an empty model the backend's own default. Agents
    // cannot change these (not in AgentSettings' stores).
    // The keymap: the preset of built-in keys (empty: none chosen) and the person's own keys beside
    // them (the keymap's saved form; KeymapEngine).
    Settings {
        id: keyboardSettings
        location: AppInfo.settingsFile
        category: "keyboard"
        property string preset: ""
        property string keymap: ""
        Component.onCompleted: KeymapEngine.load(Platform.nativeMenuBar, value("preset", ""), value("keymap", ""))
    }
    Connections {
        target: KeymapEngine
        function onSavedChanged() { keyboardSettings.keymap = KeymapEngine.saved }
        function onSavedPresetChanged() { keyboardSettings.preset = KeymapEngine.savedPreset }
    }
    Settings {
        id: aiSettings
        location: AppInfo.settingsFile
        category: "ai"
        property bool enabled: false
        property string backend: ""
        property string model: ""
        // The person's own command per backend (AiBackends.commands).
        property string commands: ""
        // The key was `tool` before the backend had its own name: a saved choice moves once.
        Component.onCompleted: {
            const old = value("tool", "")
            if (backend === "" && old !== "") {
                setValue("backend", old)
                backend = old
            }
        }
    }

    Settings {
        id: privacySettings
        location: AppInfo.settingsFile
        category: "privacy"
        // Blocked until the person allows them: a tracking pixel in the first newsletter would
        // load before anyone could turn this on.
        property bool blockRemoteImages: true
        property bool gravatar: false
        property bool companyLogos: false
        // What shows for a sender with no photo: "initials", or a DiceBear style (`FaceStyle`).
        property string senderFaces: "initials"
        // Gravatar photos drew the faces too before they had a choice of their own: a person who
        // had them on keeps them. Written once, so turning Gravatar on later adds no faces.
        Component.onCompleted: {
            if (value("senderFaces") !== undefined) return
            const kept = gravatar ? "notionists-neutral" : "initials"
            setValue("senderFaces", kept)
            senderFaces = kept
        }
    }

    Settings {
        id: notificationPrefs
        location: AppInfo.settingsFile
        category: "notifications"
        // "Notify me about" for all accounts: "all", "people" or "nothing".
        property string scope: "people"
        // JSON: account key → that account's own choice; "Same as all accounts" has no entry.
        property string accountScopes: "{}"
        property bool login: false
        // macOS: where Hyperbox shows (Settings › General): "dockAndMenuBar", "dock" or "menuBar"
        // (the Dock only while a window is open). Apple's guidelines let the person choose.
        property string showIn: "dockAndMenuBar"
        // The menu bar switch before version 2, which became `showIn`.
        property bool menuBar: true
        // macOS: what the Dock badge counts: "new" (the sidebar's new mail) or "unread" (all
        // unread threads in the inboxes, as Mail counts).
        property string dockCount: "new"
        // What closing the main window does where the person chooses (Platform.closeCanQuit,
        // Settings › General): "background" keeps Hyperbox running, "quit" quits as Ctrl Q does.
        property string closeAction: "background"
        property bool explainedBackground: false
        property bool explainedDenial: false
        // Version 1 moved the old notification switches (`people`, `muted`) to the choices above;
        // version 2 the menu bar switch to `showIn`.
        property int version: 0
        property bool people: true
        property var muted: []

        function accountKey(account) { return JSON.stringify([account.id, account.address]) }
        function scopeFor(account) {
            return JSON.parse(accountScopes)[accountKey(account)] ?? "same"
        }
        function setScope(account, value) {
            const scopes = JSON.parse(accountScopes)
            if (value === "same")
                delete scopes[accountKey(account)]
            else
                scopes[accountKey(account)] = value
            accountScopes = JSON.stringify(scopes)
        }
        Component.onCompleted: {
            if (version < 1) {
                const scopes = {}
                // A list of one item can load as a plain string.
                for (const key of [].concat(muted)) scopes[key] = "nothing"
                accountScopes = JSON.stringify(scopes)
                scope = people ? "people" : "nothing"
                muted = []
            }
            if (version < 2) showIn = menuBar ? "dockAndMenuBar" : "dock"
            version = 2
        }
    }

    // The engine uses account IDs for routing. Keep the address with each saved preference
    // so reusing a removed account's ID cannot mute someone else's mail.
    readonly property var notificationAccounts: mailOpen ? JSON.parse(MailService.accountsJson) : []
    readonly property string notificationScopes: JSON.stringify(notificationAccounts.map(a => [a.id, notificationPrefs.scopeFor(a)]).filter(([, scope]) => scope !== "same"))
    // Set when the store is open (startMail); a test gives its own.
    property QtObject desktop: null
    property bool desktopStarted: false
    function configureNotifications() {
        if (desktopStarted) desktop.configure(notificationPrefs.scope, notificationScopes, /ap/i.test(Format.locale.timeFormat(Locale.ShortFormat)))
    }
    onNotificationScopesChanged: configureNotifications()
    Connections {
        target: notificationPrefs
        function onScopeChanged() { window.configureNotifications() }
    }
    readonly property bool lookingAtMail: active && visible && visibility !== Window.Minimized
    // A calendar change cross-fades in the shown Calendar instead of a notification (CR4).
    readonly property bool lookingAtCalendar: lookingAtMail && displayingCalendar && !settingsOpen
    onLookingAtCalendarChanged: if (desktopStarted) desktop.setCalendarShown(lookingAtCalendar)
    onLookingAtMailChanged: if (desktopStarted) {
        desktop.setForeground(lookingAtMail)
        if (lookingAtMail) explainDenial()
    }
    Connections {
        target: window.desktop
        function onBackgroundReadyChanged() {
            if (!desktop.backgroundReady || !desktop.liveProfile) return
            notificationPrefs.login = desktop.autostart
            window.explainDenial()
        }
        function onActivated(kind, account, target, detail, token) {
            window.openNotification(kind, account, target, detail)
        }
    }
    // Ends the app, the platform's way: Qt's quit, except where the system's quit comes back
    // as a new request while it waits for the flow (macOS). A seam for tests that walk a quit
    // (tst_Updates: "Restart to update").
    property var quitApp: () => Platform.quit()
    Connections {
        target: shell.item?.compose ?? null
        function onQuitRequested() { window.quitApp() }
        // The person kept working at the quit's question: a quit from the system that waits
        // for the answer (macOS) gets it.
        function onQuitCancelled() { Platform.cancelQuit() }
        // The main window was closed while a compose window or a thread's window stayed: the last of
        // them quits as the main window would have, and a question about unsent mail shows the
        // window again.
        function onWindowClosed() { window.secondaryWindowClosed() }
    }
    Connections {
        target: shell.item
        function onReaderWindowClosed() { window.secondaryWindowClosed() }
        function onWindowRequested() { window.bringToFront() }
        // "All mail from …" in a thread's own window: the list of the main window shows it.
        function onSenderSearchRequested(address) {
            window.bringToFront()
            window.onMail(() => {
                shell.item?.showPage(1)
                shell.item?.searchSender(address)
            })
        }
    }
    function secondaryWindowClosed() {
        const compose = shell.item.compose
        if (window.visible || shell.item.secondaryWindows || compose.quitting || window.runsInBackground()) return
        if (compose.mayQuit()) compose.quit()
        else window.bringToFront()
    }
    // The tray glyph is the status (Hyperbox Brand hand-off): paper in the box while the Unified
    // Inbox has new mail (the sidebar's count), an empty box when it is clear. A bar that takes
    // pixmaps only gets white on a dark desktop, black on a light one.
    readonly property bool trayMailWaits: (shell.item?.newTotal ?? 0) > 0
    onTrayMailWaitsChanged: showTrayIcon()
    function showTrayIcon() {
        if (!desktopStarted) return
        Tray.setIcon(trayMailWaits, DesktopTheme.dark)
        Tray.setStatus(trayState, trayDescription)
    }
    // The menu's header on macOS, in title case as macOS menus are; VoiceOver says the state as a
    // sentence after the app's name. "Unified Inbox" is the count's name only with two accounts or more.
    readonly property bool trayUnified: (shell.item?.accounts.length ?? 0) > 1
    readonly property string trayState: badgeCount === 0 ? qsTr("Inbox Clear")
        : trayUnified ? qsTr("%Ln New in Unified Inbox", "", badgeCount)
        : qsTr("%Ln New in Inbox", "", badgeCount)
    // A dev build names its profile, so its item and the release app's are told apart.
    readonly property string trayName: AppInfo.profile ? qsTr("Hyperbox %1").arg(AppInfo.profile) : qsTr("Hyperbox")
    readonly property string trayDescription: badgeCount === 0 ? qsTr("%1, inbox clear").arg(trayName)
        : trayUnified ? qsTr("%1, %Ln new in Unified Inbox", "", badgeCount).arg(trayName)
        : qsTr("%1, %Ln new in Inbox", "", badgeCount).arg(trayName)
    onTrayStateChanged: showTrayIcon()
    // The new-mail count on the Dock icon, where the platform has one (macOS), or all unread
    // mail when the person chose it in Settings › Notifications.
    readonly property int dockCount: notificationPrefs.dockCount === "unread" ? shell.item?.unreadTotal ?? 0 : badgeCount
    onDockCountChanged: if (desktopStarted) Tray.setBadge(dockCount)
    readonly property int badgeCount: shell.item?.newTotal ?? 0
    // The menu bar item shows unless the person chose the Dock only; with the menu bar only,
    // Hyperbox leaves the Dock while no window is open (the platform keeps it there while the
    // item does not show).
    readonly property string showIn: notificationPrefs.showIn
    onShowInChanged: showWhereChosen()
    function showWhereChosen() {
        if (desktopStarted) Tray.setShown(showIn !== "dock")
        Platform.setPresence(showIn)
    }
    Connections {
        target: DesktopTheme
        function onDarkChanged() { window.showTrayIcon() }
    }
    Connections {
        target: Tray
        // A click hides the window to the tray, whatever closing the window does.
        function onClicked() {
            if (window.visible && window.active) window.keepInBackground()
            else window.bringToFront()
        }
        function onOpenRequested() { window.bringToFront() }
        function onComposeRequested() {
            window.bringToFront()
            window.composeFromLaunch()
        }
        // The person dragged the menu bar item out (macOS): Hyperbox stays in the Dock only.
        function onRemoved() { notificationPrefs.showIn = "dock" }
        // The tray's or the menu bar item's Quit, the Dock menu's Quit and a quit from the
        // system (macOS): an explicit quit.
        function onQuitRequested() { window.requestQuit() }
    }
    function explainDenial() {
        // The shell can load before startMail sets desktop: both follow mailOpen.
        if (!desktopStarted) return
        if (desktop.liveProfile && desktop.backgroundReady && !Tray.available
                && !desktop.backgroundAllowed && !notificationPrefs.explainedDenial && shell.item && lookingAtMail) {
            notificationPrefs.explainedDenial = true
            shell.item.compose.showToast({ message: qsTr("Your desktop does not let Hyperbox run in the background. Closing the window quits Hyperbox") })
        }
    }

    function openNotification(kind, account, target, detail) {
        // The update's button takes the step; a click on its text shows the toast again.
        if (kind === "updateAction") return updateFlow.takeOffer()
        if (kind === "update") {
            updatePrefs.offerDismissed = 0
            return
        }
        if (!shell.item || kind === "open") return
        // A booking opens in the bookings list; a lost calendar opens Settings › Booking.
        if (kind === "booking") return openBookingAt("bookings", detail)
        if (kind === "bookingSettings") return openSettingsSection(qsTr("Booking"))
        // Join opens the event's video link; the browser comes to the front, not Hyperbox.
        if (kind === "join") return openUrl(detail)
        if (kind === "event" || kind === "day" || kind === "today")
            return openCalendarAt(kind === "event" ? "e:" + target : "", kind === "today" ? "" : detail)
        if (!notificationAccounts.some(a => a.id === account)) return
        onMail(() => routeNotification(kind, account, target))
    }
    // The bookings list opens in Calendar; everything set once opens in Settings › Booking
    // (owner, 2026-11-28): "setup", "new", "et:<id>", "settings". `reply`: the recipient of the
    // reply that asked to set up booking.
    property var bookingTarget: null
    function openBookingAt(view, booking = "", reply = "") {
        if (view !== "bookings") {
            const page = view === "setup" ? "setup" : view === "new" ? "editor" : view.startsWith("et:") ? "editor" : "auto"
            showSettings(Qt.OtherFocusReason)
            Qt.callLater(() => settingsView.item?.openBooking(page === "setup" ? "auto" : page, view.startsWith("et:") ? view.slice(3) : "", reply))
            return
        }
        settingsOpen = false
        bookingTarget = { view: view, booking: booking }
        requestWorkspace(true)
        showBookingTarget()
    }
    function showBookingTarget() {
        if (!bookingTarget || !displayingCalendar) return
        const target = bookingTarget
        bookingTarget = null
        calendar.item.openBooking(target.view, target.booking)
    }
    function openSettingsSection(name) {
        showSettings(Qt.OtherFocusReason)
        Qt.callLater(() => {
            settingsView.item?.pages.openSection(name)
            settingsView.item?.nav.focusCurrent()
        })
    }
    // Updates: the two switches of Settings › General, the last good
    // check, and the versions that decide the toast at start (U8, U11).
    Settings {
        id: updatePrefs
        location: AppInfo.settingsFile
        category: "updates"
        property bool checkAutomatically: true
        property bool installAutomatically: true
        property real lastChecked: 0
        property string lastRunVersion: ""
        // "Restart to update" was pressed for this version; cleared once it runs.
        property string restartVersion: ""
        // The "didn't install" toast showed for this version.
        property string failToastFor: ""
        // The release notes the feed gave, by version (UpdateFlow.installedNotes).
        property string notesJson: "{}"
        // The new version's toast was dismissed at this time (ms); it hides for a day.
        property real offerDismissed: 0
        // The desktop notification showed for this version and step ("0.3.0:update").
        property string notifiedOffer: ""
    }
    readonly property alias updates: updateFlow
    UpdateFlow {
        id: updateFlow
        prefs: updatePrefs
        offline: window.mailOpen && MailService.status === "Offline"
        // Through the normal quit path (C16 asks about the Outbox); the update applies only when
        // the quit really happens. It waits for the popup that asked (More, the palette) to
        // finish its exit: a window torn down during an exit transition crashes Qt.
        onQuitRequested: restartAfterPopups.restart()
    }
    Timer {
        id: restartAfterPopups
        interval: Theme.duration.exit + 50
        onTriggered: {
            if (!shell.item) {
                updateFlow.prepare()
                return window.quitApp()
            }
            const compose = shell.item.compose
            compose.restarting = true
            compose.beforeRestart = () => updateFlow.prepare()
            window.requestQuit()
        }
    }
    Connections {
        target: updateFlow
        function onAboutRequested(focus) {
            window.openSettingsSection(focus === "notes" ? qsTr("About") : qsTr("General"))
            Qt.callLater(() => settingsView.item?.pages.focusUpdates(focus))
        }
    }
    Connections {
        target: shell.item?.compose ?? null
        // Cancel in the quit dialog: no restart, and the version is not "tried".
        function onRestartingChanged() { if (!shell.item.compose.restarting && !updateFlow.restarting) updateFlow.cancelRestart() }
    }
    // The toast at start (U8 "updated", U11 "didn't install"), once, when the window shows and
    // no compose sheet is open.
    Timer {
        interval: 1200
        repeat: true
        running: updateFlow.startToast !== "" && !!shell.item && window.visible && window.lookingAtMail && !window.settingsOpen
        onTriggered: {
            const compose = shell.item.compose
            if (compose.sheet.visible) return
            if (updateFlow.startToast === "updated")
                compose.showToast({ message: qsTr("Hyperbox is updated to %1").arg(updateFlow.version), action: qsTr("What is new") },
                                  () => updateFlow.aboutRequested("notes"))
            else
                compose.showToast({ message: qsTr("Hyperbox %1 did not install").arg(updatePrefs.restartVersion), action: qsTr("Details"), tone: "error" },
                                  () => updateFlow.aboutRequested("restart"))
            updateFlow.startToastShown()
        }
    }
    // A new version: the inverted toast with the next step ("Update now", "Restart to update"),
    // while the person looks at mail and no other toast shows. Dismiss hides it for a day.
    Timer {
        interval: 1200
        repeat: true
        running: updateFlow.offer !== "" && updateFlow.startToast === "" && !!shell.item && window.visible
            && window.lookingAtMail && !window.settingsOpen
        onTriggered: {
            const compose = shell.item.compose
            if (compose.sheet.visible || compose.toast.visible || updateFlow.offerSnoozed(Date.now())) return
            compose.showToast({ message: updateFlow.offerTitle, icon: "download", action: updateFlow.offerAction,
                                tone: "inverse", onDismiss: () => updateFlow.dismissOffer() },
                              () => updateFlow.takeOffer())
        }
    }
    // The desktop notification: once for each version and step.
    readonly property string updateOfferKey: updateFlow.offer === "" ? "" : updateFlow.newVersion + ":" + updateFlow.offer
    onUpdateOfferKeyChanged: notifyUpdate()
    function notifyUpdate() {
        if (!desktopStarted || updateOfferKey === "" || updatePrefs.notifiedOffer === updateOfferKey) return
        updatePrefs.notifiedOffer = updateOfferKey
        desktop.updateAvailable(updateFlow.offerTitle, updateFlow.offerBody,
                                updateFlow.offer === "details" ? "" : updateFlow.offerAction)
    }
    Connections {
        target: updateFlow
        // The step changed (the download started or ended): the toast shows the new one.
        function onOfferChanged() {
            const toast = shell.item?.compose.toast
            if (toast && toast.visible && toast.inverse) toast.close()
        }
    }
    // P4: a package manager may have installed a newer version while Hyperbox ran.
    onActiveChanged: if (active && updateFlow.packaged) updateFlow.source.refreshInstalled()

    Settings {
        id: bookingPrefs
        location: AppInfo.settingsFile
        category: "booking"
        property bool notify: true
    }
    // An agent shows a thread, a draft or an event (open_in_hyperbox; docs/adr/0023), and Open in
    // Settings › AI › Recent activity.
    Connections {
        target: window.mailOpen ? Agents : null
        function onOpenRequested(kind, account, target) { window.openAgentTarget(kind, account, target) }
    }
    // An agent reads and changes settings through the same Settings objects (docs/adr/0023).
    // Every setting's value for the usage data (docs/adr/0026), once the mail service runs.
    UsageSettings { running: window.mailOpen && Analytics.enabled }
    AgentSettings {
        source: window.mailOpen ? Agents : null
        stores: ({ appearance: appearanceSettings, compose: composeSettings, privacy: privacySettings,
                   notifications: notificationPrefs, booking: bookingPrefs })
        onWritten: (category, name, value) => {
            if (category === "booking" && name === "notify") Booking.setNotify(value)
            else if (category === "compose" && name === "undoSend") Composer.setUndoWindow(value)
        }
        onChanged: category => settingsView.item?.pages.reloadSettings(category)
    }
    function openAgentTarget(kind, account, target) {
        if (!shell.item) return
        bringToFront()
        if (kind === "event") return openCalendarAt("e:" + target, "")
        settingsOpen = false
        if (kind === "thread") onMail(() => routeNotification("thread", account, Number(target), false))
        else if (kind === "draft") onMail(() => shell.item.compose.resumeDraft(target))
    }
    // A booking change while the window is active: a toast where the person looks (the Notifier
    // shows it while the window is not active).
    Connections {
        target: window.mailOpen ? Booking : null
        function onNotice(summary, start, booking) {
            if (!window.lookingAtMail || !shell.item) return
            const when = start ? " · " + Format.locale.toString(new Date(start), "ddd, MMM d") + ", "
                + Format.locale.toString(new Date(start), Format.locale.timeFormat(Locale.ShortFormat)) : ""
            const open = () => booking ? window.openBookingAt("bookings", booking) : window.openSettingsSection(qsTr("Booking"))
            if (window.displayingCalendar && !window.settingsOpen) calendar.item.bookingNotice(summary + when, open)
            else shell.item.compose.showToast({ message: summary + when, action: qsTr("Show") }, open)
        }
    }
    // A test records the link in place of opening a browser.
    property var openUrl: url => Qt.openUrlExternally(url)
    // A reminder or a change opens its event card; a cancellation or a summary opens its day;
    // the missed-reminders summary opens today.
    property var calendarTarget: null
    // `create`: a new event today (the palette's "New event" from Mail or Settings).
    function openCalendarAt(key, date, create = false) {
        settingsOpen = false
        calendarTarget = { key: key, date: date, create: create }
        requestWorkspace(true)
        showCalendarTarget()
    }
    function showCalendarTarget() {
        if (!calendarTarget || !displayingCalendar) return
        const target = calendarTarget
        calendarTarget = null
        // After the page takes the keys: it makes an event only while it is the active page.
        if (target.create) Qt.callLater(() => calendar.item?.createOnDate(calendar.item.today))
        else if (target.key) calendar.item.openEvent(target.key, target.date)
        else if (target.date) calendar.item.selectDate(calendar.item.parseDate(target.date))
        else calendar.item.goToday()
    }
    // `chosen`: the person clicked a notification; an agent that shows a thread is not a choice.
    function routeNotification(kind, account, target, chosen = true) {
        if (kind === "signin") {
            settingsAccount = account
            reconnectFromNotification = true
            settingsOpen = true
            routeSettingsAccount()
        } else {
            settingsOpen = false
            if (kind === "thread" || kind === "inbox")
                shell.item.openInboxNotification(account, kind === "thread" ? target : -1, chosen)
            else if (kind === "outbox")
                shell.item.compose.openFailedMessage(target)
        }
    }

    property bool reconnectFromNotification: false
    function routeSettingsAccount() {
        if (!settingsView.item || settingsAccount < 0) return
        const pages = settingsView.item.pages
        pages.openSection(qsTr("Accounts"))
        pages.openAccount(settingsAccount)
        // The banner's and the account row's "Fix": the card's first action.
        pages.focusFix()
        if (reconnectFromNotification) pages.reconnect()
        reconnectFromNotification = false
        settingsAccount = -1
    }

    Settings {
        id: placement
        location: AppInfo.settingsFile
        category: "window"
        property rect normalBounds: Qt.rect(0, 0, 0, 0)
        property bool maximized: false
    }

    // A start at login (--background) loads the window and waits: the tray, a launch or a
    // notification opens it.
    function openAtStart() {
        // A desktop theme change calls this again: it must not move or resize an open window.
        if (AppInfo.startHidden || opened) return
        placeWindow()
        if (placement.maximized) showMaximized()
        else show()
        opened = true
    }
    // A new message from the tray or the desktop entry's Compose action.
    function composeFromLaunch() {
        onMail(() => shell.item?.compose.newMessage("tray"))
    }
    // A new message from a mailto: link that the desktop opened with Hyperbox. The app read the
    // link (hyperbox_desktop::mailto): `fields` is JSON { to, cc, bcc, subject, body }.
    function composeFromMailto(fields: string) {
        let link
        try { link = JSON.parse(fields) } catch (e) { return }
        onMail(() => shell.item?.compose.open("new", -1, link.to, link, "", "link"))
    }
    // Shows the window in front, from the tray.
    function bringToFront() {
        openWindow()
        raise()
        requestActivate()
    }

    property bool opened: false
    // A notification, the tray or a launch (instance.cpp) shows a hidden or minimized window as it
    // was before: maximized, or in the normal state (#493). No show() after it: that puts a
    // maximized window in the normal state.
    function openWindow() {
        if (opened && visible && visibility !== Window.Minimized) return
        if (!opened) placeWindow()
        if (placement.maximized) showMaximized()
        else showNormal()
        opened = true
    }
    function placeWindow() {
        const saved = placement.normalBounds
        if (saved.width > 0 && saved.height > 0) {
            // A monitor can be disconnected between launches. Let the desktop choose the
            // position when the old title bar would be unreachable, or on Wayland.
            const display = Qt.application.screens.find(s =>
                saved.x + Math.min(64, saved.width) > s.virtualX && saved.x < s.virtualX + s.width - 32
                && saved.y >= s.virtualY && saved.y < s.virtualY + s.height - 32)
            const target = display ?? window.screen
            width = Math.max(minimumWidth, Math.min(saved.width, target.width))
            height = Math.max(minimumHeight, Math.min(saved.height, target.height))
            if (display && !Qt.platform.pluginName.startsWith("wayland")) {
                x = saved.x
                y = saved.y
            }
        }
    }

    function savePlacement() {
        if (!opened) return
        if (visibility === Window.Windowed) {
            placement.normalBounds = Qt.rect(x, y, width, height)
            placement.maximized = false
        } else if (visibility === Window.Maximized) {
            placement.maximized = true
        }
    }
    // The window manager can deliver a resize and a state change in either order.
    Timer { id: savePlacementLater; interval: 150; onTriggered: window.savePlacement() }
    onXChanged: if (opened) savePlacementLater.restart()
    onYChanged: if (opened) savePlacementLater.restart()
    onWidthChanged: if (opened) savePlacementLater.restart()
    onHeightChanged: if (opened) savePlacementLater.restart()
    onVisibilityChanged: if (opened) savePlacementLater.restart()
    // The tray or the desktop's background permission keeps Hyperbox running with no window (a
    // seam for tests).
    property var runsInBackground: () => Tray.available || desktopStarted && desktop.liveProfile && desktop.backgroundAllowed
    // Closing the window quits, where the person chooses it (a seam for tests).
    property var closeQuits: () => Platform.closeCanQuit && notificationPrefs.closeAction === "quit"
    // Hides the window while Hyperbox runs on: the drafts are saved first, and the first time
    // the desktop says that Hyperbox still runs.
    function keepInBackground() {
        if (!shell.item) return window.close()
        if (!shell.item.compose.flushDrafts()) return
        hide()
        if (!notificationPrefs.explainedBackground) {
            notificationPrefs.explainedBackground = true
            desktop.stillRunning()
        }
    }
    onClosing: close => {
        savePlacement()
        // An explicit quit (`requestQuit`) runs the quit flow, which sets `quitting`: the window
        // goes, and `quitApp` ends the app. A close with no quit flow (the window's close button,
        // or a Qt.quit() from a host) keeps Hyperbox running in the background, unless the person
        // chose that closing the window quits: then the close is that explicit quit. It runs after
        // this close, which the quit flow's own close of the window must not be inside.
        if (shell.item?.compose.quitting) return
        if (shell.item && closeQuits()) {
            close.accepted = false
            Qt.callLater(window.requestQuit)
            return
        }
        if (shell.item && runsInBackground()) {
            close.accepted = false
            keepInBackground()
            return
        }
        // A compose window or a thread's window keeps Hyperbox open, as in other mail apps; the
        // last one to close quits (`secondaryWindowClosed`).
        if (shell.item?.secondaryWindows) {
            close.accepted = false
            if (shell.item.compose.flushDrafts()) hide()
            return
        }
        if (shell.item) {
            close.accepted = shell.item.compose.mayQuit()
            if (!close.accepted) settingsOpen = false
        }
    }

    // Reduced motion keeps fades and stops movement (Theme.fade). Nothing moves without shaders:
    // the transitions are drawn with them.
    Binding {
        target: Theme
        property: "motionScale"
        value: !Graphics.shaders ? 0
            : appearanceSettings.motion === "full" ? 1
            : appearanceSettings.motion === "reduced" ? 0
            : DesktopTheme.motionScale
    }

    // Let popup exit transitions release focus while their window still has a
    // content item. Destroying the window first can crash Qt during a quick quit.
    property bool shuttingDown: false
    Connections {
        target: Qt.application
        function onAboutToQuit() {
            window.savePlacement()
            // A calendar page still being built in the background is finished first: a cancel
            // in the middle destroyed its range controller before the bindings that read it.
            calendar.asynchronous = false
            window.shuttingDown = true
        }
    }

    // A theme change fades the old frame out over the new colors.
    ThemeStage {
        id: stage
        anchors.fill: parent

        // M18: the calendar and the settings fade over the mail on the render thread.
        WorkspaceTransition { id: workspaceFade; shown: window.displayingCalendar; animate: !window.settingsOpen; target: calendar }
        WorkspaceTransition { id: settingsFade; shown: window.settingsOpen; target: settingsView }

        // The app rail (sidebar.md direction B): one rail for mail, calendar and settings, so it
        // never moves; the page beside it shows the app for the account chosen in it.
        readonly property Item page: window.displayingCalendar ? calendar.item : shell.item
        // The window buttons keep the rail on every page: its top is their room.
        readonly property bool railShown: window.mailReady && !!shell.item
            && (chrome.buttonsInset > 0 || window.settingsOpen || (page?.railShown ?? true))
        readonly property real pageLeft: railShown ? Theme.railWidth : 0
        AppRail {
            id: windowRail
            z: 1
            buttonsRoom: chrome.buttonsInset
            visible: stage.railShown
            anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
            calendar: window.calendarOpen && !window.settingsOpen
            settingsCurrent: window.settingsOpen
            mailCount: shell.item?.sidebarTotal ?? 0
            countUnread: shell.item?.countUnread ?? false
            accounts: shell.item?.singleAccount ? [] : shell.item?.sidebarAccounts ?? []
            scopeIndex: shell.item?.scopeIndex ?? -1
            panelShown: stage.page?.panelShown ?? true
            showToggle: !window.settingsOpen
            moreNote: !updateFlow.dot ? "" : updateFlow.menuAction === "update" ? qsTr("update available") : qsTr("update ready")
            contextEnabled: !window.adding && !window.calendarPending
            profile: AppInfo.profile
            onMailRequested: reason => {
                if (window.settingsOpen) window.closeSettings()
                window.requestWorkspace(false, reason)
            }
            onCalendarRequested: reason => {
                if (window.settingsOpen) window.closeSettings()
                if (window.displayingCalendar && !window.settingsOpen) calendar.item.chooseCalendar(reason)
                else window.requestWorkspace(true, reason)
            }
            onScopeRequested: (index, reason) => {
                window.workspaceFocusReason = reason
                shell.item?.chooseAccount(index)
            }
            onMoreRequested: button => shell.item?.openGlobalMore(button, window.displayingCalendar ? calendar.item : null)
            onSettingsRequested: reason => {
                window.showSettings(reason)
                window.settingsFromRail = window.settingsOpen
            }
            onToggleRequested: reason => {
                if (window.displayingCalendar) calendar.item.toggleNavigation(reason)
                else shell.item?.toggleSidebar(reason)
            }
        }

        Loader {
            id: shell
            anchors { fill: parent; leftMargin: stage.pageLeft; rightMargin: themeEditor.dockWidth }
            active: !window.shuttingDown && window.mailReady
            visible: (!window.settingsOpen || settingsFade.progress < 1) && (!window.displayingCalendar || workspaceFade.progress < 1)
            enabled: !window.settingsOpen && !window.displayingCalendar && !window.adding
            onLoaded: window.explainDenial()
            sourceComponent: AppShell {
                rememberMailbox: true
                onSignatureWindowRequested: (account, tone, address, name) => window.editSignature(account, tone, address, name)
                updates: updateFlow
                windowHandlesClose: true
                appRail: windowRail
                frameWidth: stage.width - themeEditor.dockWidth
                workspaceActive: !window.displayingCalendar && !window.settingsOpen && !window.adding
                calendarPending: window.calendarPending
                onCalendarRequested: reason => window.requestWorkspace(true, reason)
                onBookingRequested: view => window.openBookingAt(view)
                onBookingSetupFromReply: reply => window.openBookingAt("setup", "", reply)
                onMailRequested: reason => window.requestWorkspace(false, reason)
                readingVisible: !window.calendarOpen && window.lookingAtMail && !window.settingsOpen && !window.adding
                readingPane: appearanceSettings.readingPane
                onReadingPaneRequested: v => appearanceSettings.readingPane = v
                density: appearanceSettings.density
                previews: appearanceSettings.previews
                accountStyle: appearanceSettings.accountStyle
                onDensityRequested: v => appearanceSettings.density = v
                onPreviewsRequested: on => appearanceSettings.previews = on
                dimReadThreads: appearanceSettings.dimReadThreads
                countUnread: appearanceSettings.sidebarCounts === "unread"
                matchHtmlMail: appearanceSettings.matchHtmlMail
                defaultReplyAll: composeSettings.defaultReply === "replyAll"
                searchOnServer: advancedSettings.searchOnServer
                editorSettings: advancedSettings
                onEditorSettingsRequested: window.openSettingsSection(qsTr("Advanced"))
                markExternal: composeSettings.markExternal
                internalDomainsText: composeSettings.internalDomains
                preparedPages: advancedSettings.preparedPages
                blockRemoteImages: privacySettings.blockRemoteImages
                gravatar: privacySettings.gravatar
                companyLogos: privacySettings.companyLogos
                senderFaces: privacySettings.senderFaces
                addedAccount: window.added
                addedCalendars: window.addedCalendars
                onAddedSeen: {
                    window.added = ""
                    window.addedCalendars = []
                }
                onAddAccount: window.adding = true
                onOpenSettings: reason => window.showSettings(reason)
                onOpenAccountSettings: account => {
                    window.settingsAccount = account
                    window.settingsOpen = true
                    // Settings still fading out keeps its page: no new load routes it.
                    window.routeSettingsAccount()
                }
            }
        }

        // Loading by URL keeps the calendar QML and its store reader off the mail startup path.
        // Once the mail is on the screen, the page is built between frames in the background,
        // so the first visit shows it at once (a cold build took 145 ms on real mail).
        // It holds about 95 MB from then on; made at the first visit, the wait showed (owner,
        // 2026-12-21).
        Timer {
            interval: 1500
            running: !window.calendarVisited && !!shell.item?.mailboxChosen && window.mailReady
            onTriggered: window.calendarVisited = true
        }
        Loader {
            id: calendar
            objectName: "calendarLoader"
            anchors { fill: parent; leftMargin: stage.pageLeft; rightMargin: themeEditor.dockWidth }
            active: window.calendarVisited && !window.shuttingDown && window.mailReady
            asynchronous: true
            visible: active && (!window.settingsOpen || settingsFade.progress < 1) && (window.displayingCalendar || workspaceFade.progress > 0)
            enabled: window.displayingCalendar && !window.settingsOpen && !window.adding
            property url pageSource: Qt.resolvedUrl("CalendarWeekPage.qml")
            property int retryCount: 0
            source: retryCount ? pageSource + "?retry=" + retryCount : pageSource
            Binding { target: calendar.item; property: "embedded"; value: true; when: !!calendar.item }
            Binding { target: calendar.item; property: "sidebarExpanded"; value: shell.item?.sidebarExpanded ?? true; when: !!calendar.item }
            Binding { target: calendar.item; property: "workspaceActive"; value: calendar.enabled; when: !!calendar.item }
            Binding { target: calendar.item; property: "workspaceMenuOpen"; value: shell.item?.globalMenusOpen ?? false; when: !!calendar.item }
            Binding { target: calendar.item; property: "gravatar"; value: privacySettings.gravatar; when: !!calendar.item }
            Binding { target: calendar.item; property: "senderFaces"; value: privacySettings.senderFaces; when: !!calendar.item }
            Binding { target: calendar.item; property: "appRail"; value: windowRail; when: !!calendar.item }
            Binding { target: calendar.item; property: "frameWidth"; value: stage.width - themeEditor.dockWidth; when: !!calendar.item }
            // One account choice for both apps: the calendar shows the account chosen in the rail.
            Binding { target: calendar.item; property: "accountScope"; value: shell.item?.scope ?? -1; when: !!calendar.item && !!shell.item }
            Connections {
                target: calendar.item
                function onMailRequested(reason) { window.requestWorkspace(false, reason) }
                function onSettingsRequested(reason) { window.showSettings(reason) }
                function onBookingSettingsRequested(view) { window.openBookingAt(view) }
                function onAddAccountRequested() { window.adding = true }
                function onMoreRequested(anchor) { shell.item?.openGlobalMore(anchor, calendar.item) }
                function onSidebarExpansionRequested(expanded) { if (shell.item) shell.item.sidebarExpanded = expanded }
                function onAccountScopeRequested(account) {
                    const index = shell.item?.nav.accounts.findIndex(a => a.id === account) ?? -1
                    shell.item?.chooseAccount(account < 0 ? -1 : index)
                }
            }
        }

        Timer {
            id: loadDelay
            interval: 150
            running: window.calendarPending && calendar.status === Loader.Loading
            onRunningChanged: if (running) statusMessage.slow = false
            onTriggered: statusMessage.slow = true
        }
        Loader {
            id: statusMessage
            property bool slow: false
            readonly property bool failed: calendar.status === Loader.Error
            active: window.calendarPending && !window.settingsOpen && (failed || slow)
            anchors.top: parent.top
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.topMargin: Theme.space4
            width: Math.min(420, parent.width - Theme.space4 * 2)
            sourceComponent: Banner {
                text: statusMessage.failed ? qsTr("Calendar could not open.") : qsTr("Opening Calendar…")
                icon: statusMessage.failed ? "alert" : "calendar"
                tone: statusMessage.failed ? "warning" : ""
                action: statusMessage.failed ? qsTr("Retry") : qsTr("Back to Mail")
                secondaryAction: statusMessage.failed ? qsTr("Back to Mail") : ""
                onActionClicked: statusMessage.failed ? window.retryCalendar() : window.requestWorkspace(false)
                onSecondaryActionClicked: window.requestWorkspace(false)
                Component.onCompleted: if (statusMessage.failed) focusAction()
                Connections {
                    target: statusMessage
                    function onFailedChanged() { if (statusMessage.failed) Qt.callLater(focusAction) }
                }
            }
        }

        Loader {
            id: settingsView
            anchors { fill: parent; leftMargin: stage.pageLeft }
            // Settings is made on its first open and kept: every page is in it, and making them
            // all again took about 300 ms on each open (a debug build). Hidden, it costs no frame.
            property bool made: false
            active: !window.shuttingDown && window.mailReady && (window.settingsOpen || made)
            visible: window.settingsOpen || settingsFade.progress > 0
            enabled: window.settingsOpen && !window.adding
            onLoaded: {
                made = true
                window.routeSettingsAccount()
            }
            sourceComponent: SettingsView {
                system: SystemSetup
                appearance: appearanceSettings
                updates: updateFlow
                notifications: notificationPrefs
                desktop: window.desktop
                advanced: advancedSettings
                compose: composeSettings
                ai: aiSettings
                privacy: privacySettings
                onClosed: window.closeSettings()
                onAdded: (name, calendars) => {
                    window.addedCalendars = calendars
                    window.added = name
                }
                onOpenOutbox: window.onMail(() => shell.item?.go(-1, "outbox", ""))
                onBookingRequested: view => window.openBookingAt(view)
                // "Back to your reply": the reply is still open, with Share times.
                onBookingBackToReply: window.onMail(() => shell.item?.compose.shareBookingTimes("settings"))
                onBookingCompose: text => window.onMail(() => shell.item?.compose.newMessageWithText(text))
                onBookingShareTimes: window.onMail(() => shell.item?.compose.shareBookingTimes("settings"))
                themeState: appTheme
                onThemeEditRequested: (entry, copy) => window.editTheme(entry, copy)
                onSignatureWindowRequested: (account, tone, address, name) => window.editSignature(account, tone, address, name)
                onThemeImportRequested: source => themeImport.start(source)
                onReadingPaneChosen: v => shell.item ? shell.item.chooseLayout(v) : appearanceSettings.readingPane = v
            }
        }

        // The theme editor (artboard ThemeEditor) docks at the right of the mail or the calendar, so
        // its colors show on the real app while it is open. Settings closes while it is open and
        // comes back to Appearance after it.
        Loader {
            id: themeEditor
            readonly property real dockWidth: active ? width : 0
            anchors { top: parent.top; bottom: parent.bottom; right: parent.right }
            width: item?.implicitWidth ?? 0
            active: window.themeEditing && !window.shuttingDown
            sourceComponent: ThemeEditor {
                themes: appTheme
                onClosed: (id, use) => window.themeEdited(id, use)
            }
        }
        ThemeImport {
            id: themeImport
            themes: appTheme
            onImported: (id, text) => appTheme.result(id, text)
            onEditRequested: entry => window.editTheme(entry, false)
        }

        // Side buttons and Alt+Left/Right go to the mail or Settings on screen; the calendar and
        // Add account handle their own.
        NavRouter {
            anchors.fill: parent
            z: 3
            surface: window.setupShown ? null
                : window.settingsOpen ? (settingsView.item ?? null)
                : window.displayingCalendar || window.calendarPending ? null
                : (shell.item ?? null)
        }

        // The store did not open: why, and the next step, in place of the mail.
        Loader {
            id: startupProblem
            objectName: "startupProblem"
            anchors.fill: parent
            active: !window.shuttingDown && !window.mailOpen && (Startup.problem !== "" || window.startupRetrying)
            sourceComponent: StartupProblem {
                problem: Startup.problem
                file: Startup.file
                folder: Startup.folder
                detail: Startup.detail
                busy: window.startupRetrying
                onRetryRequested: {
                    window.startupRetrying = true
                    Startup.retry()
                }
            }
        }

        // Add account fades over the app (in when opened, out into the added account's inbox).
        WorkspaceTransition { id: setupFade; shown: window.setupShown; target: setup }
        Loader {
            id: setup
            z: 2
            anchors.fill: parent
            active: !window.shuttingDown && window.mailOpen && (window.setupShown || setupFade.progress > 0)
            enabled: window.setupShown
            onItemChanged: window.holdSetup()
            sourceComponent: AddAccount {
                firstRun: window.setupNeeded
                // Google answered while the browser had the focus.
                raiseWindow: () => window.bringToFront()
                onKeepOpenChanged: window.holdSetup()
                onHandedOffChanged: window.holdSetup()
                onClosed: window.adding = false
                onAdded: (name, calendars) => {
                    window.addedCalendars = calendars
                    window.added = name
                    window.adding = false
                }
            }
        }
    }

    // Under the app (z), so it takes only the presses that no control takes: the window
    // buttons' room and the top edge that moves the window. Declared after the stage, which
    // stays the window's first child.
    WindowChrome {
        id: chrome
        z: -1
        content: window.contentItem
        active: Platform.contentUnderTitleBar && appearanceSettings.hideTitleBar
    }

    // Windows and Linux: the window buttons, drawn by the app at the window's top-right corner
    // over the header there, which keeps their room (WindowFrame).
    WindowButtons {
        id: windowButtons
        z: 1000
        window: window
        visible: chrome.active && chrome.appButtons
        anchors { top: parent.top; right: parent.right }
        // The page at the corner, which sits in an island (6 px from the window's edges) in the
        // Islands layout, except in a narrow window.
        readonly property Item page: window.setupShown ? setup.item
            : window.settingsOpen ? settingsView.item
            : window.displayingCalendar ? calendar.item : shell.item
        inset: page?.islands ? 6 : 0
        cornerRadius: inset > 0 ? Theme.radiusMd : 0
        // In line with the actions of the header below: the calendar toolbar (56 px), a list
        // page's title row, else the reader toolbar's and the pages' 48 px row.
        center: window.settingsOpen || window.setupShown ? inset + rowHeight / 2
            : window.displayingCalendar ? inset + 28
            : (shell.item?.cornerActionsCenter ?? -1) >= 0 ? shell.item.cornerActionsCenter
            : inset + rowHeight / 2
    }
    // Linux: the frame the desktop gives no more, over everything in the window (popups are in the
    // window's overlay, a million up).
    WindowEdge {
        id: edge
        z: 2000000
        window: window
        active: chrome.active && Platform.appWindowFrame
        radius: window.cornerRadius
    }
    Binding { target: WindowFrame; property: "buttonsRoom"; value: windowButtons.visible ? windowButtons.room : 0 }

    // The one entry for every explicit quit: Ctrl Q, the app menu's Quit (macOS), the tray's
    // or the menu bar item's Quit, the Dock menu's Quit and a quit from the system (Tray's
    // quitRequested), the More menu's Quit. It asks about unsent mail, saves the drafts, then
    // ends the app (`compose.quit`, which sets `quitting`): the window lets its close through
    // while `quitting` is set, where a close of the window alone only hides it when Hyperbox
    // runs in the background (`onClosing`). The question shows in the window, which may be
    // hidden (a quit from the Dock or the tray). The flow ends the app through `quitApp`,
    // whether the window shows, hid or never showed (a start at login).
    function requestQuit() {
        if (!shell.item) return window.quitApp()
        window.settingsOpen = false
        if (shell.item.compose.mayQuit()) shell.item.compose.quit()
        else window.bringToFront()
    }
    // The setup page covers the mail while it adds accounts (the queue of accounts from
    // other apps too): the mail's own Ctrl Q cannot see the key there. On macOS the menu bar's
    // Quit owns the key (MacMenuBar): a second Ctrl Q here makes the key ambiguous, and Qt then
    // runs neither.
    KeyAction {
        action: "app.quit"
        enabled: !Platform.nativeMenuBar
            && (!shell.item || window.setupShown || window.settingsOpen || window.calendarOpen)
        onActivated: window.requestQuit()
    }
    // On macOS a menu bar item takes an action's first key (MacMenuBar); these take its others.
    KeyAction { action: "app.quit"; firstKeyInMenu: true; enabled: Platform.nativeMenuBar; onActivated: window.requestQuit() }
    KeyAction { action: "app.newMessage"; firstKeyInMenu: true; enabled: Platform.nativeMenuBar && window.mailReady; onActivated: window.composeFromLaunch() }
    KeyAction { action: "app.minimize"; firstKeyInMenu: true; enabled: Platform.nativeMenuBar; onActivated: window.showMinimized() }
    // The entry points of the native menu bar on macOS (MacMenuBar): what the rail, the keys and
    // the palette do, from the menu.
    // The menu bar is the app's: Edit and Window act on the window in front, which can be a compose
    // window or a thread's own window.
    function frontWindow() {
        return shell.item?.compose.windows.concat(shell.item.readerWindows, shell.item.originalWindows).find(w => w.active) ?? window
    }
    function toggleSettings() {
        if (window.settingsOpen) window.closeSettings()
        else window.showSettings(Qt.TabFocusReason)
    }
    function showWorkspaceFromMenu(wantCalendar) {
        window.settingsOpen = false
        window.requestWorkspace(wantCalendar, Qt.TabFocusReason)
    }
    // The menu bar's Command Palette carries Ctrl K, and the native menu cannot tell its click
    // from the key: both count as the shortcut.
    function openPalette() { if (commandCenter.keysEnabled) commandCenter.open("shortcut") }
    function openShortcuts(via) {
        if (window.displayingCalendar) calendar.item.openShortcuts(via)
        else shell.item?.openShortcutSheet(via)
    }
    function toggleNavigation() {
        if (window.displayingCalendar) calendar.item.toggleNavigation(Qt.TabFocusReason)
        else shell.item?.toggleSidebar(Qt.TabFocusReason)
    }
    // The native menu bar, where the system draws one (the rail and the keys are the menu elsewhere).
    Component { id: macMenuBar; MacMenuBar { host: window } }
    property QtObject menuBar: null

    readonly property bool workspaceKeys: mailReady && !adding && !settingsOpen
        && (calendarPending || ((displayingCalendar ? calendar.item?.calendarKeys : shell.item?.mailKeys) ?? false))
    KeyAction { action: "app.goCalendar"; enabled: window.workspaceKeys; onActivated: window.requestWorkspace(true, Qt.TabFocusReason) }
    KeyAction { action: "app.goMail"; enabled: window.workspaceKeys; onActivated: window.requestWorkspace(false, Qt.TabFocusReason) }
    Shortcut { sequence: "Esc"; enabled: window.calendarPending && !window.settingsOpen; onActivated: window.requestWorkspace(false) }

    // Ctrl , opens Settings, and closes it again (design-system page SettingsNav).
    KeyAction {
        action: "app.settings"
        firstKeyInMenu: Platform.nativeMenuBar
        enabled: window.mailReady && !window.adding
        onActivated: window.toggleSettings()
    }
    // Return keyboard focus to the workspace that opened Settings.
    // Settings opened from the rail give the focus back to the rail's Settings button.
    property bool settingsFromRail: false

    property bool themeEditing: false
    // The signature editor (artboard Signatures), a modal sheet: made on first use and kept.
    property var signatureWindow: null
    // The app under the sheet takes no input: Qt gives a press that a TapHandler in the sheet
    // leaves (a passive grab) to the TapHandlers of the page under a modal popup too.
    Binding {
        target: stage
        property: "enabled"
        value: false
        when: window.signatureWindow?.visible ?? false
    }
    function editSignature(account, tone, address, name) {
        if (!signatureWindow) signatureWindow = signatureWindowMaker.createObject(window.contentItem)
        signatureWindow.edit(account, tone, address, name)
        // From a composer in its own window: the sheet is over the main window.
        if (!window.active) window.bringToFront()
    }
    Component {
        id: signatureWindowMaker
        SignatureWindow {
            ai: aiSettings
            // Settings › AI is behind the sheet: the sheet closes first (Cancel asks when there are
            // changes, and the person clicks the tip again).
            onTurnOnAiRequested: {
                if (editor.dirty && !editor.isNew || editor.isNew && editor.canUndo) {
                    cancel()
                    return
                }
                leave()
                window.openSettingsSection(qsTr("AI"))
            }
        }
    }

    function editTheme(entry, copy) {
        themeEditing = true
        closeSettings()
        Qt.callLater(() => themeEditor.item?.start(entry, copy))
    }
    function themeEdited(id, use) {
        themeEditing = false
        if (use && id) {
            if (appTheme.scheme === "light" && appearanceSettings.themeLight !== "") appearanceSettings.themeLight = id
            else appearanceSettings.theme = id
        }
        applyTheme()
        openSettingsSection(qsTr("Appearance"))
        if (id) Qt.callLater(() => appTheme.result(id, qsTr("Saved")))
    }
    function closeSettings() {
        settingsOpen = false
        const fromRail = settingsFromRail
        settingsFromRail = false
        Qt.callLater(() => {
            if (settingsOpen) return
            if (fromRail && windowRail.visible) windowRail.focusSettings(workspaceFocusReason)
            else (displayingCalendar ? calendar.item : shell.item)?.restoreAfterSettings(workspaceFocusReason)
        })
    }
    // Mail or Calendar from anywhere, as the rail opens them.
    function showWorkspace(wantCalendar) {
        if (settingsOpen) closeSettings()
        requestWorkspace(wantCalendar, Qt.TabFocusReason)
    }

    // The one command palette (Ctrl K): the focus and the selection of the page on show first,
    // then the page, then the whole app.
    CommandCenter {
        id: commandCenter
        keysEnabled: window.mailReady && !window.adding && !window.calendarPending
            && (window.settingsOpen ? !(settingsView.item?.pages.busy ?? true)
                : ((window.displayingCalendar ? calendar.item?.paletteKeys : shell.item?.paletteKeys) ?? false))
        sources: !window.mailReady ? [] : globalCommands.sources
            .concat(!window.settingsOpen && !window.displayingCalendar ? shell.item?.commandSources ?? [] : [])
            .concat(!window.settingsOpen && window.displayingCalendar ? calendar.item?.commandSources ?? [] : [])
    }
    GlobalCommands {
        id: globalCommands
        host: window
        appearance: appearanceSettings
        updates: updateFlow
        mailShell: shell.item
        calendarPage: calendar.item
        settings: settingsView.item
    }
    Binding { target: shell.item; property: "commandCenter"; value: commandCenter; when: !!shell.item }

    // The last account removed: first-run setup starts again from Welcome.
    Connections {
        target: window.mailOpen ? AccountSetup : null
        function onNeededChanged() {
            if (AccountSetup.needed) { window.settingsOpen = false; window.calendarOpen = false; window.calendarVisited = false }
            // The first account is saved: first-run setup stays as an added account until it
            // hands off (its first sync and done), then fades into the inbox. A browser sign-in
            // can save the account before it ends.
            else if (setup.item?.keepOpen) window.adding = true
        }
    }

    // The default Appearance is Mode System with the Desktop theme: light or dark as the desktop
    // prefers, colors from the desktop, and its reduced-motion setting. It follows desktop changes
    // live, with the cross-fade; the first read, before the window shows, applies at once. Motion
    // follows the desktop while the Motion setting is System.
    Connections {
        target: DesktopTheme
        function onPalettesJsonChanged() {
            window.followDesktop()
        }
    }

    function followDesktop() {
        applyTheme()
        console.info("hyperbox: System theme from " + (DesktopTheme.sources.replace(/\n/g, ", ") || "no desktop settings"))
        // After the theme, which applies later in this turn: the first frame has it.
        Qt.callLater(openAtStart)
    }

    // Later in this turn: a change handler of a setting runs before ThemeState's bindings read the
    // new value, and at motion scale 0 the stage applies at once (reduced motion kept the old theme).
    function applyTheme() {
        Qt.callLater(applyThemeNow)
    }
    function applyThemeNow() {
        if (appTheme.draft) return
        if (appTheme.onShow()) appTheme.applyNow()
        else stage.change(() => appTheme.applyNow())
    }
    // Stock and own themes are in the list, read on a worker: apply again once it is there.
    Connections {
        target: Themes
        function onListJsonChanged() {
            if (appearanceSettings.theme.includes(":") || appearanceSettings.themeLight.includes(":"))
                window.applyTheme()
        }
    }

    Component.onCompleted: {
        if (Platform.nativeMenuBar) menuBar = macMenuBar.createObject(window)
        showWhereChosen()
        if (updateFlow.startToast === "") updateFlow.firstRun()
        appTheme.migrate()
        // The colors of the last run, before the window shows.
        applyTheme()
        if (mailOpen) startMail()
    }
    onMailOpenChanged: if (mailOpen) startMail()
    // The parts that use the mail service, once the store is open.
    function startMail() {
        if (!desktop) desktop = DesktopNotifications
        desktopStarted = true
        Booking.setNotify(bookingPrefs.notify)
        desktop.setForeground(lookingAtMail)
        desktop.setCalendarShown(lookingAtCalendar)
        configureNotifications()
        // Read, not set: on macOS the person may have removed Hyperbox from Login Items since.
        if (desktop.liveProfile) desktop.readBackground(notificationPrefs.login)
        notifyUpdate()
        showTrayIcon()
        Tray.setBadge(dockCount)
        // The platform's word for a new message (macOS menus name it as File › New Message does).
        Tray.start(trayName, qsTr("Open %1").arg(trayName), qsTr(Platform.composeWord), qsTr("Quit %1").arg(trayName))
        showWhereChosen()
    }

    Timer {
        id: showAnyway
        running: true
        interval: 500
        onTriggered: window.openAtStart()
    }
}
