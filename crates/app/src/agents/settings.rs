//! What agents give for themes, signatures and snippets, made safe: a theme from OKLCH seeds
//! that keeps the contrast rules, and signature and snippet text in the composer editor's simple
//! HTML only. Untrusted input: every function returns an error text, never panics.

use hyperbox_core::contract::{Error, Result};
use hyperbox_mcp::host::{SnippetChange, SnippetInput, ThemeInput};
use hyperbox_tokens::color::Oklch;
use hyperbox_tokens::theme::{self, Seed, Theme};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::compose::rich::Rich;

/// The most single colors in one version of a theme.
const MAX_COLORS: usize = 64;

fn invalid(text: impl Into<String>) -> Error {
    Error::Invalid(text.into())
}

/// `oklch(L C H)` as a color. Colors are authored in OKLCH only.
fn oklch(text: &str, what: &str) -> Result<Oklch> {
    let short: String = text.chars().take(60).collect();
    if !text.trim_start().to_ascii_lowercase().starts_with("oklch(") {
        return Err(invalid(format!(
            "{what} must be oklch(L C H), such as oklch(0.62 0.19 275): “{short}” is not."
        )));
    }
    theme::parse_color(text).ok_or_else(|| invalid(format!("{what}: “{short}” is not a color.")))
}

/// One version's seed from `{ accent, neutral, colors }`.
fn seed(value: &Value, version: &str, known: &[String]) -> Result<Seed> {
    let Some(map) = value.as_object() else {
        return Err(invalid(format!(
            "{version} must be an object: accent, neutral, colors."
        )));
    };
    if let Some(other) = map
        .keys()
        .find(|k| !matches!(k.as_str(), "accent" | "neutral" | "colors"))
    {
        let other: String = other.chars().take(40).collect();
        return Err(invalid(format!(
            "{version} takes accent, neutral and colors, not {other}."
        )));
    }
    let color = |key: &str| -> Result<Option<Oklch>> {
        match map.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => oklch(text, &format!("{version}.{key}")).map(Some),
            Some(_) => Err(invalid(format!("{version}.{key} must be text."))),
        }
    };
    let mut tokens = std::collections::BTreeMap::new();
    match map.get("colors") {
        None | Some(Value::Null) => {}
        Some(Value::Object(colors)) => {
            if colors.len() > MAX_COLORS {
                return Err(invalid(format!(
                    "{version}.colors has more than {MAX_COLORS} colors."
                )));
            }
            for (name, value) in colors {
                if !known.iter().any(|k| k == name) {
                    let name: String = name.chars().take(40).collect();
                    return Err(invalid(format!(
                        "{name} is not a color of Hyperbox's themes."
                    )));
                }
                let text = value
                    .as_str()
                    .ok_or_else(|| invalid(format!("{version}.colors.{name} must be text.")))?;
                tokens.insert(
                    name.clone(),
                    oklch(text, &format!("{version}.colors.{name}"))?.to_string(),
                );
            }
        }
        Some(_) => {
            return Err(invalid(format!(
                "{version}.colors must be an object of color names and oklch(…) values."
            )));
        }
    }
    Ok(Seed {
        accent: color("accent")?,
        neutral: color("neutral")?,
        code: None,
        tokens,
    })
}

