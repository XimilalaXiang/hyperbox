use std::path::PathBuf;
use std::process::Command;

use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    let app_dir =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    embed_logo_key(&app_dir);
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        windows_resources(&app_dir);
    }
    if target_os == "linux" {
        // The desktop contacts (libebook from Evolution Data Server, crates/avatars) use the
        // system SQLite. Keep our bundled copy local so their database handles stay with the
        // library that opened them (tests/sqlite_linkage.rs checks it).
        let script = app_dir.join("private-sqlite.map");
        println!("cargo:rerun-if-changed={}", script.display());
        println!(
            "cargo:rustc-link-arg=-Wl,--version-script={}",
            script.display()
        );
    }

    let qt = QtHeaders::query();
    // X11-only Qt installations need no Wayland development module.
    let wayland = qt
        .private("QtWaylandClient")
        .join("QtWaylandClient/private/qwaylandwindow_p.h")
        .is_file();

    // SAFETY: the C++ build uses the private headers from this same Qt version.
    unsafe {
        let builder = CxxQtBuilder::new_qml_module(
            QmlModule::new("Hyperbox")
                .qml_files([
                    "qml/Main.qml",
                    "qml/StartupProblem.qml",
                    "qml/WindowButtons.qml",
                    "qml/WindowChrome.qml",
                    "qml/WindowEdge.qml",
                    "qml/AgentAccessTable.qml",
                    "qml/AgentBulkNote.qml",
                    "qml/AgentCommandPage.qml",
                    "qml/AgentConnectPage.qml",
                    "qml/AgentPage.qml",
                    "qml/AgentSettings.qml",
                    "qml/AgentTile.qml",
                    "qml/AgentWords.qml",
                    "qml/AiPage.qml",
                    "qml/MacMenuBar.qml",
                    "qml/AppShell.qml",
                    "qml/AddedCalendars.qml",
                    "qml/WorkspaceDockMotion.qml",
                    "qml/WorkspaceTransition.qml",
                    "qml/CalendarCommands.qml",
                    "qml/CalendarWorkspaceDraft.qml",
                    "qml/CalendarWeekPage.qml",
                    "qml/CalendarWeekSidebar.qml",
                    "qml/CalendarPalette.qml",
                    "qml/CalendarColorMenu.qml",
                    "qml/CalendarEventBlock.qml",
                    "qml/EventDetailsCard.qml",
                    "qml/FontChoice.qml",
                    "qml/CalendarPopover.qml",
                    "qml/CalendarQuickCard.qml",
                    "qml/CalendarFormRow.qml",
                    "qml/CalendarGuestInput.qml",
                    "qml/CalendarMeetButton.qml",
                    "qml/CalendarTitleInput.qml",
                    "qml/CalendarQuickCreate.qml",
                    "qml/CalendarRecurrence.qml",
                    "qml/CalendarMonth.qml",
                    "qml/CalendarEventEditor.qml",
                    "qml/CalendarEventAction.qml",
                    "qml/CalendarEventMenu.qml",
                    "qml/MailNavigation.qml",
                    "qml/MailSwipe.qml",
                    "qml/ListMorph.qml",
                    "qml/MorphMover.qml",
                    "qml/PictureCrop.qml",
                    "qml/ReaderMorph.qml",
                    "qml/PaneMotion.qml",
                    "qml/NavRouter.qml",
                    "qml/MailStatus.qml",
                    "qml/MailSearch.qml",
                    "qml/SearchAssistant.qml",
                    "qml/MailSidebarState.qml",
                    "qml/UpdateFlow.qml",
                    "qml/UpdateStatus.qml",
                    "qml/UsageSettings.qml",
                    "qml/ReaderActions.qml",
                    "qml/ReaderState.qml",
                    "qml/ReaderWindow.qml",
                    "qml/OriginalWindow.qml",
                    "qml/OriginalFrame.qml",
                    "qml/OriginalPage.qml",
                    "qml/OriginalParts.qml",
                    "qml/OriginalChecks.qml",
                    "qml/OriginalPath.qml",
                    "qml/OriginalVerdict.qml",
                    "qml/SourceView.qml",
                    "qml/WrapSwitch.qml",
                    "qml/ThreadPane.qml",
                    "qml/MailCommands.qml",
                    "qml/CommandCenter.qml",
                    "qml/CommandSource.qml",
                    "qml/GlobalCommands.qml",
                    "qml/ThemeState.qml",
                    "qml/TextEditorFlow.qml",
                    "qml/TextEditorSettings.qml",
                    "qml/ThemeSection.qml",
                    "qml/ThemeEditor.qml",
                    "qml/ThemeImport.qml",
                    "qml/ComposeFlow.qml",
                    "qml/SendTracker.qml",
                    "qml/OutgoingCard.qml",
                    "qml/SendStage.qml",
                    "qml/SendCardMotion.qml",
                    "qml/SendPillMotion.qml",
                    "qml/ComposeWindow.qml",
                    "qml/DraftAttachmentPreview.qml",
                    "qml/DraftListModel.qml",
                    "qml/KeyedListModel.qml",
                    "qml/OutboxListModel.qml",
                    "qml/OutboxReader.qml",
                    "qml/AddAccount.qml",
                    "qml/ImportList.qml",
                    "qml/HtmlBody.qml",
                    "qml/MailPage.qml",
                    "qml/MessageAttachments.qml",
                    "qml/MessageBodies.qml",
                    "qml/MessageStack.qml",
                    "qml/InvitationCard.qml",
                    "qml/InvitationView.qml",
                    "qml/InvitationAgenda.qml",
                    "qml/ReaderLoadStatus.qml",
                    "qml/SettingsView.qml",
                    "qml/SettingsPages.qml",
                    "qml/KeyboardSettings.qml",
                    "qml/KeyboardRow.qml",
                    "qml/KeyboardProblems.qml",
                    "qml/KeyboardWords.qml",
                    "qml/SettingsSections.qml",
                    "qml/SnippetSettings.qml",
                    "qml/AccountIconPicker.qml",
                    "qml/AccountOrder.qml",
                    "qml/AccountPage.qml",
                    "qml/AccountStyleChoice.qml",
                    "qml/ChoiceCards.qml",
                    "qml/LayoutPreview.qml",
                    "qml/FaceStyleChoice.qml",
                    "qml/AccountSending.qml",
                    "qml/ListViewOptions.qml",
                    "qml/BookingCall.qml",
                    "qml/BookingTextArea.qml",
                    "qml/BookingPageCard.qml",
                    "qml/BookingSettingsPage.qml",
                    "qml/BookingSubPage.qml",
                    "qml/BookingGrid.qml",
                    "qml/BookingOff.qml",
                    "qml/BookingSetup.qml",
                    "qml/BookingCalendarsStep.qml",
                    "qml/BookingFreeTimes.qml",
                    "qml/BookingHoursStep.qml",
                    "qml/BookingWeek.qml",
                    "qml/BookingDone.qml",
                    "qml/BookingHub.qml",
                    "qml/BookingEditor.qml",
                    "qml/BookingPhonePreview.qml",
                    "qml/BookingPanel.qml",
                    "qml/BookingList.qml",
                    "qml/BookingDetail.qml",
                    "qml/BookingActionPanel.qml",
                    "qml/BookingCardSection.qml",
                    "qml/BookingShareTimes.qml",
                    "qml/BookingComposeMenu.qml",
                    "qml/SpellingMenu.qml",
                    "qml/SignatureWindow.qml",
                    "qml/SignaturePaper.qml",
                    "qml/SignatureInspector.qml",
                    "qml/SignatureColor.qml",
                    "qml/SignatureAiRow.qml",
                    "qml/SignatureAiBar.qml",
                    "qml/SignatureCode.qml",
                    "qml/SignatureSwap.qml",
                    "qml/SignaturePreview.qml",
                    "qml/ComposeSignature.qml",
                ])
                // One copy of the booking state for every screen (made on first use).
                .qml_file(QmlFile::from("qml/BookingKit.qml").singleton(true)),
        );
        let builder = if wayland {
            builder.qt_module("WaylandClient")
        } else {
            builder
        };
        // The Dock badge, the menu bar item and the window's title bar: Objective-C++, macOS only.
        let builder = if target_os == "macos" {
            builder
                .file("src/macos_ffi.rs")
                .cpp_file("cpp/dock.mm")
                .cpp_file("cpp/menubar.mm")
                .cpp_file("cpp/window_chrome_macos.mm")
        } else if target_os == "windows" {
            // The notification-area icon, the taskbar badge and the window's frame.
            builder
                .file("src/windows_ffi.rs")
                .cpp_file("cpp/taskbar.cpp")
                .cpp_file("cpp/window_chrome_windows.cpp")
        } else if target_os == "linux" {
            // The window's frame where the app draws it.
            builder
                .file("src/linux_ffi.rs")
                .cpp_file("cpp/window_chrome_linux.cpp")
        } else {
            builder
        };
        builder
            .qt_module("Quick")
            .qt_module("Pdf")
            .files([
                "src/account_setup.rs",
                "src/agent_settings.rs",
                "src/analytics.rs",
                "src/ai_backends.rs",
                "src/booking.rs",
                "src/app_info.rs",
                "src/updates.rs",
                "src/instance.rs",
                "src/attachment_files.rs",
                "src/clock.rs",
                "src/fold_rule.rs",
                "src/calendar_week.rs",
                "src/original_message.rs",
                "src/sender_photo.rs",
                "src/signature_editor.rs",
                "src/signature_view.rs",
                "src/composer.rs",
                "src/mail_service.rs",
                "src/invitation_card.rs",
                "src/mailboxes.rs",
                "src/migrate.rs",
                "src/system_setup.rs",
                "src/page_heights.rs",
                "src/platform_qml.rs",
                "src/desktop_theme.rs",
                "src/text_editor.rs",
                "src/themes.rs",
                "src/source_lines.rs",
                "src/spelling.rs",
                "src/startup.rs",
                "src/notifications.rs",
                "src/thread_list_model.rs",
                "src/thread_reader.rs",
                "src/tray.rs",
                "src/wheel.rs",
                "src/qml_dev.rs",
            ])
            .cpp_file("cpp/instance.cpp")
            .cpp_file("cpp/quit.cpp")
            .cpp_file("cpp/graphics.cpp")
            .cpp_file("cpp/diagnostics.cpp")
            .cpp_file("cpp/memory.cpp")
            .cpp_file("cpp/wheel.cpp")
            .cpp_file("cpp/qml_dev.cpp")
            .cpp_file("cpp/clipboard_file.cpp")
            .cpp_file("cpp/attachment_cache.cpp")
            .cc_builder(|cc| {
                // Avoid a temporary assembly file for each generated QML source.
                cc.flag_if_supported("-pipe");
                cc.include("cpp");
                // The Objective-C++ files (dock.mm, menubar.mm, window_chrome_macos.mm) keep
                // their AppKit objects under ARC: without it, an object a getter returns (the menu bar's status
                // item) is freed when the autorelease pool drains, and the next message to it
                // crashes the app.
                if target_os == "macos" {
                    cc.flag("-fobjc-arc");
                }
                // QPA delivers platform wheel events and activates the existing Wayland surface.
                if wayland {
                    cc.define("HYPERBOX_QT_WAYLAND", None);
                }
                for module in ["QtCore", "QtGui", "QtWaylandClient", "QtWaylandGlobal"] {
                    let private = qt.private(module);
                    cc.include(private.join(module));
                    cc.include(private);
                }
            })
            .build();
    }
}

