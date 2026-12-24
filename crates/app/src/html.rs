//! HTML mail for the reader's web views (docs/adr/0007): which bodies need a view, whether a body
//! asks for remote images, and the document a view loads. The web view's settings turn off
//! JavaScript and navigation; the content policy here is the second lock: nothing but images
//! loads from the network, and with remote images blocked (a setting, on by default since
//! 2026-12-13: a tracking pixel would load before anyone could turn it on) not even those.

use hyperbox_core::contract::model::MessageBody;

mod theme;

/// Whether the reader shows the HTML part: whenever the message has one that is not blank
/// (owner decision 2026-11-11: HTML is never blocked).
pub fn shows_html(body: &MessageBody) -> bool {
    body.html
        .as_deref()
        .is_some_and(|html| !html.trim().is_empty())
}

/// Whether the HTML loads anything from the network (images, backgrounds, styles, fonts):
/// the reader then offers to show remote images.
pub fn has_remote_content(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    ["src=", "background=", "poster=", "srcset=", "href=", "url("]
        .iter()
        .any(|needle| {
            lower.match_indices(needle).any(|(at, _)| {
                // `href=` is remote content only on a <link> (a style sheet); a link to click is not.
                if *needle == "href=" && !in_link_tag(&lower, at) {
                    return false;
                }
                let rest = lower[at + needle.len()..]
                    .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'');
                ["http:", "https:", "//"]
                    .iter()
                    .any(|s| rest.starts_with(s))
            })
        })
}

/// Mail domains that anyone can have an address at: "Always show images" from one of these
/// names the address, not the domain (owner decision). The one list.
const PUBLIC_DOMAINS: &[&str] = &[
    // Google
    "gmail.com",
    "googlemail.com",
    // Microsoft, with regional names
    "outlook.com",
    "outlook.fr",
    "outlook.de",
    "outlook.it",
    "outlook.es",
    "outlook.jp",
    "hotmail.com",
    "hotmail.co.uk",
    "hotmail.fr",
    "hotmail.de",
    "hotmail.it",
    "hotmail.es",
    "hotmail.nl",
    "hotmail.be",
    "hotmail.ca",
    "hotmail.com.br",
    "hotmail.com.ar",
    "live.com",
    "live.co.uk",
    "live.fr",
    "live.de",
    "live.it",
    "live.nl",
    "live.ca",
    "live.com.au",
    "msn.com",
    "passport.com",
    // Yahoo, with regional names
    "yahoo.com",
    "yahoo.co.uk",
    "yahoo.fr",
    "yahoo.de",
    "yahoo.it",
    "yahoo.es",
    "yahoo.ca",
    "yahoo.co.jp",
    "yahoo.co.in",
    "yahoo.in",
    "yahoo.com.br",
    "yahoo.com.ar",
    "yahoo.com.mx",
    "yahoo.com.au",
    "yahoo.com.sg",
    "ymail.com",
    "rocketmail.com",
    // Apple
    "icloud.com",
    "me.com",
    "mac.com",
    // AOL
    "aol.com",
    "aim.com",
    // Proton
    "proton.me",
    "protonmail.com",
    "protonmail.ch",
    "pm.me",
    // Tuta
    "tutanota.com",
    "tutanota.de",
    "tutamail.com",
    "tuta.io",
    "tuta.com",
    "keemail.me",
    // GMX, Web.de, mail.com
    "gmx.com",
    "gmx.de",
    "gmx.net",
    "gmx.at",
    "gmx.ch",
    "gmx.fr",
    "gmx.co.uk",
    "gmx.us",
    "web.de",
    "mail.com",
    // Yandex, Mail.ru
    "yandex.com",
    "yandex.ru",
    "yandex.ua",
    "yandex.by",
    "yandex.kz",
    "ya.ru",
    "mail.ru",
    "inbox.ru",
    "list.ru",
    "bk.ru",
    // China
    "qq.com",
    "foxmail.com",
    "163.com",
    "126.com",
    "yeah.net",
    "sina.com",
    "sohu.com",
    // Others
    "fastmail.com",
    "fastmail.fm",
    "zoho.com",
    "zohomail.com",
    "hey.com",
    "mailbox.org",
    "posteo.de",
    "hushmail.com",
    "naver.com",
    "daum.net",
    "seznam.cz",
    "wp.pl",
    "o2.pl",
    "interia.pl",
    "libero.it",
    "orange.fr",
    "laposte.net",
    "free.fr",
    "t-online.de",
    "btinternet.com",
    "comcast.net",
    "verizon.net",
    "att.net",
    "rediffmail.com",
];

/// Who "Always show images from …" allows for a sender: the sender's domain, or the whole
/// address at a public mail domain. Lowercase. Empty when the sender has no usable address
/// (the reader then does not offer "Always from").
pub fn images_from(email: &str) -> String {
    let email = email.trim().to_lowercase();
    match email.rsplit_once('@') {
        Some((local, domain)) if !local.is_empty() && !domain.is_empty() => {
            if PUBLIC_DOMAINS.contains(&domain) {
                email
            } else {
                domain.to_string()
            }
        }
        _ => String::new(),
    }
}

