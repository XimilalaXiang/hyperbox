//! Hyperbox's keymap (no Qt): the actions a key runs, where each works, their built-in keys (a
//! preset chooses them), the person's own keys beside them, and the rules that find clashes. The
//! QML side is `Keymap` (Hyperbox.Ui), through the kit's `KeymapEngine`.

mod actions;
mod key;
mod keymap;
mod presets;
mod scope;
mod system;
mod table;

pub use actions::{ACTIONS, ActionDef, Platforms, RESERVED};
pub use key::{Chord, Key, Mods, Named, ParseError, Press, Sequence, press_text};
pub use keymap::{Binding, Clash, ClashKind, Keymap, Problem, Refusal, System, is_reserved};
pub use presets::Preset;
pub use scope::Scope;
pub use system::Os;
pub use table::{add_json, check_json, press_json, problems_json, refusal_json, table_json};
