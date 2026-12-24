# Make a release

The release workflow (`.github/workflows/release.yml`, [ADR 0017](adr/0017-distribution-and-updates.md)) makes a release in one run: it tags the next version, builds Hyperbox once for each architecture, each on a native runner (Linux x86_64 and aarch64, macOS arm64 and x86_64, Windows x64 and ARM64). Each Linux build job runs **one** cargo build in an Ubuntu 22.04 container (24.04 for aarch64, see below) with Qt 6.12.0 from Qt's own builds (`packaging/appimage/build.sh`). linuxdeploy puts Qt and Qt WebEngine next to the binary in an AppDir, and the job makes all of the architecture's files from that one AppDir:

| File | For |
| --- | --- |
| `Hyperbox-X.Y.Z-linux-<arch>.AppImage` | Ubuntu, Debian, Fedora, other Linux. Made by `vpk pack` (Velopack). |
| `Hyperbox-X.Y.Z-linux-<arch>.AppImage.zsync` | AppImage managers and AppImageUpdate: the block list of the AppImage, to download only what changed. |
| `Hyperbox-X.Y.Z-linux-<arch>-full.nupkg`, `…-delta.nupkg`, `releases.linux-<arch>.json`, `assets.linux-<arch>.json` | The AppImage's updates: the packages and the feed that installed AppImages read. |
| `hyperbox-X.Y.Z-<arch>.tar.gz` | The AUR package `hyperbox-bin`: the same AppDir in `opt/hyperbox`. |
| `install.sh` | The one-line installer (`packaging/install.sh` of the release commit). `https://hyperbox.email/install.sh` redirects to the latest release's copy (`_redirects` in `daedlock/hushbox-site`). |

Every file that people download names its version (owner, 2026-12-05), so a download says what it installs. Only the files that must keep one name do not: `install.sh` (its stable URL), `SHA256SUMS` and the Velopack feed files (`releases.*.json`, `assets.*.json`, `RELEASES-*`), whose names the installed apps look for. vpk names the AppImage without the version, and `build.sh` renames it; nothing refers to its name. The installer finds the versioned file in `SHA256SUMS` and still installs the older releases, whose files have no version. The download page reads the latest version from GitHub's API to link the versioned files.

It adds `SHA256SUMS` and publishes the GitHub release with all the files and notes made from the merged pull requests. Installed AppImages see the release when it is published, so they update at once.

## Updates (Velopack)

The feed is the GitHub releases of `daedlock/hyperbox`: the app asks GitHub's API for the latest releases and reads `releases.linux-<arch>.json` from them (`crates/app/src/updater.rs`). Each architecture is a Velopack channel (`linux-x86_64`, `linux-aarch64`). The pack ID `Hyperbox` and the channel names are in every installed AppImage: never change them.

- Before it packs, the build downloads the last published release's full package (`vpk download github`), so `vpk pack` also makes a delta package from it. The first release has no delta.
- `prepare` makes the release as a draft; each build job uploads its architecture's AppImage, update packages, feed and AUR tarball to it; `publish` adds `SHA256SUMS` and `install.sh` and makes it public. Installed AppImages see the new version only then, with every file in place. The last release's full package (downloaded for the delta) stays out.
- A pre-release is not in the feed. To take back a bad release, delete it or mark it a pre-release; an AppImage that already updated stays on that version until a newer one comes.
- The tarball has no Velopack files (`usr/bin/UpdateNix`, `usr/bin/sq.version`), so the AUR package never updates itself; the Arch source package (`PKGBUILD.source`) is built without the `updater` feature.

### AppImage managers

The AppImage also tells other tools where its updates are. Its runtime holds the update information `gh-releases-zsync|daedlock|hyperbox|latest|Hyperbox-*-linux-<arch>.AppImage.zsync` (`packaging/appimage/update-info.py` writes it before `vpk pack`), and its desktop file has the `X-AppImage-*` keys (`build.sh`). `smoke.sh` checks both. AppImageUpdate and managers such as AppManager read them.

Velopack does not use any of this, and the two do not meet: each puts a whole AppImage at the same path, the update package holds the same bytes as the AppImage, and Velopack installs only a version newer than the one that runs. Installed tools look for the name pattern, so keep the AppImage's name.

### Test an update before a release

`HYPERBOX_UPDATE_FEED` points the app at another feed: a folder or a URL. Pack two versions into one folder, start the older AppImage with the variable, and quit it:

```sh
HYPERBOX_UPDATE_FEED=/path/to/feed ./Hyperbox-0.1.20-linux-x86_64.AppImage
```

Velopack keeps the packages it downloads in one folder per app, `/var/tmp/velopack/Hyperbox/packages`, not one per AppImage file. A test copy therefore downloads the test version into the folder that the installed Hyperbox reads, and the installed Hyperbox applies it at its next quit. Run the test with a private `/var/tmp`, for example in a mount namespace:

