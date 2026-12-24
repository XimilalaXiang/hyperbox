//! Themes: a name and, for each version (dark and light), a seed the engine makes the whole palette
//! from (docs/adr/0019). The seed is an accent, an optional neutral (its hue and chroma tint the
//! grounds; its lightness is the ground the engine keeps when the audit allows), and optional
//! single-color edits. One engine makes every palette: the Desktop theme, the stock themes, imports
//! and the person's own themes, so every palette it makes passes [`crate::audit`]. Only single-color
//! edits can fail it; they stay as the person set them, and [`fix`] repairs them on request.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Error;
use crate::audit::{CODE, GROUNDS, Palette, RULES, SEND_EDGES, SEND_TINT, ThemeColors, audit};
use crate::color::{Oklch, parse_hex};
use crate::color::{contrast, over};
use crate::model::Tokens;
use crate::qml;
use crate::system::{DesktopColors, Scheme, build, copy_sources, lift, repair, thin};

/// The largest theme file Hyperbox reads.
pub const MAX_FILE_BYTES: usize = 64 * 1024;
/// The longest theme name.
pub const MAX_NAME_CHARS: usize = 60;
/// The format version this build writes.
pub const VERSION: u64 = 1;

/// One version's seed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seed {
    pub accent: Option<Oklch>,
    pub neutral: Option<Oklch>,
    /// The scheme's own syntax colors, in the order of [`CODE`], for raw mail. A popular scheme
    /// publishes them and its stock theme keeps them; without them the engine turns Hyperbox's with
    /// the accent.
    pub code: Option<[Oklch; 4]>,
    /// Single-color edits: token name → `oklch(…)`.
    pub tokens: BTreeMap<String, String>,
}

/// A theme as its file holds it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Theme {
    pub name: String,
    pub author: Option<String>,
    pub dark: Option<Seed>,
    pub light: Option<Seed>,
}

impl Theme {
    /// The seed of `scheme`; a theme with one version gives the other version the same hues.
    pub fn seed(&self, scheme: Scheme) -> Seed {
        let (own, other) = match scheme {
            Scheme::Dark => (&self.dark, &self.light),
            Scheme::Light => (&self.light, &self.dark),
        };
        match (own, other) {
            (Some(s), _) => s.clone(),
            (None, Some(o)) => Seed {
                accent: o.accent,
                // The other version's ground lightness means nothing here: keep only the tint.
                neutral: o.neutral.map(|n| Oklch { l: f64::NAN, ..n }),
                code: None,
                tokens: BTreeMap::new(),
            },
            (None, None) => Seed::default(),
        }
    }

    /// The theme file's JSON text.
    pub fn to_json(&self) -> String {
        let seed = |s: &Seed| {
            let mut m = Map::new();
            if let Some(a) = s.accent {
                m.insert("accent".into(), Value::String(a.to_string()));
            }
            if let Some(n) = s.neutral.filter(|n| !n.l.is_nan()) {
                m.insert("neutral".into(), Value::String(n.to_string()));
            }
            if let Some(code) = s.code {
                let code = CODE.iter().zip(code);
                m.insert(
                    "code".into(),
                    Value::Object(
                        code.map(|(token, c)| (code_key(token).into(), c.to_string().into()))
                            .collect(),
                    ),
                );
            }
            if !s.tokens.is_empty() {
                m.insert(
                    "tokens".into(),
                    Value::Object(
                        s.tokens
                            .iter()
                            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                            .collect(),
                    ),
                );
            }
            Value::Object(m)
        };
        let mut m = Map::new();
        m.insert("format".into(), "hyperbox-theme".into());
        m.insert("version".into(), VERSION.into());
        m.insert("name".into(), self.name.clone().into());
        if let Some(a) = &self.author {
            m.insert("author".into(), a.clone().into());
        }
        if let Some(d) = &self.dark {
            m.insert("dark".into(), seed(d));
        }
        if let Some(l) = &self.light {
            m.insert("light".into(), seed(l));
        }
        serde_json::to_string_pretty(&Value::Object(m)).expect("a JSON object serializes")
    }
}

/// The name of a syntax color in a theme file: `code-name` → `name`.
fn code_key(token: &str) -> &str {
    token.trim_start_matches("code-")
}

/// What a read of a theme file found besides the theme: things it ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadNotes {
    pub unknown_tokens: usize,
    pub newer_version: bool,
}

