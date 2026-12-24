//! The keymap as JSON for QML: what `KeymapEngine.table` and its answers hold.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::key::{Press, Sequence};
use crate::keymap::{Binding, Clash, Keymap, Problem, Refusal};
use crate::presets::PRESETS;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Key {
    /// The portable text: what `add` and `remove` take.
    keys: String,
    /// This key as Qt's Shortcut takes it.
    sequences: Vec<String>,
    /// The design's text, for `Kbd`.
    hint: String,
    /// Each press as the design writes it: "then" goes between them.
    presses: Vec<String>,
    built_in: bool,
}

/// The presses of a portable text, as the design writes each; empty for a text that is no key.
fn presses(text: &str) -> Vec<String> {
    Sequence::parse(text)
        .map(|keys| keys.presses())
        .unwrap_or_default()
}

/// `{ actions: { <id>: { hints, keys, scopes, steps } }, problems, preset, presets }`:
/// - `hints`: every key as the design writes it, the built-in ones first;
/// - `keys`: every key with its portable text, its texts for Qt's Shortcut (a key with Enter
///   has two: Return and the keypad's Enter), its hint and whether it is built in;
/// - `steps`: the action takes keys of several steps;
/// - `problems`: the saved entries left out at the last load, each with the `presses` of its key
///   (none for a text that is no key) and of its clash's key;
/// - `preset`: the id of the preset in use; `presets`: every one, `{ id, name }`.
pub fn table_json(map: &Keymap) -> String {
    let mut actions = Map::new();
    for def in map.actions() {
        let bindings: Vec<_> = map.keys_of(def.id).collect();
        let entry = json!({
            "hints": bindings.iter().map(|b| b.keys.hint()).collect::<Vec<_>>(),
            "keys": bindings.iter().map(|b| Key { keys: b.keys.to_string(), sequences: b.keys.qt_sequences(), hint: b.keys.hint(), presses: b.keys.presses(), built_in: b.built_in }).collect::<Vec<_>>(),
            "scopes": def.scopes,
            "steps": def.scopes.iter().all(|s| s.takes_steps()),
        });
        actions.insert(def.id.to_owned(), entry);
    }
    let presets: Vec<Value> = PRESETS
        .iter()
        .map(|p| json!({ "id": p.id, "name": p.name }))
        .collect();
    json!({
        "actions": Value::Object(actions),
        "problems": problems_value(map.problems()),
        "preset": map.preset().id,
        "presets": presets,
    })
    .to_string()
}

/// Saved keys that do not work, as the table's `problems` lists them.
pub fn problems_json(problems: &[Problem]) -> String {
    problems_value(problems).to_string()
}

fn problems_value(problems: &[Problem]) -> Value {
    problems
        .iter()
        .map(|p| {
            let mut entry = serde_json::to_value(p).expect("problems serialize");
            entry["presses"] = json!(presses(&p.keys));
            if let Some(clash) = &p.clash {
                entry["clash"] = clash_json(clash);
            }
            entry
        })
        .collect()
}

fn clash_json(clash: &Clash) -> Value {
    let mut value = serde_json::to_value(clash).expect("clashes serialize");
    value["presses"] = json!(presses(&clash.keys));
    value
}

fn clashes_json(clashes: &[Clash]) -> Value {
    Value::Array(clashes.iter().map(clash_json).collect())
}

/// `check`'s answer: `{ ok, reason, clashes, shadows }`. `clashes` are the keys that block it,
/// `shadows` the places that take the key there (allowed); each with the `presses` of its key.
pub fn check_json(result: &Result<Vec<Clash>, Refusal>) -> String {
    match result {
        Ok(shadows) => {
            json!({ "ok": true, "reason": "", "clashes": [], "shadows": clashes_json(shadows) })
        }
        Err(refusal) => {
            let clashes = match refusal {
                Refusal::Clashes(clashes) => clashes_json(clashes),
                _ => json!([]),
            };
            json!({ "ok": false, "reason": refusal.code(), "clashes": clashes, "shadows": [] })
        }
    }
    .to_string()
}