/// The theme an agent gives, on top of `base` (the theme it changes), checked against the
/// contrast rules: `audit` returns what each version breaks.
pub(crate) fn theme_from(
    input: &ThemeInput,
    base: Option<Theme>,
    known: &[String],
    audit: impl Fn(&Theme) -> std::result::Result<Vec<String>, String>,
) -> Result<Theme> {
    let mut t = base.unwrap_or_default();
    if let Some(name) = &input.name {
        t.name = theme::clean_name(name);
    }
    if t.name.is_empty() {
        t.name = theme::clean_name("");
    }
    if let Some(dark) = &input.dark {
        t.dark = Some(seed(dark, "dark", known)?);
    }
    if let Some(light) = &input.light {
        t.light = Some(seed(light, "light", known)?);
    }
    if t.dark.is_none() || t.light.is_none() {
        return Err(invalid(
            "Give dark and light: every theme has both versions.",
        ));
    }
    let fails = audit(&t).map_err(invalid)?;
    if !fails.is_empty() {
        // At most four rules of each version: the agent sees both versions' problems.
        let shown: Vec<&str> = ["dark:", "light:"]
            .iter()
            .flat_map(|v| fails.iter().filter(move |f| f.starts_with(v)).take(4))
            .map(String::as_str)
            .collect();
        return Err(invalid(format!(
            "The theme breaks Hyperbox's contrast rules (text keeps 7:1): {}. Change those \
             colors, or leave them out: Hyperbox makes them from the accent and neutral.",
            shown.join("; ")
        )));
    }
    Ok(t)
}

/// The composer editor's HTML for what an agent gives: plain `text`, or `html` with only the
/// editor's formats kept (no scripts, styles, event attributes, images or unsafe links).
pub(crate) fn editor_html(text: Option<&str>, html: Option<&str>) -> Option<String> {
    match (text, html) {
        (Some(text), _) => Some(Rich::from_text(text).editor_html()),
        (None, Some(html)) => Some(Rich::parse(html).editor_html()),
        (None, None) => None,
    }
}

/// The plain text of editor HTML.
pub(crate) fn plain(html: &str) -> String {
    Rich::parse(html).text().trim_end().to_owned()
}

/// A snippet as Settings › Compose › Snippets keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Snippet {
    pub name: String,
    pub subject: String,
    pub html: String,
    pub text: String,
}

/// The stored list; a damaged one reads as empty.
pub(crate) fn snippets(stored: &Value) -> Vec<Snippet> {
    stored
        .as_str()
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default()
}

fn find(list: &[Snippet], name: &str) -> Option<usize> {
    let name = name.trim();
    list.iter()
        .position(|s| s.name.trim().eq_ignore_ascii_case(name))
}

fn fill(snippet: &mut Snippet, input: &SnippetInput) {
    if let Some(name) = &input.name {
        snippet.name = name.trim().to_owned();
    }
    if let Some(subject) = &input.subject {
        snippet.subject = subject.trim().to_owned();
    }
    if let Some(html) = editor_html(input.text.as_deref(), input.html.as_deref()) {
        snippet.text = plain(&html).trim().to_owned();
        snippet.html = html;
    }
}

/// What undoes a snippet change: the snippet now called `name` goes back to `before` (none: it
/// goes), at `index` when it is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SnippetUndo {
    pub name: String,
    pub before: Option<Snippet>,
    pub index: usize,
}

/// Applies `change` to `list`; the undo, and the snippet's name for the activity line.
pub(crate) fn change_snippets(
    list: &mut Vec<Snippet>,
    change: &SnippetChange,
) -> Result<SnippetUndo> {
    match change {
        SnippetChange::Create(input) => {
            let mut snippet = Snippet::default();
            fill(&mut snippet, input);
            if snippet.name.is_empty() {
                return Err(invalid(
                    "A snippet needs a name: the composer finds it by name.",
                ));
            }
            if find(list, &snippet.name).is_some() {
                return Err(invalid(format!(
                    "There is a snippet named “{}”. Change it with change_snippet, or choose \
                     another name.",
                    snippet.name
                )));
            }
            let undo = SnippetUndo {
                name: snippet.name.clone(),
                before: None,
                index: list.len(),
            };
            list.push(snippet);
            Ok(undo)
        }
        SnippetChange::Change(name, input) => {
            let at = find(list, name)
                .ok_or_else(|| Error::NotFound(format!("There is no snippet named “{name}”.")))?;
            let before = list[at].clone();
            let mut snippet = before.clone();
            fill(&mut snippet, input);
            if find(list, &snippet.name).is_some_and(|other| other != at) {
                return Err(invalid(format!(
                    "There is a snippet named “{}” already.",
                    snippet.name
                )));
            }
            let undo = SnippetUndo {
                name: snippet.name.clone(),
                before: Some(before),
                index: at,
            };
            list[at] = snippet;
            Ok(undo)
        }
        SnippetChange::Delete(name) => {
            let at = find(list, name)
                .ok_or_else(|| Error::NotFound(format!("There is no snippet named “{name}”.")))?;
            let before = list.remove(at);
            Ok(SnippetUndo {
                name: before.name.clone(),
                before: Some(before),
                index: at,
            })
        }
    }
}

