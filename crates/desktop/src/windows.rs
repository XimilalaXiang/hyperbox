//! The Windows desktop: the appearance from the registry, the system's version, Explorer for
//! files, the app's registrations (`install`). The notifier is in `notifications::windows`; what Windows allows Hyperbox, for
//! Settings, is in `system`. No Qt.

pub mod appearance;
pub mod info;
pub mod install;
pub mod network;
pub mod open;
pub mod power;
mod registry;
pub mod shortcut;
pub mod system;
pub mod toast_activator;
