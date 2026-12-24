//! Linux desktops (KDE Plasma, GNOME, Hyprland, …): the AppImage and the dev launcher's files,
//! D-Bus activation, the tray, nice and the idle I/O class.

use std::path::Path;

use super::Platform;
use crate::tray::TrayBackend;

pub mod appimage;
pub mod dev_launcher;
pub mod tray;
// The bridge file sits in `src/`: the cxx-qt build wants every bridge file in one folder.
#[path = "../linux_ffi.rs"]
mod linux_ffi;

use linux_ffi::ffi;

use appimage::{AppImage, Integration};

pub struct Linux;

impl Platform for Linux {
    /// The portal theme: file dialogs come from xdg-desktop-portal, so they match the desktop.
    /// The `kde` theme loads about 30 KDE Frameworks libraries before the first frame (about
    /// 75 ms on the dev machine, 2026-11-12), and the app uses none of its styling: Theme and
    /// DesktopTheme (docs/adr/0005) give every color.
    fn qt_platform_theme(&self) -> Option<&'static str> {
        Some("xdgdesktopportal")
    }

    fn capture_rhi_backend(&self) -> Option<&'static str> {
        Some("opengl")
    }

    fn mail_apps_platform(&self) -> Option<hyperbox_migrate::Platform> {
        Some(hyperbox_migrate::Platform::Linux)
    }

    /// A StatusNotifierItem: KDE Plasma, most bars, and GNOME with the AppIndicator extension.
    fn tray(&self) -> Box<dyn TrayBackend> {
        Box::new(tray::StatusNotifier::default())
    }

    /// The installer (packaging/install.sh) runs `--register`: the AppImage's launcher files,
    /// then exit.
    fn before_qt(&self, args: &[String]) -> Option<i32> {
        args.iter().any(|a| a == "--register").then(register)
    }

    /// An AppImage installs its launcher files, and so does a dev profile, with its dev icon.
    fn integrate(&self, data_home: &Path) {
        if let Some(appimage) = AppImage::from_env() {
            appimage::integrate(&appimage, data_home);
        } else {
            dev_launcher::integrate(data_home);
        }
    }

    /// `org.freedesktop.Application` on the session bus, for the `DBusActivatable` desktop entry
    /// (docs/adr/0009). It starts when the mail store is open; until then, a launch reaches this
    /// process through its socket.
    fn serve_launches(&self) {
        use hyperbox_desktop::linux::application::serve;

        use crate::instance::launch;
        crate::service::when_started(|service| {
            service.spawn(async {
                match serve(|request| launch(&request.token, &request.launch)).await {
                    Ok(Some(_connection)) => std::future::pending::<()>().await,
                    Ok(None) => log::info!("another Hyperbox receives the desktop's launches"),
                    Err(e) => log::warn!("no launches from the desktop over D-Bus: {e}"),
                }
            });
        });
    }

    fn install_label(&self) -> &'static str {
        "AppImage"
    }

    fn analytics_os(&self) -> hyperbox_analytics::Os {
        hyperbox_analytics::Os::Linux
    }

    fn analytics_install(&self) -> hyperbox_analytics::Install {
        hyperbox_analytics::Install::AppImage
    }

    /// On a desktop with floating windows the app draws the window's frame and its buttons, as on
    /// Windows: the desktop's title bar does not follow the app's theme (GNOME draws Qt's own,
    /// which can be white over a dark app). A tiling desktop draws no title bar, or its own on
    /// purpose, and stays as it is.
    fn title_bar(&self) -> super::TitleBar {
        let floats = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|names| floats_windows(&names));
        if floats && ffi::hyperbox_app_window_on_desktop() {
            super::TitleBar::AppFrame
        } else {
            super::TitleBar::System
        }
    }

    fn show_window_menu(&self, x: f64, y: f64) {
        ffi::hyperbox_app_window_chrome_menu(x, y);
    }

    fn prepare_main_window(&self, engine: std::pin::Pin<&mut cxx_qt_lib::QQmlApplicationEngine>) {
        if self.title_bar() == super::TitleBar::AppFrame {
            ffi::hyperbox_app_window_chrome_follow(engine);
        }
    }

    fn title_bar_changed(&self) {
        ffi::hyperbox_app_window_chrome_apply();
    }

    /// This AppImage, else this binary. `$APPIMAGE` alone is not enough: a Hyperbox started from
    /// another AppImage's terminal inherits that one's (`AppImage::from_env` checks).
    fn executable(&self) -> String {
        match AppImage::from_env() {
            Some(appimage) => appimage.path.display().to_string(),
            None => std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|_| "hyperbox".into()),
        }
    }

    /// glibc keeps freed memory inside its heaps; `malloc_trim` gives the free pages back.
    fn trim_heap(&self) -> bool {
        #[cfg(target_env = "gnu")]
        // SAFETY: a plain call; glibc locks each heap while it trims it.
        unsafe {
            libc::malloc_trim(0);
        }
        cfg!(target_env = "gnu")
    }

    /// The proportional set (PSS) from `/proc`: shared pages count once over the processes
    /// that share them.
    fn memory_mb(&self) -> Option<u64> {
        let text = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
        let kb: u64 = text
            .lines()
            .find_map(|l| l.strip_prefix("Pss:"))?
            .trim()
            .trim_end_matches("kB")
            .trim()
            .parse()
            .ok()?;
        Some(kb / 1024)
    }

    /// Nice 19 and the idle I/O class, for the calling thread only.
    fn lower_priority(&self) {
        // SAFETY: plain syscalls on this thread's own id.
        unsafe {
            let tid = libc::gettid() as libc::id_t;
            libc::setpriority(libc::PRIO_PROCESS, tid, 19);
            const IOPRIO_WHO_PROCESS: libc::c_long = 1;
            const IOPRIO_CLASS_IDLE: libc::c_long = 3;
            libc::syscall(
                libc::SYS_ioprio_set,
                IOPRIO_WHO_PROCESS,
                tid as libc::c_long,
                IOPRIO_CLASS_IDLE << 13,
            );
        }
    }
}