/// Whether the reader shows this body in a web view: its HTML part, or else its text part as
/// Geary renders plain text (docs/adr/0015). `false` only for a body with no text at all.
pub fn renders(body: &MessageBody) -> bool {
    shows_html(body) || body.text.as_deref().is_some_and(|t| !t.trim().is_empty())
}

/// A message's page. `designed`: the mail paints a ground of its own, so the reader can show it
/// as sent or in the theme (`document`'s `themed`); a plain-text page or a mail with no ground
/// reads in the theme either way, and the choice does nothing to it.
pub struct Document {
    pub html: String,
    pub designed: bool,
}

/// The page for a message: its HTML part, or else its text part (docs/adr/0015: one path).
pub fn message_page(body: &MessageBody, images: bool, look: &str, themed: bool) -> Document {
    match body.html.as_deref().filter(|_| shows_html(body)) {
        Some(html) => page(html, images, look, themed),
        None => Document {
            html: text_document(body.text.as_deref().unwrap_or_default(), look),
            designed: false,
        },
    }
}

/// The document of `message_page`.
pub fn message_document(body: &MessageBody, images: bool, look: &str, themed: bool) -> String {
    message_page(body, images, look, themed).html
}

/// One stylesheet for every page, from Geary's (docs/adr/0015). Mail that sets no font reads in
/// the app's Geist at the Theme body size, as Geary gives it the desktop's document font; the
/// default has no specificity, so mail with its own fonts and sizes keeps them. The page is as wide as the view
/// and exactly as tall as its content, so the reader measures it and the page never scrolls
/// itself. The root and body heights win over the sender's style sheets (the `:root` selectors
/// outrank `html` and `body`, even with `!important`); inline ones are removed (`fit_root`): a
/// page as tall as its view (`height: 100%`, common in newsletters) grew without end.
/// The card's padding is around the view, so the body has no margin. Tables keep the text size,
/// preformatted text wraps, and a wide image scales down on its own, so it does not shrink the
/// whole page (Thunderbird). Quotes have one bar per level; a long quote folds behind the kit's
/// "… Show quoted text" pill (`.hb-quoted`); once open it stays open (with JavaScript off, a page
/// that shrinks cannot tell the reader).
const PAGE: &str = "html{font:var(--hb-size)/var(--hb-line) var(--hb-font)}\
    pre,code,kbd,samp,tt{font-family:\"Geist Mono\",ui-monospace,monospace}\
    html{width:100%!important;height:max-content!important;\
    box-sizing:border-box!important;margin:0!important;border-width:0!important}\
    body{margin:0;border:0;padding:0;overflow-wrap:break-word!important;height:auto!important}\
    html:root:root:root{height:max-content!important;min-height:0!important}\
    html:root:root:root>body{height:auto!important;min-height:0!important}\
    table{font-size:inherit}pre{white-space:pre-wrap}img{max-width:100%;height:auto}\
    blockquote{margin:0.3em 0;border:0;border-left:2px solid var(--hb-quote);padding:0 0 0 12px}\
    details{display:block}details.hb-quote>summary{cursor:pointer;display:inline-block;\
    height:20px;padding:0 8px;margin:4px 0;border-radius:9999px;background:var(--hb-hover);\
    color:var(--hb-muted);font:500 12px/20px var(--hb-font)}\
    details.hb-quote>summary:hover{background:var(--hb-pressed)}\
    details.hb-quote:not([open])>*:not(summary){display:none}\
    details.hb-quote[open]>summary{display:none}";

/// Plain text as Geary shows it: the sender's lines kept (`break-spaces`), long words broken,
/// in the app's font, size, line height and colors on the card. A quote is muted, the signature
/// dimmed, and a unified diff does not wrap (Roundcube): it scrolls in its own box. The view runs
/// `--hb-bleed` into the card's padding: the text stops before it, the diff box runs to the card
/// edge (`.hb-plain__diff`).
const PLAIN: &str = "html{background:transparent;color:var(--hb-fg)}\
    .plaintext{white-space:pre-wrap;overflow-wrap:break-word;\
    font:var(--hb-size)/var(--hb-line) var(--hb-font);padding-inline-end:var(--hb-bleed,0px)}\
    .plaintext blockquote{color:var(--hb-muted)}.hb-signature{color:var(--hb-subtle)}\
    .hb-diff{white-space:pre;overflow-x:auto;font-family:\"Geist Mono\",ui-monospace,monospace;\
    margin-inline-end:calc(-1 * var(--hb-bleed,0px));padding-inline-end:var(--hb-bleed,0px)}\
    a{color:var(--hb-link)}";

