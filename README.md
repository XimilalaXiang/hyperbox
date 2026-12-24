<p align="center">
  <img src="docs/images/banner-dark.png#gh-dark-mode-only" alt="hyperbox. Hyper fast email client for the modern human, written in Rust. Free and open source. For Linux, macOS and Windows. Under it, the Hyperbox window: the sidebar with three accounts, the Unified Inbox and an open thread." width="880">
<img src="docs/images/banner-light.png#gh-light-mode-only" alt="hyperbox. Hyper fast email client for the modern human, written in Rust. Free and open source. For Linux, macOS and Windows. Under it, the Hyperbox window: the sidebar with three accounts, the Unified Inbox and an open thread." width="880">
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-5a49f0?style=flat-square" alt="License: GPL-3.0-or-later"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-5a49f0?style=flat-square" alt="Platform: Linux, macOS and Windows">
  <img src="https://img.shields.io/badge/Rust-2024-5a49f0?style=flat-square&logo=rust&logoColor=white" alt="Rust 2024 edition">
  <img src="https://img.shields.io/badge/Qt-6%20%C2%B7%20QML-5a49f0?style=flat-square&logo=qt&logoColor=white" alt="Qt 6 and QML">
  <a href="https://discord.gg/SWndJDP7tn"><img src="https://img.shields.io/badge/Discord-community-5a49f0?style=flat-square&logo=discord&logoColor=white" alt="Discord: the Hyperbox community"></a>
  <a href="https://paypal.me/hossamsaraya"><img src="https://img.shields.io/badge/Donate-PayPal-5a49f0?style=flat-square&logo=paypal&logoColor=white" alt="Donate to Hyperbox with PayPal"></a>
</p>

<p align="center">
  <a href="https://hyperbox.email/">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#how-hyperbox-compares">Compare</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="#support-hyperbox">Donate</a> ·
  <a href="https://discord.gg/SWndJDP7tn">Discord</a>
</p>

<br>

<img src="docs/images/dark-film.webp#gh-dark-mode-only" alt="The first start of Hyperbox: Add your first account, the address, the provider found, the app password, the checks, Getting your mail, and the Unified Inbox with three accounts.">
<img src="docs/images/light-film.webp#gh-light-mode-only" alt="The first start of Hyperbox: Add your first account, the address, the provider found, the app password, the checks, Getting your mail, and the Unified Inbox with three accounts.">

<p align="center"><a href="https://hyperbox.email/">Hyperbox</a> is an email client for <a href="https://hyperbox.email/email-client-for-linux">Linux</a>, <a href="https://hyperbox.email/email-client-for-mac">macOS</a> and <a href="https://hyperbox.email/email-client-for-windows">Windows</a>.<br>Every account in one calm window. A calendar and booking links beside your mail.<br>Your mail stays on your computer.</p>

<table align="center">
  <tr>
    <td align="center" width="240"><a href="docs/bench/README.md"><b>17 ms</b></a><br><sub>from a click to an open mail</sub></td>
    <td align="center" width="240"><a href="docs/adr/0022-mail-pages-drawn-by-the-app.md"><b>No browser inside</b></a><br><sub>HTML mail drawn on the GPU</sub></td>
    <td align="center" width="240"><b>Offline</b><br><sub>read, write and search on a train</sub></td>
  </tr>
</table>

## Install

```sh
curl -fsSL https://hyperbox.email/install.sh | sh
```

<sub>Linux x86_64 and aarch64 (beta) · macOS on Apple silicon and Intel · the app updates itself · `sh -s -- --uninstall` removes it · Windows: below</sub>

<details>
<summary><b>Arch Linux</b></summary>
<br>

```sh
yay -S hyperbox-bin
```

pacman updates it.

</details>

<details>
<summary><b>Nix</b> · NixOS and Nix on Linux</summary>
<br>

```sh
nix profile install github:daedlock/hyperbox
```

The flake builds Hyperbox from source with the Qt of nixpkgs. `nix profile upgrade hyperbox` updates it. In a NixOS configuration, add the flake as an input and `inputs.hyperbox.packages.${pkgs.system}.default` to `environment.systemPackages`.

</details>

