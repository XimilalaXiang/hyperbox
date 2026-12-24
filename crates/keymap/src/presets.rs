//! The presets: each is a set of built-in keys the person can choose (Settings › Keyboard). A
//! preset lists only the actions whose keys differ from the table (`ACTIONS`); every other action
//! keeps the table's keys, so a new action works in every preset at once. A new preset is one more
//! entry of `PRESETS`: the tests below hold it to the rules of the built-in keys.

use crate::actions::ActionDef;

#[derive(Debug)]
pub struct Preset {
    /// Stable: the person's choice is saved by it.
    pub id: &'static str,
    /// The product the keys come from: a proper name, so it is not translated.
    pub name: &'static str,
    /// The keys of each action that differs from `ACTIONS`, in place of the table's.
    keys: &'static [(&'static str, &'static [&'static str])],
}

/// The preset of a person who chose none.
pub const DEFAULT_PRESET: &str = "hyperbox";

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "hyperbox",
        name: "Hyperbox",
        keys: &[],
    },
    Preset {
        id: "superhuman",
        name: "Superhuman",
        // Superhuman's own sheet, "Superhuman Mail Keyboard Shortcuts" v8.
        keys: &[
            // Ctrl A is "Select all from here" there: another action.
            ("mail.selectAll", &["Ctrl+Shift+A"]),
            ("mail.goArchive", &["G,E", "G,A"]),
            // N is the next day there.
            ("calendar.newEvent", &["B", "Ctrl+N"]),
            ("compose.sendAndArchive", &["Ctrl+Shift+Enter"]),
            ("compose.popOut", &["Ctrl+Shift+P"]),
        ],
    },
    Preset {
        id: "gmail",
        name: "Gmail",
        // Gmail's own list: support.google.com/mail/answer/6594.
        keys: &[
            ("mail.open", &["Enter", "O"]),
            // One action here, two there. U is back to the list there.
            ("mail.toggleRead", &["Shift+U", "Shift+I"]),
            ("mail.selectAll", &["*,A", "Ctrl+A"]),
            // Shift R replies in a new window there.
            ("mail.replyAll", &["A"]),
        ],
    },
    Preset {
        id: "thunderbird",
        name: "Thunderbird",
        // Thunderbird's own key sets: mail/base/content/mainKeySet.inc.xhtml, the composer's and
        // the calendar's, with their en-US key letters.
        keys: &[
            // Ctrl O opens the message in a window of its own there.
            ("mail.open", &["Enter", "Ctrl+O"]),
            ("mail.toggleRead", &["M"]),
            ("mail.archive", &["A"]),
            // Ctrl M is also new mail there, but it minimizes the window on macOS.
            ("mail.compose", &["Ctrl+N"]),
            ("mail.reply", &["Ctrl+R"]),
            ("mail.replyAll", &["Ctrl+Shift+R"]),
            ("mail.forward", &["Ctrl+L"]),
            // The next and the previous message.
            ("workspace.next", &["F"]),
            ("workspace.previous", &["B"]),
            // The quick filter. Ctrl K, the search of everything there, stays the command palette.
            ("workspace.search", &["Ctrl+Shift+K"]),
            ("calendar.newEvent", &["Ctrl+I"]),
            ("calendar.today", &["Alt+End"]),
            ("compose.sendLater", &["Ctrl+Shift+Enter"]),
            ("compose.popOut", &["Ctrl+Shift+P"]),
        ],
    },
];

