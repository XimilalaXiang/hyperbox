//! The keymap: each action's built-in keys and the person's own, the clash rules, and the saved
//! form of the person's keys.
//!
//! Rules:
//! - The preset (`Preset`) gives the built-in keys. A change of preset keeps the person's own keys;
//!   one that clashes with the new built-in keys is set aside, in `problems`.
//! - An action can have any number of keys. Built-in keys always stay; the person adds keys and
//!   removes only their own.
//! - Two keys clash where both actions work at the same time (`Scope::overlaps`):
//!   - the same presses at the same level: a **conflict**, Qt could run either;
//!   - one is a shorter start of the other (`G` and `G I`): a **conflict** too, the longer one
//!     can never finish;
//!   - the same presses at different levels: the narrower place **shadows** the wider one there
//!     (the editor's Ctrl K over the command palette's). Allowed, and listed.
//! - A key of the person's own may not take a reserved key (`RESERVED`) or a key the system takes
//!   (`Os::takes`), nor clash with a built-in key. It may replace a key of their own that it conflicts with.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::{ACTIONS, ActionDef, Platforms, RESERVED};
use crate::key::{Chord, Key, Mods, ParseError, Sequence};
use crate::presets::{PRESETS, Preset};
use crate::system::Os;

/// The most keys of their own a person can have; a saved file with more is cut there.
const MAX_OWN: usize = 512;
/// The largest saved text read.
const MAX_SAVED: usize = 64 * 1024;

/// The system the keymap is for: its own keys, the keys that type there, and whether it draws
/// the menu bar (some actions exist only there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct System {
    pub os: Os,
    pub native_menu_bar: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub action: &'static str,
    pub keys: Sequence,
    pub built_in: bool,
}

impl Binding {
    /// The saved form of a key of the person's own (`Saved`).
    fn to_saved(&self) -> Value {
        json!({ "action": self.action, "keys": self.keys.to_string() })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClashKind {
    /// Both would take the key: the new key cannot be added as it is.
    Conflict,
    /// One key is a shorter start of the other: the longer one could never finish.
    Prefix,
    /// The narrower place takes the key there (`narrower` says which one).
    Shadow,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clash {
    pub kind: ClashKind,
    /// The other action.
    pub action: &'static str,
    /// The other action's key, in portable text.
    pub keys: String,
    pub built_in: bool,
    /// For a shadow: the new key is the narrower one, and wins.
    pub narrower: bool,
    /// For a prefix: the new key is the shorter one, a start of the other.
    pub shorter: bool,
}

impl Clash {
    pub fn blocks(&self) -> bool {
        self.kind != ClashKind::Shadow
    }
}

/// Why a key was not added or removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownAction,
    Invalid(ParseError),
    Reserved,
    /// A key the system takes before the app (`Os::takes`).
    System,
    /// A key of two or more steps for an action that a control reads one press at a time.
    OneStepOnly,
    /// A key that types a character (`Os::types_text`) for an action that works only while the
    /// person types: the text would take it.
    TypesText,
    /// The action has this key already.
    Duplicate,
    /// A built-in key: it always stays.
    BuiltIn,
    /// The action has no such key of the person's own.
    NotFound,
    /// The key clashes, and the clashes listed cannot be replaced (or `replace` was not asked).
    Clashes(Vec<Clash>),
    TooMany,
}

impl Refusal {
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::UnknownAction => "unknown_action",
            Refusal::Invalid(error) => error.code(),
            Refusal::Reserved => "reserved",
            Refusal::System => "system",
            Refusal::OneStepOnly => "one_step_only",
            Refusal::TypesText => "types_text",
            Refusal::Duplicate => "duplicate",
            Refusal::BuiltIn => "built_in",
            Refusal::NotFound => "not_found",
            Refusal::Clashes(_) => "clash",
            Refusal::TooMany => "too_many",
        }
    }
}

/// A saved entry that was not used, and why.
///
/// `reason` is a refusal's code, or one of the load's own: `duplicate_built_in` (the action now has
/// the key built in, whatever the preset), `unreadable` (an entry that is not `{ action, keys }`),
/// `saved_unreadable` (the whole saved text is not a JSON list) and `saved_too_long` (the whole
/// saved text is longer than this version reads).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Its place in the saved list, from 0.
    pub index: usize,
    pub action: String,
    pub keys: String,
    pub reason: &'static str,
    /// For a clash: the first key that blocks it.
    pub clash: Option<Clash>,
    /// Set aside: a built-in key of this preset blocks it, and it works in another preset.
    pub aside: bool,
}

/// One saved key: the saved form is a JSON list of these, in the order they were added.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Saved {
    action: String,
    keys: String,
}

#[derive(Clone, Debug)]
pub struct Keymap {
    system: System,
    preset: &'static Preset,
    /// The preset as the app saves it: empty for a person who chose none, and the text of a
    /// newer version's preset until the person switches to another one.
    saved_preset: String,
    built_in: Vec<Binding>,
    own: Vec<Binding>,
    /// Keys of the person's own that this preset gives to the same action: they work, as built-in
    /// keys. Saved, for a preset that does not have them.
    covered: Vec<Binding>,
    problems: Vec<Problem>,
    /// The saved entries that did not load (an action of a newer version, a key a new built-in
    /// key took): saved again as they were, so a later version or a change can use them.
    kept: Vec<Value>,
}

impl Keymap {
    /// The built-in keys only, of the default preset.
    pub fn new(system: System) -> Keymap {
        Keymap::of_preset(system, Preset::or_default(""))
    }