// Zero specificity lets sender styles override the defaults. An image that does not load (offline,
// a dead link, blocked) shows neither Chromium's broken-image glyph nor its alt text: only a broken
// image draws `::after`, and it covers the image in the card's color; the alt text stays for
// screen readers.
const THEMED: &str = "html,body:not([bgcolor]):not([background]){background-color:var(--hb-surface)}\
    html,body:not([text]){color:var(--hb-fg)}\
    body:not([link]) a:link,body:not([vlink]) a:visited{color:var(--hb-link)}\
    table,td,th{border-color:var(--hb-quote)}";

/// A designed mail shown as sent: on a white page with black text, as a browser shows a page that
/// sets neither. Type selectors only, before the mail's styles: every rule of the mail wins.
const AS_SENT: &str = "html{background-color:#fff;color:#000}";

/// A mail with its own dark scheme, in a dark reader: the colors a browser gives a dark page
/// (Chromium's CanvasText and link color), which litehtml does not know. Type selectors only,
/// before the mail's styles: every rule of the mail wins, as over a browser's own sheet.
const OWN_DARK: &str = "html{color-scheme:var(--hb-scheme);color:#fff}a{color:#9e9eff}";

/// The head of every page: the content policy (a record of the rule the renderer follows: nothing
/// but images loads, and those only when allowed), the theme (`look`: CSS custom properties
/// `--hb-fg`, `--hb-muted`, `--hb-subtle`, `--hb-link`, `--hb-quote`, `--hb-hover`, `--hb-pressed`,
/// `--hb-surface`, `--hb-font`, `--hb-size`, `--hb-line`, `--hb-scheme`, `--hb-bleed` and the
/// label `--hb-show`; one that could leave its rule is left out), [`PAGE`] and the page's own base
/// style.
fn head(images: bool, look: &str, base_style: &str) -> String {
    let img = if images {
        "data: http: https:"
    } else {
        "data:"
    };
    let look = if look.contains(['<', '>', '{', '}']) {
        ""
    } else {
        look
    };
    format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         style-src 'unsafe-inline'; img-src {img}; font-src data:; form-action 'none'; \
         base-uri 'none'\"><meta name=\"referrer\" content=\"no-referrer\">\
         <style>:root{{{look}}}{PAGE}{base_style}</style>"
    )
}

/// The page of a plain-text body (`plain::html`), its long quotes folded. No network at all.
pub fn text_document(text: &str, look: &str) -> String {
    let body = fold_quotes(&crate::plain::html(text), true, &fold_label(look));
    format!("<!DOCTYPE html>{}{body}", head(false, look, PLAIN))
}

/// The page of an HTML mail: the head ([`head`]), then the mail with its long quotes folded.
/// Its `<link>` tags stay as they are: the renderer loads no style sheet or hint through them
/// (`HtmlContainer::link`). The mail keeps its own fonts and sizes (Geary, Apple Mail).
/// A mail that paints no ground of its own (a personal mail: text, links, maybe a colored word)
/// always reads in the theme, as plain text does. `themed` is for a designed mail (a newsletter
/// with its own backgrounds): its colors are mapped to the theme, or else it shows as sent, on
/// its own white page, or in its own dark scheme when it draws dark. `images`: remote images may
/// load.
pub fn document(html: &str, images: bool, look: &str, themed: bool) -> String {
    page(html, images, look, themed).html
}

/// `document` with the page's kind (`Document::designed`).
fn page(html: &str, images: bool, look: &str, themed: bool) -> Document {
    let dark = theme::dark_look(look);
    // The mail's color-scheme queries take the reader's scheme, whatever the page kind, and the
    // colors are mapped as those rules draw the mail.
    let pinned = theme::pin_scheme(html, dark);
    let pinned_html = pinned.as_ref().map_or(html, |p| p.html.as_str());
    let page = theme::page(pinned_html, look);
    // A mail whose own dark scheme draws it dark already reads in a dark theme: it shows as its
    // sender made it, with nothing to switch.
    let own_dark = dark && pinned.as_ref().is_some_and(|p| p.dark_design(&page));
    let designed = !own_dark && matches!(page, theme::Page::Themed { painted: true, .. });
    let light_pinned;
    let (html, base_style) = match &page {
        _ if own_dark => (pinned_html, OWN_DARK),
        theme::Page::Themed {
            html: mapped,
            painted,
            ..
        } if themed || !painted => (mapped.as_str(), THEMED),
        // Shown as sent on a white page: pin dark queries off so a mail whose own dark scheme
        // kept light backgrounds never paints light dark-mode text onto white cells.
        _ if dark && pinned.as_ref().is_some_and(|p| p.own) => {
            light_pinned = theme::pin_scheme(html, false);
            (
                light_pinned.as_ref().map_or(html, |p| p.html.as_str()),
                AS_SENT,
            )
        }
        _ => (pinned_html, AS_SENT),
    };
    let html = fold_quotes(&fit_root(html), false, &fold_label(look));
    let head = head(images, look, base_style);
    // After a doctype, so the page keeps its standards mode.
    let start = html.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
    let at = html.len() - start.len();
    let at = if start
        .get(..9)
        .is_some_and(|s| s.eq_ignore_ascii_case("<!doctype"))
    {
        start.find('>').map_or(html.len(), |end| at + end + 1)
    } else {
        0
    };
    let mut out = String::with_capacity(html.len() + head.len());
    out.push_str(&html[..at]);
    out.push_str(&head);
    out.push_str(&html[at..]);
    Document {
        html: out,
        designed,
    }
}

