//! A start whose graphics do not work starts again and draws with the processor. The fault: a
//! preloaded library whose `eglCreateContext` fails, as a driver without memory for a context
//! does. `LD_PRELOAD` and `/proc`: Linux only.
#![cfg(target_os = "linux")]
use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const NO_CONTEXT: &str = "
void *eglCreateContext(void *display, void *config, void *share, const int *attributes) {
    (void)display, (void)config, (void)share, (void)attributes;
    return 0;
}
";

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The value of `name` in the environment that the process started with (`exec` replaces it).
fn started_with(pid: u32, name: &str) -> Option<String> {
    let environ = fs::read(format!("/proc/{pid}/environ")).ok()?;
    environ.split(|b| *b == 0).find_map(|entry| {
        let entry = std::str::from_utf8(entry).ok()?;
        Some(entry.strip_prefix(name)?.strip_prefix('=')?.to_owned())
    })
}

#[test]
fn failed_graphics_start_again_in_software() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("profile");
    fs::create_dir(&data).unwrap();
    let source = temp.path().join("no_context.c");
    fs::write(&source, NO_CONTEXT).unwrap();
    let fault = temp.path().join("no_context.so");
    let built = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .args([&fault, &source])
        .status();
    assert!(built.expect("cc").success());

    // With -displayfd alone, Xvfb ignores display locks and can take over the desktop's :0.
    let display = format!(":{}", 1000 + std::process::id() % 50000);
    let mut server = Process(
        Command::new("Xvfb")
            .arg(&display)
            .args(["-displayfd", "1", "-screen", "0", "1280x800x24"])
            .args(["-nolisten", "tcp"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb"),
    );
    let mut ready = String::new();
    BufReader::new(server.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(format!(":{}", ready.trim()), display);

    let log = temp.path().join("log");
    let mut app = Process(
        Command::new(env!("CARGO_BIN_EXE_hyperbox"))
            .env_clear()
            .env("DISPLAY", &display)
            .env("LANG", "C.UTF-8")
            .env("QT_QPA_PLATFORM", "xcb")
            .env("QT_XCB_GL_INTEGRATION", "xcb_egl")
            .env("LD_PRELOAD", &fault)
            .env("HOME", temp.path())
            .env("XDG_RUNTIME_DIR", temp.path())
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}/no-bus", temp.path().display()),
            )
            .env("HYPERBOX_DATA_DIR", &data)
            .env("HYPERBOX_OFFLINE", "1")
            .stderr(fs::File::create(&log).unwrap())
            .spawn()
            .unwrap(),
    );
    let output = || fs::read_to_string(&log).unwrap_or_default();

    // The same process runs the new start, which takes the profile again: its launcher socket
    // opens only when it holds the profile's lock.
    let deadline = Instant::now() + Duration::from_secs(30);
    let pid = app.0.id();
    while started_with(pid, "QT_QUICK_BACKEND").as_deref() != Some("software")
        || !data.join("launcher.sock").exists()
    {
        if let Some(status) = app.0.try_wait().unwrap() {
            panic!("Hyperbox ended: {status}\n{}", output());
        }
        assert!(Instant::now() < deadline, "no new start\n{}", output());
        sleep(Duration::from_millis(20));
    }
    assert_eq!(started_with(pid, "QSG_RENDER_LOOP"), None);
    // It keeps running: a second failure would end it or start it again.
    sleep(Duration::from_secs(2));
    let status = app.0.try_wait().unwrap();
    assert!(status.is_none(), "Hyperbox ended: {status:?}\n{}", output());
    assert_eq!(output().matches("starts again").count(), 1, "{}", output());
}
