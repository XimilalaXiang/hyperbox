//! Imports: other tools' color files become a [`Theme`] seed (docs/adr/0019). The engine makes the
//! rest, so an imported theme keeps Hyperbox's lightness steps and passes the audit. Every parser
//! takes untrusted text: a size limit, no panics, and an error that says what the file is not.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::Error;
use crate::color::{Oklch, parse_hex};
use crate::theme::{self, MAX_FILE_BYTES, ReadNotes, Seed, Theme, clean_name};

/// The kind of file an import read, for the import dialog ("A base16 scheme").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hyperbox,
    Kde,
    Qt6ct,
    Base16,
    Base24,
    Pywal,
    Matugen,
    Gtk,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Hyperbox => "A Hyperbox theme",
            Kind::Kde => "A KDE color scheme",
            Kind::Qt6ct => "A qt6ct color scheme",
            Kind::Base16 => "A base16 scheme",
            Kind::Base24 => "A base24 scheme",
            Kind::Pywal => "pywal colors",
            Kind::Matugen => "matugen colors",
            Kind::Gtk => "GTK 4 colors",
        }
    }
}

/// An import: the theme, the kind of file, what was ignored, and the file's own colors to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub theme: Theme,
    pub kind: Kind,
    pub notes: ReadNotes,
    /// The colors the file lists, in its order (base16's 16, pywal's 16, …), as `#rrggbb`.
    pub source_colors: Vec<String>,
}

/// An imported accent keeps at least this chroma, so it stays apart from the text color.
const ACCENT_CHROMA_FLOOR: f64 = 0.09;
/// An imported neutral tints the grounds with at least this chroma when its scheme has a tint.
const NEUTRAL_CHROMA_FLOOR: f64 = 0.012;

/// Reads any supported file. `fallback_name` names a theme whose file has no name (the file name).
pub fn import(text: &str, fallback_name: &str, known: &[&str]) -> Result<Imported, Error> {
    if text.len() > MAX_FILE_BYTES {
        return Err(Error::new("The file is larger than 64 KB."));
    }
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with('{') {
        let json: Value =
            serde_json::from_str(trimmed).map_err(|_| Error::new("It is not a theme."))?;
        if json.get("format").and_then(Value::as_str) == Some("hyperbox-theme") {
            let (theme, notes) = theme::read(trimmed, known)?;
            return Ok(Imported {
                theme,
                kind: Kind::Hyperbox,
                notes,
                source_colors: Vec::new(),
            });
        }
        if json.get("special").is_some() && json.get("colors").is_some() {
            return pywal(&json, fallback_name);
        }
        if json.get("colors").is_some() {
            return matugen(&json, fallback_name);
        }
        return Err(Error::new("It is not a theme."));
    }
    if trimmed.contains("@define-color") {
        return gtk(trimmed, fallback_name);
    }
    let ini = Ini::parse(trimmed);
    if ini.get("ColorScheme", "active_colors").is_some() {
        return qt6ct(&ini, fallback_name);
    }
    if ini.get("Colors:Window", "BackgroundNormal").is_some() {
        return kde(&ini, fallback_name);
    }
    let yaml = flat_yaml(trimmed);
    if yaml.contains_key("base00") && yaml.contains_key("base0D") {
        return base16(&yaml, fallback_name);
    }
    Err(Error::new("It is not a theme."))
}

/// A theme with one version, made from the scheme's ground (`bg`), its text (`fg`) and its accent.
fn one_version(name: String, bg: [f64; 3], fg: Option<[f64; 3]>, accent: [f64; 3]) -> Theme {
    let ground = Oklch::from_srgb(bg);
    let mut a = Oklch::from_srgb(accent);
    a.c = a.c.max(ACCENT_CHROMA_FLOOR);
    let a = a.into_gamut();
    // The tint's hue comes from the ground and the text together, so a warm scheme stays warm.
    let tint = match fg.map(Oklch::from_srgb) {
        Some(t) => mean_hue(&[ground, t]).unwrap_or(ground.h),
        None => ground.h,
    };
    let c = if ground.c < 0.004 {
        ground.c
    } else {
        ground.c.max(NEUTRAL_CHROMA_FLOOR)
    };
    let neutral = Oklch {
        l: ground.l,
        c,
        h: tint,
        alpha: 1.0,
    };
    let seed = Seed {
        accent: Some(a),
        neutral: Some(neutral),
        code: None,
        tokens: BTreeMap::new(),
    };
    let dark = ground.l < 0.5;
    Theme {
        name,
        author: None,
        dark: dark.then(|| seed.clone()),
        light: (!dark).then_some(seed),
    }
}

