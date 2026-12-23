//! How this copy of Hyperbox was installed, and so how it is updated. The first rule that
//! matches wins:
//!
//! 1. `HYPERBOX_UPDATE_EXPLANATION` set at build time: a package; About shows that text.
//! 2. `/opt/hyperbox/package.json` while the running program is inside `/opt/hyperbox/`: a
//!    package; About shows the marker's update command.
//! 3. Velopack's install context (a release that `vpk pack` made: the AppImage, the macOS app
//!    bundle), and the updater compiled in and not turned off with
//!    `HYPERBOX_DISABLE_AUTOUPDATE=1`: a release that updates itself.
//! 4. Anything else: a source build, with no checks.
//!
//! A package never downloads or replaces itself; it may check the release feed to say that a
//! newer version exists.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;

/// A packager's text for About, set when the package is built (as Zed's `ZED_UPDATE_EXPLANATION`).
pub const UPDATE_EXPLANATION: Option<&str> = option_env!("HYPERBOX_UPDATE_EXPLANATION");
/// `HYPERBOX_DISABLE_AUTOUPDATE=1` at build time: no Velopack code runs, as the feature off (as
/// Telegram's `TDESKTOP_DISABLE_AUTOUPDATE`), for packagers who build with default features.
const DISABLE_AUTOUPDATE: Option<&str> = option_env!("HYPERBOX_DISABLE_AUTOUPDATE");
/// Where a package (the AUR `hyperbox-bin`) installs Hyperbox and its marker.
pub const PACKAGE_DIR: &str = "/opt/hyperbox";
const MARKER: &str = "package.json";

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// The release updates itself through Velopack (the AppImage, the macOS app bundle). The
    /// platform names it for the person (`Platform::install_label`).
    SelfUpdating,
    /// A package manager updates Hyperbox.
    Package(Package),
    /// A source build: no checks.
    Source,
}

/// What About says about a package install.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    /// The packager's build-time text; it replaces the command.
    pub explanation: Option<String>,
    /// The exact command that updates Hyperbox (`yay -Syu hyperbox-bin`).
    pub command: Option<String>,
    /// The Version row's tag ("AUR"); "distribution package" when the marker says nothing.
    pub label: String,
    /// Where it came from, for "Installed from the AUR." (`None`: "Packaged by your distribution.").
    pub source: Option<String>,
    /// The version the package manager installed, to see that a restart is needed (P4).
    pub version: Option<String>,
}

/// `/opt/hyperbox/package.json`, written by the package. Every field may be missing.
#[derive(Deserialize, Default)]
struct Marker {
    #[serde(default)]
    update: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    version: Option<String>,
}

/// The facts the rules read. `marker` is the marker's text, read only when the running program is
/// inside the package folder (an AppImage on a computer that also has the package is not one).
pub struct Facts<'a> {
    pub explanation: Option<&'a str>,
    pub marker: Option<&'a str>,
    pub self_update: bool,
}

pub fn decide(facts: &Facts) -> Kind {
    if let Some(text) = facts.explanation.map(str::trim).filter(|t| !t.is_empty()) {
        return Kind::Package(Package {
            explanation: Some(text.to_owned()),
            label: "distribution package".into(),
            ..Package::default()
        });
    }
    if let Some(text) = facts.marker {
        // A marker that does not parse still says "a package"; it only has no command.
        let marker: Marker = serde_json::from_str(text).unwrap_or_default();
        let clean = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        return Kind::Package(Package {
            explanation: None,
            command: clean(marker.update),
            label: clean(marker.label).unwrap_or_else(|| "distribution package".into()),
            source: clean(marker.source),
            version: clean(marker.version),
        });
    }
    if facts.self_update {
        Kind::SelfUpdating
    } else {
        Kind::Source
    }
}

/// How this copy was installed, decided once from the facts of this process. Ask it only after
/// `updater::startup()` (main.rs): before it, a release has no updater yet and stays a source build.
pub fn kind() -> &'static Kind {
    static KIND: OnceLock<Kind> = OnceLock::new();
    KIND.get_or_init(|| {
        let marker = read_marker();
        decide(&Facts {
            explanation: UPDATE_EXPLANATION,
            marker: marker.as_deref(),
            self_update: self_updating(),
        })
    })
}

#[cfg(feature = "updater")]
fn self_updating() -> bool {
    crate::updater::active()
}
#[cfg(not(feature = "updater"))]
fn self_updating() -> bool {
    false
}

/// The packager turned the updater off at build time.
pub fn autoupdate_disabled() -> bool {
    disables(DISABLE_AUTOUPDATE)
}

/// Only the value `1` turns the updater off.
fn disables(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// The running program, with its links resolved.
fn current_exe() -> Option<PathBuf> {
    std::env::current_exe().ok()?.canonicalize().ok()
}

/// The marker's text, when the running program is inside the package folder.
pub fn read_marker() -> Option<String> {
    marker_for(&current_exe()?, Path::new(PACKAGE_DIR))
}

/// The marker in `dir`, when `exe` is inside `dir`.
fn marker_for(exe: &Path, dir: &Path) -> Option<String> {
    if !exe.starts_with(dir) {
        return None;
    }
    std::fs::read_to_string(dir.join(MARKER)).ok()
}

/// Whether this process is a Setup install that owns the Start menu shortcut. A portable folder
/// or a source build leaves the person's shortcuts alone.
pub fn manages_shortcut() -> bool {
    #[cfg(feature = "updater")]
    {
        crate::updater::is_installed()
    }
    #[cfg(not(feature = "updater"))]
    {
        false
    }
}

/// Rules 1 and 2 only: a package install, before the updater may start. Reads one small file.
pub fn is_package() -> bool {
    UPDATE_EXPLANATION.is_some_and(|t| !t.trim().is_empty()) || read_marker().is_some()
}

/// The version the package manager installed now, read again for P4. `None` when unknown.
pub fn installed_package_version() -> Option<String> {
    match decide(&Facts {
        explanation: None,
        marker: read_marker().as_deref(),
        self_update: false,
    }) {
        Kind::Package(p) => p.version,
        _ => None,
    }
}

/// `x.y.z` (a leading `v` and a pre-release part are ignored) as numbers; `None` if not a version.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.trim().trim_start_matches('v');
    let core = text.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (
        parts.next()??,
        parts.next().unwrap_or(Some(0))?,
        parts.next().unwrap_or(Some(0))?,
    );
    parts.next().is_none().then_some(v)
}