#[derive(Deserialize, Serialize)]
struct FileSeed {
    accent: Option<String>,
    neutral: Option<String>,
    code: Option<BTreeMap<String, String>>,
    #[serde(default)]
    tokens: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct File {
    format: String,
    version: u64,
    name: Option<String>,
    author: Option<String>,
    dark: Option<FileSeed>,
    light: Option<FileSeed>,
}

/// `oklch(…)` or `#rrggbb` → a color. Untrusted text: never panics, and every number is finite.
/// The alpha is clamped to 0..=1, as CSS does. The chroma is clamped to 0..=0.5, past every sRGB
/// color (the most is 0.32): the engine trims chroma into sRGB 0.001 at a time
/// (`Oklch::into_gamut`), so a huge chroma would keep Fix running for ever.
pub fn parse_color(value: &str) -> Option<Oklch> {
    let v = value.trim();
    if v.starts_with('#') {
        return parse_hex(v).map(Oklch::from_srgb);
    }
    Oklch::parse(v)
        .ok()
        .filter(|c| [c.l, c.c, c.h, c.alpha].into_iter().all(f64::is_finite))
        .map(|c| Oklch {
            c: c.c.clamp(0.0, 0.5),
            alpha: c.alpha.clamp(0.0, 1.0),
            ..c
        })
}

/// Reads a Hyperbox theme file. `known` holds the color token names: other names are ignored.
pub fn read(text: &str, known: &[&str]) -> Result<(Theme, ReadNotes), Error> {
    if text.len() > MAX_FILE_BYTES {
        return Err(Error::new("The file is larger than 64 KB."));
    }
    let file: File =
        serde_json::from_str(text).map_err(|_| Error::new("It is not a Hyperbox theme."))?;
    if file.format != "hyperbox-theme" {
        return Err(Error::new("It is not a Hyperbox theme."));
    }
    let mut notes = ReadNotes {
        newer_version: file.version > VERSION,
        ..ReadNotes::default()
    };
    let mut seed = |f: Option<FileSeed>| -> Result<Option<Seed>, Error> {
        let Some(f) = f else { return Ok(None) };
        let color = |v: &Option<String>| -> Result<Option<Oklch>, Error> {
            v.as_deref()
                .map(|v| parse_color(v).ok_or_else(|| Error::new(format!("{v:?} is not a color."))))
                .transpose()
        };
        let mut tokens = BTreeMap::new();
        for (k, v) in f.tokens {
            match (known.contains(&k.as_str()), parse_color(&v)) {
                (true, Some(c)) => {
                    tokens.insert(k, c.to_string());
                }
                _ => notes.unknown_tokens += 1,
            }
        }
        // A file with some of the four is a mistake: the engine makes all four, so they stay apart.
        let code = f.code.and_then(|c| {
            let read = CODE.map(|t| c.get(code_key(t)).and_then(|v| parse_color(v)));
            let [Some(name), Some(attr), Some(value), Some(mark)] = read else {
                notes.unknown_tokens += c.len();
                return None;
            };
            Some([name, attr, value, mark])
        });
        Ok(Some(Seed {
            code,
            accent: color(&f.accent)?,
            neutral: color(&f.neutral)?,
            tokens,
        }))
    };
    let theme = Theme {
        name: clean_name(file.name.as_deref().unwrap_or("Untitled theme")),
        author: file.author.map(|a| clean_name(&a)),
        dark: seed(file.dark)?,
        light: seed(file.light)?,
    };
    if theme.dark.is_none() && theme.light.is_none() {
        return Err(Error::new("The theme has no dark or light version."));
    }
    Ok((theme, notes))
}

/// A name with control characters removed, at most [`MAX_NAME_CHARS`] long.
pub fn clean_name(name: &str) -> String {
    let n: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let n = n.trim();
    if n.is_empty() {
        "Untitled theme".into()
    } else {
        n.into()
    }
}

/// One version made by the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub colors: ThemeColors,
    pub shadows: ThemeColors,
    /// Every audit rule the palette breaks (only single-color edits can cause them).
    pub fails: Vec<String>,
}

/// The ground lightness a neutral may keep, by version: outside it the designed steps stay.
fn ground_range(scheme: Scheme) -> (f64, f64) {
    match scheme {
        Scheme::Dark => (0.14, 0.40),
        Scheme::Light => (0.90, 1.0),
    }
}