/// The mean hue of colors that have a hue, weighted by chroma.
fn mean_hue(colors: &[Oklch]) -> Option<f64> {
    let (mut x, mut y) = (0.0, 0.0);
    for c in colors {
        x += c.c * c.h.to_radians().cos();
        y += c.c * c.h.to_radians().sin();
    }
    (x.hypot(y) > 1e-4).then(|| y.atan2(x).to_degrees().rem_euclid(360.0))
}

fn hex(rgb: [f64; 3]) -> String {
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn need<T>(v: Option<T>, what: &str) -> Result<T, Error> {
    v.ok_or_else(|| Error::new(format!("The file has no {what}.")))
}

/// tinted-theming base16 and base24 (YAML): `base0D` is the accent, `base00` the ground, `base05` the text.
fn base16(yaml: &BTreeMap<String, String>, fallback: &str) -> Result<Imported, Error> {
    let color = |k: &str| {
        yaml.get(k)
            .and_then(|v| parse_hex(&format!("#{}", v.trim_start_matches('#'))))
    };
    let bg = need(color("base00"), "base00 color")?;
    let accent = need(color("base0D"), "base0D color")?;
    let name = yaml
        .get("name")
        .or_else(|| yaml.get("scheme"))
        .map(|n| clean_name(n))
        .unwrap_or_else(|| clean_name(fallback));
    let base24 = yaml.contains_key("base10");
    let keys: Vec<String> = (0..if base24 { 24 } else { 16 })
        .map(|i| format!("base{i:02X}"))
        .collect();
    Ok(Imported {
        theme: one_version(name, bg, color("base05"), accent),
        kind: if base24 { Kind::Base24 } else { Kind::Base16 },
        notes: ReadNotes::default(),
        source_colors: keys.iter().filter_map(|k| color(k)).map(hex).collect(),
    })
}

/// pywal's `colors.json`: `special.background` and `special.foreground`, `colors.color4` the accent.
fn pywal(json: &Value, fallback: &str) -> Result<Imported, Error> {
    let get = |a: &str, b: &str| json.get(a)?.get(b)?.as_str().and_then(parse_hex);
    let bg = need(get("special", "background"), "background color")?;
    let accent = need(get("colors", "color4"), "color4")?;
    Ok(Imported {
        theme: one_version(
            clean_name(fallback),
            bg,
            get("special", "foreground"),
            accent,
        ),
        kind: Kind::Pywal,
        notes: ReadNotes::default(),
        source_colors: (0..16)
            .filter_map(|i| get("colors", &format!("color{i}")))
            .map(hex)
            .collect(),
    })
}

/// matugen's JSON: `colors.dark.primary` and `colors.dark.surface` (and light), or the per-role
/// shape `colors.primary.dark`.
fn matugen(json: &Value, fallback: &str) -> Result<Imported, Error> {
    let colors = &json["colors"];
    let get = |scheme: &str, role: &str| {
        colors
            .get(scheme)
            .and_then(|s| s.get(role))
            .or_else(|| colors.get(role).and_then(|r| r.get(scheme)))
            .and_then(Value::as_str)
            .and_then(parse_hex)
    };
    let seed = |scheme: &str| -> Option<Seed> {
        let t = one_version(
            String::new(),
            get(scheme, "surface")?,
            get(scheme, "on_surface"),
            get(scheme, "primary")?,
        );
        t.dark.or(t.light)
    };
    let (dark, light) = (seed("dark"), seed("light"));
    if dark.is_none() && light.is_none() {
        return Err(Error::new("It is not a theme."));
    }
    let source_colors = ["dark", "light"]
        .iter()
        .flat_map(|s| ["primary", "surface"].map(|r| get(s, r)))
        .flatten()
        .map(hex)
        .collect();
    Ok(Imported {
        theme: Theme {
            name: clean_name(fallback),
            author: None,
            dark,
            light,
        },
        kind: Kind::Matugen,
        notes: ReadNotes::default(),
        source_colors,
    })
}

/// A KDE color scheme (`.colors`, the same keys as `kdeglobals`).
fn kde(ini: &Ini, fallback: &str) -> Result<Imported, Error> {
    let color = |s: &str, k: &str| ini.get(s, k).and_then(rgb_list);
    let bg = need(color("Colors:Window", "BackgroundNormal"), "window color")?;
    let accent = need(
        color("General", "AccentColor").or_else(|| color("Colors:Selection", "BackgroundNormal")),
        "selection color",
    )?;
    let fg = color("Colors:Window", "ForegroundNormal");
    let name = ini
        .get("General", "Name")
        .map(clean_name)
        .unwrap_or_else(|| clean_name(fallback));
    let source_colors = [bg, accent].into_iter().chain(fg).map(hex).collect();
    Ok(Imported {
        theme: one_version(name, bg, fg, accent),
        kind: Kind::Kde,
        notes: ReadNotes::default(),
        source_colors,
    })
}

/// A qt6ct or qt5ct color scheme: `[ColorScheme] active_colors`, QPalette roles in enum order.
fn qt6ct(ini: &Ini, fallback: &str) -> Result<Imported, Error> {
    let roles = qt_roles(need(
        ini.get("ColorScheme", "active_colors"),
        "active colors",
    )?)?;
    let accent = roles
        .get(qt::ACCENT)
        .or_else(|| roles.get(qt::HIGHLIGHT))
        .copied();
    Ok(Imported {
        theme: one_version(
            clean_name(fallback),
            roles[qt::WINDOW],
            Some(roles[qt::WINDOW_TEXT]),
            need(accent, "highlight color")?,
        ),
        kind: Kind::Qt6ct,
        notes: ReadNotes::default(),
        source_colors: roles.iter().copied().map(hex).collect(),
    })
}

/// QPalette::ColorRole indexes, in Qt's enum order (qt6ct writes them in this order).
pub mod qt {
    pub const WINDOW_TEXT: usize = 0;
    pub const WINDOW: usize = 10;
    pub const HIGHLIGHT: usize = 12;
    pub const ACCENT: usize = 21;
}

/// `#aarrggbb` or `#rrggbb` items, comma separated → sRGB colors. At least Window and Highlight.
pub fn qt_roles(list: &str) -> Result<Vec<[f64; 3]>, Error> {
    let roles: Vec<[f64; 3]> = list
        .split(',')
        .map(|item| {
            let h = item.trim().trim_start_matches('#');
            let rgb = if h.len() == 8 { &h[2..] } else { h };
            parse_hex(&format!("#{rgb}"))
        })
        .collect::<Option<_>>()
        .ok_or_else(|| Error::new("The color list is not valid."))?;
    if roles.len() <= qt::HIGHLIGHT {
        return Err(Error::new("The color list is too short."));
    }
    Ok(roles)
}

/// GTK 4 and libadwaita CSS: `@define-color accent_bg_color …; window_bg_color …;`.
fn gtk(css: &str, fallback: &str) -> Result<Imported, Error> {
    let defs = gtk_colors(css);
    let bg = need(defs.get("window_bg_color").copied(), "window_bg_color")?;
    let accent = need(
        defs.get("accent_bg_color")
            .or_else(|| defs.get("accent_color"))
            .copied(),
        "accent_bg_color",
    )?;
    let fg = defs.get("window_fg_color").copied();
    Ok(Imported {
        theme: one_version(clean_name(fallback), bg, fg, accent),
        kind: Kind::Gtk,
        notes: ReadNotes::default(),
        source_colors: [Some(bg), Some(accent), fg]
            .into_iter()
            .flatten()
            .map(hex)
            .collect(),
    })
}

/// `@define-color name #rrggbb;` lines (and `rgb(r, g, b)`) → name → color.
pub fn gtk_colors(css: &str) -> BTreeMap<String, [f64; 3]> {
    let mut out = BTreeMap::new();
    for part in css.split(';') {
        let Some(rest) = part.trim().strip_prefix("@define-color") else {
            continue;
        };
        let mut words = rest.trim().splitn(2, char::is_whitespace);
        let (Some(name), Some(value)) = (words.next(), words.next()) else {
            continue;
        };
        let value = value.trim();
        let rgb = if value.starts_with('#') {
            parse_hex(value)
        } else {
            value
                .strip_prefix("rgb(")
                .and_then(|v| v.strip_suffix(')'))
                .and_then(rgb_list)
        };
        if let Some(rgb) = rgb {
            out.insert(name.to_string(), rgb);
        }
    }
    out
}

/// "r,g,b" with 0..=255 parts → sRGB.
pub fn rgb_list(value: &str) -> Option<[f64; 3]> {
    let parts: Vec<f64> = value
        .split(',')
        .map(|p| p.trim().parse::<u8>().map(|v| f64::from(v) / 255.0))
        .collect::<Result<_, _>>()
        .ok()?;
    parts.get(..3)?.try_into().ok()
}

/// A small INI reader: `[Section]` and `key=value` lines. Enough for KDE and qt6ct files.
pub struct Ini(BTreeMap<String, BTreeMap<String, String>>);

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s.to_string();
            } else if let Some((k, v)) = line.split_once('=') {
                out.entry(section.clone())
                    .or_default()
                    .insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Self(out)
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.0.get(section)?.get(key).map(String::as_str)
    }
}