    fn of_preset(system: System, preset: &'static Preset) -> Keymap {
        let built_in = actions(system)
            .flat_map(|def| {
                preset.keys_of(def).iter().map(|text| Binding {
                    action: def.id,
                    keys: Sequence::parse(text).expect("a built-in key parses"),
                    built_in: true,
                })
            })
            .collect();
        Keymap {
            system,
            preset,
            saved_preset: String::new(),
            built_in,
            own: Vec::new(),
            covered: Vec::new(),
            problems: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// The built-in keys of the saved preset (the default for none, or for one this version does
    /// not have) and the person's saved keys. An entry that is not valid any more (an action that
    /// went, a key that a new built-in key now takes, a text that is no key) is left out and
    /// listed in `problems`, and saved again as it was; the others work.
    pub fn load(system: System, preset: &str, saved: &str) -> Keymap {
        let mut map = Keymap::of_preset(system, Preset::or_default(preset));
        map.saved_preset = preset.to_owned();
        if saved.trim().is_empty() {
            return map;
        }
        let entries = if saved.len() > MAX_SAVED {
            Err("saved_too_long")
        } else {
            serde_json::from_str::<Vec<Value>>(saved).map_err(|_| "saved_unreadable")
        };
        match entries {
            Ok(entries) => {
                for (index, value) in entries.into_iter().enumerate() {
                    map.load_entry(index, value);
                }
            }
            Err(reason) => {
                // Kept whole, as one entry, so a change of a key never writes over it.
                map.problems.push(Problem {
                    index: 0,
                    action: String::new(),
                    keys: String::new(),
                    reason,
                    clash: None,
                    aside: false,
                });
                map.kept.push(json!({ "unreadable": saved }));
            }
        }
        map
    }

    /// Adds one saved entry, or keeps it with its problem.
    fn load_entry(&mut self, index: usize, value: Value) {
        let Ok(entry) = serde_json::from_value::<Saved>(value.clone()) else {
            self.problems.push(Problem {
                index,
                action: String::new(),
                keys: String::new(),
                reason: "unreadable",
                clash: None,
                aside: false,
            });
            self.kept.push(value);
            return;
        };
        if let Err(refusal) = self.add(&entry.action, &entry.keys, false) {
            if refusal == Refusal::Duplicate
                && let Some(key) = self.key_of_this_preset(&entry.action, &entry.keys)
            {
                self.covered.push(key);
                return;
            }
            let reason = match refusal {
                Refusal::Duplicate if self.has_built_in(&entry.action, &entry.keys) => {
                    "duplicate_built_in"
                }
                _ => refusal.code(),
            };
            let clash = match refusal {
                Refusal::Clashes(clashes) => clashes.into_iter().next(),
                _ => None,
            };
            let aside = clash.as_ref().is_some_and(|c| c.built_in)
                && self.works_in_another_preset(&entry.action, &entry.keys);
            self.problems.push(Problem {
                index,
                action: entry.action,
                keys: entry.keys,
                reason,
                clash,
                aside,
            });
            self.kept.push(value);
        }
    }

    pub fn preset(&self) -> &'static Preset {
        self.preset
    }

    /// The chosen preset as the app saves it: empty for a person who chose none.
    pub fn saved_preset(&self) -> &str {
        &self.saved_preset
    }

    /// Takes the built-in keys of the preset `id`. The person's own keys stay: the ones that
    /// clash with them are set aside in `problems`, and the ones set aside before that are free
    /// now work again. False when nothing changed, as for a preset this version does not have.
    pub fn set_preset(&mut self, id: &str) -> bool {
        let Some(preset) = Preset::find(id) else {
            return false;
        };
        if self.saved_preset == id {
            return false;
        }
        *self = self.with_preset(preset);
        // Their places in the saved form of now: the working keys go first there (`saved`).
        for (place, problem) in self.problems.iter_mut().enumerate() {
            problem.index = self.own.len() + self.covered.len() + place;
        }
        true
    }

    /// The keys of the person's own that work now and that the preset `id` would set aside. A key
    /// that the preset gives to the same action keeps working, so it is not one.
    pub fn preset_clashes(&self, id: &str) -> Vec<Problem> {
        let Some(preset) = Preset::find(id) else {
            return Vec::new();
        };
        let mut problems = self.with_preset(preset).problems;
        problems.retain(|p| p.index < self.own.len() + self.covered.len());
        problems
    }

    /// This map with the built-in keys of another preset. The working keys load first, so one that
    /// was set aside never takes the place of one that works.
    fn with_preset(&self, preset: &'static Preset) -> Keymap {
        let mut map = Keymap::of_preset(self.system, preset);
        map.saved_preset = preset.id.to_owned();
        let working = self.own.iter().chain(&self.covered);
        for (index, own) in working.enumerate() {
            map.load_entry(index, own.to_saved());
        }
        let first = self.own.len() + self.covered.len();
        let aside = self.problems.iter().zip(&self.kept);
        for (index, (problem, value)) in (first..).zip(aside) {
            if matches!(problem.reason, "saved_unreadable" | "saved_too_long") {
                map.problems.push(problem.clone());
                map.kept.push(value.clone());
            } else {
                map.load_entry(index, value.clone());
            }
        }
        map
    }

    /// The saved form of the person's own keys.
    pub fn saved(&self) -> String {
        let own = self.own.iter().chain(&self.covered).map(Binding::to_saved);
        let entries: Vec<Value> = own.chain(self.kept.iter().cloned()).collect();
        if entries.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&entries).expect("JSON values serialize")
        }
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn actions(&self) -> impl Iterator<Item = &'static ActionDef> {
        actions(self.system)
    }

    /// Every key, the built-in ones first, each in the order it was added.
    pub fn bindings(&self) -> impl Iterator<Item = &Binding> {
        self.built_in.iter().chain(&self.own)
    }

    /// One action's keys, the built-in ones first.
    pub fn keys_of<'a>(&'a self, action: &'a str) -> impl Iterator<Item = &'a Binding> {
        self.bindings().filter(move |b| b.action == action)
    }

    /// What `keys` would clash with if `action` had it, the worst first.
    pub fn clashes(&self, action: &str, keys: &Sequence) -> Vec<Clash> {
        let Some(def) = self.def(action) else {
            return Vec::new();
        };
        let mut found: Vec<Clash> = self
            .bindings()
            .filter(|b| b.action != action)
            .filter_map(|b| clash(def, keys, self.def(b.action)?, b))
            .collect();
        found.sort_by_key(|c| (c.kind, !c.built_in));
        found
    }

    /// Every clash between two keys in the map, each pair once (a shadow too). The built-in keys
    /// have no conflicts; the person's keys may have, when a later built-in key took one.
    pub fn all_clashes(&self) -> Vec<(Binding, Clash)> {
        let all: Vec<&Binding> = self.bindings().collect();
        let mut found = Vec::new();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                if a.action == b.action {
                    continue;
                }
                let (Some(da), Some(db)) = (self.def(a.action), self.def(b.action)) else {
                    continue;
                };
                if let Some(c) = clash(da, &a.keys, db, b) {
                    found.push(((*a).clone(), c));
                }
            }
        }
        found
    }

    /// What `add` would answer, with no change: every rule of `add`, in its order. `Ok` holds the
    /// shadows the key would make (allowed, for a note); `Err(Clashes)` every key that blocks it,
    /// built-in and the person's own, so a caller can offer to replace the person's own.
    pub fn check(&self, action: &str, text: &str) -> Result<Vec<Clash>, Refusal> {
        let def = self.def(action).ok_or(Refusal::UnknownAction)?;
        let keys = Sequence::parse(text).map_err(Refusal::Invalid)?;
        if is_reserved(&keys) {
            return Err(Refusal::Reserved);
        }
        if self.system.os.takes(&keys) {
            return Err(Refusal::System);
        }
        if keys.chords().len() > 1 && !def.scopes.iter().all(|s| s.takes_steps()) {
            return Err(Refusal::OneStepOnly);
        }
        if self.system.os.types_text(keys.chords()[0]) && def.scopes.iter().all(|s| s.types_text())
        {
            return Err(Refusal::TypesText);
        }
        if self.keys_of(action).any(|b| b.keys.same_press(&keys)) {
            return Err(Refusal::Duplicate);
        }
        // A shorter start of another key of the same action: the longer key could never finish.
        let own_prefix: Vec<Clash> = self
            .keys_of(action)
            .filter(|b| b.keys.is_prefix_of(&keys) || keys.is_prefix_of(&b.keys))
            .map(|b| Clash {
                kind: ClashKind::Prefix,
                action: def.id,
                keys: b.keys.to_string(),
                built_in: b.built_in,
                narrower: false,
                shorter: keys.is_prefix_of(&b.keys),
            })
            .collect();
        if !own_prefix.is_empty() {
            return Err(Refusal::Clashes(own_prefix));
        }
        if self.own.len() >= MAX_OWN {
            return Err(Refusal::TooMany);
        }
        let (blocking, shadows): (Vec<Clash>, Vec<Clash>) = self
            .clashes(action, &keys)
            .into_iter()
            .partition(Clash::blocks);
        if blocking.is_empty() {
            Ok(shadows)
        } else {
            Err(Refusal::Clashes(blocking))
        }
    }

    /// Gives `action` a key of the person's own. With `replace`, the keys of the person's own that
    /// block it go, and the answer lists them; a blocking built-in key, or another key of the same
    /// action, always refuses.
    pub fn add(
        &mut self,
        action: &str,
        text: &str,
        replace: bool,
    ) -> Result<Vec<Binding>, Refusal> {
        let blocking = match self.check(action, text) {
            Ok(_) => Vec::new(),
            Err(Refusal::Clashes(clashes))
                if replace && clashes.iter().all(|c| !c.built_in && c.action != action) =>
            {
                clashes
            }
            Err(refusal) => return Err(refusal),
        };
        let def = self.def(action).ok_or(Refusal::UnknownAction)?;
        let keys = Sequence::parse(text).map_err(Refusal::Invalid)?;
        let (removed, own): (Vec<Binding>, Vec<Binding>) =
            std::mem::take(&mut self.own).into_iter().partition(|b| {
                blocking
                    .iter()
                    .any(|c| c.action == b.action && c.keys == b.keys.to_string())
            });
        self.own = own;
        self.own.push(Binding {
            action: def.id,
            keys,
            built_in: false,
        });
        Ok(removed)
    }

    /// `action` has a one-step key that is the press of a key event (Qt's key code and modifier
    /// flags). For the controls that read keys themselves, one press at a time.
    pub fn matches(&self, action: &str, code: i32, modifiers: i32) -> bool {
        let Some(chord) = Chord::from_qt(code, modifiers) else {
            return false;
        };
        let pressed = |chord: Chord| {
            let press = Sequence::single(chord);
            self.keys_of(action).any(|b| b.keys.same_press(&press))
        };
        // A digit or a symbol that the layout types with Shift (Ctrl 0 on AZERTY is Ctrl Shift
        // à): Qt's shortcuts try it without Shift too, so a control does the same.
        pressed(chord)
            || (chord.mods.contains(Mods::SHIFT)
                && !matches!(chord.key, Key::Char(c) if c.is_ascii_alphabetic())
                && matches!(chord.key, Key::Char(_))
                && pressed(Chord {
                    mods: chord.mods.without(Mods::SHIFT),
                    ..chord
                }))
    }

    /// Takes a key of the person's own from `action`.
    pub fn remove(&mut self, action: &str, text: &str) -> Result<(), Refusal> {
        self.def(action).ok_or(Refusal::UnknownAction)?;
        let keys = Sequence::parse(text).map_err(Refusal::Invalid)?;
        if self
            .built_in
            .iter()
            .any(|b| b.action == action && b.keys.same_press(&keys))
        {
            return Err(Refusal::BuiltIn);
        }
        let before = self.own.len();
        self.own
            .retain(|b| !(b.action == action && b.keys.same_press(&keys)));
        if self.own.len() == before {
            Err(Refusal::NotFound)
        } else {
            Ok(())
        }
    }

    /// Takes every key of the person's own from `action`: its built-in keys stay. Its saved
    /// entries that did not load go too, each with its problem: both are found by the saved
    /// entry's action text, so the two lists stay in step.
    pub fn reset(&mut self, action: &str) {
        self.own.retain(|b| b.action != action);
        self.covered.retain(|b| b.action != action);
        let (problems, kept): (Vec<Problem>, Vec<Value>) = std::mem::take(&mut self.problems)
            .into_iter()
            .zip(std::mem::take(&mut self.kept))
            .filter(|(_, k)| k.get("action").and_then(Value::as_str) != Some(action))
            .unzip();
        self.problems = problems;
        self.kept = kept;
    }

    /// Takes the problem at `position` in `problems()` (not its `index`) and its saved entry: the
    /// entry is not saved again. Gives both back for `restore_problem`.
    pub fn remove_problem(&mut self, position: usize) -> Option<(Problem, Value)> {
        if position >= self.problems.len() {
            return None;
        }
        Some((self.problems.remove(position), self.kept.remove(position)))
    }

    /// Puts back what `remove_problem` took, at the same place.
    pub fn restore_problem(&mut self, position: usize, problem: Problem, kept: Value) {
        let at = position.min(self.problems.len());
        self.problems.insert(at, problem);
        self.kept.insert(at, kept);
    }

    /// Takes every saved entry that did not load; the person's working keys stay.
    pub fn clear_problems(&mut self) {
        self.problems.clear();
        self.kept.clear();
    }

    /// Takes every key of the person's own.
    pub fn reset_all(&mut self) {
        self.own.clear();
        self.covered.clear();
        self.kept.clear();
        self.problems.clear();
    }

    fn def(&self, action: &str) -> Option<&'static ActionDef> {
        self.actions().find(|d| d.id == action)
    }

    fn has_built_in(&self, action: &str, text: &str) -> bool {
        Sequence::parse(text).is_ok_and(|keys| {
            self.built_in
                .iter()
                .any(|b| b.action == action && b.keys.same_press(&keys))
        })
    }

    /// A saved key as one of the person's own, when this preset has it built in for `action` and
    /// another preset does not. `None` for a key saved two times.
    fn key_of_this_preset(&self, action: &str, text: &str) -> Option<Binding> {
        let def = self.def(action)?;
        let keys = Sequence::parse(text).ok()?;
        let has = |preset: &Preset| {
            preset
                .keys_of(def)
                .iter()
                .any(|k| Sequence::parse(k).is_ok_and(|k| k.same_press(&keys)))
        };
        let saved_before = self
            .covered
            .iter()
            .any(|b| b.action == action && b.keys.same_press(&keys));
        (has(self.preset) && !PRESETS.iter().all(has) && !saved_before).then_some(Binding {
            action: def.id,
            keys,
            built_in: false,
        })
    }

    fn works_in_another_preset(&self, action: &str, text: &str) -> bool {
        PRESETS.iter().filter(|p| p.id != self.preset.id).any(|p| {
            Keymap::of_preset(self.system, p)
                .check(action, text)
                .is_ok()
        })
    }
}

