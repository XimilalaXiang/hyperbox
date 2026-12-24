# 0019: The theme engine: desktop themes and custom themes

Date: 2026-12-01. Status: accepted (the owner approved the renders and the build, 2026-12-01). Extends docs/adr/0005: its palette rules and audit stay.

## Context
ADR 0005 makes the System theme from the desktop's accent and neutral colors. It reads three sources (a Material file, the XDG portal, KDE `kdeglobals`), and only the portal updates the app live. People also want a theme of their own, and want to share it, as in Telegram and T3 Code:
- Telegram Desktop: a theme is a list of about 300 named colors (`name: #rrggbbaa;`, a value can name another key). The in-app editor changes one key at a time. A theme can have colors that are not readable.
- T3 Code: a theme is about 57 color roles, with a dark and a light version. The guided editor makes the whole palette from two seed colors with an OKLCH generator; an advanced panel edits single roles and applies the draft to the running app. Themes are JSON files (import a file, or paste the text), and VS Code themes import onto a contrast-solved palette.

Hyperbox has 107 color tokens with designed lightness steps, and an audit that every theme must pass (AAA text, 3:1 controls, state steps, dot separation). A list of 107 free colors (the Telegram model) cannot keep those rules. The T3 Code model (seeds, then a generated palette) matches the engine that ADR 0005 already has.

## Decision

### The theme model
- A **theme** has a name and, for each scheme (dark and light), a **seed**:
  - `accent`: one OKLCH color. Accent tokens take its hue and scale their chroma by its chroma (ADR 0005).
  - `neutral`: one OKLCH color. Grounds, lines and text take its hue and chroma; its lightness is the ground to keep (below). Without it, the neutrals are Hyperbox's own.
  - `code`: optional syntax colors, `name`, `attr`, `value` and `mark`.
  - `tokens`: optional overrides, token name to OKLCH color, for single colors that the person sets in the advanced editor.