/// Whether a desktop floats its windows and gives each a title bar, by its names in
/// `XDG_CURRENT_DESKTOP` (`ubuntu:GNOME`).
fn floats_windows(names: &str) -> bool {
    const FLOATING: [&str; 16] = [
        "gnome",
        "gnome-classic",
        "kde",
        "x-cinnamon",
        "cinnamon",
        "xfce",
        "mate",
        "budgie",
        "pantheon",
        "unity",
        "cosmic",
        "lxqt",
        "lxde",
        "deepin",
        "dde",
        "enlightenment",
    ];
    names
        .split(':')
        .any(|name| FLOATING.contains(&name.to_ascii_lowercase().as_str()))
}

/// `--register`: 0 when the launcher files are right, 2 when another install's desktop entry
/// stays, 1 on a failure.
fn register() -> i32 {
    let Some(app) = AppImage::from_env() else {
        eprintln!("hyperbox: --register works only in the AppImage");
        return 1;
    };
    let data_home = crate::service::data_home();
    match appimage::register(&app, &data_home) {
        Integration::Done => 0,
        Integration::OtherInstall => {
            eprintln!(
                "hyperbox: {} has the desktop entry of another install; it stays",
                data_home.join("applications").display()
            );
            2
        }
        Integration::Failed => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::floats_windows;

    #[test]
    fn the_app_draws_the_frame_only_where_windows_float() {
        for names in [
            "GNOME",
            "ubuntu:GNOME",
            "KDE",
            "X-Cinnamon",
            "Budgie:GNOME",
            "XFCE",
        ] {
            assert!(floats_windows(names), "{names}");
        }
        for names in ["Hyprland", "sway", "niri", "i3", "sway:wlroots", ""] {
            assert!(!floats_windows(names), "{names}");
        }
    }
}