fn actions(system: System) -> impl Iterator<Item = &'static ActionDef> {
    ACTIONS
        .iter()
        .filter(move |d| d.platforms == Platforms::All || system.native_menu_bar)
}

/// A key the person may not give an action.
pub fn is_reserved(keys: &Sequence) -> bool {
    RESERVED.iter().any(|r| {
        Sequence::parse(r)
            .expect("a reserved key parses")
            .same_press(keys)
    })
}

/// How `keys` of `def` clashes with `other`, if it does: the worst kind over the places where
/// both work.
fn clash(
    def: &ActionDef,
    keys: &Sequence,
    other_def: &ActionDef,
    other: &Binding,
) -> Option<Clash> {
    let same = keys.same_press(&other.keys);
    let prefix = keys.is_prefix_of(&other.keys) || other.keys.is_prefix_of(keys);
    if !same && !prefix {
        return None;
    }
    let shorter = keys.is_prefix_of(&other.keys);
    let mut worst: Option<(ClashKind, bool)> = None;
    for a in def.scopes {
        for b in other_def.scopes {
            if !a.overlaps(*b) {
                continue;
            }
            let found = if prefix {
                (ClashKind::Prefix, false)
            } else {
                // The narrower place takes the key only where its control reads its keys itself
                // and claims them first (`Scope::claims_keys`); two Qt shortcuts on one key make
                // Qt run neither.
                let (narrow, wide) = if a.level() >= b.level() {
                    (a, b)
                } else {
                    (b, a)
                };
                if narrow.level() > wide.level() && narrow.claims_keys() {
                    (ClashKind::Shadow, a.level() > b.level())
                } else {
                    (ClashKind::Conflict, false)
                }
            };
            if worst.is_none_or(|w| found.0 < w.0) {
                worst = Some(found);
            }
        }
    }
    let (kind, narrower) = worst?;
    Some(Clash {
        kind,
        action: other.action,
        keys: other.keys.to_string(),
        built_in: other.built_in,
        narrower,
        shorter,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINUX: System = System {
        os: Os::Linux,
        native_menu_bar: false,
    };
    const MAC: System = System {
        os: Os::MacOs,
        native_menu_bar: true,
    };
    const WINDOWS: System = System {
        os: Os::Windows,
        native_menu_bar: false,
    };

    fn keys(map: &Keymap, action: &str) -> Vec<String> {
        map.keys_of(action).map(|b| b.keys.to_string()).collect()
    }

    #[test]
    fn built_in_keys_parse_and_never_conflict() {
        for system in [LINUX, MAC, WINDOWS] {
            let map = Keymap::new(system);
            let blocking: Vec<_> = map
                .all_clashes()
                .into_iter()
                .filter(|(_, c)| c.blocks())
                .collect();
            assert!(blocking.is_empty(), "built-in conflicts: {blocking:#?}");
        }
    }

    #[test]
    fn built_in_keys_follow_the_rules_of_ones_own() {
        // A built-in key passes every check a key of the person's own must pass, except that it
        // may use a reserved key.
        for os in [Os::Linux, Os::MacOs, Os::Windows] {
            for def in ACTIONS {
                for text in def.keys {
                    let keys = Sequence::parse(text).unwrap();
                    let steps =
                        keys.chords().len() == 1 || def.scopes.iter().all(|s| s.takes_steps());
                    assert!(
                        steps,
                        "{} {text}: more than one step where a control reads keys",
                        def.id
                    );
                    let typed = os.types_text(keys.chords()[0])
                        && def.scopes.iter().all(|s| s.types_text());
                    assert!(!typed, "{os:?} {} {text}: the text would take it", def.id);
                    assert!(
                        !os.takes(&keys),
                        "{os:?} {} {text}: the system takes it",
                        def.id
                    );
                }
            }
        }
    }

    #[test]
    fn action_ids_are_unique_and_named_by_area() {
        let mut ids: Vec<&str> = ACTIONS.iter().map(|d| d.id).collect();
        ids.sort();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count, "an id is twice in the table");
        for id in ids {
            let (area, name) = id.split_once('.').expect("<area>.<action>");
            assert!(
                !area.is_empty() && !name.is_empty() && !name.contains('.'),
                "{id}"
            );
        }
    }

    #[test]
    fn menu_bar_actions_exist_only_with_the_native_menu_bar() {
        assert!(
            Keymap::new(LINUX)
                .keys_of("app.newMessage")
                .next()
                .is_none()
        );
        assert_eq!(keys(&Keymap::new(MAC), "app.newMessage"), ["Ctrl+N"]);
    }

    #[test]
    fn an_action_takes_several_keys_and_built_in_keys_stay() {
        let mut map = Keymap::new(LINUX);
        assert_eq!(keys(&map, "mail.delete"), ["#", "Del"]);
        map.add("mail.archive", "Y", false).unwrap();
        map.add("mail.archive", "Ctrl+Shift+E", false).unwrap();
        assert_eq!(keys(&map, "mail.archive"), ["E", "Y", "Ctrl+Shift+E"]);
        assert_eq!(map.remove("mail.archive", "E"), Err(Refusal::BuiltIn));
        map.remove("mail.archive", "y").unwrap();
        assert_eq!(map.remove("mail.archive", "Y"), Err(Refusal::NotFound));
        map.reset("mail.archive");
        assert_eq!(keys(&map, "mail.archive"), ["E"]);
    }

    #[test]
    fn refuses_bad_keys() {
        let mut map = Keymap::new(LINUX);
        assert_eq!(
            map.add("mail.nothing", "Y", false),
            Err(Refusal::UnknownAction)
        );
        assert_eq!(
            map.add("mail.archive", "Ctrl+", false),
            Err(Refusal::Invalid(ParseError::NoKey))
        );
        assert_eq!(
            map.add("mail.archive", "Escape", false),
            Err(Refusal::Reserved)
        );
        assert_eq!(
            map.add("mail.archive", "Ctrl+C", false),
            Err(Refusal::Reserved)
        );
        assert_eq!(map.add("mail.archive", "e", false), Err(Refusal::Duplicate));
        map.add("mail.archive", "Y", false).unwrap();
        assert_eq!(map.add("mail.archive", "Y", false), Err(Refusal::Duplicate));
        // Where the person types, a key that types a character would go into the text.
        assert_eq!(map.add("editor.bold", "B", false), Err(Refusal::TypesText));
        assert_eq!(
            map.add("compose.send", "Shift+S", false),
            Err(Refusal::TypesText)
        );
        map.add("compose.send", "Alt+S", false).unwrap();
        // Undo works in Mail too, where no text has the focus.
        map.add("app.undo", "Shift+Z", false).unwrap();
        // The editor reads one press at a time.
        assert_eq!(
            map.add("editor.bold", "G,B", false),
            Err(Refusal::OneStepOnly)
        );
        map.add("mail.archive", "G,E", false).unwrap();
    }

    #[test]
    fn refuses_the_systems_keys() {
        // Command Shift Q logs out on macOS; elsewhere it is free.
        let mut mac = Keymap::new(MAC);
        assert_eq!(
            mac.add("app.quit", "Ctrl+Shift+Q", false),
            Err(Refusal::System)
        );
        Keymap::new(LINUX)
            .add("app.quit", "Ctrl+Shift+Q", false)
            .unwrap();
        // Super is the desktop's on Linux; on macOS `Meta` is Control, the app's.
        assert_eq!(
            Keymap::new(LINUX).add("mail.archive", "Meta+E", false),
            Err(Refusal::System)
        );
        mac.add("mail.archive", "Meta+E", false).unwrap();
        // Option types a character on macOS: Option S is "ß" in a composer.
        assert_eq!(
            mac.add("compose.send", "Alt+S", false),
            Err(Refusal::TypesText)
        );
        mac.add("mail.archive", "Alt+E", false).unwrap();
        mac.add("compose.send", "Ctrl+Alt+S", false).unwrap();
        // A key saved on Linux that macOS takes stays saved there, unused.
        let saved = r#"[{"action":"app.quit","keys":"Ctrl+Shift+Q"}]"#;
        let loaded = Keymap::load(MAC, "", saved);
        assert_eq!(loaded.problems()[0].reason, "system");
        assert_eq!(loaded.saved(), saved);
    }

    #[test]
    fn matches_key_events() {
        const CTRL: i32 = 0x0400_0000;
        const SHIFT: i32 = 0x0200_0000;
        let mut map = Keymap::new(LINUX);
        assert!(map.matches("editor.bold", 0x42, CTRL));
        assert!(!map.matches("editor.bold", 0x42, CTRL | SHIFT));
        assert!(map.matches("editor.numberedList", 0x26, CTRL | SHIFT));
        assert!(map.matches("compose.send", 0x0100_0005, CTRL));
        assert!(!map.matches("mail.goInbox", 0x47, 0));
        map.add("editor.bold", "Alt+B", false).unwrap();
        assert!(map.matches("editor.bold", 0x42, 0x0800_0000));
        // A digit typed with Shift matches its key without Shift; a letter does not.
        assert!(map.matches("view.zoomReset", 0x30, CTRL | SHIFT));
        assert!(!map.matches("mail.archive", 0x45, SHIFT));
    }

    #[test]
    fn a_built_in_key_is_never_taken() {
        let mut map = Keymap::new(LINUX);
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "E", true) else {
            panic!()
        };
        assert_eq!(clashes[0].kind, ClashKind::Conflict);
        assert_eq!(clashes[0].action, "mail.archive");
        assert!(clashes[0].built_in);
        assert_eq!(keys(&map, "mail.star"), ["S"]);
    }

    #[test]
    fn a_key_of_ones_own_is_replaced_only_when_asked() {
        let mut map = Keymap::new(LINUX);
        map.add("mail.archive", "Y", false).unwrap();
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "Y", false) else {
            panic!()
        };
        assert_eq!(
            (clashes[0].action, clashes[0].built_in),
            ("mail.archive", false)
        );
        map.add("mail.star", "Y", true).unwrap();
        assert_eq!(keys(&map, "mail.archive"), ["E"]);
        assert_eq!(keys(&map, "mail.star"), ["S", "Y"]);
    }

    #[test]
    fn places_that_never_work_together_share_keys() {
        let mut map = Keymap::new(LINUX);
        // Mail's E archives, the calendar's E edits an event.
        assert!(
            map.clashes("calendar.editEvent", &Sequence::parse("E").unwrap())
                .is_empty()
        );
        // A mail-only key may take a calendar key.
        map.add("mail.goInbox", "N", false).unwrap();
        // A key for both workspaces clashes with each.
        let Err(Refusal::Clashes(clashes)) = map.add("workspace.search", "N", false) else {
            panic!()
        };
        let mut actions: Vec<_> = clashes.iter().map(|c| c.action).collect();
        actions.sort();
        assert_eq!(actions, ["calendar.newEvent", "mail.goInbox"]);
    }

    #[test]
    fn a_narrower_place_shadows_a_wider_one() {
        let map = Keymap::new(LINUX);
        let clashes = map.clashes("editor.link", &Sequence::parse("Ctrl+K").unwrap());
        assert_eq!(clashes.len(), 1);
        assert_eq!(
            (clashes[0].kind, clashes[0].narrower),
            (ClashKind::Shadow, true)
        );
        let clashes = map.clashes("app.commandPalette", &Sequence::parse("Ctrl+K").unwrap());
        assert_eq!(
            (clashes[0].kind, clashes[0].narrower),
            (ClashKind::Shadow, false)
        );
        // A shadow does not block.
        let mut map = map;
        map.add("app.settings", "Ctrl+B", false).unwrap();
    }

    #[test]
    fn two_shortcuts_on_one_key_conflict_even_at_different_levels() {
        // A composer key is a Qt shortcut as the palette's is: Qt would run neither.
        let map = Keymap::new(LINUX);
        let clashes = map.clashes("compose.send", &Sequence::parse("Ctrl+K").unwrap());
        assert_eq!(clashes[0].kind, ClashKind::Conflict);
        // An attachment claims its keys first: it shadows the mail's.
        let clashes = map.clashes("attachment.save", &Sequence::parse("S").unwrap());
        assert_eq!(
            (clashes[0].kind, clashes[0].narrower),
            (ClashKind::Shadow, true)
        );
        // The event card and its booking panel show together.
        let clashes = map.clashes(
            "calendar.editEvent",
            &Sequence::parse("Ctrl+Enter").unwrap(),
        );
        assert_eq!(clashes[0].action, "booking.confirm");
    }

    #[test]
    fn a_shorter_start_conflicts() {
        let mut map = Keymap::new(LINUX);
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "G", false) else {
            panic!()
        };
        assert!(clashes.iter().all(|c| c.kind == ClashKind::Prefix));
        assert!(clashes.iter().any(|c| c.action == "mail.goInbox"));
        assert!(clashes.iter().any(|c| c.action == "app.goMail"));
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "E,X", false) else {
            panic!()
        };
        assert_eq!(clashes[0].action, "mail.archive");
        map.add("mail.star", "G,G", false).unwrap();
        // Nor against another key of the same action.
        map.add("mail.star", "Q,W", false).unwrap();
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "Q", false) else {
            panic!()
        };
        assert_eq!(
            (clashes[0].kind, clashes[0].action),
            (ClashKind::Prefix, "mail.star")
        );
    }

    #[test]
    fn the_same_press_written_two_ways_clashes() {
        let mut map = Keymap::new(LINUX);
        let Err(Refusal::Clashes(clashes)) = map.add("mail.star", "Shift+/", false) else {
            panic!()
        };
        assert_eq!(clashes[0].action, "workspace.shortcuts");
        let Err(Refusal::Clashes(_)) = map.add("mail.star", "Shift+3", false) else {
            panic!()
        };
    }

    #[test]
    fn saves_and_loads_ones_own_keys() {
        let mut map = Keymap::new(LINUX);
        assert_eq!(map.saved(), "");
        map.add("mail.archive", "y", false).unwrap();
        map.add("calendar.today", "ctrl+t", false).unwrap();
        let saved = map.saved();
        assert_eq!(
            saved,
            r#"[{"action":"mail.archive","keys":"Y"},{"action":"calendar.today","keys":"Ctrl+T"}]"#
        );
        let loaded = Keymap::load(LINUX, "", &saved);
        assert!(loaded.problems().is_empty());
        assert_eq!(keys(&loaded, "mail.archive"), ["E", "Y"]);
        assert_eq!(loaded.saved(), saved);
    }

    #[test]
    fn a_load_keeps_the_good_entries_and_lists_the_others() {
        let saved = r#"[
            {"action":"mail.archive","keys":"Y"},
            {"action":"mail.gone","keys":"Q"},
            {"action":"mail.star","keys":"E"},
            {"action":"mail.star","keys":"Y"},
            {"action":"mail.star","keys":"Ctrl+Nope"},
            {"action":"mail.star","keys":"Esc"},
            {"keys":"Q"},
            42,
            {"action":"mail.star","keys":"Q","extra":true}
        ]"#;
        let map = Keymap::load(LINUX, "", saved);
        let reasons: Vec<_> = map.problems().iter().map(|p| (p.index, p.reason)).collect();
        assert_eq!(
            reasons,
            [
                (1, "unknown_action"),
                (2, "clash"),
                (3, "clash"),
                (4, "unknown_key"),
                (5, "reserved"),
                (6, "unreadable"),
                (7, "unreadable")
            ]
        );
        assert_eq!(keys(&map, "mail.archive"), ["E", "Y"]);
        assert_eq!(keys(&map, "mail.star"), ["S", "Q"]);
        // The saved form keeps the working keys first, then every readable entry that did not
        // load, as it was: a later version, or a key freed later, may use it.
        assert_eq!(
            map.saved(),
            concat!(
                r#"[{"action":"mail.archive","keys":"Y"},{"action":"mail.star","keys":"Q"},"#,
                r#"{"action":"mail.gone","keys":"Q"},{"action":"mail.star","keys":"E"},"#,
                r#"{"action":"mail.star","keys":"Y"},{"action":"mail.star","keys":"Ctrl+Nope"},"#,
                r#"{"action":"mail.star","keys":"Esc"},{"keys":"Q"},42]"#
            )
        );
        // A reset of the action drops its entries that did not load.
        let mut map = map;
        map.reset("mail.star");
        assert_eq!(
            map.saved(),
            r#"[{"action":"mail.archive","keys":"Y"},{"action":"mail.gone","keys":"Q"},{"keys":"Q"},42]"#
        );
        assert!(map.problems().iter().all(|p| p.action != "mail.star"));
    }

    #[test]
    fn an_unreadable_text_is_kept_through_a_change() {
        let mut map = Keymap::load(LINUX, "", "[{ not json");
        assert_eq!(map.problems()[0].reason, "saved_unreadable");
        map.add("mail.archive", "Y", false).unwrap();
        let saved = map.saved();
        assert_eq!(
            saved,
            r#"[{"action":"mail.archive","keys":"Y"},{"unreadable":"[{ not json"}]"#
        );
        // It stays through every later load and change, until a reset of all.
        let mut again = Keymap::load(LINUX, "", &saved);
        assert_eq!(keys(&again, "mail.archive"), ["E", "Y"]);
        assert_eq!(again.saved(), saved);
        again.reset_all();
        assert_eq!(again.saved(), "");
    }

    #[test]
    fn a_saved_key_a_new_built_in_took_comes_back_when_freed() {
        // Saved when Y was free; then mail.archive got Y of its own. Y stays saved for star.
        let saved = r#"[{"action":"mail.archive","keys":"Y"},{"action":"mail.star","keys":"Y"}]"#;
        let mut map = Keymap::load(LINUX, "", saved);
        assert_eq!(keys(&map, "mail.star"), ["S"]);
        map.remove("mail.archive", "Y").unwrap();
        let again = Keymap::load(LINUX, "", &map.saved());
        assert_eq!(keys(&again, "mail.star"), ["S", "Y"]);
    }

    #[test]
    fn a_load_never_panics_on_any_text() {
        let samples = [
            "",
            " ",
            "null",
            "{}",
            "[]",
            "[null]",
            "[[]]",
            "\"x\"",
            "[{\"action\":1,\"keys\":2}]",
            "[{\"action\":\"mail.archive\",\"keys\":\"\"}]",
            "[{\"action\":\"mail.archive\",\"keys\":\",,,,,,\"}]",
            "[{\"action\":\"mail.archive\",\"keys\":\"+++++\"}]",
            "[{\"action\":\"mail.archive\",\"keys\":\"Ctrl+Ctrl+Ctrl\"}]",
            "[{\"action\":\"mail.archive\",\"keys\":\"\u{0}\"}]",
            "[{\"action\":\"mail.archive\",\"keys\":\"F99999999999\"}]",
            "[",
            "[{",
            "\u{feff}[]",
        ];
        for sample in samples {
            let map = Keymap::load(LINUX, "", sample);
            assert_eq!(
                map.bindings().filter(|b| b.built_in).count(),
                Keymap::new(LINUX).bindings().count()
            );
        }
        // A pseudo-random walk over the characters keys are made of.
        let alphabet: Vec<char> = "+,Ctrl Shift Alt Meta GKE1#?/=-Enter Esc F6 Page"
            .chars()
            .collect();
        let mut state = 0x2545_f491_u32;
        for _ in 0..2000 {
            let mut text = String::new();
            for _ in 0..(state % 24) {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                text.push(alphabet[state as usize % alphabet.len()]);
            }
            let saved = serde_json::to_string(&[Saved {
                action: "mail.archive".into(),
                keys: text.clone(),
            }])
            .unwrap();
            let map = Keymap::load(LINUX, "", &saved);
            // Whatever it read, it writes back in a form that reads the same.
            let again = Keymap::load(LINUX, "", &map.saved());
            assert_eq!(
                keys(&again, "mail.archive"),
                keys(&map, "mail.archive"),
                "{text:?}"
            );
        }
        let long = format!(
            "[{}]",
            vec![r#"{"action":"mail.archive","keys":"Y"}"#; 5000].join(",")
        );
        assert_eq!(
            Keymap::load(LINUX, "", &long).problems()[0].reason,
            "saved_too_long"
        );
    }

    #[test]
    fn a_check_answers_as_add_and_changes_nothing() {
        let mut map = Keymap::new(LINUX);
        map.add("mail.archive", "Y", false).unwrap();
        let before = map.saved();
        let samples = [
            ("mail.star", "Y"),
            ("mail.star", "E"),
            ("mail.star", "G"),
            ("mail.star", "Esc"),
            ("editor.bold", "B"),
            ("editor.bold", "G,B"),
            ("mail.archive", "E"),
            ("mail.archive", "Y,X"),
            ("mail.goStarred", "G,S,X"),
            ("compose.attach", "Ctrl+B"),
            ("mail.nothing", "Q"),
            ("mail.star", "Ctrl+"),
        ];
        for (action, text) in samples {
            let checked = map.check(action, text);
            assert_eq!(map.saved(), before, "{action} {text}");
            let added = map.clone().add(action, text, false);
            assert_eq!(checked.is_ok(), added.is_ok(), "{action} {text}");
            if let (Err(a), Err(b)) = (&checked, &added) {
                assert_eq!(a, b, "{action} {text}");
            }
        }
        // A shadow is allowed and listed.
        let shadows = map.check("compose.attach", "Ctrl+B").unwrap();
        assert_eq!(shadows[0].action, "editor.bold");
    }

    #[test]
    fn a_prefix_says_which_key_is_shorter() {
        let mut map = Keymap::new(LINUX);
        let Err(Refusal::Clashes(clashes)) = map.check("mail.star", "G") else {
            panic!()
        };
        assert!(clashes.iter().all(|c| c.shorter));
        assert_eq!(clashes[0].action, "app.goMail", "the table's order");
        let Err(Refusal::Clashes(clashes)) = map.check("mail.star", "E,X") else {
            panic!()
        };
        assert!(!clashes[0].shorter);
        // The action's own built-in key blocks a longer one.
        let Err(Refusal::Clashes(clashes)) = map.check("mail.goStarred", "G,S,X") else {
            panic!()
        };
        assert_eq!(
            (clashes[0].action, clashes[0].built_in, clashes[0].shorter),
            ("mail.goStarred", true, false)
        );
        map.add("mail.goStarred", "G,G", false).unwrap();
        let Err(Refusal::Clashes(clashes)) = map.check("mail.goStarred", "G,G,X") else {
            panic!()
        };
        assert!(!clashes[0].built_in);
    }

    #[test]
    fn a_replace_gives_back_what_it_took() {
        let mut map = Keymap::new(LINUX);
        map.add("mail.archive", "Ctrl+J,K", false).unwrap();
        map.add("mail.delete", "Ctrl+J,L", false).unwrap();
        let Err(Refusal::Clashes(clashes)) = map.check("mail.star", "Ctrl+J") else {
            panic!()
        };
        assert_eq!(clashes.len(), 2);
        let removed = map.add("mail.star", "Ctrl+J", true).unwrap();
        let removed: Vec<_> = removed
            .iter()
            .map(|b| (b.action, b.keys.to_string()))
            .collect();
        assert_eq!(
            removed,
            [
                ("mail.archive", "Ctrl+J,K".to_owned()),
                ("mail.delete", "Ctrl+J,L".to_owned())
            ]
        );
        assert_eq!(keys(&map, "mail.star"), ["S", "Ctrl+J"]);
        // A plain add takes nothing.
        assert!(map.add("mail.star", "Ctrl+D,W", false).unwrap().is_empty());
        // Another key of the same action is never replaced.
        assert!(matches!(
            map.add("mail.star", "Ctrl+D", true),
            Err(Refusal::Clashes(_))
        ));
    }

    #[test]
    fn problems_come_and_go_with_their_saved_entries() {
        let saved = r#"[
            {"action":"mail.gone","keys":"Q"},
            {"action":"mail.star","keys":"E"},
            {"action":"compose.send","keys":"Ctrl+Enter"},
            {"action":"mail.star","keys":"Ctrl+Nope"},
            {"keys":"Q"}
        ]"#;
        let mut map = Keymap::load(LINUX, "", saved);
        let reasons: Vec<_> = map.problems().iter().map(|p| p.reason).collect();
        assert_eq!(
            reasons,
            [
                "unknown_action",
                "clash",
                "duplicate_built_in",
                "unknown_key",
                "unreadable"
            ]
        );
        assert_eq!(
            map.problems()[1].clash.as_ref().map(|c| c.action),
            Some("mail.archive")
        );
        let all = map.saved();
        let (problem, kept) = map.remove_problem(1).unwrap();
        assert_eq!(problem.keys, "E");
        assert!(!map.saved().contains(r#""keys":"E""#));
        assert_eq!(map.problems().len(), 4);
        map.restore_problem(1, problem, kept);
        assert_eq!(map.saved(), all);
        assert!(map.remove_problem(9).is_none());
        // Remove N: every entry that did not load goes; the working keys stay.
        map.add("mail.archive", "Y", false).unwrap();
        map.clear_problems();
        assert!(map.problems().is_empty());
        assert_eq!(map.saved(), r#"[{"action":"mail.archive","keys":"Y"}]"#);
    }

    #[test]
    fn a_reset_keeps_problems_and_saved_entries_in_step() {
        // An entry that names an action but does not read as one (a number for its keys): its
        // problem has no action, its saved entry has one.
        let saved = r#"[{"action":"mail.star","keys":5},{"action":"mail.star","keys":"E"},{"action":"mail.gone","keys":"Q"}]"#;
        let mut map = Keymap::load(LINUX, "", saved);
        assert_eq!(map.problems().len(), 3);
        map.reset("mail.star");
        assert_eq!(map.problems().len(), 1);
        assert_eq!(map.problems()[0].action, "mail.gone");
        assert_eq!(map.saved(), r#"[{"action":"mail.gone","keys":"Q"}]"#);
    }

    #[test]
    fn the_whole_text_has_its_own_reasons() {
        assert_eq!(
            Keymap::load(LINUX, "", "[{").problems()[0].reason,
            "saved_unreadable"
        );
        assert_eq!(
            Keymap::load(LINUX, "", "[42]").problems()[0].reason,
            "unreadable"
        );
    }

    #[test]
    fn a_new_built_in_key_wins_over_a_saved_one() {
        // A saved key that a built-in key now takes is left out on load, never the built-in one.
        let map = Keymap::load(
            LINUX,
            "",
            r#"[{"action":"mail.star","keys":"Ctrl+Shift+L"}]"#,
        );
        assert_eq!(map.problems()[0].reason, "clash");
        assert_eq!(keys(&map, "mail.replyList"), ["Ctrl+Shift+L"]);
    }

    /// Keys of one's own: one that Superhuman's Pop out needs, one that is its Go to Archive
    /// already, and one that is free in both presets.
    const OWN: &str = r#"[{"action":"app.commandPalette","keys":"Ctrl+Shift+P"},{"action":"mail.goArchive","keys":"G,E"},{"action":"mail.archive","keys":"Y"}]"#;

    #[test]
    fn a_preset_change_applies_at_once_and_keeps_ones_own_keys() {
        let mut map = Keymap::load(LINUX, "hyperbox", OWN);
        assert_eq!(keys(&map, "compose.popOut"), ["Ctrl+Shift+Return"]);
        assert!(map.set_preset("superhuman"));
        assert_eq!(map.preset().id, "superhuman");
        assert_eq!(map.saved_preset(), "superhuman");
        assert_eq!(keys(&map, "compose.popOut"), ["Ctrl+Shift+P"]);
        assert_eq!(keys(&map, "mail.archive"), ["E", "Y"]);
        // The one that does not work here is set aside, and still saved.
        let aside: Vec<_> = map
            .problems()
            .iter()
            .map(|p| (p.action.as_str(), p.reason, p.aside))
            .collect();
        assert_eq!(aside, [("app.commandPalette", "clash", true)]);
        assert!(map.saved().contains("Ctrl+Shift+P"));
        // A restart reads the same map.
        let again = Keymap::load(LINUX, map.saved_preset(), &map.saved());
        assert_eq!(again.preset().id, "superhuman");
        assert_eq!(again.saved(), map.saved());
        assert_eq!(again.problems(), map.problems());
        // Back in Hyperbox every key works again.
        assert!(map.set_preset("hyperbox"));
        assert!(map.problems().is_empty());
        assert_eq!(keys(&map, "app.commandPalette"), ["Ctrl+K", "Ctrl+Shift+P"]);
        assert_eq!(keys(&map, "mail.goArchive"), ["G,A", "G,E"]);
        assert_eq!(keys(&map, "mail.archive"), ["E", "Y"]);
    }

    #[test]
    fn the_keys_a_preset_would_set_aside_are_known_before() {
        let map = Keymap::load(LINUX, "hyperbox", OWN);
        let clashes = map.preset_clashes("superhuman");
        // A key the action gets built in keeps working: no loss to ask about.
        assert_eq!(clashes.len(), 1);
        assert_eq!(clashes[0].action, "app.commandPalette");
        assert_eq!(clashes[0].keys, "Ctrl+Shift+P");
        let by = clashes[0].clash.as_ref().unwrap();
        assert_eq!((by.action, by.built_in), ("compose.popOut", true));
        // Asking changes nothing.
        assert_eq!(map.preset().id, "hyperbox");
        assert_eq!(map.saved(), Keymap::load(LINUX, "", OWN).saved());
        // The current preset sets nothing aside, nor does one this version does not have.
        assert!(map.preset_clashes("hyperbox").is_empty());
        assert!(map.preset_clashes("later").is_empty());
        // A key that did not work before the change is no new loss.
        let map = Keymap::load(
            LINUX,
            "hyperbox",
            r#"[{"action":"mail.star","keys":"E"},{"action":"mail.gone","keys":"Q"}]"#,
        );
        assert!(map.preset_clashes("superhuman").is_empty());
    }

    #[test]
    fn a_key_the_preset_has_for_the_action_is_no_problem_and_stays_saved() {
        let saved = r#"[{"action":"mail.goArchive","keys":"G,E"}]"#;
        let mut map = Keymap::load(LINUX, "hyperbox", saved);
        map.set_preset("superhuman");
        assert_eq!(keys(&map, "mail.goArchive"), ["G,E", "G,A"], "shown once");
        assert!(map.problems().is_empty());
        assert_eq!(map.saved(), saved);
        // Also after a restart, and after a change of another key.
        let mut again = Keymap::load(LINUX, "superhuman", &map.saved());
        assert!(again.problems().is_empty());
        again.add("mail.star", "Q", false).unwrap();
        assert!(again.saved().contains("G,E"));
        again.set_preset("hyperbox");
        assert_eq!(keys(&again, "mail.goArchive"), ["G,A", "G,E"]);
        // A reset takes it with the action's other keys.
        map.reset("mail.goArchive");
        assert_eq!(map.saved(), "");
        let mut map = Keymap::load(LINUX, "superhuman", saved);
        map.reset_all();
        assert_eq!(map.saved(), "");
        // Saved two times: one is used, the other is listed.
        let twice = r#"[{"action":"mail.goArchive","keys":"G,E"},{"action":"mail.goArchive","keys":"G,E"}]"#;
        let map = Keymap::load(LINUX, "superhuman", twice);
        assert_eq!(map.problems().len(), 1);
        assert_eq!(map.saved(), twice);
        // A key that every preset has for the action is of no more use: it is listed.
        let map = Keymap::load(
            LINUX,
            "superhuman",
            r#"[{"action":"compose.send","keys":"Ctrl+Enter"}]"#,
        );
        assert_eq!(map.problems()[0].reason, "duplicate_built_in");
    }

    #[test]
    fn a_key_is_set_aside_only_when_another_preset_frees_it() {
        let aside = |preset, action: &str, keys: &str| {
            let saved = json!([{ "action": action, "keys": keys }]).to_string();
            let map = Keymap::load(LINUX, preset, &saved);
            assert_eq!(map.problems()[0].reason, "clash", "{action} {keys}");
            map.problems()[0].aside
        };
        assert!(aside("superhuman", "app.commandPalette", "Ctrl+Shift+P"));
        assert!(aside("hyperbox", "calendar.today", "N"));
        // Every preset has S for Star.
        assert!(!aside("hyperbox", "mail.move", "S"));
        assert!(!aside("superhuman", "mail.move", "S"));
        // Another key of the person's own has it: no preset frees it.
        let map = Keymap::load(
            LINUX,
            "superhuman",
            r#"[{"action":"mail.archive","keys":"Y"},{"action":"mail.star","keys":"Y"}]"#,
        );
        assert!(!map.problems()[0].aside);
    }

    #[test]
    fn a_key_that_starts_a_presets_key_is_a_clash() {
        // B alone is New event in Superhuman: a key that starts with it could never finish.
        let map = Keymap::load(
            LINUX,
            "",
            r#"[{"action":"calendar.today","keys":"B,T"},{"action":"mail.star","keys":"B"}]"#,
        );
        let clashes = map.preset_clashes("superhuman");
        assert_eq!(clashes.len(), 1, "mail and calendar never share a key");
        let by = clashes[0].clash.as_ref().unwrap();
        assert_eq!(
            (by.kind, by.action),
            (ClashKind::Prefix, "calendar.newEvent")
        );
    }

    #[test]
    fn a_working_key_never_loses_to_one_that_was_set_aside() {
        // Hyperbox's New event has N, so only the mail's N works. Superhuman frees N for both.
        let mut map = Keymap::load(
            LINUX,
            "hyperbox",
            r#"[{"action":"workspace.search","keys":"N"},{"action":"mail.star","keys":"N"}]"#,
        );
        assert_eq!(keys(&map, "mail.star"), ["S", "N"]);
        assert!(map.preset_clashes("superhuman").is_empty());
        map.set_preset("superhuman");
        assert_eq!(keys(&map, "mail.star"), ["S", "N"]);
        assert_eq!(keys(&map, "workspace.search"), ["/"]);
    }

    #[test]
    fn a_key_set_aside_works_again_in_any_preset_that_leaves_it_free() {
        // Superhuman needs Ctrl Shift P, Gmail needs A and starts Select all with *.
        let saved = r#"[{"action":"app.commandPalette","keys":"Ctrl+Shift+P"},{"action":"mail.star","keys":"A"},{"action":"mail.move","keys":"*"}]"#;
        let mut map = Keymap::load(LINUX, "", saved);
        let aside = |problems: &[Problem]| -> Vec<(String, &str)> {
            assert!(problems.iter().all(|p| p.aside));
            let by = |p: &Problem| p.clash.as_ref().unwrap().action;
            problems.iter().map(|p| (p.keys.clone(), by(p))).collect()
        };
        let superhuman = [("Ctrl+Shift+P".to_owned(), "compose.popOut")];
        let gmail = [
            ("A".to_owned(), "mail.replyAll"),
            ("*".to_owned(), "mail.selectAll"),
        ];
        assert_eq!(aside(&map.preset_clashes("gmail")), gmail);
        assert!(map.set_preset("superhuman"));
        assert_eq!(aside(map.problems()), superhuman);
        // From one preset with keys of its own to another: only the new losses are asked about.
        assert_eq!(aside(&map.preset_clashes("gmail")), gmail);
        assert!(map.set_preset("gmail"));
        assert_eq!(aside(map.problems()), gmail);
        assert_eq!(keys(&map, "app.commandPalette"), ["Ctrl+K", "Ctrl+Shift+P"]);
        assert_eq!(keys(&map, "compose.popOut"), ["Ctrl+Shift+Return"]);
        // Back where the person started, every key works.
        assert!(map.set_preset("hyperbox"));
        assert!(map.problems().is_empty());
        assert_eq!(keys(&map, "mail.star"), ["S", "A"]);
        assert_eq!(keys(&map, "mail.move"), ["V", "*"]);
    }

    #[test]
    fn a_two_step_key_of_a_preset_is_refused_and_comes_back_with_a_reset() {
        let mut map = Keymap::load(LINUX, "gmail", "");
        let refusal = map.add("mail.star", "*,A", false).unwrap_err();
        assert!(matches!(&refusal, Refusal::Clashes(c) if c[0].action == "mail.selectAll"));
        // * then another key is free.
        map.add("mail.star", "*,S", false).unwrap();
        map.reset_all();
        assert_eq!(map.saved_preset(), "gmail");
        assert_eq!(keys(&map, "mail.star"), ["S"]);
        assert_eq!(keys(&map, "mail.selectAll"), ["*,A", "Ctrl+A"]);
        assert_eq!(map.remove("mail.selectAll", "*,A"), Err(Refusal::BuiltIn));
    }

    #[test]
    fn a_reset_goes_back_to_the_chosen_preset() {
        let mut map = Keymap::load(LINUX, "superhuman", "");
        map.add("compose.popOut", "Ctrl+Alt+P", false).unwrap();
        map.reset("compose.popOut");
        assert_eq!(keys(&map, "compose.popOut"), ["Ctrl+Shift+P"]);
        map.add("compose.popOut", "Ctrl+Alt+P", false).unwrap();
        map.reset_all();
        assert_eq!(keys(&map, "compose.popOut"), ["Ctrl+Shift+P"]);
        assert_eq!(map.saved_preset(), "superhuman");
        // A preset's key is built in: it stays, as the table's do.
        assert_eq!(
            map.remove("compose.popOut", "Ctrl+Shift+P"),
            Err(Refusal::BuiltIn)
        );
    }

    #[test]
    fn a_preset_of_a_newer_version_falls_back_and_stays_saved() {
        for text in ["later", "", " ", "SUPERHUMAN", "Gmail", "\u{0}"] {
            let map = Keymap::load(LINUX, text, r#"[{"action":"mail.archive","keys":"Y"}]"#);
            assert_eq!(map.preset().id, crate::presets::DEFAULT_PRESET, "{text:?}");
            assert_eq!(keys(&map, "mail.archive"), ["E", "Y"]);
            assert_eq!(
                map.saved_preset(),
                text,
                "a load never writes over the choice"
            );
        }
        let mut map = Keymap::load(LINUX, "later", "");
        // A preset this version does not have cannot be chosen.
        assert!(!map.set_preset("latest"));
        assert_eq!(map.saved_preset(), "later");
        // The person's own choice takes its place, the default's too.
        assert!(map.set_preset("hyperbox"));
        assert_eq!(map.saved_preset(), "hyperbox");
        assert!(!map.set_preset("hyperbox"), "nothing changed");
    }

    #[test]
    fn a_text_that_does_not_read_stays_whole_through_a_preset_change() {
        let mut map = Keymap::load(LINUX, "hyperbox", "[{ not json");
        map.set_preset("superhuman");
        assert_eq!(map.problems().len(), 1);
        assert_eq!(map.problems()[0].reason, "saved_unreadable");
        assert_eq!(map.saved(), r#"[{"unreadable":"[{ not json"}]"#);
    }
}