<details>
<summary><b>AppImage</b> · Ubuntu, Debian, Fedora and others</summary>
<br>

1. Download the AppImage from the [releases page](https://github.com/daedlock/hyperbox/releases) (`linux-aarch64` on an ARM machine: beta, Ubuntu 24.04 or later).
2. Make it executable and start it once:

   ```sh
   mkdir -p ~/Applications && mv ~/Downloads/Hyperbox-*-linux-x86_64.AppImage ~/Applications/Hyperbox.AppImage
   chmod +x ~/Applications/Hyperbox.AppImage && ~/Applications/Hyperbox.AppImage
   ```

3. Hyperbox is now in your launcher.

No start? Install `fuse3`. On a tiling window manager, start a [keyring](docs/install.md#keyring-linux) first.

</details>

<details>
<summary><b>macOS</b> · Homebrew or DMG</summary>
<br>

With [Homebrew](https://brew.sh):

```sh
brew install --cask daedlock/tap/hyperbox
```

Or by hand:

1. Download the DMG for your Mac from the [releases page](https://github.com/daedlock/hyperbox/releases): `macos-arm64` for Apple silicon (M1 and later), `macos-x86_64` for an Intel Mac.
2. Drag Hyperbox to Applications.
3. At the first open, macOS cannot verify Hyperbox (it is signed, not notarized). Click **Done**, then **System Settings › Privacy & Security › Open Anyway**. This happens once.

</details>

<details>
<summary><b>Windows</b> · installer or Scoop</summary>
<br>

In PowerShell:

```powershell
irm https://hyperbox.email/install.ps1 | iex
```

It takes the installer for your PC (x64, or ARM64: beta), checks it against `SHA256SUMS` and installs Hyperbox for your user. With [Scoop](https://scoop.sh):

```powershell
scoop bucket add hyperbox https://github.com/daedlock/scoop-bucket
scoop install hyperbox/hyperbox
```

Or by hand:

1. Download `Hyperbox-<version>-windows-x86_64-Setup.exe` from the [releases page](https://github.com/daedlock/hyperbox/releases) (`windows-arm64` for an ARM PC, such as a Snapdragon laptop: beta, not yet tested on an ARM device).
2. Open it. It installs Hyperbox for your user only (no administrator) and adds it to the Start menu and the desktop.
3. Windows can say "Windows protected your PC": Hyperbox does not have a code signing certificate from a known publisher yet. Click **More info**, then **Run anyway**. This happens once.

No install: download `Hyperbox-<version>-windows-x86_64-Portable.zip` (or `windows-arm64`), unzip it and start `Hyperbox.exe`.

Windows 10 (version 1903) or later, x64; Windows 11 on ARM64 (beta).

</details>

<details>
<summary><b>Build from source</b></summary>
<br>

Rust 1.89 or later, Qt 6 (Quick, Multimedia), clang and [sccache](https://github.com/mozilla/sccache). On Arch Linux:

```sh
sudo pacman -S --needed base-devel git clang rustup sqlite \
    qt6-base qt6-declarative qt6-shadertools qt6-svg qt6-multimedia
rustup default stable && cargo install sccache --locked
git clone https://github.com/daedlock/hyperbox.git && cd hyperbox
cargo run --release -- --demo     # demo accounts first
```

More: [launcher install](docs/install.md#install-a-source-build-for-your-user) · [dev setup](CONTRIBUTING.md)

</details>

<sub>Every step and every system: [install guide](docs/install.md).</sub>

## Features

<table>
  <tr>
    <td width="50%" valign="top"><b>One inbox for every account</b><br>Gmail, Outlook, Fastmail, iCloud, Proton and any IMAP or JMAP server, each with its own color.</td>
    <td width="50%" valign="top"><b>Local-first</b><br>Every action changes your computer first and the server after. Press <kbd>Z</kbd> to undo.</td>
  </tr>
  <tr>
    <td valign="top"><b>Search as you type</b><br>Full-text search over all your mail, on your computer, with each key.</td>
    <td valign="top"><b>Calendar and booking links</b><br>Google, Microsoft 365 and CalDAV calendars, and one link where people book your free time.</td>
  </tr>
  <tr>
    <td valign="top"><b>AI agents, on your terms</b><br>A built-in MCP server for Claude Code, Codex and Cursor, with access per account and Undo. <a href="docs/guide.md#ai-agents">Connect an agent</a></td>
    <td valign="top"><b>Private by design</b><br>No scripts in mail, remote images blocked until you allow them, tokens in the system keyring.</td>
  </tr>
  <tr>
    <td valign="top"><b>At home on your desktop</b><br>Your desktop's accent color, light and dark mode, 10 themes, native Wayland, a tray icon on Linux and Windows, a menu bar item on macOS.</td>
    <td valign="top"><b>Every action has a key</b><br><kbd>Ctrl</kbd>+<kbd>K</kbd> opens the command palette, and <kbd>?</kbd> shows every shortcut.</td>
  </tr>
</table>

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/dark-calendar.png#gh-dark-mode-only" alt="The calendar week view with events from three accounts.">
<img src="docs/images/light-calendar.png#gh-light-mode-only" alt="The calendar week view with events from three accounts.">
      <p align="center"><b>Calendar.</b> Every account's calendars in one week.</p>
    </td>
    <td width="50%">
      <img src="docs/images/dark-booking.png#gh-dark-mode-only" alt="Booking settings: the booking link, three event types and the hours.">
<img src="docs/images/light-booking.png#gh-light-mode-only" alt="Booking settings: the booking link, three event types and the hours.">
      <p align="center"><b>Booking.</b> Your link, your event types, your hours.</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/dark-palette.png#gh-dark-mode-only" alt="The command palette over an open thread, with Reply, Archive and Move to folder.">
<img src="docs/images/light-palette.png#gh-light-mode-only" alt="The command palette over an open thread, with Reply, Archive and Move to folder.">
      <p align="center"><b>Command palette.</b> Every action, one key away.</p>
    </td>
    <td width="50%">
      <img src="docs/images/dark-settings.png#gh-dark-mode-only" alt="Appearance settings: mode, layout, motion and the themes.">
<img src="docs/images/light-settings.png#gh-light-mode-only" alt="Appearance settings: mode, layout, motion and the themes.">
      <p align="center"><b>Appearance.</b> Your desktop's colors or one of 10 themes, in three layouts.</p>
    </td>
  </tr>
</table>

## How Hyperbox compares

Most others show mail in a browser engine. Hyperbox lays it out with [litehtml](https://github.com/litehtml/litehtml) and draws it on the GPU itself; Flectar Mail also skips the browser, with Blitz. The name of an app in the table opens a longer comparison; [all of them are here](https://hyperbox.email/alternatives).

| | No browser inside<br><sub>HTML mail without Chromium, WebKit or Gecko</sub> | Native app<br><sub>not Electron or a web page</sub> | Mail | Calendar | Booking links | Your mail stays on your computer<br><sub>works offline</sub> | Linux | macOS | Windows | Free and open source |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Hyperbox** | ✅ | ✅ Qt Quick | ✅ | ✅ | ✅ ¹ | ✅ | ✅ | ✅ | ✅ | ✅ GPL |
| [Thunderbird](https://hyperbox.email/thunderbird-alternative) | ❌ Gecko | ❌ | ✅ | ✅ | paid web service | ✅ | ✅ | ✅ | ✅ | ✅ |
| [Evolution](https://hyperbox.email/evolution-alternative) | ❌ WebKitGTK | ✅ GTK | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ |
| [KMail](https://hyperbox.email/kmail-alternative) | ❌ Qt WebEngine | ✅ Qt Widgets | ✅ | in Kontact | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ |
| [Geary](https://hyperbox.email/geary-alternative) | ❌ WebKitGTK | ✅ GTK | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ |
| [Mailspring](https://hyperbox.email/mailspring-alternative) | ❌ Chromium | ❌ Electron | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Godwit | ❌ system web view | ✅ ² | ✅ | ❌ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Nimbra | ❌ system web view | ✅ GPUI | ✅ | ❌ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Penguin Mail | ❌ WebKitGTK, WebView2 | ✅ GTK | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Flectar Mail | ✅ Blitz | ✅ Slint | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| [Superhuman](https://hyperbox.email/superhuman-alternative) | ❌ Chromium | ❌ Electron | ✅ | ✅ | paid | partly ³ | ❌ | ✅ | ✅ | ❌ |
| [Spark Desktop](https://hyperbox.email/spark-alternative) | ❌ Chromium | ❌ Electron | ✅ | ✅ | | ❌ ⁴ | ❌ | ✅ | ✅ | ❌ |
| Notion Calendar | | ❌ Electron | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ | ✅ | ❌ |
| Morgen | | ❌ Electron | ❌ | ✅ | paid | ❌ | ✅ | ✅ | ✅ | ❌ |

<sub>Checked on 2026-12-07 against each app's own site, docs or package; the Windows column and the Nimbra, Penguin Mail and Flectar Mail rows on 2026-12-17. ¹ The public booking page runs on a hosted service (book.hyperbox.email) that reads the calendars you connect; your mail never goes there. ² Godwit's main window is drawn by its own toolkit; its reader and compose window are web pages. ³ Superhuman keeps the inbox on your computer, but needs its paid account and keeps some data on its servers. ⁴ Spark keeps your sign-in on its servers. A cell is wrong? [Open an issue](https://github.com/daedlock/hyperbox/issues).</sub>

## More

<details>
<summary><b>Accounts and providers</b></summary>
<br>

| Provider | Sign-in | Mail | Calendar |
| --- | --- | --- | --- |
| Gmail and Google Workspace | Google sign-in or app password | IMAP, SMTP | Google Calendar |
| Outlook.com and Microsoft 365 | Microsoft sign-in | IMAP, SMTP or Microsoft Graph | Microsoft Graph |
| Fastmail | Fastmail sign-in or app password | IMAP, SMTP | CalDAV |
| iCloud | App password | IMAP, SMTP | CalDAV |
| Yahoo, AOL, Zoho, GMX, WEB.DE, Yandex | App password | IMAP, SMTP | CalDAV |
| Proton Mail | [Proton Mail Bridge](https://proton.me/mail/bridge) password | IMAP, SMTP through Bridge | — |
| A JMAP server, such as Stalwart | Password | JMAP, found from your address, with push | CalDAV, with push when it is on the same server |
| Any other server | Password | IMAP, SMTP, found from your address | CalDAV, when the server publishes it |

Type your address, and Hyperbox finds the servers. For a custom domain, it reads the domain's mail records. When a server offers JMAP (`/.well-known/jmap` or a `_jmap._tcp` record), Hyperbox uses it in place of IMAP and SMTP: one connection reads, sends and pushes new mail and calendar changes, so nothing polls.

</details>

<details>
<summary><b>Keyboard shortcuts</b></summary>
<br>

| Navigate | | Act | | Write | |
| --- | --- | --- | --- | --- | --- |
| Next / previous | <kbd>J</kbd> <kbd>K</kbd> | Archive | <kbd>E</kbd> | Compose | <kbd>C</kbd> |
| Open / back | <kbd>Enter</kbd> <kbd>Esc</kbd> | Move to folder | <kbd>V</kbd> | Reply | <kbd>R</kbd> |
| Search | <kbd>/</kbd> | Star | <kbd>S</kbd> | Reply all | <kbd>Shift</kbd> <kbd>R</kbd> |
| Command palette | <kbd>Ctrl</kbd> <kbd>K</kbd> | Read or unread | <kbd>U</kbd> | Forward | <kbd>F</kbd> |
| Go to account 1–9 | <kbd>G</kbd> <kbd>1</kbd>–<kbd>9</kbd> | Delete | <kbd>#</kbd> | Send | <kbd>Ctrl</kbd> <kbd>Enter</kbd> |
| Mail / calendar | <kbd>G</kbd> <kbd>M</kbd> · <kbd>G</kbd> <kbd>C</kbd> | Undo | <kbd>Z</kbd> | Settings | <kbd>Ctrl</kbd> <kbd>,</kbd> |

Press <kbd>?</kbd> in the app to see every shortcut. Settings › Keyboard changes them: choose the Superhuman, the Gmail or the Thunderbird preset, or add keys of your own.

</details>

<a name="usage-data"></a>
<details>
<summary><b>Usage data: what Hyperbox sends</b></summary>
<br>

Anonymous usage data shows which features people use and what breaks. Never your mail.

**Turn it off:** Settings › General › Send anonymous usage data. With `DO_NOT_TRACK=1` or `HYPERBOX_NO_ANALYTICS=1`, Hyperbox sends nothing at all. Debug builds and `--demo` send nothing.

**It sends:**
- the app version, the system (OS, version, architecture, desktop, screen scale, GPU maker);
- a random install ID, linked to no account;
- your country (the server drops your IP address);
- the type of each account (Gmail, Microsoft, IMAP), never its address;
- feature use, as counts per day;
- memory use (one rounded number a day);
- which AI agent tools are called and whether Hyperbox allowed them, never what they read or wrote;
- start and sync times, crashes, hangs and error types, with code addresses, never memory contents or error text.

**It never sends:** addresses, names, subjects, mail text, search words, folder names, events, file names or URLs.

Every event is a typed value in the code, and the server drops any field it does not know. The full list: [ADR 0026](docs/adr/0026-usage-analytics.md).

</details>

## Documentation

| Document | Content |
| --- | --- |
| [Questions and answers](https://hyperbox.email/faq) | Providers, privacy, platforms and price. |
| [User guide](docs/guide.md) | Google Calendar, AI agents (MCP), sender photos, notifications, the system theme. |
| [Install](docs/install.md) | The installer, the AUR package, the AppImage, the macOS and Windows apps, the keyring, and a source install. |
| [Release](docs/release.md) | How a release (Linux, macOS and Windows) is built and published: the secrets, the tag, the AUR. |
| [Report a bug](docs/bug-report.md) | What to put in a bug report, where the log and crash files are, and what to remove first. |
| [Security](SECURITY.md) | How to report a vulnerability in private, and what is in scope. |
| [Contributing](CONTRIBUTING.md) | The crates, the dev tools, and the rules for a good change. |
| [Decisions](docs/adr/) | Architecture decision records. |
| [Glossary](CONTEXT.md) | The words Hyperbox uses in code and UI. |
| [Agent rules](CLAUDE.md) | The rules for Claude Code agents, and [lessons by area](docs/agents/). |

## Google security audit (CASA)

To let you sign in to Gmail with Google, an app that reads your mail must pass Google's verification, and that includes an independent security audit: [CASA](https://appdefensealliance.dev/casa) (Cloud Application Security Assessment). Until it passes, Google limits the app to 100 people.

I paid for the audit with my own money. An authorized lab tests Hyperbox's source code against the CASA requirements, and Google then reviews its report. The audit is in progress now. Until then, new Gmail and Google Workspace accounts connect with an [app password](https://myaccount.google.com/apppasswords); after it passes, Google sign-in comes back for everyone.

## Support Hyperbox

Hyperbox is free and open source, and it always will be. I build it alone, with no investors and no ads. If Hyperbox makes your mail a little better, a donation gives me more time to work on it: new features, faster fixes, and the costs of keeping it running. Every donation helps, big or small. Thank you!

<a href="https://paypal.me/hossamsaraya"><img src="https://img.shields.io/badge/Donate%20with%20PayPal-5a49f0?style=for-the-badge&logo=paypal&logoColor=white" alt="Donate with PayPal" height="40"></a>

## Community and support

- **Talk:** [Discord](https://discord.gg/SWndJDP7tn) · [Discussions](https://github.com/daedlock/hyperbox/discussions) (questions and ideas)
- **Report a bug:** [what to send](docs/bug-report.md)
- **Contribute:** [CONTRIBUTING.md](CONTRIBUTING.md)
- **How it is made:** by one developer with Claude Code agents, from written rules ([CLAUDE.md](CLAUDE.md)) and [decision records](docs/adr/)

## License

Hyperbox is free software under the [GNU General Public License v3.0 or later](LICENSE).

The interface uses [Geist and Geist Mono](https://github.com/vercel/geist-font), and the logo uses [Space Grotesk](https://github.com/floriankarsten/space-grotesk), all under the SIL Open Font License 1.1. Company logos are [provided by Logo.dev](https://www.logo.dev).

<br>

<p align="center">
  <img src="crates/desktop/data/icons/hicolor/64x64/apps/email.hyperbox.Hyperbox.png" width="32" height="32" alt="">
</p>
