//! Every setting Hyperbox has, as a closed list (docs/adr/0026): its name and the values it may
//! take. The app gives the current values ([`Settings::parse`]); the service sends them once a day
//! as `app.settings.snapshot` and sends `app.settings.changed` when one changes. A value outside
//! its rule (a free text, an address, a domain) is never sent: only a choice, a switch or a count.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

/// The values one setting may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Bool,
    Choice(&'static [&'static str]),
    /// A whole number, at most 1,000,000 (seconds, pages, items).
    Count,
}

impl Rule {
    pub fn allows(self, value: &Value) -> bool {
        match self {
            Rule::Bool => value.is_boolean(),
            Rule::Choice(list) => value.as_str().is_some_and(|v| list.contains(&v)),
            Rule::Count => value.as_u64().is_some_and(|n| n <= 1_000_000),
        }
    }
}

macro_rules! settings {
    ($($variant:ident = $text:literal: $rule:expr),+ $(,)?) => {
        /// One setting, by its name in the events.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Setting { $($variant),+ }

        impl Setting {
            pub const ALL: &'static [Setting] = &[$(Setting::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Setting::$variant => $text),+ }
            }

            pub fn parse(text: &str) -> Option<Setting> {
                match text { $($text => Some(Setting::$variant),)+ _ => None }
            }

            pub fn rule(self) -> Rule {
                match self { $(Setting::$variant => $rule),+ }
            }
        }
    };
}

use Rule::{Bool, Choice, Count};

settings! {
    // General
    DefaultMail = "default_mail": Choice(&["yes", "no", "unsupported"]),
    StartAtLogin = "start_at_login": Bool,
    MenuBar = "menu_bar": Bool,
    ShowIn = "show_in": Choice(&["dock_and_menu_bar", "dock", "menu_bar"]),
    CheckUpdates = "check_updates": Bool,
    InstallUpdates = "install_updates": Bool,
    // Appearance
    Mode = "mode": Choice(&["system", "dark", "light"]),
    Theme = "theme": Choice(&["hyperbox", "desktop", "stock", "custom"]),
    ThemeLight = "theme_light": Bool,
    Layout = "layout": Choice(&["classic", "islands", "inverted"]),
    ReadingPane = "reading_pane": Choice(&["right", "bottom"]),
    Motion = "motion": Choice(&["system", "full", "reduced"]),
    Density = "density": Choice(&["compact", "comfortable"]),
    Previews = "previews": Bool,
    DimReadThreads = "dim_read_threads": Bool,
    RelativeTimestamps = "relative_timestamps": Bool,
    MatchHtmlMail = "match_html_mail": Bool,
    ListViews = "list_views": Count,
    // Compose
    PlainText = "plain_text": Bool,
    UndoSend = "undo_send": Count,
    DefaultReply = "default_reply": Choice(&["reply", "reply_all"]),
    MarkExternal = "mark_external": Bool,
    MyDomains = "my_domains": Bool,
    FormatBar = "format_bar": Bool,
    ReplyFormatBar = "reply_format_bar": Bool,
    Spelling = "spelling": Choice(&["system", "chosen", "off"]),
    Snippets = "snippets": Count,
    Signatures = "signatures": Count,
    // Accounts
    SyncWindow = "sync_window": Choice(&["14", "30", "90", "365", "all"]),
    // Notifications
    SystemNotifications = "system_notifications": Choice(&["on", "off", "unasked", "unknown", "unsupported"]),
    DockBadge = "dock_badge": Bool,
    DockBadgeCount = "dock_badge_count": Choice(&["new", "unread"]),
    NotifyAbout = "notify_about": Choice(&["all", "people", "nothing"]),
    NotifyByAccount = "notify_by_account": Count,
    // Booking
    Booking = "booking": Bool,
    BookingDesktopNotify = "booking_desktop_notify": Bool,
    BookingEmailNotify = "booking_email_notify": Bool,
    // Privacy
    RemoteImages = "remote_images": Bool,
    RemoteImageSenders = "remote_image_senders": Count,
    Gravatar = "gravatar": Bool,
    CompanyLogos = "company_logos": Bool,
    SenderFaces = "sender_faces": Choice(&[
        "initials", "notionists", "lorelei", "open_peeps", "thumbs", "pixel_art", "shapes", "glass",
    ]),
    // AI
    Ai = "ai": Bool,
    AiBackend = "ai_backend": Choice(&["auto", "claude", "codex", "opencode"]),
    // The models of `hyperbox_ai::AiBackend::models` (a test in the app checks them); a model
    // this list does not name, never its id, goes as `other`.
    AiModel = "ai_model": Choice(&[
        "default", "sonnet", "opus", "haiku", "gpt-5.6-terra", "gpt-5.5", "gpt-5.4",
        "gpt-5.4-mini", "other",
    ]),
    Agents = "agents": Count,
    // Advanced
    PreparedPages = "prepared_pages": Count,
    SearchOnServer = "search_on_server": Bool,
}

/// The settings the app gave, each value checked against its rule.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings(pub BTreeMap<Setting, Value>);

impl Settings {
    /// From the app's JSON object: an unknown name or a value outside its rule is left out. A
    /// choice that has `other` takes any other text as `other`.
    pub fn parse(json: &str) -> Settings {
        match serde_json::from_str::<Value>(json) {
            Ok(Value::Object(map)) => Settings::from_map(&map),
            _ => Settings::default(),
        }
    }

    pub fn from_map(map: &Map<String, Value>) -> Settings {
        Settings(
            map.iter()
                .filter_map(|(name, value)| {
                    let setting = Setting::parse(name)?;
                    let rule = setting.rule();
                    let value = match rule {
                        Rule::Choice(list)
                            if list.contains(&"other")
                                && value.is_string()
                                && !rule.allows(value) =>
                        {
                            json!("other")
                        }
                        _ => value.clone(),
                    };
                    rule.allows(&value).then_some((setting, value))
                })
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The settings that `newer` gives another value; one that either side does not know is
    /// not a change.
    pub fn changes(&self, newer: &Settings) -> Vec<(Setting, Value)> {
        newer
            .0
            .iter()
            .filter(|(s, v)| self.0.get(s).is_some_and(|old| old != *v))
            .map(|(s, v)| (*s, v.clone()))
            .collect()
    }

    /// These settings with `newer`'s values on top: a setting the app could not read this time
    /// keeps its last value.
    pub fn merged(&self, newer: &Settings) -> Settings {
        let mut all = self.0.clone();
        all.extend(newer.0.iter().map(|(s, v)| (*s, v.clone())));
        Settings(all)
    }

    pub fn to_map(&self) -> Map<String, Value> {
        self.0
            .iter()
            .map(|(s, v)| (s.as_str().to_owned(), v.clone()))
            .collect()
    }

    /// The properties of `app.settings.changed`: the setting's name and its new value under it.
    pub fn changed_props(setting: Setting, value: &Value) -> Map<String, Value> {
        let mut p = Map::new();
        p.insert("setting".into(), json!(setting.as_str()));
        p.insert(setting.as_str().into(), value.clone());
        p
    }
}