/// The palette of one version, without single-color edits. The ground moves toward the seed's
/// neutral lightness as far as the full audit still passes; at no move it is the System engine's own
/// palette, which the System sweep tests.
pub fn derive(tokens: &Tokens, scheme: Scheme, seed: &Seed) -> Result<Made, Error> {
    let desktop = DesktopColors {
        accent: seed.accent,
        neutral: seed.neutral.map(|n| (n.h, n.c)),
    };
    let base_canvas =
        Oklch::parse(&build(tokens, scheme, &desktop, seed.code, 0.0)?.colors["canvas"])?.l;
    let (lo, hi) = ground_range(scheme);
    let full = match seed.neutral.map(|n| n.l) {
        Some(l) if (lo..=hi).contains(&l) => l - base_canvas,
        _ => 0.0,
    };
    let steps = (full.abs() / 0.005).ceil() as usize;
    let at = |k: usize| {
        let shift = if steps == 0 {
            0.0
        } else {
            full * k as f64 / steps as f64
        };
        let made = build(tokens, scheme, &desktop, seed.code, shift)?;
        let fails = audit(&made.colors)?;
        Ok::<_, Error>(Made {
            colors: made.colors,
            shadows: made.shadows,
            fails,
        })
    };
    // The kept ground first; when it fails, the largest step toward Hyperbox's own ground that
    // passes. The audit holds at step 0 (`build`), and a smaller shift breaks fewer pairs, so a
    // binary search finds it in a few builds.
    let made = at(steps)?;
    if made.fails.is_empty() || steps == 0 {
        return Ok(made);
    }
    let (mut good, mut bad) = (0, steps);
    let mut best = None;
    while bad - good > 1 {
        let mid = (good + bad) / 2;
        let m = at(mid)?;
        if m.fails.is_empty() {
            good = mid;
            best = Some(m);
        } else {
            bad = mid;
        }
    }
    match best {
        Some(m) => Ok(m),
        None => at(0),
    }
}

/// The palette of one version with the seed's single-color edits on top. A copy of an edited
/// token follows the edit: the send edges show an edited accent.
pub fn make(tokens: &Tokens, scheme: Scheme, seed: &Seed) -> Result<Made, Error> {
    let mut made = derive(tokens, scheme, seed)?;
    for (k, v) in &seed.tokens {
        if made.colors.contains_key(k) {
            made.colors.insert(k.clone(), v.clone());
        }
    }
    copy_sources(
        &mut made.colors,
        &tokens.colors(scheme.base_id())?,
        &seed.tokens,
    )?;
    made.fails = audit(&made.colors)?;
    Ok(made)
}

/// The edits of `seed` with every edit that breaks a contrast rule moved, the least that passes.
/// Edits that pass and every other token stay as they are. A color moves its lightness. A send
/// edge gets less translucent, as the engine makes the edges the person did not set
/// (`system::copy_sources`), and the failed banner's tint more translucent. An edge that does not
/// show even when opaque is dropped: it shows its source again. Fix does not move a card: the send
/// rules ask of the send colors only what an edited card allows ([`Palette::edge_fails`],
/// [`Palette::tint_fails`]).
pub fn fix(tokens: &Tokens, scheme: Scheme, seed: &Seed) -> Result<Seed, Error> {
    let mut made = make(tokens, scheme, seed)?;
    let dark = scheme == Scheme::Dark;
    let mut out = seed.clone();
    for rule in &RULES {
        if !seed.tokens.contains_key(rule.token) {
            continue;
        }
        repair(&mut made.colors, rule.token, dark)?;
        out.tokens
            .insert(rule.token.to_string(), made.colors[rule.token].clone());
    }
    for (edge, source) in SEND_EDGES {
        if !seed.tokens.contains_key(edge) {
            continue;
        }
        lift(&mut made.colors, edge, source)?;
        if Palette(&made.colors).edge_fails(edge, source)?.is_empty() {
            out.tokens
                .insert(edge.to_string(), made.colors[edge].clone());
        } else {
            out.tokens.remove(edge);
        }
    }
    if seed.tokens.contains_key(SEND_TINT) {
        thin(&mut made.colors)?;
        out.tokens
            .insert(SEND_TINT.to_string(), made.colors[SEND_TINT].clone());
    }
    Ok(out)
}

