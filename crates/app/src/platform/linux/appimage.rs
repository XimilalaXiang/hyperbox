//! Desktop integration of the AppImage (docs/adr/0017, risk 1). An AppImage installs nothing, and
//! the person can move it. Each start from an AppImage writes the desktop entry, the D-Bus service
//! file (docs/adr/0009) and the icons into the data home, with the AppImage's path. A file that is
//! already right is not written again, so a normal start writes nothing.
//!
//! The installer (`packaging/install.sh`) runs `--register`, which writes the files, finishes the
//! desktop cache and D-Bus refreshes, and exits, so the launcher entry works before the first start.
//!
//! A desktop entry that another install wrote (from source, docs/install.md) has no
//! [`MARKER`] and stays: the AppImage does not take over the launcher of another binary.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hyperbox_core::profile;
use hyperbox_desktop::notifications::APP_ID;

/// The line that says the AppImage wrote this desktop entry.
const MARKER: &str = "X-Hyperbox-AppImage=true";

const DESKTOP_ENTRY: &str =
    include_str!("../../../../desktop/data/email.hyperbox.Hyperbox.desktop");

/// The AppImage's own path and its mount (`$APPIMAGE`, `$APPDIR`, set by the AppImage runtime).
pub struct AppImage {
    pub path: PathBuf,
    pub dir: PathBuf,
}

impl AppImage {
    /// `None` when this process does not run from an AppImage. A program that another AppImage
    /// started inherits that one's variables, so the running program must be inside `$APPDIR`.
    pub fn from_env() -> Option<Self> {
        let var = |name| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let app = Self {
            path: var("APPIMAGE")?,
            dir: var("APPDIR")?,
        };
        let exe = std::env::current_exe().ok()?;
        exe.starts_with(&app.dir).then_some(app)
    }
}

/// What [`integrate`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Integration {
    /// Every file is right.
    Done,
    /// The desktop entry of another install is there; nothing was written.
    OtherInstall,
    /// A file could not be written, or the path cannot be in a desktop entry (logged).
    Failed,
}

/// Writes what is missing or out of date in `data_home`, and runs any needed desktop refresh off
/// this thread. Failures are logged; the app still runs.
pub fn integrate(app: &AppImage, data_home: &Path) -> Integration {
    install(&app.path, appimage_icons(app), data_home)
}

/// `--register`: writes what is missing or out of date in `data_home`, refreshes the session bus,
/// icon cache and desktop database even when the files already match (so a rerun repairs a stale
/// desktop state), and waits for those refreshes to finish before returning.
pub fn register(app: &AppImage, data_home: &Path) -> Integration {
    install_with(
        &app.path,
        appimage_icons(app),
        data_home,
        Mode::Register,
        |data_home, refresh| refresh_desktop(&data_home, refresh),
    )
}

fn appimage_icons(app: &AppImage) -> impl Iterator<Item = (PathBuf, Vec<u8>)> {
    icons(&app.dir.join("usr/share/icons/hicolor"))
        .into_iter()
        .filter_map(|(rel, from)| Some((rel, fs::read(from).ok()?)))
}

