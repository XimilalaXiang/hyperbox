//! The settings an Agent may read and change: each key, the box of the Hyperbox group it needs,
//! where Hyperbox stores it (the settings file's category and name) and the values it takes.
//! Settings › AI, the Accounts, sync, General and Advanced are not here, so no call can reach
//! them. Untrusted input: every parse returns an error text, never panics.

use serde_json::{Map, Value, json};

use crate::access::Action;

/// The values a key takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bool,
    /// A switch stored as its opposite ("Load remote images" is `blockRemoteImages`).
    NotBool,
    /// One of these: (the tool's value, the stored value).
    Choice(&'static [(&'static str, &'static str)]),
    /// One of these numbers.
    Number(&'static [i64]),
    /// Domains separated by commas; empty for the Accounts' own.
    Domains,
    /// A theme id from `list_themes`; `empty`: "" is allowed too.
    Theme {
        empty: bool,
    },
    /// A choice for each Account (`acc_…` → a choice, or `same` for the general one), stored as
    /// one JSON text keyed by the Account's id and address.
    ByAccount(&'static [(&'static str, &'static str)]),
}

#[derive(Debug, Clone, Copy)]
pub struct Key {
    pub name: &'static str,
    /// The box of the Hyperbox group that reading and changing it needs.
    pub needs: Action,
    pub category: &'static str,
    pub stored: &'static str,
    pub kind: Kind,
    /// The stored value when the file has none, as JSON.
    pub default: &'static str,
    pub about: &'static str,
}

/// How a sender with no photo shows: the initials, or a face in one of the DiceBear styles.
const FACES: &[(&str, &str)] = &[
    ("initials", "initials"),
    ("notionists", "notionists-neutral"),
    ("lorelei", "lorelei-neutral"),
    ("open_peeps", "open-peeps"),
    ("thumbs", "thumbs"),
    ("pixel_art", "pixel-art-neutral"),
    ("shapes", "shapes"),
    ("glass", "glass"),
];

const NOTIFY: &[(&str, &str)] = &[("all", "all"), ("people", "people"), ("nothing", "nothing")];

pub const KEYS: &[Key] = &[
    Key {
        name: "mode",
        needs: Action::Appearance,
        category: "appearance",
        stored: "mode",
        kind: Kind::Choice(&[("system", "system"), ("dark", "dark"), ("light", "light")]),
        default: r#""system""#,
        about: "Which version of the theme shows; system follows the desktop.",
    },
    Key {
        name: "layout",
        needs: Action::Appearance,
        category: "appearance",
        stored: "layout",
        kind: Kind::Choice(&[
            ("classic", "classic"),
            ("islands", "islands"),
            ("inverted", "inverted"),
        ]),
        default: r#""classic""#,
        about: "Style: islands sets the panes apart; inverted puts them on a lighter ground.",
    },
    Key {
        name: "reading_pane",
        needs: Action::Appearance,
        category: "appearance",
        stored: "readingPane",
        kind: Kind::Choice(&[("right", "right"), ("bottom", "bottom")]),
        default: r#""right""#,
        about: "Layout: right shows a thread beside the list, bottom below it.",
    },
    Key {
        name: "motion",
        needs: Action::Appearance,
        category: "appearance",
        stored: "motion",
        kind: Kind::Choice(&[
            ("system", "system"),
            ("full", "full"),
            ("reduced", "reduced"),
        ]),
        default: r#""system""#,
        about: "Reduced stops movement; system follows the desktop.",
    },
    Key {
        name: "smooth_scrolling",
        needs: Action::Appearance,
        category: "appearance",
        stored: "smoothScrolling",
        kind: Kind::Bool,
        default: "true",
        about: "A mouse wheel step glides; off moves it at once.",
    },
    Key {
        name: "theme",
        needs: Action::Appearance,
        category: "appearance",
        stored: "theme",
        kind: Kind::Theme { empty: false },
        default: r#""desktop""#,
        about: "The theme in use (an id from list_themes).",
    },
    Key {
        name: "theme_light",
        needs: Action::Appearance,
        category: "appearance",
        stored: "themeLight",
        kind: Kind::Theme { empty: true },
        default: r#""""#,
        about: "Another theme for the light version; empty: the same theme.",
    },
    Key {
        name: "match_html_mail",
        needs: Action::Appearance,
        category: "appearance",
        stored: "matchHtmlMail",
        kind: Kind::Bool,
        default: "true",
        about: "Formatted mail uses the theme's colors.",
    },
    Key {
        name: "density",
        needs: Action::Compose,
        category: "appearance",
        stored: "density",
        kind: Kind::Choice(&[("compact", "compact"), ("comfortable", "comfortable")]),
        default: r#""compact""#,
        about: "The mail list; comfortable adds a subject line.",
    },
    Key {
        name: "relative_timestamps",
        needs: Action::Compose,
        category: "appearance",
        stored: "relativeTimestamps",
        kind: Kind::Bool,
        default: "true",
        about: "The mail list shows times such as 5m; hover shows the exact time.",
    },
    Key {
        name: "dim_read_threads",
        needs: Action::Compose,
        category: "appearance",
        stored: "dimReadThreads",
        kind: Kind::Bool,
        default: "true",
        about: "Read threads get lighter in the mail list.",
    },
    Key {
        name: "previews",
        needs: Action::Compose,
        category: "appearance",
        stored: "previews",
        kind: Kind::Bool,
        default: "true",
        about: "The mail list shows a line of each message.",
    },
    Key {
        name: "plain_text",
        needs: Action::Compose,
        category: "compose",
        stored: "plainText",
        kind: Kind::Bool,
        default: "false",
        about: "New messages have no formatting.",
    },
    Key {
        name: "undo_send",
        needs: Action::Compose,
        category: "compose",
        stored: "undoSend",
        kind: Kind::Number(&[0, 5, 10, 20, 30]),
        default: "10",
        about: "Seconds that sent mail waits, so the person can take it back; 0 is off.",
    },
    Key {
        name: "default_reply",
        needs: Action::Compose,
        category: "compose",
        stored: "defaultReply",
        kind: Kind::Choice(&[("reply", "reply"), ("reply_all", "replyAll")]),
        default: r#""reply""#,
        about: "What R and the reply button do.",
    },
    Key {
        name: "mark_external",
        needs: Action::Compose,
        category: "compose",
        stored: "markExternal",
        kind: Kind::Bool,
        default: "false",
        about: "Recipients outside my_domains show in the warning color, and Hyperbox asks before \
                it sends to them.",
    },
    Key {
        name: "my_domains",
        needs: Action::Compose,
        category: "compose",
        stored: "internalDomains",
        kind: Kind::Domains,
        default: r#""""#,
        about: "Domains separated by commas, for mark_external; empty: the accounts' own domains.",
    },
    Key {
        name: "load_remote_images",
        needs: Action::Privacy,
        category: "privacy",
        stored: "blockRemoteImages",
        kind: Kind::NotBool,
        default: "false",
        about: "Senders can see when Hyperbox loads their images.",
    },
    Key {
        name: "gravatar",
        needs: Action::Privacy,
        category: "privacy",
        stored: "gravatar",
        kind: Kind::Bool,
        default: "false",
        about: "Sender photos: Hyperbox sends a hash of each sender address to Gravatar.",
    },
    Key {
        name: "company_logos",
        needs: Action::Privacy,
        category: "privacy",
        stored: "companyLogos",
        kind: Kind::Bool,
        default: "false",
        about: "Sender photos: Hyperbox sends sender domains to Logo.dev.",
    },
    Key {
        name: "sender_faces",
        needs: Action::Privacy,
        category: "privacy",
        stored: "senderFaces",
        kind: Kind::Choice(FACES),
        default: r#""initials""#,
        about: "Senders with no photo: initials, or a face that DiceBear draws from a hash of the address.",
    },
    Key {
        name: "notify_about",
        needs: Action::Privacy,
        category: "notifications",
        stored: "scope",
        kind: Kind::Choice(NOTIFY),
        default: r#""people""#,
        about: "New mail notifications: all new mail, mail from people, or nothing.",
    },
    Key {
        name: "notify_about_by_account",
        needs: Action::Privacy,
        category: "notifications",
        stored: "accountScopes",
        kind: Kind::ByAccount(NOTIFY),
        default: r#""{}""#,
        about: "An account's own choice: { \"acc_…\": \"all\" | \"people\" | \"nothing\" | \"same\" }. \
                Accounts you leave out stay as they are.",
    },
    Key {
        name: "booking_notifications",
        needs: Action::Privacy,
        category: "booking",
        stored: "notify",
        kind: Kind::Bool,
        default: "true",
        about: "Desktop notifications for bookings.",
    },
];

pub fn key(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.name == name)
}

/// The most domains in `my_domains`.
const MAX_DOMAINS: usize = 50;

fn bool_of(stored: &Value) -> Option<bool> {
    match stored {
        Value::Bool(b) => Some(*b),
        Value::String(s) if s == "true" => Some(true),
        Value::String(s) if s == "false" => Some(false),
        Value::Number(n) => n.as_i64().map(|n| n != 0),
        _ => None,
    }
}

fn number_of(stored: &Value) -> Option<i64> {
    match stored {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn text_of(stored: &Value) -> Option<String> {
    match stored {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// `example.com, mail.example.org`: each a domain name, lowercase, once.
pub fn domains(text: &str) -> Result<String, String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(',') {
        let d = part.trim().trim_start_matches('@').to_ascii_lowercase();
        if d.is_empty() {
            continue;
        }
        let label_ok = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        if d.len() > 253 || !d.contains('.') || !d.split('.').all(label_ok) {
            return Err(format!(
                "“{}” is not a domain such as example.com.",
                part.trim().chars().take(80).collect::<String>()
            ));
        }
        if !out.contains(&d) {
            out.push(d);
        }
    }
    if out.len() > MAX_DOMAINS {
        return Err(format!("Give at most {MAX_DOMAINS} domains."));
    }
    Ok(out.join(", "))
}

impl Key {
    fn default_value(&self) -> Value {
        serde_json::from_str(self.default).unwrap_or(Value::Null)
    }

    /// The stored value for the tool's `value`, or why it does not fit. A theme id is checked
    /// against the themes by the caller; a per-account choice by [`Key::by_account`].
    pub fn parse(&self, value: &Value) -> Result<Value, String> {
        let name = self.name;
        match self.kind {
            Kind::Bool => value
                .as_bool()
                .map(Value::Bool)
                .ok_or_else(|| format!("{name} is true or false.")),
            Kind::NotBool => value
                .as_bool()
                .map(|b| Value::Bool(!b))
                .ok_or_else(|| format!("{name} is true or false.")),
            Kind::Choice(list) => value
                .as_str()
                .and_then(|v| list.iter().find(|(tool, _)| *tool == v))
                .map(|(_, stored)| json!(stored))
                .ok_or_else(|| format!("{name} is one of {}.", choices(list))),
            Kind::Number(list) => value
                .as_i64()
                .filter(|n| list.contains(n))
                .map(|n| json!(n))
                .ok_or_else(|| {
                    let list: Vec<String> = list.iter().map(i64::to_string).collect();
                    format!("{name} is one of {}.", list.join(", "))
                }),
            Kind::Domains => match value.as_str() {
                Some(text) if text.chars().count() <= 4_000 => domains(text).map(Value::String),
                _ => Err(format!(
                    "{name} is text: domains separated by commas, or empty."
                )),
            },
            Kind::Theme { empty } => match value.as_str() {
                Some("") if empty => Ok(json!("")),
                Some(id) if !id.is_empty() && id.len() <= 120 => Ok(json!(id)),
                _ => Err(format!("{name} is a theme id from list_themes.")),
            },
            Kind::ByAccount(_) => Err(format!(
                "{name} is an object of account ids (acc_…) and choices."
            )),
        }
    }

    /// The value the tool shows for a stored value (the default when none or unreadable).
    pub fn shown(&self, stored: &Value) -> Value {
        let stored = if stored.is_null() {
            self.default_value()
        } else {
            stored.clone()
        };
        let fallback = self.default_value();
        match self.kind {
            Kind::Bool => json!(bool_of(&stored).or(bool_of(&fallback)).unwrap_or(false)),
            Kind::NotBool => json!(!bool_of(&stored).or(bool_of(&fallback)).unwrap_or(false)),
            Kind::Choice(list) => {
                let find = |v: &Value| {
                    text_of(v).and_then(|s| list.iter().find(|(_, st)| *st == s).map(|(t, _)| *t))
                };
                json!(find(&stored).or(find(&fallback)).unwrap_or(list[0].0))
            }
            Kind::Number(_) => json!(number_of(&stored).or(number_of(&fallback)).unwrap_or(0)),
            Kind::Domains | Kind::Theme { .. } | Kind::ByAccount(_) => {
                json!(text_of(&stored).unwrap_or_default())
            }
        }
    }

    /// What `get_settings` says the key takes.
    pub fn allowed(&self) -> Value {
        match self.kind {
            Kind::Bool | Kind::NotBool => json!([true, false]),
            Kind::Choice(list) => json!(list.iter().map(|(t, _)| *t).collect::<Vec<_>>()),
            Kind::Number(list) => json!(list),
            Kind::Domains => json!("domains separated by commas, or empty"),
            Kind::Theme { empty: false } => json!("a theme id from list_themes"),
            Kind::Theme { empty: true } => json!("a theme id from list_themes, or empty"),
            Kind::ByAccount(list) => json!(
                list.iter()
                    .map(|(t, _)| *t)
                    .chain(["same"])
                    .collect::<Vec<_>>()
            ),
        }
    }

    /// The new stored text of a per-account key: `stored` (the JSON text it holds now) with
    /// `changes` (`acc_…` → choice or `same`) applied. `account` gives each id's stored key, or
    /// none for an id that is not an Account.
    pub fn by_account(
        &self,
        stored: &Value,
        changes: &Value,
        account: impl Fn(&str) -> Option<String>,
    ) -> Result<Value, String> {
        let Kind::ByAccount(list) = self.kind else {
            return self.parse(changes);
        };
        let name = self.name;
        let Some(changes) = changes.as_object().filter(|m| m.len() <= 100) else {
            return Err(format!(
                "{name} is an object of account ids (acc_…) and choices."
            ));
        };
        let mut map: Map<String, Value> = text_of(stored)
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        for (id, choice) in changes {
            let stored_key = account(id).ok_or_else(|| {
                format!(
                    "{} is not an account id from hyperbox_status.",
                    id.chars().take(40).collect::<String>()
                )
            })?;
            match choice.as_str() {
                Some("same") => {
                    map.remove(&stored_key);
                }
                Some(v) => {
                    let (_, stored) = list
                        .iter()
                        .find(|(t, _)| *t == v)
                        .ok_or_else(|| format!("{name} takes {}, or same.", choices(list)))?;
                    map.insert(stored_key, json!(stored));
                }
                None => return Err(format!("{name} takes {}, or same.", choices(list))),
            }
        }
        Ok(Value::String(Value::Object(map).to_string()))
    }
}

/// A value read from the settings file (`"true"` as text, a number as text) in the stored form
/// of its key, so it can be written back as it was; the key's default when the file has none.
/// A value of no known key stays as it is.
pub fn stored_form(category: &str, stored: &str, raw: &Value) -> Value {
    let Some(key) = KEYS
        .iter()
        .find(|k| k.category == category && k.stored == stored)
    else {
        return raw.clone();
    };
    match key.kind {
        Kind::ByAccount(_) | Kind::Domains | Kind::Theme { .. } => key.shown(raw),
        _ => key
            .parse(&key.shown(raw))
            .unwrap_or_else(|_| key.default_value()),
    }
}

fn choices(list: &[(&str, &str)]) -> String {
    let names: Vec<&str> = list.iter().map(|(t, _)| *t).collect();
    names.join(", ")
}

/// The key an Account has in `notify_about_by_account`'s stored JSON: as the window writes it.
pub fn account_key(id: i64, address: &str) -> String {
    json!([id, address]).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_parse_to_their_stored_form_and_back() {
        let mode = key("mode").unwrap();
        assert_eq!(mode.parse(&json!("dark")).unwrap(), json!("dark"));
        assert!(mode.parse(&json!("blue")).is_err());
        let reply = key("default_reply").unwrap();
        assert_eq!(reply.parse(&json!("reply_all")).unwrap(), json!("replyAll"));
        assert_eq!(reply.shown(&json!("replyAll")), json!("reply_all"));
        let images = key("load_remote_images").unwrap();
        assert_eq!(images.parse(&json!(true)).unwrap(), json!(false));
        assert_eq!(images.shown(&json!("true")), json!(false));
        assert_eq!(images.shown(&Value::Null), json!(true));
        let undo = key("undo_send").unwrap();
        assert_eq!(undo.parse(&json!(20)).unwrap(), json!(20));
        assert!(undo.parse(&json!(15)).is_err());
        assert_eq!(undo.shown(&json!("30")), json!(30));
        assert_eq!(undo.shown(&Value::Null), json!(10));
        let plain = key("plain_text").unwrap();
        assert_eq!(plain.shown(&json!("true")), json!(true));
        assert!(plain.parse(&json!("yes")).is_err());
    }

    #[test]
    fn read_values_come_back_in_their_stored_form() {
        assert_eq!(
            stored_form("privacy", "blockRemoteImages", &json!("true")),
            json!(true)
        );
        assert_eq!(
            stored_form("privacy", "blockRemoteImages", &Value::Null),
            json!(false)
        );
        assert_eq!(stored_form("compose", "undoSend", &json!("20")), json!(20));
        assert_eq!(
            stored_form("compose", "defaultReply", &json!("replyAll")),
            json!("replyAll")
        );
        assert_eq!(
            stored_form("appearance", "theme", &Value::Null),
            json!("desktop")
        );
        assert_eq!(
            stored_form("compose", "snippets", &json!("[]")),
            json!("[]")
        );
    }

    #[test]
    fn domains_are_checked_and_cleaned() {
        assert_eq!(
            domains(" Example.com, @mail.example.org,,example.com").unwrap(),
            "example.com, mail.example.org"
        );
        assert_eq!(domains("").unwrap(), "");
        for bad in ["example", "exa mple.com", "-a.com", "a..com", "a.com;DROP"] {
            assert!(domains(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_per_account_choice_changes_only_the_accounts_given() {
        let key = key("notify_about_by_account").unwrap();
        let stored = json!(
            json!({"[1,\"a@example.com\"]": "nothing", "[2,\"b@example.com\"]": "all"}).to_string()
        );
        let ids = |id: &str| match id {
            "acc_1" => Some(account_key(1, "a@example.com")),
            "acc_2" => Some(account_key(2, "b@example.com")),
            _ => None,
        };
        let out = key
            .by_account(&stored, &json!({"acc_1": "same", "acc_2": "people"}), ids)
            .unwrap();
        let map: Value = serde_json::from_str(out.as_str().unwrap()).unwrap();
        assert_eq!(map, json!({"[2,\"b@example.com\"]": "people"}));
        assert!(
            key.by_account(&stored, &json!({"acc_9": "all"}), ids)
                .is_err()
        );
        assert!(
            key.by_account(&stored, &json!({"acc_1": "loud"}), ids)
                .is_err()
        );
        assert!(key.by_account(&stored, &json!(["acc_1"]), ids).is_err());
    }

    /// Untrusted values of every shape never panic, and what parses is one of the stored forms.
    #[test]
    fn any_value_parses_or_refuses_without_panic() {
        let samples = [
            json!(null),
            json!(true),
            json!(false),
            json!(0),
            json!(-1),
            json!(1e308),
            json!(u64::MAX),
            json!(""),
            json!("dark"),
            json!("reply_all"),
            json!("x".repeat(10_000)),
            json!("\u{0}\u{202e}"),
            json!("a.com,".repeat(80)),
            json!([1, 2]),
            json!({"acc_1": "all"}),
            json!({"acc_1": {"deep": [1]}}),
        ];
        let ids = |id: &str| (id == "acc_1").then(|| account_key(1, "a@example.com"));
        for key in KEYS {
            for value in &samples {
                let _ = key.shown(value);
                let _ = key.by_account(value, value, ids);
                if let Ok(stored) = key.parse(value) {
                    let shown = key.shown(&stored);
                    if !matches!(key.kind, Kind::Domains | Kind::Theme { .. }) {
                        assert_eq!(&shown, value, "{} round trip", key.name);
                    }
                }
            }
        }
    }
}
