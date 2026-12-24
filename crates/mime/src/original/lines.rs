//! The lines of the source, and what each piece of a line is. The index of a large message is
//! small (its base64 is a few numbers per line), and the pieces of a line are made when it shows.

use std::ops::Range;

use super::Original;
use super::parts::{Kind, Region};

/// A line longer than this shows as several: one row of a million characters stops the app.
pub const MAX_LINE: usize = 1000;
/// Base64 with more lines than this folds after its first line.
const FOLD_OVER: usize = 4;
/// Places a search finds at most.
pub const MAX_MATCHES: usize = 9_999;

/// What a line is, and for HTML where in it the line starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The first line of a header field. `true`: its value has parameters and addresses;
    /// `false`: it is words for people (a subject).
    Field(bool),
    /// A later line of a field, or the rest of a long one.
    More(bool),
    Boundary,
    Text,
    Html {
        state: Html,
        qp: bool,
    },
    Base64,
    /// Between the parts: a note for old mail apps, or an empty line.
    Outside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    /// The bytes of the line, without its line end.
    pub start: usize,
    pub end: usize,
    /// Its number from 1; 0 for the rest of a long line.
    pub number: usize,
    pub what: What,
}

/// What a piece of a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Plain values.
    Plain,
    /// A header name, an HTML tag.
    Name,
    /// A parameter, an attribute.
    Attr,
    /// An address, a quoted string, an IP address.
    Value,
    /// A MIME boundary.
    Mark,
    /// A comment, encoded data.
    Dim,
}

/// A place a search found: byte offsets in [`Original::text`] of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

/// Where in HTML a line starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Html {
    #[default]
    Text,
    /// In a tag, before an attribute.
    Tag,
    /// After an attribute's equals sign.
    Equals,
    /// In a value in these quotes.
    Quoted(u8),
    Comment,
    /// In `<!doctype …>`.
    Declaration,
}

