//! The events Hyperbox may send, as types (docs/adr/0026). There is no event or property that is
//! a free string: each value is one of these enums, a number or a checked text, so the app cannot
//! send what the ADR and `services/telemetry/src/schema.json` do not list. A test compares every
//! event with that file.

use serde_json::{Map, Value, json};

use crate::settings::{Setting, Settings};
use crate::stack::StackReport;

/// A closed set of names: `as_str` gives the name that goes out, `parse` reads one (from QML).
macro_rules! names {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { $($(#[$vmeta])* $variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            pub fn parse(text: &str) -> Option<$name> {
                match text { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

names!(
    /// What a person used, by the id the app gives. Each use goes out as its own event
    /// ([`Feature::event`]).
    Feature {
        ThreadOpen = "thread_open", Reply = "reply", ReplyAll = "reply_all", Forward = "forward",
        Compose = "compose", Send = "send", UndoSend = "undo_send", ScheduleSend = "schedule_send",
        Archive = "archive", Delete = "delete", Move = "move", MarkRead = "mark_read", Star = "star",
        Spam = "spam", Search = "search", SearchFilter = "search_filter",
        SearchResultOpen = "search_result_open", Palette = "palette", ShortcutsSheet = "shortcuts_sheet",
        AttachmentAdd = "attachment_add", Snippet = "snippet", SignatureCreate = "signature_create",
        SignatureEdit = "signature_edit", CalendarOpen = "calendar_open",
        CalendarView = "calendar_view", EventCreate = "event_create", EventEdit = "event_edit",
        EventMove = "event_move", EventDelete = "event_delete", EventRemove = "event_remove",
        InviteReply = "invite_reply", MeetLink = "meet_link", BookingSetup = "booking_setup",
        BookingShare = "booking_share", AiAsk = "ai_ask", SettingsPage = "settings_page",
    }
);

impl Feature {
    /// The event it goes out as: `app.<area>.<thing>.<what happened>`.
    pub fn event(self) -> &'static str {
        match self {
            Feature::ThreadOpen => "app.mail.thread.opened",
            Feature::Reply => "app.mail.reply.started",
            Feature::ReplyAll => "app.mail.reply_all.started",
            Feature::Forward => "app.mail.forward.started",
            Feature::Compose => "app.mail.compose.started",
            Feature::Send => "app.mail.message.sent",
            Feature::UndoSend => "app.mail.send.undone",
            Feature::ScheduleSend => "app.mail.message.scheduled",
            Feature::Archive => "app.mail.thread.archived",
            Feature::Delete => "app.mail.thread.deleted",
            Feature::Move => "app.mail.thread.moved",
            Feature::MarkRead => "app.mail.thread.marked_read",
            Feature::Star => "app.mail.thread.starred",
            Feature::Spam => "app.mail.thread.marked_spam",
            Feature::Search => "app.search.started",
            Feature::SearchFilter => "app.search.filter.added",
            Feature::SearchResultOpen => "app.search.result.opened",
            Feature::Palette => "app.palette.opened",
            Feature::ShortcutsSheet => "app.shortcuts.opened",
            Feature::AttachmentAdd => "app.compose.attachment.added",
            Feature::Snippet => "app.compose.snippet.inserted",
            Feature::SignatureCreate => "app.signature.created",
            Feature::SignatureEdit => "app.signature.edited",
            Feature::CalendarOpen => "app.calendar.opened",
            Feature::CalendarView => "app.calendar.view.changed",
            Feature::EventCreate => "app.calendar.event.created",
            Feature::EventEdit => "app.calendar.event.edited",
            Feature::EventMove => "app.calendar.event.moved",
            Feature::EventDelete => "app.calendar.event.deleted",
            Feature::EventRemove => "app.calendar.event.removed",
            Feature::InviteReply => "app.calendar.invite.answered",
            Feature::MeetLink => "app.calendar.meet_link.added",
            Feature::BookingSetup => "app.booking.setup.completed",
            Feature::BookingShare => "app.booking.link.shared",
            Feature::AiAsk => "app.ai.asked",
            Feature::SettingsPage => "app.settings.page.opened",
        }
    }
}

names!(
    /// The path a person took to a feature: which control, menu or key.
    Via {
        Shortcut = "shortcut", Palette = "palette", ContextMenu = "context_menu",
        Toolbar = "toolbar", SelectionBar = "selection_bar", RowSwipe = "row_swipe",
        MessageCard = "message_card", ReplyBox = "reply_box", ComposeSheet = "compose_sheet",
        ComposeWindow = "compose_window", Sidebar = "sidebar", EmptyState = "empty_state",
        Search = "search", Settings = "settings", Calendar = "calendar", Invitation = "invitation",
        List = "list", Toast = "toast", AppMenu = "app_menu", Tray = "tray", Link = "link",
        Drag = "drag", Gesture = "gesture", Paste = "paste", Button = "button",
        Import = "import", Agent = "agent",
    }
);

names!(
    /// A calendar view, for `calendar_view`.
    View { Day = "day", Week = "week", Month = "month" }
);

names!(
    /// The AI backend that ran an `ai_ask`.
    Backend { Claude = "claude", Codex = "codex", OpenCode = "opencode" }
);

/// What a feature names besides itself: the Settings page, the calendar view, the AI backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Detail {
    Page(Page),
    View(View),
    Backend(Backend),
}

impl Detail {
    pub fn as_str(self) -> &'static str {
        match self {
            Detail::Page(p) => p.as_str(),
            Detail::View(v) => v.as_str(),
            Detail::Backend(b) => b.as_str(),
        }
    }

    /// The detail `feature` takes, read from its text.
    pub fn parse(feature: Feature, text: &str) -> Option<Detail> {
        match feature {
            Feature::SettingsPage => Page::parse(text).map(Detail::Page),
            Feature::CalendarView => View::parse(text).map(Detail::View),
            Feature::AiAsk => Backend::parse(text).map(Detail::Backend),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Detail::Page(_) => "page",
            Detail::View(_) => "view",
            Detail::Backend(_) => "backend",
        }
    }
}

names!(
    /// A Settings page, for `settings_page`.
    Page {
        General = "general", Appearance = "appearance", Accounts = "accounts",
        Notifications = "notifications", Privacy = "privacy", Booking = "booking", Ai = "ai",
        Advanced = "advanced", About = "about", Signatures = "signatures", Compose = "compose",
    }
);

names!(
    /// The kind of an account, never its address or domain.
    Provider { Gmail = "gmail", Microsoft = "microsoft", Fastmail = "fastmail", Icloud = "icloud", Yahoo = "yahoo", Proton = "proton", Imap = "imap" }
);

names!(
    /// The contract error kind (`hyperbox_core::contract::Error`), never its text.
    ErrorKind {
        Auth = "auth", Offline = "offline", Server = "server", Rejected = "rejected",
        SendUnconfirmed = "send_unconfirmed", CursorExpired = "cursor_expired",
        NotFound = "not_found", Invalid = "invalid", Parse = "parse", Storage = "storage",
        Blocked = "blocked",
    }
);

names!(
    /// What was on show.
    Screen { Mail = "mail", Calendar = "calendar", Settings = "settings", Compose = "compose", Booking = "booking", Other = "other" }
);

impl Screen {
    /// Its name among the events before a crash.
    pub fn crumb(self) -> &'static str {
        match self {
            Screen::Mail => "app.screen.mail",
            Screen::Calendar => "app.screen.calendar",
            Screen::Settings => "app.screen.settings",
            Screen::Compose => "app.screen.compose",
            Screen::Booking => "app.screen.booking",
            Screen::Other => "app.screen.other",
        }
    }
}

names!(
    Step {
        Started = "started", ProviderChosen = "provider_chosen",
        ProviderFound = "provider_found", SignedIn = "signed_in",
        FirstSyncDone = "first_sync_done", FirstMailOpened = "first_mail_opened",
    }
);

names!(Where { Onboarding = "onboarding", Settings = "settings" });
names!(
    /// A page of account setup (AddAccount's `step`, in snake case).
    SetupPage {
        Welcome = "welcome", Address = "address", Manual = "manual", Proton = "proton",
        Limits = "limits", Calendar = "calendar", Gmail = "gmail", GmailPassword = "gmail_password",
        GmailHelp = "gmail_help", GmailCalendar = "gmail_calendar", OwnApp = "own_app",
        OwnAppTesting = "own_app_testing", Google = "google", Microsoft = "microsoft",
        MicrosoftConfirm = "microsoft_confirm", ImportChoose = "import_choose",
        ImportSignIn = "import_sign_in", ImportSummary = "import_summary",
    }
);
names!(
    /// Why a setup page showed a problem: the lookup's, the server test's, the calendar's, the
    /// save's or the browser sign-in's kind (`account_setup.rs`, `SignInError::state`), never its
    /// text. A kind this list does not know goes as `other`.
    SetupReason {
        Invalid = "invalid", Duplicate = "duplicate", NotFound = "not_found", Offline = "offline",
        Password = "password", Connect = "connect", Certificate = "certificate",
        Keyring = "keyring", Failed = "failed", NotCalendar = "not_calendar",
        OtherHost = "other_host", NoClient = "no_client", BadClient = "bad_client",
        NotClient = "not_client", Web = "web", Unreadable = "unreadable", Denied = "denied",
        Refused = "refused", RefusedAdmin = "refused_admin", Partial = "partial",
        WrongAccount = "wrong_account", TimedOut = "timed_out", GoogleBlocked = "google_blocked",
        BridgeNotRunning = "bridge_not_running", Other = "other",
    }
);
names!(
    /// The server a setup test failed on.
    SetupSide { Imap = "imap", Smtp = "smtp" }
);
names!(
    /// Only a full sync (one that brought mail in) is sent.
    SyncKind { Full = "full" }
);
names!(UpdateStep { Found = "found", Installed = "installed", Failed = "failed" });
names!(
    /// Where an update failed: the check, the download, or the install at quit (seen at the next
    /// start, which still runs the old version).
    UpdateStage { Check = "check", Download = "download", Install = "install" }
);
names!(
    /// The kind of an MCP agent (`hyperbox_mcp::Kind`).
    AgentKind { Claude = "claude", Codex = "codex", OpenCode = "opencode", Other = "other" }
);
names!(
    /// How an agent's tool call ended (`hyperbox_mcp::CallOutcome`).
    CallOutcome {
        Ok = "ok", NoTool = "no_tool", NoAccess = "no_access",
        NeedsApproval = "needs_approval", Refused = "refused",
    }
);
names!(
    /// The MCP tools (`hyperbox_mcp::tools::all`): a test in the app crate checks that each
    /// one is here.
    AgentTool {
        HyperboxStatus = "hyperbox_status", SearchThreads = "search_threads",
        ReadThread = "read_thread", ListFolders = "list_folders", FindPeople = "find_people",
        GetAttachment = "get_attachment", SaveAttachment = "save_attachment",
        OrganizeThreads = "organize_threads", Undo = "undo", ListDrafts = "list_drafts",
        CreateDraft = "create_draft", UpdateDraft = "update_draft", DeleteDraft = "delete_draft",
        SendDraft = "send_draft", CancelSend = "cancel_send", ListEvents = "list_events",
        FindFreeTime = "find_free_time", CreateEvent = "create_event",
        UpdateEvent = "update_event", DeleteEvent = "delete_event",
        RespondToInvitation = "respond_to_invitation", OpenInHyperbox = "open_in_hyperbox",
        GetSettings = "get_settings", ChangeSettings = "change_settings",
        ListThemes = "list_themes", CreateTheme = "create_theme", UpdateTheme = "update_theme",
        DeleteTheme = "delete_theme", UseTheme = "use_theme", GetSignatures = "get_signatures",
        SetSignature = "set_signature", ListSnippets = "list_snippets",
        CreateSnippet = "create_snippet", ChangeSnippet = "change_snippet",
        DeleteSnippet = "delete_snippet",
    }
);
names!(Desktop { Kde = "kde", Gnome = "gnome", Hyprland = "hyprland", Sway = "sway", Xfce = "xfce", Cinnamon = "cinnamon", Other = "other", Macos = "macos", Windows = "windows" });
names!(Session { Wayland = "wayland", X11 = "x11", Macos = "macos", Windows = "windows" });
names!(Gpu { Nvidia = "nvidia", Amd = "amd", Intel = "intel", Apple = "apple", Other = "other" });
names!(Mailbox { Under1k = "lt1k", To10k = "1k-10k", To100k = "10k-100k", Over100k = "gt100k" });
names!(Os { Linux = "linux", Macos = "macos", Windows = "windows" });
names!(Arch { X86_64 = "x86_64", Aarch64 = "aarch64", Other = "other" });
names!(Install { AppImage = "appimage", Aur = "aur", Package = "package", Dmg = "dmg", Setup = "setup", Source = "source" });

/// A QML name in snake case (`gmailPassword` → `gmail_password`).
fn snake(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    for c in text.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl SetupPage {
    /// From AddAccount's `step`.
    pub fn of_step(step: &str) -> Option<SetupPage> {
        SetupPage::parse(&snake(step))
    }
}

impl SetupReason {
    /// From a problem's `kind` or a sign-in's `state`; one this list does not know is `other`.
    pub fn of_kind(kind: &str) -> SetupReason {
        SetupReason::parse(&snake(kind)).unwrap_or(SetupReason::Other)
    }
}

impl Mailbox {
    pub fn of(messages: u64) -> Mailbox {
        match messages {
            0..1_000 => Mailbox::Under1k,
            1_000..10_000 => Mailbox::To10k,
            10_000..100_000 => Mailbox::To100k,
            _ => Mailbox::Over100k,
        }
    }
}

impl Provider {
    pub fn of(profile: hyperbox_core::contract::model::ProfileId) -> Provider {
        use hyperbox_core::contract::model::ProfileId as P;
        match profile {
            P::Google => Provider::Gmail,
            P::Microsoft => Provider::Microsoft,
            P::Fastmail => Provider::Fastmail,
            P::Icloud => Provider::Icloud,
            P::Yahoo => Provider::Yahoo,
            P::Proton => Provider::Proton,
            P::Generic => Provider::Imap,
        }
    }
}

impl ErrorKind {
    pub fn of(error: &hyperbox_core::contract::Error) -> ErrorKind {
        use hyperbox_core::contract::Error as E;
        match error {
            E::Auth(_) => ErrorKind::Auth,
            E::Offline(_) => ErrorKind::Offline,
            E::Server { .. } => ErrorKind::Server,
            E::Rejected(_) => ErrorKind::Rejected,
            E::SendUnconfirmed => ErrorKind::SendUnconfirmed,
            E::CursorExpired(_) => ErrorKind::CursorExpired,
            E::NotFound(_) => ErrorKind::NotFound,
            E::Invalid(_) => ErrorKind::Invalid,
            E::Parse(_) => ErrorKind::Parse,
            E::Storage(_) => ErrorKind::Storage,
            E::Blocked { .. } => ErrorKind::Blocked,
        }
    }
}

/// A version such as `0.3.1` or `0.3.1-beta.2`; anything else is not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version(String);

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let (core, pre) = text
            .split_once('-')
            .map_or((text, None), |(c, p)| (c, Some(p)));
        let parts: Vec<&str> = core.split('.').collect();
        let numbers = parts.len() == 3
            && parts
                .iter()
                .all(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()));
        let pre_ok = pre.is_none_or(|p| {
            (1..=20).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        });
        (numbers && pre_ok).then(|| Version(text.to_owned()))
    }
}

