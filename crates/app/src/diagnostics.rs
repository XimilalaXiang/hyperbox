//! What a person attaches to a bug report: the log files, the crash reports and the hang
//! reports with their stacks, in the profile's logs folder (`hyperbox_core::profile::logs`), without personal data.
//! docs/adr/0018, docs/bug-report.md.

mod crash;
mod hang;
mod logger;
mod qt;
pub mod redact;
mod stacks;

pub use stacks::{native_stack, run_started};

use std::ffi::{CStr, c_char};
use std::path::Path;

use hyperbox_core::profile;
use hyperbox_desktop::info;

use crate::install::{self, Kind};
use crate::platform;

unsafe extern "C" {
    /// Qt's runtime version (`qtversion.h`, `extern "C"` in a Qt without a namespace).
    fn qVersion() -> *const c_char;
}

/// The app's start: the logger (stderr and the log file), the crash report hook, the stack of a
/// fatal signal, and a note of the crash reports since the last start. Call it first in `main`.
pub fn start() {
    let dir = profile::logs();
    logger::init(Some(&dir));
    qt::install();
    let system = system();
    log::info!("{}", system.trim_end().replace('\n', "; "));
    crash::install_hook(dir.clone(), system);
    stacks::start(&dir);
    crash::note_earlier(&dir);
    stacks::note_earlier(&dir);
}

/// The clean end of a run.
pub fn ended() {
    stacks::ended(&profile::logs());
}

/// Writes a hang report with the GUI thread's stack when the window stops answering. Call after
/// the QGuiApplication exists, from the GUI thread.
pub fn watch_hangs() {
    if let Err(e) = hyperbox_crash::watch_thread() {
        log::warn!("hang reports without a stack: {e}");
    }
    hang::start(profile::logs(), system());
}

/// The logger on stderr only, for the tool binaries (captures, benchmarks).
pub fn start_stderr() {
    logger::init(None);
}

/// The version and the system, one `name: value` line each, for the log and crash reports.
fn system() -> String {
    let profile = if profile::RELEASE {
        "release"
    } else {
        profile::NAME
    };
    let install = match install::kind() {
        Kind::Package(_) => "package",
        Kind::SelfUpdating => platform::current().install_label(),
        Kind::Source => "source build",
    };
    let (desktop, session) = info::desktop_session();
    format!(
        "version: Hyperbox {} ({profile} profile, {install})\n\
         os: {}; {}\n\
         qt: {}\n\
         desktop: {desktop} ({session})\n",
        hyperbox_core::version(),
        info::os_name(),
        kernel(),
        qt_version(),
    )
}

/// The bug report form on GitHub, with the version, the install type and the system filled in
/// (`.github/ISSUE_TEMPLATE/bug_report.yml`: a field takes the query value of its id).
pub fn report_url() -> String {
    let install = match install::kind() {
        Kind::Package(_) => "AUR (hyperbox-bin)".to_owned(),
        Kind::SelfUpdating => {
            format!(
                "{} (install script or download)",
                platform::current().install_label()
            )
        }
        Kind::Source => "Source build".to_owned(),
    };
    let (desktop, session) = info::desktop_session();
    let mut url =
        url::Url::parse("https://github.com/daedlock/hyperbox/issues/new").expect("a valid URL");
    url.query_pairs_mut()
        .append_pair("template", "bug_report.yml")
        .append_pair("version", hyperbox_core::version())
        .append_pair("install", &install)
        .append_pair(
            "system",
            &format!("{}, {desktop} on {session}", info::os_name()),
        );
    url.into()
}

/// The logs folder as a person types it (`~/.hyperbox/logs`).
pub fn logs_folder() -> String {
    typed_path(&profile::logs())
}

/// A path as a person types it: the home folder is `~`.
pub fn typed_path(path: &Path) -> String {
    std::env::home_dir()
        .and_then(|home| {
            path.strip_prefix(home)
                .ok()
                .map(|rest| format!("~/{}", rest.display()))
        })
        .unwrap_or_else(|| path.display().to_string())
}

/// The kernel's name, release and machine, as `uname -srm` prints them.
#[cfg(unix)]
fn kernel() -> String {
    // SAFETY: `uname` fills the zeroed struct; each field is a NUL-terminated string.
    unsafe {
        let mut name: libc::utsname = std::mem::zeroed();
        if libc::uname(&mut name) != 0 {
            return std::env::consts::ARCH.into();
        }
        let field = |f: &[c_char]| CStr::from_ptr(f.as_ptr()).to_string_lossy().into_owned();
        format!(
            "{} {} {}",
            field(&name.sysname),
            field(&name.release),
            field(&name.machine)
        )
    }
}

/// The kernel as `uname -srm` would name it: `Windows_NT 10.0.<build> x86_64`.
#[cfg(windows)]
fn kernel() -> String {
    let version = hyperbox_desktop::info::os_version().unwrap_or_default();
    format!("Windows_NT {version} {}", std::env::consts::ARCH)
}

fn qt_version() -> String {
    // SAFETY: Qt returns a static NUL-terminated string.
    unsafe { CStr::from_ptr(qVersion()) }
        .to_string_lossy()
        .into_owned()
}
