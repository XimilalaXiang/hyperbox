//! The System themes at run time. `tokens.json` holds an approved System palette for a sample
//! moss-green desktop (`system-dark`, `system-light`). This module moves it to the desktop's own
//! colors, keeping its OKLCH lightness steps, then checks every rule of [`crate::audit`] and moves
//! lightness where a rule fails.
//!
//! - Accent only (the XDG portal or KDE): Hyperbox's Dark or Light neutrals, the desktop accent hue.
//! - A Material palette (matugen): also the neutral hue and chroma of the desktop's surfaces.
//! - Nothing: exactly the Dark or Light theme.
//!
//! An Account dot or status color that would look like the accent, a dot or another status moves
//! the least that keeps it apart: dots by hue, lightness and chroma; status colors by lightness
//! first, so success stays green (the Hyperbox UI README, "How System works").

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::Error;
use crate::audit::{
    self, CODE, DOT_SEPARATION, DOTS, PICKED, Palette, RULES, SEND_EDGES, SEND_TINT, STATE_STEPS,
    STATUS, STATUS_PAIR_SEPARATION, STATUS_SEPARATION, ThemeColors,
};
use crate::color::{Oklch, Vision, contrast, delta_e, over};
use crate::model::Tokens;
use crate::qml;

/// Light or dark, as the desktop prefers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Dark,
    Light,
}

impl Scheme {
    pub const ALL: [Scheme; 2] = [Scheme::Dark, Scheme::Light];

    /// The theme id this scheme fills, and the theme its neutrals come from without a palette.
    pub fn theme_id(self) -> &'static str {
        match self {
            Scheme::Dark => "system-dark",
            Scheme::Light => "system-light",
        }
    }

    pub(crate) fn base_id(self) -> &'static str {
        match self {
            Scheme::Dark => "dark",
            Scheme::Light => "light",
        }
    }
}

/// The colors the desktop gives.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DesktopColors {
    /// The accent: the portal's `accent-color`, KDE's `AccentColor`, or Material `primary`.
    pub accent: Option<Oklch>,
    /// The hue and chroma of the desktop's neutral surfaces (Material `surface`). Without it,
    /// the neutrals are Hyperbox's own.
    pub neutral: Option<(f64, f64)>,
}

/// One System theme: color and shadow token values, as in `tokens.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemTheme {
    pub colors: ThemeColors,
    pub shadows: ThemeColors,
}

/// How a token follows the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Takes the accent hue.
    Accent,
    /// The colors of raw mail: turn with the accent, and stay colorful enough to tell apart on a
    /// desktop with a gray accent.
    Code,
    /// Account colors, status colors and the star: keep their meaning; account and status colors
    /// turn only to stay apart.
    Fixed,
    /// Calendar account hues stay distinct, with shades tuned to the neutral grid.
    CalendarAccount,
    /// Grounds, lines and text: take the neutral hue.
    Neutral,
    /// A translucent copy of another token ([`COPIES`]): set from it after every repair.
    Copy,
}

fn role(token: &str) -> Role {
    if COPIES.iter().any(|(copy, _)| *copy == token) {
        Role::Copy
    } else if ACCENT.contains(&token) {
        Role::Accent
    } else if CODE.contains(&token) {
        Role::Code
    } else if ["cal-1-", "cal-2-", "cal-3-", "cal-4-"]
        .iter()
        .any(|prefix| token.starts_with(prefix))
    {
        Role::CalendarAccount
    } else if DOTS.contains(&token)
        || PICKED.contains(&token)
        || STATUS.contains(&token)
        || DANGER_SOFT.contains(&token)
        || token == "star"
    {
        Role::Fixed
    } else {
        Role::Neutral
    }
}

/// The hot Delete target: it keeps the meaning of `danger`, like it.
const DANGER_SOFT: [&str; 2] = ["danger-soft", "danger-on-soft"];

const ACCENT: [&str; 7] = [
    "accent",
    "accent-solid",
    "accent-soft",
    "accent-on-soft",
    "highlight",
    "cal-today",
    "cal-on-today",
];

/// How far the accent's chroma scales the chroma of the raw mail colors: below the first they look
/// the same as each other, above the second they shout over the text.
const CODE_CHROMA: (f64, f64) = (0.7, 1.35);

/// Tokens that are another token at an alpha of their own: the send edges, seal and halo show the
/// accent, and the failed edge and the failed banner's tint show danger.
const COPIES: [(&str, &str); 6] = [
    ("send-edge-base", "accent-solid"),
    SEND_EDGES[0],
    SEND_EDGES[1],
    ("send-seal", "accent-solid"),
    ("send-halo", "accent-solid"),
    (SEND_TINT, "danger"),
];

/// Shadow colors are copies of these tokens (with their own alpha); they follow them.
const SHADOW_SOURCES: [&str; 4] = ["canvas", "accent-solid", "fg", "primary"];

/// The hue step tried for a dot or status color, in degrees, both ways, up to half a circle.
const TURN_STEP: f64 = 5.0;
/// The lightness step of the contrast repair.
const L_STEP: f64 = 0.002;

/// The System theme for `scheme` on a desktop with `desktop` colors.
pub fn system_theme(
    tokens: &Tokens,
    scheme: Scheme,
    desktop: &DesktopColors,
) -> Result<SystemTheme, Error> {
    build(tokens, scheme, desktop, None, 0.0)
}