/// The HTML with no height in the `style` attribute of `<html>` and `<body>`: an inline
/// `!important` there would beat the page rule that makes the page as tall as its content.
fn fit_root(html: &str) -> String {
    use lol_html::{RewriteStrSettings, element, rewrite_str};
    rewrite_str(
        html,
        RewriteStrSettings {
            element_content_handlers: vec![element!("html, body", |el| {
                if let Some(style) = el.get_attribute("style") {
                    let fitted = theme::without_declarations(&style, &["height", "min-height"]);
                    if fitted != style {
                        el.set_attribute("style", &fitted)?;
                    }
                }
                Ok(())
            })],
            ..RewriteStrSettings::default()
        },
    )
    .unwrap_or_else(|_| html.to_owned())
}

/// A quote of more lines (or characters) than this folds (JavaScript is off: a `<details>`).
const FOLD_LINES: usize = 6;
const FOLD_CHARS: usize = 480;

/// The HTML with each long outer quote (`<blockquote>`, Gmail's `div.gmail_quote`) inside a
/// closed `<details class="hb-quote">`. Quotes inside a quote fold with it.
/// The quote fold's label from the look (`--hb-show:"… Show quoted text"`), escaped for the page.
fn fold_label(look: &str) -> String {
    let Some(at) = look.find("--hb-show:") else {
        return String::new();
    };
    let value = look[at + 10..].trim_start();
    let value = value.split(';').next().unwrap_or_default().trim();
    let label = value.trim_matches('"').trim_matches('\'');
    label
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn fold_quotes(html: &str, text_lines: bool, label: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len() + 64);
    let mut done = 0;
    let mut folds = 0;
    for range in quote_ranges(&lower) {
        let quote = &html[range.clone()];
        let text = hyperbox_store::html_to_plain(quote);
        // In plain text a line break in the source is a line on the page (`break-spaces`).
        let source = if text_lines { quote.lines().count() } else { 0 };
        let lines = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count()
            .max(source);
        if lines > FOLD_LINES || text.trim().chars().count() > FOLD_CHARS {
            out.push_str(&html[done..range.start]);
            out.push_str(&format!(
                "<details class=\"hb-quote\" id=\"hb-quote-{folds}\"><summary>{label}</summary>"
            ));
            folds += 1;
            out.push_str(quote);
            out.push_str("</details>");
            done = range.end;
        }
    }
    out.push_str(&html[done..]);
    out
}

/// Byte ranges of outer quotes. ASCII case folding preserves byte offsets in the original.
fn quote_ranges(lower: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let start = at + lower[at..].find('<')?;
            at = start + 1;
            if let Some(name) = quote_tag(&lower[start..]) {
                at = closing(lower, start, name)?;
                return Some(start..at);
            }
        }
    })
}

/// The tag name when `lower` starts with an outer quote: `<blockquote …>`, or a `<div …>` with
/// the class `gmail_quote`.
fn quote_tag(lower: &str) -> Option<&'static str> {
    let tag = &lower[..lower.find('>')?];
    let named = |name: &str| {
        tag.strip_prefix('<')
            .and_then(|t| t.strip_prefix(name))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(is_tag_end))
    };
    if named("blockquote") {
        Some("blockquote")
    } else if named("div") && tag.contains("gmail_quote") {
        Some("div")
    } else {
        None
    }
}

/// After a tag name: the name is whole (`<div ` is a div, `<divider` is not).
fn is_tag_end(c: char) -> bool {
    c.is_ascii_whitespace() || c == '/' || c == '>'
}

/// The end (after `</name>`) of the element that opens at `start`, counting nested ones. `None`
/// when it never closes.
fn closing(lower: &str, start: usize, name: &str) -> Option<usize> {
    let open = format!("<{name}");
    let close = format!("</{name}");
    let mut depth = 0usize;
    let mut at = start;
    loop {
        let next_open = lower[at..].find(&open).map(|i| at + i);
        let next_close = lower[at..].find(&close).map(|i| at + i)?;
        match next_open {
            Some(o) if o < next_close => {
                if lower[o + open.len()..].starts_with(is_tag_end) {
                    depth += 1;
                }
                at = o + open.len();
            }
            _ => {
                depth = depth.checked_sub(1)?;
                let end = lower[next_close..]
                    .find('>')
                    .map_or(lower.len(), |i| next_close + i + 1);
                if depth == 0 {
                    return Some(end);
                }
                at = end;
            }
        }
    }
}