/// A place in Hyperbox's own source (`crates/app/src/service.rs:120`), never a path on the
/// person's computer: a panic in a dependency gives none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePlace(String);

impl SourcePlace {
    /// From a panic's file and line: only a relative path under `crates/`.
    pub fn of(file: &str, line: u32) -> Option<SourcePlace> {
        let ok = file.starts_with("crates/")
            && file.ends_with(".rs")
            && file.len() <= 80
            && file.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'/' || b == b'.'
            })
            && !file.contains("..")
            && line < 1_000_000;
        ok.then(|| SourcePlace(format!("{file}:{line}")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One of the app's QML files (`ListPane.qml`), by name only.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QmlFile(String);

impl QmlFile {
    /// From a QML error's URL or path: its last part, when it is a plain QML file name.
    pub fn of(url: &str) -> Option<QmlFile> {
        let name = url.rsplit('/').next()?;
        let stem = name.strip_suffix(".qml")?;
        let ok = (1..=60).contains(&stem.len())
            && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        ok.then(|| QmlFile(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The facts of one start.
#[derive(Debug, Clone, PartialEq)]
pub struct Started {
    pub first_run: bool,
    pub start_ms: u64,
    pub desktop: Desktop,
    pub session: Session,
    pub scale: f64,
    pub gpu: Gpu,
}

names!(
    /// Why an `app.active` went out: the day's first, or again the same day because the facts
    /// changed (an account came or went, an account's first sync gave the mailbox's size).
    #[derive(Default)]
    ActiveTrigger { #[default] Day = "day", Accounts = "accounts", FirstSync = "first_sync" }
);

/// The facts of one active day. The look and every other setting go in `app.settings.snapshot`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Active {
    pub trigger: ActiveTrigger,
    pub accounts: Vec<Provider>,
    pub mailbox: Option<Mailbox>,
    pub memory_mb: Option<u64>,
}

/// An event that goes out as it happens. The counted ones (sync errors, QML errors, render
/// fallbacks) go through [`crate::Count`] instead.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    AppStarted(Started),
    AppActive(Active),
    /// The app ended cleanly: how long it ran and what was on show.
    AppQuit {
        ran_s: u64,
        screen: Option<Screen>,
    },
    /// What is on show changed.
    ScreenViewed(Screen),
    /// The main window was hidden (closed to the tray or the menu bar) or shown again.
    WindowShown(bool),
    FeatureUsed {
        feature: Feature,
        via: Via,
        detail: Option<Detail>,
    },
    /// A step of the first run. `provider` is the button's kind (`imap` for "Other provider");
    /// `brand` is the account's own kind where it is known (the address lookup's answer).
    OnboardingStep {
        step: Step,
        provider: Option<Provider>,
        brand: Option<Provider>,
    },
    /// A page of account setup showed, in the first run or from Settings.
    SetupPageShown {
        page: SetupPage,
        provider: Option<Provider>,
        place: Where,
    },
    /// A page of account setup showed a problem.
    SetupFailed {
        page: SetupPage,
        reason: SetupReason,
        side: Option<SetupSide>,
        provider: Option<Provider>,
        place: Where,
    },
    AccountAdded(Provider),
    AccountRemoved(Provider),
    SyncDone {
        provider: Provider,
        kind: SyncKind,
        ms: u64,
    },
    SyncError {
        provider: Provider,
        kind: ErrorKind,
        count: u64,
    },
    /// An Outbox Message did not leave: the error's kind (never its text), and whether it
    /// waits for another try (`retry`) or failed for good. A Message that waits goes out once
    /// per run.
    SendFailed {
        provider: Provider,
        kind: Option<ErrorKind>,
        retry: bool,
    },
    Crash {
        ran_s: Option<u64>,
        screen: Option<Screen>,
        panic_at: Option<SourcePlace>,
        /// Where it crashed: a panic's, a fatal signal's or a hang's stack that the run left.
        stack: Option<StackReport>,
    },
    Hang {
        seconds: u64,
        screen: Option<Screen>,
        /// The GUI thread's stack while it did not answer.
        stack: Option<StackReport>,
    },
    /// A panic on a thread other than the GUI thread: that thread or task ended, the app runs on.
    Panicked(StackReport),
    /// `log::error!` lines in one place of our code, each minute.
    ErrorLogged {
        place: SourcePlace,
        count: u64,
    },
    QmlError {
        file: QmlFile,
        line: u32,
        count: u64,
    },
    RenderFallback {
        count: u64,
    },
    /// An MCP agent's tool calls in one minute, by agent kind, tool and outcome; never their
    /// arguments or results. `tool` is none for a name that is no tool.
    AgentCalled {
        agent: AgentKind,
        tool: Option<AgentTool>,
        outcome: CallOutcome,
        count: u64,
    },
    /// `stage` goes only with `Failed`.
    Update {
        step: UpdateStep,
        to_version: Option<Version>,
        stage: Option<UpdateStage>,
    },
    AnalyticsDisabled {
        place: Where,
        days: u64,
    },
    AnalyticsEnabled {
        place: Where,
    },
    /// Every setting's value, once a day.
    SettingsSnapshot(Settings),
    SettingChanged(Setting, Value),
}

impl Event {
    /// Every name is `app.<area>.<thing>.<what happened>` (owner, 2026-12-08).
    pub fn name(&self) -> &'static str {
        match self {
            Event::AppStarted(_) => "app.started",
            Event::AppActive(_) => "app.active",
            Event::AppQuit { .. } => "app.quit",
            Event::ScreenViewed(_) => "app.screen.viewed",
            Event::WindowShown(true) => "app.window.shown",
            Event::WindowShown(false) => "app.window.hidden",
            Event::FeatureUsed { feature, .. } => feature.event(),
            Event::OnboardingStep { step, .. } => match step {
                Step::Started => "app.onboarding.started",
                Step::ProviderChosen => "app.onboarding.provider.chosen",
                Step::ProviderFound => "app.onboarding.provider.found",
                Step::SignedIn => "app.onboarding.signed_in",
                Step::FirstSyncDone => "app.onboarding.first_sync.completed",
                Step::FirstMailOpened => "app.onboarding.first_mail.opened",
            },
            Event::SetupPageShown { .. } => "app.accounts.setup.page.shown",
            Event::SetupFailed { .. } => "app.accounts.setup.failed",
            Event::AccountAdded(_) => "app.accounts.account.added",
            Event::AccountRemoved(_) => "app.accounts.account.removed",
            Event::SyncDone { .. } => "app.sync.completed",
            Event::SyncError { .. } => "app.sync.failed",
            Event::SendFailed { .. } => "app.mail.send.failed",
            Event::Crash { .. } => "app.crashed",
            Event::Hang { .. } => "app.hung",
            Event::Panicked(_) => "app.panicked",
            Event::ErrorLogged { .. } => "app.error.logged",
            Event::QmlError { .. } => "app.ui.qml.failed",
            Event::RenderFallback { .. } => "app.mail.render.failed",
            Event::AgentCalled { .. } => "app.ai.agent.called",
            Event::Update { step, .. } => match step {
                UpdateStep::Found => "app.update.found",
                UpdateStep::Installed => "app.update.installed",
                UpdateStep::Failed => "app.update.failed",
            },
            Event::AnalyticsDisabled { .. } => "app.settings.usage_data.disabled",
            Event::AnalyticsEnabled { .. } => "app.settings.usage_data.enabled",
            Event::SettingsSnapshot(_) => "app.settings.snapshot",
            Event::SettingChanged(..) => "app.settings.changed",
        }
    }

    pub fn props(&self) -> Map<String, Value> {
        let mut p = Map::new();
        let mut put = |key: &str, value: Value| {
            p.insert(key.to_owned(), value);
        };
        match self {
            Event::AppStarted(s) => {
                put("first_run", json!(s.first_run));
                put("start_ms", json!(s.start_ms));
                put("desktop", json!(s.desktop.as_str()));
                put("session", json!(s.session.as_str()));
                put(
                    "scale",
                    json!((s.scale.clamp(0.5, 8.0) * 100.0).round() / 100.0),
                );
                put("gpu", json!(s.gpu.as_str()));
            }
            Event::AppActive(a) => {
                put("trigger", json!(a.trigger.as_str()));
                for provider in Provider::ALL {
                    let n = a.accounts.iter().filter(|p| *p == provider).count();
                    put(&format!("accounts_{}", provider.as_str()), json!(n));
                }
                if let Some(m) = a.mailbox {
                    put("mailbox", json!(m.as_str()));
                }
                if let Some(m) = a.memory_mb {
                    put("memory_mb", json!(m / 50 * 50));
                }
            }
            Event::AppQuit { ran_s, screen } => {
                put("ran_s", json!(ran_s));
                if let Some(screen) = screen {
                    put("screen", json!(screen.as_str()));
                }
            }
            Event::ScreenViewed(screen) => put("screen", json!(screen.as_str())),
            Event::WindowShown(_) => {}
            Event::FeatureUsed { via, detail, .. } => {
                put("via", json!(via.as_str()));
                if let Some(detail) = detail {
                    put(detail.key(), json!(detail.as_str()));
                }
            }
            Event::OnboardingStep {
                provider, brand, ..
            } => {
                if let Some(provider) = provider {
                    put("provider", json!(provider.as_str()));
                }
                if let Some(brand) = brand {
                    put("brand", json!(brand.as_str()));
                }
            }
            Event::SetupPageShown {
                page,
                provider,
                place,
            } => {
                put("page", json!(page.as_str()));
                put("where", json!(place.as_str()));
                if let Some(provider) = provider {
                    put("provider", json!(provider.as_str()));
                }
            }
            Event::SetupFailed {
                page,
                reason,
                side,
                provider,
                place,
            } => {
                put("page", json!(page.as_str()));
                put("reason", json!(reason.as_str()));
                put("where", json!(place.as_str()));
                if let Some(side) = side {
                    put("side", json!(side.as_str()));
                }
                if let Some(provider) = provider {
                    put("provider", json!(provider.as_str()));
                }
            }
            Event::AccountAdded(provider) | Event::AccountRemoved(provider) => {
                put("provider", json!(provider.as_str()));
            }
            Event::SyncDone { provider, kind, ms } => {
                put("provider", json!(provider.as_str()));
                put("kind", json!(kind.as_str()));
                put("ms", json!(ms));
            }
            Event::SyncError {
                provider,
                kind,
                count,
            } => {
                put("provider", json!(provider.as_str()));
                put("kind", json!(kind.as_str()));
                put("count", json!(count));
            }
            Event::SendFailed {
                provider,
                kind,
                retry,
            } => {
                put("provider", json!(provider.as_str()));
                put("retry", json!(retry));
                if let Some(kind) = kind {
                    put("kind", json!(kind.as_str()));
                }
            }
            Event::Crash {
                ran_s,
                screen,
                panic_at,
                stack,
            } => {
                if let Some(stack) = stack {
                    put("stack", stack.json());
                }
                if let Some(s) = ran_s {
                    put("ran_s", json!(s));
                }
                if let Some(screen) = screen {
                    put("screen", json!(screen.as_str()));
                }
                if let Some(place) = panic_at {
                    put("panic_at", json!(place.0));
                }
            }
            Event::Hang {
                seconds,
                screen,
                stack,
            } => {
                put("seconds", json!(seconds));
                if let Some(stack) = stack {
                    put("stack", stack.json());
                }
                if let Some(screen) = screen {
                    put("screen", json!(screen.as_str()));
                }
            }
            Event::QmlError { file, line, count } => {
                put("file", json!(file.0));
                put("line", json!(line));
                put("count", json!(count));
            }
            Event::RenderFallback { count } => put("count", json!(count)),
            Event::AgentCalled {
                agent,
                tool,
                outcome,
                count,
            } => {
                put("agent", json!(agent.as_str()));
                if let Some(tool) = tool {
                    put("tool", json!(tool.as_str()));
                }
                put("outcome", json!(outcome.as_str()));
                put("count", json!(count));
            }
            Event::Panicked(stack) => put("stack", stack.json()),
            Event::ErrorLogged { place, count } => {
                put("place", json!(place.0));
                put("count", json!(count));
            }
            Event::Update {
                step,
                to_version,
                stage,
            } => {
                if let Some(v) = to_version {
                    put("to_version", json!(v.0));
                }
                if let (UpdateStep::Failed, Some(stage)) = (step, stage) {
                    put("stage", json!(stage.as_str()));
                }
            }
            Event::AnalyticsDisabled { place, days } => {
                put("where", json!(place.as_str()));
                put("days", json!(days));
            }
            Event::AnalyticsEnabled { place } => put("where", json!(place.as_str())),
            Event::SettingsSnapshot(settings) => return settings.to_map(),
            Event::SettingChanged(setting, value) => {
                return Settings::changed_props(*setting, value);
            }
        }
        p
    }
}

/// The properties on every event of this install.
#[derive(Debug, Clone, PartialEq)]
pub struct Common {
    pub version: Option<Version>,
    pub os: Os,
    pub os_version: Option<String>,
    pub arch: Arch,
    pub install: Install,
    /// The team's own install (`HYPERBOX_ANALYTICS_INTERNAL=1`): its events carry `internal`, so
    /// PostHog can leave them out.
    pub internal: bool,
}

impl Common {
    pub fn props(&self) -> Map<String, Value> {
        let mut p = Map::new();
        if let Some(v) = &self.version {
            p.insert("version".into(), json!(v.0));
        }
        p.insert("os".into(), json!(self.os.as_str()));
        // A short system version such as `6.18` or `15.2`; anything longer or stranger stays home.
        if let Some(v) = self.os_version.as_deref().filter(|v| {
            (1..=32).contains(&v.len())
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        }) {
            p.insert("os_version".into(), json!(v));
        }
        p.insert("arch".into(), json!(self.arch.as_str()));
        p.insert("install".into(), json!(self.install.as_str()));
        if self.internal {
            p.insert("internal".into(), json!(true));
        }
        p
    }
}