/// The tokens the editor's Single colors list shows, with the target each one needs.
const LISTED: [(&str, f64); 9] = [
    ("fg", 7.0),
    ("fg-muted", 8.5),
    ("fg-subtle", 7.0),
    ("fg-disabled", 0.0),
    ("accent", 7.0),
    ("accent-solid", 3.0),
    ("highlight", 7.0),
    ("canvas", 7.0),
    ("surface", 7.0),
];

/// For each listed token: its lowest contrast, the target and the ground where it is lowest.
/// Text against the grounds text sits on; the fill against the canvas; the highlight with fg on
/// top of it; a ground with fg on it; disabled text is not checked.
fn ratios(colors: &ThemeColors) -> Result<Map<String, Value>, Error> {
    let p = Palette(colors);
    let mut out = Map::new();
    for (token, need) in LISTED {
        let (ratio, ground) = match token {
            "fg-disabled" => (None, ""),
            "accent-solid" => (Some(p.worst(token, &["canvas"])?), "canvas"),
            "highlight" => {
                let h = p.get("highlight")?;
                let mixed = over(h.srgb(), h.alpha, p.rgb("surface")?);
                (Some(contrast(p.rgb("fg")?, mixed)), "surface")
            }
            "canvas" | "surface" => (Some(contrast(p.rgb("fg")?, p.rgb(token)?)), token),
            _ => {
                let fg = p.rgb(token)?;
                let (mut low, mut at) = (f64::INFINITY, "");
                for g in GROUNDS {
                    let r = contrast(fg, p.rgb(g)?);
                    if r < low {
                        (low, at) = (r, g);
                    }
                }
                (Some(low), at)
            }
        };
        out.insert(
            token.into(),
            serde_json::json!({ "ratio": ratio, "need": need, "ground": ground,
                                "below": ratio.is_some_and(|r| r < need) }),
        );
    }
    Ok(out)
}

/// A version as `Theme.qml` and the editor read it: the palette, the token values, the audit
/// result, and the contrast of the tokens the editor lists.
pub fn version_json(tokens: &Tokens, made: &Made) -> Result<Value, Error> {
    let palette: Map<String, Value> = qml::palette(tokens, &made.colors, &made.shadows)?
        .into_iter()
        .collect();
    Ok(serde_json::json!({
        "palette": palette,
        "colors": made.colors,
        "fails": made.fails,
        "ratios": ratios(&made.colors)?,
    }))
}

/// Both versions of `theme`: `{ "dark": {…}, "light": {…} }` (see [`version_json`]).
pub fn theme_json(tokens: &Tokens, theme: &Theme) -> Result<Value, Error> {
    let mut out = Map::new();
    for scheme in Scheme::ALL {
        let made = make(tokens, scheme, &theme.seed(scheme))?;
        out.insert(scheme_key(scheme).into(), version_json(tokens, &made)?);
    }
    Ok(Value::Object(out))
}