/// Whether the attribute at `at` (in lowercase HTML) is inside a `<link …>` tag.
fn in_link_tag(lower: &str, at: usize) -> bool {
    let open = lower[..at].rfind('<');
    let close = lower[..at].rfind('>');
    match open {
        Some(open) if close.is_none_or(|close| close < open) => is_link_tag(&lower[open..]),
        _ => false,
    }
}

/// Whether `s` starts with a `<link` tag (followed by a space, `/` or `>`).
fn is_link_tag(s: &str) -> bool {
    s.get(..5).is_some_and(|t| t.eq_ignore_ascii_case("<link"))
        && s[5..]
            .chars()
            .next()
            .is_none_or(|c| c.is_ascii_whitespace() || c == '/' || c == '>')
}

#[cfg(test)]
mod tests {
    const DARK: &str = "--hb-scheme:dark;--hb-surface:#1b1b1e;--hb-fg:#f7f7f8;--hb-link:#c4caff";
    const LIGHT: &str = "--hb-scheme:light;--hb-surface:#ffffff;--hb-fg:#16161a;--hb-link:#3d2fd6";

    #[test]
    fn a_mail_with_no_ground_of_its_own_reads_in_the_theme_with_the_setting_off() {
        let personal = include_str!("../../demo/mail/dalia-photos.html");
        let mails = [
            personal,
            // Text colors only: they are made readable on the card.
            "<p style=\"color:#222\">Hi <font color=\"red\">there</font></p>",
            // Google Docs paste, and a page-level white as some clients write it.
            "<body bgcolor=\"#ffffff\"><span style=\"background-color:transparent\">Hi</span></body>",
        ];
        for look in [DARK, LIGHT] {
            for mail in mails {
                for themed in [false, true] {
                    let page = document(mail, false, look, themed);
                    assert!(
                        page.contains(THEMED) && !page.contains(AS_SENT),
                        "{look} {themed}: {page}"
                    );
                }
            }
        }
        let dark = document(mails[1], false, DARK, false);
        assert!(
            !dark.contains("color:#222") && !dark.contains("color=\"red\""),
            "{dark}"
        );
    }

    #[test]
    fn a_designed_mail_shows_as_sent_on_white_unless_the_setting_maps_it() {
        let mails = [
            "<body bgcolor=\"#f4f5f8\"><table width=\"600\" style=\"background:#ffffff;color:#333\"><tr><td>News</td></tr></table></body>",
            "<style>.hero{background-color:#0a2540;color:#fff}</style><div class=\"hero\">Sale</div>",
            "<table><tr><td style=\"background:url(https://example.com/bg.png);color:#fff\">Hero</td></tr></table>",
            "<table background=\"https://example.com/bg.png\"><tr><td>Hero</td></tr></table>",
        ];
        for look in [DARK, LIGHT] {
            for mail in mails {
                let sent = document(mail, false, look, false);
                assert!(sent.contains(AS_SENT) && sent.ends_with(mail), "{sent}");
                let mapped = document(mail, false, look, true);
                assert!(
                    mapped.contains(THEMED) && !mapped.contains(AS_SENT),
                    "{mapped}"
                );
            }
        }
        let mapped = document(mails[1], false, DARK, true);
        assert!(!mapped.contains("#0a2540"), "{mapped}");
    }

    #[test]
    fn only_a_mail_that_paints_its_own_ground_is_designed() {
        let personal = include_str!("../../demo/mail/dalia-photos.html");
        let text = MessageBody {
            text: Some("Just text.".into()),
            html: None,
            missing: false,
        };
        assert!(!message_page(&text, false, DARK, true).designed);
        for mail in [
            personal,
            "<p style=\"color:#222\">Hi <font color=\"red\">there</font></p>",
            "<body bgcolor=\"#ffffff\"><span style=\"background-color:transparent\">Hi</span></body>",
            // A dark scheme of its own does not make a mail designed.
            "<style>@media (prefers-color-scheme:dark){li{color:#ccc}}</style><p>Hey</p>",
        ] {
            for themed in [false, true] {
                assert!(!page(mail, false, DARK, themed).designed, "{mail}");
            }
        }
        for mail in [
            "<body bgcolor=\"#f4f5f8\"><table width=\"600\" style=\"background:#ffffff;color:#333\"><tr><td>News</td></tr></table></body>",
            "<style>.hero{background-color:#0a2540;color:#fff}</style><div class=\"hero\">Sale</div>",
            "<table background=\"https://example.com/bg.png\"><tr><td>Hero</td></tr></table>",
        ] {
            for themed in [false, true] {
                assert!(page(mail, false, LIGHT, themed).designed, "{mail}");
            }
        }
    }

