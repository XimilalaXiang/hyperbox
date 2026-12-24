import QtCore
import QtQuick
import QtTest
import Hyperbox
import Hyperbox.Ui
import "../../../ui/tests/support"
import "../../../ui/tests/support/reveal.js" as Scroll

// Run by crates/app/tests/qml.rs. The real window in the demo, with real clicks on every control of
// every Settings page: the rail's Settings button opens General; Start at login, the theme, the
// layout, the density, the list and message switches, Undo send, the privacy switches, the notification
// choices (all accounts, one account, booking), Copy version and the About links each do what they
// say at once; an account row opens its page, its New mail row opens Notifications, and Remove
// account opens the dialog, where Cancel keeps the account. Esc goes back to the mail and the focus
// to the rail's Settings button; the mail's one-key shortcuts stay off while Settings shows. Main
// keeps the Settings view between opens (hidden, so the next open costs no page creation): the
// second open shows the same view, and Back to mail hides it with the focus back in the mail.
Item {
    id: test
    readonly property bool busy: driver.busy

    function check(ok, what) {
        if (!ok) console.error("FAIL: " + what)
    }
    // The first visible control under `item` for which `match` is true.
    function findBy(item, match) {
        for (const c of item.children) {
            if (c.visible && match(c)) return c
            const found = findBy(c, match)
            if (found) return found
        }
        return null
    }
    // The first visible button under `item` whose text (or accessible name) is `text`.
    function find(item, text) {
        return findBy(item, c => c.clicked !== undefined && c.title === undefined && (c.text === text || c.Accessible.name === text))
    }
    function named(name) {
        return findBy(test.pages, c => c.objectName === name)
    }
    function click(item) {
        check(item !== null && item !== undefined, "a control to click")
        if (item) Scroll.reveal(item)
        if (item) events.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1)
    }
    function nav(name) {
        click(find(test.settings.nav, name))
    }
    TestEvent { id: events }

    Main { id: main }
    // The file the composer reads Undo send from at each send.
    Settings { id: composeFile; location: AppInfo.settingsFile; category: "compose" }
    Settings { id: lookFile; location: AppInfo.settingsFile; category: "appearance" }
    // Found once when its page shows, never a binding: a binding that walks the item tree runs the
    // walk again on every change of any `visible` or `children` it read, so each page change took
    // seconds (the test took 151 s and the runner killed it at 90 s).
    property var undoSend: null

    readonly property var shell: main.contentItem.children[0].children.find(c => c.item && c.item.compose)?.item ?? null
    readonly property var settings: main.contentItem.children[0].children.find(c => c.item && c.item.removeDialog)?.item ?? null
    readonly property var pages: settings?.pages ?? null
    property int accounts: 0
    property var opened: []
    // The Settings view of the first open: the next open must show the same one.
    property var kept: null

    // True when `item` is `root` or inside it.
    function within(item, root) {
        for (let i = item; i; i = i.parent) if (i === root) return true
        return false
    }

    StepDriver {
        id: driver
        windows: [main]
        timeout: 3000
        steps: [
            { what: "the inbox loads", until: () => test.shell !== null && main.visible && JSON.parse(MailService.accountsJson).length > 1,
              then: () => {
                  test.accounts = JSON.parse(MailService.accountsJson).length
                  test.click(test.find(main.contentItem, "Settings"))
              } },
            // Settings fades in over the mail (render thread); the mail hides when the fade ends.
            { what: "the rail's Settings button opens General", until: () => test.settings !== null && test.settings.visible && test.settings.parent.opacity === 1,
              then: () => {
                  check(!test.shell.visible, "the mail is hidden")
                  check(test.settings.section === "General", "General opens first, got " + test.settings.section)
                  check(!test.pages.loginSwitch.checked, "Start at login is off by default")
                  test.click(test.pages.loginSwitch)
              } },
            { what: "Start at login turns on", until: () => test.settings.notifications.login === true,
              then: () => test.click(test.pages.loginSwitch) },
            { what: "Start at login turns off", until: () => test.settings.notifications.login === false,
              then: () => test.nav("Appearance") },
            { what: "Appearance shows", until: () => test.settings.section === "Appearance" && test.pages.themeControl.visible && !test.pages.stack.busy,
              then: () => {
                  check(test.pages.themeControl.value === "system", "System is the default mode")
                  test.click(test.find(test.pages.themeControl, "Light"))
              } },
            // The default theme is Desktop: its light version (made by the engine) shows.
            { what: "Light applies at once", until: () => Theme.current === "system-light",
              then: () => {
                  check(test.settings.appearance.mode === "light", "the choice is kept")
                  // A mail shortcut does nothing in Settings.
                  const row = test.shell.listPane.currentIndex
                  main.requestActivate()
                  events.keyClick(Qt.Key_J, Qt.NoModifier, -1)
                  check(test.shell.listPane.currentIndex === row, "J does not move the hidden list")
                  check(test.pages.styleControl.value === "classic", "Classic is the default style")
                  check(!Theme.islands, "classic draws no islands")
                  test.click(test.find(test.pages.styleControl, "Islands"))
              } },
            { what: "Islands applies at once", until: () => Theme.islands,
              then: () => {
                  check(test.settings.appearance.layout === "islands", "the style is kept")
                  check(Theme.navGround === Theme.chrome, "the navigation sits on the chrome")
                  check(Qt.colorEqual(Theme.chrome, Theme._palette.chrome), "islands read the island chrome")
                  test.click(test.find(test.pages.styleControl, "Inverted"))
              } },
            { what: "Inverted applies at once", until: () => Theme.inverted,
              then: () => {
                  check(test.settings.appearance.layout === "inverted", "the style is kept")
                  check(Theme.islands, "inverted islands are islands")
                  test.click(test.find(test.pages.themeControl, "Dark"))
              } },
            // The two island layouts differ in dark themes only: islands sit above a darker
            // chrome, inverted islands below a lighter one.
            { what: "Dark inverted islands", until: () => Theme.current === "system-dark",
              then: () => {
                  check(Theme.chrome.hslLightness > Theme.island.hslLightness, "inverted: the chrome is lighter than the island")
                  test.click(test.find(test.pages.styleControl, "Islands"))
              } },
            { what: "Dark islands", until: () => !Theme.inverted && Theme.islands,
              then: () => {
                  check(Theme.chrome.hslLightness < Theme.island.hslLightness, "islands: the chrome is darker than the island")
                  check(test.pages.layoutControl.value === "right" && test.shell.beside, "Right is the default layout")
                  test.click(test.find(test.pages.layoutControl, "Bottom"))
              } },
            { what: "Bottom applies at once", until: () => test.shell.below,
              then: () => {
                  check(test.settings.appearance.readingPane === "bottom", "the layout is kept")
                  test.click(test.find(test.pages.layoutControl, "Right"))
              } },
            { what: "Right again", until: () => test.shell.beside,
              then: () => {
                  test.click(test.find(test.pages.themeControl, "Light"))
              } },
            { what: "Light again", until: () => Theme.current === "system-light",
              then: () => {
                  const counts = test.named("sidebarCounts")
                  check(counts.value === "new" && !test.shell.countUnread, "New mail is the default count")
                  test.click(counts.trigger)
              } },
            { what: "the Sidebar counts list opens", until: () => test.named("sidebarCounts").list?.opened,
              then: () => test.click(test.find(test.named("sidebarCounts").list.contentItem, "All unread mail")) },
            { what: "All unread mail reaches the sidebar and the file at once",
              until: () => test.shell.countUnread && lookFile.value("sidebarCounts", "") === "unread" && !test.named("sidebarCounts").list.visible,
              then: () => {
                  check(test.shell.sidebarTotal === test.shell.unreadTotal, "the sidebar counts unread threads")
                  // A value from another version.
                  test.settings.appearance.sidebarCounts = "other"
                  check(test.named("sidebarCounts").value === "new" && !test.shell.countUnread, "an unknown value is New mail")
                  test.settings.appearance.sidebarCounts = "new"
                  check(test.pages.densityControl.value === "compact", "Compact is the default density")
                  test.click(test.find(test.pages.densityControl, "Comfortable"))
              } },
            { what: "Comfortable applies at once", until: () => test.shell.density === "comfortable",
              then: () => {
                  check(test.settings.appearance.density === "comfortable", "the density is kept")
                  const top = test.shell.listPane.listView.itemAtIndex(0)
                  check(top && top.height === Theme.rowComfortable, "the rows are comfortable, got " + (top && top.height))
                  const dimSwitch = test.named("dimReadThreadsSwitch")
                  check(dimSwitch && dimSwitch.checked && top.dimReadThreads, "read dimming starts on")
                  test.click(dimSwitch)
              } },
            { what: "read dimming turns off in the list", until: () => !test.shell.listPane.listView.itemAtIndex(0).dimReadThreads,
              then: () => {
                  check(!test.settings.appearance.dimReadThreads, "the appearance preference is off")
                  test.click(test.named("dimReadThreadsSwitch"))
              } },
            { what: "read dimming turns back on", until: () => test.shell.listPane.listView.itemAtIndex(0).dimReadThreads,
              then: () => {
                  const stamp = test.named("relativeTimestampsSwitch")
                  check(stamp && stamp.checked && Format.relativeTimestamps, "relative timestamps default on")
                  test.click(stamp)
              } },
            { what: "absolute timestamps apply", until: () => !Format.relativeTimestamps,
              then: () => {
                  const row = test.shell.listPane.listView.itemAtIndex(0)
                  check(row.time === Format.mailTime(row.model.date), "list switched to absolute time")
                  test.click(test.named("relativeTimestampsSwitch"))
              } },
            { what: "relative timestamps apply", until: () => Format.relativeTimestamps,
              then: () => {
                  const row = test.shell.listPane.listView.itemAtIndex(0)
                  check(row.time === Format.displayTime(row.model.date) && row.time !== Format.mailTime(row.model.date), "list switched back to relative time")
                  const smooth = test.named("smoothScrollingSwitch")
                  check(smooth && smooth.checked && Theme.smoothScrolling, "smooth scrolling starts on")
                  test.click(smooth)
              } },
            { what: "Smooth scrolling turns off", until: () => !Theme.smoothScrolling,
              then: () => {
                  check(!test.settings.appearance.smoothScrolling, "the appearance preference is off")
                  test.click(test.named("smoothScrollingSwitch"))
              } },
            { what: "Smooth scrolling turns on", until: () => Theme.smoothScrolling,
              then: () => test.click(test.named("matchHtmlMailSwitch")) },
            { what: "Match HTML mail turns off", until: () => test.settings.appearance.matchHtmlMail === false,
              then: () => test.click(test.named("matchHtmlMailSwitch")) },
            { what: "Match HTML mail turns on", until: () => test.settings.appearance.matchHtmlMail === true,
              then: () => {
                  test.undoSend = test.named("undoSendSelect")
                  check(test.undoSend.value === String(Theme.timing.durationUndoSend / 1000),
                        "Undo send lasts duration-undo-send by default, got " + test.undoSend.value)
                  test.click(test.undoSend.trigger)
              } },
            { what: "the Undo send list opens", until: () => test.undoSend.list?.opened,
              then: () => {
                  const names = []
                  for (let i = 0; i < test.undoSend.options.length; i++) names.push(test.undoSend.options[i].label)
                  check(names.join() === "Off,5 seconds,10 seconds,20 seconds,30 seconds", "the choices, got " + names)
                  test.click(test.find(test.undoSend.list.contentItem, "Off"))
              } },
            { what: "Off is written at once", until: () => Number(composeFile.value("undoSend", -1)) === 0 && !test.undoSend.list.visible,
              then: () => test.click(test.undoSend.trigger) },
            { what: "the list opens again", until: () => test.undoSend.list.opened,
              then: () => test.click(test.find(test.undoSend.list.contentItem, "10 seconds")) },
            { what: "10 seconds is written back", until: () => Number(composeFile.value("undoSend", -1)) === 10 && !test.undoSend.list.visible,
              then: () => {
                  const control = test.named("defaultReplyControl")
                  check(control.value === "reply" && !test.shell.compose.defaultReplyAll, "Reply is the default reply")
                  test.click(test.find(control, "Reply all"))
              } },
            { what: "Default reply Reply all reaches the mail at once",
              until: () => test.settings.compose.defaultReply === "replyAll" && test.shell.compose.defaultReplyAll,
              then: () => test.click(test.find(test.named("defaultReplyControl"), "Reply")) },
            { what: "Default reply is Reply again", until: () => !test.shell.compose.defaultReplyAll,
              then: () => test.nav("Privacy") },
            { what: "Privacy shows", until: () => test.settings.section === "Privacy" && test.pages.remoteImages.visible && !test.pages.stack.busy,
              then: () => {
                  check(!test.pages.remoteImages.checked && test.settings.privacy.blockRemoteImages && test.shell.blockRemoteImages, "remote images are blocked by default")
                  check(!!test.findBy(test.pages.privacyPage ?? test.pages, c => c.text === "Hyperbox blocks them. A message offers “Show images”."), "the row says what happens")
                  test.click(test.pages.remoteImages)
              } },
            { what: "Load remote images turns on", until: () => !test.settings.privacy.blockRemoteImages && !test.shell.blockRemoteImages,
              then: () => test.click(test.pages.remoteImages) },
            { what: "remote images are blocked again", until: () => test.settings.privacy.blockRemoteImages,
              then: () => test.nav("General") },
            { what: "General shows the sender photos", until: () => test.settings.section === "General" && !!test.named("gravatarSwitch") && !test.pages.stack.busy,
              then: () => {
                  Scroll.reveal(test.named("senderFacesChoice"))
                  test.click(test.named("gravatarSwitch"))
              } },
            { what: "Gravatar photos turn on", until: () => test.settings.privacy.gravatar,
              then: () => test.click(test.named("gravatarSwitch")) },
            { what: "Gravatar photos turn off", until: () => !test.settings.privacy.gravatar,
              then: () => {
                  const faces = test.named("senderFacesChoice")
                  check(faces.value === "initials" && test.shell.senderFaces === "initials", "a sender with no photo shows initials by default")
                  test.click(faces.cards.itemAt(4))
              } },
            { what: "a face style reaches the mail", until: () => test.settings.privacy.senderFaces === "thumbs" && test.shell.senderFaces === "thumbs",
              then: () => {
                  check(test.named("senderFacesChoice").activeFocus, "the choice has the focus")
                  events.keyClick(Qt.Key_Right, Qt.NoModifier, -1)
              } },
            { what: "Right takes the next style", until: () => test.settings.privacy.senderFaces === "pixel-art-neutral",
              then: () => events.keyClick(Qt.Key_Home, Qt.NoModifier, -1) },
            { what: "Home takes the initials", until: () => test.settings.privacy.senderFaces === "initials" && test.shell.senderFaces === "initials",
              then: () => test.nav("Notifications") },
            { what: "Notifications shows", until: () => test.settings.section === "Notifications" && !!test.named("notifyScope") && !test.pages.stack.busy,
              then: () => test.click(test.named("notifyScope").trigger) },
            { what: "the choice list opens", until: () => test.named("notifyScope").list?.opened,
              then: () => test.click(test.find(test.named("notifyScope").list.contentItem, "All new mail")) },
            { what: "All new mail applies to every account", until: () => test.settings.notifications.scope === "all" && !test.named("notifyScope").list.visible,
              then: () => test.click(test.named("accountScope").trigger) },
            { what: "one account's list opens", until: () => test.named("accountScope").list?.opened,
              then: () => {
                  check(test.named("accountScope").value === "same", "an account starts on Default")
                  test.click(test.find(test.named("accountScope").list.contentItem, "Nothing"))
              } },
            { what: "Nothing applies to that account", until: () => test.settings.notifications.scopeFor(JSON.parse(MailService.accountsJson)[0]) === "nothing" && !test.named("accountScope").list.visible,
              then: () => {
                  // Back to the defaults, for the next test in the same settings folder.
                  test.settings.notifications.setScope(JSON.parse(MailService.accountsJson)[0], "same")
                  test.settings.notifications.scope = "people"
                  check(test.named("bookingNotifyHere").checked, "booking notifications start on")
                  test.click(test.named("bookingNotifyHere"))
              } },
            { what: "booking notifications turn off here", until: () => !test.named("bookingNotifyHere").checked,
              then: () => test.click(test.named("bookingNotifyHere")) },
            { what: "booking notifications turn on again", until: () => test.named("bookingNotifyHere").checked,
              then: () => {
                  check(test.named("bookingNotifyEmail").checked, "email notifications start on")
                  test.click(test.named("bookingNotifyEmail"))
              } },
            { what: "email notifications turn off", until: () => BookingKit.host?.notifyEmail === false,
              then: () => test.click(test.named("bookingNotifyEmail")) },
            { what: "email notifications turn on again", until: () => BookingKit.host?.notifyEmail === true,
              then: () => test.nav("About") },
            { what: "About shows", until: () => test.settings.section === "About" && !!test.named("copyVersion") && !test.pages.stack.busy,
              then: () => {
                  test.pages.openUrl = url => test.opened = test.opened.concat([url])
                  test.click(test.named("copyVersion"))
              } },
            { what: "Copy version says Copied", until: () => test.named("copyVersion").text === "Copied",
              then: () => {
                  test.click(test.find(test.pages.aboutPage, "All release notes"))
                  test.click(test.find(test.pages.aboutPage, "github.com/daedlock/hyperbox"))
                  test.click(test.find(test.pages.aboutPage, "New issue"))
                  test.click(test.named("starOnGitHub"))
                  test.click(test.named("joinDiscord"))
              } },
            { what: "the links open their pages", until: () => test.opened.length === 5,
              then: () => {
                  check(test.opened[0].endsWith("/releases") && test.opened[2].includes("/issues/new?template=bug_report.yml&version="), "the release notes and a filled bug report form: " + test.opened)
                  check(test.opened[3] === "https://github.com/daedlock/hyperbox", "Star opens the repository: " + test.opened[3])
                  check(test.opened[4] === "https://discord.gg/SWndJDP7tn", "the Discord invite: " + test.opened[4])
                  test.nav("Accounts")
              } },
            { what: "Accounts lists the accounts", until: () => test.settings.section === "Accounts" && test.pages.accountList.visible && !test.pages.stack.busy,
              then: () => {
                  const rows = test.pages.accountList.children[0].children.filter(c => c.objectName === "accountRow")
                  check(rows.length === test.accounts, "one row per account, got " + rows.length)
                  test.click(rows[1])
              } },
            { what: "a row opens its account's page", until: () => test.pages.accountPage.visible && !test.pages.stack.busy,
              then: () => {
                  check(test.pages.accountPage.account.id === JSON.parse(MailService.accountsJson)[1].id, "the page of the row's account")
                  test.click(test.named("accountNotifications"))
              } },
            { what: "New mail opens Notifications", until: () => test.settings.section === "Notifications" && !test.pages.accountPage.visible && !test.pages.stack.busy,
              then: () => test.nav("Accounts") },
            { what: "Accounts again", until: () => test.pages.accountList.visible && !test.pages.stack.busy,
              then: () => test.click(test.pages.accountList.children[0].children.filter(c => c.objectName === "accountRow")[0]) },
            { what: "the first account's page", until: () => test.pages.accountPage.visible && !test.pages.stack.busy,
              then: () => test.click(test.pages.accountPage.removeButton) },
            { what: "Remove account opens the dialog", until: () => test.settings.removeDialog.opened,
              then: () => {
                  const name = JSON.parse(MailService.accountsJson)[0].name
                  check(test.settings.removeDialog.title === "Remove " + name + "?", "the dialog names the account, got " + test.settings.removeDialog.title)
                  test.click(test.find(test.settings.removeDialog.contentItem, "Cancel"))
              } },
            { what: "Cancel closes the dialog", until: () => test.settings && !test.settings.removeDialog.visible,
              then: () => {
                  check(JSON.parse(MailService.accountsJson).length === test.accounts, "the account stays")
                  // Back to the default, for the next test in the same settings folder.
                  test.settings.appearance.mode = "system"
                  test.settings.appearance.density = "compact"
                  test.settings.appearance.layout = "classic"
                  test.settings.appearance.readingPane = "right"
                  main.requestActivate()
                  test.kept = test.settings
                  events.keyClick(Qt.Key_Escape, Qt.NoModifier, -1)
              } },
            // The fade out ends: the view is hidden and kept, the mail shows, and the focus is back
            // on the rail's Settings button that opened it.
            { what: "Esc goes back to the mail", until: () => test.shell.visible && !test.settings.visible,
              then: () => {
                  check(!main.settingsOpen && !test.settings.enabled, "Settings is closed and off")
                  check(main.activeFocusItem?.objectName === "workspaceSettings", "the focus returns to the rail's Settings button, got " + main.activeFocusItem)
                  test.shell.openAccountSettings(test.shell.accounts[0].id)
              } },
            { what: "the sign-in shortcut opens the selected account",
              until: () => test.settings && test.settings.pages.accountPage.visible,
              then: () => {
                  check(test.settings === test.kept, "the second open shows the kept Settings view, not a new one")
                  const page = test.settings.pages.accountPage
                  check(page.account.id === test.shell.accounts[0].id, "the account that needs sign-in")
                  check(page.signInButton.visible, "Google sign-in is available")
                  const previousToast = test.settings.pages.toast.message
                  MailService.googleSignIn(-1, "failed", "New account sign-in failed", "", "")
                  check(test.settings.pages.toast.message === previousToast, "add-account handles its own sign-in")
                  test.click(test.find(test.settings.nav, "Back to mail"))
              } },
            { what: "Back to mail closes Settings", until: () => test.shell.visible && !test.settings.visible,
              then: () => check(test.within(main.activeFocusItem, test.shell), "the focus is back in the mail, got " + main.activeFocusItem) },
        ]
    }
}