/// Installs the launcher files of the program at `path` in `data_home`: the desktop entry, the
/// D-Bus service file and `icons` (paths relative to `icons/hicolor`). The AppImage and a dev
/// profile (`dev_launcher`) use it.
pub fn install(
    path: &Path,
    icons: impl Iterator<Item = (PathBuf, Vec<u8>)>,
    data_home: &Path,
) -> Integration {
    install_with(
        path,
        icons,
        data_home,
        Mode::OnStart,
        |data_home, refresh| {
            refresh_desktop(&data_home, refresh);
        },
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    /// Normal app start: refresh only what changed (or a stale icon cache), off this thread.
    OnStart,
    /// `--register` from the installer: refresh the desktop caches too when the files already
    /// match, and finish before exiting.
    Register,
}

/// Desktop caches and services to refresh after writing the launcher files.
#[derive(Debug, Default, PartialEq, Eq)]
struct Refresh {
    /// Reload the session bus (`org.freedesktop.DBus.ReloadConfig`) so `dbus-broker` sees the
    /// new or updated `.service` file without waiting for the next login.
    dbus_service: bool,
    /// Refresh `icons/hicolor` (rebuild an existing `icon-theme.cache` or update the theme
    /// folder's mtime) so launchers see the installed icons.
    icons: bool,
    /// Update `applications/mimeinfo.cache` with `update-desktop-database` so `xdg-open` finds
    /// the `mailto:` and `hyperbox:` handlers.
    desktop_database: bool,
}

impl Refresh {
    fn is_empty(&self) -> bool {
        !self.dbus_service && !self.icons && !self.desktop_database
    }
}

fn install_with<R>(
    path: &Path,
    icons: impl Iterator<Item = (PathBuf, Vec<u8>)>,
    data_home: &Path,
    mode: Mode,
    run_refresh: R,
) -> Integration
where
    R: FnOnce(PathBuf, Refresh) + Send + 'static,
{
    let Some(path) = path.to_str().filter(|p| quotable(p)) else {
        log::warn!(
            "the program's path has a character that a desktop entry cannot hold \
             (\" ` $ \\ % or a line break); move it to get a launcher entry: {}",
            path.display()
        );
        return Integration::Failed;
    };
    let entry_path = data_home.join(format!("applications/{APP_ID}.desktop"));
    if let Ok(text) = fs::read_to_string(&entry_path)
        && !ours(&text, path)
    {
        return Integration::OtherInstall;
    }
    let hicolor = data_home.join("icons/hicolor");
    let service_path = data_home.join(format!("dbus-1/services/{APP_ID}.service"));
    let service = format!("[D-BUS Service]\nName={APP_ID}\nExec=\"{path}\" --background\n");
    let entry = desktop_entry(path);

    let mut outcome = Integration::Done;
    let mut icons_changed = false;
    let mut installed_icons = Vec::new();
    for (rel, bytes) in icons {
        let file = hicolor.join(rel);
        match write_if_changed(&file, &bytes) {
            Ok(wrote) => {
                icons_changed |= wrote;
                installed_icons.push(file);
            }
            Err(e) => {
                log::warn!("cannot write {}: {e}", file.display());
                outcome = Integration::Failed;
            }
        }
    }

    let mut service_ok = false;
    let mut service_changed = false;
    match write_if_changed(&service_path, service.as_bytes()) {
        Ok(wrote) => {
            service_ok = true;
            service_changed = wrote;
        }
        Err(e) => {
            log::warn!("cannot write {}: {e}", service_path.display());
            outcome = Integration::Failed;
        }
    }

    // The desktop entry goes last: it is what the launcher shows, and it names the others.
    let mut entry_ok = false;
    let mut entry_changed = false;
    match write_if_changed(&entry_path, entry.as_bytes()) {
        Ok(wrote) => {
            entry_ok = true;
            entry_changed = wrote;
        }
        Err(e) => {
            log::warn!("cannot write {}: {e}", entry_path.display());
            outcome = Integration::Failed;
        }
    }

    let refresh = Refresh {
        dbus_service: service_changed || (mode == Mode::Register && service_ok),
        icons: !installed_icons.is_empty()
            && (icons_changed
                || mode == Mode::Register
                || icon_cache_is_stale(&hicolor, &installed_icons)),
        desktop_database: entry_changed || (mode == Mode::Register && entry_ok),
    };
    if !refresh.is_empty() {
        let data_home = data_home.to_owned();
        match mode {
            Mode::OnStart => {
                std::thread::spawn(move || run_refresh(data_home, refresh));
            }
            Mode::Register => run_refresh(data_home, refresh),
        }
    }
    outcome
}

fn refresh_desktop(data_home: &Path, refresh: Refresh) {
    refresh_desktop_with(data_home, refresh, None, reload_dbus_session);
}

fn refresh_desktop_with(
    data_home: &Path,
    refresh: Refresh,
    path_env: Option<&OsStr>,
    reload_dbus: impl FnOnce() -> Result<(), String>,
) {
    if refresh.dbus_service
        && let Err(e) = reload_dbus()
    {
        log::warn!("cannot reload the D-Bus session bus: {e}");
    }
    if refresh.icons {
        refresh_icon_cache(&data_home.join("icons/hicolor"), path_env);
    }
    if refresh.desktop_database {
        index_handlers(&data_home.join("applications"), path_env);
    }
}

fn reload_dbus_session() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        hyperbox_desktop::linux::application::reload_service_files().map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(())
    }
}