/// `add`'s answer: `{ ok, removed: [{ action, keys }] }` (the keys of the person's own that a
/// replace took), or a refusal as `refusal_json` writes it.
pub fn add_json(result: &Result<Vec<Binding>, Refusal>) -> String {
    match result {
        Ok(removed) => {
            let removed: Vec<Value> = removed
                .iter()
                .map(|b| json!({ "action": b.action, "keys": b.keys.to_string(), "presses": b.keys.presses() }))
                .collect();
            json!({ "ok": true, "removed": removed }).to_string()
        }
        Err(refusal) => refusal_json(&Err(refusal.clone())),
    }
}

/// A key event's press: `{ kind: "key", keys, hint }`, `{ kind: "modifiers", hint }` or
/// `{ kind: "unknown" }`.
pub fn press_json(press: &Press) -> String {
    match press {
        Press::Key { keys, hint } => json!({ "kind": "key", "keys": keys, "hint": hint }),
        Press::ModifiersOnly { hint } => json!({ "kind": "modifiers", "hint": hint }),
        Press::Unknown => json!({ "kind": "unknown" }),
    }
    .to_string()
}

/// `{ ok }`, or `{ ok: false, reason, clashes }` with the clashes that refused it.
pub fn refusal_json(result: &Result<(), Refusal>) -> String {
    match result {
        Ok(()) => json!({ "ok": true }),
        Err(refusal) => {
            let clashes = match refusal {
                Refusal::Clashes(clashes) => clashes_json(clashes),
                _ => json!([]),
            };
            json!({ "ok": false, "reason": refusal.code(), "clashes": clashes })
        }
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::System;
    use crate::system::Os;

    #[test]
    fn lists_every_key_of_an_action() {
        let mut map = Keymap::new(System {
            os: Os::Linux,
            native_menu_bar: false,
        });
        map.add("compose.send", "Alt+S", false).unwrap();
        let table: Value = serde_json::from_str(&table_json(&map)).unwrap();
        let send = &table["actions"]["compose.send"];
        assert_eq!(
            send["keys"][0]["sequences"],
            json!(["Ctrl+Return", "Ctrl+Enter"])
        );
        assert_eq!(send["hints"], json!(["Ctrl Enter", "Alt S"]));
        assert_eq!(
            send["keys"][1],
            json!({ "keys": "Alt+S", "sequences": ["Alt+S"], "hint": "Alt S", "presses": ["Alt S"], "builtIn": false })
        );
        assert_eq!(send["steps"], json!(false));
        assert_eq!(
            table["actions"]["mail.goInbox"]["keys"][0]["sequences"],
            json!(["G, I"])
        );
        assert_eq!(table["actions"]["mail.goInbox"]["steps"], json!(true));
    }

    #[test]
    fn says_why_a_key_was_refused() {
        let mut map = Keymap::new(System {
            os: Os::Linux,
            native_menu_bar: false,
        });
        let answer: Value =
            serde_json::from_str(&add_json(&map.add("mail.star", "E", false))).unwrap();
        assert_eq!(answer["reason"], "clash");
        assert_eq!(answer["clashes"][0]["action"], "mail.archive");
        assert_eq!(answer["clashes"][0]["kind"], "conflict");
        assert_eq!(answer["clashes"][0]["builtIn"], true);
        assert_eq!(refusal_json(&Ok(())), r#"{"ok":true}"#);
    }

    fn linux() -> Keymap {
        Keymap::new(System {
            os: Os::Linux,
            native_menu_bar: false,
        })
    }

    #[test]
    fn a_check_lists_the_clashes_and_the_shadows() {
        let mut map = linux();
        map.add("mail.archive", "Y", false).unwrap();
        let answer: Value =
            serde_json::from_str(&check_json(&map.check("mail.delete", "Y"))).unwrap();
        assert_eq!(answer["ok"], false);
        assert_eq!(answer["clashes"][0]["action"], "mail.archive");
        assert_eq!(answer["clashes"][0]["builtIn"], false);
        assert_eq!(answer["clashes"][0]["presses"], json!(["Y"]));
        let answer: Value =
            serde_json::from_str(&check_json(&map.check("mail.star", "G"))).unwrap();
        assert_eq!(answer["clashes"][0]["kind"], "prefix");
        assert_eq!(answer["clashes"][0]["shorter"], true);
        let answer: Value =
            serde_json::from_str(&check_json(&map.check("compose.attach", "Ctrl+B"))).unwrap();
        assert_eq!(answer["ok"], true);
        assert_eq!(answer["shadows"][0]["action"], "editor.bold");
        assert_eq!(answer["shadows"][0]["narrower"], false);
    }

    #[test]
    fn an_add_lists_what_a_replace_took() {
        let mut map = linux();
        map.add("mail.archive", "Y", false).unwrap();
        let answer: Value =
            serde_json::from_str(&add_json(&map.add("mail.delete", "Y", true))).unwrap();
        assert_eq!(
            answer["removed"],
            json!([{ "action": "mail.archive", "keys": "Y", "presses": ["Y"] }])
        );
    }

    #[test]
    fn problems_carry_their_presses_and_clash() {
        let map = Keymap::load(
            System {
                os: Os::Linux,
                native_menu_bar: false,
            },
            "",
            r#"[{"action":"mail.star","keys":"G"},{"action":"mail.star","keys":"Ctrl+Nope"}]"#,
        );
        let table: Value = serde_json::from_str(&table_json(&map)).unwrap();
        let problems = &table["problems"];
        assert_eq!(problems[0]["presses"], json!(["G"]));
        assert_eq!(problems[0]["clash"]["kind"], "prefix");
        assert_eq!(problems[0]["clash"]["action"], "app.goMail");
        assert_eq!(problems[0]["clash"]["presses"], json!(["G", "M"]));
        assert_eq!(problems[1]["presses"], json!([]));
        assert_eq!(problems[1]["clash"], Value::Null);
    }

    #[test]
    fn names_the_presets_and_the_chosen_one() {
        let mut map = linux();
        let table: Value = serde_json::from_str(&table_json(&map)).unwrap();
        assert_eq!(table["preset"], "hyperbox");
        assert_eq!(
            table["presets"],
            json!([
                { "id": "hyperbox", "name": "Hyperbox" },
                { "id": "superhuman", "name": "Superhuman" },
                { "id": "gmail", "name": "Gmail" },
                { "id": "thunderbird", "name": "Thunderbird" },
            ])
        );
        assert_eq!(
            table["actions"]["compose.popOut"]["hints"][0],
            "Ctrl Shift Enter"
        );
        map.set_preset("superhuman");
        let table: Value = serde_json::from_str(&table_json(&map)).unwrap();
        assert_eq!(table["preset"], "superhuman");
        assert_eq!(
            table["actions"]["compose.popOut"]["hints"],
            json!(["Ctrl Shift P"])
        );
        assert_eq!(
            table["actions"]["compose.popOut"]["keys"][0]["builtIn"],
            true
        );
    }

    #[test]
    fn a_presets_clashes_carry_their_presses() {
        let mut map = linux();
        map.add("app.commandPalette", "Ctrl+Shift+P", false)
            .unwrap();
        let clashes: Value =
            serde_json::from_str(&problems_json(&map.preset_clashes("superhuman"))).unwrap();
        assert_eq!(clashes[0]["action"], "app.commandPalette");
        assert_eq!(clashes[0]["presses"], json!(["Ctrl Shift P"]));
        assert_eq!(clashes[0]["clash"]["action"], "compose.popOut");
        assert_eq!(clashes[0]["clash"]["presses"], json!(["Ctrl Shift P"]));
        assert_eq!(clashes[0]["aside"], true);
    }

    #[test]
    fn says_what_a_press_is() {
        let answer: Value =
            serde_json::from_str(&press_json(&crate::key::press_text(0x47, 0x0400_0000))).unwrap();
        assert_eq!(
            answer,
            json!({ "kind": "key", "keys": "Ctrl+G", "hint": "Ctrl G" })
        );
    }
}
