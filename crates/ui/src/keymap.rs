//! `KeymapEngine`: the keymap (`hyperbox-keymap`) for QML. QML reads it through the `Keymap`
//! singleton (`qml/foundation/Keymap.qml`), which parses `table` once per change; the app keeps
//! `savedPreset` and `saved` in its settings and gives them back with `load` at start.
//!
//! Undo is one level, for the last toast only: a remove, a replace, a reset, a change of preset or
//! a removed problem keeps a copy of the keymap from before it (`Keymap` is `Clone`), and `undo`
//! puts it back. A plain add drops the copy, so an Undo can never take back a key added after its
//! act.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// Every action's keys, as JSON (`hyperbox_keymap::table_json`).
        #[qproperty(QString, table, READ, NOTIFY)]
        /// The person's own keys, as the app saves them: empty for none.
        #[qproperty(QString, saved, READ, NOTIFY)]
        /// The chosen preset, as the app saves it: empty for a person who chose none. The preset
        /// in use is the table's `preset`.
        #[qproperty(QString, saved_preset, cxx_name = "savedPreset", READ, NOTIFY)]
        /// The system the keymap is for: "linux", "macos" or "windows" (its own keys, the keys
        /// that type text there, the words of a page about keys).
        #[qproperty(QString, os, READ, CONSTANT)]
        /// The last act can be undone (`undo`).
        #[qproperty(bool, can_undo, cxx_name = "canUndo", READ, NOTIFY)]
        type KeymapEngine = super::KeymapEngineRust;

        /// The person's saved preset and keys, on a system that draws the menu bar or not. A
        /// preset this version does not have is the default one. Entries that do not work any
        /// more are left out and listed in the table's `problems`.
        #[qinvokable]
        fn load(
            self: Pin<&mut KeymapEngine>,
            native_menu_bar: bool,
            preset: &QString,
            saved: &QString,
        );
        /// The keys of the person's own that work now and would not with the preset `id`: a JSON
        /// list as the table's `problems`, with no change.
        #[qinvokable]
        #[cxx_name = "presetClashes"]
        fn preset_clashes(self: &KeymapEngine, id: &QString) -> QString;
        /// Takes the built-in keys of the preset `id`. The person's own keys stay; one that
        /// clashes is set aside in the table's `problems`. It can be undone. False: nothing
        /// changed.
        #[qinvokable]
        #[cxx_name = "setPreset"]
        fn set_preset(self: Pin<&mut KeymapEngine>, id: &QString) -> bool;
        /// Gives `action` a key of the person's own (portable text, `Ctrl+Shift+L` or `G,I`).
        /// With `replace`, a key of the person's own that blocks it goes. The answer is JSON:
        /// `{ ok, removed }` or `{ ok: false, reason, clashes }`. A replace can be undone.
        #[qinvokable]
        fn add(
            self: Pin<&mut KeymapEngine>,
            action: &QString,
            keys: &QString,
            replace: bool,
        ) -> QString;
        /// Takes a key of the person's own from `action`: the same JSON answer. It can be undone.
        #[qinvokable]
        fn remove(self: Pin<&mut KeymapEngine>, action: &QString, keys: &QString) -> QString;
        /// What `add(action, keys, false)` would answer, with no change: JSON
        /// `{ ok, reason, clashes, shadows }`.
        #[qinvokable]
        fn check(self: &KeymapEngine, action: &QString, keys: &QString) -> QString;
        /// One press of a key event (`event.key`, `event.modifiers`), as a recorder takes it:
        /// JSON `{ kind: "key", keys, hint }`, `{ kind: "modifiers", hint }` or `{ kind: "unknown" }`.
        #[qinvokable]
        #[cxx_name = "pressText"]
        fn press_text(self: &KeymapEngine, key: i32, modifiers: i32) -> QString;
        /// Each press of a portable text as the design writes it: a JSON list (empty for a text
        /// that is no key).
        #[qinvokable]
        fn presses(self: &KeymapEngine, keys: &QString) -> QString;
        /// Takes the problem at `position` in the table's `problems`, and its saved entry. It
        /// can be undone.
        #[qinvokable]
        #[cxx_name = "removeProblem"]
        fn remove_problem(self: Pin<&mut KeymapEngine>, position: i32) -> bool;
        /// Takes every saved entry that did not load; the working keys stay. It can be undone.
        #[qinvokable]
        #[cxx_name = "clearProblems"]
        fn clear_problems(self: Pin<&mut KeymapEngine>);
        /// Puts back the keymap from before the last act that can be undone.
        #[qinvokable]
        fn undo(self: Pin<&mut KeymapEngine>) -> bool;
        /// The last act's toast went: its undo goes with it.
        #[qinvokable]
        #[cxx_name = "dropUndo"]
        fn drop_undo(self: Pin<&mut KeymapEngine>);
        /// Everything `keys` would clash with if `action` had it, shadows too, the worst first:
        /// a JSON list (empty for a key that is no key).
        #[qinvokable]
        fn clashes(self: &KeymapEngine, action: &QString, keys: &QString) -> QString;
        /// Takes every key of the person's own from `action`. It can be undone.
        #[qinvokable]
        fn reset(self: Pin<&mut KeymapEngine>, action: &QString);
        /// Takes every key of the person's own, and every saved entry. It can be undone.
        #[qinvokable]
        #[cxx_name = "resetAll"]
        fn reset_all(self: Pin<&mut KeymapEngine>);
        /// A key event (`event.key`, `event.modifiers`) is one of `action`'s one-step keys.
        #[qinvokable]
        fn matches(self: &KeymapEngine, action: &QString, key: i32, modifiers: i32) -> bool;
    }
}