    #[test]
    fn a_mail_with_its_own_dark_scheme_gets_a_browsers_dark_text_when_dark() {
        let mail = "<style>@media (prefers-color-scheme:dark){body{background:#111}li{color:#ccc}}</style>\
                    <table bgcolor=\"#0a2540\"><tr><td>Hey</td></tr></table>";
        let dark = "--hb-scheme:dark;--hb-surface:#222;--hb-fg:#eee;--hb-link:#acf";
        let light = "--hb-scheme:light;--hb-surface:#fff;--hb-fg:#111;--hb-link:#36c";
        for themed in [false, true] {
            assert!(document(mail, false, dark, themed).contains(OWN_DARK));
            let page = document(mail, false, light, themed);
            assert!(!page.contains(OWN_DARK), "{page}");
        }
        // With no ground of its own, it reads in the theme like any personal mail.
        let personal =
            "<style>@media (prefers-color-scheme:dark){li{color:#ccc}}</style><p>Hey</p>";
        for themed in [false, true] {
            assert!(document(personal, false, dark, themed).contains(THEMED));
        }
        // With a white background and no text color, it never gets white-on-white OWN_DARK text.
        let white_cell = "<meta name=\"color-scheme\" content=\"light dark\">\
                          <table bgcolor=\"#ffffff\"><tr><td>Order confirmed</td></tr></table>";
        let matched = document(white_cell, false, dark, true);
        assert!(
            matched.contains(THEMED) && !matched.contains(OWN_DARK),
            "{matched}"
        );
        let sent = document(white_cell, false, dark, false);
        assert!(sent.contains(AS_SENT) && !sent.contains(OWN_DARK), "{sent}");
    }

    #[test]
    fn the_readers_scheme_is_pinned_into_every_pages_queries() {
        let mail = "<style>@media (prefers-color-scheme:dark) and (min-width:200px){.box{height:220px}}</style>\
                    <style media=\"(prefers-color-scheme:light)\">.box{height:90px}</style><div class=\"box\">Mail</div>";
        let dark = "--hb-scheme:dark;--hb-surface:#222;--hb-fg:#eee;--hb-link:#acf";
        let light = "--hb-scheme:light;--hb-surface:#fff;--hb-fg:#111;--hb-link:#36c";
        for themed in [true, false] {
            let page = document(mail, false, dark, themed);
            assert!(
                page.contains("@media (min-width:0px) and (min-width:200px)"),
                "{page}"
            );
            assert!(
                page.contains("<style>@media (min-width:99999px){.box{height:90px}}</style>"),
                "{page}"
            );
            let page = document(mail, false, light, themed);
            assert!(
                page.contains("@media (min-width:99999px) and (min-width:200px)"),
                "{page}"
            );
            assert!(
                page.contains("<style>@media (min-width:0px){.box{height:90px}}</style>"),
                "{page}"
            );
        }
    }

    use super::*;

    fn body(text: Option<&str>, html: Option<&str>) -> MessageBody {
        MessageBody {
            text: text.map(Into::into),
            html: html.map(Into::into),
            missing: false,
        }
    }

    #[test]
    fn a_message_with_html_shows_its_html() {
        // Personal mail too: Gmail and Apple Mail wrap every message in HTML.
        for html in [
            "<div dir=\"ltr\">Sounds good.<div><br></div><div>Lina</div></div>",
            "<table><tr><td>Total</td><td>$12.40</td></tr></table>",
            "<div><img src=\"https://cdn.example.com/a.png\"></div>",
        ] {
            assert!(
                shows_html(&body(Some("Sounds good."), Some(html))),
                "{html}"
            );
            assert!(shows_html(&body(None, Some(html))), "{html}");
        }
        // No HTML part, or a blank one: the text part, in QML.
        assert!(!shows_html(&body(Some("Plain only"), None)));
        assert!(!shows_html(&body(Some("Plain"), Some(" \r\n"))));
    }

    #[test]
    fn remote_content_is_found_in_every_form() {
        for html in [
            "<img src=\"https://cdn.example.com/a.png\">",
            "<IMG SRC='http://cdn.example.com/a.png'>",
            "<img src=//cdn.example.com/a.png>",
            "<td background=\"https://cdn.example.com/bg.png\">",
            "<div style=\"background-image: url( 'https://cdn.example.com/bg.png' )\">",
            "<link rel=\"stylesheet\" href=\"https://cdn.example.com/a.css\">",
            "<img srcset=\"https://cdn.example.com/a.png 2x\">",
        ] {
            assert!(has_remote_content(html), "{html}");
        }
        for html in [
            "<a href=\"https://example.com\">a link to click</a>",
            "<img src=\"cid:logo@example.com\">",
            "<img src=\"data:image/png;base64,AAAA\">",
            "<p>Visit https://example.com today</p>",
            "",
        ] {
            assert!(!has_remote_content(html), "{html}");
        }
    }

