//! Colors for designed HTML mail. A mapper lives for one document.
//! Role curves adapted from Dark Reader (Copyright (c) 2026 Dark Reader Ltd., MIT),
//! with Hyperbox's OKLCH poles, sRGB gamut and WCAG contrast rules.

use hyperbox_tokens::color::{Oklch, contrast, over};
use std::{borrow::Cow, collections::HashMap};

/// Text is solved to this ratio, above AAA's 7:1, because a stylesheet class can give the
/// text's cell a ground a little different from the one the text was solved against.
pub const TEXT_CONTRAST: f64 = 7.5;

#[derive(Clone, Copy, Debug)]
pub struct Poles {
    pub surface: Oklch,
    pub fg: Oklch,
    pub link: Oklch,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Role {
    Background,
    Text,
    Border,
}

pub struct MailTheme {
    pub poles: Poles,
    /// The colors being mapped are the page's own ground (the body, a full-width wrapper): white
    /// and the light greys around a mail's content become the card, so the mail joins the card
    /// instead of sitting in frames of its own (artboard ReadHtml, "match theme"). A block inside
    /// the content (a shaded tile, #eee and darker) keeps its shade.
    pub page: bool,
    /// The mail paints a ground of its own: a background that is not transparent and not the
    /// page's own white or light grey, or a background image. Without one, the mail was written
    /// for any page (a personal mail), and the reader shows it in the theme (`html::document`).
    pub painted: bool,
    mapped: HashMap<(Role, [u64; 4], bool), Oklch>,
    text_on_ground: HashMap<([u64; 4], [u64; 4]), Oklch>,
}

/// Paint a background onto the already resolved, opaque ancestor surface.
pub fn composite(color: Oklch, ground: Oklch) -> Oklch {
    if color.alpha == 1.0 {
        return color;
    }
    Oklch::from_srgb(over(color.srgb(), color.alpha, ground.srgb()))
}

fn channels(color: Oklch) -> [u64; 4] {
    [color.l, color.c, color.h, color.alpha].map(f64::to_bits)
}

/// A color as the mail's renderer reads it: `#rrggbb`, or `rgba()` when it is not opaque. The
/// renderer (litehtml, docs/adr/0022) does not parse `oklch()`.
pub(crate) fn legacy_css(color: Oklch) -> String {
    let [r, g, b] = color
        .srgb()
        .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    if color.alpha < 0.999 {
        format!("rgba({r},{g},{b},{:.3})", color.alpha.clamp(0.0, 1.0))
    } else {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

impl MailTheme {
    pub fn new(poles: Poles) -> Self {
        Self {
            poles,
            page: false,
            painted: false,
            mapped: HashMap::new(),
            text_on_ground: HashMap::new(),
        }
    }

    pub fn map(&mut self, color: Oklch, role: Role) -> Oklch {
        let page = self.page && role == Role::Background;
        let l = if color.l > 0.99999 { 1. } else { color.l };
        let neutral_page = page && neutral_background(color, l);
        let page_ground = neutral_page && l >= PAGE_GROUND;
        self.painted |= role == Role::Background && color.alpha > 0.0 && !page_ground;
        let key = (role, channels(color), page);
        if let Some(cached) = self.mapped.get(&key) {
            return *cached;
        }
        // In a dark reader, a dark design's black or charcoal page joins the card too.
        let mapped = if page_ground || (neutral_page && self.poles.dark && l <= DARK_PAGE_GROUND) {
            self.poles.surface.with_alpha(color.alpha)
        } else {
            self.poles.map(color, role)
        };
        // A document can choose a different color on every character.
        if self.mapped.len() < 4096 {
            self.mapped.insert(key, mapped);
        }
        mapped
    }

    /// Keep a passing color unchanged. For translucent text whose alpha precludes
    /// AAA even at white or black, preserve transparency and use the better endpoint.
    pub fn readable(&self, text: Oklch, ground: Oklch) -> Oklch {
        let ground = composite(ground, self.poles.surface).srgb();
        let ratio = |ink: Oklch| contrast(over(ink.srgb(), ink.alpha, ground), ground);
        if text.alpha == 0.0 || ratio(text) >= TEXT_CONTRAST {
            return text;
        }
        let black = Oklch::new(0., 0., text.h).with_alpha(text.alpha);
        let white = Oklch::new(1., 0., text.h).with_alpha(text.alpha);
        let best = if ratio(black) > ratio(white) {
            black
        } else {
            white
        };
        shift_lightness(text, best.l, TEXT_CONTRAST, ratio)
    }
}

/// Find the smallest lightness change that reaches `target`. Trim chroma only when
/// necessary to keep the result representable by the sRGB screen.
fn shift_lightness(color: Oklch, toward: f64, target: f64, ratio: impl Fn(Oklch) -> f64) -> Oklch {
    let at = |l| Oklch { l, ..color }.into_gamut();
    let (mut start, mut end) = (color.l, toward);
    if ratio(at(end)) >= target {
        for _ in 0..15 {
            let middle = (start + end) * 0.5;
            if ratio(at(middle)) >= target {
                end = middle;
            } else {
                start = middle;
            }
        }
    }
    at(end)
}

/// The lightness from which a neutral background can be the page's ground (#f2f2f2 and lighter).
const PAGE_GROUND: f64 = 0.955;

/// The lightness up to which a neutral background can be a dark page's ground in a dark reader
/// (#3a3a3a and darker).
const DARK_PAGE_GROUND: f64 = 0.36;

/// Greys, and the near-white blues mail uses as greys.
fn neutral_background(color: Oklch, l: f64) -> bool {
    color.c < 0.025 || (l > 0.80 && color.c < 0.055 && (205.0..285.0).contains(&color.h))
}

impl Poles {
    fn map(self, color: Oklch, role: Role) -> Oklch {
        let l = if color.l > 0.99999 { 1. } else { color.l };
        let neutral = match role {
            Role::Background => neutral_background(color, l),
            _ => l < 0.2 || color.c < 0.045,
        };
        let pole = match role {
            Role::Text => self.fg,
            Role::Background => self.surface,
            Role::Border if l < 0.5 => self.fg,
            Role::Border => self.surface,
        };
        let mut mapped = if neutral {
            pole.with_alpha(color.alpha)
        } else {
            color
        };
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        mapped.l = if !self.dark {
            mix(self.fg.l, self.surface.l, l)
        } else {
            match role {
                Role::Border => mix(0.5, 0.2, l),
                Role::Background if l < 0.5 => l * 0.8,
                Role::Background => {
                    let mut light = mix(0.4, self.surface.l, 2. * l - 1.);
                    // The sRGB yellow, green and cyan anchors in OKLCH are near 110, 142 and 195.
                    if !neutral {
                        mapped.h = match color.h {
                            h if (110.0..142.0).contains(&h) => mix(110., 134., (h - 110.) / 32.),
                            h if (142.0..195.0).contains(&h) => mix(152., 195., (h - 142.) / 53.),
                            h => h,
                        };
                        if (75.0..122.0).contains(&mapped.h) {
                            light *= 0.75;
                        }
                        // A pale, saturated mark (a highlighter) must stay visibly apart
                        // from the card, or the sender's emphasis disappears.
                        if l > 0.8 && color.c >= 0.05 {
                            light = light.max(self.surface.l + 0.12);
                            mapped.c = mapped.c.max(0.06);
                        }
                    }
                    light
                }
                Role::Text => {
                    if !neutral && (235.0..280.0).contains(&color.h) {
                        mapped.h = mix(235., 253., (color.h - 235.) / 45.);
                    }
                    // Dark ink (most body text) stays near fg, as plain mail does; only
                    // midtones fall toward the floor, where `readable` takes over.
                    let t = if l < 0.5 {
                        1. - (2. * l).powi(2)
                    } else {
                        2. * l - 1.
                    };
                    mix(0.62, self.fg.l, t)
                }
            }
        };
        mapped = mapped.into_gamut();
        if role == Role::Background {
            let rgb = mapped.srgb();
            // An sRGB midtone can fail AAA against *both* black and white. Move that
            // range to the accessible edge of the chosen scheme, keeping its hue.
            if contrast([0.; 3], rgb) < 7.01 && contrast([1.; 3], rgb) < 7.01 {
                let (toward, ink) = if self.dark {
                    (0., [1.; 3])
                } else {
                    (1., [0.; 3])
                };
                // Leave room for CSS rounding.
                mapped =
                    shift_lightness(mapped, toward, 7.01, |ground| contrast(ink, ground.srgb()));
            }
        }
        mapped
    }
}

/// Color of an HTML presentation attribute or CSS token. Legacy bare six-digit
/// hex belongs to HTML only; the CSS value scanner below requires its '#'.
pub fn parse_color(input: &str) -> Option<Oklch> {
    parse(input, true)
}

fn parse(input: &str, legacy_hex: bool) -> Option<Oklch> {
    let input = input.trim();
    if input.is_empty() || input.len() > 160 || !input.is_ascii() {
        return None;
    }
    let lower = input.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix('#') {
        return hex(digits);
    }
    if legacy_hex && lower.len() == 6 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return hex(&lower);
    }
    if let Some(value) = named(&lower) {
        return hex(value);
    }
    if lower == "transparent" {
        return Some(Oklch::new(0., 0., 0.).with_alpha(0.));
    }
    let (name, args) = lower.strip_suffix(')')?.split_once('(')?;
    let comma = args.contains(',');
    let (channels, alpha) = if comma {
        let mut parts = args.rsplitn(2, ',');
        if args.matches(',').count() == 3 {
            let a = parts.next()?;
            (parts.next()?, Some(a))
        } else {
            (args, None)
        }
    } else {
        args.split_once('/')
            .map_or((args, None), |(v, a)| (v, Some(a)))
    };
    let parts: Vec<_> = if comma {
        channels.split(',').map(str::trim).collect()
    } else {
        channels.split_ascii_whitespace().collect()
    };
    let [x, y, z] = parts.as_slice() else {
        return None;
    };
    let alpha = match alpha {
        Some(a) => component(a.trim(), 1.)?,
        None => 1.,
    };
    let rgb = match name {
        "rgb" | "rgba" => {
            if comma && [y, z].iter().any(|v| v.ends_with('%') != x.ends_with('%')) {
                return None;
            }
            [
                component(x, 255.)?,
                component(y, 255.)?,
                component(z, 255.)?,
            ]
        }
        "hsl" | "hsla" => {
            let h = angle(x)? / 30.;
            let s = percentage(y)?;
            let l = percentage(z)?;
            let a = s * l.min(1. - l);
            let channel = |offset: f64| {
                let k = (offset + h) % 12.;
                l - a * (k - 3.).min(9. - k).clamp(-1., 1.)
            };
            [channel(0.), channel(8.), channel(4.)]
        }
        "oklch" if !comma => {
            let l = component(x, 1.)?;
            let c = if y.ends_with('%') {
                percentage(y)? * 0.4
            } else {
                number(y)?.clamp(0., 0.5)
            };
            return Some(Oklch::new(l, c, angle(z)?).with_alpha(alpha));
        }
        _ => return None,
    };
    Some(Oklch::from_srgb(rgb).with_alpha(alpha))
}

fn number(s: &str) -> Option<f64> {
    let n: f64 = s.parse().ok()?;
    n.is_finite().then_some(n)
}

fn component(s: &str, scale: f64) -> Option<f64> {
    if s.ends_with('%') {
        percentage(s)
    } else {
        Some((number(s)? / scale).clamp(0., 1.))
    }
}

fn percentage(s: &str) -> Option<f64> {
    Some((number(s.strip_suffix('%')?)? / 100.).clamp(0., 1.))
}

fn angle(s: &str) -> Option<f64> {
    let (v, unit) = [
        ("grad", 0.9),
        ("deg", 1.),
        ("rad", 180. / std::f64::consts::PI),
        ("turn", 360.),
    ]
    .into_iter()
    .find_map(|(suffix, scale)| s.strip_suffix(suffix).map(|n| (n, scale)))
    .unwrap_or((s, 1.));
    // Reduce before scaling so even a finite, very large angle stays finite.
    Some((number(v)?.rem_euclid(360. / unit) * unit).rem_euclid(360.))
}

fn hex(s: &str) -> Option<Oklch> {
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut channels = [255u8; 4];
    match s.len() {
        3 | 4 => {
            for (channel, byte) in channels.iter_mut().zip(s.bytes()) {
                *channel = (char::from(byte).to_digit(16)? * 17) as u8;
            }
        }
        6 | 8 => {
            for (channel, pair) in channels.iter_mut().zip(s.as_bytes().as_chunks::<2>().0) {
                *channel = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
            }
        }
        _ => return None,
    }
    let [r, g, b, a] = channels.map(|n| f64::from(n) / 255.);
    Some(Oklch::from_srgb([r, g, b]).with_alpha(a))
}

fn role_for(property: &str) -> Option<Role> {
    let p = property.trim().to_ascii_lowercase();
    if p.starts_with("--") {
        return None;
    }
    if p.contains("background") || matches!(p.as_str(), "box-shadow" | "text-shadow") {
        Some(Role::Background)
    } else if p.starts_with("border") || p.starts_with("outline") {
        Some(Role::Border)
    } else if p.contains("color") || matches!(p.as_str(), "fill" | "stroke") {
        Some(Role::Text)
    } else {
        None
    }
}

impl MailTheme {
    pub fn css_value(&mut self, property: &str, value: &str) -> Option<String> {
        self.css_value_on(property, value, self.poles.surface)
    }

    /// A valid declaration value alone: accept no statement, markup or escape
    /// delimiters from mail. Leave unknown functions, quoted URL data and variables
    /// intact for the caller. A replacement never contains a declaration separator.
    pub fn css_value_on(&mut self, property: &str, value: &str, ground: Oklch) -> Option<String> {
        let role = role_for(property)?;
        let value = declaration_value(value)?;
        let mut result = String::new();
        let mut copied = 0;
        scan_colors(&value, |start, end, color, gradient| {
            let role = if gradient { Role::Background } else { role };
            let mapped = self.map(color, role);
            let color = if role == Role::Text {
                let key = (channels(mapped), channels(ground));
                if let Some(cached) = self.text_on_ground.get(&key) {
                    *cached
                } else {
                    let fixed = self.readable(mapped, ground);
                    if self.text_on_ground.len() < 4096 {
                        self.text_on_ground.insert(key, fixed);
                    }
                    fixed
                }
            } else {
                mapped
            };
            result.push_str(&value[copied..start]);
            result.push_str(&legacy_css(color));
            copied = end;
        })?;
        if copied == 0 {
            return None;
        }
        result.push_str(&value[copied..]);
        Some(result)
    }

    /// Solid color beneath images/gradient stops in a background shorthand.
    pub fn background(&mut self, property: &str, value: &str) -> Option<Oklch> {
        solid_background(property, value).map(|c| self.map(c, Role::Background))
    }
}

/// The solid color of a background declaration as written, beneath its images and gradients.
pub fn solid_background(property: &str, value: &str) -> Option<Oklch> {
    if !matches!(
        property.trim().to_ascii_lowercase().as_str(),
        "background" | "background-color"
    ) {
        return None;
    }
    let mut result = None;
    let value = declaration_value(value)?;
    scan_colors(&value, |_, _, c, gradient| {
        if !gradient {
            result = Some(c);
        }
    })?;
    result
}

/// Strip optional CSS URL quotes only when the same URL can be written unquoted.
/// Other strings are opaque; leave their entire declaration to the sanitizer.
fn declaration_value(value: &str) -> Option<Cow<'_, str>> {
    let bytes = value.as_bytes();
    if bytes.len() > 65_536
        || bytes.iter().any(|b| {
            matches!(b, b';' | b'{' | b'}' | b'<' | b'>' | b'\\')
                || (b.is_ascii_control() && !b.is_ascii_whitespace())
        })
    {
        return None;
    }
    let quotes = ['\'', '"'];
    if !value.contains(quotes) {
        return Some(Cow::Borrowed(value));
    }
    let mut rest = value;
    let mut clean = String::with_capacity(value.len());
    while let Some(start) = rest.find(quotes) {
        let before = &rest[..start];
        let function = before.trim_end().strip_suffix('(')?;
        let name = function
            .rsplit(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
            .next()?;
        if !name.eq_ignore_ascii_case("url") {
            return None;
        }
        let quote = rest.as_bytes()[start] as char;
        let (url, after) = rest[start + 1..].split_once(quote)?;
        if url
            .bytes()
            .any(|b| !b.is_ascii_graphic() || matches!(b, b'(' | b')' | b'\'' | b'"'))
            || !after.trim_start().starts_with(')')
        {
            return None;
        }
        clean.push_str(before);
        clean.push_str(url);
        rest = after;
    }
    clean.push_str(rest);
    Some(Cow::Owned(clean))
}

fn ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || !b.is_ascii()
}

/// Walk CSS tokens once. Gradient arguments contain colors. An opaque function
/// such as url(), var() or calc() is one token, even when it contains parentheses.
fn scan_colors(value: &str, mut visit: impl FnMut(usize, usize, Oklch, bool)) -> Option<()> {
    let bytes = value.as_bytes();
    let mut i = 0;
    let mut gradients = 0usize;
    while i < bytes.len() {
        if bytes[i..].starts_with(b"/*") {
            i += value[i + 2..].find("*/")? + 4;
            continue;
        }
        let start = i;
        if bytes[i] == b')' {
            gradients = gradients.checked_sub(1)?;
            i += 1;
            continue;
        }
        if bytes[i] == b'#' {
            i += 1;
        } else if !ident_byte(bytes[i]) {
            if bytes[i] == b'(' {
                return None;
            }
            i += 1;
            continue;
        }
        while i < bytes.len() && ident_byte(bytes[i]) {
            i += 1;
        }
        let token = &value[start..i];
        if bytes.get(i) == Some(&b'(') {
            let name = token.to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "linear-gradient"
                    | "radial-gradient"
                    | "conic-gradient"
                    | "repeating-linear-gradient"
                    | "repeating-radial-gradient"
                    | "repeating-conic-gradient"
            ) {
                gradients += 1;
                i += 1;
                continue;
            }
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    b'/' if bytes[i..].starts_with(b"/*") => {
                        i += value[i + 2..].find("*/")? + 4;
                        continue;
                    }
                    _ => {}
                }
                i += 1;
            }
            if depth != 0 {
                return None;
            }
            if !matches!(name.as_str(), "rgb" | "rgba" | "hsl" | "hsla" | "oklch") {
                continue;
            }
        }
        if !token.eq_ignore_ascii_case("transparent")
            && let Some(color) = parse(&value[start..i], false)
        {
            visit(start, i, color, gradients != 0);
        }
    }
    (gradients == 0).then_some(())
}