```sh
unshare -Urm sh -c 'mount -t tmpfs tmpfs /var/tmp && HYPERBOX_HOME=/tmp/hb-test HYPERBOX_UPDATE_FEED=/path/to/feed APPIMAGE_EXTRACT_AND_RUN=1 ./Hyperbox-0.1.20-linux-x86_64.AppImage --demo'
```

After the update, Velopack starts the new version again. End that copy before you leave the namespace's shell, and check that `/var/tmp/velopack/Hyperbox/packages` holds no test package.

The workflow runs in the repo `daedlock/hyperbox`, where all work happens, so each binary is built from the source that people can see (GPL-3.0).

## For distribution packagers

A package manager updates a packaged Hyperbox, so the package must not update itself. Hyperbox finds how it was installed when it starts (`crates/app/src/install.rs`). All the settings below apply at build time. There is no run-time setting that changes the install kind.

### Turn off the updater

- **The cargo feature `updater`** (on by default). Build with `--no-default-features` to remove it: the binary then has no Velopack code.
- **`HYPERBOX_DISABLE_AUTOUPDATE=1`** in the build environment. It has the same effect as the feature off, for a build that keeps the default features (as Telegram's `TDESKTOP_DISABLE_AUTOUPDATE`). Only the value `1` turns the updater off.

### Tell the person how to update

- **`HYPERBOX_UPDATE_EXPLANATION="text"`** in the build environment (as Zed's `ZED_UPDATE_EXPLANATION`). The updater is then off, also when the `updater` feature is in the build. Settings › About shows the package state with this text in place of an update command. Keep the text short: it wraps, and a text of more than 3 lines is a packaging bug. A text of only spaces counts as no text.
- **The marker `/opt/hyperbox/package.json`**, for a package that installs the release build in `/opt/hyperbox` (the AUR package `hyperbox-bin` writes it). Hyperbox reads it only when the running program is in `/opt/hyperbox`, so an AppImage on the same computer stays an AppImage. Each field is optional:

  | Field | What About shows |
  | --- | --- |
  | `manager` | Nothing. It names the package manager for people who read the file. |
  | `label` | The tag next to the version ("AUR"). Without it: "distribution package". |
  | `source` | Where the package came from: "Installed from the AUR." Without it: "Packaged by your distribution." |
  | `update` | The exact command that updates Hyperbox, with a copy button. Without it: no command. |
  | `version` | The installed package version. When the package manager installs a newer version than the one that runs, About shows "Restart to update". |

  Example:

  ```json
  {"manager": "pacman", "label": "AUR", "source": "the AUR", "update": "yay -Syu hyperbox-bin", "version": "0.1.0"}
  ```

  A marker that is not valid JSON still makes the install a package, with no command.

### Detection order

The first rule that matches wins:

1. `HYPERBOX_UPDATE_EXPLANATION` is set and not blank: a package.
2. `/opt/hyperbox/package.json` exists and the running program is in `/opt/hyperbox`: a package.
3. Velopack's install context (an AppImage that `vpk pack` made), and the updater is in the build and not turned off: an AppImage that updates itself.
4. Anything else: a source build. It does no update checks.

### What a package install does on the network

A package install never downloads an update and never replaces its files. It asks GitHub for the latest release of `daedlock/hyperbox` (one request every 6 hours, and when the person presses "Check for updates") to say that a newer version exists. The person can stop the automatic checks with the "Check for new versions" switch in Settings › About.

### Examples

Fedora (RPM spec, `%build`):

```sh
export HYPERBOX_DISABLE_AUTOUPDATE=1
export HYPERBOX_UPDATE_EXPLANATION="Update Hyperbox with your package manager: sudo dnf upgrade hyperbox"
cargo build --release --locked -p hyperbox
```

Debian (`debian/rules`), with the feature off:

```make
export HYPERBOX_UPDATE_EXPLANATION = Update Hyperbox with your package manager: sudo apt upgrade hyperbox

override_dh_auto_build:
	cargo build --release --locked -p hyperbox --no-default-features
```

`HYPERBOX_UPDATE_EXPLANATION` alone also turns the updater off. Set `HYPERBOX_DISABLE_AUTOUPDATE=1` or remove the feature too, so that the binary has no Velopack code.


## Secrets

The values are in the public repo, in the environment `release` (Settings → Environments). Only `main` and tags `v*` may use that environment, and the workflow asks for it only for a release (not for a dry run), so a branch or a pull request never sees them, and a pull request from a fork gets no secrets at all. Nobody can read a secret back, and logs show it as `***`.

| Secret | Value |
| --- | --- |
| `HYPERBOX_GOOGLE_CLIENT_ID` | The client ID of the Google "Desktop app" OAuth client. |
| `HYPERBOX_GOOGLE_CLIENT_SECRET` | Its client secret. Google says that the secret of an installed app is not a secret, but its token endpoint asks for it. |
| `HYPERBOX_MICROSOFT_CLIENT_ID` | The application (client) ID of the Microsoft Entra public client. |
| `HYPERBOX_LOGO_DEV_TOKEN` | Optional: the publishable logo.dev key (`pk_…`) for sender logos. |

None of these is confidential: a client ID is in every sign-in URL, and anyone can read all of them from the binary. They stay out of git so that forks and source builds make their own clients and do not use Hyperbox's quota and consent screen.

`crates/auth/build.rs` and `crates/app/build.rs` read them at build time. A build without them still works: sign-in then reads the environment or `~/.hyperbox/*.env` (`~/.hyperbox-devel/` in a debug build) at run time. The environment and those files also come before the built-in client.

## The version

The version lives in the git tags, not in `Cargo.toml`: its `[workspace.package] version` is the placeholder `0.0.0-dev` on purpose. Every crate gets `CARGO_PKG_VERSION` as a compile input, so a version in `Cargo.toml` made each release compile the whole workspace again (about 4 minutes), code change or not. The release build passes the tag as `HYPERBOX_VERSION`; only `crates/app/src/main.rs` reads it (`option_env!`) and hands it to `hyperbox_core::set_version()`, which About, the update check and the HTTP clients' User-Agent read. A build by hand reports `0.0.0-dev`. `packaging/appimage/build.sh` and `packaging/aur/PKGBUILD.source` set the variable for the binary they build.

## Make the release

1. Open Actions → **Release** → **Run workflow**, on `main`.
2. Choose `bump` (`patch`, `minor` or `major`), or write the exact `version` (for example `0.2.0`; it wins over `bump`). Leave `dry_run` off. Run it.

The run does the rest:

| Job | What it does |
| --- | --- |
| `prepare` | Takes the last version from the highest `vX.Y.Z` tag, computes the next one, tags the commit `vX.Y.Z` as `github-actions[bot]`, pushes the tag and makes the draft release. No commit: the version is the tag. |
| `build (x86_64)` (and `build (aarch64)` when it is on) | Build that commit (see above) with `HYPERBOX_VERSION=X.Y.Z`, and upload the files to the draft. |
| `publish` | Adds `SHA256SUMS` (every architecture's lines) and `install.sh`, and publishes the draft. |

**Dry run:** run it with `dry_run` on, from any branch. `prepare` computes the version but makes no tag and no release, and the builds use no secrets. The files are the run's artifacts: download them to test an AppImage or the AUR package.

**A tag by hand** also works: push a tag `vX.Y.Z`; its version is the release's.

If a build fails after `prepare` pushed the tag, the tag and the draft stay (a draft is invisible to installed AppImages): use "Re-run failed jobs" when the cause was outside the code. When the code must change, delete the draft and the tag, merge the fix and run the workflow again.

Nothing remains by hand: after `publish`, the `aur` job updates the AUR package `hyperbox-bin`, the `manifests` job the Homebrew tap and the Scoop bucket, and the `winget` job opens the winget pull request (below). A release is one click.

## aarch64 (beta)

The aarch64 entry of the matrix builds on GitHub's free ARM runner (`ubuntu-24.04-arm`, or `RUNNER_ARM64`). Qt's aarch64 build of 6.12 (from aqtinstall) needs glibc 2.38, and qmake does not start on Ubuntu 22.04 (glibc 2.35; seen in the first dry run, 2026-11-29), so its build image is Ubuntu 24.04 (the Dockerfile's `BASE`; it installs `libasound2t64` where 22.04 has `libasound2`). The aarch64 AppImage needs glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40 or later (`install.sh` checks it). It is a beta: built only, with no smoke check and no run on an ARM machine yet (the owner, 2026-12-17). The channel is `linux-aarch64`; the AUR package takes its tarball (`publish.sh`).

## Runners and caches

The build jobs run on `${{ vars.RUNNER_X64 || 'ubuntu-latest' }}` and `${{ vars.RUNNER_ARM64 || 'ubuntu-22.04-arm' }}`: GitHub's free runners (ARM runners are free in public repos). To use faster runners, set the repo variables (Settings → Secrets and variables → Actions → Variables). For Blacksmith (after its GitHub app is installed), for example:

| Variable | Value |
| --- | --- |
| `RUNNER_X64` | `blacksmith-16vcpu-ubuntu-2404` |
| `RUNNER_ARM64` | `blacksmith-16vcpu-ubuntu-2404-arm` |

The build runs in its own Ubuntu 22.04 container, so the runner's Ubuntu version does not change the files. Remove the variables to go back to GitHub's runners.

### The Mac mini runner

The macOS job runs on the Mac mini when the repo variable `RUNNER_MACOS_ARM64` is `hyperbox-mac` (without it, on GitHub's `macos-15`). A GitHub Mac often waits 5 to 10 minutes in the queue, and each run downloads Qt and the tools again; on the Mac mini, the job starts at once, and these stay between runs:

- the target folder, `~/hyperbox-target/qt-<Qt version>` (outside the checkout, which the checkout cleans; a new Qt version starts a new folder, because cargo does not compile cxx-qt's C++ again when Qt changes),
- Qt in `~/Qt/<version>/macos` (aqtinstall, on the first run with that version),
- dmgbuild in `~/.venvs/dmgbuild`, vpk in `~/.dotnet/tools`, sccache's local cache (the GitHub cache is off there).

The signing keychain of a run is deleted at its end. The setup on the Mac:

- The runner runs as the owner's account `ctomac`, in its GUI session (a Mac runner needs a window server: the smoke check starts the app for 8 s, and its window shows on the Mac's screen). It is in `~/actions-runner` (name `mac-mini`, label `hyperbox-mac`), a launch agent that `./svc.sh install` made: it starts at login (the Mac logs in by itself), and `./svc.sh status`, `stop`, `start` manage it. Its logs are in `~/Library/Logs/actions.runner.daedlock-hyperbox.mac-mini/`.
- A job runs with the owner's files, keys and sign-ins. Only the release workflow names `hyperbox-mac`, and pull requests from forks wait for the owner's approval before any workflow runs (Settings → Actions → "Require approval for all outside collaborators"), so only code the owner merged runs there. The plan is to move the runner into a Tart macOS VM (a VM for each job, as GitHub does), which takes the owner's account out of reach.
- The Mac's home line loses about one request in fifty to Apple's timestamp server, and codesign asks once for each signed part: vpk's `--deep` sign of the app (about 120 parts) failed in three releases out of three. `build.sh` puts `packaging/macos/codesign-shim/codesign` first on PATH: a `--deep` sign of an app signs its parts itself, six at a time, then the app, and a sign whose timestamp was lost runs again (up to five times). On GitHub's Macs it changes nothing but the order.
- To go back to GitHub's Macs, delete the variable. To remove the runner: `./svc.sh uninstall`, then `./config.sh remove` with a removal token.

### The agent-env runner

The Windows job runs on agent-env (the Hetzner VM) when the repo variable `RUNNER_WINDOWS` is `hyperbox-win` (without it, on `RUNNER_X64` or GitHub's `ubuntu-latest`). It then builds at the same time as the Linux job on GitHub's runner, on 12 cores in place of 4. These stay between runs: the target folder (`~/hyperbox-target/windows-qt-<Qt version>`), sccache's local cache (the GitHub cache is off there), cargo-xwin's MSVC CRT and SDK, Qt for Windows (`~/qt-win`), .NET and vpk.

- The runner runs as the user `gha` (no sudo, no docker group), so a job cannot read `/root`, where the Windows signing key is kept. The job gets the key from the release environment's secret, as on GitHub. It is in `/home/gha/runner` (name `agent-env`, label `hyperbox-win`), a systemd service (`actions.runner.daedlock-hyperbox.agent-env`; `./svc.sh status`, `stop`, `start` as root in that folder).
- The build tools (clang, lld, llvm, 7z, osslsigncode) and jq (which `taiki-e/install-action` needs) are installed on the machine; the job installs the build tools with apt only where they are missing, and a tool that an action installs with sudo must be installed on the machine first.
- The job's sccache server listens on port 4237 (`SCCACHE_SERVER_PORT`). sccache compiles inside its server, and builds as root on agent-env start one on the default port 4226: a job that used it would compile as root.
- Qt's system libraries are installed on the machine; `install-qt-action` installs them (apt with sudo) only on GitHub's runners.
- Only the release workflow names `hyperbox-win`, and pull requests from forks wait for the owner's approval, as for the Mac mini.
- Disk: each job first removes the target folder of another Qt version, and this one when it is larger than 30 GB or the disk has less than 40 GB free; sccache keeps at most 10 GB. Together the runner holds about 50 GB at most (`/home/gha`). The GitHub cache steps for cargo-xwin and Qt for Windows run only on GitHub's runners.
- To go back to GitHub's runner, delete the variable. To remove the runner: `./svc.sh uninstall`, then `./config.sh remove` with a removal token.

Caches keep a release run from compiling everything again:

- **The build image** (Ubuntu 22.04, Qt, linuxdeploy, vpk with .NET; `packaging/appimage/Dockerfile`) is in GHCR: `ghcr.io/daedlock/hyperbox-build:<qt-version>-<arch>-<Dockerfile hash>`. A run pulls it; only a changed Dockerfile builds and pushes a new tag (once for each architecture). vpk and .NET are in the image, so no run downloads them.
- **Compiled code: sccache** with the GitHub Actions cache (`mozilla-actions/sccache-action`). The container runs the runner's sccache binary with the cache token, and both Rust and the C++ that cxx-qt compiles through `cc` go through it (`RUSTC_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER`). sccache hashes every file a crate reads, also the sign-in clients that `crates/auth/build.rs` writes, so a changed secret compiles again. The end of the build step prints `sccache --show-stats` (hit rate).
- **Downloaded crates: `Swatinem/rust-cache`** with `cache-targets: false` (the registry and git sources only, no multi-GB `target/`), one key for each architecture.

Each job has a `timeout-minutes` and only the permissions it needs (`prepare` and `publish`: contents write; `build`: packages write for GHCR). Runs do not overlap (`concurrency: release`).

The caches work on Blacksmith too: Blacksmith serves the GitHub Actions cache from its own storage. Blacksmith's own drop-ins (`useblacksmith/cache`, its Docker layer cache) are optional.

## Build on your machine

```sh
packaging/appimage/docker.sh      # dist/appimage/ and dist/hyperbox-<version>-<arch>.tar.gz, needs Docker
```

It builds for the machine's architecture and reads the same names as the workflow, from the environment or from the project's `.env`.

## AUR

The `aur` job (an Arch Linux container) clones `hyperbox-bin` from the AUR, runs `packaging/aur/publish.sh` (it sets `pkgver`, `pkgrel=1` and the checksums of the tarballs, leaves out an architecture without a tarball, writes `.SRCINFO` and commits as "Hyperbox Release Bot <hello@hyperbox.email>"), and pushes to `master`. The first push creates the package. In a dry run it stops before the push and shows the commit.

It needs, in the public repo:

| Name | Kind | Value |
| --- | --- | --- |
| `AUR_SSH_PRIVATE_KEY` | secret of the `release` environment | An ed25519 key used only for this. Its public key is on the AUR account `dlock` (https://aur.archlinux.org/account). |
| `AUR_KNOWN_HOSTS` | repo variable | The output of `ssh-keyscan aur.archlinux.org`. The push checks the host against it (`StrictHostKeyChecking=yes`). |

By hand (the same script):

```sh
git clone ssh://aur@aur.archlinux.org/hyperbox-bin.git ~/aur/hyperbox-bin
packaging/aur/publish.sh 0.1.0 ~/aur/hyperbox-bin   # reads the release's SHA256SUMS, commits
cd ~/aur/hyperbox-bin && makepkg -si && git push
```

`hyperbox-bin` installs the release tarball in `/opt/hyperbox`, with its own Qt: an Arch Qt upgrade does not break it. It depends only on the system libraries that the bundled Qt leaves out.

### The package marker

A package that a package manager installs writes `package.json` next to `AppRun` (for `hyperbox-bin`: `/opt/hyperbox/package.json`). It tells the app that the package manager updates it: the app never updates itself, even with the `updater` feature built in, and About shows the update command. One line of JSON:

```json
{"manager":"pacman","package":"hyperbox-bin","update":"yay -Syu hyperbox-bin"}
```

| Key | Value |
| --- | --- |
| `manager` | The package manager: `pacman`, later `apt`, `dnf`. |
| `package` | The package name. |
| `update` | The command that a person runs to update it, shown as it is. |

A deb or rpm package writes the same file with its own values (for example `{"manager":"apt","package":"hyperbox","update":"sudo apt update && sudo apt install hyperbox"}`). The AppImage and the installer (`install.sh`) write no marker: the AppImage updates itself. The app reads the marker in the update screen (not in this release).

`packaging/aur/PKGBUILD.source` is a draft of a source package `hyperbox` that builds against Arch's Qt 6 on the person's machine. It is not published.

## Homebrew, Scoop and winget

After `publish`, the `manifests` job updates the Homebrew tap and the Scoop bucket, and the `winget` job opens a pull request to Microsoft's winget repo. Each one fails alone: the release stays published.

- **Homebrew** ([daedlock/homebrew-tap](https://github.com/daedlock/homebrew-tap), `Casks/hyperbox.rb`) and **Scoop** ([daedlock/scoop-bucket](https://github.com/daedlock/scoop-bucket), `bucket/hyperbox.json`): `packaging/publish-manifest.sh` fills the templates in `packaging/homebrew/` and `packaging/scoop/` with the version and the release's `SHA256SUMS` lines (the two DMGs; the two portable zips), commits in a clone, and the job pushes. The cask says `auto_updates true` and the bucket's app updates itself: both stay the Velopack releases. By hand: `packaging/publish-manifest.sh homebrew 0.1.64 <clone>`, check the commit, push.
- **winget** (`Hyperbox.Hyperbox` in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs)): komac copies the last version's manifest with the new Setup.exe files (x64, ARM64) and opens the pull request from the token owner's fork. Microsoft's checks and a reviewer merge it, so a new version reaches `winget install Hyperbox.Hyperbox` some hours or days after the release. The manifest runs Setup.exe with `--silent`, for the user (no administrator); its entry in Settings › Apps (`ProductCode: Hyperbox`) lets winget see an installed copy and its version. komac can update only a package that winget-pkgs already has: until Microsoft merges the first version's pull request, the job warns and passes, and those versions do not go to winget.

| Name | Kind | Value |
| --- | --- | --- |
| `HOMEBREW_TAP_DEPLOY_KEY` | secret of the `release` environment | The private half of an ed25519 deploy key with write access on `daedlock/homebrew-tap` (its Settings › Deploy keys, "Hyperbox release workflow"). |
| `SCOOP_BUCKET_DEPLOY_KEY` | secret of the `release` environment | The same for `daedlock/scoop-bucket`. |
| `WINGET_TOKEN` | secret of the `release` environment | A classic GitHub token with the `public_repo` scope only, of the account whose fork of winget-pkgs gets the branches. |

## Nix

The flake (`flake.nix`, `nix/package.nix`) builds from the source at any commit or tag with the Qt of nixpkgs (nixos-unstable): there is no job, and nothing to publish. cxx-qt finds every Qt module through one qmake, and nixpkgs keeps each module in its own prefix, so the package joins them in one tree with a qmake that reports it (`qt.conf`). Qt's setup hook sets `QMAKE` again, so the package sets it in `preBuild`. It builds without the `updater` feature and sets `HYPERBOX_UPDATE_EXPLANATION`. It sets `HYPERBOX_MICROSOFT_CLIENT_ID` (an application ID, not a secret) so Microsoft sign-in works; it carries no Google client, because the Google client has a secret and secrets stay out of the repo (OWASP ASVS: the CASA assessment for the Gmail scope follows it). When the Microsoft client changes, change `nix/package.nix` too. When nixpkgs moves to a Qt that the app does not build with, pin `flake.lock` to an older nixpkgs. To check: `nix build .#hyperbox -L` (agent-env has Nix with flakes).

## Discord

The `discord` job posts each published release in the Discord releases channel as plain text with the server's emoji: the version, a link to the release notes, one line per pull request (its title without the area before the colon) and the install command. It runs after `publish`, never in a dry run. A failed post fails only this job: the release stays published.

| Name | Kind | Value |
| --- | --- | --- |
| `DISCORD_RELEASES_WEBHOOK` | secret of the `release` environment | The webhook URL of the releases channel (Discord: channel settings → Integrations → Webhooks). Without it, the job writes a warning and posts nothing. |

By hand (the same script), for example to post a release again:

```sh
packaging/discord-release.py v0.1.41 --dry-run                          # prints the message
DISCORD_RELEASES_WEBHOOK=<url> packaging/discord-release.py v0.1.41     # posts it
```

## macOS

The job `build-macos` runs `packaging/macos/build.sh` on a Mac runner (`macos-15`, Apple silicon; the repo variable `RUNNER_MACOS_ARM64` names another), once for each architecture (the matrix: `arm64`, then `x86_64` for Intel Macs, on the same Apple silicon Mac). One cargo build for each, then (`<arch>` is `arm64` or `x86_64`):

| File | For |
| --- | --- |
| `Hyperbox-X.Y.Z-macos-<arch>.dmg` | The disk image people download: `Hyperbox.app` and a link to Applications, each in a frosted well on the app icon's lilac background (`packaging/macos/dmg/`, drawn by `background.py`; the icon positions are in `settings.py`; `dmgbuild` lays the window out without Finder scripting, so it also works on a headless Mac). The mounted volume shows `hyperbox-volume.icns`. The icons come from `crates/desktop/data/icons/macos/build.py` (on a Mac with Xcode 26 or later; its outputs are committed). The volume icon's drive is a 3D render, `macos/volume/drive.png`, made by `macos/volume/render.py` in Blender (`blender -b --factory-startup -P …/render.py`); it is committed too. |
| `Hyperbox-X.Y.Z-macos-<arch>-full.nupkg`, `…-delta.nupkg`, `releases.macos-<arch>.json`, `assets.macos-<arch>.json` | The app's own updates (Velopack, channel `macos-<arch>`): `UpdateMac` in the bundle replaces `Hyperbox.app` when the app quits. |

Steps of `build.sh`: `bundle.py` makes `Hyperbox.app` (Info.plist, the icon, the binary); `macdeployqt` copies Qt, the plugins and the QML modules into it; `vpk pack` adds the updater and makes the packages; the finished app comes out of vpk's portable zip into the DMG. `smoke.sh` checks that the DMG is unsigned or notarized, mounts it, checks the signature, that no library points outside the bundle, that the updater is in place, and that the demo starts and runs for 8 s on the offscreen platform.

**Signing.** The `release` environment holds the certificate as `APPLE_CERTIFICATE_P12` (a base64 `.p12`) and `APPLE_CERTIFICATE_PASSWORD`. The job signs the bundle with it, with the hardened runtime and `packaging/macos/hyperbox.entitlements` (the QML engine's JIT, Qt's frameworks from the bundle). The DMG gets a signature only when it is notarized: macOS checks a signed disk image when the Finder opens it, and refuses one it does not trust ("Not Opened": 0.1.30 shipped a self-signed DMG that no browser download could open). An unsigned DMG is not checked. `smoke.sh` fails a signed DMG that carries no notarization ticket (`stapler validate`; GitHub's runners turn Gatekeeper off, so `spctl` there accepts everything).

- **Now: Hyperbox's self-signed certificate** ("Hyperbox Code Signing", 2026-12-06, valid until 2046). macOS does not trust it, so the first open still needs Open Anyway (docs/install.md). What it gives: every release has the same designated requirement (`certificate root = H"6801c945…"`), so the keychain items, the notification permission and the login item stay with the app after an update. An ad hoc signature is a new identity in each build, and macOS asks for all of them again. The owner keeps the private key and its password outside the repo; a new key is a new identity, and every Mac asks once more.
- **Later: a Developer ID Application certificate** in the same two secrets, with `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_PASSWORD` (an app-specific password): the job also notarizes the app and the DMG and staples the ticket, and macOS opens the app with no question. The Apple Developer Program is the owner's open point (ADR 0017). The change of certificate changes the identity once.
- **No certificate** (a fork): an ad hoc signature, with a warning in the run.

To make a self-signed certificate (`openssl` on any machine): a key and an X.509 certificate with `keyUsage = critical,digitalSignature`, `extendedKeyUsage = critical,codeSigning` and `basicConstraints = critical,CA:false`, then `openssl pkcs12 -export … -certpbe PBE-SHA1-3DES -keypbe PBE-SHA1-3DES -macalg sha1` (macOS's `security import` reads these algorithms), then `base64 -w0` of the `.p12` into `APPLE_CERTIFICATE_P12`.

**The oldest macOS.** Qt 6.12 runs on macOS 12 and later, but the ICU that the binary links statically comes from Homebrew's `icu4c` bottle, which is built for the macOS of the build machine: the runner's `macos-15` gives macOS 15 and later (`MACOSX_DEPLOYMENT_TARGET` and `LSMinimumSystemVersion` say 15.0). A DMG built on a newer Mac runs only on that macOS and later.

**On a Mac by hand** (the Mac mini, or a laptop): Rust, `brew install icu4c sccache dotnet@10` (and `DOTNET_ROOT=/opt/homebrew/opt/dotnet@10/libexec`; vpk 1.3.39-g8d2844f needs the .NET 10 runtime), Qt 6.12.0 from Qt's builds (`aqt install-qt mac desktop 6.12.0 clang_64 -m qtwebengine qtpdf qtwebchannel qtpositioning qtmultimedia qtshadertools`; Homebrew's qtwebengine does not match its qtdeclarative), `dotnet tool install -g vpk --version 1.3.39-g8d2844f`, `python3 -m venv ~/.local/share/hyperbox-tools && ~/.local/share/hyperbox-tools/bin/pip install dmgbuild` and that venv's `bin` on `PATH`, then `QMAKE=~/Qt/6.12.0/macos/bin/qmake HYPERBOX_VERSION=0.0.1-dev packaging/macos/build.sh` (vpk refuses a version below 0.0.1, so the workspace's `0.0.0-dev` placeholder does not work here). The DMG is in `dist/macos/`. A dev build runs without a DMG: `python3 tools/hb.py run` makes the dev app bundle (`target/debug/Hyperbox Devel.app`) and starts it.

**Intel Macs** (`HYPERBOX_MAC_ARCH=x86_64`, built on Apple silicon). Qt's macOS frameworks hold both architectures, and `build.sh` keeps the one it builds (`lipo -thin`); Rust builds with `--target x86_64-apple-darwin`. Homebrew has no Intel macOS bottles any more, so the ICU comes from `packaging/macos/icu.sh`: ICU 79.1 from its source release (SHA-256 pinned), built static for x86_64 under Rosetta (about 10 min, once; the Mac mini keeps it in `~/hyperbox-icu/79.1-x86_64`, GitHub's Macs in the Actions cache). The Mac needs Rosetta (`softwareupdate --install-rosetta --agree-to-license`; the Mac mini has it since 2026-12-17), and `smoke.sh` starts the Intel app under it.

## Windows

The Windows release builds on Linux (docs/adr/0028); no Windows machine is necessary. It builds for x64 and, as a beta, for ARM64 (`HYPERBOX_WIN_ARCH=x86_64` or `arm64`; `<arch>` below). The release workflow's `build-windows` job (a matrix of the two) runs it on an `ubuntu-latest` runner (Qt for Linux for the tools, `packaging/windows/cross-setup.sh` for Qt for Windows, cached between runs). sccache keeps the compiled Rust and C++ in the GitHub Actions cache, and the job caches cargo-xwin's MSVC CRT and Windows SDK (`~/.cache/cargo-xwin`): without the two caches the job took 44 min (a 15 min download from Microsoft and a 27 min compile). `packaging/windows/build.sh` makes, in `dist/windows/`:

- `Hyperbox-<version>-windows-<arch>-Setup.exe`: the installer. It installs for the person only (`%LocalAppData%\Hyperbox`, no administrator) and adds a Start menu and a desktop shortcut.
- `Hyperbox-<version>-windows-<arch>-Portable.zip`: the same app with no install. Unzip it anywhere and start `Hyperbox.exe`; it updates itself in its folder. The Microsoft C++ runtime DLLs are in the app folder (`packaging/windows/vc-runtime.py`, from Visual Studio's CRT redist), so it starts on a PC that does not have the runtime; the installed app has them too, and Setup.exe asks nothing. The mail and settings are in the same place as for an installed Hyperbox.
- The full package and `releases.windows-<arch>.json`: the app's own updates (Velopack), as on Linux and macOS. The channel is `windows-<arch>`.
- `dist/symbols/hyperbox.pdb`: the line tables, for the symbol upload.

**On a Linux machine by hand** (agent-env has it all): `clang`, `lld` and LLVM's tools (`apt install clang lld llvm`), `7z`, Rust from rustup, the .NET 10 SDK and `dotnet tool install -g vpk --version 1.3.39-g8d2844f`, then once `packaging/windows/cross-setup.sh ~/Qt/6.12.0/gcc_64` (the Linux Qt of the same version; it makes `~/qt-win`: Qt for Windows, `qmake-cross`, `env.sh`; with `HYPERBOX_WIN_ARCH=arm64`, `~/qt-win-arm64`), then `HYPERBOX_VERSION=0.0.1-dev packaging/windows/build.sh` (the same `HYPERBOX_WIN_ARCH`). A debug build for a quick look: `source ~/qt-win/env.sh && cargo xwin build --target x86_64-pc-windows-msvc -p hyperbox --bin hyperbox`, then `packaging/windows/deploy.py target/x86_64-pc-windows-msvc/debug/hyperbox.exe ~/qt-win/msvc2022_64 <folder>`, and copy the folder to the PC.

**ARM64 (beta).** The same scripts with Qt's `msvc2022_arm64` build (`~/qt-win-arm64`) and Rust's `aarch64-pc-windows-msvc`. Qt for ARM64 ships no `d3dcompiler_47.dll` (Windows has it) and no software OpenGL. ring compiles its ARM64 code with plain clang, not clang-cl, and plain clang reads cargo-xwin's `/imsvc <dir>` as a file: the ARM64 `env.sh` puts a `clang` first on PATH that passes `-isystem <dir>` instead (`cross-setup.sh`). It is a beta because no one has run it on an ARM device yet: every file is ARM64 and the package names `win-arm64` (checked with `llvm-readobj`), but there is no ARM Windows machine or VM to start it on.

**Usage data from test runs**: a build with a pre-release version (`0.0.1-dev`, `0.0.4-windows.1`) marks its events `internal` by itself (docs/adr/0026). The test PC or VM also sets `setx HYPERBOX_ANALYTICS_INTERNAL 1` once (it applies to programs started after it), so a test of a real release Setup.exe there is internal too.

**Signing**: the `release` environment holds the certificate as `WINDOWS_CERTIFICATE_PFX` (a base64 PKCS #12) and `WINDOWS_CERTIFICATE_PASSWORD`; vpk signs every file and `Setup.exe` with it (`packaging/windows/sign.sh`, osslsigncode, with a timestamp). Without them the release is unsigned and the job warns. Now it is Hyperbox's self-signed certificate (2026-12-16; the key is also on agent-env in `/root/.config/hyperbox-signing`): every file carries a signature, but no PC trusts its root, so SmartScreen still warns before the first start ("Windows protected your PC", More info, Run anyway). A trusted certificate (SignPath Foundation, or Certum's open-source certificate) replaces the two secrets.

**The oldest Windows**: Windows 10 1903 (64-bit), for the system's ICU; ARM64: Windows 11.

## Not in this release

- A screen for updates (Settings › About, "Restart to update"): no artboard yet. The AppImage updates without asking.
- A trusted Windows signing certificate.
- A run test of the Windows ARM64 build on an ARM device (it ships as a beta).