/// True when `hicolor/icon-theme.cache` exists, GTK still trusts it (`dir_mtime <= cache_mtime`),
/// and at least one installed icon is newer than the cache. That leaves the launcher with a blank
/// icon even after a reboot until the cache is rebuilt or invalidated.
fn icon_cache_is_stale(hicolor: &Path, icons: &[PathBuf]) -> bool {
    let Ok(cache_mtime) = fs::metadata(hicolor.join("icon-theme.cache")).and_then(|m| m.modified())
    else {
        return false;
    };
    let dir_mtime = fs::metadata(hicolor).and_then(|m| m.modified()).ok();
    if dir_mtime.is_some_and(|dir| whole_secs(dir) > whole_secs(cache_mtime)) {
        return false;
    }
    icons.iter().any(|icon| {
        fs::metadata(icon)
            .and_then(|m| m.modified())
            .is_ok_and(|mtime| mtime > cache_mtime)
    })
}

fn whole_secs(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Refreshes `hicolor` so launchers (GNOME Shell, GTK, KDE) pick up new or replaced icons.
///
/// When `icon-theme.cache` exists, GTK trusts it while `cache.mtime >= hicolor.mtime` and skips
/// scanning the icon subfolders. Rebuilding it with `gtk-update-icon-cache` (or
/// `gtk4-update-icon-cache`) puts the new icons in the cache; without either tool, bumping
/// `hicolor`'s mtime past the cache's makes GTK ignore the stale cache. When no cache exists,
/// touching `hicolor` notifies desktops per the Icon Theme Specification without creating a cache
/// file that could hide icons installed later by other apps.
fn refresh_icon_cache(hicolor: &Path, path_env: Option<&OsStr>) {
    let cache = hicolor.join("icon-theme.cache");
    if let Ok(cache_mtime) = fs::metadata(&cache).and_then(|m| m.modified()) {
        let args = [
            OsStr::new("-f"),
            OsStr::new("-t"),
            OsStr::new("-q"),
            hicolor.as_os_str(),
        ];
        let rebuilt = ["gtk-update-icon-cache", "gtk4-update-icon-cache"]
            .into_iter()
            .any(|tool| run_tool(tool, &args, path_env));
        if !rebuilt {
            // GTK compares whole-second `st_mtime`, so bump at least one full second past the
            // stale cache's mtime.
            let target = SystemTime::now().max(cache_mtime + Duration::from_secs(1));
            touch_dir(hicolor, target);
        }
    } else if hicolor.is_dir() {
        touch_dir(hicolor, SystemTime::now());
    }
}

/// `xdg-open` finds the app for a `hyperbox:` link in the folder's `mimeinfo.cache`, which
/// `update-desktop-database` writes. Best effort: without the tool, desktops that read the entries
/// themselves (GIO, the portal) still find it.
fn index_handlers(applications: &Path, path_env: Option<&OsStr>) {
    let _ = run_tool(
        "update-desktop-database",
        &[applications.as_os_str()],
        path_env,
    );
}

fn run_tool(program: &str, args: &[&OsStr], path_env: Option<&OsStr>) -> bool {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(path) = path_env {
        cmd.env("PATH", path);
    }
    cmd.status().is_ok_and(|s| s.success())
}

fn touch_dir(dir: &Path, time: SystemTime) {
    let result = fs::File::open(dir).and_then(|f| f.set_modified(time));
    if let Err(e) = result {
        log::warn!("cannot update timestamp of {}: {e}", dir.display());
    }
}

/// An entry that this AppImage wrote: it has the [`MARKER`], or it names the AppImage (a tool that
/// edits desktop entries may drop the marker, and then `DBusActivatable` too).
fn ours(entry: &str, path: &str) -> bool {
    entry
        .lines()
        .any(|l| l == MARKER || l == format!("TryExec={path}"))
        || entry.contains(&format!("\"{path}\""))
}

/// The installed desktop entry, with each `Exec=hyperbox` naming the program, and the profile's
/// icon. A dev profile's name says which profile it is ("Hyperbox (Devel)").
///
/// A launcher that ignores `DBusActivatable` runs `Exec`. Starting the AppImage (mount, load,
/// find the running Hyperbox, hand over) takes seconds, so `Exec` asks the running Hyperbox over
/// D-Bus first (`gapplication`, about 3 ms; the bus starts Hyperbox with the service file when it
/// does not run) and starts the AppImage only when that fails, also when `gapplication` is
/// missing. The script is one double-quoted argument: desktop entries quote only with `"`, and
/// in it `"` and `$` are `\\"` and `\\$` (the string escape, then the quoting escape). The path is
/// `$0`, so it needs no quoting in the script. A link (`%u`, a `mailto:` link) comes after the
/// path, as `x`: `gapplication launch` sends it in `Open`, and the AppImage takes it as an
/// argument.
fn desktop_entry(path: &str) -> String {
    let mut out = String::new();
    for line in DESKTOP_ENTRY.lines() {
        match line.strip_prefix("Exec=hyperbox") {
            Some(args) => {
                let (args, link) = match args.strip_suffix(" %u") {
                    Some(args) => (args, " %u"),
                    None => (args, ""),
                };
                let links = if link.is_empty() {
                    ""
                } else {
                    " \\\\\"\\\\$@\\\\\""
                };
                let bus = match args {
                    "" => Some(format!("launch {APP_ID}{links}")),
                    " --compose" => Some(format!("action {APP_ID} compose")),
                    _ => None,
                };
                out.push_str(&match bus {
                    Some(bus) => format!(
                        "Exec=sh -c \"gapplication {bus} 2>/dev/null || exec \\\\\"\\\\$0\\\\\"{args}{links}\" \"{path}\"{link}"
                    ),
                    None => format!("Exec=\"{path}\"{args}{link}"),
                });
            }
            None if line == "Name=Hyperbox" && !profile::RELEASE => {
                out.push_str(&format!("Name=Hyperbox ({})", profile::NAME));
            }
            None if line.starts_with("Icon=") => out.push_str(&format!("Icon={APP_ID}")),
            // A dev profile opens with its own scheme, so a sign-in page brings back the build
            // that opened it.
            None if line.starts_with("MimeType=") => out.push_str(&line.replace(
                "x-scheme-handler/hyperbox;",
                &format!("x-scheme-handler/{};", profile::URL_SCHEME),
            )),
            None => out.push_str(line),
        }
        out.push('\n');
        if line == "[Desktop Entry]" {
            out.push_str(&format!("TryExec={path}\n{MARKER}\n"));
        }
    }
    out
}

/// A path that fits in double quotes in a desktop entry and a D-Bus service file without escapes.
fn quotable(path: &str) -> bool {
    !path.contains(['"', '`', '$', '\\', '%', '\n', '\r'])
}

/// Every file under `root`, as (path relative to `root`, full path).
fn icons(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => dirs.push(path),
                Ok(t) if t.is_file() => {
                    if let Ok(rel) = path.strip_prefix(root) {
                        found.push((rel.to_owned(), path));
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// Writes through a temporary file and a rename, so a cut leaves the old file or the new one.
/// `true` when it wrote.
fn write_if_changed(file: &Path, bytes: &[u8]) -> io::Result<bool> {
    if fs::read(file).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    fs::create_dir_all(file.parent().expect("a file in a folder"))?;
    let tmp = file.with_extension("hyperbox-tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, file)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Setup {
        _dir: tempfile::TempDir,
        data: PathBuf,
        mount: PathBuf,
    }

    impl Setup {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let mount = dir.path().join("mount");
            let icon = mount.join(format!("usr/share/icons/hicolor/48x48/apps/{APP_ID}.png"));
            fs::create_dir_all(icon.parent().unwrap()).unwrap();
            fs::write(&icon, b"png").unwrap();
            Self {
                data: dir.path().join("data"),
                mount,
                _dir: dir,
            }
        }

        fn run(&self, path: &str) -> Integration {
            self.run_with(path, Mode::OnStart).0
        }

        fn run_with(&self, path: &str, mode: Mode) -> (Integration, Option<Refresh>) {
            use std::sync::{Arc, Mutex};
            let app = AppImage {
                path: path.into(),
                dir: self.mount.clone(),
            };
            let planned = Arc::new(Mutex::new(None));
            let (tx, rx) = std::sync::mpsc::channel();
            let slot = Arc::clone(&planned);
            let outcome = install_with(
                &app.path,
                appimage_icons(&app),
                &self.data,
                mode,
                move |_, refresh| {
                    *slot.lock().unwrap() = Some(refresh);
                    let _ = tx.send(());
                },
            );
            if mode == Mode::OnStart {
                // Wait for the spawned refresh thread (if any) before returning so tests never
                // race with `TempDir::drop`.
                let _ = rx.recv_timeout(Duration::from_secs(2));
            }
            let refresh = planned.lock().unwrap().take();
            (outcome, refresh)
        }

        fn read(&self, rel: &str) -> String {
            fs::read_to_string(self.data.join(rel)).unwrap_or_default()
        }

        fn entry(&self) -> String {
            self.read(&format!("applications/{APP_ID}.desktop"))
        }

        fn service(&self) -> String {
            self.read(&format!("dbus-1/services/{APP_ID}.service"))
        }
    }

    #[test]
    fn the_first_start_installs_the_launcher_files_with_the_appimage_path() {
        let s = Setup::new();
        assert_eq!(
            s.run("/home/me/Apps/Hyperbox x86_64.AppImage"),
            Integration::Done
        );
        let entry = s.entry();
        let app = "\"/home/me/Apps/Hyperbox x86_64.AppImage\"";
        assert!(
            entry.contains(&format!(
                "\nExec=sh -c \"gapplication launch {APP_ID} \\\\\"\\\\$@\\\\\" 2>/dev/null || exec \\\\\"\\\\$0\\\\\" \\\\\"\\\\$@\\\\\"\" {app} %u\n"
            )),
            "{entry}"
        );
        // Mail links, and this profile's own scheme (the sign-in pages' "Open Hyperbox").
        assert!(
            entry.contains(&format!(
                "\nMimeType=x-scheme-handler/mailto;x-scheme-handler/{};\n",
                profile::URL_SCHEME
            )),
            "{entry}"
        );
        assert!(entry.contains(&format!(
            "\nExec=sh -c \"gapplication action {APP_ID} compose 2>/dev/null || exec \\\\\"\\\\$0\\\\\" --compose\" {app}\n"
        )));
        assert!(entry.contains("TryExec=/home/me/Apps/Hyperbox x86_64.AppImage\n"));
        assert!(entry.contains("DBusActivatable=true"));
        assert!(!entry.contains("Exec=hyperbox"));
        assert_eq!(
            s.service(),
            format!(
                "[D-BUS Service]\nName={APP_ID}\nExec=\"/home/me/Apps/Hyperbox x86_64.AppImage\" --background\n"
            )
        );
        assert_eq!(
            s.read(&format!("icons/hicolor/48x48/apps/{APP_ID}.png")),
            "png"
        );
    }

    #[test]
    fn a_moved_appimage_updates_the_files_and_an_unmoved_one_writes_nothing() {
        let s = Setup::new();
        s.run("/opt/a/Hyperbox.AppImage");
        let entry = s.data.join(format!("applications/{APP_ID}.desktop"));
        let written = fs::metadata(&entry).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        s.run("/opt/a/Hyperbox.AppImage");
        assert_eq!(fs::metadata(&entry).unwrap().modified().unwrap(), written);

        s.run("/opt/b/Hyperbox.AppImage");
        assert!(s.entry().contains("\" \"/opt/b/Hyperbox.AppImage\"\n"));
        assert!(!s.entry().contains("/opt/a/"));
        assert!(
            s.service()
                .contains("Exec=\"/opt/b/Hyperbox.AppImage\" --background")
        );
    }

    #[test]
    fn the_entry_of_another_install_stays() {
        let s = Setup::new();
        let entry = s.data.join(format!("applications/{APP_ID}.desktop"));
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, DESKTOP_ENTRY).unwrap();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::OtherInstall);
        assert_eq!(s.entry(), DESKTOP_ENTRY);
        assert_eq!(s.service(), "");
    }

    #[test]
    fn an_entry_that_a_tool_rewrote_is_written_again() {
        let s = Setup::new();
        s.run("/opt/a/Hyperbox.AppImage");
        let entry = s.data.join(format!("applications/{APP_ID}.desktop"));
        let edited = s
            .entry()
            .lines()
            .filter(|l| *l != MARKER && *l != "DBusActivatable=true")
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(&entry, edited).unwrap();
        fs::write(
            s.data.join(format!("dbus-1/services/{APP_ID}.service")),
            "[D-BUS Service]\nExec=/home/me/.local/bin/hyperbox --background\n",
        )
        .unwrap();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::Done);
        assert!(s.entry().contains("\nDBusActivatable=true\n"));
        assert!(s.entry().contains(&format!("\n{MARKER}\n")));
        assert!(
            s.service()
                .contains("Exec=\"/opt/a/Hyperbox.AppImage\" --background")
        );
    }

    /// The arguments of an `Exec` value as the desktop entry spec reads them: the string escapes,
    /// then the quoting. It fails on what the spec does not allow (GLib rejects the entry).
    fn exec_argv(value: &str) -> Vec<String> {
        let mut text = String::new();
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('\\') => text.push('\\'),
                    Some('s') => text.push(' '),
                    other => panic!("not a string escape: \\{other:?} in {value}"),
                },
                c => text.push(c),
            }
        }
        let (mut args, mut arg, mut quoted, mut started) = (vec![], String::new(), false, false);
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match (quoted, c) {
                (true, '"') => quoted = false,
                (true, '\\') => match chars.next() {
                    Some(c @ ('"' | '`' | '$' | '\\')) => arg.push(c),
                    other => panic!("not a quoting escape: \\{other:?} in {value}"),
                },
                (true, '`' | '$') => panic!("unescaped {c} in a quoted argument: {value}"),
                (true, c) => arg.push(c),
                (false, '"') => (quoted, started) = (true, true),
                (false, ' ') if started => {
                    args.push(std::mem::take(&mut arg));
                    started = false;
                }
                (false, ' ') => {}
                (false, c) => {
                    arg.push(c);
                    started = true;
                }
            }
        }
        assert!(!quoted, "an open quote: {value}");
        if started {
            args.push(arg);
        }
        args
    }

    /// Runs each `Exec` of the entry with a fake `gapplication` (or none) and a fake AppImage, in
    /// an environment with only a private PATH: no session bus, so no real Hyperbox is reached.
    #[test]
    fn exec_asks_the_running_hyperbox_first_and_falls_back_to_the_appimage() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = |path: &Path, body: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let log = dir.path().join("log");
        let app = dir.path().join("My Apps/Hyperbox.AppImage");
        script(
            &app,
            &format!("echo \"appimage $*\" >> '{}'", log.display()),
        );
        let entry = desktop_entry(app.to_str().unwrap());
        let execs: Vec<&str> = entry
            .lines()
            .filter_map(|l| l.strip_prefix("Exec="))
            .collect();
        assert_eq!(execs.len(), 2, "{entry}");

        // A launcher puts the link in place of `%u`, or leaves `%u` out without one.
        let link = "mailto:sam@example.com?subject=Plans%20$HOME&body=a%0Ab";
        let runs = [(execs[0], Some(link)), (execs[0], None), (execs[1], None)];
        let fallback = [
            format!("appimage {link}"),
            "appimage ".to_owned(),
            "appimage --compose".to_owned(),
        ];
        for (gapplication, expected) in [
            (
                Some("exit 0"),
                [
                    format!("gapplication launch {APP_ID} {link}"),
                    format!("gapplication launch {APP_ID}"),
                    format!("gapplication action {APP_ID} compose"),
                ],
            ),
            (Some("exit 1"), fallback.clone()),
            (None, fallback.clone()),
        ] {
            let bin = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink("/bin/sh", bin.path().join("sh")).unwrap();
            if let Some(body) = gapplication {
                let body = format!("echo \"gapplication $*\" >> '{}'; {body}", log.display());
                script(&bin.path().join("gapplication"), &body);
            }
            for ((exec, link), expected) in runs.iter().zip(expected) {
                let _ = fs::remove_file(&log);
                let argv: Vec<String> = exec_argv(exec)
                    .into_iter()
                    .filter_map(|arg| match arg.as_str() {
                        "%u" => link.map(str::to_owned),
                        _ => Some(arg),
                    })
                    .collect();
                let status = std::process::Command::new(&argv[0])
                    .args(&argv[1..])
                    .env_clear()
                    .env("PATH", bin.path())
                    .status()
                    .unwrap();
                assert!(status.success(), "{exec}");
                let ran = fs::read_to_string(&log).unwrap();
                assert_eq!(
                    ran.lines().last(),
                    Some(expected.as_str()),
                    "{exec}: {ran:?}"
                );
                assert_eq!(
                    ran.lines().count(),
                    1 + usize::from(gapplication == Some("exit 1"))
                );
            }
        }
    }

    #[test]
    fn a_path_a_desktop_entry_cannot_quote_installs_nothing() {
        for path in [
            "/home/me/$HOME/H.AppImage",
            "/a\"b/H.AppImage",
            "/x/100%/H.AppImage",
        ] {
            let s = Setup::new();
            assert_eq!(s.run(path), Integration::Failed, "{path}");
            assert_eq!(
                (s.entry(), s.service()),
                (String::new(), String::new()),
                "{path}"
            );
        }
    }

    fn write_script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn first_start_plans_all_refreshes_and_unmoved_healthy_start_plans_none() {
        let s = Setup::new();
        let (outcome, refresh) = s.run_with("/opt/a/Hyperbox.AppImage", Mode::OnStart);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(
            refresh,
            Some(Refresh {
                dbus_service: true,
                icons: true,
                desktop_database: true,
            })
        );

        let (outcome, refresh) = s.run_with("/opt/a/Hyperbox.AppImage", Mode::OnStart);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(refresh, None);

        let (outcome, refresh) = s.run_with("/opt/b/Hyperbox.AppImage", Mode::OnStart);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(
            refresh,
            Some(Refresh {
                dbus_service: true,
                icons: false,
                desktop_database: true,
            })
        );
    }

    #[test]
    fn register_waits_for_refresh_and_repairs_unchanged_files() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let s = Setup::new();
        let app = AppImage {
            path: "/opt/a/Hyperbox.AppImage".into(),
            dir: s.mount.clone(),
        };
        let finished = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&finished);
        let outcome = install_with(
            &app.path,
            appimage_icons(&app),
            &s.data,
            Mode::Register,
            move |_, _| {
                std::thread::sleep(Duration::from_millis(30));
                flag.store(true, Ordering::SeqCst);
            },
        );
        assert_eq!(outcome, Integration::Done);
        assert!(
            finished.load(Ordering::SeqCst),
            "--register must wait for desktop refreshes before returning"
        );

        // Re-running --register when files already match still refreshes the session bus, icon
        // cache and desktop database so an installer rerun repairs stale desktop state.
        let (outcome, refresh) = s.run_with("/opt/a/Hyperbox.AppImage", Mode::Register);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(
            refresh,
            Some(Refresh {
                dbus_service: true,
                icons: true,
                desktop_database: true,
            })
        );

        // Another install's desktop entry is left alone and triggers no refresh.
        let other = Setup::new();
        let entry = other.data.join(format!("applications/{APP_ID}.desktop"));
        fs::create_dir_all(entry.parent().unwrap()).unwrap();
        fs::write(&entry, DESKTOP_ENTRY).unwrap();
        let (outcome, refresh) = other.run_with("/opt/a/Hyperbox.AppImage", Mode::Register);
        assert_eq!(outcome, Integration::OtherInstall);
        assert_eq!(refresh, None);
    }

    #[test]
    fn stale_icon_theme_cache_triggers_refresh_even_when_icons_are_unchanged() {
        let s = Setup::new();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::Done);
        let hicolor = s.data.join("icons/hicolor");
        let cache = hicolor.join("icon-theme.cache");
        let old = SystemTime::now() - Duration::from_secs(120);
        fs::write(&cache, b"stale").unwrap();
        fs::File::options()
            .write(true)
            .open(&cache)
            .unwrap()
            .set_modified(old)
            .unwrap();
        touch_dir(&hicolor, old);

        let (outcome, refresh) = s.run_with("/opt/a/Hyperbox.AppImage", Mode::OnStart);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(
            refresh,
            Some(Refresh {
                dbus_service: false,
                icons: true,
                desktop_database: false,
            })
        );

        // Once the cache is rebuilt (newer than the icons), a normal start does nothing.
        let fresh = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&cache)
            .unwrap()
            .set_modified(fresh)
            .unwrap();
        let (outcome, refresh) = s.run_with("/opt/a/Hyperbox.AppImage", Mode::OnStart);
        assert_eq!(outcome, Integration::Done);
        assert_eq!(refresh, None);
    }

    #[test]
    fn refresh_rebuilds_existing_icon_cache_with_gtk_or_gtk4_tool() {
        let s = Setup::new();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::Done);
        let hicolor = s.data.join("icons/hicolor");
        fs::write(hicolor.join("icon-theme.cache"), b"stale").unwrap();

        let bin = tempfile::tempdir().unwrap();
        let log = bin.path().join("calls.log");
        write_script(
            &bin.path().join("gtk-update-icon-cache"),
            &format!("echo \"gtk $*\" >> '{}'", log.display()),
        );
        write_script(
            &bin.path().join("gtk4-update-icon-cache"),
            &format!("echo \"gtk4 $*\" >> '{}'", log.display()),
        );
        write_script(
            &bin.path().join("update-desktop-database"),
            &format!("echo \"desktop $*\" >> '{}'", log.display()),
        );

        let mut reloaded = false;
        refresh_desktop_with(
            &s.data,
            Refresh {
                dbus_service: true,
                icons: true,
                desktop_database: true,
            },
            Some(bin.path().as_os_str()),
            || {
                reloaded = true;
                Ok(())
            },
        );
        assert!(reloaded);
        let calls = fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = calls.lines().collect();
        assert_eq!(
            lines,
            [
                format!("gtk -f -t -q {}", hicolor.display()),
                format!("desktop {}", s.data.join("applications").display()),
            ]
        );

        // When gtk-update-icon-cache fails, fall back to gtk4-update-icon-cache.
        let _ = fs::remove_file(&log);
        write_script(&bin.path().join("gtk-update-icon-cache"), "exit 1");
        refresh_desktop_with(
            &s.data,
            Refresh {
                dbus_service: false,
                icons: true,
                desktop_database: false,
            },
            Some(bin.path().as_os_str()),
            || Ok(()),
        );
        let calls = fs::read_to_string(&log).unwrap();
        assert_eq!(
            calls.lines().collect::<Vec<_>>(),
            [format!("gtk4 -f -t -q {}", hicolor.display())]
        );
    }

    #[test]
    fn refresh_invalidates_stale_icon_cache_by_bumping_dir_mtime_without_cache_tools() {
        let s = Setup::new();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::Done);
        let hicolor = s.data.join("icons/hicolor");
        let cache = hicolor.join("icon-theme.cache");
        let old = SystemTime::now() - Duration::from_secs(60);
        fs::write(&cache, b"stale").unwrap();
        fs::File::options()
            .write(true)
            .open(&cache)
            .unwrap()
            .set_modified(old)
            .unwrap();
        touch_dir(&hicolor, old);

        let empty_bin = tempfile::tempdir().unwrap();
        refresh_icon_cache(&hicolor, Some(empty_bin.path().as_os_str()));

        let dir_mtime = fs::metadata(&hicolor).unwrap().modified().unwrap();
        let cache_mtime = fs::metadata(&cache).unwrap().modified().unwrap();
        assert!(
            whole_secs(dir_mtime) > whole_secs(cache_mtime),
            "hicolor mtime must exceed stale cache mtime in whole seconds"
        );
        let icon = hicolor.join(format!("48x48/apps/{APP_ID}.png"));
        assert!(!icon_cache_is_stale(&hicolor, &[icon]));

        // Even when cache_mtime is in the current second, bumping still advances at least 1 s.
        let now = SystemTime::now();
        fs::File::options()
            .write(true)
            .open(&cache)
            .unwrap()
            .set_modified(now)
            .unwrap();
        touch_dir(&hicolor, now);
        refresh_icon_cache(&hicolor, Some(empty_bin.path().as_os_str()));
        let dir_mtime = fs::metadata(&hicolor).unwrap().modified().unwrap();
        let cache_mtime = fs::metadata(&cache).unwrap().modified().unwrap();
        assert!(whole_secs(dir_mtime) > whole_secs(cache_mtime));
    }

    #[test]
    fn refresh_touches_hicolor_without_creating_icon_cache_when_none_exists() {
        let s = Setup::new();
        assert_eq!(s.run("/opt/a/Hyperbox.AppImage"), Integration::Done);
        let hicolor = s.data.join("icons/hicolor");
        let old = SystemTime::now() - Duration::from_secs(120);
        touch_dir(&hicolor, old);

        let bin = tempfile::tempdir().unwrap();
        let marker = bin.path().join("ran");
        write_script(
            &bin.path().join("gtk-update-icon-cache"),
            &format!("echo ran > '{}'", marker.display()),
        );
        write_script(
            &bin.path().join("gtk4-update-icon-cache"),
            &format!("echo ran > '{}'", marker.display()),
        );

        refresh_icon_cache(&hicolor, Some(bin.path().as_os_str()));
        assert!(!marker.exists(), "must not create a new icon-theme.cache");
        assert!(!hicolor.join("icon-theme.cache").exists());
        let dir_mtime = fs::metadata(&hicolor).unwrap().modified().unwrap();
        assert!(whole_secs(dir_mtime) > whole_secs(old));
    }
}