/// `candidate` is a newer version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// The first bullet lines of release notes in Markdown, for "What's new" (at most `max`).
pub fn note_lines(markdown: &str, max: usize) -> Vec<String> {
    markdown
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            l.strip_prefix("- ").or_else(|| l.strip_prefix("* "))
        })
        .map(|l| l.trim().replace("**", "").replace('`', ""))
        .filter(|l| !l.is_empty())
        .take(max)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUR: &str = r#"{"manager":"pacman","label":"AUR","source":"the AUR","update":"yay -Syu hyperbox-bin","version":"0.1.0"}"#;

    fn facts<'a>(
        explanation: Option<&'a str>,
        marker: Option<&'a str>,
        self_update: bool,
    ) -> Facts<'a> {
        Facts {
            explanation,
            marker,
            self_update,
        }
    }

    #[test]
    fn the_explanation_wins_over_everything() {
        let kind = decide(&facts(Some("Update with dnf"), Some(AUR), true));
        let Kind::Package(p) = kind else {
            panic!("not a package")
        };
        assert_eq!(p.explanation.as_deref(), Some("Update with dnf"));
        assert_eq!(p.command, None);
        assert_eq!(p.label, "distribution package");
    }

    #[test]
    fn a_blank_explanation_counts_as_none() {
        assert_eq!(decide(&facts(Some("  "), None, true)), Kind::SelfUpdating);
    }

    #[test]
    fn the_marker_wins_over_the_appimage() {
        let Kind::Package(p) = decide(&facts(None, Some(AUR), true)) else {
            panic!("not a package")
        };
        assert_eq!(p.command.as_deref(), Some("yay -Syu hyperbox-bin"));
        assert_eq!(p.label, "AUR");
        assert_eq!(p.source.as_deref(), Some("the AUR"));
        assert_eq!(p.version.as_deref(), Some("0.1.0"));
    }

    #[test]
    fn a_broken_marker_is_a_package_without_a_command() {
        let Kind::Package(p) = decide(&facts(None, Some("{not json"), false)) else {
            panic!("not a package")
        };
        assert_eq!(p.command, None);
        assert_eq!(p.label, "distribution package");
    }

    #[test]
    fn an_appimage_and_a_source_build() {
        // An AppImage on a computer that also has the package: `read_marker` gives no text
        // because the program is not in /opt/hyperbox, so the AppImage stays an AppImage.
        assert_eq!(decide(&facts(None, None, true)), Kind::SelfUpdating);
        assert_eq!(decide(&facts(None, None, false)), Kind::Source);
    }

    #[test]
    fn the_marker_counts_only_for_a_program_in_the_package_folder() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("opt/hyperbox");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join(MARKER), AUR).unwrap();
        assert_eq!(
            marker_for(&package.join("hyperbox"), &package).as_deref(),
            Some(AUR)
        );
        // An AppImage elsewhere on the same computer: no marker, so it stays an AppImage.
        let appimage = root.path().join("home/Applications/Hyperbox.AppImage");
        let marker = marker_for(&appimage, &package);
        assert_eq!(marker, None);
        assert_eq!(
            decide(&facts(None, marker.as_deref(), true)),
            Kind::SelfUpdating
        );
        // A folder whose name only starts with the package folder's name is not inside it.
        let sibling = root.path().join("opt/hyperbox-old/hyperbox");
        assert_eq!(marker_for(&sibling, &package), None);
        // In the folder, but the package wrote no marker.
        std::fs::remove_file(package.join(MARKER)).unwrap();
        assert_eq!(marker_for(&package.join("hyperbox"), &package), None);
    }

    #[test]
    fn a_marker_with_blank_or_missing_fields_uses_the_defaults() {
        let Kind::Package(p) = decide(&facts(
            None,
            Some(r#"{"label":" ","update":"","extra":1}"#),
            true,
        )) else {
            panic!("not a package")
        };
        assert_eq!(p.command, None);
        assert_eq!(p.label, "distribution package");
        assert_eq!(p.source, None);
        assert_eq!(p.version, None);
    }

    #[test]
    fn only_one_disables_the_updater() {
        assert!(disables(Some("1")));
        assert!(disables(Some(" 1\n")));
        assert!(!disables(None));
        assert!(!disables(Some("")));
        assert!(!disables(Some("0")));
        assert!(!disables(Some("yes")));
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("1.4"), Some((1, 4, 0)));
        assert_eq!(parse_version("0.2.0-beta.1"), Some((0, 2, 0)));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("v1.0.0", "0.10.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("garbage", "0.1.0"));
    }

    #[test]
    fn note_lines_keep_bullets_only() {
        let md = "## What's new\n\n- **Updates** install by themselves\n* `yay` support\n\nText\n- \n- third\n- fourth";
        assert_eq!(
            note_lines(md, 3),
            vec!["Updates install by themselves", "yay support", "third"]
        );
        assert!(note_lines("", 5).is_empty());
    }
}