    #[test]
    fn images_are_allowed_per_domain_but_per_address_at_public_domains() {
        assert_eq!(images_from("Karim@Mansour.Law"), "mansour.law");
        assert_eq!(
            images_from("notifications@linear.example.com"),
            "linear.example.com"
        );
        assert_eq!(images_from("karim@gmail.com"), "karim@gmail.com");
        assert_eq!(images_from(" Lina@ICloud.com "), "lina@icloud.com");
        assert_eq!(images_from("x@proton.me"), "x@proton.me");
        assert_eq!(images_from("lina@hotmail.co.uk"), "lina@hotmail.co.uk");
        assert_eq!(images_from("x@qq.com"), "x@qq.com");
        assert_eq!(images_from("x@mail.ru"), "x@mail.ru");
        assert_eq!(images_from("x@tutanota.com"), "x@tutanota.com");
        // No usable address: nothing to allow, never everything.
        for email in ["", "  ", "undisclosed", "odd@", "@example.com"] {
            assert_eq!(images_from(email), "", "{email:?}");
        }
    }

    #[test]
    fn the_document_starts_with_the_content_policy() {
        let doc = document("<p>Hi</p>", false, "", false);
        assert!(doc.starts_with("<meta http-equiv=\"Content-Security-Policy\""));
        assert!(doc.contains("default-src 'none'"));
        assert!(doc.contains("img-src data:;"));
        assert!(doc.ends_with("<p>Hi</p>"));
        assert!(document("<p>Hi</p>", true, "", false).contains("img-src data: http: https:;"));
        // After the doctype, so the mail keeps standards mode.
        let doc = document(
            "\r\n<!DOCTYPE html>\n<html><body>Hi</body></html>",
            false,
            "",
            false,
        );
        assert!(
            doc.starts_with("\r\n<!DOCTYPE html><meta http-equiv"),
            "{doc}"
        );
        assert!(doc.ends_with("\n<html><body>Hi</body></html>"));
    }

    #[test]
    fn every_page_is_as_tall_as_its_content() {
        for html in [
            "<p>Hi</p>",
            "<table bgcolor=\"#fff\"><tr><td>News</td></tr></table>",
        ] {
            assert!(
                document(html, false, "", false)
                    .contains("html{width:100%!important;height:max-content!important;"),
                "{html}"
            );
        }
    }

    #[test]
    fn a_sender_root_height_cannot_follow_the_view() {
        // Newsletter templates: inline `!important` on <html> and <body>, a style sheet rule,
        // and a quirks-mode page. Each made the page as tall as its view.
        let html = "<html style=\"width:100% !important; HEIGHT: 100% !important;margin:0\">\
            <head><style>body{height:100%!important}</style></head>\
            <body style=\"background:url('data:image/png;base64,AA;BB') ; min-height:100vh;padding:0\">\
            <table height=\"100%\" style=\"height:100%\"><tr><td>News</td></tr></table></body></html>";
        let doc = document(html, false, "", false);
        assert!(
            doc.contains("<html style=\"width:100% !important;margin:0\">"),
            "{doc}"
        );
        assert!(
            doc.contains(
                "<body style=\"background:url('data:image/png;base64,AA;BB') ;padding:0\">"
            ),
            "{doc}"
        );
        // Other elements keep their heights; the style sheet rule is outranked.
        assert!(doc.contains("<table height=\"100%\" style=\"height:100%\">"));
        assert!(doc.contains("html:root:root:root>body{height:auto!important;"));
        // No style attribute, broken markup: unchanged.
        assert!(document("<body><p>Hi", false, "", false).ends_with("<body><p>Hi"));
    }

    #[test]
    fn every_html_mail_gets_one_stylesheet_and_keeps_its_own_fonts() {
        // ADR 0015: no designed/text-only guess. Personal mail and newsletters get the same page
        // rules (Geary's), and keep their own fonts and sizes.
        let look = "--hb-fg:rgb(240 240 240 / 1);--hb-font:Geist, sans-serif";
        for html in [
            "<div dir=\"ltr\">Sounds good.<div><br></div><div class=\"gmail_signature\">Lina</div></div>",
            include_str!("../tests/fixtures/mail/docs-reply.html"),
            include_str!("../tests/fixtures/mail/build-log.html"),
            include_str!("../tests/fixtures/mail/wide-newsletter.html"),
        ] {
            let doc = document(html, false, look, false);
            assert!(doc.contains(&format!(":root{{{look}}}")), "{doc}");
            assert!(doc.contains(PAGE));
            assert!(!doc.contains("font-family:inherit!important") && !doc.contains(".plaintext{"));
            // Mail without a font of its own reads in the app's Geist (the renderer draws with
            // Qt's fonts, so no page embeds one); the mail's own fonts come later and win.
            assert!(!doc.contains("@font-face"));
            assert!(doc.contains("html{font:var(--hb-size)/var(--hb-line) var(--hb-font)}"));
            assert!(!doc.contains("html{font-family:sans-serif}"));
        }
        let doc = document("<p>Hi</p>", false, "", false);
        // Geary's rules: tables keep the text size, preformatted text wraps; a wide image
        // scales down on its own (Thunderbird).
        for rule in [
            "table{font-size:inherit}",
            "pre{white-space:pre-wrap}",
            "img{max-width:100%;height:auto}",
            "body{margin:0;border:0;padding:0;overflow-wrap:break-word!important;",
        ] {
            assert!(doc.contains(rule), "{rule}");
        }
        // A look that would leave its rule is left out.
        let doc = document(
            "<p>Hi</p>",
            false,
            "--hb-fg:red}</style><script>x()</script>",
            false,
        );
        assert!(doc.contains(":root{}"), "{doc}");
        assert!(!doc.contains("<script>"));
    }

