//! Apply the reader palette before Chromium sees a designed message. HTML attribute
//! values stay in the HTML tokenizer and only CSS declaration values go to the color mapper.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use hyperbox_tokens::color::{Oklch, contrast};
use lol_html::html_content::{ContentType, Element};
use lol_html::{RewriteStrSettings, element, rewrite_str, text};

use crate::mail_theme::{
    MailTheme, Poles, Role, TEXT_CONTRAST, composite, parse_color, solid_background,
};

pub(super) enum Page {
    Original,
    /// The mail with its colors mapped to the theme. `painted`: it paints a ground of its own
    /// (`MailTheme::painted`), so it has a design to show as sent. `grounds`: active authored
    /// dark and light backgrounds as written. `ink`: non-link text colors that the mail's
    /// elements set, as written.
    Themed {
        html: String,
        painted: bool,
        grounds: Grounds,
        ink: Ink,
    },
}

/// How many authored backgrounds are dark and how many are light.
#[derive(Clone, Copy, Default)]
pub(super) struct Grounds {
    dark: usize,
    light: usize,
}

impl Grounds {
    fn with(mut self, color: Oklch) -> Self {
        if color.alpha > 0.0 {
            if color.l < 0.5 {
                self.dark += 1;
            } else {
                self.light += 1;
            }
        }
        self
    }

    fn any(self) -> bool {
        self.dark + self.light > 0
    }

    fn is_dark(self) -> bool {
        self.dark > self.light
    }
}

/// The mail with its `prefers-color-scheme` queries pinned to the reader's scheme. `own`: the
/// mail names a dark scheme of its own (a `color-scheme` meta or a screen-compatible dark query).
/// `dark_rule_grounds` counts the backgrounds its active dark rules paint in a dark reader.
pub(super) struct Pinned {
    pub html: String,
    pub own: bool,
    dark_rule_grounds: Grounds,
}

impl Pinned {
    /// In a dark reader, the mail's own scheme draws it dark, so it already reads in the theme.
    /// Many mails name a dark scheme only to keep their white grounds (so that no client inverts
    /// their pictures): those are light. The grounds its active dark rules paint decide first;
    /// with none, the mail's own active backgrounds decide; with no backgrounds at all, its
    /// non-link text colors decide.
    pub fn dark_design(&self, page: &Page) -> bool {
        if !self.own {
            return false;
        }
        if self.dark_rule_grounds.any() {
            return self.dark_rule_grounds.is_dark();
        }
        let Page::Themed { grounds, ink, .. } = page else {
            return false;
        };
        if grounds.any() {
            return grounds.is_dark();
        }
        ink.light > ink.dark
    }
}

/// How many non-link text colors a mail's elements set (style and presentation attributes) are
/// light, and how many dark.
#[derive(Clone, Copy, Default)]
pub(super) struct Ink {
    light: usize,
    dark: usize,
}

impl Ink {
    /// Body text on a dark page is near white, on a light page near black; an accent in between
    /// says neither.
    fn with(mut self, color: Oklch) -> Self {
        if color.alpha > 0.0 && color.l >= 0.75 {
            self.light += 1;
        } else if color.alpha > 0.0 && color.l < 0.45 {
            self.dark += 1;
        }
        self
    }
}

/// What pinning reads of the mail's own scheme.
#[derive(Default)]
struct Scheme {
    own: Cell<bool>,
    dark_rule_grounds: Cell<Grounds>,
}

impl Scheme {
    /// A declaration that applies in the reader's dark scheme inside an active dark query.
    fn dark_rule(&self, raw: &str) {
        let Some((name, value, ..)) = fields(raw) else {
            return;
        };
        if let Some(color) = solid_background(name, value) {
            self.dark_rule_grounds
                .set(self.dark_rule_grounds.get().with(color));
        }
    }
}

/// Map the mail's colors to the theme. Run it on the pinned mail ([`pin_scheme`]): a mail with
/// its own dark scheme is mapped as its dark rules draw it, so a dark design stays dark and a
/// "dark" scheme that keeps white grounds (to stop a client's inversion) joins the card.
pub(super) fn page(html: &str, look: &str) -> Page {
    let property = |name| {
        look.split(';')
            .filter_map(|p| p.split_once(':'))
            .find_map(|(key, value)| (key.trim() == name).then(|| value.trim()))
    };
    let (Some(surface), Some(fg), Some(link)) = (
        property("--hb-surface").and_then(parse_color),
        property("--hb-fg").and_then(parse_color),
        property("--hb-link").and_then(parse_color),
    ) else {
        return Page::Original;
    };
    let palette = RefCell::new(MailTheme::new(Poles {
        surface,
        fg,
        link,
        dark: property("--hb-scheme") == Some("dark"),
    }));
    let ground = Rc::new(Cell::new(surface));
    // Still at the page's level: every element above that painted a background was a page
    // wrapper (MailTheme::page).
    let page_level = Rc::new(Cell::new(true));
    let mut style_text = String::new();
    let html_style = Cell::new(false);
    let grounds = Cell::new(Grounds::default());
    let ink = Cell::new(Ink::default());
    let result = rewrite_str(
        html,
        RewriteStrSettings {
            element_content_handlers: vec![
                element!("*", |el| {
                    let name = el.tag_name();
                    let html = el.namespace_uri() == "http://www.w3.org/1999/xhtml";
                    if name == "style" {
                        html_style.set(html);
                    }
                    if !html || name == "img" {
                        return Ok(());
                    }
                    attributes(
                        el,
                        &mut palette.borrow_mut(),
                        &ground,
                        &page_level,
                        &grounds,
                        &ink,
                    )
                }),
                text!("style", |chunk| {
                    if !html_style.get() {
                        return Ok(());
                    }
                    style_text.push_str(chunk.as_str());
                    if !chunk.last_in_text_node() {
                        chunk.set_str(String::new());
                        return Ok(());
                    }
                    let css = std::mem::take(&mut style_text);
                    let mut mapped = String::with_capacity(css.len());
                    rewrite_css(
                        &css,
                        &mut palette.borrow_mut(),
                        ground.get(),
                        true,
                        &grounds,
                        0,
                        &mut mapped,
                    );
                    // CSS in a style element is raw HTML text. Never synthesize a closing tag.
                    if mapped
                        .as_bytes()
                        .windows(7)
                        .any(|w| w.eq_ignore_ascii_case(b"</style"))
                    {
                        chunk.set_str(css);
                    } else {
                        chunk.set_str(mapped);
                    }
                    Ok(())
                }),
            ],
            ..RewriteStrSettings::default()
        },
    );
    let painted = palette.borrow().painted;
    result.map_or(Page::Original, |html| Page::Themed {
        html,
        painted,
        grounds: grounds.get(),
        ink: ink.get(),
    })
}