/// Undoes a snippet change on the list as it is now.
pub(crate) fn undo_snippet(list: &mut Vec<Snippet>, undo: SnippetUndo) {
    let at = find(list, &undo.name);
    match (at, undo.before) {
        (Some(at), Some(before)) => list[at] = before,
        (Some(at), None) => {
            list.remove(at);
        }
        (None, Some(before)) => list.insert(undo.index.min(list.len()), before),
        (None, None) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn known() -> Vec<String> {
        crate::themes::color_names()
    }

    fn audit(t: &Theme) -> std::result::Result<Vec<String>, String> {
        crate::themes::audit_fails(t).map_err(|e| e.to_string())
    }

    fn input(dark: Value, light: Value) -> ThemeInput {
        ThemeInput {
            name: Some("Dusk".into()),
            dark: Some(dark),
            light: Some(light),
        }
    }

    #[test]
    fn a_theme_takes_oklch_seeds_and_keeps_the_contrast_rules() {
        let good = input(
            json!({"accent": "oklch(0.7 0.15 300)", "neutral": "oklch(0.2 0.02 300)"}),
            json!({"accent": "oklch(0.55 0.18 300)"}),
        );
        let t = theme_from(&good, None, &known(), audit).unwrap();
        assert_eq!(t.name, "Dusk");
        assert!(t.dark.is_some() && t.light.is_some());

        let hex = input(json!({"accent": "#ff0000"}), json!({}));
        assert!(
            theme_from(&hex, None, &known(), audit)
                .unwrap_err()
                .to_string()
                .contains("oklch")
        );
        let unknown = input(json!({"colors": {"evil": "oklch(0.5 0 0)"}}), json!({}));
        assert!(theme_from(&unknown, None, &known(), audit).is_err());
        let extra = input(json!({"script": "x"}), json!({}));
        assert!(theme_from(&extra, None, &known(), audit).is_err());
        let one = ThemeInput {
            name: Some("Half".into()),
            dark: Some(json!({})),
            light: None,
        };
        assert!(theme_from(&one, None, &known(), audit).is_err());
        // Body text as dark as the ground breaks AAA.
        let low = input(
            json!({"colors": {"fg": "oklch(0.2 0 0)"}}),
            json!({"colors": {"fg": "oklch(0.98 0 0)"}}),
        );
        let refused = theme_from(&low, None, &known(), audit)
            .unwrap_err()
            .to_string();
        assert!(refused.contains("contrast"), "{refused}");
        assert!(
            refused.contains("dark:") && refused.contains("light:"),
            "{refused}"
        );
    }

    #[test]
    fn a_change_keeps_what_it_does_not_give() {
        let base = theme_from(
            &input(json!({"accent": "oklch(0.7 0.15 300)"}), json!({})),
            None,
            &known(),
            audit,
        )
        .unwrap();
        let change = ThemeInput {
            name: Some("Dawn".into()),
            ..ThemeInput::default()
        };
        let t = theme_from(&change, Some(base.clone()), &known(), audit).unwrap();
        assert_eq!(t.name, "Dawn");
        assert_eq!(t.dark, base.dark);
    }

    /// Snippet content goes into the person's outgoing mail: only the editor's formats stay.
    #[test]
    fn signature_html_comes_out_clean() {
        let html = r#"<div style="color:red" onclick="x()"><b>Lina</b> <script>steal()</script>
            <a href="javascript:alert(1)">click</a> <a href="https://example.com" onmouseover="y()">site</a>
            <img src="https://tracker.example.com/p.gif" onerror="z()"><style>body{display:none}</style>
            <iframe src="https://example.com"></iframe><i>Team</i></div>"#;
        let clean = editor_html(None, Some(html)).unwrap();
        for bad in [
            "script",
            "steal",
            "style",
            "onclick",
            "onerror",
            "onmouseover",
            "javascript",
            "img",
            "tracker",
            "iframe",
            "display",
        ] {
            assert!(!clean.contains(bad), "{bad} in {clean}");
        }
        assert!(clean.contains("<b>Lina</b>"), "{clean}");
        assert!(clean.contains("href=\"https://example.com\""), "{clean}");
        assert!(clean.contains("<i>Team</i>"), "{clean}");
        let text = editor_html(Some("<b>not bold</b>\nLina"), None).unwrap();
        assert!(!text.contains("<b>"), "{text}");
        assert!(text.contains("&lt;b&gt;"), "{text}");
    }

    /// Untrusted markup of any shape never panics.
    #[test]
    fn any_markup_or_seed_is_handled_without_panic() {
        let samples = [
            "",
            "<",
            "<<<>>>",
            "<a href=",
            "<b><i></b></i>",
            "&#xFFFFFFFF; &#0; &bogus;",
            "<ul><li><ol><li>deep",
            "\u{0}\u{202e}\u{feff}",
            "<blockquote><blockquote><blockquote>x",
            "<img src=\"cid:x\">",
        ];
        for s in samples {
            let _ = editor_html(None, Some(s));
            let _ = editor_html(Some(s), None);
            let _ = plain(s);
            let seed_value = json!({"accent": s, "colors": {"fg": s}});
            let _ = theme_from(
                &input(seed_value.clone(), seed_value),
                None,
                &known(),
                audit,
            );
        }
        let deep = "<b>".repeat(5_000);
        let _ = editor_html(None, Some(&deep));
        for bad in [json!(null), json!(1), json!([1]), json!({"accent": 5})] {
            let _ = theme_from(&input(bad.clone(), bad), None, &known(), audit);
        }
    }

    #[test]
    fn snippet_changes_undo_on_the_list_as_it_is() {
        let mut list = vec![Snippet {
            name: "Thanks".into(),
            text: "Thanks!".into(),
            ..Snippet::default()
        }];
        let input = |name: &str, text: &str| SnippetInput {
            name: Some(name.into()),
            text: Some(text.into()),
            ..SnippetInput::default()
        };
        let added = change_snippets(
            &mut list,
            &SnippetChange::Create(input("Intro", "Hi {first_name}")),
        )
        .unwrap();
        assert_eq!(list[1].text, "Hi {first_name}");
        assert!(change_snippets(&mut list, &SnippetChange::Create(input("thanks", "x"))).is_err());
        let deleted = change_snippets(&mut list, &SnippetChange::Delete("THANKS".into())).unwrap();
        assert_eq!(list.len(), 1);
        undo_snippet(&mut list, deleted);
        assert_eq!(list[0].name, "Thanks", "back in its place");
        let changed = change_snippets(
            &mut list,
            &SnippetChange::Change(
                "Thanks".into(),
                SnippetInput {
                    html: Some("<b>Many thanks</b><script>x()</script>".into()),
                    ..SnippetInput::default()
                },
            ),
        )
        .unwrap();
        assert!(list[0].html.contains("<b>Many thanks</b>") && !list[0].html.contains("script"));
        assert_eq!(list[0].text, "Many thanks");
        undo_snippet(&mut list, changed);
        assert_eq!(list[0].text, "Thanks!");
        undo_snippet(&mut list, added);
        assert_eq!(list.len(), 1);
        assert!(snippets(&json!("not json")).is_empty());
    }
}
