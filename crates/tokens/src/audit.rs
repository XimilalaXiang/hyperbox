//! The color rules, for one theme: text contrast (AAA), non-text
//! contrast, state steps, the search highlight, skeletons, the Account dot separation, the send
//! edges on a message card and on the pill, and the failed banner's tint on a message card.
//! The System theme runs them on the palette it makes from the desktop.

use std::collections::BTreeMap;

use crate::Error;
use crate::color::{Oklch, Vision, contrast, delta_e, over};

/// The color token values of one theme: token name → `oklch(…)`.
pub type ThemeColors = BTreeMap<String, String>;

pub const AAA: f64 = 7.0;
pub const NON_TEXT: f64 = 3.0;

/// Every surface that text and controls can sit on.
pub const GROUNDS: [&str; 12] = [
    "canvas",
    "surface",
    "surface-card",
    "surface-card-hover",
    "surface-card-pressed",
    "surface-raised",
    "surface-hover",
    "surface-selected",
    "surface-pressed",
    "surface-raised-hover",
    "surface-raised-selected",
    "control-thumb",
];

/// A rule that one token must meet against its grounds.
pub struct Rule {
    pub token: &'static str,
    pub grounds: &'static [&'static str],
    pub need: f64,
}

/// Contrast rules, text first. `fix` in the System theme moves the lightness of `token` until it
/// meets them.
pub const RULES: [Rule; 30] = [
    Rule {
        token: "fg",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "fg-muted",
        grounds: &GROUNDS,
        need: 8.5,
    },
    Rule {
        token: "fg-subtle",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "accent",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "danger",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "warning",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "success",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "accent-on-soft",
        grounds: &["accent-soft"],
        need: AAA,
    },
    Rule {
        token: "danger-on-soft",
        grounds: &["danger-soft"],
        need: AAA,
    },
    Rule {
        token: "code-name",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "code-attr",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "code-value",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "code-mark",
        grounds: &GROUNDS,
        need: AAA,
    },
    Rule {
        token: "fg-on-primary",
        grounds: &["primary", "primary-hover", "primary-active"],
        need: AAA,
    },
    Rule {
        token: "control-off",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "control-hover",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "accent-solid",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-1",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-2",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-3",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-4",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-5",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-6",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-7",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-8",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-9",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-10",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-11",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "acct-12",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
    Rule {
        token: "star",
        grounds: &NON_TEXT_GROUNDS,
        need: NON_TEXT,
    },
];

/// Grounds for controls and dots: every surface but the switch thumb.
const NON_TEXT_GROUNDS: [&str; 11] = [
    "canvas",
    "surface",
    "surface-card",
    "surface-raised",
    "surface-hover",
    "surface-selected",
    "surface-pressed",
    "surface-card-hover",
    "surface-card-pressed",
    "surface-raised-hover",
    "surface-raised-selected",
];

/// The grounds of a message card: classic, islands and inverted islands.
pub const CARDS: [&str; 3] = ["surface-card", "island-card", "inverted-island-card"];
/// The grounds of a send edge: every card, and surface-raised, the ground of the pill that shows
/// the send when its card does not.
pub const EDGE_GROUNDS: [&str; 4] = [CARDS[0], CARDS[1], CARDS[2], "surface-raised"];
/// The edges of a message that waits to send or that Hyperbox could not send, each with the color
/// it shows at an alpha of its own: non-text marks that must show on the card and on the pill.
pub const SEND_EDGES: [(&str, &str); 2] = [
    ("send-edge-still", "accent-solid"),
    ("send-edge-failed", "danger"),
];
/// The fill of the banner in a message that Hyperbox could not send.
pub const SEND_TINT: &str = "send-failed-tint";
/// The text of that banner: its label and buttons.
pub const TINT_TEXT: [&str; 2] = ["fg", "fg-muted"];

/// The Account dots and the colors they must stay apart from.
pub const DOTS: [&str; 4] = ["acct-1", "acct-2", "acct-3", "acct-4"];
/// The account colors a person picks beyond the four dots (AccountMark README). Twelve colors
/// cannot stay 10 apart in every vision, so these keep apart from the accent (the unread dot) and
/// the status colors in normal vision; an account's icon or letter tells accounts apart.
pub const PICKED: [&str; 8] = [
    "acct-5", "acct-6", "acct-7", "acct-8", "acct-9", "acct-10", "acct-11", "acct-12",
];
pub const STATUS: [&str; 3] = ["success", "warning", "danger"];
/// The colors of raw mail: names, attributes, values and MIME boundaries.
pub const CODE: [&str; 4] = ["code-name", "code-attr", "code-value", "code-mark"];
/// ΔE between two raw mail colors, in normal vision.
pub const CODE_SEPARATION: f64 = 4.0;
/// ΔE between dots, and between a dot and the accent, in every vision.
pub const DOT_SEPARATION: f64 = 10.0;
/// ΔE between a dot and a status color, in normal vision.
pub const STATUS_SEPARATION: f64 = 6.0;
/// ΔE between two status colors, in normal vision, so success never reads as warning.
pub const STATUS_PAIR_SEPARATION: f64 = 8.0;

/// The steps a state color keeps from the color under it: (ground, state, contrast), in the order a
/// repair moves them (a hover before the pressed color past it).
pub const STATE_STEPS: [(&str, &str, f64); 5] = [
    ("surface-card", "surface-card-hover", 1.1),
    ("surface-card-hover", "surface-card-pressed", 1.05),
    ("surface-raised", "surface-raised-hover", 1.08),
    ("surface", "surface-hover", 1.08),
    ("surface-hover", "surface-selected", 1.08),
];

/// Reads colors of one theme by token name.
pub struct Palette<'a>(pub &'a ThemeColors);