/// The reader's scheme is dark (`--hb-scheme` in `look`).
pub(super) fn dark_look(look: &str) -> bool {
    look.split(';')
        .filter_map(|p| p.split_once(':'))
        .any(|(key, value)| key.trim() == "--hb-scheme" && value.trim() == "dark")
}

/// The reader's scheme written into the mail's `prefers-color-scheme` queries (litehtml knows
/// no such feature, and a web view asked the desktop): `(min-width:0px)` for a match,
/// `(min-width:99999px)` for the other. Keep every other authored feature, breakpoint and color.
pub(super) fn pin_scheme(html: &str, dark: bool) -> Option<Pinned> {
    let mut css = String::new();
    let html_style = Cell::new(false);
    // Whether the style element's own media attribute can match, and whether it targets dark.
    let sheet_reachable = Cell::new(true);
    let sheet_in_dark = Cell::new(false);
    let scheme = Scheme::default();
    let own = &scheme.own;
    let html = rewrite_str(
        html,
        RewriteStrSettings {
            element_content_handlers: vec![
                element!("meta", |el| {
                    if el
                        .get_attribute("name")
                        .is_some_and(|n| n.trim().eq_ignore_ascii_case("color-scheme"))
                        && el.get_attribute("content").is_some_and(|v| {
                            v.split_ascii_whitespace()
                                .any(|s| s.eq_ignore_ascii_case("dark"))
                        })
                    {
                        own.set(true);
                    }
                    Ok(())
                }),
                element!("style", |el| {
                    let html = el.namespace_uri() == "http://www.w3.org/1999/xhtml";
                    html_style.set(html);
                    sheet_reachable.set(true);
                    sheet_in_dark.set(false);
                    // litehtml reads no `media` attribute on a style element: its sheet goes
                    // inside an `@media` block of the same query.
                    if html && let Some(media) = el.get_attribute("media") {
                        let eval = eval_media_query(&media, dark);
                        if eval.declares_dark {
                            own.set(true);
                        }
                        sheet_reachable.set(eval.possible);
                        sheet_in_dark.set(eval.possible && eval.targets_dark);
                        el.remove_attribute("media");
                        el.prepend(
                            &format!("@media {}{{", pin_query(&media, dark)),
                            ContentType::Text,
                        );
                        el.append("}", ContentType::Text);
                    }
                    Ok(())
                }),
                text!("style", |chunk| {
                    if !html_style.get() {
                        return Ok(());
                    }
                    css.push_str(chunk.as_str());
                    if chunk.last_in_text_node() {
                        let mut result = String::with_capacity(css.len());
                        pin_stylesheet(
                            &css,
                            dark,
                            sheet_reachable.get(),
                            sheet_in_dark.get(),
                            &scheme,
                            0,
                            &mut result,
                        );
                        chunk.set_str(result);
                        css.clear();
                    } else {
                        chunk.set_str(String::new());
                    }
                    Ok(())
                }),
            ],
            ..Default::default()
        },
    )
    .ok()?;
    Some(Pinned {
        html,
        own: scheme.own.get(),
        dark_rule_grounds: scheme.dark_rule_grounds.get(),
    })
}

/// `reachable`: enclosing `@media` queries can match on screen in this scheme.
/// `in_dark`: inside a reachable dark-scheme query.
fn pin_stylesheet(
    css: &str,
    dark: bool,
    reachable: bool,
    in_dark: bool,
    scheme: &Scheme,
    depth: usize,
    out: &mut String,
) {
    if depth >= 24 {
        out.push_str(css);
        return;
    }
    for part in parts(css) {
        match part {
            Part::Declaration(raw) => {
                if reachable && in_dark {
                    scheme.dark_rule(raw);
                }
                out.push_str(raw);
            }
            Part::Block {
                prelude,
                body,
                closed,
                ..
            } => {
                let (next_reachable, next_in_dark) = if let Some(media) = media_prelude(prelude) {
                    let eval = eval_media_query(media, dark);
                    if eval.declares_dark {
                        scheme.own.set(true);
                    }
                    let next_reachable = reachable && eval.possible;
                    let next_in_dark = next_reachable && (in_dark || eval.targets_dark);
                    out.push_str(&pin_query(prelude, dark));
                    (next_reachable, next_in_dark)
                } else {
                    out.push_str(prelude);
                    (reachable, in_dark)
                };
                out.push('{');
                pin_stylesheet(
                    body,
                    dark,
                    next_reachable,
                    next_in_dark,
                    scheme,
                    depth + 1,
                    out,
                );
                if closed {
                    out.push('}');
                }
            }
        }
    }
}

fn media_prelude(prelude: &str) -> Option<&str> {
    let rule = skip_comments(prelude);
    rule.get(..6).filter(|s| s.eq_ignore_ascii_case("@media"))?;
    let rest = &rule[6..];
    if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    Some(rest)
}

