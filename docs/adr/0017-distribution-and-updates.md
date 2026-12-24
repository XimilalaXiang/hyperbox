# 0017: Distribution and updates

Date: 2026-11-21. Status: accepted (channels and updater); the open points below need the owner. Extends 0009 (launcher and D-Bus activation).

## Context
Hyperbox runs only from a source build on Linux today. The owner wants a standalone package for Linux, Windows and macOS (2026-11-21). A single static binary is not possible: Qt WebEngine (Chromium, docs/adr/0007) cannot link statically. "Standalone" means one self-contained package per system that brings its own Qt and WebEngine and needs nothing installed first: about 100 MB to download, about 250 MB installed.

The owner chose the channels and rejected Flatpak (2026-11-21).

## Decision
- **Channels:**

  | System | Package | Updates |
  | --- | --- | --- |
  | Arch Linux | AUR `hyperbox-bin`: the AppImage's files in `/opt/hyperbox` (2026-11-29) | pacman. The updater finds no Velopack install and does nothing. |
  | Other Linux | AppImage (made by Velopack) | Velopack |
  | Windows | `Setup.exe` (made by Velopack): per-user install, no admin prompt | Velopack |
  | macOS | DMG. We put the `.app` from Velopack's portable zip into a DMG. | Velopack (the `.app` holds its updater) |

- **Updater: Velopack** (Rust crate `velopack`, packager `vpk`). One tool on the three systems, delta packages, signing at pack time.
  - `VelopackApp::build().run()` is the first call in `main()`, before `configure_rendering()`. On a normal launch it only reads the arguments for install and update hooks.
  - The update check is one HTTP request for the release feed. It runs on a worker thread (docs/adr/0008), never on the GUI thread.
  - An update applies on restart or quit. Nothing runs while the app is idle.
  - A cargo feature `updater` (on by default) includes it. A build against the system Qt (the draft source package) turns it off; `hyperbox-bin` has it, but finds no Velopack install.
- **One app ID on every system:** `email.hyperbox.Hyperbox` (docs/adr/0009). It is the Windows AppUserModelID (notifications) and the macOS bundle ID.
- **Release pipeline:** a git tag `vX.Y.Z` starts a GitHub Actions matrix (`ubuntu`, `windows-latest`, `macos-latest`). Each job builds the release binary, collects Qt (`linuxdeploy` or Velopack, `windeployqt`, `macdeployqt`), signs, notarizes on macOS and packs with `vpk`. A tag run is an exception to the "checks only when the owner asks" rule. The AUR package is updated from the release.
- **Builds run on each system.** We do not cross-compile from Linux: WebEngine on Windows needs MSVC, and the macOS SDK, signing and notarization need Apple systems. Windows builds by hand in the `win11` VM; macOS builds only in CI. (Windows: replaced by docs/adr/0028, 2026-12-16: with WebEngine gone (0022), Windows builds on Linux.)

## Risks to solve before the first AppImage
1. **D-Bus activation (0009).** An AppImage installs no desktop entry and no D-Bus service file, and its path can change. On first run, and when its path changed, Hyperbox writes `~/.local/share/applications/email.hyperbox.Hyperbox.desktop` and `~/.local/share/dbus-1/services/email.hyperbox.Hyperbox.service` with the AppImage's path (`$APPIMAGE`).
2. **The WebEngine sandbox.** Ubuntu 24.04 and later restrict unprivileged user namespaces through AppArmor, and Chromium's sandbox inside an AppImage then fails. The reader shows untrusted HTML, so we never turn the sandbox off, even with JavaScript off (0007). We test on Ubuntu 24.04 and ship an AppArmor profile, or find another safe path, before the AppImage ships.

### How the first release solves them (2026-11-29)
1. `crates/app/src/appimage.rs`: each start from an AppImage writes the desktop entry (with `TryExec` and `X-Hyperbox-AppImage=true`), the D-Bus service file and the icons with `$APPIMAGE`, only when a file differs. It leaves a desktop entry that another install wrote.
2. `crates/app/src/sandbox.rs`: when `kernel.apparmor_restrict_unprivileged_userns` is 1, the app tries a user namespace with a mount namespace in a child process before Qt WebEngine starts. If that fails, it shows a notification with the fix and stops: Chromium would stop the app anyway ("No usable sandbox"). `hyperbox --apparmor-profile` prints a profile for the AppImage's path (`userns,` with `flags=(unconfined)`, as Ubuntu's profiles for Chromium-based browsers); the person installs it once (docs/install.md). Qt WebEngine has no setuid sandbox helper, so a profile is the only safe path. A process that the profile's file starts keeps the profile when no other profile matches its path, so the app and its `QtWebEngineProcess` children may make namespaces. Not yet tested on a real Ubuntu 24.04 with AppArmor (containers share the host kernel).
- Release steps: docs/release.md.