/// Where the Qt of this build keeps its headers (QMAKE, else qmake6, else qmake).
struct QtHeaders {
    headers: PathBuf,
    libs: PathBuf,
    version: String,
}

impl QtHeaders {
    fn query() -> Self {
        let query = |qmake: &str, key: &str| {
            Command::new(qmake)
                .args(["-query", key])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        };
        let qmake = std::env::var("QMAKE").ok();
        let candidates = qmake
            .as_deref()
            .map_or(vec!["qmake6", "qmake"], |q| vec![q]);
        for qmake in candidates {
            if let (Some(headers), Some(libs), Some(version)) = (
                query(qmake, "QT_INSTALL_HEADERS"),
                query(qmake, "QT_INSTALL_LIBS"),
                query(qmake, "QT_VERSION"),
            ) {
                return Self {
                    headers: PathBuf::from(headers),
                    libs: PathBuf::from(libs),
                    version,
                };
            }
        }
        panic!("qmake not found: set QMAKE")
    }

    /// The private headers of `module` (`<module>/<version>/`): under the header root, or in the
    /// module's framework on macOS.
    fn private(&self, module: &str) -> PathBuf {
        let plain = self.headers.join(module).join(&self.version);
        if plain.is_dir() {
            return plain;
        }
        self.libs
            .join(format!("{module}.framework/Headers"))
            .join(&self.version)
    }
}

