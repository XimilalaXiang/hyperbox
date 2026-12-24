//! Dev tool: renders one QML item offscreen and saves it as a PNG.
//! Usage: hyperbox-capture <source-url> <out.png> <width> <height> [theme]

use cxx_qt_lib::{QByteArray, QGuiApplication, QQmlApplicationEngine, QUrl};

const DRIVER: &str = include_str!("capture.qml");
const MOTION_LOCKED: &str = "readonly property bool motionLocked: false";

fn main() {
    // A flag is the app's, not the host's: `--background` (AppInfo.startHidden, a test of a
    // start at login), `-qmljsdebugger=…` (`qmlprofiler`: the QML profile of a driver).
    let profiled = hyperbox::qml_dev::requested();
    let args = std::env::args().filter(|a| !a.starts_with('-'));
    if !(5..=6).contains(&args.count()) {
        eprintln!("usage: hyperbox-capture <source-url> <out.png> <width> <height> [theme]");
        std::process::exit(64);
    }
    // Engine warnings on stderr, as the app logs them; no log file.
    hyperbox::diagnostics::start_stderr();
    // Same pixels on every machine: no desktop window, no scaling, no desktop theme. The GPU
    // renderer where the offscreen platform would fall back to software (the platform says
    // which). Qt logs go to stderr, not the journal.
    // SAFETY: no other thread exists yet.
    unsafe {
        // `HYPERBOX_CAPTURE_PLATFORM=wayland` runs on a real compositor instead, such as a headless
        // Weston, for what the offscreen platform cannot show (a real GPU, the desktop's scale).
        let platform =
            std::env::var("HYPERBOX_CAPTURE_PLATFORM").unwrap_or_else(|_| "offscreen".into());
        hyperbox::platform::set_qt_env("QT_QPA_PLATFORM", platform);
        // `HYPERBOX_CAPTURE_BACKEND=software` draws with the processor, as the app does where the
        // graphics do not start.
        let backend = std::env::var("HYPERBOX_CAPTURE_BACKEND").unwrap_or_else(|_| "rhi".into());
        hyperbox::platform::set_qt_env("QT_QUICK_BACKEND", backend);
        if let Some(backend) = hyperbox::platform::current().capture_rhi_backend() {
            hyperbox::platform::set_qt_env("QSG_RHI_BACKEND", backend);
        }
        hyperbox::platform::set_qt_env("QT_FORCE_STDERR_LOGGING", "1");
        // `HYPERBOX_CAPTURE_SCALE=1.6` runs at a desktop scale: sizes in device px (a web view's
        // texture) differ from the logical ones only then.
        let scale = std::env::var("HYPERBOX_CAPTURE_SCALE").unwrap_or_else(|_| "1".into());
        hyperbox::platform::set_qt_env("QT_SCALE_FACTOR", scale);
        // Times the same on every machine (capture.qml also sets the date format's locale);
        // `HYPERBOX_CAPTURE_TZ` names another zone (the Booking app artboards are in Berlin).
        let zone = std::env::var("HYPERBOX_CAPTURE_TZ").unwrap_or_else(|_| "UTC".into());
        hyperbox::platform::set_qt_env("TZ", zone);
        hyperbox::platform::set_qt_env("QT_ENABLE_HIGHDPI_SCALING", "0");
        std::env::remove_var("QT_QPA_PLATFORMTHEME");
        // Settings the captured QML writes go to a throwaway home, never the real profile, and
        // the desktop's own settings (kdeglobals) are not read.
        std::env::set_var(
            "XDG_CONFIG_HOME",
            std::env::temp_dir().join("hyperbox-capture-config"),
        );
        std::env::set_var(
            "HYPERBOX_HOME",
            std::env::temp_dir().join("hyperbox-capture-home"),
        );
        // A relative `HYPERBOX_IMPORT_HOME` (the fake home that the scan for other mail apps
        // reads) is a folder of this source tree: a test names a fixture of `hyperbox-migrate`.
        if let Some(home) = std::env::var_os("HYPERBOX_IMPORT_HOME")
            .map(std::path::PathBuf::from)
            .filter(|h| h.is_relative() && !h.as_os_str().is_empty())
        {
            let tree = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            std::env::set_var("HYPERBOX_IMPORT_HOME", tree.join(home));
        }
    }
    // With `HYPERBOX_DATA_DIR`, a copy of real mail in place of the demo: always offline, so a
    // driver never reaches a server or reads the keyring. A relative folder is one in `$TMPDIR`:
    // a QML test's own scratch folder, so a test gets a store of its own.
    if let Some(data) = std::env::var_os("HYPERBOX_DATA_DIR").filter(|d| !d.is_empty()) {
        let data = std::path::PathBuf::from(data);
        let data = if data.is_relative() {
            std::env::temp_dir().join(data)
        } else {
            data
        };
        hyperbox::service::set_mode(hyperbox::service::Mode::Real {
            data,
            offline: true,
        });
    }
    if profiled {
        hyperbox::qml_dev::enable_debugging();
    }
    hyperbox::init();
    let mut app = QGuiApplication::new();
    hyperbox_ui::register_fonts();
    hyperbox::install_wheel_debug();
    if let Some(app) = app.as_mut() {
        hyperbox::set_identity(app);
    }
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        if hyperbox::qml_dev::from_source() {
            hyperbox::qml_dev::load_qml_from_source(engine.as_mut());
        }
        let driver = if motion_locked() {
            DRIVER.replacen(
                MOTION_LOCKED,
                "readonly property bool motionLocked: true",
                1,
            )
        } else {
            DRIVER.to_owned()
        };
        engine.load_data(
            &QByteArray::from(driver.as_str()),
            &QUrl::from("qrc:/hyperbox-capture/capture.qml"),
        );
    }
    std::process::exit(hyperbox::exec(app, engine));
}

/// A QML test (`tst_*.qml`) runs with motion off, unless one of its leading `// ` lines is
/// `// motion: <why>` (capture.qml). A capture or a film keeps the motion it asks for.
fn motion_locked() -> bool {
    let Some(source) = std::env::args().skip(1).find(|a| !a.starts_with('-')) else {
        return false;
    };
    let path = source.strip_prefix("file://").unwrap_or(&source);
    if !path
        .rsplit('/')
        .next()
        .is_some_and(|f| f.starts_with("tst_"))
    {
        return false;
    }
    let text = std::fs::read_to_string(path).unwrap_or_default();
    !text
        .lines()
        .take_while(|l| l.starts_with("// "))
        .any(|l| l.starts_with("// motion:"))
}