fn scheme_features(media: &str, mut found: impl FnMut(usize, usize, bool)) {
    let b = media.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if let Some(next) = skip_literal(b, i) {
            i = next;
            continue;
        }
        let start = i;
        i += 1;
        if b[start] != b'(' {
            continue;
        }
        let name = skip_comments(&media[i..]);
        if !name
            .get(..20)
            .is_some_and(|n| n.eq_ignore_ascii_case("prefers-color-scheme"))
        {
            continue;
        }
        let Some(value) = skip_comments(&name[20..]).strip_prefix(':') else {
            continue;
        };
        let value = skip_comments(value);
        let dark = value
            .get(..4)
            .is_some_and(|v| v.eq_ignore_ascii_case("dark"));
        let len = if dark {
            4
        } else if value
            .get(..5)
            .is_some_and(|v| v.eq_ignore_ascii_case("light"))
        {
            5
        } else {
            continue;
        };
        let rest = skip_comments(&value[len..]);
        if let Some(after) = rest.strip_prefix(')') {
            i = media.len() - after.len();
            found(start, i, dark);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct MediaEval {
    /// At least one branch can match on a screen in the reader's scheme.
    possible: bool,
    /// At least one matching branch specifically targets dark mode.
    targets_dark: bool,
    /// At least one screen-compatible branch declares a dark-mode query.
    declares_dark: bool,
}

/// Split a CSS media query list on top-level commas (outside parentheses, strings, and comments).
fn media_branches(media: &str) -> Vec<&str> {
    let b = media.as_bytes();
    let mut out = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        if let Some(next) = skip_literal(b, i) {
            i = next;
            continue;
        }
        match b[i] {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(&media[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&media[start..]);
    out
}

/// Take the next ASCII identifier token after comments and whitespace.
fn take_ident(s: &str) -> Option<(&str, &str)> {
    let s = skip_comments(s);
    let end = s
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
        .count();
    (end > 0).then(|| s.split_at(end))
}

/// Whether `branch` contains a pinned-false sentinel `(min-width:99999px)`.
fn has_pinned_false(branch: &str) -> bool {
    let b = branch.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if let Some(next) = skip_literal(b, i) {
            i = next;
            continue;
        }
        if b[i] == b'(' && branch[i..].starts_with("(min-width:99999px)") {
            return true;
        }
        i += 1;
    }
    false
}

/// Evaluate a CSS media query list for screen rendering in `dark` mode.
fn eval_media_query(media: &str, dark: bool) -> MediaEval {
    let mut eval = MediaEval::default();
    for branch in media_branches(media) {
        let mut rest = skip_comments(branch);
        if rest.is_empty() {
            continue;
        }
        let mut negated = false;
        if let Some((word, after)) = take_ident(rest) {
            if word.eq_ignore_ascii_case("not") {
                negated = true;
                rest = after;
            } else if word.eq_ignore_ascii_case("only") {
                rest = after;
            }
        }
        let mut type_matches = true;
        if let Some((word, _)) = take_ident(rest)
            && !word.eq_ignore_ascii_case("and")
            && !word.eq_ignore_ascii_case("or")
        {
            type_matches = word.eq_ignore_ascii_case("all") || word.eq_ignore_ascii_case("screen");
        }
        let mut has_dark = false;
        let mut has_light = false;
        scheme_features(branch, |_, _, is_dark| {
            if is_dark {
                has_dark = true;
            } else {
                has_light = true;
            }
        });
        let pinned_false = has_pinned_false(branch);
        let (possible, targets_dark, declares_dark) = if !negated {
            let scheme_ok = (!has_dark || dark) && (!has_light || !dark);
            let possible = type_matches && scheme_ok && !pinned_false;
            (
                possible,
                possible && dark && has_dark,
                type_matches && has_dark && !has_light,
            )
        } else if !type_matches {
            // `not print ...` matches screen in both schemes; it is not a dark-only rule.
            (true, false, false)
        } else if has_dark && dark {
            // `not screen and (prefers-color-scheme: dark)` is false in dark mode.
            (false, false, false)
        } else if has_light && !has_dark {
            // `not (prefers-color-scheme: light)` matches in dark mode.
            (dark, dark, true)
        } else {
            (true, false, false)
        };
        eval.possible |= possible;
        eval.targets_dark |= targets_dark;
        eval.declares_dark |= declares_dark;
    }
    eval
}

fn pin_query(media: &str, dark: bool) -> String {
    let mut out = String::with_capacity(media.len());
    let mut end = 0;
    scheme_features(media, |at, next, wants_dark| {
        out.push_str(&media[end..at]);
        out.push_str(if wants_dark == dark {
            "(min-width:0px)"
        } else {
            "(min-width:99999px)"
        });
        end = next;
    });
    out.push_str(&media[end..]);
    out
}

struct Restore<T: Copy> {
    current: Rc<Cell<T>>,
    old: T,
}
impl<T: Copy> Drop for Restore<T> {
    fn drop(&mut self) {
        self.current.set(self.old)
    }
}

/// The page's own box: the document, or an element as wide as it (an outer wrapper table).
fn page_wrapper(el: &Element) -> bool {
    let full = |value: &str| value.trim() == "100%";
    matches!(el.tag_name().as_str(), "html" | "body")
        || el.get_attribute("width").is_some_and(|w| full(&w))
        || el.get_attribute("style").is_some_and(|style| {
            parts(&style).any(|part| {
                matches!(part, Part::Declaration(raw) if fields(raw)
                    .is_some_and(|(name, value, _, _)| name.eq_ignore_ascii_case("width") && full(value)))
            })
        })
}

/// `grounds`: authored backgrounds as written; `ink`: non-link text colors as written.
fn attributes(
    el: &mut Element,
    theme: &mut MailTheme,
    inherited: &Rc<Cell<Oklch>>,
    page_level: &Rc<Cell<bool>>,
    grounds: &Cell<Grounds>,
    ink: &Cell<Ink>,
) -> lol_html::HandlerResult {
    let parent = inherited.get();
    let mut ground = parent;
    let at_page = page_level.get();
    let wrapper = page_wrapper(el);
    let is_link = el.tag_name() == "a";
    theme.page = at_page && wrapper;
    let mut painted = false;
    for attr in ["background", "bgcolor"] {
        if let Some(raw) = el.get_attribute(attr) {
            // 'background' commonly names an image, even a relative URL like "red".
            // Only an explicit hex color is unambiguous enough to treat as a legacy fill.
            if attr == "background" && !raw.trim().starts_with('#') {
                theme.painted |= !raw.trim().is_empty();
                continue;
            }
            if let Some(color) = parse_color(raw.trim()) {
                grounds.set(grounds.get().with(color));
                let mapped = theme.map(color, Role::Background);
                let bytes = rgb_bytes(mapped);
                el.set_attribute(attr, &legacy_color(bytes))?;
                painted = true;
                // HTML presentation attributes paint their actual eight-bit color.
                ground = Oklch::from_srgb(srgb(bytes));
            }
        }
    }
    if let Some(style) = el.get_attribute("style") {
        let local = local_ground(&style, theme, parent);
        painted |= local.is_some();
        ground = local.unwrap_or(ground);
        let mut result = String::with_capacity(style.len());
        for part in parts(&style) {
            match part {
                Part::Declaration(raw) => {
                    if let Some((name, value, ..)) = fields(raw) {
                        if let Some(color) = solid_background(name, value) {
                            grounds.set(grounds.get().with(color));
                        }
                        if !is_link
                            && name.eq_ignore_ascii_case("color")
                            && let Some(color) = parse_color(value)
                        {
                            ink.set(ink.get().with(color));
                        }
                    }
                    declaration(raw, theme, ground, &mut result);
                }
                Part::Block { raw, .. } => result.push_str(raw),
            }
        }
        if style != result {
            el.set_attribute("style", &result)?;
        }
    }
    for attr in ["color", "text", "link", "vlink", "alink"] {
        if let Some(color) = el.get_attribute(attr).and_then(|s| parse_color(s.trim())) {
            if !is_link && matches!(attr, "color" | "text") {
                ink.set(ink.get().with(color));
            }
            let fg = theme.map(color, Role::Text);
            el.set_attribute(attr, &legacy_text(theme.readable(fg, ground), ground))?;
        }
    }
    theme.page = false;
    // A painted box that is not the page's own (the mail's card) ends the page's level inside it.
    let leaves_page = at_page && painted && !wrapper;
    if (ground != parent || leaves_page)
        && let Some(end) = el.end_tag_handlers()
    {
        inherited.set(ground);
        page_level.set(at_page && !leaves_page);
        let restore = (
            Restore {
                current: inherited.clone(),
                old: parent,
            },
            Restore {
                current: page_level.clone(),
                old: at_page,
            },
        );
        // The parser also drops a handler when malformed markup implicitly closes its element.
        end.push(Box::new(move |_| {
            drop(restore);
            Ok(())
        }));
    }
    Ok(())
}

fn rgb_bytes(color: Oklch) -> [u8; 3] {
    let [r, g, b, _] = color.to_rgba().to_u8();
    [r, g, b]
}

fn srgb(bytes: [u8; 3]) -> [f64; 3] {
    bytes.map(|v| f64::from(v) / 255.0)
}

fn legacy_text(color: Oklch, ground: Oklch) -> String {
    let mut rgb = rgb_bytes(color);
    let ground = ground.srgb();
    if contrast(srgb(rgb), ground) < TEXT_CONTRAST {
        // Rounding a just-passing CSS color into a legacy #rrggbb can lose the margin.
        let lighten = contrast([1.0; 3], ground) > contrast([0.0; 3], ground);
        while contrast(srgb(rgb), ground) < TEXT_CONTRAST {
            let next = rgb.map(|v| {
                if lighten {
                    v.saturating_add(1)
                } else {
                    v.saturating_sub(1)
                }
            });
            if next == rgb {
                break;
            }
            rgb = next;
        }
    }
    legacy_color(rgb)
}

fn legacy_color([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

enum Part<'a> {
    Declaration(&'a str),
    Block {
        raw: &'a str,
        prelude: &'a str,
        body: &'a str,
        closed: bool,
    },
}

/// A style attribute without the declarations named in `names` (lowercase); everything else,
/// nested blocks and broken parts included, stays as written.
pub(super) fn without_declarations(style: &str, names: &[&str]) -> String {
    let mut out = String::with_capacity(style.len());
    for part in parts(style) {
        match part {
            Part::Declaration(raw)
                if fields(raw).is_some_and(|(name, ..)| {
                    names.iter().any(|n| name.eq_ignore_ascii_case(n))
                }) => {}
            Part::Declaration(raw) | Part::Block { raw, .. } => out.push_str(raw),
        }
    }
    out
}

/// Strings, comments and CSS escapes must never expose a delimiter in their contents.
fn skip_literal(bytes: &[u8], i: usize) -> Option<usize> {
    match bytes[i] {
        b'\\' => Some((i + 2).min(bytes.len())),
        quote @ (b'\'' | b'"') => {
            let mut k = i + 1;
            while k < bytes.len() {
                match bytes[k] {
                    b'\\' => k = (k + 2).min(bytes.len()),
                    b if b == quote => return Some(k + 1),
                    _ => k += 1,
                }
            }
            Some(k)
        }
        b'/' if bytes.get(i + 1) == Some(&b'*') => Some(
            bytes[i + 2..]
                .windows(2)
                .position(|w| w == b"*/")
                .map_or(bytes.len(), |n| i + 4 + n),
        ),
        _ => None,
    }
}

fn parts(mut css: &str) -> impl Iterator<Item = Part<'_>> {
    std::iter::from_fn(move || {
        if css.is_empty() {
            return None;
        }
        let b = css.as_bytes();
        let (mut i, mut group, mut depth, mut open) = (0, 0usize, 0usize, 0);
        while i < b.len() {
            if let Some(next) = skip_literal(b, i) {
                i = next;
                continue;
            }
            match b[i] {
                b'(' | b'[' => group += 1,
                b')' | b']' => group = group.saturating_sub(1),
                b'{' if group == 0 => {
                    if depth == 0 {
                        open = i
                    }
                    depth += 1;
                }
                b'}' if group == 0 && depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        let (raw, rest) = css.split_at(i + 1);
                        css = rest;
                        return Some(Part::Block {
                            raw,
                            prelude: &raw[..open],
                            body: &raw[open + 1..i],
                            closed: true,
                        });
                    }
                }
                b';' if group == 0 && depth == 0 => {
                    let (raw, rest) = css.split_at(i + 1);
                    css = rest;
                    return Some(Part::Declaration(raw));
                }
                _ => {}
            }
            i += 1;
        }
        let raw = std::mem::take(&mut css);
        if depth > 0 {
            Some(Part::Block {
                raw,
                prelude: &raw[..open],
                body: &raw[open + 1..],
                closed: false,
            })
        } else {
            Some(Part::Declaration(raw))
        }
    })
}

fn skip_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        let Some(rest) = s.strip_prefix("/*") else {
            return s;
        };
        let Some((_, end)) = rest.split_once("*/") else {
            return "";
        };
        s = end;
    }
}