/// Grounds and lines: the tokens that move together when a theme keeps its source's ground lightness.
pub(crate) fn is_ground(token: &str) -> bool {
    let token = token.strip_prefix("inverted-").unwrap_or(token);
    ["canvas", "surface", "chrome", "island"]
        .iter()
        .any(|p| token.starts_with(p))
        || [
            "control-thumb",
            "line",
            "line-strong",
            "control-off",
            "control-hover",
            "control-locked",
            "control-locked-fill",
            "cal-off-hours",
        ]
        .contains(&token)
}

/// The engine: the System palette moved to `desktop`'s hues, with every ground and line moved by
/// `ground_shift` in lightness (0 keeps the designed steps), then the contrast repairs. `code` holds
/// the scheme's own raw mail colors, which take the place of the turned ones before the repairs.
pub(crate) fn build(
    tokens: &Tokens,
    scheme: Scheme,
    desktop: &DesktopColors,
    code: Option<[Oklch; 4]>,
    ground_shift: f64,
) -> Result<SystemTheme, Error> {
    let sample = tokens.colors(scheme.theme_id())?;
    let base = tokens.colors(scheme.base_id())?;
    let dark = scheme == Scheme::Dark;

    // Start from the sample System palette where the desktop gives the color, else the base theme.
    let given = |role| match role {
        Role::Accent | Role::Code => desktop.accent.is_some(),
        Role::Neutral | Role::CalendarAccount => desktop.neutral.is_some(),
        Role::Fixed | Role::Copy => false,
    };
    let source: ThemeColors = sample
        .keys()
        .map(|name| {
            let from = if given(role(name)) { &sample } else { &base };
            (name.clone(), from[name].clone())
        })
        .collect();

    let sample_accent = Oklch::parse(&sample["accent-solid"])?;
    let sample_neutral = Oklch::parse(&sample["surface"])?;
    let mut colors = ThemeColors::new();
    for (name, value) in &source {
        let v = Oklch::parse(value)?;
        // Keep the sample's lightness; take the desktop hue, and scale the chroma by how colorful
        // the desktop color is against the sample's. A gray desktop accent gives a gray accent.
        let moved = match (role(name), desktop.accent, desktop.neutral) {
            (Role::Accent, Some(accent), _) => Oklch {
                c: v.c * (accent.c / sample_accent.c).min(2.5),
                h: (v.h + accent.h - sample_accent.h).rem_euclid(360.0),
                ..v
            },
            (Role::Code, Some(accent), _) => Oklch {
                c: v.c * (accent.c / sample_accent.c).clamp(CODE_CHROMA.0, CODE_CHROMA.1),
                h: (v.h + accent.h - sample_accent.h).rem_euclid(360.0),
                ..v
            },
            // A light theme's ground is its own color (Solarized's cream, Gruvbox's paper): its
            // grounds take the neutral's full chroma, where the sample is near gray. Text and dark
            // grounds keep the gentle scale.
            (Role::Neutral, _, Some((hue, chroma))) => Oklch {
                c: v.c
                    * (chroma / sample_neutral.c)
                        .clamp(0.0, if !dark && is_ground(name) { 12.0 } else { 2.0 }),
                h: (v.h + hue - sample_neutral.h).rem_euclid(360.0),
                ..v
            },
            _ => {
                colors.insert(name.clone(), value.clone());
                continue;
            }
        };
        // A ground that moves next is fitted to the gamut after the move: near white there is no
        // room for its chroma, at its new lightness there is.
        let moved = if ground_shift != 0.0 && is_ground(name) {
            moved
        } else {
            moved.into_gamut()
        };
        colors.insert(name.clone(), moved.to_string());
    }
    if ground_shift != 0.0 {
        for (_, value) in colors.iter_mut().filter(|(n, _)| is_ground(n)) {
            let v = Oklch::parse(value)?;
            *value = Oklch {
                l: (v.l + ground_shift).clamp(0.0, 1.0),
                ..v
            }
            .into_gamut()
            .to_string();
        }
    }

    for (token, color) in CODE.iter().zip(code.into_iter().flatten()) {
        colors.insert(token.to_string(), color.into_gamut().to_string());
    }
    for token in ["accent", "accent-solid", "accent-on-soft"] {
        repair(&mut colors, token, dark)?;
    }
    // A contrast repair can move a status color back near a dot: repeat until both hold.
    for _ in 0..3 {
        keep_apart(&mut colors)?;
        for rule in &RULES {
            repair(&mut colors, rule.token, dark)?;
        }
    }
    keep_states_apart(&mut colors, dark)?;
    if ground_shift != 0.0 {
        keep_disabled_readable(&mut colors, dark)?;
    }
    darken_today(&mut colors)?;
    tune_highlight(&mut colors)?;
    copy_sources(&mut colors, &base, &BTreeMap::new())?;

    let shadow_source = if desktop.neutral.is_some() {
        tokens.shadows(scheme.theme_id())?
    } else {
        tokens.shadows(scheme.base_id())?
    };
    let shadows = shadow_source
        .into_iter()
        .map(|(name, value)| Ok((name, follow(&value, &source, &colors)?)))
        .collect::<Result<_, Error>>()?;
    Ok(SystemTheme { colors, shadows })
}

