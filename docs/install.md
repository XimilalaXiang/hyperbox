# Install

Hyperbox runs on Linux (x86_64; aarch64 in beta), on macOS (Apple silicon and Intel, macOS 15 and later) and on Windows (x64, Windows 10 version 1903 and later; ARM64 in beta). Each release is on the [releases page](https://github.com/daedlock/hyperbox/releases), with a `SHA256SUMS` file. The channels are in [ADR 0017](adr/0017-distribution-and-updates.md).

## One line (Linux and macOS)

```sh
curl -fsSL https://hyperbox.email/install.sh | sh
```

The installer (`packaging/install.sh`, attached to each release; `hyperbox.email/install.sh` sends you to the latest one) does these steps for your user. It never uses `sudo` without asking you, and does not run as root.

1. It finds your system and architecture. On a Mac it installs the DMG's app (see **macOS**). On a Mac it takes the build of the Mac's hardware (Apple silicon or Intel), also from a Terminal that runs under Rosetta. It stops with a clear message on a system without glibc 2.35 (Ubuntu 22.04, Debian 12, Fedora 36 and later have it; aarch64 needs glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40 and later).
2. It downloads `SHA256SUMS` and the release's AppImage (`Hyperbox-X.Y.Z-linux-x86_64.AppImage`, or `linux-aarch64` on ARM: each release file names its version, and the installer shows it), and stops if the checksum is wrong. A file that is installed and correct is not downloaded again.
3. It installs the AppImage as `~/Applications/Hyperbox.AppImage` (the usual place for AppImages, a folder you can write to, so the app updates itself there) and links `~/.local/bin/hyperbox` to it. An AppImage that an older installer put in `~/.local/share/hyperbox` moves there. The installer looks only at that file: an older one is updated, the same one repaired, a newer one (an older `--version`) left as it is. It does not look for AppImages in other places: those are yours. An AppImage that you start from any folder adds that path to your launcher.
4. It runs `Hyperbox.AppImage --register`, which writes the desktop entry, the D-Bus service file and the icons and exits, so Hyperbox is in your launcher before the first start. (The AppImages of 0.1.0 and 0.1.1 do not have `--register`; with them, the first start does this.)
5. It checks what the AppImage needs from the system: FUSE (it shows the package for apt, dnf, zypper or pacman), the libraries (like `ldd`).
6. It tells you when `gapplication` (GLib) is missing: the launcher entry uses it to open a running Hyperbox at once (a few ms); without it, a launch starts the AppImage, which hands over to the running Hyperbox (seconds). Debian and Ubuntu: `libglib2.0-bin`; Fedora and Arch: `glib2`; openSUSE: `glib2-tools`.
7. On Arch Linux, it shows the AUR package first. It tells you how to put `~/.local/bin` on your `PATH` (bash, zsh, fish) when it is not there.

Options (after `sh -s --`):

| Option | What |
| --- | --- |
| `--version X.Y.Z` (or `HYPERBOX_VERSION=X.Y.Z`) | Install that release, not the latest. The app then updates itself to the latest. |
| `--uninstall` | Remove the AppImage, the link, and the launcher entry, D-Bus service file, icons and start-at-login entry that this AppImage wrote; it also removes waiting updates and asks before it removes the AppArmor profile. Your mail, settings and secrets stay; it shows where they are. |
| `--help` | The options. |

Environment variables (all optional):

| Variable | What |
| --- | --- |
| `HYPERBOX_VERSION=X.Y.Z` | The same as `--version`. |
| `HYPERBOX_RELEASE_BASE_URL` | A mirror of `https://github.com/daedlock/hyperbox/releases` with the same layout: `latest/download/<file>` and `download/vX.Y.Z/<file>`, each folder with its `SHA256SUMS`. A local folder works as `file:///path` (curl). |
| `HYPERBOX_INSTALL_DIR` | The AppImage's folder (default `~/Applications`). It must be a folder you can write to, or the app cannot update itself. On macOS: the folder of `Hyperbox.app` (default `/Applications`, or `~/Applications` when `/Applications` is not yours). |
| `HYPERBOX_BIN_DIR` | Where the `hyperbox` link goes (default `~/.local/bin`). |
| `NO_COLOR=1` | No colors and no animation. |

A relative folder is taken from the current folder, and trailing slashes are removed. Give `--uninstall` the same `HYPERBOX_INSTALL_DIR` and `HYPERBOX_BIN_DIR`, for example:

```sh
curl -fsSL https://hyperbox.email/install.sh | HYPERBOX_INSTALL_DIR=~/.local/opt/hyperbox sh
```

Run the installer again to update or repair an install. For example, to remove Hyperbox:

```sh
curl -fsSL https://hyperbox.email/install.sh | sh -s -- --uninstall
```

The other ways:

| System | Package |
| --- | --- |
| Arch Linux and Arch-based (Manjaro, EndeavourOS, CachyOS) | AUR: `hyperbox-bin` |
| NixOS, or Nix on any Linux | The flake (see **Nix**) |
| Ubuntu 22.04 and later, Debian 12 and later, Fedora, openSUSE, others | AppImage, by hand |
| macOS 15 and later, Apple silicon or Intel | Homebrew or the DMG (see **macOS**) |
| Windows 10 (1903) and later, x64 | Installer or Scoop (see **Windows**) |

## Arch Linux (AUR)

```sh
yay -S hyperbox-bin        # or: paru -S hyperbox-bin
```

The package holds the same files as the AppImage, with its own Qt, in `/opt/hyperbox`, and installs the desktop entry, the D-Bus service file and the icons. pacman updates it; the app does not update itself.

## Nix

```sh
nix profile install github:daedlock/hyperbox
```

The repo is a flake (`flake.nix`, `nix/package.nix`) for x86_64 and aarch64 Linux. Nix builds Hyperbox from source with the Qt of nixpkgs (nixos-unstable, Qt 6.12), so the first install compiles for a while. The build has no updater: `nix profile upgrade hyperbox` updates it, and About says so. To install a release (0.1.65 and later), name its tag: `github:daedlock/hyperbox/v0.1.65`.

On NixOS, add the flake to your configuration's inputs:

```nix
inputs.hyperbox.url = "github:daedlock/hyperbox";
# in your configuration:
environment.systemPackages = [ inputs.hyperbox.packages.${pkgs.system}.default ];
```

Sign-in: IMAP accounts and Microsoft (Outlook, Microsoft 365) work as in the releases. Gmail's one-click sign-in is only in the release builds: they carry Hyperbox's Google client, whose secret stays out of the public source. Here the Gmail sign-in stops and offers "Use an app password" (a Google app password, with 2-Step Verification on); that page also offers "Use your own Google app" (a "Desktop app" client from Google Cloud, with its JSON file). Or use the AppImage.

On a Linux that is not NixOS, a program from Nix does not find the system's graphics drivers, and Hyperbox then draws with the processor, which is slower: start it through [nixGL](https://github.com/nix-community/nixGL), for example `nix run --impure github:nix-community/nixGL -- hyperbox`, or use the AppImage there.

`overlays.default` adds `pkgs.hyperbox` for an overlay setup. The package installs the desktop entry, the D-Bus service file, the icons and the AppStream entry.

## AppImage by hand (Ubuntu, Debian, Fedora and others)

1. Download `Hyperbox-X.Y.Z-linux-x86_64.AppImage` from the [releases page](https://github.com/daedlock/hyperbox/releases) (`linux-aarch64` on an ARM machine: beta). The file name gives the version.
2. Put it in a folder that stays, for example `~/Applications`, as `Hyperbox.AppImage`, and make it executable. The app updates this file in place and keeps its name, so a name with a version would soon be wrong:

   ```sh
   mkdir -p ~/Applications && mv ~/Downloads/Hyperbox-*-linux-x86_64.AppImage ~/Applications/Hyperbox.AppImage
   chmod +x ~/Applications/Hyperbox.AppImage
   ```

3. Start it once: `~/Applications/Hyperbox.AppImage`. The first start adds Hyperbox to your launcher: it writes the desktop entry, the D-Bus service file and the icons in `~/.local/share` with the AppImage's path. When you move the AppImage, start it once from its new place.

The AppImage brings its own Qt. It has no browser engine: Hyperbox draws HTML mail itself ([ADR 0022](adr/0022-mail-pages-drawn-by-the-app.md)). It needs FUSE to mount itself: Ubuntu 22.04 and later have it. If it does not start and says FUSE is missing, install `fuse3` (Ubuntu and Debian: `sudo apt install fuse3`; Fedora: `sudo dnf install fuse3`). It does not need `libfuse2`.

### Updates

The AppImage updates itself. It looks for a new version at start and every 6 hours (one request to the releases of `daedlock/hyperbox`), downloads it in the background, and replaces the AppImage file when Hyperbox quits. If Hyperbox did not quit (for example, you logged out), the next start puts the new version in place first. The file keeps its name and its folder, so the launcher entry and the AppArmor profile stay right. If the AppImage is in a folder that you cannot write to, the update asks for your password (`pkexec`). Downloads wait in `/var/tmp/velopack/Hyperbox`.

An AppImage manager (AppManager, AppImageUpdate) can update the file too: the AppImage names its version and its update source. You need no manager for updates.

### Remove the AppImage

```sh
rm ~/Applications/Hyperbox.AppImage
rm -rf /var/tmp/velopack/Hyperbox
rm ~/.local/share/applications/email.hyperbox.Hyperbox.desktop ~/.local/share/dbus-1/services/email.hyperbox.Hyperbox.service
```

Your mail data and settings stay in `~/.hyperbox`.

## macOS

Hyperbox for macOS is a disk image with `Hyperbox.app` inside: `Hyperbox-X.Y.Z-macos-arm64.dmg` for Apple silicon, `Hyperbox-X.Y.Z-macos-x86_64.dmg` for an Intel Mac. It brings its own Qt. It needs macOS 15 or later.

- **One line:** `curl -fsSL https://hyperbox.email/install.sh | sh` downloads the DMG, checks it against `SHA256SUMS`, copies `Hyperbox.app` to `/Applications` and links `~/.local/bin/hyperbox` to it. `sh -s -- --uninstall` removes both.
- **Homebrew:** `brew install --cask daedlock/tap/hyperbox` takes the cask from Hyperbox's tap ([daedlock/homebrew-tap](https://github.com/daedlock/homebrew-tap)); each release updates it. The app updates itself, so `brew upgrade` leaves it alone; `brew uninstall --cask hyperbox` removes it, and `--zap` also removes your mail and settings (`~/.hyperbox`). Homebrew downloads with a quarantine mark, so the first open asks as below.
- **By hand:** open the DMG from the [releases page](https://github.com/daedlock/hyperbox/releases) and drag Hyperbox to Applications.

The first open: the releases are signed with Hyperbox's own certificate, but not notarized by Apple (the Apple Developer Program is an open point in [ADR 0017](adr/0017-distribution-and-updates.md)). The one-line installer downloads with `curl`, which sets no download quarantine, so the app opens at once. A DMG from the browser is quarantined: the DMG opens, and at the app's first open macOS says it cannot verify it. Click Done, then allow it in System Settings › Privacy & Security › Open Anyway, and open it again. To skip this, run the one-line installer after the drag: it checks the installed copy and takes the quarantine off. This happens once: the app's own updates need no second allow, and they keep the keychain access and the permissions you gave.

What works as on Linux: the account secrets go in the login keychain (Keychain Access shows them under `email.hyperbox.Hyperbox`); notifications come through Notification Center (macOS asks you to allow them at the first start; the app's banners and sounds are in System Settings › Notifications › Hyperbox); the Unified Inbox's new-mail count is the Dock badge; closing the window keeps Hyperbox running, and a click on the Dock icon brings it back; "Open at login" in Settings › Notifications adds Hyperbox to the login items; a `mailto:` link in the browser starts a new message when Hyperbox is the default mail app (System Settings › Desktop & Dock › Default email app, or Mail › Settings › General). The app follows the system appearance (light or dark) and the accent colour.

Updates: the app looks for a new version at start and every 6 hours, downloads it in the background, and replaces `Hyperbox.app` when Hyperbox quits ([ADR 0017](adr/0017-distribution-and-updates.md)).

To remove Hyperbox by hand: move `Hyperbox.app` to the Bin. Your mail and settings stay in `~/.hyperbox`; the secrets stay in the keychain.

## Windows

Hyperbox for Windows is an installer, `Hyperbox-X.Y.Z-windows-x86_64-Setup.exe`, on the [releases page](https://github.com/daedlock/hyperbox/releases). It brings its own Qt, and the Microsoft C++ runtime when the PC does not have it. It needs Windows 10 (version 1903) or later on an x64 PC. For an ARM PC (Windows 11 on ARM, such as a Snapdragon laptop) there is `Hyperbox-X.Y.Z-windows-arm64-Setup.exe` and its portable zip; it is a beta: it is built and checked like the x64 one, but not yet tested on an ARM device.

The installer puts Hyperbox in your user's folder (no administrator) and adds it to the Start menu and the desktop.

**One line in PowerShell** (`packaging/install.ps1`, a file of each release; Windows PowerShell 5.1, which Windows 10 and 11 have):

```powershell
irm https://hyperbox.email/install.ps1 | iex
```

1. It finds the processor of Windows itself (x64, or ARM64), also from a PowerShell that runs under x64 emulation on an ARM PC, and checks the Windows version (10 version 1903 or later; Windows 11 for ARM64).
2. It downloads `SHA256SUMS` and the release's `Hyperbox-X.Y.Z-windows-<arch>-Setup.exe`, and stops if the checksum is wrong.
3. It runs Setup.exe with no dialogs (`--silent`). An installed Hyperbox of the same or a newer version stays as it is.

The options are environment variables, because `iex` passes no arguments: `$env:HYPERBOX_VERSION = 'X.Y.Z'` installs that release, `$env:HYPERBOX_UNINSTALL = '1'` removes Hyperbox (the mail, settings and secrets stay), `$env:HYPERBOX_FORCE = '1'` installs again, `$env:HYPERBOX_RELEASE_BASE_URL` names a mirror of the releases. A Setup.exe that the script downloads has no "downloaded from the internet" mark, so SmartScreen does not ask.

**Scoop:** the portable build from Hyperbox's bucket ([daedlock/scoop-bucket](https://github.com/daedlock/scoop-bucket)); each release updates it. It adds Hyperbox to the Start menu (Scoop Apps) and a `hyperbox` command.

```powershell
scoop bucket add hyperbox https://github.com/daedlock/scoop-bucket
scoop install hyperbox/hyperbox
```

The app updates itself in its folder; `scoop update hyperbox` also updates it, and `scoop uninstall hyperbox` removes it (your mail and settings stay).

To use Hyperbox with no install, download `Hyperbox-X.Y.Z-windows-x86_64-Portable.zip` (or `windows-arm64`) from the same page, unzip it to a folder you can write to, and start `Hyperbox.exe`. It updates itself in that folder.

The first start: the releases do not have a code signing certificate from a known publisher yet ([ADR 0028](adr/0028-windows-platform-layer.md)), so SmartScreen can say "Windows protected your PC". Click More info, then Run anyway. This happens once: the app's own updates need no second allow.

What works as on Linux: the account secrets go in the Credential Manager (Control Panel › Credential Manager › Windows Credentials, under `email.hyperbox.Hyperbox`); notifications are Windows notifications (their settings are in Settings › System › Notifications › Hyperbox); the icon in the notification area shows the inbox state, and the taskbar button shows the new-mail count; closing the window keeps Hyperbox running in the notification area; "Open at login" in Settings › Notifications adds Hyperbox to the startup apps; a `mailto:` link starts a new message when Hyperbox is the default mail app (Settings › Apps › Default apps › Hyperbox, or the button in Hyperbox's Settings). The app follows the Windows light or dark mode and the accent colour.

Updates: the app looks for a new version at start and every 6 hours, downloads it in the background, and installs it when Hyperbox quits ([ADR 0017](adr/0017-distribution-and-updates.md)).

To remove Hyperbox: Settings › Apps › Installed apps › Hyperbox › Uninstall. Your mail and settings stay in your user folder's `.hyperbox`; the secrets stay in the Credential Manager.

## Keyring (Linux)

Hyperbox keeps account passwords and sign-in tokens in the Secret Service keyring (on macOS: the login keychain; on Windows: the Credential Manager; both with nothing to set up). GNOME and KDE Plasma start one. On a tiling window manager (Sway, Hyprland, i3, niri) or another desktop without one, install and start a keyring before you add an account:

- `gnome-keyring`: start it with your session, for example `exec gnome-keyring-daemon --start --components=secrets` in your compositor's config, or through PAM (see your distribution's wiki);
- or KeePassXC with "Secret Service integration" on.

The tray icon needs a StatusNotifierItem tray (Waybar's `tray` module, KDE, GNOME with the AppIndicator extension). Notifications need a notification service (mako, dunst, swaync, the desktop's own).

## Install a source build for your user

Run these lines from the project root after `cargo build --release -p hyperbox`. They install the binary, the desktop entry, the D-Bus service file and the icons:

```sh
bin_dir="$HOME/.local/bin"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 target/release/hyperbox "$bin_dir/hyperbox"
install -Dm644 crates/desktop/data/email.hyperbox.Hyperbox.desktop "$data_dir/applications/email.hyperbox.Hyperbox.desktop"
sed "s|/usr/bin/hyperbox|$bin_dir/hyperbox|" crates/desktop/data/email.hyperbox.Hyperbox.service | install -Dm644 /dev/stdin "$data_dir/dbus-1/services/email.hyperbox.Hyperbox.service"
mkdir -p "$data_dir/icons" && cp -r crates/desktop/data/icons/hicolor "$data_dir/icons/"
update-desktop-database "$data_dir/applications"
```

`$bin_dir` must be on your desktop session's `PATH` for launchers that run `Exec=hyperbox`. An AppImage does not replace this desktop entry: remove it first if you change to the AppImage.

The icons are the app icon at 16 to 512 px and as an SVG (`scalable`), and the tray glyphs (`symbolic`). They replace the icons of an earlier install.

### Why each file

- **The desktop entry** is `DBusActivatable`. A launcher or dock reaches a running Hyperbox over D-Bus and opens its window at once. When Hyperbox does not run, the bus starts it ([ADR 0009](adr/0009-background-process-and-launcher.md)).
- **Mail links.** The desktop entry says Hyperbox opens `mailto:` links (`MimeType=x-scheme-handler/mailto`): a mail link in a browser or another app then starts a new message in Hyperbox. To make Hyperbox the default for mail links, run `xdg-mime default email.hyperbox.Hyperbox.desktop x-scheme-handler/mailto` (or choose it in your desktop's default apps).
- **The `hyperbox:` link.** The desktop entry handles `x-scheme-handler/hyperbox`. After a Google or Microsoft sign-in, the browser page's "Open Hyperbox" button opens `hyperbox://return`, which brings the running Hyperbox to the front. `update-desktop-database` (from `desktop-file-utils`) lets `xdg-open` find the handler.
- **The portal** uses the desktop entry to identify Hyperbox for notifications, the background permission and start at login.
- **The tray icon** is the one-color glyph: a box with paper inside while new mail waits, an empty box when the inbox is clear. The desktop gives the installed symbolic icon its panel's text color. Without the installed icons, the glyph is white on a dark desktop and black on a light one.

Closing the window keeps Hyperbox running with its tray icon. Quit from the tray menu or with <kbd>Ctrl</kbd>+<kbd>Q</kbd>.
