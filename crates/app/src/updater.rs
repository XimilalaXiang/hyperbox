//! Updates of a release through Velopack (docs/adr/0017): the AppImage on Linux, the app bundle
//! on macOS. Only a release that `vpk pack` made has an install context (the AppImage's
//! `usr/bin/UpdateNix`, `usr/bin/sq.version` and `$APPIMAGE`; the bundle's `UpdateMac`); a
//! source build or a package has none, and then nothing here does anything.
//!
//! `updates.rs` drives it from its worker thread: a check, a download with progress, and the
//! choice to apply the update when the app quits (with or without starting it again). The new
//! release replaces the old one after the process ends; if the app did not quit cleanly, the
//! next start applies it first.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};

use velopack::sources::{AutoSource, GithubSource, UpdateSource};
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, VelopackApp};

/// The public repo whose GitHub releases hold the packages and the `releases.linux.json` feed.
const FEED: &str = "https://github.com/daedlock/hyperbox";
/// Another feed (a folder or a URL), to test an update before a release.
const FEED_OVERRIDE: &str = "HYPERBOX_UPDATE_FEED";

static MANAGER: OnceLock<UpdateManager> = OnceLock::new();
/// The update found by the last check, kept for the download.
static FOUND: Mutex<Option<UpdateInfo>> = Mutex::new(None);
static METERED: AtomicBool = AtomicBool::new(false);

/// What happens to a downloaded update when the app quits.
#[derive(Clone, Copy, PartialEq)]
#[repr(u8)]
pub enum OnQuit {
    /// It waits ("Install updates automatically" off, and nobody asked).
    Keep = 0,
    /// It replaces the release; the app does not start again.
    Apply = 1,
    /// It replaces the release and starts it ("Restart to update").
    Restart = 2,
}
static ON_QUIT: AtomicU8 = AtomicU8::new(OnQuit::Apply as u8);

/// A version in the feed that is newer than this one.
pub struct Found {
    pub version: String,
    pub size: u64,
    pub notes: String,
}

/// The desktop's network portal says whether the connection is metered (`service.rs`).
pub fn set_metered(metered: bool) {
    METERED.store(metered, Ordering::Relaxed);
}

pub fn metered() -> bool {
    METERED.load(Ordering::Relaxed)
}

/// The first call in `main()`, before any thread exists. Runs Velopack's install and update
/// hooks (they exit the process), and applies an update that the last run downloaded but did
/// not apply (the app then starts again in its new version). Not called for a package install
/// or a build with `HYPERBOX_DISABLE_AUTOUPDATE=1` (`install.rs`).
pub fn startup() {
    let manager = match std::env::var(FEED_OVERRIDE) {
        Ok(feed) if !feed.is_empty() => new_manager(AutoSource::new(&feed)),
        _ => new_manager(GithubSource::new(FEED, None, false)),
    };
    let Some(manager) = manager else {
        return;
    };
    let app = VelopackApp::build();
    // Velopack has the hook only on Windows, where an uninstall runs it.
    #[cfg(windows)]
    let app = app.on_before_uninstall_fast_callback(|_| crate::platform::current().uninstall());
    let mut app = app;
    app.run();
    let _ = MANAGER.set(manager);
}

/// `None` when this process has no Velopack install context.
fn new_manager(source: impl UpdateSource + 'static) -> Option<UpdateManager> {
    UpdateManager::new(source, None, None).ok()
}

/// This release can update itself: Velopack found its install context.
pub fn active() -> bool {
    MANAGER.get().is_some()
}

/// This is a Setup install, not a portable zip.
pub fn is_installed() -> bool {
    MANAGER
        .get()
        .is_some_and(|manager| !manager.get_is_portable())
}

/// One request to the feed. `Ok(None)`: this is the newest version.
pub fn check() -> Result<Option<Found>, String> {
    let manager = MANAGER.get().ok_or("no updater")?;
    match manager.check_for_updates().map_err(|e| e.to_string())? {
        UpdateCheck::UpdateAvailable(update) => {
            let asset = &update.TargetFullRelease;
            let found = Found {
                version: asset.Version.clone(),
                size: asset.Size,
                notes: asset.NotesMarkdown.clone(),
            };
            *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(*update);
            Ok(Some(found))
        }
        UpdateCheck::NoUpdateAvailable | UpdateCheck::RemoteIsEmpty => Ok(None),
    }
}

/// Downloads the update the last check found; `progress` gets 0–100.
pub fn download(progress: impl Fn(i16) + Send + 'static) -> Result<(), String> {
    let manager = MANAGER.get().ok_or("no updater")?;
    let update = FOUND
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or("nothing to download")?;
    let (tx, rx) = mpsc::channel::<i16>();
    let reporter = std::thread::spawn(move || {
        for p in rx {
            progress(p);
        }
    });
    let result = manager
        .download_updates(&update, Some(tx))
        .map_err(|e| e.to_string());
    let _ = reporter.join();
    result
}

/// The version that is downloaded and waits for the quit, if any.
pub fn pending() -> Option<String> {
    MANAGER
        .get()?
        .get_update_pending_restart()
        .map(|a| a.Version)
}

pub fn set_on_quit(on_quit: OnQuit) {
    ON_QUIT.store(on_quit as u8, Ordering::Relaxed);
}

/// Called as the app quits: a downloaded version replaces the release once this process ends,
/// unless it must wait ("Install updates automatically" off and nobody pressed "Restart to
/// update"). With a restart, Velopack starts the new release when it is done.
pub fn apply_on_quit() {
    let Some(manager) = MANAGER.get() else {
        return;
    };
    let Some(update) = manager.get_update_pending_restart() else {
        return;
    };
    let on_quit = ON_QUIT.load(Ordering::Relaxed);
    if on_quit == OnQuit::Keep as u8 {
        return;
    }
    let restart = on_quit == OnQuit::Restart as u8;
    crate::analytics::update_applying(&update.Version);
    if let Err(e) =
        manager.wait_exit_then_apply_updates(&update, true, restart, Vec::<String>::new())
    {
        log::error!("cannot apply Hyperbox {}: {e}", update.Version);
    }
}