use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use hyperbox_keymap::{
    Keymap, Os, Sequence, System, add_json, check_json, press_json, press_text, problems_json,
    refusal_json, table_json,
};

pub struct KeymapEngineRust {
    map: Keymap,
    table: QString,
    saved: QString,
    saved_preset: QString,
    os: QString,
    can_undo: bool,
    /// The keymap before the last act that can be undone.
    before: Option<Keymap>,
}

impl Default for KeymapEngineRust {
    fn default() -> Self {
        let map = Keymap::new(System {
            os: Os::current(),
            native_menu_bar: false,
        });
        Self {
            table: QString::from(&table_json(&map)),
            saved: QString::default(),
            saved_preset: QString::default(),
            os: QString::from(match Os::current() {
                Os::Linux => "linux",
                Os::MacOs => "macos",
                Os::Windows => "windows",
            }),
            can_undo: false,
            before: None,
            map,
        }
    }
}

impl qobject::KeymapEngine {
    fn load(mut self: Pin<&mut Self>, native_menu_bar: bool, preset: &QString, saved: &QString) {
        let map = Keymap::load(
            System {
                os: Os::current(),
                native_menu_bar,
            },
            &preset.to_string(),
            &saved.to_string(),
        );
        // What was just read is what the app has saved: no `savedChanged` or
        // `savedPresetChanged`, so a load never writes the settings (a text that did not read
        // stays until the person changes a key, a newer version's preset until they switch).
        let normal = QString::from(&map.saved());
        let mut rust = self.as_mut().rust_mut();
        rust.map = map;
        rust.saved = normal;
        rust.saved_preset = preset.clone();
        rust.before = None;
        self.publish();
    }

    fn preset_clashes(&self, id: &QString) -> QString {
        QString::from(&problems_json(
            &self.rust().map.preset_clashes(&id.to_string()),
        ))
    }

    fn set_preset(mut self: Pin<&mut Self>, id: &QString) -> bool {
        let before = self.rust().map.clone();
        if !self.as_mut().rust_mut().map.set_preset(&id.to_string()) {
            return false;
        }
        self.as_mut().rust_mut().before = Some(before);
        self.publish();
        true
    }

    fn add(mut self: Pin<&mut Self>, action: &QString, keys: &QString, replace: bool) -> QString {
        let before = self.rust().map.clone();
        let result =
            self.as_mut()
                .rust_mut()
                .map
                .add(&action.to_string(), &keys.to_string(), replace);
        if result.is_ok() {
            self.as_mut().rust_mut().before = replace.then_some(before);
            self.publish();
        }
        QString::from(&add_json(&result))
    }

