import QtQuick
import QtCore
import Hyperbox

// Every setting's value for the usage data (docs/adr/0026): read from the settings file and the
// app's state once at start and then each minute, and given to Analytics, which sends a change
// as `app.settings.changed` and all of them once a day as `app.settings.snapshot`. Only
// choices, switches and counts go: a domain, a model id Settings does not list or a signature's
// text never does
// (`hyperbox_analytics::Setting` drops what its rules do not list).
//
// It reads the file, not the Settings objects of the pages: an agent or another window can change
// a value, and each page keeps its own copy. QtCore Settings writes a change about 500 ms later,
// so a change reaches the next reading.
//
// Usage: UsageSettings { running: window.mailOpen && Analytics.enabled } (a QtObject: no item in
// the window's tree)
QtObject {
    id: root
    property bool running: false
    // The parts that ask the mail service, the system and booking: off in a test without them.
    property bool live: running

    readonly property Settings appearance: Settings { location: AppInfo.settingsFile; category: "appearance" }
    readonly property Settings compose: Settings { location: AppInfo.settingsFile; category: "compose" }
    readonly property Settings privacy: Settings { location: AppInfo.settingsFile; category: "privacy" }
    readonly property Settings notifications: Settings { location: AppInfo.settingsFile; category: "notifications" }
    readonly property Settings updates: Settings { location: AppInfo.settingsFile; category: "updates" }
    readonly property Settings booking: Settings { location: AppInfo.settingsFile; category: "booking" }
    readonly property Settings ai: Settings { location: AppInfo.settingsFile; category: "ai" }
    readonly property Settings advanced: Settings { location: AppInfo.settingsFile; category: "advanced" }
    readonly property Settings viewOptions: Settings { location: AppInfo.settingsFile; category: "viewOptions" }

    // The defaults are the pages' own (Main.qml, SettingsPages.qml, ComposeFlow.qml): a value
    // that was never changed is not in the file.
    function flag(store, key, fallback) {
        const v = store.value(key, fallback)
        return v === true || v === "true"
    }
    function number(store, key, fallback) {
        const n = Number(store.value(key, fallback))
        return Number.isFinite(n) && n >= 0 ? Math.round(n) : fallback
    }
    function text(store, key, fallback) { return String(store.value(key, fallback)) }
    function jsonOf(store, key, fallback) {
        const v = store.value(key, undefined)
        if (v === undefined || v === null || v === "") return fallback
        if (typeof v !== "string") return v
        try { return JSON.parse(v) } catch (e) { return fallback }
    }
    function size(value) { return Array.isArray(value) ? value.length : Object.keys(value ?? {}).length }

    function read() {
        const s = {}
        // General
        if (live && SystemSetup.read) s.default_mail = ({ ok: "yes", needsYou: "no", unsupported: "unsupported" })[SystemSetup.defaultMail]
        s.start_at_login = flag(notifications, "login", false)
        if (Platform.dockOptional) {
            // Before version 2 of the notification settings, the menu bar switch said it.
            const shownIn = text(notifications, "showIn", flag(notifications, "menuBar", true) ? "dockAndMenuBar" : "dock")
            s.menu_bar = shownIn !== "dock"
            s.show_in = ({ dockAndMenuBar: "dock_and_menu_bar", dock: "dock", menuBar: "menu_bar" })[shownIn]
        }
        s.check_updates = flag(updates, "checkAutomatically", true)
        s.install_updates = flag(updates, "installAutomatically", true)
        // Appearance
        s.mode = text(appearance, "mode", "system")
        s.theme = text(appearance, "theme", "desktop").split(":")[0]
        s.theme_light = text(appearance, "themeLight", "") !== ""
        s.layout = text(appearance, "layout", "classic")
        s.reading_pane = text(appearance, "readingPane", "right")
        s.motion = text(appearance, "motion", "system")
        s.density = text(appearance, "density", "compact")
        s.previews = flag(appearance, "previews", true)
        s.dim_read_threads = flag(appearance, "dimReadThreads", true)
        s.relative_timestamps = flag(appearance, "relativeTimestamps", true)
        s.match_html_mail = flag(appearance, "matchHtmlMail", true)
        s.list_views = size(jsonOf(viewOptions, "views", {}))
        // Compose
        s.plain_text = flag(compose, "plainText", false)
        s.undo_send = number(compose, "undoSend", 5)
        s.default_reply = text(compose, "defaultReply", "reply") === "replyAll" ? "reply_all" : "reply"
        s.mark_external = flag(compose, "markExternal", false)
        s.my_domains = text(compose, "internalDomains", "").trim() !== ""
        s.format_bar = flag(compose, "sheetFormatBar", true)
        s.reply_format_bar = flag(compose, "replyFormatBar", false)
        const spelling = text(compose, "spelling", "")
        s.spelling = spelling === "" ? "system" : spelling === "off" ? "off" : "chosen"
        s.snippets = size(jsonOf(compose, "snippets", []))
        // Accounts: the sync window applies to all of them; a signature is one per address.
        if (live) {
            const accounts = JSON.parse(MailService.accountsJson)
            if (accounts.length) s.sync_window = String(accounts[0].syncWindow)
            s.signatures = accounts.reduce((n, a) => n + (a.addresses ?? []).filter(x => x.signature).length, 0)
        }
        // Notifications
        if (live && SystemSetup.read) {
            // "unknown" and "unsupported" go too (Linux often gives no answer): a missing key
            // would read as "not reported".
            const system = ({ ok: "on", needsYou: "off", unasked: "unasked", unknown: "unknown", unsupported: "unsupported" })[SystemSetup.notifications]
            if (system) s.system_notifications = system
            if (SystemSetup.badge === "ok" || SystemSetup.badge === "needsYou") s.dock_badge = SystemSetup.badge === "ok"
            if (SystemSetup.badge !== "unsupported") s.dock_badge_count = text(notifications, "dockCount", "new")
        }
        s.notify_about = text(notifications, "scope", "people")
        s.notify_by_account = size(jsonOf(notifications, "accountScopes", {}))
        // Booking: what the booking service keeps is known once it has loaded.
        if (live && BookingKit.loaded) {
            s.booking = BookingKit.turnedOn
            s.booking_email_notify = BookingKit.host?.notifyEmail ?? true
        }
        s.booking_desktop_notify = flag(booking, "notify", true)
        // Privacy
        s.remote_images = !flag(privacy, "blockRemoteImages", true)
        s.remote_image_senders = size(jsonOf(privacy, "imagesFrom", []))
        s.gravatar = flag(privacy, "gravatar", false)
        s.company_logos = flag(privacy, "companyLogos", false)
        s.sender_faces = text(privacy, "senderFaces", "initials").replace("-neutral", "").replace("-", "_")
        // AI
        s.ai = flag(ai, "enabled", false)
        s.ai_backend = text(ai, "backend", "") || "auto"
        // A model Settings does not list goes as "other" (`Setting::AiModel`), never its id.
        s.ai_model = text(ai, "model", "") || "default"
        if (live) s.agents = size(JSON.parse(Agents.agentsJson || "[]"))
        // Advanced
        s.prepared_pages = number(advanced, "preparedPages", 2)
        s.search_on_server = flag(advanced, "searchOnServer", true)
        return s
    }
    function send() { Analytics.settings(JSON.stringify(read())) }

    // The first reading waits for the start's own reads (the system's state, booking); each later
    // one goes with the minute's batch.
    readonly property Timer first: Timer { interval: 5000; running: root.running; onTriggered: root.send() }
    readonly property Timer each: Timer { interval: 60000; running: root.running; repeat: true; onTriggered: root.send() }
}