### Updates and the build (2026-11-29)
- `crates/app/src/updater.rs`: `VelopackApp` runs first in `main()`. A worker thread asks the feed at start and every 6 hours, and downloads in the background. The update applies when the app quits (`wait_exit_then_apply_updates` after the event loop ends); if the app did not quit cleanly, the next start applies it first. Errors are one line in the log (docs/adr/0018). Without `usr/bin/UpdateNix`, `usr/bin/sq.version` and `$APPIMAGE` (a source build, the AUR package) nothing runs.
- **Feed:** the GitHub releases of the public repo `daedlock/hyperbox` (Velopack's GitHub source; unauthenticated, 60 requests an hour per address). Pack ID `Hyperbox`; one channel per architecture: `linux-x86_64`, `linux-aarch64`. Files: `Hyperbox-linux-<arch>.AppImage`, full and delta `.nupkg`, `releases.linux-<arch>.json`, and a `.zsync` file for AppImage managers, which Velopack does not use (docs/release.md). `HYPERBOX_UPDATE_FEED` (a folder or URL) replaces the feed for tests.
- Velopack replaces the AppImage at its path, so the launcher files (`appimage.rs`) and the AppArmor profile (which names the path) stay right.
- **One build per architecture**, on a native runner (x86_64 now; aarch64 is ready but off: Qt's aarch64 build needs glibc 2.38, so it needs an Ubuntu 24.04 build image, docs/release.md): one cargo build, one AppDir; `vpk pack` makes the AppImage from it, and the AUR tarball is the same AppDir. `hyperbox-bin` brings its own Qt, so it does not break when Arch upgrades Qt. A source package against Arch's Qt (`packaging/aur/PKGBUILD.source`, built with the `updater` feature off) is a draft.
- Caches: the build image (Docker, GitHub Actions cache) and the Rust dependencies (rust-cache). Runner labels are repo variables (docs/release.md).
- No update screen: the Hyperbox Screens canvas has no artboard for an update state, so the app shows nothing. A "Restart to update" item or an About line needs an artboard first.

### macOS (2026-12-05)
- `packaging/macos/build.sh` on a Mac runner: one cargo build, `bundle.py` makes `Hyperbox.app`, `macdeployqt` fills it, `vpk pack` adds the updater (channel `macos-arm64`, pack ID `Hyperbox`) and the finished app goes in the DMG that `dmgbuild` lays out on the brand background (`packaging/macos/dmg/`). The platform layer is docs/adr/0021.
- The installer (`packaging/install.sh`) handles a Mac: the DMG, the checksum, `Hyperbox.app` to `/Applications`, `~/.local/bin/hyperbox`.
- The app is signed with Hyperbox's self-signed certificate (2026-12-06, docs/release.md): one identity for every release, so the keychain items and the permissions stay after an update. macOS still asks the person to allow the app once. A Developer ID certificate in the same secrets adds notarization.
- Apple silicon only; the oldest macOS is the build machine's Homebrew ICU floor (macOS 15 on the `macos-15` runner).

## Open points (the owner decides)
- **Source for GPL-3.0:** people who get a binary must be able to get its source. The repo, or a source archive for each release, must be public when the first binary ships, or the owner picks another license.
- **Signing:** the Apple Developer Program (about $99 a year) and a Windows code-signing certificate (Azure Trusted Signing, about $10 a month). Without them, Windows SmartScreen warns and macOS asks the person to allow the app once (Open Anyway). The macOS job is ready for the certificate (docs/release.md).
- **Where releases live:** the public repo `daedlock/hyperbox` hosts the release files and the Velopack feed (2026-11-29, docs/release.md).
- **An update screen:** see above; it needs an artboard.
- **Launch order** of the channels.

## Consequences
- The desktop layer (`crates/desktop`, `crates/auth` secrets, the `Platform` trait in `crates/app/src/platform.rs`) gets a Windows backend before that package can work: secrets in Windows Credential Manager, notifications, the accent color (0005), one running instance (0009). The macOS backend is docs/adr/0021.
- `crates/ui/build.rs` links the system ICU; the macOS build takes Homebrew's and bundles it; Windows needs Qt's ICU or a bundled copy.
- Release builds need about 15–25 CI minutes per system; macOS minutes cost ten times Linux minutes.