/// Sets each copy to its source's color at the copy's alpha in `designed` (the Dark or Light theme
/// of the tokens). Then each send edge meets its rule on every card and on the pill, and the failed
/// banner's tint on every card, each with the least change of alpha: an edge gets less translucent
/// where it would show below 3:1 (a weak accent, an edited ground), and the tint more translucent
/// where it would take the banner's text below AAA (an edited text, card or danger). A copy never
/// fails a send rule, so a palette with no send color set has the audit it has without the send
/// colors. The tokens in `edited` stay as the person set them.
pub(crate) fn copy_sources(
    colors: &mut ThemeColors,
    designed: &ThemeColors,
    edited: &BTreeMap<String, String>,
) -> Result<(), Error> {
    for (copy, source) in COPIES {
        if edited.contains_key(copy) {
            continue;
        }
        let alpha = Palette(designed).get(copy)?.alpha;
        let color = Palette(colors).get(source)?.with_alpha(alpha);
        colors.insert(copy.to_string(), color.to_string());
    }
    for (edge, source) in SEND_EDGES {
        if edited.contains_key(edge) {
            continue;
        }
        lift(colors, edge, source)?;
    }
    if !edited.contains_key(SEND_TINT) {
        thin(colors)?;
    }
    Ok(())
}

/// Makes the send edge `edge`, which shows `source`, less translucent, in steps of 0.01, the least
/// that meets its rule on every card and on the pill ([`Palette::edge_fails`]).
pub(crate) fn lift(colors: &mut ThemeColors, edge: &str, source: &str) -> Result<(), Error> {
    step_alpha(colors, edge, 0.01, |colors| {
        Ok(Palette(colors).edge_fails(edge, source)?.is_empty())
    })
}

/// Makes the failed banner's tint more translucent, in steps of 0.01, the least that meets its
/// rule on every card ([`Palette::tint_fails`]).
pub(crate) fn thin(colors: &mut ThemeColors) -> Result<(), Error> {
    step_alpha(colors, SEND_TINT, -0.01, |colors| {
        Ok(Palette(colors).tint_fails()?.is_empty())
    })
}

/// Moves the alpha of `token` by `step` (a hundredth, up or down) until `passes`, or until the
/// alpha is at the end of 0..=1 that it moves to. It starts from the alpha that the palette draws
/// (`Rgba::to_u8`: clamped, NaN clear), so an alpha made outside 0..=1 (-5, 1e300) cannot stop on
/// a value that draws nothing or never move: the walk ends within 100 steps.
fn step_alpha(
    colors: &mut ThemeColors,
    token: &str,
    step: f64,
    passes: impl Fn(&ThemeColors) -> Result<bool, Error>,
) -> Result<(), Error> {
    let stored = Palette(colors).get(token)?;
    let drawn = if stored.alpha.is_nan() {
        0.0
    } else {
        stored.alpha.clamp(0.0, 1.0)
    };
    let mut c = stored.with_alpha(drawn);
    if c.alpha != stored.alpha {
        colors.insert(token.to_string(), c.to_string());
    }
    let end = if step > 0.0 { 1.0 } else { 0.0 };
    for _ in 0..100 {
        if c.alpha == end || passes(colors)? {
            break;
        }
        c = c.with_alpha((((c.alpha + step) * 100.0).round() / 100.0).clamp(0.0, 1.0));
        colors.insert(token.to_string(), c.to_string());
    }
    Ok(())
}

/// Both System palettes as `Theme.qml` reads them: `{ "system-dark": {…}, "system-light": {…} }`.
pub fn palettes_json(tokens: &Tokens, desktop: &DesktopColors) -> Result<String, Error> {
    let mut out = Map::new();
    for scheme in Scheme::ALL {
        let theme = system_theme(tokens, scheme, desktop)?;
        let palette: Map<String, Value> = qml::palette(tokens, &theme.colors, &theme.shadows)?
            .into_iter()
            .collect();
        out.insert(scheme.theme_id().to_string(), Value::Object(palette));
    }
    serde_json::to_string(&Value::Object(out)).map_err(|e| Error::new(e.to_string()))
}

/// Each state color keeps its step from the color under it (the audit's state rule). A strongly
/// tinted light ground can shrink a step: the state moves further from its ground.
fn keep_states_apart(colors: &mut ThemeColors, dark: bool) -> Result<(), Error> {
    let step = if dark { L_STEP } else { -L_STEP };
    for (ground, state, need) in STATE_STEPS {
        let mut v = Palette(colors).get(state)?;
        while contrast(Palette(colors).rgb(ground)?, v.srgb()) < need && v.l > 0.0 && v.l < 1.0 {
            v = Oklch {
                l: (v.l + step).clamp(0.0, 1.0),
                ..v
            }
            .into_gamut();
            colors.insert(state.to_string(), v.to_string());
        }
    }
    Ok(())
}