fn fields(raw: &str) -> Option<(&str, &str, &str, &str)> {
    let (left, right) = raw.split_once(':')?;
    let name = skip_comments(left).trim_end();
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return None;
    }
    let value = right.strip_suffix(';').unwrap_or(right).trim();
    let value = if let Some((base, tag)) = value.rsplit_once('!')
        && tag.trim().eq_ignore_ascii_case("important")
    {
        base.trim_end()
    } else {
        value
    };
    if value.is_empty() {
        return None;
    }
    let offset = raw.len() - right.trim_start().len();
    Some((name, value, &raw[..offset], &raw[offset + value.len()..]))
}

/// A quoted or data URL may contain declaration punctuation. The mapper deliberately
/// rejects that punctuation. Map the surrounding color layers and copy the URL verbatim.
fn color_segments(value: &str, mut visit: impl FnMut(&str, bool)) {
    let bytes = value.as_bytes();
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        if let Some(next) = skip_literal(bytes, i) {
            i = next;
            continue;
        }
        if bytes[i..]
            .get(..4)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"url("))
            && (i == 0
                || !matches!(bytes[i-1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_'))
        {
            visit(&value[start..i], false);
            let mut end = i + 4;
            while end < bytes.len() {
                if let Some(next) = skip_literal(bytes, end) {
                    end = next;
                    continue;
                }
                end += 1;
                if bytes[end - 1] == b')' {
                    break;
                }
            }
            visit(&value[i..end], true);
            i = end;
            start = end;
        } else {
            i += 1;
        }
    }
    visit(&value[start..], false);
}

fn local_ground(css: &str, theme: &mut MailTheme, parent: Oklch) -> Option<Oklch> {
    let mut chosen = None;
    let mut important = false;
    for part in parts(css) {
        let Part::Declaration(raw) = part else {
            continue;
        };
        let Some((name, value, _, suffix)) = fields(raw) else {
            continue;
        };
        if !name.eq_ignore_ascii_case("background")
            && !name.eq_ignore_ascii_case("background-color")
        {
            continue;
        }
        let priority = suffix.contains('!');
        if !important || priority {
            color_segments(value, |part, image| {
                if !image && let Some(color) = theme.background(name, part) {
                    chosen = Some(composite(color, parent));
                    important = priority;
                }
            });
        }
    }
    chosen
}

fn declaration(raw: &str, theme: &mut MailTheme, ground: Oklch, out: &mut String) {
    let Some((name, value, prefix, suffix)) = fields(raw) else {
        out.push_str(raw);
        return;
    };
    out.push_str(prefix);
    color_segments(value, |part, image| {
        theme.painted |= image && name.to_ascii_lowercase().contains("background");
        if !image && let Some(mapped) = theme.css_value_on(name, part, ground) {
            out.push_str(&mapped);
        } else {
            out.push_str(part);
        }
    });
    out.push_str(suffix);
}

fn rewrite_css(
    css: &str,
    theme: &mut MailTheme,
    parent: Oklch,
    active: bool,
    grounds: &Cell<Grounds>,
    depth: usize,
    out: &mut String,
) {
    // Bound stack use and parsing work on adversarial nested media queries.
    if depth >= 24 {
        out.push_str(css);
        return;
    }
    let ground = local_ground(css, theme, parent).unwrap_or(parent);
    for part in parts(css) {
        match part {
            Part::Declaration(raw) => {
                if active
                    && let Some((name, value, ..)) = fields(raw)
                    && let Some(color) = solid_background(name, value)
                {
                    grounds.set(grounds.get().with(color));
                }
                declaration(raw, theme, ground, out);
            }
            Part::Block {
                prelude,
                body,
                closed,
                ..
            } => {
                let next_active = active
                    && media_prelude(prelude)
                        .is_none_or(|media| eval_media_query(media, theme.poles.dark).possible);
                out.push_str(prelude);
                out.push('{');
                rewrite_css(body, theme, ground, next_active, grounds, depth + 1, out);
                if closed {
                    out.push('}');
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{THEMED, document};
    use hyperbox_tokens::color::contrast;
    use std::time::Instant;
    const DARK: &str =
        "--hb-scheme:dark;--hb-surface:#18191c;--hb-fg:#eeeef1;--hb-link:#a4bbff;--hb-quote:#777";

    #[test]
    fn themed_newsletter_maps_markup_and_nested_css_but_preserves_images_and_selectors() {
        let input = r##"<body bgcolor="ffffff" text="#222" link="blue" vlink="purple" alink="red"><style>
            @media screen and (min-width:20em){.blue:hover{color: blue!important;background-color: white}}
            .block{background:linear-gradient(white, #187ddd), url('https://example.test/white;blue.svg');border:1px solid black}
            .literal::after{content:'blue;{white}';color: red}
            </style><table><tr><td style="color: #333; background-color:#d24; border: 1px solid blue"><font color="#999">words</font></td></tr></table>
            <img src="https://example.test/red.png" style="background-color:white">
            <svg><path style="fill:red" d="M1 1 L4 4"/></svg></body>"##;
        let result = document(input, false, DARK, true);
        assert!(result.starts_with("<meta http-equiv=\"Content-Security-Policy\""));
        assert!(result.contains("img-src data:;"));
        assert!(result.contains(".blue:hover{color: #"), "{result}");
        assert!(
            result.contains("!important;background-color: #"),
            "{result}"
        );
        assert!(
            result.contains("linear-gradient(#")
                && result.contains("url('https://example.test/white;blue.svg')")
        );
        assert!(
            result.contains("content:'blue;{white}';color: #"),
            "{result}"
        );
        assert!(result.contains(
            r#"<img src="https://example.test/red.png" style="background-color:white">"#
        ));
        assert!(result.contains(r#"<path style="fill:red" d="M1 1 L4 4"/>"#));
        assert!(result.contains("bgcolor=\"#18191c\""), "{result}");
        for attr in ["text", "link", "vlink", "alink"] {
            assert!(result.contains(&format!("{attr}=\"#")));
        }
        let original = document(input, false, DARK, false);
        assert!(original.ends_with(input) && !original.contains(":where(html,body"));
    }

    #[test]
    fn page_grounds_join_the_card_but_blocks_in_the_content_keep_their_shade() {
        // The demo newsletters' shape: a grey page (body and a full-width wrapper), a white card,
        // and inside it a grey tile and a full-width grey block.
        let input = r##"<body style="background:#f4f5f8"><table width="100%" style="background:#f4f5f8"><tr><td>
            <table width="600" style="background:#ffffff"><tr><td width="33%" style="background:#f7f7fa">14</td></tr>
            <tr><td><table width="100%" style="background:#f6f9fc"><tr><td>Total</td></tr></table></td></tr></table>
            <table width="100%" bgcolor="#f4f5f8"><tr><td>Footer</td></tr></table></td></tr></table></body>"##;
        for look in [
            DARK,
            "--hb-scheme:light;--hb-surface:#ffffff;--hb-fg:#16161a;--hb-link:#3d2fd6",
        ] {
            let Page::Themed { html: out, .. } = page(input, look) else {
                panic!("themed")
            };
            let grounds: Vec<&str> = out
                .split("background:")
                .skip(1)
                .map(|rest| rest.split(['"', ';']).next().unwrap().trim())
                .collect();
            let [body, wrapper, card, tile, block] = grounds[..] else {
                panic!("{grounds:?}")
            };
            assert!(body == wrapper && wrapper == card, "{grounds:?}");
            assert!(tile != card && block != card, "{grounds:?}");
            // After the card, the page's level is back: a full-width grey there is the page again.
            let footer = out
                .split("bgcolor=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let card_rgb = rgb_bytes(parse_color(card).unwrap());
            assert_eq!(footer, legacy_color(card_rgb), "{out}");
        }
    }

    #[test]
    fn themed_text_contrast_follows_ancestor_and_returns_to_parent_after_a_cell() {
        let input = r##"<table bgcolor="#fff"><tr><td bgcolor="#999"><font color="#777">one</font></td><td><font color="#777">two</font></td></tr></table>"##;
        let mut pairs = Vec::new();
        let doc = document(input, true, DARK, true);
        for cell in doc.split("<td").skip(1) {
            let ground = cell
                .strip_prefix(" bgcolor=\"")
                .map(|s| s.split('"').next().unwrap())
                .unwrap_or("#18191c");
            let text = cell
                .split(" color=\"")
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap();
            let ratio = contrast(
                parse_color(ground).unwrap().srgb(),
                parse_color(text).unwrap().srgb(),
            );
            assert!(ratio >= 7., "{ground} / {text}: {ratio}");
            pairs.push((ground, text));
        }
        assert_eq!(pairs.len(), 2);
        // ADR 0015: personal mail is themed like any HTML mail; its text takes the theme.
        let plain = document("<p>Personal mail</p>", false, DARK, true);
        assert!(plain.contains(THEMED) && plain.contains("<p>Personal mail</p>"));
    }

    #[test]
    fn a_mail_with_its_own_scheme_and_white_grounds_never_renders_white_on_white() {
        for css in [
            r#"<style>@MEDIA screen and ( Prefers-Color-Scheme /* email */ : DARK ){p{color:white}}</style>"#,
            r#"<meta content="light DARK" name='color-scheme'>"#,
            r#"<STYLE media="(prefers-color-scheme: dark)">p{color:white}</STYLE>"#,
        ] {
            let source =
                format!("<table bgcolor='white'><tr><td><p>Hello</p></td></tr></table>{css}");
            let matched = document(&source, false, DARK, true);
            assert!(
                matched.contains(THEMED)
                    && !matched.contains("bgcolor='white'")
                    && !matched.contains(crate::html::OWN_DARK),
                "{matched}"
            );
            let sent = document(&source, false, DARK, false);
            assert!(
                sent.contains("<table bgcolor='white'>")
                    && sent.contains(crate::html::AS_SENT)
                    && !sent.contains(crate::html::OWN_DARK),
                "{sent}"
            );
            if css.to_ascii_lowercase().contains("prefers-color") {
                // On the white AS_SENT page, dark-only text rules are pinned off.
                assert!(sent.contains("(min-width:99999px)"), "{sent}");
                assert!(matched.contains("(min-width:0px)"), "{matched}");
            }
        }
        let label = "<table bgcolor='white'><style>p:before{content:'(prefers-color-scheme:dark)'}</style></table>";
        assert!(!document(label, false, DARK, false).contains(crate::html::OWN_DARK));
    }

    /// The color a declaration of `property` gets right after `after` in a page.
    fn declared(page: &str, after: &str, property: &str) -> Oklch {
        let rest = &page[page
            .find(after)
            .unwrap_or_else(|| panic!("{after} in {page}"))..];
        let value = &rest[rest.find(property).unwrap() + property.len()..];
        let end = value.find(['!', ';', '}', '"']).unwrap();
        parse_color(value[..end].trim()).unwrap_or_else(|| panic!("a color in {value}"))
    }

    #[test]
    fn a_dark_scheme_that_keeps_white_grounds_reads_in_the_dark_theme() {
        // A "dark" scheme that pins white grounds so that no client inverts the design.
        let mail = r#"<meta name="color-scheme" content="light dark">
            <style>.card{background-color:#ffffff;color:#000000}
            @media (prefers-color-scheme: dark){.card{background-color:#FEFEFE !important}}</style>
            <body style="background-color:#f3f3f3"><table class="card" width="600">
            <tr><td style="color:#000000">Send and receive</td></tr></table></body>"#;
        let page = document(mail, false, DARK, true);
        let ground = declared(&page, "(min-width:0px)", "background-color:");
        assert!(ground.l < 0.4, "{page}");
        let text = declared(&page, "<td style=", "color:");
        assert!(
            contrast(text.srgb(), ground.srgb()) >= TEXT_CONTRAST,
            "{page}"
        );
        assert!(page.contains(THEMED), "{page}");
        // Shown as sent, the mail stays on a white page with black default text.
        let sent = document(mail, false, DARK, false);
        assert!(
            sent.contains(crate::html::AS_SENT) && !sent.contains(THEMED),
            "{sent}"
        );

        // Order confirmation shape: `<meta name="color-scheme" content="light dark">`, white
        // table grounds, brand-colored header/CTA buttons with white text, and body text with
        // no explicit color. Readable in dark mode whether theme matching is on or off.
        let order = r##"<meta name="color-scheme" content="light dark">
            <body style="background-color:#ffffff">
            <table width="600" bgcolor="#ffffff">
            <tr><td style="background-color:#df0000;color:#ffffff">Store</td></tr>
            <tr><td>Order confirmation</td></tr>
            <tr><td><a style="background-color:#df0000;color:#ffffff">Track order</a>
            <a style="background-color:#df0000;color:#ffffff">Help</a></td></tr>
            </table></body>"##;
        let matched = crate::html::page(order, false, DARK, true);
        assert!(
            matched.designed && matched.html.contains(THEMED),
            "{}",
            matched.html
        );
        assert!(
            !matched.html.contains(crate::html::OWN_DARK),
            "{}",
            matched.html
        );
        let sent = crate::html::page(order, false, DARK, false);
        assert!(
            sent.designed && sent.html.contains(crate::html::AS_SENT),
            "{}",
            sent.html
        );
        assert!(!sent.html.contains(crate::html::OWN_DARK), "{}", sent.html);

        // A scheme named with no dark rules: links styled light never outvote dark body text.
        let links = r##"<meta name="color-scheme" content="light dark"><table bgcolor="#ffffff">
            <tr><td style="color:#2e2638">Terms <a style="color:#ffffff">one</a>
            <a style="color:#ffffff">two</a> <a style="color:#ffffff">three</a></td></tr></table>"##;
        let page = crate::html::page(links, false, DARK, true);
        assert!(page.designed && page.html.contains(THEMED), "{}", page.html);
        // Even without any backgrounds, light-colored anchors alone never mark a mail dark.
        let link_only = r##"<meta name="color-scheme" content="light dark">
            <p style="color:#222222">Body <a style="color:#ffffff">one</a>
            <a style="color:#ffffff">two</a></p>"##;
        let page = crate::html::page(link_only, false, DARK, true);
        assert!(page.html.contains(THEMED) && !page.html.contains(crate::html::OWN_DARK));
    }

    #[test]
    fn nonmatching_dark_media_queries_do_not_classify_a_white_mail_as_dark() {
        for media_css in [
            r#"<style>@media print and (prefers-color-scheme: dark){body{background:#111}}</style>"#,
            r#"<style>@media not screen and (prefers-color-scheme: dark){body{background:#111}}</style>"#,
            r#"<style>@media (prefers-color-scheme: light){@media (prefers-color-scheme: dark){body{background:#111}}}</style>"#,
            r#"<style>@media (prefers-color-scheme: dark){@media (prefers-color-scheme: light){body{background:#111}}}</style>"#,
            r#"<style>@media (prefers-color-scheme: dark) and (prefers-color-scheme: light){body{background:#111}}</style>"#,
            r#"<style media="print and (prefers-color-scheme: dark)">body{background:#111}</style>"#,
        ] {
            let mail = format!(
                r##"<meta name="color-scheme" content="light dark">{media_css}<table width="600" bgcolor="#ffffff"><tr><td>Newsletter</td></tr></table>"##
            );
            let matched = crate::html::page(&mail, false, DARK, true);
            assert!(
                matched.designed
                    && matched.html.contains(THEMED)
                    && !matched.html.contains(crate::html::OWN_DARK),
                "{media_css}: {}",
                matched.html
            );
            let sent = crate::html::page(&mail, false, DARK, false);
            assert!(
                sent.designed
                    && sent.html.contains(crate::html::AS_SENT)
                    && !sent.html.contains(crate::html::OWN_DARK),
                "{media_css}: {}",
                sent.html
            );
        }
    }

    #[test]
    fn a_dark_design_of_its_own_shows_as_its_sender_made_it_in_a_dark_reader() {
        let ruled = r##"<meta name="color-scheme" content="light dark">
            <style>.card{background-color:#ffffff;color:#222222}
            @media (prefers-color-scheme: dark){.card{background-color:#14213d !important;color:#e8e8e8 !important}
            .head{background-color:#0b132b !important}.cta{background-color:#ffffff !important}}</style>
            <table bgcolor="#ffffff"><tr><td class="card">Weekly digest <a class="cta">Read</a></td></tr></table>"##;
        // Dark in every scheme, with no dark rules.
        let always = r##"<meta name="color-scheme" content="light dark">
            <body style="background:#000000"><table width="600" bgcolor="#111111"><tr>
            <td style="color:#ffffff;border:1px solid #ffffff">Listing</td></tr></table></body>"##;
        // Dark via stylesheet only, with no dark media query.
        let styled_dark = r##"<meta name="color-scheme" content="light dark">
            <style>body{background-color:#121212;color:#eeeeee}</style>
            <body><p>Dark sheet</p></body>"##;
        for (mail, kept) in [
            (ruled, "background-color:#14213d !important"),
            (always, "bgcolor=\"#111111\""),
            (styled_dark, "background-color:#121212"),
        ] {
            for themed in [false, true] {
                let page = crate::html::page(mail, false, DARK, themed);
                assert!(!page.designed, "nothing to switch: {mail}");
                assert!(page.html.contains(crate::html::OWN_DARK), "{}", page.html);
                assert!(page.html.contains(kept), "{}", page.html);
            }
            // A light reader maps the light design, as for any designed mail.
            let light = crate::html::page(mail, false, &DARK.replace(":dark", ":light"), true);
            assert!(
                light.designed && light.html.contains(THEMED),
                "{}",
                light.html
            );
        }
    }

    #[test]
    fn themed_demo_fixture_text_meets_aaa_in_all_four_palettes() {
        let tokens: hyperbox_tokens::Tokens =
            serde_json::from_str(include_str!("../../../tokens/data/tokens.json")).unwrap();
        for id in tokens.theme_ids() {
            let colors = tokens.colors(id).unwrap();
            let (surface, fg, link) = (&colors["surface-card"], &colors["fg"], &colors["accent"]);
            let dark = id.ends_with("dark");
            let scheme = if dark { "dark" } else { "light" };
            let look = format!(
                "--hb-scheme:{scheme};--hb-surface:{surface};--hb-fg:{fg};--hb-link:{link}"
            );
            let ratio = |text: &str, ground: &str| {
                let ratio = contrast(
                    parse_color(text).unwrap().srgb(),
                    parse_color(ground).unwrap().srgb(),
                );
                assert!(ratio >= 7., "{id}: {text} on {ground} has contrast {ratio}");
            };
            for (source, selector, background) in [
                (
                    include_str!("../../../demo/mail/taskline-digest.html"),
                    "a[href='https://taskline.example.com/hyperbox/digest']",
                    "background",
                ),
                (
                    include_str!("../../../demo/mail/flyrail-receipt.html"),
                    "table[style*='border-radius:4px']",
                    "background",
                ),
                (
                    include_str!("../../../demo/mail/lease-renewal.html"),
                    "span",
                    "background-color",
                ),
            ] {
                let doc = document(source, false, &look, true);
                let mut hits = 0;
                rewrite_str(
                    &doc,
                    RewriteStrSettings {
                        element_content_handlers: vec![element!(selector, |el| {
                            let style = el.get_attribute("style").unwrap();
                            let value = |key| {
                                parts(&style)
                                    .find_map(|part| {
                                        let Part::Declaration(raw) = part else {
                                            return None;
                                        };
                                        let (name, value, ..) = fields(raw)?;
                                        (name == key).then_some(value)
                                    })
                                    .unwrap()
                            };
                            let ink = value("color");
                            let fill = value(background);
                            assert!(ink.starts_with('#') && fill.starts_with('#'));
                            ratio(ink, fill);
                            hits += 1;
                            Ok(())
                        })],
                        ..Default::default()
                    },
                )
                .unwrap();
                assert_eq!(hits, 1);
            }
            let native = document(
                include_str!("../../../demo/mail/storage-reminder.html"),
                false,
                &look,
                false,
            );
            let (query, text, main) = if dark {
                ("(min-width:0px)", "#edf4fb", "#1b3042")
            } else {
                ("(min-width:99999px)", "#1b2633", "white")
            };
            assert!(native.contains(query) && native.contains(text) && native.contains(main));
            ratio(text, main);
            if dark {
                let dark_themed = document(
                    include_str!("../../../demo/mail/storage-reminder.html"),
                    false,
                    &look,
                    true,
                );
                assert!(
                    dark_themed.contains("(min-width:0px)")
                        && dark_themed.contains("#edf4fb")
                        && dark_themed.contains("#1b3042")
                );
            }
            let personal = include_str!("../../../demo/mail/dalia-photos.html");
            assert!(document(personal, false, &look, true).contains(THEMED));
            ratio(fg, surface);
            ratio(link, surface);
        }
    }

    #[test]
    fn themed_broken_css_and_html_keep_the_policy_first() {
        let tokens = [
            "color:red;",
            "#abc",
            "☀",
            "<'",
            "\\",
            ")",
            ";",
            "/*",
            "*/",
            "url('x;y')",
            "background:",
            "{",
            "}",
            "&quot;",
            "   ",
            "< / style",
        ];
        let mut seed = 716912u32;
        for _ in 0..1200 {
            let mut fragment = String::new();
            for _ in 0..16 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                fragment.push_str(tokens[(seed >> 16) as usize % tokens.len()]);
            }
            let input = format!(
                "<style>.m{{{fragment}}}</style><table style=\"{fragment}\"><td bgcolor='white'>Hi</table>"
            );
            let doc = document(&input, false, DARK, true);
            assert!(doc.starts_with("<meta http-equiv=\"Content-Security-Policy\""));
            assert_eq!(doc.matches("</style>").count(), 2);
            assert!(!doc.contains("<script"));
        }
        let nested = format!(
            "<table><style>{}a{{color:blue}}{}</style>",
            "@media screen{".repeat(1000),
            "}".repeat(1000)
        );
        assert!(document(&nested, false, DARK, true).contains("img-src data:;"));
    }

    #[test]
    fn themed_half_megabyte_newsletter() {
        let row = r##"<tr><td bgcolor="#fff" style="color:#222;background-color:white;border:1px solid #333">A receipt</td></tr>"##;
        let source = format!("<table>{}</table>", row.repeat(500_000 / row.len() + 1));
        let start = Instant::now();
        let document = document(&source, false, DARK, true);
        assert!(document.contains("background-color:#"));
        eprintln!(
            "{} byte newsletter rendered in {:?}",
            source.len(),
            start.elapsed()
        );
    }
}