pub(super) fn index(raw: &[u8], regions: &[Region]) -> (Vec<Line>, Vec<Range<usize>>) {
    let mut lines: Vec<Line> = Vec::new();
    let mut folds = Vec::new();
    let (mut start, mut number, mut at) = (0, 0, 0);
    let mut words = true;
    let mut html = Html::default();
    let mut base64: Option<(usize, usize)> = None;
    while start < raw.len() {
        let next = raw[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(raw.len(), |i| start + i + 1);
        let mut end = next;
        if raw[start..end].ends_with(b"\n") {
            end -= 1;
        }
        if raw[start..end].ends_with(b"\r") {
            end -= 1;
        }
        while regions.get(at).is_some_and(|r| r.bytes.end <= start) {
            at += 1;
            html = Html::default();
        }
        let kind = regions
            .get(at)
            .filter(|r| r.bytes.contains(&start))
            .map(|r| r.kind);
        // Base64 without lines after its last one ends its fold.
        if base64.is_some_and(|(region, _)| kind != Some(Kind::Base64) || region != at) {
            fold(&mut folds, base64.take(), lines.len());
        }
        if kind == Some(Kind::Base64) && base64.is_none() {
            base64 = Some((at, lines.len()));
        }
        number += 1;
        let mut from = start;
        loop {
            let to = cut(raw, from, end);
            let first = from == start;
            let text = &raw[from..to];
            let what = match kind {
                Some(Kind::Header) if first && !matches!(text.first(), Some(b' ' | b'\t')) => {
                    words = structured(text);
                    What::Field(words)
                }
                Some(Kind::Header) => What::More(words),
                Some(Kind::Text) => What::Text,
                Some(Kind::Html(qp)) => {
                    let what = What::Html { state: html, qp };
                    html = html_pieces(text, html, qp, |_, _| {});
                    what
                }
                Some(Kind::Base64) => What::Base64,
                None if raw[start..end].starts_with(b"--") => What::Boundary,
                None => What::Outside,
            };
            lines.push(Line {
                start: from,
                end: to,
                number: if first { number } else { 0 },
                what,
            });
            if to == end {
                break;
            }
            from = to;
        }
        start = next;
    }
    fold(&mut folds, base64, lines.len());
    (lines, folds)
}

/// Folds the base64 lines from `block` to `end`, after the first one. The empty line that ends a
/// body stays out.
fn fold(folds: &mut Vec<Range<usize>>, block: Option<(usize, usize)>, end: usize) {
    if let Some((_, first)) = block
        && end - first > FOLD_OVER
    {
        folds.push(first + 1..end);
    }
}

/// The end of the piece of a line from `from`: at most [`MAX_LINE`] bytes, between characters.
fn cut(raw: &[u8], from: usize, end: usize) -> usize {
    if end - from <= MAX_LINE {
        return end;
    }
    let mut to = from + MAX_LINE;
    // At most three bytes of a UTF-8 character follow its first one.
    for _ in 0..3 {
        if raw[to] & 0xc0 != 0x80 {
            break;
        }
        to -= 1;
    }
    to
}

/// Whether the value of this field has parameters and addresses to color.
fn structured(line: &[u8]) -> bool {
    let name = line.split(|&b| b == b':').next().unwrap_or_default();
    ![b"subject".as_slice(), b"comments", b"keywords"]
        .iter()
        .any(|n| name.trim_ascii().eq_ignore_ascii_case(n))
}

impl Original {
    /// The pieces of a line, in order: byte ranges of [`Original::text`]. What is between them is
    /// [`Class::Plain`].
    pub fn pieces(&self, line: usize) -> Vec<(Range<usize>, Class)> {
        let Some(l) = self.lines.get(line) else {
            return Vec::new();
        };
        let text = self.text(line);
        let text = text.as_bytes();
        let mut out = Vec::new();
        let mut add = |r: Range<usize>, c| {
            if !r.is_empty() {
                out.push((r, c));
            }
        };
        match l.what {
            What::Field(rich) => {
                let name = text.iter().position(|&b| b == b':').map_or(0, |i| i + 1);
                add(0..name, Class::Name);
                if rich {
                    value_pieces(text, name, add);
                }
            }
            What::More(true) => value_pieces(text, 0, add),
            What::More(false) | What::Text => {}
            What::Html { state, qp } => {
                html_pieces(text, state, qp, add);
            }
            What::Boundary => add(0..text.len(), Class::Mark),
            What::Base64 | What::Outside => add(0..text.len(), Class::Dim),
        }
        out
    }
}

/// The pieces of a structured header value from `at`: parameters (`charset=`), quoted strings,
/// addresses and IP addresses.
fn value_pieces(text: &[u8], mut at: usize, mut add: impl FnMut(Range<usize>, Class)) {
    let word =
        |b: u8| b.is_ascii_alphanumeric() || b"._-+/@:%~!#$&*'^`{|}".contains(&b) || b >= 0x80;
    let mut boundary = false;
    while at < text.len() {
        let from = at;
        match text[at] {
            b'"' => {
                at += 1;
                while at < text.len() && text[at] != b'"' {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(text.len());
                let class = if boundary { Class::Mark } else { Class::Value };
                add(from..at, class);
                boundary = false;
            }
            open @ (b'<' | b'[') => {
                let close = if open == b'<' { b'>' } else { b']' };
                let end = text[at..]
                    .iter()
                    .position(|&b| b == close || b == b' ')
                    .filter(|&i| text[at + i] == close)
                    .map(|i| at + i + 1);
                match end {
                    Some(end) => {
                        add(at..end, Class::Value);
                        at = end;
                    }
                    None => at += 1,
                }
            }
            b if word(b) => {
                while at < text.len() && word(text[at]) {
                    at += 1;
                }
                let piece = &text[from..at];
                if text.get(at) == Some(&b'=') && piece.iter().all(|b| *b != b'@') {
                    add(from..at, Class::Attr);
                    boundary = piece.eq_ignore_ascii_case(b"boundary");
                    at += 1;
                } else if boundary {
                    add(from..at, Class::Mark);
                    boundary = false;
                } else if piece.contains(&b'@') || is_ip(piece) {
                    add(from..at, Class::Value);
                }
            }
            _ => at += 1,
        }
    }
}

fn is_ip(word: &[u8]) -> bool {
    std::str::from_utf8(word).is_ok_and(|w| w.parse::<std::net::IpAddr>().is_ok())
}

/// The pieces of a line of HTML that starts in `state`; the state at its end.
fn html_pieces(
    text: &[u8],
    mut state: Html,
    qp: bool,
    mut add: impl FnMut(Range<usize>, Class),
) -> Html {
    // A quoted-printable line that goes on ends with a lone "=".
    let soft = qp && text.ends_with(b"=");
    let end = text.len() - usize::from(soft);
    let find = |from: usize, what: &[u8]| {
        text[from..end]
            .windows(what.len())
            .position(|w| w == what)
            .map(|i| from + i)
    };
    let mut at = 0;
    while at < end {
        let from = at;
        match state {
            Html::Text => {
                let Some(open) = find(at, b"<") else { break };
                at = open;
                if text[at..end].starts_with(b"<!--") {
                    state = Html::Comment;
                } else if text[at..end].starts_with(b"<!") {
                    state = Html::Declaration;
                } else {
                    let name = text[at + 1..end]
                        .iter()
                        .position(|b| !(b.is_ascii_alphanumeric() || b"/:-".contains(b)))
                        .map_or(end, |i| at + 1 + i);
                    if name > at + 1 {
                        add(at..name, Class::Name);
                        state = Html::Tag;
                    }
                    at = name;
                }
            }
            Html::Comment | Html::Declaration => {
                let close: &[u8] = if state == Html::Comment { b"-->" } else { b">" };
                at = match find(at, close) {
                    Some(i) => {
                        state = Html::Text;
                        i + close.len()
                    }
                    None => end,
                };
                add(from..at, Class::Dim);
            }
            Html::Quoted(quote) => {
                at = match find(at, &[quote]) {
                    Some(i) => {
                        state = Html::Tag;
                        i + 1
                    }
                    None => end,
                };
                add(from..at, Class::Value);
            }
            Html::Equals => {
                if text[at].is_ascii_whitespace() {
                    at += 1;
                } else if matches!(text[at], b'"' | b'\'') {
                    let quote = text[at];
                    at = find(at + 1, &[quote]).map_or(end, |i| {
                        state = Html::Tag;
                        i + 1
                    });
                    if state == Html::Equals {
                        state = Html::Quoted(quote);
                    }
                    add(from..at, Class::Value);
                } else {
                    while at < end && !text[at].is_ascii_whitespace() && text[at] != b'>' {
                        at += 1;
                    }
                    add(from..at, Class::Value);
                    state = Html::Tag;
                }
            }
            Html::Tag => match text[at] {
                b'>' => {
                    at += 1;
                    add(from..at, Class::Name);
                    state = Html::Text;
                }
                b'/' => {
                    at += 1;
                    add(from..at, Class::Name);
                }
                b'=' => {
                    at += 1;
                    if qp && text[at..end].starts_with(b"3D") {
                        at += 2;
                    }
                    state = Html::Equals;
                }
                b if b.is_ascii_whitespace() => at += 1,
                _ => {
                    while at < end && !text[at].is_ascii_whitespace() && !b"=>/".contains(&text[at])
                    {
                        at += 1;
                    }
                    add(from..at, Class::Attr);
                }
            },
        }
    }
    if soft {
        add(end..text.len(), Class::Dim);
    }
    state
}

pub(super) fn find(original: &Original, needle: &str) -> Vec<Match> {
    let needle = needle.to_ascii_lowercase();
    let needle = needle.as_bytes();
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    for (line, l) in original.lines.iter().enumerate() {
        if l.what == What::Base64 || l.end - l.start < needle.len() {
            continue;
        }
        let text = original.text(line).to_ascii_lowercase();
        let text = text.as_bytes();
        let mut at = 0;
        while let Some(i) = position(&text[at..], needle) {
            let start = at + i;
            at = start + needle.len();
            out.push(Match {
                line,
                start,
                end: at,
            });
            if out.len() == MAX_MATCHES {
                return out;
            }
        }
    }
    out
}

fn position(text: &[u8], needle: &[u8]) -> Option<usize> {
    let first = needle[0];
    let mut at = 0;
    while at + needle.len() <= text.len() {
        at += text[at..].iter().position(|&b| b == first)?;
        if text[at..].starts_with(needle) {
            return Some(at);
        }
        at += 1;
    }
    None
}
