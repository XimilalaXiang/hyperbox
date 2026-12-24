//! The text of one source line for a rich `TextEdit`, and the places in it. A place is counted in
//! UTF-16 units, as Qt counts, and the shown text has the same units as the source: what must not
//! act (a control character, one that turns the direction) shows as U+FFFD, one for one.

use std::ops::Range;

use hyperbox_mime::original::Original;
use hyperbox_mime::original::lines::{Class, Match};
use serde::Deserialize;

/// The colors of the pieces, from the theme (`#rrggbb`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Colors {
    pub name: String,
    pub attr: String,
    pub value: String,
    pub mark: String,
    pub dim: String,
    /// The places a search found, and the one the person is at.
    pub found: String,
    pub on_found: String,
    pub current: String,
    pub on_current: String,
}

impl Colors {
    pub fn read(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    fn of(&self, class: Class) -> &str {
        match class {
            Class::Plain => "",
            Class::Name => &self.name,
            Class::Attr => &self.attr,
            Class::Value => &self.value,
            Class::Mark => &self.mark,
            Class::Dim => &self.dim,
        }
    }
}

/// The line as HTML. `found` are the matches in it, `current` the one the person is at.
pub fn html(
    original: &Original,
    line: usize,
    colors: &Colors,
    found: &[Match],
    current: Option<&Match>,
) -> String {
    let text = original.text(line);
    let mut out = String::with_capacity(text.len() * 2);
    let mut at = 0;
    let piece = |out: &mut String, range: Range<usize>, class: Class| {
        let mut from = range.start;
        // The matches cut the piece: their colors win.
        for m in found
            .iter()
            .filter(|m| m.end > range.start && m.start < range.end)
        {
            let hit = m.start.max(range.start)..m.end.min(range.end);
            span(out, &text[from..hit.start], colors.of(class), "");
            let (ink, ground) = if current == Some(m) {
                (&colors.on_current, &colors.current)
            } else {
                (&colors.on_found, &colors.found)
            };
            span(out, &text[hit.clone()], ink, ground);
            from = hit.end;
        }
        span(out, &text[from..range.end], colors.of(class), "");
    };
    for (range, class) in original.pieces(line) {
        piece(&mut out, at..range.start, Class::Plain);
        at = range.end;
        piece(&mut out, range, class);
    }
    piece(&mut out, at..text.len(), Class::Plain);
    out
}

fn span(out: &mut String, text: &str, ink: &str, ground: &str) {
    if text.is_empty() {
        return;
    }
    let styled = !ink.is_empty();
    if styled {
        out.push_str("<span style=\"color:");
        out.push_str(ink);
        if !ground.is_empty() {
            out.push_str(";background-color:");
            out.push_str(ground);
        }
        out.push_str("\">");
    }
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push('\t'),
            c if acts(c) => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    if styled {
        out.push_str("</span>");
    }
}

/// A character that changes how the text around it shows, or ends the line in Qt.
fn acts(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{fdd0}'..='\u{fdef}'
            | '\u{fffe}' | '\u{ffff}')
}

/// The part of `text` between two places in UTF-16 units; `None` is the end.
pub fn cut(text: &str, from: usize, to: Option<usize>) -> &str {
    let byte = |place: usize| {
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if units >= place {
                return i;
            }
            units += c.len_utf16();
        }
        text.len()
    };
    let end = to.map_or(text.len(), byte);
    &text[byte(from).min(end)..end]
}

/// The place in UTF-16 units of a byte offset.
pub fn place(text: &str, byte: usize) -> usize {
    text.get(..byte)
        .map_or(0, |t| t.chars().map(char::len_utf16).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colors() -> Colors {
        Colors::read(
            r##"{"name":"#n","attr":"#a","value":"#v","mark":"#m","dim":"#d",
                "found":"#f","onFound":"#F","current":"#c","onCurrent":"#C"}"##,
        )
    }

    fn message(text: &str) -> Original {
        Original::read(text.replace('\n', "\r\n").into_bytes(), None)
    }

    #[test]
    fn a_header_has_the_colors_of_the_theme() {
        let o = message("From: Lina <lina@example.com>\n\nHi\n");
        assert_eq!(
            html(&o, 0, &colors(), &[], None),
            "<span style=\"color:#n\">From:</span> Lina \
             <span style=\"color:#v\">&lt;lina@example.com&gt;</span>"
        );
    }

    #[test]
    fn a_match_wins_over_the_colors_under_it() {
        let o = message("From: Lina <lina@example.com>\n\nHi\n");
        let found = o.find("lina");
        assert_eq!(found.len(), 2);
        assert_eq!(
            html(&o, 0, &colors(), &found, Some(&found[1])),
            "<span style=\"color:#n\">From:</span> \
             <span style=\"color:#F;background-color:#f\">Lina</span> \
             <span style=\"color:#v\">&lt;</span>\
             <span style=\"color:#C;background-color:#c\">lina</span>\
             <span style=\"color:#v\">@example.com&gt;</span>"
        );
    }

    #[test]
    fn nothing_in_the_source_is_markup_or_acts() {
        let o = message("Subject: <b>&amp;</b> a\u{202e}b\u{0}c\"\n\n<script>\n");
        let shown = html(&o, 0, &Colors::default(), &[], None);
        assert_eq!(
            shown,
            "Subject: &lt;b&gt;&amp;amp;&lt;/b&gt; a\u{fffd}b\u{fffd}c&quot;"
        );
        assert_eq!(html(&o, 2, &Colors::default(), &[], None), "&lt;script&gt;");
    }

    #[test]
    fn places_are_utf16_units() {
        let text = "a🙂é b";
        assert_eq!(cut(text, 1, Some(3)), "🙂");
        assert_eq!(cut(text, 3, None), "é b");
        assert_eq!(cut(text, 9, None), "");
        assert_eq!(cut(text, 4, Some(2)), "");
        assert_eq!(place(text, text.find('é').unwrap()), 3);
        assert_eq!(place(text, 2), 0, "inside a character");
    }
}