/// Only the publishable CDN key is distributed in the desktop executable.
fn embed_logo_key(app_dir: &std::path::Path) {
    const NAME: &str = "HYPERBOX_LOGO_DEV_TOKEN";
    let value = env_value(app_dir, NAME).unwrap_or_default();
    let value = value.trim();
    if !value.is_empty() {
        assert!(
            value.strip_prefix("pk_").is_some_and(|s| !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))),
            "HYPERBOX_LOGO_DEV_TOKEN requires a publishable pk_ key"
        );
    }
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo output directory"));
    std::fs::write(output.join("logo-key"), value).expect("write the publishable logo key");
}

/// `name` from the environment, else from the project's `.env`.
fn env_value(app_dir: &std::path::Path, name: &str) -> Option<String> {
    let file = app_dir.join("../../.env");
    // Cargo counts a missing watched file as changed, which reran this script and rebuilt the app
    // on every build in a checkout without `.env`. After you add `.env`, touch this file once.
    if file.exists() {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rerun-if-env-changed={name}");
    std::env::var(name).ok().or_else(|| {
        if !file.exists() {
            return None;
        }
        // Dotenv errors may include the source line. Never print values from this file.
        dotenvy::from_path_iter(&file)
            .unwrap_or_else(|_| panic!("cannot read project .env"))
            .map(|entry| entry.unwrap_or_else(|_| panic!("invalid entry in project .env")))
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    })
}

/// Windows: the app icon as the executable's IDI_ICON1 (Explorer, the taskbar and Qt's windows
/// show it), the dev icon for a dev profile (the rule of crates/core/build.rs); its name and
/// version (VERSIONINFO); and the system libraries of cpp/taskbar.cpp and
/// cpp/window_chrome_windows.cpp. The resource compiler is LLVM's in a build from Linux, else the Windows SDK's.
fn windows_resources(app_dir: &std::path::Path) {
    for lib in ["shell32", "user32", "ole32", "advapi32", "comctl32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let debug = std::env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    let release = match env_value(app_dir, "HYPERBOX_PROFILE")
        .as_deref()
        .map(str::trim)
    {
        Some("release") => true,
        Some("") | None => !debug,
        Some(_) => false,
    };
    let icons = app_dir.join("../desktop/data/icons/windows");
    let icon = icons.join(if release {
        "hyperbox.ico"
    } else {
        "hyperbox-dev.ico"
    });
    println!("cargo:rerun-if-changed={}", icon.display());
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let script = out.join("hyperbox.rc");
    let icon_path = icon.display().to_string().replace('\\', "/");
    // The version that main.rs reports, as Explorer's file properties and Task Manager show it.
    println!("cargo:rerun-if-env-changed=HYPERBOX_VERSION");
    let version = std::env::var("HYPERBOX_VERSION")
        .unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").expect("cargo sets the version"));
    let mut numbers = version
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(|n| n.parse::<u16>().unwrap_or(0))
        .chain(std::iter::repeat(0));
    let numeric: Vec<String> = (0..4)
        .map(|_| numbers.next().unwrap_or(0).to_string())
        .collect();
    let numeric = numeric.join(",");
    let resources = format!(
        "IDI_ICON1 ICON \"{icon_path}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {numeric}\n\
         PRODUCTVERSION {numeric}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
           BLOCK \"StringFileInfo\"\n\
           BEGIN\n\
             BLOCK \"040904B0\"\n\
             BEGIN\n\
               VALUE \"CompanyName\", \"Hyperbox\"\n\
               VALUE \"FileDescription\", \"Hyperbox\"\n\
               VALUE \"FileVersion\", \"{version}\"\n\
               VALUE \"InternalName\", \"hyperbox\"\n\
               VALUE \"LegalCopyright\", \"GPL-3.0-or-later\"\n\
               VALUE \"OriginalFilename\", \"hyperbox.exe\"\n\
               VALUE \"ProductName\", \"Hyperbox\"\n\
               VALUE \"ProductVersion\", \"{version}\"\n\
             END\n\
           END\n\
           BLOCK \"VarFileInfo\"\n\
           BEGIN\n\
             VALUE \"Translation\", 0x409, 1200\n\
           END\n\
         END\n"
    );
    std::fs::write(&script, resources).expect("write the resource script");
    let res = out.join("hyperbox.res");
    let compiler = if cfg!(windows) { "rc" } else { "llvm-rc" };
    let status = Command::new(compiler)
        .arg("/fo")
        .arg(&res)
        .arg(&script)
        .status()
        .unwrap_or_else(|e| panic!("{compiler} did not start: {e}"));
    assert!(status.success(), "{compiler} failed: {status}");
    println!("cargo:rustc-link-arg-bin=hyperbox={}", res.display());
}