/// `key: "value"` lines (top level and under `palette:`), the shape of base16 and base24 files.
fn flat_yaml(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once(':')?;
            let v = v.trim();
            // A quoted value is read whole ("#282828" holds a '#'); else a " #" starts a comment.
            let v = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or_default(),
                _ => v.split(" #").next().unwrap_or_default(),
            }
            .trim();
            (!k.is_empty() && !v.is_empty()).then(|| (k.trim().to_string(), v.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Scheme;
    use crate::theme::make;

    fn known() -> Vec<String> {
        crate::bundled()
            .color
            .tokens
            .iter()
            .map(|t| t.name.clone())
            .collect()
    }

    fn run(text: &str, name: &str) -> Imported {
        let k = known();
        let k: Vec<&str> = k.iter().map(String::as_str).collect();
        import(text, name, &k).unwrap()
    }

    /// Every import's palettes pass the audit in both versions.
    fn passes(i: &Imported) {
        let t = crate::bundled();
        for scheme in Scheme::ALL {
            let made = make(&t, scheme, &i.theme.seed(scheme)).unwrap();
            assert!(
                made.fails.is_empty(),
                "{:?} {scheme:?}: {:?}",
                i.kind,
                made.fails
            );
        }
    }

    #[test]
    fn base16_gruvbox() {
        let text = "scheme: \"Gruvbox dark, medium\"\nauthor: \"Dawid Kurek\"\nbase00: \"282828\"\nbase01: \"3c3836\"\nbase02: \"504945\"\nbase03: \"665c54\"\nbase04: \"bdae93\"\nbase05: \"d5c4a1\"\nbase06: \"ebdbb2\"\nbase07: \"fbf1c7\"\nbase08: \"fb4934\"\nbase09: \"fe8019\"\nbase0A: \"fabd2f\"\nbase0B: \"b8bb26\"\nbase0C: \"8ec07c\"\nbase0D: \"83a598\"\nbase0E: \"d3869b\"\nbase0F: \"d65d0e\"\n";
        let i = run(text, "gruvbox-dark-medium");
        assert_eq!(i.kind, Kind::Base16);
        assert_eq!(i.theme.name, "Gruvbox dark, medium");
        assert!(i.theme.dark.is_some() && i.theme.light.is_none());
        assert_eq!(i.source_colors.len(), 16);
        passes(&i);
    }

    #[test]
    fn base24_palette_shape() {
        let mut text = String::from("system: \"base24\"\nname: \"Test\"\npalette:\n");
        for i in 0..24 {
            text.push_str(&format!(
                "  base{i:02X}: \"#{:02x}{:02x}{:02x}\"\n",
                i * 10,
                40 + i * 5,
                90
            ));
        }
        let i = run(&text, "x");
        assert_eq!(i.kind, Kind::Base24);
        assert_eq!(i.source_colors.len(), 24);
        passes(&i);
    }

    #[test]
    fn kde_scheme() {
        let text = "[General]\nName=Nordic\n[Colors:Window]\nBackgroundNormal=46,52,64\nForegroundNormal=216,222,233\n[Colors:Selection]\nBackgroundNormal=136,192,208\n";
        let i = run(text, "Nordic.colors");
        assert_eq!(i.kind, Kind::Kde);
        assert_eq!(i.theme.name, "Nordic");
        passes(&i);
    }

    #[test]
    fn qt6ct_scheme() {
        let light = "#ff000000,#ffefefef,#ffffffff,#ffcacaca,#ff9f9f9f,#ffb8b8b8,#ff000000,#ffffffff,#ff000000,#ffffffff,#ffefefef,#ffb1b1b1,#ff308cc6,#ffffffff,#ff0000ff,#ffff00ff,#fff7f7f7,#ff000000,#ffffffdc,#ff000000,#80000000,#ff308cc6";
        let i = run(&format!("[ColorScheme]\nactive_colors={light}\n"), "airy");
        assert_eq!(i.kind, Kind::Qt6ct);
        assert!(i.theme.light.is_some());
        passes(&i);
    }

    #[test]
    fn pywal_matugen_and_gtk() {
        let mut colors = String::new();
        for n in 0..16 {
            colors.push_str(&format!("\"color{n}\":\"#{:02x}3355\",", n * 15));
        }
        let wal = format!(
            "{{\"special\":{{\"background\":\"#1b1d2b\",\"foreground\":\"#c8cde0\"}},\"colors\":{{{}}}}}",
            colors.trim_end_matches(',')
        );
        let i = run(&wal, "wal");
        assert_eq!(i.kind, Kind::Pywal);
        passes(&i);
        let mat = r##"{"colors":{"dark":{"primary":"#a6d0b4","surface":"#101411","on_surface":"#e0e4df"},"light":{"primary":"#3b6a4d","surface":"#f6fbf4"}}}"##;
        let i = run(mat, "matugen");
        assert_eq!(i.kind, Kind::Matugen);
        assert!(i.theme.dark.is_some() && i.theme.light.is_some());
        passes(&i);
        let css = "@define-color accent_bg_color #3584e4;\n@define-color window_bg_color #242424;\n@define-color window_fg_color rgb(255, 255, 255);";
        let i = run(css, "gtk");
        assert_eq!(i.kind, Kind::Gtk);
        passes(&i);
    }

    #[test]
    fn not_a_theme_is_an_error_and_garbage_never_panics() {
        let k = known();
        let k: Vec<&str> = k.iter().map(String::as_str).collect();
        assert!(import("Dear Lina, see you Friday.", "notes", &k).is_err());
        for text in [
            "",
            "{",
            "{\"colors\":1}",
            "{\"special\":{},\"colors\":{}}",
            "[ColorScheme]\nactive_colors=#ff,#zz",
            "[ColorScheme]\nactive_colors=",
            "[Colors:Window]\nBackgroundNormal=1,2",
            "base00: \"\"\nbase0D: \"zz\"",
            "@define-color ; @define-color x rgb(1,2);",
            "\u{feff}{\"format\":\"hyperbox-theme\"}",
        ] {
            let _ = import(text, "x", &k);
        }
        assert!(import(&"a".repeat(MAX_FILE_BYTES + 1), "x", &k).is_err());
    }
}