impl Palette<'_> {
    pub fn get(&self, token: &str) -> Result<Oklch, Error> {
        let value = self
            .0
            .get(token)
            .ok_or_else(|| Error::new(format!("no color token {token}")))?;
        Oklch::parse(value)
    }

    pub fn rgb(&self, token: &str) -> Result<[f64; 3], Error> {
        Ok(self.get(token)?.srgb())
    }

    /// The lowest contrast of `token` on any of `grounds`.
    pub fn worst(&self, token: &str, grounds: &[&str]) -> Result<f64, Error> {
        let fg = self.rgb(token)?;
        grounds.iter().try_fold(f64::INFINITY, |worst, g| {
            Ok(worst.min(contrast(fg, self.rgb(g)?)))
        })
    }

    /// The lowest contrast of the translucent `token`, drawn over any of `grounds`, against that
    /// ground.
    pub fn worst_over(&self, token: &str, grounds: &[&str]) -> Result<f64, Error> {
        let c = self.get(token)?;
        grounds.iter().try_fold(f64::INFINITY, |worst, g| {
            let ground = self.rgb(g)?;
            Ok(worst.min(contrast(over(c.srgb(), c.alpha, ground), ground)))
        })
    }

    /// The lowest contrast of any of `texts` on the translucent `layer` drawn over any of
    /// `grounds`.
    pub fn worst_on(&self, texts: &[&str], layer: &str, grounds: &[&str]) -> Result<f64, Error> {
        let c = self.get(layer)?;
        grounds.iter().try_fold(f64::INFINITY, |worst, g| {
            let ground = over(c.srgb(), c.alpha, self.rgb(g)?);
            texts.iter().try_fold(worst, |worst, text| {
                Ok(worst.min(contrast(self.rgb(text)?, ground)))
            })
        })
    }

    /// One line for each ground in [`EDGE_GROUNDS`] that the send edge `edge`, which shows
    /// `source`, does not show on. It needs 3:1 there, or as much as the opaque source shows where
    /// that is less. The audit keeps the sources at 3:1 on surface-card and surface-raised, but it
    /// has no rule for the island cards, and a theme can set those: on such a card no alpha gives
    /// 3:1, and the edge only must not show less than its source.
    pub fn edge_fails(&self, edge: &str, source: &str) -> Result<Vec<String>, Error> {
        let mut fails = Vec::new();
        for ground in EDGE_GROUNDS {
            let ratio = self.worst_over(edge, &[ground])?;
            let need = NON_TEXT.min(self.worst(source, &[ground])?);
            if ratio < need {
                fails.push(format!("{edge} on {ground} {ratio:.2} < {need:.2}"));
            }
        }
        Ok(fails)
    }

    /// One line for each card and text of the failed banner that the banner's tint takes below
    /// AAA. Where the text is already below AAA on the bare card (an island card that a theme
    /// sets: the audit has no other rule for it), the tint must not lower it at all.
    pub fn tint_fails(&self) -> Result<Vec<String>, Error> {
        let mut fails = Vec::new();
        for card in CARDS {
            for text in TINT_TEXT {
                let ratio = self.worst_on(&[text], SEND_TINT, &[card])?;
                let need = AAA.min(self.worst(text, &[card])?);
                if ratio < need {
                    fails.push(format!(
                        "{text} on {SEND_TINT} over {card} {ratio:.2} < {need:.2}"
                    ));
                }
            }
        }
        Ok(fails)
    }
}