/// Disabled text keeps 4.5:1 on the grounds a disabled control sits on (the audit's rule). Only a
/// moved ground can break it: the designed steps already hold.
fn keep_disabled_readable(colors: &mut ThemeColors, dark: bool) -> Result<(), Error> {
    const GROUNDS: [&str; 4] = [
        "surface",
        "surface-card",
        "surface-raised",
        "surface-selected",
    ];
    let step = if dark { L_STEP } else { -L_STEP };
    let mut v = Palette(colors).get("fg-disabled")?;
    while Palette(colors).worst("fg-disabled", &GROUNDS)? < 4.5 && (0.0..=1.0).contains(&v.l) {
        v = Oklch {
            l: (v.l + step).clamp(0.0, 1.0),
            ..v
        }
        .into_gamut();
        colors.insert("fg-disabled".into(), v.to_string());
        if v.l == 0.0 || v.l == 1.0 {
            break;
        }
    }
    Ok(())
}

/// Moves the lightness of `token` away from its grounds until its contrast rule passes.
pub(crate) fn repair(colors: &mut ThemeColors, token: &str, dark: bool) -> Result<(), Error> {
    let Some(rule) = RULES.iter().find(|r| r.token == token) else {
        return Ok(());
    };
    let mut v = Palette(colors).get(token)?;
    // Every ground is dark in a dark theme and light in a light one: go the other way.
    let step = if dark { L_STEP } else { -L_STEP };
    while Palette(colors).worst(token, rule.grounds)? < rule.need && (0.0..=1.0).contains(&v.l) {
        v = Oklch {
            l: (v.l + step).clamp(0.0, 1.0),
            ..v
        }
        .into_gamut();
        colors.insert(token.to_string(), v.to_string());
        if v.l == 0.0 || v.l == 1.0 {
            break;
        }
    }
    Ok(())
}

/// Moves each dot and status color the least that keeps it apart from the accent, the other dots
/// and the status colors (the separation rules of [`audit::audit`]). Red-green color blindness
/// sees mostly lightness, so a dot may also move its lightness; a status color only turns its hue
/// (its lightness is set by its AAA text rule).
fn keep_apart(colors: &mut ThemeColors) -> Result<(), Error> {
    for token in DOTS.iter().chain(&PICKED).chain(&STATUS) {
        let v = Palette(colors).get(token)?;
        if apart(colors, token, v)? {
            continue;
        }
        let is_dot = DOTS.contains(token) || PICKED.contains(token);
        // A status color may move its lightness too (its AAA rule is checked for each move).
        let max_shift = DOT_L_SHIFT;
        let chromas: &[f64] = if is_dot { &DOT_CHROMA } else { &[1.0] };
        let mut moves: Vec<Move> = (-max_shift..=max_shift)
            .flat_map(|l| {
                (-HALF_TURNS..=HALF_TURNS).flat_map(move |t| {
                    chromas.iter().map(move |&c| Move {
                        dl: f64::from(l) * DOT_L_STEP,
                        turn: f64::from(t) * TURN_STEP,
                        chroma: c,
                    })
                })
            })
            .collect();
        // A status color keeps its hue when it can (success stays green): lightness first.
        moves.sort_by(|a, b| {
            let cost = |m: &Move| if is_dot { m.cost() } else { m.status_cost() };
            cost(a).total_cmp(&cost(b))
        });
        let rule = RULES.iter().find(|r| r.token == *token);
        for Move { dl, turn, chroma } in moves.into_iter().skip(1) {
            let c = Oklch {
                l: (v.l + dl).clamp(0.0, 1.0),
                c: v.c * chroma,
                h: (v.h + turn).rem_euclid(360.0),
                ..v
            }
            .into_gamut();
            if !apart(colors, token, c)? {
                continue;
            }
            let mut tried = colors.clone();
            tried.insert(token.to_string(), c.to_string());
            if (dl != 0.0 || chroma != 1.0)
                && let Some(rule) = rule
                && Palette(&tried).worst(token, rule.grounds)? < rule.need
            {
                continue;
            }
            *colors = tried;
            break;
        }
    }
    Ok(())
}

/// A dot's lightness moves in steps of 0.02, up to 0.3 either way; its chroma may drop to these
/// shares of its own.
const DOT_L_STEP: f64 = 0.02;
const DOT_L_SHIFT: i32 = 15;
const DOT_CHROMA: [f64; 3] = [1.0, 0.7, 0.45];
const HALF_TURNS: i32 = (180.0 / TURN_STEP) as i32;

/// A change tried on a dot or status color.
#[derive(Debug, Clone, Copy)]
struct Move {
    dl: f64,
    turn: f64,
    chroma: f64,
}

impl Move {
    /// Cheapest first: 0.02 of lightness costs as much as a 20° turn or 15% less chroma.
    fn cost(self) -> f64 {
        self.dl.abs() / 0.02 + self.turn.abs() / 20.0 + (1.0 - self.chroma) / 0.15
    }

    /// For a status color: any lightness move comes before any hue turn.
    fn status_cost(self) -> f64 {
        self.dl.abs() / 0.02 + self.turn.abs() / TURN_STEP * 1000.0
    }
}