- **One engine** makes every palette: `hyperbox_tokens::theme::derive(tokens, scheme, seed)`, then `make` puts the seed's single colors on top. It is the ADR 0005 engine (`system::build`) with the seed as its input: start from the System sample palette, move hue and chroma, keep lightness steps, keep dots and status colors apart, repair contrast. Overrides apply last and are not repaired (see AAA below).
- **The send colors are copies** (`send-edge-*`, `send-seal`, `send-halo`, `send-failed-tint`): `accent-solid` or `danger` at an alpha of their own, so they follow the palette's accent and danger, also when the person overrides those. The engine moves a copy's alpha the least that meets its rule on every ground that shows the copy. A send edge shows on every card (`surface-card`, `island-card`, `inverted-island-card`) and on the pill (`surface-raised`): it gets less translucent where a weak accent or an edited ground would show it below 3:1. The failed banner's tint shows only on the cards: it gets more translucent where an edited text or card would take its text below AAA. So a copy never fails the audit, and a theme that sets no send color passes or fails as it did before the send colors. A copy the person sets is an override like any other.
- **The code colors** (`code-name`, `code-attr`, `code-value`, `code-mark`) color a message's source (View original): a header's name or a tag, a parameter, a value, a boundary. A theme can name them in `code` (below): the stock themes name the ones that their scheme publishes for syntax. In a theme without `code` (custom, imported, Desktop), the engine derives them as it does the other colors. Both are AAA on the grounds that show code: the engine moves the lightness of a color that is not.
- **Account dots and status colors keep the ADR 0005 rules**: a dot or a status color that comes too close to the accent moves the least that the audit's dot separation (10 ΔE in normal, protan and deutan vision against `accent-solid`) and contrast rules allow. The engine guarantees the audit for every seed, so the editor needs no warning about dots, and the quick hues have no warning marks. (The design phase tried fixed dot hues with a "near" note; the audit rule cannot hold with fixed hues, so the build keeps ADR 0005.)
- A theme with only one scheme gets the other scheme from the same seed: the engine has the lightness steps of both.
- **Themes in the app:**
  - **Hyperbox**: the designed Dark and Light themes (no seed). Built in.
  - **Desktop**: the seed comes from the desktop (sources below). It follows the desktop live. With no desktop colors, it is exactly Hyperbox, and its card says "No desktop colors".
  - **Stock themes**: ten popular color schemes, each with its dark and light flavor: Catppuccin (Mocha, Latte), Nord (Polar Night, Snow Storm), Gruvbox, Dracula (Dracula, Alucard), Solarized, Tokyo Night (Night, Day), Rosé Pine (Main, Dawn), One (One Dark, One Light), Everforest and Kanagawa (Wave, Lotus). They are `.hyperbox-theme` files in `crates/tokens/data/themes/` (the scheme's signature accent and ground as seeds), built into the binary (`hyperbox_tokens::stock`); a test checks that each passes the audit. They cannot be edited or deleted; "Duplicate and edit" makes an own copy.
  - **Custom themes**: made in the editor or imported. Files in `themes/` in the profile's home folder (`hyperbox_core::profile`).
- **Mode is separate from the theme.** Settings keep `appearance/mode` (`system`, `dark`, `light`), `appearance/theme` (`hyperbox`, `desktop`, `stock:<id>` or `custom:<id>`) and `appearance/themeLight` (empty: the same theme; else another theme for the light version, as GitHub and T3 Code allow). Mode System follows the desktop's light or dark setting. Migration of the old `appearance/theme`: `system` becomes mode System with theme Desktop; `dark` and `light` become that mode with theme Hyperbox. Nothing changes on screen for an existing person.

### Sources of the Desktop theme
Each value comes from the first source that has it. All parsers take untrusted text and never panic.

| Source | Where | Gives | Live |
| --- | --- | --- | --- |
| Material palette (matugen) | `$HYPERBOX_MATERIAL_PALETTE`, else `material.json` in the profile home (ADR 0005) | accent (`primary`), neutral (`surface`), scheme | file poll |
| qt6ct, qt5ct, hyprqt6engine | the color scheme that `qt6ct.conf` (`[Appearance] custom_palette=true`, `color_scheme_path`) or `hyprqt6engine.conf` names. Used only when `QT_QPA_PLATFORMTHEME` names that tool. | `[ColorScheme] active_colors`: `Highlight` (index 12), `Accent` (index 21, when there are 22 values), `Window` (index 10) | file poll on the conf and the scheme |
| XDG desktop portal | `org.freedesktop.appearance` | scheme (`color-scheme`), accent (`accent-color`), reduced motion | `SettingChanged` |
| KDE color scheme | `kdeglobals`: `[General] AccentColor`, `[Colors:Selection] BackgroundNormal`, `[Colors:Window] BackgroundNormal` | accent, neutral, scheme, motion | file poll |
| GTK 4 and libadwaita | `$XDG_CONFIG_HOME/gtk-4.0/gtk.css`: `@define-color accent_bg_color`, `window_bg_color` (written by matugen templates, Gradience and similar tools) | accent, neutral | file poll |

macOS and Windows (Qt's platform palette) are not part of this version.

- Order on Linux: accent from Material, qt6ct, portal, KDE, GTK. Neutral from Material, qt6ct, KDE, GTK. Scheme from the portal, then the lightness of the neutral source. The explicit Material file wins because the person made it for Hyperbox; qt6ct comes before the portal because it is what other Qt apps on that desktop show.
- The Desktop theme card names the source it used ("From KDE: Breeze", "From matugen", "From qt6ct: …", "From GTK 4", "From the desktop accent"), so a person can see why the colors are what they are.
- **Live updates.** A thread of `DesktopTheme` reads the modification times of the files the sources use (`hyperbox_desktop::watched_files`) every 2 s: a few `stat` calls, and no new dependency (an inotify crate was the other choice). After a change it waits 200 ms (tools write files in several steps), reads again and the app cross-fades (`ThemeStage`). The portal still updates at once through `SettingChanged`. A file that does not parse gives no colors from that source; the next source takes over.

### The theme file
- One JSON file, extension `.hyperbox-theme`, UTF-8, at most 64 KiB. The same text is what "Copy as text" puts on the clipboard, so a theme can be shared in a chat.

```json
{
  "format": "hyperbox-theme",
  "version": 1,
  "name": "Moss",
  "author": "Lina Haddad",
  "dark": {
    "accent": "oklch(0.78 0.13 152)",
    "neutral": "oklch(0.25 0.014 152)"
  },
  "light": {
    "accent": "oklch(0.52 0.12 152)",
    "neutral": "oklch(0.97 0.012 152)",
    "tokens": { "highlight": "oklch(0.60 0.12 152 / 0.30)" }
  }
}
```

- Rules: `format` and `version` are required; at least one of `dark` and `light`; `accent` is required in a scheme, `neutral` and `tokens` are optional. Colors are `oklch(L C H)` or `oklch(L C H / A)`; on import, `#rrggbb` is also read and written back as OKLCH. Every number must be finite. `A` is clamped to 0–1, as in CSS, and `C` to 0–0.5, more than any sRGB color has, so that no file can stop "Fix colors" from ending. A token name that Hyperbox does not know is ignored, and the import says how many. `name` is at most 60 characters. A newer `version` imports what it can and says so.
- **Import formats** (each becomes a seed; the engine makes the rest, so imported colors keep Hyperbox's lightness steps):
  - Hyperbox theme (above), with its overrides.
  - KDE color scheme (`.colors`, same keys as `kdeglobals`).
  - qt6ct and qt5ct color scheme (`.conf`, `[ColorScheme]`).
  - base16 and base24 schemes (YAML, tinted-theming): `base0D` is the accent; the neutral takes the hue of the mean of `base00`, `base01` and `base05` (backgrounds and text) and the chroma of the backgrounds, at least 0.012, so a warm scheme stays warm; the scheme is dark when `base00` is dark. The import dialog shows the 16 colors of the file.
  - pywal (`colors.json`): the neutral from `special.background` and `special.foreground` as above, `colors.color4` the accent.
  - matugen JSON (`matugen … --json hex`): `colors.dark` and `colors.light`, `primary` and `surface`.
  - GTK 4 CSS (`@define-color accent_bg_color`, `window_bg_color`).
  - Every imported or desktop accent gets a chroma floor of 0.09, so it stays apart from the text color, and every imported neutral a floor of 0.012. The editor has no floor: a person may choose a gray accent.
- **A ground keeps its lightness** as far as the audit allows: the seed's neutral lightness (dark 0.14 to 0.40, light 0.90 to 1.0) moves every ground and line (`system::is_ground`) by the same step, so the Hyperbox steps between them stay; text then moves to meet its rules, never the ground. `derive` tries the whole step first and, when the audit fails, the largest part of it that passes (a binary search in steps of 0.005; step 0 is Hyperbox's own ground, which always passes). Disabled text keeps 4.5:1 on the surfaces after the move.
- **The text order holds in every palette**: `fg` is at least as far from the ground as `fg-muted`, and `fg-muted` as `fg-subtle`. The audit has this rule.
- **Export**: "Export to file" writes the `.hyperbox-theme` file through the system file dialog; "Copy as text" copies the same JSON.

### How AAA stays true
- **Every palette the engine makes passes the audit.** `derive` ends with the contrast repair of ADR 0005, then the full `audit`. The ADR 0005 sweep extends to seeds: a test runs accent hues around the circle with neutral tints and kept grounds in both schemes through `derive` and `audit` (0 failures), and the stock themes and every import format have their own tests.
- **The editor limits seeds to what the engine can repair**: accent chroma up to the sRGB gamut edge at the accent's lightness steps, neutral chroma 0 to 0.04.
- **Overrides are the person's choice, and Hyperbox does not change them silently.** The audit runs after each edit, on a worker. When a rule fails, the editor footer says "Below AAA in Dark" (or Light, or both) with "Fix colors", and Single colors lists the failing tokens first with their contrast. "Fix colors" (`theme::fix`) moves only the failing overrides, by the same lightness repair, the least that passes. A send edge or the failed banner's tint moves its alpha instead: an edge gets less translucent (as the engine does for the edges it copies), the tint more; an edge that does not show even when opaque is dropped and shows its source again. Fix does not move a card. The send rules are the only rules that read the island cards, and a theme file can set those cards: on such a card the send rules ask only what the card allows (an edge must show as much as its opaque source, and the tint must not lower its text). A send color fails there only when it shows less than the card allows, never because of the card. A saved theme that fails shows "Below AAA" on its card, with "Fix colors" in its menu. The app still uses it, because it is the person's own theme.
- **Imports**: seeds pass through `derive`, so they pass. A Hyperbox file with overrides that fail says so in the import dialog, with "Import and edit" (opens the editor on it) and "Only import" (adds the theme without putting it in use).
- **The readout names real grounds**: each text token is measured against the grounds text is drawn on (the audit's grounds, named in words, for example "selected segment" for `control-thumb`); fills against the canvas at 3:1.

### The app
- `Themes` (QML singleton, `crates/app/src/themes.rs`): the stock and custom themes with both palettes made (`listJson`), and the ops `draft`, `fix`, `save`, `remove`, `import`, `export`; each runs on a worker thread and answers with a signal (ADR 0008). The stock palettes are made once per run.
- `DesktopTheme` stays for the desktop: it gives the Desktop theme's palettes, its `origin` label and its theme text (for "Duplicate and edit").
- `ThemeState` (QML, in Main) joins the settings, the list and the editor's draft: every theme other than Hyperbox puts its two palettes in `Theme.systemPalettes`, so the `system-dark` and `system-light` ids serve every engine theme; Hyperbox is `Theme.qml`'s own Dark and Light. Old settings migrate at start.
- **The first frame has the theme in use.** The engine needs about 0.5 s for a theme and some seconds for all of them, and the desktop's answer takes a moment. So `ThemeState` keeps the palettes of the last theme on show in the settings file (`lastShownTheme`), with the version (dark or light), and Main applies them before the window shows. The engine's and the desktop's own answers replace them when they come, with a fade only when a color changed.
- **The editor** is a panel docked at the right edge of the running window: the mail or the calendar gets narrower beside it, and the draft applies to the whole window (as T3 Code does), so the person judges it on real mail. Edit, Duplicate or New theme in Settings closes Settings onto the window; Save goes back to Settings › Appearance with "Saved" on the card. Save is "Save and use" when the theme is not in use; Cancel and Close keep the theme that was in use, and ask first when there are unsaved changes. An Accent color field takes hex or `oklch()`.
- **Motion.** Choosing a theme cross-fades the colors (`ThemeStage`). Each edit in the editor applies when the engine answers, without a fade.
- **Controls**: quick hues, Hue (degrees), Strength (percent of chroma 0.20), Tint (percent of chroma 0.04) and Tint hue (when Same hue is off). Single colors lists each token by a plain name and its token name, with the changed mark, Reset, its lowest contrast against the grounds it is used on, and its target (7:1 text, 8.5:1 secondary text, 3:1 fills); tokens below AAA come first.

## Why
- One engine for the desktop, the editor and imports keeps one set of rules. A theme can never get a state step or a dot separation that the audit did not check.
- Seeds are small: a theme is about 300 bytes, easy to paste, and a future token added to `tokens.json` gets a value in every old theme.
- Separate mode and theme: a person can keep their own theme and still follow the desktop's light or dark switch (T3 Code does the same).
- qt6ct, KDE and GTK files are what desktop theme tools (matugen, pywal templates, Gradience, Omarchy-style setups) write, so Hyperbox follows those desktops without one plugin per tool.

## Limits
- Only hue and chroma come from a desktop or an imported scheme. Hyperbox's lightness steps stay, so an imported theme looks like Hyperbox in that theme's colors, not a copy of the other app.
- Telegram and VS Code themes do not import in this version: their palettes have hundreds of keys with no seed.
- A theme has no images, fonts or radii; only colors.
- High contrast (`org.freedesktop.appearance contrast`) is not part of this decision.