pub fn scheme_key(scheme: Scheme) -> &'static str {
    match scheme {
        Scheme::Dark => "dark",
        Scheme::Light => "light",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        crate::bundled()
    }

    fn known(t: &Tokens) -> Vec<String> {
        t.color.tokens.iter().map(|t| t.name.clone()).collect()
    }

    #[test]
    fn a_theme_file_reads_and_writes_back() {
        let t = tokens();
        let names = known(&t);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let text = r##"{"format":"hyperbox-theme","version":1,"name":"Moss","author":"Lina",
            "dark":{"accent":"oklch(0.78 0.13 152)","neutral":"#232826",
                    "tokens":{"highlight":"oklch(0.60 0.12 152 / 0.30)","nope":"#000000"}},
            "light":{"accent":"#2f7d4f"}}"##;
        let (theme, notes) = read(text, &names).unwrap();
        assert_eq!(theme.name, "Moss");
        assert_eq!(notes.unknown_tokens, 1);
        assert!(!notes.newer_version);
        assert_eq!(theme.dark.as_ref().unwrap().tokens.len(), 1);
        let (again, _) = read(&theme.to_json(), &names).unwrap();
        assert_eq!(again.name, theme.name);
        assert_eq!(again.dark.unwrap().tokens, theme.dark.unwrap().tokens);
    }

    #[test]
    fn untrusted_files_never_panic() {
        let names = ["fg"];
        for text in [
            "",
            "{",
            "[]",
            "null",
            r##"{"format":"hyperbox-theme","version":1}"##,
            r##"{"format":"x","version":1,"dark":{}}"##,
            r##"{"format":"hyperbox-theme","version":99,"dark":{"accent":"oklch(nan nan nan)"}}"##,
            r##"{"format":"hyperbox-theme","version":1,"dark":{"accent":"#zzzzzz"}}"##,
            r##"{"format":"hyperbox-theme","version":1,"name":"\u0000\u0007","dark":{"tokens":{"fg":"1"}}}"##,
        ] {
            let _ = read(text, &names);
        }
        assert!(read(&"x".repeat(MAX_FILE_BYTES + 1), &names).is_err());
    }

    /// The engine's own palettes pass the audit, with and without a kept ground.
    #[test]
    fn every_seed_makes_a_passing_palette() {
        let t = tokens();
        for hue in (0..360).step_by(30) {
            for (ground_dark, ground_light) in [(0.181, 0.995), (0.30, 0.95), (0.10, 0.99)] {
                for scheme in Scheme::ALL {
                    let ground = if scheme == Scheme::Dark {
                        ground_dark
                    } else {
                        ground_light
                    };
                    let seed = Seed {
                        accent: Some(Oklch::new(0.66, 0.14, hue as f64)),
                        neutral: Some(Oklch::new(ground, 0.02, hue as f64)),
                        code: None,
                        tokens: BTreeMap::new(),
                    };
                    let made = derive(&t, scheme, &seed).unwrap();
                    assert!(
                        made.fails.is_empty(),
                        "hue {hue} ground {ground}: {:?}",
                        made.fails
                    );
                }
            }
        }
    }

    #[test]
    fn a_kept_ground_moves_toward_the_source() {
        let t = tokens();
        let seed = |l: f64| Seed {
            accent: Some(Oklch::new(0.7, 0.1, 220.0)),
            neutral: Some(Oklch::new(l, 0.02, 260.0)),
            code: None,
            tokens: BTreeMap::new(),
        };
        let plain = derive(&t, Scheme::Dark, &seed(f64::NAN)).unwrap();
        let lifted = derive(&t, Scheme::Dark, &seed(0.32)).unwrap();
        let canvas = |m: &Made| Oklch::parse(&m.colors["canvas"]).unwrap().l;
        assert!(canvas(&lifted) > canvas(&plain) + 0.01);
        assert!(lifted.fails.is_empty());
    }

    #[test]
    fn edits_that_fail_are_kept_and_fix_repairs_them() {
        let t = tokens();
        let mut seed = Seed {
            accent: Some(Oklch::new(0.66, 0.14, 152.0)),
            ..Seed::default()
        };
        seed.tokens
            .insert("fg-subtle".into(), "oklch(0.5000 0.0100 152.0)".into());
        let made = make(&t, Scheme::Dark, &seed).unwrap();
        assert!(
            made.fails.iter().any(|f| f.starts_with("fg-subtle")),
            "{:?}",
            made.fails
        );
        let fixed = fix(&t, Scheme::Dark, &seed).unwrap();
        let after = make(&t, Scheme::Dark, &fixed).unwrap();
        assert!(after.fails.is_empty(), "{:?}", after.fails);
    }

    /// Send colors the person set stay as set, and the copies they did not set follow the accent.
    /// Fix moves only the ones that fail, the least that passes: a faint edge gets less
    /// translucent, a strong tint more, and an edge that does not show even when opaque shows its
    /// source again.
    #[test]
    fn set_send_colors_are_kept_and_fix_repairs_them() {
        use crate::audit::{AAA, CARDS, EDGE_GROUNDS, NON_TEXT, TINT_TEXT};

        let t = tokens();
        let set = [
            ("send-edge-still", "oklch(0.6653 0.1809 280.0 / 0.3)"),
            ("send-seal", "oklch(0.7000 0.1000 30.0 / 0.5)"),
            ("send-edge-failed", "oklch(0.2300 0.0060 285.0)"),
            ("send-failed-tint", "oklch(0.8551 0.0789 16.9 / 0.9)"),
        ];
        let seed = Seed {
            tokens: set.map(|(k, v)| (k.to_string(), v.to_string())).into(),
            ..Seed::default()
        };
        let solid = |colors: &ThemeColors, token: &str| {
            Oklch::parse(&colors[token])
                .unwrap()
                .with_alpha(1.0)
                .to_string()
        };
        let made = make(&t, Scheme::Dark, &seed).unwrap();
        for (token, value) in set {
            assert_eq!(made.colors[token], value, "{token} stays as set");
        }
        assert_eq!(
            solid(&made.colors, "send-halo"),
            solid(&made.colors, "accent-solid")
        );
        for rule in [
            "send-edge-still on surface-card",
            "send-edge-failed on surface-card",
            "fg on send-failed-tint over surface-card",
        ] {
            assert!(
                made.fails.iter().any(|f| f.starts_with(rule)),
                "{rule}: {:?}",
                made.fails
            );
        }

        let fixed = fix(&t, Scheme::Dark, &seed).unwrap();
        let after = make(&t, Scheme::Dark, &fixed).unwrap();
        assert!(after.fails.is_empty(), "{:?}", after.fails);
        assert_eq!(fixed.tokens["send-seal"], seed.tokens["send-seal"]);
        assert!(!fixed.tokens.contains_key("send-edge-failed"));
        assert_eq!(
            solid(&after.colors, "send-edge-failed"),
            solid(&after.colors, "danger")
        );
        // The edge and the tint stay set in their color, and one step nearer the alpha that was
        // set fails again.
        let kept = |token: &str| {
            let value = fixed.tokens.get(token);
            Oklch::parse(value.unwrap_or_else(|| panic!("Fix keeps {token} set"))).unwrap()
        };
        let with = |token: &str, c: Oklch| {
            let mut colors = after.colors.clone();
            colors.insert(token.to_string(), c.to_string());
            colors
        };
        let edge = kept("send-edge-still");
        assert_eq!(edge.with_alpha(0.3).to_string(), set[0].1);
        let fainter = with("send-edge-still", edge.with_alpha(edge.alpha - 0.01));
        let edge_ratio = Palette(&fainter)
            .worst_over("send-edge-still", &EDGE_GROUNDS)
            .unwrap();
        assert!(edge_ratio < NON_TEXT, "{edge:?}");
        let tint = kept(SEND_TINT);
        assert_eq!(tint.with_alpha(0.9).to_string(), set[3].1);
        let stronger = with(SEND_TINT, tint.with_alpha(tint.alpha + 0.01));
        let tint_ratio = Palette(&stronger)
            .worst_on(&TINT_TEXT, SEND_TINT, &CARDS)
            .unwrap();
        assert!(tint_ratio < AAA, "{tint:?}");

        let mut light = Seed::default();
        let shown = "oklch(0.5426 0.2327 280.0 / 0.9)";
        light.tokens.insert("send-edge-still".into(), shown.into());
        let fixed = fix(&t, Scheme::Light, &light).unwrap();
        assert_eq!(
            fixed.tokens["send-edge-still"], shown,
            "an edge that shows stays"
        );
    }

    /// Fix does not move a card. A theme that sets an island card too light for the accent and the
    /// banner's text, and send colors that do not show on it, keeps that card: Fix moves only the
    /// send colors, to what the card allows, and the theme then passes.
    #[test]
    fn fix_keeps_an_edited_card() {
        let t = tokens();
        let seed = Seed {
            tokens: [
                ("island-card", "oklch(0.6000 0 0)"),
                ("send-edge-still", "oklch(0.6653 0.1809 280.0 / 0.5)"),
                (SEND_TINT, "oklch(0.8551 0.0789 16.9 / 0.1)"),
            ]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into(),
            ..Seed::default()
        };
        let made = make(&t, Scheme::Dark, &seed).unwrap();
        for rule in [
            "send-edge-still on island-card",
            "fg-muted on send-failed-tint over island-card",
        ] {
            assert!(
                made.fails.iter().any(|f| f.starts_with(rule)),
                "{rule}: {:?}",
                made.fails
            );
        }
        let fixed = fix(&t, Scheme::Dark, &seed).unwrap();
        assert_eq!(fixed.tokens["island-card"], seed.tokens["island-card"]);
        let after = make(&t, Scheme::Dark, &fixed).unwrap();
        assert!(after.fails.is_empty(), "{:?}", after.fails);
    }

    /// The pill shows a send edge on surface-raised, which a theme can set. On a pill lighter than
    /// designed, the still edge at its designed alpha shows below 3:1 there while the accent itself
    /// passes: the engine makes the copy less translucent, the audit reports the edge when the
    /// person set it, and Fix makes that edge less translucent and keeps the pill's ground.
    #[test]
    fn the_pill_keeps_the_send_edges() {
        use crate::audit::NON_TEXT;

        let t = tokens();
        let (pill, lighter) = ("surface-raised", "oklch(0.3000 0 0)");
        let edge = "send-edge-still";
        let designed = t.colors("dark").unwrap()[edge].clone();
        let on_pill =
            |colors: &ThemeColors, token: &str| Palette(colors).worst_over(token, &[pill]).unwrap();
        let send_fails = |made: &Made| -> Vec<String> {
            let edges = made.fails.iter().filter(|f| f.starts_with("send-edge"));
            edges.cloned().collect()
        };

        let copied = Seed {
            tokens: [(pill, lighter)]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into(),
            ..Seed::default()
        };
        let made = make(&t, Scheme::Dark, &copied).unwrap();
        assert!(on_pill(&made.colors, "accent-solid") >= NON_TEXT);
        assert!(
            on_pill(&made.colors, edge) >= NON_TEXT,
            "{}",
            made.colors[edge]
        );
        assert_eq!(send_fails(&made), Vec::<String>::new());

        let set = Seed {
            tokens: [(pill, lighter), (edge, designed.as_str())]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into(),
            ..Seed::default()
        };
        let made = make(&t, Scheme::Dark, &set).unwrap();
        let fails = send_fails(&made);
        assert!(
            fails.len() == 1 && fails[0].starts_with("send-edge-still on surface-raised "),
            "{fails:?}"
        );
        let fixed = fix(&t, Scheme::Dark, &set).unwrap();
        assert_eq!(fixed.tokens[pill], lighter);
        let alpha = Oklch::parse(&designed).unwrap().alpha;
        let kept = fixed.tokens.get(edge).map(|v| Oklch::parse(v).unwrap());
        assert!(
            kept.is_some_and(|c| c.alpha > alpha),
            "Fix keeps {edge} set, less translucent: {kept:?}"
        );
        let after = make(&t, Scheme::Dark, &fixed).unwrap();
        assert!(
            on_pill(&after.colors, edge) >= NON_TEXT,
            "{}",
            after.colors[edge]
        );
        assert_eq!(send_fails(&after), Vec::<String>::new());
    }

    /// `f` on its own thread: a walk that never ends fails the test after 10 s instead of hanging
    /// the run.
    fn ends<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        use std::sync::mpsc::{RecvTimeoutError, channel};

        let (done, wait) = channel();
        let run = std::thread::spawn(move || {
            let out = f();
            let _ = done.send(());
            out
        });
        let limit = std::time::Duration::from_secs(10);
        if let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(limit) {
            panic!("did not end within {limit:?}");
        }
        run.join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    const SEND: [&str; 3] = [SEND_EDGES[0].0, SEND_EDGES[1].0, SEND_TINT];

    fn assert_send_alphas_in_range(colors: &ThemeColors, what: &str) {
        for (token, value) in SEND.iter().filter_map(|t| colors.get_key_value(*t)) {
            let alpha = Oklch::parse(value).unwrap().alpha;
            assert!((0.0..=1.0).contains(&alpha), "{what}: {token} is {value}");
        }
    }

    /// A theme file can hold any number. Make and Fix end at once on each, keep every send
    /// color's alpha in 0..=1, and Fix still repairs the send colors. A set text color with a
    /// chroma far past sRGB ends too, and Fix repairs it.
    #[test]
    fn any_number_in_a_theme_file_ends_at_once() {
        let t = tokens();
        let names = known(&t);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let file = |dark: Value, light: Value| {
            serde_json::json!({
                "format": "hyperbox-theme", "version": 1, "dark": dark, "light": light,
            })
            .to_string()
        };
        for alpha in ["-1e300", "-5", "-inf", "NaN", "1e300", "0"] {
            // Each send color as designed, at `alpha`.
            let version = |scheme: Scheme| {
                let designed = t.colors(scheme.base_id()).unwrap();
                let set: Map<String, Value> = SEND
                    .iter()
                    .map(|token| {
                        let c = Palette(&designed).get(token).unwrap();
                        let value = format!("oklch({:.4} {:.4} {:.1} / {alpha})", c.l, c.c, c.h);
                        (token.to_string(), value.into())
                    })
                    .collect();
                serde_json::json!({ "tokens": set })
            };
            let text = file(version(Scheme::Dark), version(Scheme::Light));
            let (theme, notes) = read(&text, &names).unwrap();
            // A number that is not finite is not a color: the file's send colors are ignored.
            let ignored = if alpha.parse::<f64>().unwrap().is_finite() {
                0
            } else {
                2 * SEND.len()
            };
            assert_eq!(notes.unknown_tokens, ignored, "alpha {alpha}");
            for scheme in Scheme::ALL {
                let what = format!("{scheme:?} at alpha {alpha}");
                let seed = theme.seed(scheme);
                assert_send_alphas_in_range(&seed.tokens, &format!("{what}, read"));
                let (made, fixed, after) = ends(move || {
                    let t = tokens();
                    let fixed = fix(&t, scheme, &seed).unwrap();
                    let made = make(&t, scheme, &seed).unwrap();
                    let after = make(&t, scheme, &fixed).unwrap();
                    (made, fixed, after)
                });
                assert_send_alphas_in_range(&made.colors, &format!("{what}, made"));
                assert_send_alphas_in_range(&fixed.tokens, &format!("{what}, fixed"));
                assert!(after.fails.is_empty(), "{what}, fixed: {:?}", after.fails);
            }
        }
        for (token, value) in [
            ("fg", "oklch(0.5 1e300 0)"),
            ("accent", "oklch(0.3 1e300 30)"),
        ] {
            let set = serde_json::json!({ "tokens": { token: value } });
            let (theme, _) = read(&file(set.clone(), set), &names).unwrap();
            for scheme in Scheme::ALL {
                let seed = theme.seed(scheme);
                let after = ends(move || {
                    let t = tokens();
                    make(&t, scheme, &fix(&t, scheme, &seed).unwrap()).unwrap()
                });
                let rule = format!("{token} worst");
                assert!(
                    !after.fails.iter().any(|f| f.starts_with(&rule)),
                    "{token} {scheme:?}: {:?}",
                    after.fails
                );
            }
        }
    }

    /// A seed made in code can hold an alpha that no file gives. Fix still ends at once on it, and
    /// fixes it as the alpha that the palette draws: clamped to 0..=1, NaN clear.
    #[test]
    fn fix_takes_any_alpha_as_drawn() {
        let fixed = |scheme: Scheme, alpha: &str| {
            let value = format!("oklch(0.6653 0.1809 280.0 / {alpha})");
            let seed = Seed {
                tokens: SEND.map(|token| (token.to_string(), value.clone())).into(),
                ..Seed::default()
            };
            let fixed = ends(move || fix(&tokens(), scheme, &seed).unwrap());
            let what = format!("{scheme:?} at alpha {alpha}");
            assert_send_alphas_in_range(&fixed.tokens, &what);
            fixed
                .tokens
                .iter()
                .map(|(token, value)| (token.clone(), Oklch::parse(value).unwrap()))
                .collect::<BTreeMap<_, _>>()
        };
        for scheme in Scheme::ALL {
            for (alpha, drawn) in [
                ("-1e300", "0"),
                ("-5", "0"),
                ("-inf", "0"),
                ("NaN", "0"),
                ("inf", "1"),
                ("1e300", "1"),
            ] {
                assert_eq!(
                    fixed(scheme, alpha),
                    fixed(scheme, drawn),
                    "{scheme:?}: alpha {alpha} fixes as {drawn}"
                );
            }
        }
    }

    #[test]
    fn one_version_gives_the_other_its_hues() {
        let theme = Theme {
            name: "One".into(),
            dark: Some(Seed {
                accent: Some(Oklch::new(0.7, 0.15, 30.0)),
                neutral: Some(Oklch::new(0.25, 0.02, 30.0)),
                code: None,
                tokens: BTreeMap::new(),
            }),
            ..Theme::default()
        };
        let light = theme.seed(Scheme::Light);
        assert_eq!(light.accent, theme.dark.as_ref().unwrap().accent);
        assert!(light.neutral.unwrap().l.is_nan());
    }
}