/// Whether `token` with the color `c` meets the separation rules against the other colors.
fn apart(colors: &ThemeColors, token: &str, c: Oklch) -> Result<bool, Error> {
    let p = Palette(colors);
    let rgb = c.srgb();
    let far = |other: &str, visions: &[Vision], need: f64| -> Result<bool, Error> {
        let other = p.rgb(other)?;
        Ok(visions.iter().all(|&v| delta_e(rgb, other, v) >= need))
    };
    let mut ok = true;
    if DOTS.contains(&token) {
        ok &= far("accent-solid", &Vision::ALL, DOT_SEPARATION)?;
        for dot in DOTS.iter().filter(|d| **d != token) {
            ok &= far(dot, &Vision::ALL, DOT_SEPARATION)?;
        }
        for status in STATUS {
            ok &= far(status, &[Vision::Normal], STATUS_SEPARATION)?;
        }
    } else if PICKED.contains(&token) {
        // A picked account color keeps apart from the unread dot and the status colors; the icon,
        // not the color, tells accounts apart.
        ok &= far("accent-solid", &[Vision::Normal], DOT_SEPARATION)?;
        for status in STATUS {
            ok &= far(status, &[Vision::Normal], STATUS_SEPARATION)?;
        }
    } else {
        // A status color must not read as the accent (the unread dot), a dot, or another status.
        ok &= far("accent-solid", &[Vision::Normal], DOT_SEPARATION)?;
        for dot in DOTS {
            ok &= far(dot, &[Vision::Normal], STATUS_SEPARATION)?;
        }
        for status in STATUS.iter().filter(|s| **s != token) {
            ok &= far(status, &[Vision::Normal], STATUS_PAIR_SEPARATION)?;
        }
    }
    Ok(ok)
}

/// Moves the search highlight's alpha until text stays AAA on it and it still shows on every ground.
/// Today always carries near-white text, including on a light desktop: darken the today ground
/// until that text is AAA. An error when even black is not enough (the text is too dark).
fn darken_today(colors: &mut ThemeColors) -> Result<(), Error> {
    let mut today = Palette(colors).get("cal-today")?;
    let on_today = Palette(colors).rgb("cal-on-today")?;
    while contrast(on_today, today.srgb()) < audit::AAA {
        if today.l == 0.0 {
            return Err(Error::new(format!(
                "cal-on-today {} does not reach AAA on any cal-today lightness",
                Palette(colors).get("cal-on-today")?
            )));
        }
        today = Oklch {
            l: (today.l - 0.002).max(0.0),
            ..today
        }
        .into_gamut();
        colors.insert("cal-today".into(), today.to_string());
    }
    Ok(())
}

fn tune_highlight(colors: &mut ThemeColors) -> Result<(), Error> {
    let fails = |colors: &ThemeColors| -> Result<(bool, bool), Error> {
        let p = Palette(colors);
        let (h, fg) = (p.get("highlight")?, p.rgb("fg")?);
        let mut text = false;
        let mut faint = false;
        for g in audit::GROUNDS.iter().filter(|g| **g != "control-thumb") {
            let ground = p.rgb(g)?;
            let mixed = over(h.srgb(), h.alpha, ground);
            text |= contrast(fg, mixed) < audit::AAA;
            faint |= contrast(mixed, ground) < 1.4;
        }
        Ok((text, faint))
    };
    for _ in 0..40 {
        let step = match fails(colors)? {
            (false, false) | (true, true) => return Ok(()),
            (true, false) => -0.01,
            (false, true) => 0.01,
        };
        let h = Palette(colors).get("highlight")?;
        let alpha = ((h.alpha + step) * 100.0).round() / 100.0;
        colors.insert(
            "highlight".into(),
            h.with_alpha(alpha.clamp(0.05, 0.6)).to_string(),
        );
    }
    Ok(())
}