    fn remove(mut self: Pin<&mut Self>, action: &QString, keys: &QString) -> QString {
        let before = self.rust().map.clone();
        let result = self
            .as_mut()
            .rust_mut()
            .map
            .remove(&action.to_string(), &keys.to_string());
        if result.is_ok() {
            self.as_mut().rust_mut().before = Some(before);
            self.publish();
        }
        QString::from(&refusal_json(&result))
    }

    fn check(&self, action: &QString, keys: &QString) -> QString {
        let result = self
            .rust()
            .map
            .check(&action.to_string(), &keys.to_string());
        QString::from(&check_json(&result))
    }

    fn press_text(&self, key: i32, modifiers: i32) -> QString {
        QString::from(&press_json(&press_text(key, modifiers)))
    }

    fn presses(&self, keys: &QString) -> QString {
        let presses = Sequence::parse(&keys.to_string())
            .map(|keys| keys.presses())
            .unwrap_or_default();
        QString::from(&serde_json::to_string(&presses).expect("strings serialize"))
    }

    fn remove_problem(mut self: Pin<&mut Self>, position: i32) -> bool {
        let before = self.rust().map.clone();
        let Ok(position) = usize::try_from(position) else {
            return false;
        };
        if self
            .as_mut()
            .rust_mut()
            .map
            .remove_problem(position)
            .is_none()
        {
            return false;
        }
        self.as_mut().rust_mut().before = Some(before);
        self.publish();
        true
    }

    fn clear_problems(mut self: Pin<&mut Self>) {
        let before = self.rust().map.clone();
        self.as_mut().rust_mut().map.clear_problems();
        self.as_mut().rust_mut().before = Some(before);
        self.publish();
    }

    fn undo(mut self: Pin<&mut Self>) -> bool {
        let Some(before) = self.as_mut().rust_mut().before.take() else {
            return false;
        };
        self.as_mut().rust_mut().map = before;
        self.publish();
        true
    }

    fn drop_undo(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().before = None;
        self.publish();
    }

    fn clashes(&self, action: &QString, keys: &QString) -> QString {
        let found = match Sequence::parse(&keys.to_string()) {
            Ok(keys) => self.rust().map.clashes(&action.to_string(), &keys),
            Err(_) => Vec::new(),
        };
        QString::from(&serde_json::to_string(&found).expect("clashes serialize"))
    }

    fn reset(mut self: Pin<&mut Self>, action: &QString) {
        let before = self.rust().map.clone();
        self.as_mut().rust_mut().map.reset(&action.to_string());
        self.as_mut().rust_mut().before = Some(before);
        self.publish();
    }

    fn reset_all(mut self: Pin<&mut Self>) {
        let before = self.rust().map.clone();
        self.as_mut().rust_mut().map.reset_all();
        self.as_mut().rust_mut().before = Some(before);
        self.publish();
    }

    fn matches(&self, action: &QString, key: i32, modifiers: i32) -> bool {
        self.rust().map.matches(&action.to_string(), key, modifiers)
    }

    /// Sends the new table, saved form and undo state to QML, each only when it changed.
    fn publish(mut self: Pin<&mut Self>) {
        let can_undo = self.rust().before.is_some();
        if can_undo != self.rust().can_undo {
            self.as_mut().rust_mut().can_undo = can_undo;
            self.as_mut().can_undo_changed();
        }
        let table = QString::from(&table_json(&self.rust().map));
        if table != self.rust().table {
            self.as_mut().rust_mut().table = table;
            self.as_mut().table_changed();
        }
        let saved = QString::from(&self.rust().map.saved());
        if saved != self.rust().saved {
            self.as_mut().rust_mut().saved = saved;
            self.as_mut().saved_changed();
        }
        let saved_preset = QString::from(self.rust().map.saved_preset());
        if saved_preset != self.rust().saved_preset {
            self.as_mut().rust_mut().saved_preset = saved_preset;
            self.as_mut().saved_preset_changed();
        }
    }
}