/// Every rule `colors` breaks, as one line each; empty when the theme passes.
pub fn audit(colors: &ThemeColors) -> Result<Vec<String>, Error> {
    let p = Palette(colors);
    let mut fails = Vec::new();
    for rule in &RULES {
        let worst = p.worst(rule.token, rule.grounds)?;
        if worst < rule.need {
            fails.push(format!("{} worst {worst:.2} < {}", rule.token, rule.need));
        }
    }
    for g in [
        "surface",
        "surface-card",
        "surface-raised",
        "surface-selected",
    ] {
        if contrast(p.rgb("fg-disabled")?, p.rgb(g)?) < 4.5 {
            fails.push(format!("fg-disabled on {g} < 4.5"));
        }
    }
    for (a, b, need) in STATE_STEPS {
        let ratio = contrast(p.rgb(a)?, p.rgb(b)?);
        if ratio < need {
            fails.push(format!("state {a}→{b} {ratio:.2} < {need}"));
        }
    }
    let highlight = p.get("highlight")?;
    for g in GROUNDS.iter().filter(|g| **g != "control-thumb") {
        let ground = p.rgb(g)?;
        let mixed = over(highlight.srgb(), highlight.alpha, ground);
        let fg = contrast(p.rgb("fg")?, mixed);
        if fg < AAA {
            fails.push(format!("fg on highlight over {g} {fg:.2} < 7"));
        }
        let seen = contrast(mixed, ground);
        if seen < 1.4 {
            fails.push(format!("highlight vs {g} {seen:.2} < 1.4"));
        }
    }
    for (g, s) in [
        ("surface", "surface-selected"),
        ("canvas", "surface-selected"),
        ("surface-card", "surface-card-pressed"),
        ("surface-raised", "surface-raised-selected"),
    ] {
        let (ground, shape) = (p.rgb(g)?, p.rgb(s)?);
        let full = contrast(shape, ground);
        let low = contrast(over(shape, 0.6, ground), ground);
        if full < 1.2 || low < 1.1 {
            fails.push(format!("skeleton {s} on {g}: full {full:.2} low {low:.2}"));
        }
    }
    for (edge, source) in SEND_EDGES {
        fails.extend(p.edge_fails(edge, source)?);
    }
    fails.extend(p.tint_fails()?);
    // Text keeps its order: fg, then fg-muted, then fg-subtle, each further from the text color.
    let dark = p.get("canvas")?.l < 0.5;
    let l = |t: &str| p.get(t).map(|c| if dark { c.l } else { 1.0 - c.l });
    for (a, b) in [("fg", "fg-muted"), ("fg-muted", "fg-subtle")] {
        if l(a)? < l(b)? {
            fails.push(format!("text order: {a} is not above {b}"));
        }
    }
    let dots: Vec<(&str, [f64; 3])> = DOTS
        .iter()
        .chain(&["accent-solid"])
        .map(|t| Ok((*t, p.rgb(t)?)))
        .collect::<Result<_, Error>>()?;
    for vision in Vision::ALL {
        for (i, (a, ca)) in dots.iter().enumerate() {
            for (b, cb) in &dots[i + 1..] {
                let de = delta_e(*ca, *cb, vision);
                if de < DOT_SEPARATION {
                    fails.push(format!(
                        "{vision:?} {a} vs {b} ΔE {de:.1} < {DOT_SEPARATION}"
                    ));
                }
            }
        }
    }
    for dot in DOTS {
        for status in STATUS {
            let de = delta_e(p.rgb(dot)?, p.rgb(status)?, Vision::Normal);
            if de < STATUS_SEPARATION {
                fails.push(format!(
                    "{dot} vs {status} ΔE {de:.1} < {STATUS_SEPARATION}"
                ));
            }
        }
    }
    for color in PICKED {
        let de = delta_e(p.rgb(color)?, p.rgb("accent-solid")?, Vision::Normal);
        if de < DOT_SEPARATION {
            fails.push(format!(
                "{color} vs accent-solid ΔE {de:.1} < {DOT_SEPARATION}"
            ));
        }
        for status in STATUS {
            let de = delta_e(p.rgb(color)?, p.rgb(status)?, Vision::Normal);
            if de < STATUS_SEPARATION {
                fails.push(format!(
                    "{color} vs {status} ΔE {de:.1} < {STATUS_SEPARATION}"
                ));
            }
        }
    }
    for (i, a) in STATUS.iter().enumerate() {
        for b in &STATUS[i + 1..] {
            let de = delta_e(p.rgb(a)?, p.rgb(b)?, Vision::Normal);
            if de < STATUS_PAIR_SEPARATION {
                fails.push(format!("{a} vs {b} ΔE {de:.1} < {STATUS_PAIR_SEPARATION}"));
            }
        }
    }
    for (i, a) in CODE.iter().enumerate() {
        for b in &CODE[i + 1..] {
            let de = delta_e(p.rgb(a)?, p.rgb(b)?, Vision::Normal);
            if de < CODE_SEPARATION {
                fails.push(format!("{a} vs {b} ΔE {de:.1} < {CODE_SEPARATION}"));
            }
        }
    }
    Ok(fails)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four designed themes in tokens.json pass every rule.
    #[test]
    fn the_designed_themes_pass() {
        let tokens = crate::load(&crate::default_tokens_path()).unwrap();
        for theme in tokens.theme_ids() {
            let fails = audit(&tokens.colors(theme).unwrap()).unwrap();
            assert!(fails.is_empty(), "{theme}: {fails:#?}");
        }
    }

    #[test]
    fn a_failing_theme_is_reported() {
        let tokens = crate::load(&crate::default_tokens_path()).unwrap();
        let mut colors = tokens.colors("dark").unwrap();
        colors.insert("fg-subtle".into(), "oklch(0.4000 0 0)".into());
        let fails = audit(&colors).unwrap();
        assert!(
            fails.iter().any(|f| f.starts_with("fg-subtle worst")),
            "{fails:#?}"
        );
    }

    /// A send edge too faint to see on a card or on the pill, and a tint too strong for the
    /// banner's text, fail.
    #[test]
    fn faint_send_edges_and_strong_tints_are_reported() {
        let tokens = crate::load(&crate::default_tokens_path()).unwrap();
        for theme in tokens.theme_ids() {
            let mut colors = tokens.colors(theme).unwrap();
            for (token, alpha) in [
                ("send-edge-still", 0.3),
                ("send-edge-failed", 0.3),
                ("send-failed-tint", 0.9),
            ] {
                let c = Palette(&colors).get(token).unwrap().with_alpha(alpha);
                colors.insert(token.into(), c.to_string());
            }
            let fails = audit(&colors).unwrap();
            for rule in [
                "send-edge-still on surface-card",
                "send-edge-still on surface-raised",
                "send-edge-failed on inverted-island-card",
                "fg-muted on send-failed-tint over island-card",
            ] {
                assert!(
                    fails.iter().any(|f| f.starts_with(rule)),
                    "{theme}: {rule}: {fails:#?}"
                );
            }
        }
    }

    /// A theme can set an island card that holds the accent and danger below 3:1 and the banner's
    /// text below AAA: no other rule reads that card. There the send rules ask only what the card
    /// allows. Opaque edges and a clear tint pass; an edge that shows less than its source, or a
    /// tint that lowers the text, still fails, and needs the card's own contrast.
    #[test]
    fn an_edited_card_asks_only_what_it_allows() {
        let tokens = crate::load(&crate::default_tokens_path()).unwrap();
        let mut colors = tokens.colors("dark").unwrap();
        colors.insert("island-card".into(), "oklch(0.6000 0 0)".into());
        let card = ["island-card"];
        let with = |colors: &ThemeColors, token: &str, alpha: f64| {
            let mut colors = colors.clone();
            let c = Palette(&colors).get(token).unwrap().with_alpha(alpha);
            colors.insert(token.into(), c.to_string());
            colors
        };
        let mut clear = with(&colors, SEND_TINT, 0.0);
        for (edge, source) in SEND_EDGES {
            let ratio = Palette(&colors).worst(source, &card).unwrap();
            assert!(ratio < NON_TEXT, "{source} at {ratio:.2} on the card");
            clear = with(&clear, edge, 1.0);
        }
        for text in TINT_TEXT {
            let ratio = Palette(&colors).worst(text, &card).unwrap();
            assert!(ratio < AAA, "{text} at {ratio:.2} on the card");
        }
        assert_eq!(audit(&clear).unwrap(), Vec::<String>::new());

        for (edge, source) in SEND_EDGES {
            let faint = with(&clear, edge, 0.5);
            let need = Palette(&faint).worst(source, &card).unwrap();
            let fails = Palette(&faint).edge_fails(edge, source).unwrap();
            assert!(
                fails
                    .iter()
                    .any(|f| f.starts_with(&format!("{edge} on island-card "))
                        && f.ends_with(&format!("< {need:.2}"))),
                "{edge}: {fails:#?}"
            );
        }
        let tinted = with(&clear, SEND_TINT, 0.1);
        let need = Palette(&tinted).worst("fg-muted", &card).unwrap();
        let fails = Palette(&tinted).tint_fails().unwrap();
        assert!(
            fails.iter().any(
                |f| f.starts_with("fg-muted on send-failed-tint over island-card ")
                    && f.ends_with(&format!("< {need:.2}"))
            ),
            "{fails:#?}"
        );
    }

    /// The send shell draws a card's or a popover's shadow with fixed shader inputs: at most two
    /// blur layers, one ring and one top highlight. Every other palette's shadows are these with
    /// other colors (`system::follow`).
    #[test]
    fn shadow_levels_fit_the_shell() {
        use crate::shadow::{self, Layer};
        let tokens = crate::load(&crate::default_tokens_path()).unwrap();
        for theme in tokens.theme_ids() {
            let shadows = tokens.shadows(theme).unwrap();
            for level in ["shadow-card", "shadow-popover"] {
                let layers = shadow::parse(&shadows[level]).unwrap();
                let count = |kind: fn(&Layer) -> bool| layers.iter().filter(|l| kind(l)).count();
                let blurs = count(|l| matches!(l, Layer::Blur(_)));
                let rings = count(|l| matches!(l, Layer::Ring { .. }));
                let highlights = count(|l| matches!(l, Layer::Highlight { .. }));
                assert!(
                    blurs <= 2 && rings <= 1 && highlights <= 1,
                    "{theme} {level}: {blurs} blurs, {rings} rings, {highlights} highlights"
                );
            }
        }
    }
}