/// A shadow list with each color that copies a [`SHADOW_SOURCES`] token replaced by that token's
/// new value, keeping the shadow's alpha. Other colors (black) stay.
fn follow(shadow: &str, source: &ThemeColors, colors: &ThemeColors) -> Result<String, Error> {
    let mut out = String::new();
    let mut rest = shadow;
    while let Some(start) = rest.find("oklch(") {
        let end = start
            + rest[start..]
                .find(')')
                .ok_or_else(|| Error::new(format!("unclosed oklch( in {shadow:?}")))?;
        let found = Oklch::parse(&rest[start..=end])?;
        let same = |token: &&&str| {
            Oklch::parse(&source[**token])
                .is_ok_and(|s| s.with_alpha(1.0).to_string() == found.with_alpha(1.0).to_string())
        };
        let replaced = match SHADOW_SOURCES.iter().find(same) {
            Some(token) => Oklch::parse(&colors[*token])?.with_alpha(found.alpha),
            None => found,
        };
        out.push_str(&rest[..start]);
        out.push_str(&replaced.to_string());
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// The tokens of `scheme` on `desktop`, in the shape of `tokens.json` color values.
pub fn tokens_json_values(
    tokens: &Tokens,
    desktop: &DesktopColors,
) -> Result<BTreeMap<String, BTreeMap<String, String>>, Error> {
    let mut out: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for scheme in Scheme::ALL {
        for (name, value) in system_theme(tokens, scheme, desktop)?.colors {
            out.entry(name)
                .or_default()
                .insert(scheme.theme_id().to_string(), value);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        crate::bundled()
    }

    #[test]
    fn no_desktop_colors_is_the_dark_or_light_theme() {
        let tokens = tokens();
        for (scheme, base) in [(Scheme::Dark, "dark"), (Scheme::Light, "light")] {
            let theme = system_theme(&tokens, scheme, &DesktopColors::default()).unwrap();
            assert_eq!(theme.colors, tokens.colors(base).unwrap(), "{base} colors");
            assert_eq!(
                theme.shadows,
                tokens.shadows(base).unwrap(),
                "{base} shadows"
            );
        }
    }

    #[test]
    fn the_sample_desktop_gives_the_approved_system_palette() {
        let tokens = tokens();
        for scheme in Scheme::ALL {
            let sample = tokens.colors(scheme.theme_id()).unwrap();
            let surface = Oklch::parse(&sample["surface"]).unwrap();
            let desktop = DesktopColors {
                accent: Some(Oklch::parse(&sample["accent-solid"]).unwrap()),
                neutral: Some((surface.h, surface.c)),
            };
            let theme = system_theme(&tokens, scheme, &desktop).unwrap();
            // Every color, status colors included (the engine reproduces the
            // Designer's status values).
            for (name, value) in &theme.colors {
                assert_eq!(value, &sample[name], "{} {name}", scheme.theme_id());
            }
            assert_eq!(theme.shadows, tokens.shadows(scheme.theme_id()).unwrap());
        }
    }

    /// Every accent a desktop can give, with and without a Material neutral, in both schemes:
    /// the palette passes every rule of `audit`.
    #[test]
    fn every_desktop_accent_passes_the_audit() {
        let tokens = tokens();
        let mut fails = Vec::new();
        let mut count = 0;
        for hue in (0..360).step_by(15) {
            for chroma in [0.0, 0.01, 0.04, 0.1, 0.18, 0.3] {
                for lightness in [0.35, 0.6, 0.85] {
                    let accent = Oklch::new(lightness, chroma, f64::from(hue)).into_gamut();
                    for neutral in [
                        None,
                        Some((f64::from(hue), 0.012)),
                        Some((f64::from(hue), 0.03)),
                    ] {
                        for scheme in Scheme::ALL {
                            let desktop = DesktopColors {
                                accent: Some(accent),
                                neutral,
                            };
                            let theme = match system_theme(&tokens, scheme, &desktop) {
                                Ok(theme) => theme,
                                Err(e) => {
                                    fails.push(format!("{} {accent}: {e}", scheme.theme_id()));
                                    continue;
                                }
                            };
                            count += 1;
                            let today = Palette(&theme.colors);
                            if contrast(
                                today.rgb("cal-on-today").unwrap(),
                                today.rgb("cal-today").unwrap(),
                            ) < audit::AAA
                            {
                                fails.push(format!(
                                    "{} {accent}: cal-on-today below AAA",
                                    scheme.theme_id()
                                ));
                            }
                            for f in audit::audit(&theme.colors).unwrap() {
                                fails.push(format!(
                                    "{} {accent} {neutral:?}: {f}",
                                    scheme.theme_id()
                                ));
                            }
                        }
                    }
                }
            }
        }
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for f in &fails {
            let kind = f
                .split(": ")
                .nth(1)
                .unwrap_or(f)
                .split(" ΔE")
                .next()
                .unwrap_or(f)
                .split(" worst")
                .next()
                .unwrap_or(f);
            *kinds.entry(kind.to_string()).or_default() += 1;
        }
        assert!(
            fails.is_empty(),
            "{} failures in {count} palettes: {kinds:#?} {:#?}",
            fails.len(),
            &fails[..fails.len().min(60)]
        );
    }

    #[test]
    fn today_reports_text_that_no_ground_can_carry() {
        let mut colors = ThemeColors::new();
        colors.insert("cal-today".into(), "oklch(0.5000 0.1000 270.0)".into());
        colors.insert("cal-on-today".into(), "oklch(0.3000 0 0)".into());
        assert!(darken_today(&mut colors).is_err());
        colors.insert("cal-on-today".into(), "oklch(0.9900 0 0)".into());
        darken_today(&mut colors).unwrap();
        let today = Palette(&colors);
        assert!(
            contrast(
                today.rgb("cal-on-today").unwrap(),
                today.rgb("cal-today").unwrap()
            ) >= audit::AAA
        );
    }

    /// Raw mail follows the theme: its colors turn by as much as the accent does, on every theme.
    #[test]
    fn code_colors_turn_with_the_accent() {
        let tokens = tokens();
        for scheme in Scheme::ALL {
            let at = |hue: f64| {
                let desktop = DesktopColors {
                    accent: Some(Oklch::new(0.66, 0.1, hue)),
                    neutral: None,
                };
                system_theme(&tokens, scheme, &desktop).unwrap().colors
            };
            let (a, b) = (at(20.0), at(110.0));
            for token in CODE {
                let turn = Palette(&b).get(token).unwrap().h - Palette(&a).get(token).unwrap().h;
                assert!(
                    (turn.rem_euclid(360.0) - 90.0).abs() < 0.5,
                    "{scheme:?} {token} turned {turn}"
                );
            }
        }
    }

    #[test]
    fn gray_desktop_changes_today_and_preserves_calendar_account_hues() {
        let tokens = tokens();
        let gray_desktop = DesktopColors {
            accent: Some(Oklch::new(0.65, 0.0, 0.0)),
            neutral: Some((32.0, 0.0)),
        };
        for scheme in Scheme::ALL {
            let theme = system_theme(&tokens, scheme, &gray_desktop).unwrap();
            let colors = Palette(&theme.colors);
            assert_eq!(colors.get("cal-today").unwrap().c, 0.0);
            assert_eq!(colors.get("cal-off-hours").unwrap().c, 0.0);
            assert!(
                contrast(
                    colors.rgb("cal-on-today").unwrap(),
                    colors.rgb("cal-today").unwrap()
                ) >= audit::AAA
            );
            let sample = tokens.colors(scheme.theme_id()).unwrap();
            for family in 1..=4 {
                let name = format!("cal-{family}-fill");
                assert_eq!(theme.colors[&name], sample[&name]);
            }
        }
    }

    #[test]
    fn the_hot_delete_colors_keep_their_meaning_on_every_desktop() {
        let tokens = tokens();
        let desktop = DesktopColors {
            accent: Some(Oklch::new(0.6, 0.18, 140.0)),
            neutral: Some((140.0, 0.03)),
        };
        for scheme in Scheme::ALL {
            let base = tokens.colors(scheme.base_id()).unwrap();
            let theme = system_theme(&tokens, scheme, &desktop).unwrap();
            for token in DANGER_SOFT {
                assert_eq!(theme.colors[token], base[token], "{token}");
            }
        }
    }

    #[test]
    fn a_dot_like_the_accent_turns_away() {
        let tokens = tokens();
        let acct1 = Oklch::parse(&tokens.colors("dark").unwrap()["acct-1"]).unwrap();
        let desktop = DesktopColors {
            accent: Some(acct1),
            neutral: None,
        };
        let theme = system_theme(&tokens, Scheme::Dark, &desktop).unwrap();
        let moved = Oklch::parse(&theme.colors["acct-1"]).unwrap();
        assert!(
            (moved.h - acct1.h).abs() >= TURN_STEP,
            "acct-1 turned from {} to {}",
            acct1.h,
            moved.h
        );
        assert!(audit::audit(&theme.colors).unwrap().is_empty());
    }

    /// Every palette the engine makes shows each send color as a copy of its source, never more
    /// translucent than designed, with its send edges at 3:1 on every card and on the pill, and
    /// the failed banner's text at AAA on every card: the designed themes as they are, the
    /// engine's palettes with a less translucent edge where the accent needs it, and a palette
    /// with an edited accent. The audit asks less only on a ground that a theme sets; the engine's
    /// own grounds meet the full rule.
    #[test]
    fn send_edges_pass_the_audit() {
        use crate::audit::{AAA, CARDS, EDGE_GROUNDS, NON_TEXT, TINT_TEXT};
        use crate::stock;
        use crate::theme::{Seed, make};

        let tokens = tokens();
        // Checks the send colors of `colors`; gives how many are less translucent than designed.
        let check = |what: &str, scheme: Scheme, colors: &ThemeColors| {
            let designed = tokens.colors(scheme.base_id()).unwrap();
            let p = Palette(colors);
            let mut lifted = 0;
            for (copy, source) in COPIES {
                let (c, s) = (p.get(copy).unwrap(), p.get(source).unwrap());
                let alpha = Palette(&designed).get(copy).unwrap().alpha;
                assert_eq!(
                    c.with_alpha(1.0).to_string(),
                    s.with_alpha(1.0).to_string(),
                    "{what}: {copy} shows {source}"
                );
                assert!(c.alpha >= alpha, "{what}: {copy} below its alpha {alpha}");
                lifted += usize::from(c.alpha > alpha);
            }
            for (edge, _) in SEND_EDGES {
                let worst = p.worst_over(edge, &EDGE_GROUNDS).unwrap();
                assert!(
                    worst >= NON_TEXT,
                    "{what}: {edge} at {worst:.2} on its grounds"
                );
            }
            let text = p.worst_on(&TINT_TEXT, SEND_TINT, &CARDS).unwrap();
            assert!(text >= AAA, "{what}: the failed banner's text at {text:.2}");
            lifted
        };
        for scheme in Scheme::ALL {
            for id in [scheme.base_id(), scheme.theme_id()] {
                let lifted = check(id, scheme, &tokens.colors(id).unwrap());
                assert_eq!(lifted, 0, "{id} keeps the designed alphas");
            }
        }
        let mut lifted = 0;
        for scheme in Scheme::ALL {
            for hue in (0..360).step_by(45) {
                for ground in [0.16, 0.3, 0.92, 0.99] {
                    let seed = Seed {
                        accent: Some(Oklch::new(0.6, 0.15, f64::from(hue))),
                        neutral: Some(Oklch::new(ground, 0.03, f64::from(hue))),
                        code: None,
                        tokens: BTreeMap::new(),
                    };
                    let made = make(&tokens, scheme, &seed).unwrap();
                    let what = format!("{scheme:?} hue {hue} ground {ground}");
                    lifted += check(&what, scheme, &made.colors);
                }
            }
            for s in &stock::ALL {
                let made = make(&tokens, scheme, &s.theme().unwrap().seed(scheme)).unwrap();
                lifted += check(&format!("{} {scheme:?}", s.id), scheme, &made.colors);
            }
        }
        assert!(lifted > 0, "no palette needed a less translucent send edge");

        let mut seed = Seed::default();
        seed.tokens
            .insert("accent-solid".into(), "oklch(0.6500 0.1500 150.0)".into());
        let made = make(&tokens, Scheme::Dark, &seed).unwrap();
        check("an edited accent", Scheme::Dark, &made.colors);
        assert_eq!(made.colors["send-seal"], "oklch(0.6500 0.1500 150.0 / 0.6)");
    }

    /// The send colors change no theme's audit. A theme file can set every color that the send
    /// rules read (the cards, the pill's ground, the banner's text, the sources), also the island
    /// cards, which no other rule reads and the editor does not show. For each such edit, alone
    /// across its whole range and several together, the copies meet every send rule, each the
    /// least change of alpha away from its designed alpha, and every other color is as the edits
    /// made it.
    #[test]
    fn a_copy_never_fails_a_send_rule() {
        use crate::audit::{EDGE_GROUNDS, TINT_TEXT};
        use crate::theme::{Seed, derive, make};

        let tokens = tokens();
        // A dark island card lighter than designed: the failed banner's text keeps AAA on it only
        // under a thinner tint.
        let island = Seed {
            tokens: BTreeMap::from([("island-card".into(), "oklch(0.3600 0 0)".into())]),
            ..Seed::default()
        };
        let made = make(&tokens, Scheme::Dark, &island).unwrap();
        assert!(made.fails.is_empty(), "{:?}", made.fails);
        let tint = Palette(&made.colors).get(SEND_TINT).unwrap().alpha;
        assert!(tint < 0.1, "the tint stays at {tint}");

        let read: Vec<&str> = EDGE_GROUNDS
            .into_iter()
            .chain(TINT_TEXT)
            .chain(SEND_EDGES.map(|(_, source)| source))
            .collect();
        let mut edits: Vec<BTreeMap<String, String>> = Vec::new();
        for token in &read {
            for step in 0..=20 {
                for (c, h) in [(0.0, 0.0), (0.12, 30.0), (0.12, 270.0)] {
                    let color = Oklch::new(f64::from(step) / 20.0, c, h).into_gamut();
                    edits.push(BTreeMap::from([(token.to_string(), color.to_string())]));
                }
            }
        }
        // Several edits together, from a fixed xorshift sequence.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1_u64 << 53) as f64
        };
        for _ in 0..300 {
            let mut set = BTreeMap::new();
            for token in &read {
                if next() < 0.5 {
                    let color = Oklch::new(next(), next() * 0.3, next() * 360.0).into_gamut();
                    set.insert(token.to_string(), color.to_string());
                }
            }
            edits.push(set);
        }

        for scheme in Scheme::ALL {
            let designed = tokens.colors(scheme.base_id()).unwrap();
            let plain = derive(&tokens, scheme, &Seed::default()).unwrap().colors;
            for set in &edits {
                let seed = Seed {
                    tokens: set.clone(),
                    ..Seed::default()
                };
                let made = make(&tokens, scheme, &seed).unwrap();
                let what = format!("{scheme:?} {set:?}");
                let p = Palette(&made.colors);
                let none: Vec<String> = Vec::new();
                for (edge, source) in SEND_EDGES {
                    assert_eq!(p.edge_fails(edge, source).unwrap(), none, "{what}");
                }
                assert_eq!(p.tint_fails().unwrap(), none, "{what}");
                for (token, value) in &made.colors {
                    if COPIES.iter().all(|(copy, _)| copy != token) {
                        let edited = set.get(token).unwrap_or(&plain[token]);
                        assert_eq!(value, edited, "{what}: {token}");
                    }
                }
                // One step back toward the designed alpha fails again.
                let back = |token: &str, step: f64| {
                    let c = p.get(token).unwrap();
                    let mut colors = made.colors.clone();
                    colors.insert(token.into(), c.with_alpha(c.alpha + step).to_string());
                    colors
                };
                for (edge, source) in SEND_EDGES {
                    let alpha = p.get(edge).unwrap().alpha;
                    if alpha > Palette(&designed).get(edge).unwrap().alpha {
                        let fainter = back(edge, -0.01);
                        let fails = Palette(&fainter).edge_fails(edge, source).unwrap();
                        assert_ne!(fails, none, "{what}: {edge} at {alpha} is not the least");
                    }
                }
                let alpha = p.get(SEND_TINT).unwrap().alpha;
                if alpha < Palette(&designed).get(SEND_TINT).unwrap().alpha {
                    let stronger = back(SEND_TINT, 0.01);
                    let fails = Palette(&stronger).tint_fails().unwrap();
                    assert_ne!(fails, none, "{what}: the tint at {alpha} is not the least");
                }
            }
        }
    }

    #[test]
    fn palettes_json_has_both_system_themes() {
        let json: Value =
            serde_json::from_str(&palettes_json(&tokens(), &DesktopColors::default()).unwrap())
                .unwrap();
        assert_eq!(json["system-dark"]["canvas"], "#111115");
        assert_eq!(json["system-light"]["canvas"], "#ffffff");
        assert!(json["system-dark"]["shadowFocusRings"].is_array());
    }
}