// The named colors from CSS Color 4, section 6.1, including spelling aliases.
fn named(name: &str) -> Option<&'static str> {
    Some(match name {
        "aliceblue" => "f0f8ff",
        "antiquewhite" => "faebd7",
        "aqua" => "00ffff",
        "aquamarine" => "7fffd4",
        "azure" => "f0ffff",
        "beige" => "f5f5dc",
        "bisque" => "ffe4c4",
        "black" => "000000",
        "blanchedalmond" => "ffebcd",
        "blue" => "0000ff",
        "blueviolet" => "8a2be2",
        "brown" => "a52a2a",
        "burlywood" => "deb887",
        "cadetblue" => "5f9ea0",
        "chartreuse" => "7fff00",
        "chocolate" => "d2691e",
        "coral" => "ff7f50",
        "cornflowerblue" => "6495ed",
        "cornsilk" => "fff8dc",
        "crimson" => "dc143c",
        "cyan" => "00ffff",
        "darkblue" => "00008b",
        "darkcyan" => "008b8b",
        "darkgoldenrod" => "b8860b",
        "darkgray" => "a9a9a9",
        "darkgreen" => "006400",
        "darkgrey" => "a9a9a9",
        "darkkhaki" => "bdb76b",
        "darkmagenta" => "8b008b",
        "darkolivegreen" => "556b2f",
        "darkorange" => "ff8c00",
        "darkorchid" => "9932cc",
        "darkred" => "8b0000",
        "darksalmon" => "e9967a",
        "darkseagreen" => "8fbc8f",
        "darkslateblue" => "483d8b",
        "darkslategray" => "2f4f4f",
        "darkslategrey" => "2f4f4f",
        "darkturquoise" => "00ced1",
        "darkviolet" => "9400d3",
        "deeppink" => "ff1493",
        "deepskyblue" => "00bfff",
        "dimgray" => "696969",
        "dimgrey" => "696969",
        "dodgerblue" => "1e90ff",
        "firebrick" => "b22222",
        "floralwhite" => "fffaf0",
        "forestgreen" => "228b22",
        "fuchsia" => "ff00ff",
        "gainsboro" => "dcdcdc",
        "ghostwhite" => "f8f8ff",
        "gold" => "ffd700",
        "goldenrod" => "daa520",
        "gray" => "808080",
        "green" => "008000",
        "greenyellow" => "adff2f",
        "grey" => "808080",
        "honeydew" => "f0fff0",
        "hotpink" => "ff69b4",
        "indianred" => "cd5c5c",
        "indigo" => "4b0082",
        "ivory" => "fffff0",
        "khaki" => "f0e68c",
        "lavender" => "e6e6fa",
        "lavenderblush" => "fff0f5",
        "lawngreen" => "7cfc00",
        "lemonchiffon" => "fffacd",
        "lightblue" => "add8e6",
        "lightcoral" => "f08080",
        "lightcyan" => "e0ffff",
        "lightgoldenrodyellow" => "fafad2",
        "lightgray" => "d3d3d3",
        "lightgreen" => "90ee90",
        "lightgrey" => "d3d3d3",
        "lightpink" => "ffb6c1",
        "lightsalmon" => "ffa07a",
        "lightseagreen" => "20b2aa",
        "lightskyblue" => "87cefa",
        "lightslategray" => "778899",
        "lightslategrey" => "778899",
        "lightsteelblue" => "b0c4de",
        "lightyellow" => "ffffe0",
        "lime" => "00ff00",
        "limegreen" => "32cd32",
        "linen" => "faf0e6",
        "magenta" => "ff00ff",
        "maroon" => "800000",
        "mediumaquamarine" => "66cdaa",
        "mediumblue" => "0000cd",
        "mediumorchid" => "ba55d3",
        "mediumpurple" => "9370db",
        "mediumseagreen" => "3cb371",
        "mediumslateblue" => "7b68ee",
        "mediumspringgreen" => "00fa9a",
        "mediumturquoise" => "48d1cc",
        "mediumvioletred" => "c71585",
        "midnightblue" => "191970",
        "mintcream" => "f5fffa",
        "mistyrose" => "ffe4e1",
        "moccasin" => "ffe4b5",
        "navajowhite" => "ffdead",
        "navy" => "000080",
        "oldlace" => "fdf5e6",
        "olive" => "808000",
        "olivedrab" => "6b8e23",
        "orange" => "ffa500",
        "orangered" => "ff4500",
        "orchid" => "da70d6",
        "palegoldenrod" => "eee8aa",
        "palegreen" => "98fb98",
        "paleturquoise" => "afeeee",
        "palevioletred" => "db7093",
        "papayawhip" => "ffefd5",
        "peachpuff" => "ffdab9",
        "peru" => "cd853f",
        "pink" => "ffc0cb",
        "plum" => "dda0dd",
        "powderblue" => "b0e0e6",
        "purple" => "800080",
        "rebeccapurple" => "663399",
        "red" => "ff0000",
        "rosybrown" => "bc8f8f",
        "royalblue" => "4169e1",
        "saddlebrown" => "8b4513",
        "salmon" => "fa8072",
        "sandybrown" => "f4a460",
        "seagreen" => "2e8b57",
        "seashell" => "fff5ee",
        "sienna" => "a0522d",
        "silver" => "c0c0c0",
        "skyblue" => "87ceeb",
        "slateblue" => "6a5acd",
        "slategray" => "708090",
        "slategrey" => "708090",
        "snow" => "fffafa",
        "springgreen" => "00ff7f",
        "steelblue" => "4682b4",
        "tan" => "d2b48c",
        "teal" => "008080",
        "thistle" => "d8bfd8",
        "tomato" => "ff6347",
        "turquoise" => "40e0d0",
        "violet" => "ee82ee",
        "wheat" => "f5deb3",
        "white" => "ffffff",
        "whitesmoke" => "f5f5f5",
        "yellow" => "ffff00",
        "yellowgreen" => "9acd32",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn themes() -> Vec<MailTheme> {
        let tokens: hyperbox_tokens::Tokens =
            serde_json::from_str(include_str!("../../tokens/data/tokens.json")).unwrap();
        tokens
            .theme_ids()
            .map(|id| {
                let colors = tokens.colors(id).unwrap();
                let get = |name: &str| Oklch::parse(&colors[name]).unwrap();
                MailTheme::new(Poles {
                    surface: get("surface-card"),
                    fg: get("fg"),
                    link: get("accent"),
                    dark: id.ends_with("dark"),
                })
            })
            .collect()
    }

    fn color(s: &str) -> Oklch {
        parse_color(s).unwrap()
    }

    #[test]
    fn poles_shading_and_brands() {
        let mut t = themes().remove(0);
        assert_eq!(
            t.map(color("white"), Role::Background).to_string(),
            t.poles.surface.to_string()
        );
        assert_eq!(
            t.map(color("black"), Role::Text).to_string(),
            t.poles.fg.to_string()
        );
        let surface = t.poles.surface;
        let card = t.map(color("#eeeeee"), Role::Background);
        let mid = t.map(color("#999999"), Role::Background);
        assert!(surface.l < card.l && card.l < mid.l);
        let red = color("#d72827");
        let brand = t.map(red, Role::Background);
        assert_eq!(brand.h, red.h);
        assert!(brand.c > 0.07);
        let link = t.map(color("#0040ff"), Role::Text);
        let ink = t.readable(link, surface);
        assert!(ink.l > 0.65 && ink.h < color("#0040ff").h && ink.c > 0.06);
        let muted = t.map(color("#888"), Role::Text);
        let muted = t.readable(muted, surface);
        assert!(muted.l < t.poles.fg.l && contrast(muted.srgb(), surface.srgb()) >= 7.0);
        assert_eq!(t.map(red.with_alpha(0.25), Role::Border).alpha, 0.25);
    }

    #[test]
    fn page_grounds_join_the_card_and_shaded_blocks_stay_apart() {
        for mut t in themes() {
            let surface = t.poles.surface.to_string();
            t.page = true;
            for page in [
                "white", "#fafafa", "#f6f6f6", "#f4f4f5", "#f2f2f2", "#f4f7fb",
            ] {
                assert_eq!(
                    t.map(color(page), Role::Background).to_string(),
                    surface,
                    "{page}"
                );
            }
            let half = t.map(color("#f4f4f5").with_alpha(0.5), Role::Background);
            assert_eq!(half.alpha, 0.5);
            for block in ["#eeeeee", "#e5e7eb", "#fff3ab", "#5e6ad2"] {
                assert_ne!(
                    t.map(color(block), Role::Background).to_string(),
                    surface,
                    "{block}"
                );
            }
            // A dark design's page joins the dark card, and still counts as its own ground.
            t.painted = false;
            for page in ["black", "#121212", "#1f1f1f", "#333333"] {
                let mapped = t.map(color(page), Role::Background).to_string();
                assert_eq!(mapped == surface, t.poles.dark, "{page}");
            }
            assert!(t.painted);
            assert_ne!(
                t.map(color("#0b1b33"), Role::Background).to_string(),
                surface
            );
            // Inside the content the same greys stay apart from the card (the cache keeps both).
            t.page = false;
            for block in ["#f4f4f5", "#121212"] {
                assert_ne!(t.map(color(block), Role::Background).to_string(), surface);
            }
        }
    }

    #[test]
    fn readable_in_four_themes_and_over_nested_backgrounds() {
        for mut t in themes() {
            for bg in ["white", "gray", "blue", "#c43", "#f8d", "black"] {
                let ground = t.map(color(bg), Role::Background);
                let child = composite(t.map(color("#8888"), Role::Background), ground);
                let raw = t.map(color("#7b838f"), Role::Text);
                assert!(
                    contrast(
                        color(&t.readable(raw, ground).to_string()).srgb(),
                        ground.srgb()
                    ) >= 7.0,
                    "{bg}"
                );
                for b in [ground, child, t.poles.surface] {
                    let fixed = t.readable(raw, b);
                    let best_possible =
                        contrast([1.; 3], b.srgb()).max(contrast([0.; 3], b.srgb()));
                    let actual = contrast(color(&fixed.to_string()).srgb(), b.srgb());
                    assert!(
                        actual >= 7.0 || (actual - best_possible).abs() < 0.003,
                        "{bg} on {b} gave {actual}"
                    );
                }
            }
            assert_eq!(t.readable(t.poles.fg, t.poles.surface), t.poles.fg);
            let translucent = color("rgba(123,123,123,.15)");
            assert_eq!(
                t.readable(translucent, t.poles.surface).alpha,
                translucent.alpha
            );
        }
    }

    #[test]
    fn dark_marks_stay_visible_and_dark_ink_stays_near_fg() {
        let ratio = |a: Oklch, b: Oklch| contrast(a.srgb(), b.srgb());
        for mut t in themes().into_iter().filter(|t| t.poles.dark) {
            let surface = t.poles.surface;
            // A sender's highlighter mark.
            let mark = t.map(color("#fff3ab"), Role::Background);
            assert!(ratio(mark, surface) >= 1.4, "{mark} on {surface}");
            let ink = t.map(color("#222"), Role::Text);
            let ink = t.readable(ink, mark);
            assert!(ratio(ink, mark) >= 7.0, "{ink} on {mark}");
            // Body text in the usual dark greys reads like plain mail, not at the AAA floor.
            for (text, least) in [("#000", 15.), ("#222", 11.5), ("#333", 9.5)] {
                let ink = t.map(color(text), Role::Text);
                assert!(ratio(ink, surface) >= least, "{text}: {ink}");
            }
            for grey in 0..16 {
                let ink = t.map(color(&format!("#{grey:x}{grey:x}{grey:x}")), Role::Text);
                let ink = t.readable(ink, surface);
                assert!(ratio(ink, surface) >= 7.0, "{grey}: {ink}");
            }
        }
    }

    #[test]
    fn text_solved_on_its_parent_keeps_aaa_on_a_class_cell() {
        for mut t in themes() {
            let surface = t.poles.surface;
            // A stylesheet class can paint the cell; the text was solved on the parent. A dark
            // theme maps these cells near the card; a light one keeps them, so only near-white
            // cells fit in the margin there.
            let cells: &[&str] = if t.poles.dark {
                &["#e8e8e8", "#eeeeee", "#f4f4f4", "#fafafa"]
            } else {
                &["#f7f7f7", "#fafafa"]
            };
            for cell in cells {
                let ground = t.map(color(cell), Role::Background);
                for text in ["#555", "#666", "#707070", "#777", "#7b838f", "#888", "#999"] {
                    let ink = t.map(color(text), Role::Text);
                    let ink = t.readable(ink, surface);
                    let actual = contrast(ink.srgb(), ground.srgb());
                    assert!(actual >= 7.0, "{text} on {cell}: {actual}");
                }
            }
        }
    }

    #[test]
    fn color_syntax_and_alpha() {
        for (s, reference) in [
            ("Cyan", "#00ffff"),
            ("aqua", "#0ff"),
            ("rebeccapurple", "#663399"),
            (" LightGoldenRodYellow ", "#fafad2"),
            ("ffffff", "#fff"),
            ("#abc8", "#aabbcc88"),
            ("RGB(100% 0% 50% / 20%)", "#ff008033"),
            ("rgba(255,0,128,0.2)", "#ff008033"),
            ("hsl(-120deg 100% 50%)", "#00f"),
            ("hsla(0.5turn,100%,50%,40%)", "#00ffff66"),
            ("hsl(200grad 100% 50%)", "#0ff"),
            ("hsl(3.141592653589793rad 100% 50%)", "#0ff"),
        ] {
            assert_eq!(
                color(s).to_rgba().to_u8(),
                color(reference).to_rgba().to_u8(),
                "{s}"
            );
        }
        for invalid in [
            "#12345",
            "#１２３",
            "rgb(",
            "rgb(2 2 2 2)",
            "hsl(1e999 100% 30%)",
            "oklch(nan 1 30)",
            "rgba(10, 20, 30 / .2)",
            "var(--color)",
            "blueé",
        ] {
            assert!(parse_color(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn declaration_roles_and_opaque_functions() {
        let mut t = themes().remove(0);
        let bg = legacy_css(t.map(color("red"), Role::Background));
        let border = legacy_css(t.map(color("red"), Role::Border));
        let shadow = t
            .css_value("box-shadow", "1px 0 red, inset 0 0 #fff")
            .unwrap();
        assert!(shadow.starts_with(&format!("1px 0 {bg}, inset")));
        assert_eq!(
            t.css_value("outline", "1px solid red"),
            Some(format!("1px solid {border}"))
        );
        assert_eq!(
            t.css_value("background", r#"url("https://a.example/red.png") red"#),
            Some(format!("url(https://a.example/red.png) {bg}"))
        );
        let mixed = "linear-gradient(red, var(--blue, #fff)), url(icon-red.svg) white";
        let value = t.css_value("background", mixed).unwrap();
        assert!(value.contains(&format!(
            "linear-gradient({bg}, var(--blue, #fff)), url(icon-red.svg)"
        )));
        assert_eq!(
            t.background("background", mixed),
            Some(t.map(color("white"), Role::Background))
        );
        assert!(
            t.background("background", "linear-gradient(#223,#113)")
                .is_none()
        );
        for (p, v) in [
            ("font-family", "red"),
            ("color", "none"),
            ("fill", "currentColor"),
            ("background", "transparent"),
            ("border", "inherit"),
            ("color", "var(--red, #fac)"),
            ("--my-color", "red"),
            ("background", "url(#f00)"),
        ] {
            assert_eq!(t.css_value(p, v), None, "{p}: {v}");
        }
    }

    #[test]
    fn broken_declarations_never_introduce_delimiters_or_panic() {
        let mut t = themes().remove(0);
        let inputs = [
            "red;x",
            "red}",
            "rgb(",
            "hsl(1e999, 100%, 2%)",
            "#12345",
            "red</style>",
            "a水#444",
            "αred",
            "(((",
            "red /*",
            "linear-gradient(red",
            "'red'",
            "red\\",
            "red\0",
        ];
        let bad = |s: &str| s.contains([';', '{', '}', '<', '>', '\'', '"', '\\']);
        let safe = |result: Option<String>| assert!(result.is_none_or(|s| !bad(&s)));
        for s in inputs {
            safe(t.css_value("background", s));
        }
        safe(t.css_value("background", &"red ".repeat(50_000)));
        let mut seed = 87u32;
        for _ in 0..2000 {
            let mut v = String::from("red ");
            for _ in 0..10 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                v.push(char::from_u32((seed >> 18) % 300).unwrap());
            }
            safe(t.css_value("color", &v));
        }
    }
}
