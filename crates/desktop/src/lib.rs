//! The desktop, for the app: its appearance (the Desktop theme, docs/adr/0019), notifications,
//! launches, the tray, what the system allows Hyperbox. Each operating system has its folder
//! (`linux`, `macos`, `windows`), and the shared names below come from the one this build runs on. No Qt.

pub mod launch;
pub mod mailto;
pub mod notifications;
pub mod system;
pub mod tray_glyphs;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
pub mod windows;
// `self::`: the `windows` crate (WinRT, for toasts) has the same name.
#[cfg(windows)]
use self::windows as platform;

pub use platform::appearance::{read, watch, watched_files};
pub(crate) use platform::system as system_impl;
pub use platform::{info, network, open, power};

use std::path::PathBuf;

use hyperbox_tokens::color::Oklch;
use hyperbox_tokens::system::{DesktopColors, Scheme};

/// The desktop's appearance. `None` means no source gave the value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Appearance {
    pub scheme: Option<Scheme>,
    /// sRGB channels in 0..=1.
    pub accent: Option<[f64; 3]>,
    /// The neutral surface color (Material `surface`), sRGB.
    pub neutral: Option<[f64; 3]>,
    /// 1 = full motion, 0 = reduced motion.
    pub motion_scale: Option<f64>,
    /// Where each value came from, as `value: source` lines, for the log.
    pub sources: Vec<String>,
    /// Where the colors came from, for the theme card: "From KDE: Nordic", "From matugen".
    pub origin: Option<String>,
}

impl Appearance {
    /// The Desktop theme's seed, the same for both versions: the accent, and the neutral with its
    /// lightness (the engine keeps it as the ground of the version it fits, as far as AAA allows).
    pub fn seed(&self) -> hyperbox_tokens::theme::Seed {
        hyperbox_tokens::theme::Seed {
            code: None,
            accent: self.accent.map(Oklch::from_srgb),
            neutral: self.neutral.map(Oklch::from_srgb),
            tokens: Default::default(),
        }
    }

    /// The colors the System theme is made from.
    pub fn desktop_colors(&self) -> DesktopColors {
        DesktopColors {
            accent: self.accent.map(Oklch::from_srgb),
            neutral: self.neutral.map(|rgb| {
                let n = Oklch::from_srgb(rgb);
                (n.h, n.c)
            }),
        }
    }
}

/// The XDG data directories, first wins: `$XDG_DATA_HOME` (or `~/.local/share`), then
/// `$XDG_DATA_DIRS` (or `/usr/local/share:/usr/share`). Where desktop entries and icons are found.
pub fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter()
        .chain(system.split(':').map(PathBuf::from))
        .collect()
}