impl Preset {
    pub fn find(id: &str) -> Option<&'static Preset> {
        PRESETS.iter().find(|p| p.id == id)
    }

    /// The preset saved as `id`: the default for none, and for one this version does not have.
    pub fn or_default(id: &str) -> &'static Preset {
        Preset::find(id)
            .or_else(|| Preset::find(DEFAULT_PRESET))
            .expect("the default preset is in the list")
    }

    /// The built-in keys of `def` in this preset.
    pub fn keys_of(&self, def: &ActionDef) -> &'static [&'static str] {
        self.keys
            .iter()
            .find(|(action, _)| *action == def.id)
            .map_or(def.keys, |(_, keys)| keys)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::actions::ACTIONS;
    use crate::key::Sequence;
    use crate::keymap::{Keymap, System};
    use crate::system::Os;

    const SYSTEMS: [System; 3] = [
        System {
            os: Os::Linux,
            native_menu_bar: false,
        },
        System {
            os: Os::MacOs,
            native_menu_bar: true,
        },
        System {
            os: Os::Windows,
            native_menu_bar: false,
        },
    ];

    fn keys(map: &Keymap, action: &str) -> Vec<String> {
        map.keys_of(action).map(|b| b.keys.to_string()).collect()
    }

    #[test]
    fn preset_ids_are_unique_and_the_default_is_one() {
        let ids: BTreeSet<_> = PRESETS.iter().map(|p| p.id).collect();
        assert_eq!(ids.len(), PRESETS.len());
        assert!(ids.contains(DEFAULT_PRESET));
    }

    #[test]
    fn a_preset_names_actions_of_the_table_once_and_only_what_differs() {
        for preset in PRESETS {
            let mut seen = BTreeSet::new();
            for (action, keys) in preset.keys {
                let def = ACTIONS.iter().find(|d| d.id == *action);
                let def = def.unwrap_or_else(|| panic!("{}: no action {action}", preset.id));
                assert!(
                    seen.insert(action),
                    "{}: {action} is there twice",
                    preset.id
                );
                assert_ne!(def.keys, *keys, "{}: {action} is the table's", preset.id);
            }
        }
    }

    #[test]
    fn every_action_has_a_key_in_every_preset() {
        for system in SYSTEMS {
            for preset in PRESETS {
                let map = Keymap::load(system, preset.id, "");
                for def in map.actions() {
                    assert!(
                        map.keys_of(def.id).next().is_some(),
                        "{} {:?}: {} has no key",
                        preset.id,
                        system.os,
                        def.id
                    );
                }
            }
        }
    }

    #[test]
    fn no_preset_has_two_actions_on_one_key_in_one_place() {
        for system in SYSTEMS {
            for preset in PRESETS {
                let map = Keymap::load(system, preset.id, "");
                let blocking: Vec<_> = map
                    .all_clashes()
                    .into_iter()
                    .filter(|(_, c)| c.blocks())
                    .collect();
                assert!(blocking.is_empty(), "{}: {blocking:#?}", preset.id);
            }
        }
    }

    #[test]
    fn every_preset_follows_the_rules_of_ones_own_keys() {
        // As the table's keys: every rule but the reserved keys.
        for os in SYSTEMS.map(|s| s.os) {
            for preset in PRESETS {
                for def in ACTIONS {
                    for text in preset.keys_of(def) {
                        let keys = Sequence::parse(text).unwrap();
                        let name = format!("{} {os:?} {} {text}", preset.id, def.id);
                        assert!(
                            keys.chords().len() == 1 || def.scopes.iter().all(|s| s.takes_steps()),
                            "{name}: more than one step where a control reads keys"
                        );
                        assert!(
                            !os.types_text(keys.chords()[0])
                                || !def.scopes.iter().all(|s| s.types_text()),
                            "{name}: the text would take it"
                        );
                        assert!(!os.takes(&keys), "{name}: the system takes it");
                    }
                }
            }
        }
    }

    #[test]
    fn the_superhuman_preset_has_superhumans_keys() {
        // Superhuman's own sheet (v8, Mac), for the actions Hyperbox has. Cmd is `Ctrl` here.
        let map = Keymap::load(SYSTEMS[0], "superhuman", "");
        for (action, expected) in [
            ("app.commandPalette", "Ctrl+K"),
            ("workspace.search", "/"),
            ("app.undo", "Z"),
            ("mail.select", "X"),
            ("mail.selectDown", "Shift+J"),
            ("mail.selectUp", "Shift+K"),
            ("mail.selectAll", "Ctrl+Shift+A"),
            ("mail.archive", "E"),
            ("mail.star", "S"),
            ("mail.toggleRead", "U"),
            ("mail.delete", "#"),
            ("mail.compose", "C"),
            ("mail.reply", "R"),
            ("mail.forward", "F"),
            ("mail.move", "V"),
            ("mail.open", "Return"),
            ("mail.goInbox", "G,I"),
            ("mail.goStarred", "G,S"),
            ("mail.goDrafts", "G,D"),
            ("mail.goSent", "G,T"),
            ("mail.goArchive", "G,E"),
            ("workspace.next", "J"),
            ("workspace.previous", "K"),
            ("calendar.today", "T"),
            ("calendar.newEvent", "B"),
            ("compose.send", "Ctrl+Return"),
            ("compose.sendAndArchive", "Ctrl+Shift+Return"),
            ("compose.sendLater", "Ctrl+Shift+L"),
            ("compose.attach", "Ctrl+Shift+A"),
            ("compose.popOut", "Ctrl+Shift+P"),
            ("editor.bold", "Ctrl+B"),
            ("editor.italic", "Ctrl+I"),
            ("editor.underline", "Ctrl+U"),
            ("editor.link", "Ctrl+K"),
            ("editor.strikethrough", "Ctrl+Shift+X"),
            ("editor.numberedList", "Ctrl+Shift+7"),
            ("editor.bulletedList", "Ctrl+Shift+8"),
            ("editor.quote", "Ctrl+Shift+9"),
            ("editor.indent", "Ctrl+]"),
            ("editor.outdent", "Ctrl+["),
            ("editor.snippets", "Ctrl+;"),
            ("view.zoomOut", "Ctrl+-"),
            ("view.zoomReset", "Ctrl+0"),
        ] {
            // The first key is the one the hints show.
            assert_eq!(keys(&map, action)[0], expected, "{action}");
        }
        // Keys that do something else in Superhuman go from these actions.
        assert!(!keys(&map, "mail.selectAll").contains(&"Ctrl+A".to_owned()));
        assert!(!keys(&map, "calendar.newEvent").contains(&"N".to_owned()));
    }

    #[test]
    fn the_gmail_preset_has_gmails_keys() {
        // Gmail's own list (support.google.com/mail/answer/6594), for the actions Hyperbox has.
        // Its ⌘/Ctrl is `Ctrl` here.
        let map = Keymap::load(SYSTEMS[0], "gmail", "");
        for (action, expected) in [
            ("workspace.next", &["J"][..]),
            ("workspace.previous", &["K"]),
            ("workspace.search", &["/"]),
            ("workspace.shortcuts", &["?"]),
            ("app.undo", &["Z"]),
            ("mail.open", &["Return", "O"]),
            ("mail.archive", &["E"]),
            ("mail.star", &["S"]),
            ("mail.toggleRead", &["Shift+U", "Shift+I"]),
            ("mail.move", &["V"]),
            ("mail.select", &["X"]),
            ("mail.selectAll", &["*,A", "Ctrl+A"]),
            ("mail.goInbox", &["G,I"]),
            ("mail.goStarred", &["G,S"]),
            ("mail.goSent", &["G,T"]),
            ("mail.goDrafts", &["G,D"]),
            ("mail.goArchive", &["G,A"]),
            ("mail.compose", &["C"]),
            ("mail.reply", &["R"]),
            ("mail.replyAll", &["A"]),
            ("mail.forward", &["F"]),
            ("compose.send", &["Ctrl+Return"]),
            ("editor.bold", &["Ctrl+B"]),
            ("editor.italic", &["Ctrl+I"]),
            ("editor.underline", &["Ctrl+U"]),
            ("editor.link", &["Ctrl+K"]),
            ("editor.numberedList", &["Ctrl+Shift+7"]),
            ("editor.bulletedList", &["Ctrl+Shift+8"]),
            ("editor.quote", &["Ctrl+Shift+9"]),
            ("editor.indent", &["Ctrl+]"]),
            ("editor.outdent", &["Ctrl+["]),
            ("editor.clearFormatting", &["Ctrl+\\"]),
        ] {
            assert_eq!(keys(&map, action), expected, "{action}");
        }
        assert_eq!(keys(&map, "mail.delete")[0], "#");
        // Keys that do something else in Gmail (back to the list, a reply in a new window) and
        // that Hyperbox has no action for.
        for free in ["U", "Shift+R"] {
            assert!(
                map.check("mail.details", free).is_ok(),
                "{free} runs nothing"
            );
        }
    }

    #[test]
    fn the_thunderbird_preset_has_thunderbirds_keys() {
        // Thunderbird's own key sets, for the actions Hyperbox has. Its accel is `Ctrl` here.
        let map = Keymap::load(SYSTEMS[0], "thunderbird", "");
        for (action, expected) in [
            ("mail.open", &["Return", "Ctrl+O"][..]),
            ("mail.toggleRead", &["M"]),
            ("mail.archive", &["A"]),
            ("mail.star", &["S"]),
            ("mail.compose", &["Ctrl+N"]),
            ("mail.reply", &["Ctrl+R"]),
            ("mail.replyAll", &["Ctrl+Shift+R"]),
            ("mail.replyList", &["Ctrl+Shift+L"]),
            ("mail.forward", &["Ctrl+L"]),
            ("mail.selectAll", &["Ctrl+A"]),
            ("workspace.next", &["F"]),
            ("workspace.previous", &["B"]),
            ("workspace.search", &["Ctrl+Shift+K"]),
            ("calendar.newEvent", &["Ctrl+I"]),
            ("calendar.today", &["Alt+End"]),
            ("compose.send", &["Ctrl+Return"]),
            ("compose.sendLater", &["Ctrl+Shift+Return"]),
            ("compose.attach", &["Ctrl+Shift+A"]),
            ("app.quit", &["Ctrl+Q"]),
        ] {
            assert_eq!(keys(&map, action), expected, "{action}");
        }
        assert!(keys(&map, "mail.delete").contains(&"Del".to_owned()));
        // Plain keys that are new mail, a reply and a forward here run nothing there.
        for free in ["C", "R", "Shift+R"] {
            assert!(
                map.check("mail.details", free).is_ok(),
                "{free} runs nothing"
            );
        }
    }
}