    #[test]
    fn plain_text_is_a_page_in_the_app_font_with_the_senders_lines() {
        let text = include_str!("../tests/fixtures/mail/hard-wrapped.txt");
        let doc = text_document(text, "--hb-size:14px");
        assert!(doc.starts_with("<!DOCTYPE html><meta http-equiv=\"Content-Security-Policy\""));
        assert!(doc.contains("img-src data:;"), "plain text loads nothing");
        assert!(doc.contains(".plaintext{white-space:pre-wrap;overflow-wrap:break-word;"));
        assert!(!doc.contains("@font-face"));
        // The 72-column lines stay as sent.
        assert!(doc.contains("I went through the budget for the\ntrail repairs again"));
        // Its quote of 9 lines folds behind the pill.
        assert_eq!(
            doc.matches("<details class=\"hb-quote\" id=\"hb-quote-0\">")
                .count(),
            1
        );
        let body = MessageBody {
            text: Some(text.into()),
            html: None,
            missing: false,
        };
        assert!(renders(&body) && !shows_html(&body));
        assert_eq!(message_document(&body, true, "--hb-size:14px", true), doc);
        assert!(!renders(&MessageBody {
            text: Some(" \n".into()),
            html: None,
            missing: false
        }));
    }

    #[test]
    fn the_gmail_reply_fixture_is_text_with_a_folded_quote() {
        let html = include_str!("../tests/fixtures/mail/gmail-reply.html");
        let doc = document(html, false, "", false);
        assert_eq!(
            doc.matches("<details class=\"hb-quote\" id=\"hb-quote-0\">")
                .count(),
            1
        );
        let reply = &doc[..doc.find("<details").unwrap()];
        assert!(reply.contains("See you Friday!") && !reply.contains("Is 9 good?"));
    }

    #[test]
    fn long_quotes_fold_and_short_ones_stay_open() {
        let long_quote: String = (1..=8).map(|n| format!("<div>Line {n}</div>")).collect();
        let gmail = format!(
            "<div dir=\"ltr\">Yes, 9 works.</div><br><div class=\"gmail_quote gmail_quote_container\">\
             <div dir=\"ltr\" class=\"gmail_attr\">On Mon, Lina wrote:<br></div>\
             <blockquote class=\"gmail_quote\" style=\"margin:0px\"><div>{long_quote}</div>\
             <blockquote>older</blockquote></blockquote></div><div>After</div>"
        );
        let doc = fold_quotes(&gmail, false, "");
        assert_eq!(doc.matches("<details").count(), 1, "{doc}");
        assert!(
            doc.contains(
                "<br><details class=\"hb-quote\" id=\"hb-quote-0\"><summary></summary><div class=\"gmail_quote gmail_quote_container\">"
            ),
            "{doc}"
        );
        assert!(
            doc.ends_with("older</blockquote></blockquote></div></details><div>After</div>"),
            "{doc}"
        );
        // Apple Mail's quote, long by its characters.
        let apple = format!(
            "<div>Ok</div><blockquote type=\"cite\"><div>{}</div></blockquote>",
            "word ".repeat(120)
        );
        assert!(fold_quotes(&apple, false, "").contains(
            "<div>Ok</div><details class=\"hb-quote\" id=\"hb-quote-0\"><summary></summary><blockquote type=\"cite\">"
        ));
        // Short quotes, `<blockquotes>` and `<divider>` are not folded.
        for html in [
            "<p>Ok</p><blockquote>Is 9 good?</blockquote>",
            "<blockquotes>x</blockquotes>",
            "<div class=\"gmail_quote\">short</div>",
            "<blockquote>never closes",
        ] {
            assert_eq!(fold_quotes(html, false, ""), html);
        }
    }

    #[test]
    fn broken_html_never_panics() {
        let samples = [
            "<",
            "<<",
            "<!doctype",
            "<!DOCTYPE",
            "<link",
            "<a href=",
            "url(",
            "\u{feff}<!doctype x",
            "<é>",
            "src=\"\u{1F600}",
            "<link\u{1F600}>",
            "<!--<link href=//x>-->",
            "<blockquote>",
            "<blockquote></blockquote></blockquote>",
            "<div class=gmail_quote><div></div",
            "<blockquote>é<blockquote>\u{1F600}</blockquote",
        ];
        for s in samples {
            let _ = shows_html(&body(Some("t"), Some(s)));
            let _ = has_remote_content(s);
            let _ = document(s, false, "", false);
            for cut in 0..s.len() {
                if let Some(part) = s.get(..cut) {
                    let _ = document(part, true, "", false);
                    let _ = has_remote_content(part);
                }
            }
        }
    }
}
