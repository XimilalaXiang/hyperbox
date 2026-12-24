//! The MIME tree of a message, and which bytes of the source each part is.

use std::ops::Range;

use mail_parser::{Encoding, Message, MessageParser, MimeHeaders, PartType};

/// What the bytes of a region of the source are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Header,
    Text,
    /// `true`: quoted-printable, so `=3D` is an equals sign.
    Html(bool),
    Base64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub bytes: Range<usize>,
    pub kind: Kind,
}

/// One part, in the order of the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Its number in the parsed message.
    id: usize,
    pub depth: usize,
    pub multipart: bool,
    /// `text/html`, in lowercase.
    pub mime: String,
    /// The value of its Content-Type field on one line, or the type a part without one has.
    pub content_type: String,
    /// The value of its Content-Transfer-Encoding field, in lowercase; empty when it has none.
    pub encoding: String,
    pub disposition: String,
    /// The name of a file, empty when the part names none.
    pub name: String,
    /// The part's header and body in the source.
    pub header: Range<usize>,
    pub body: Range<usize>,
    /// The size of its decoded bytes.
    pub size: usize,
    /// The reader shows it as the message.
    pub shown: bool,
    /// Its bytes are text to read (`text/*`).
    pub text: bool,
}

/// An attached message in an attached message …: no real mail goes deeper.
const MAX_NESTING: usize = 5;
/// More parts than this are left out of the tree: no real mail has them.
const MAX_PARTS: usize = 2000;

pub(super) fn read(raw: &[u8]) -> (Vec<Part>, Vec<Region>) {
    let mut regions = Vec::new();
    let Some(message) = parse(raw) else {
        return (Vec::new(), regions);
    };
    let mut parts = Vec::new();
    walk(raw, &message, 0, 0, &mut parts);
    region(raw, 0, 0, &mut regions);
    regions.sort_by_key(|r| r.bytes.start);
    // Broken MIME can give regions that overlap: the first one keeps its bytes.
    let mut end = 0;
    regions.retain_mut(|r| {
        r.bytes.start = r.bytes.start.max(end);
        end = end.max(r.bytes.end);
        r.bytes.start < r.bytes.end
    });
    (parts, regions)
}

fn parse(raw: &[u8]) -> Option<Message<'_>> {
    MessageParser::default()
        .parse(raw)
        .filter(|m| !m.parts.is_empty())
}

/// `from..to` inside `raw`, whatever the parser said.
fn range(raw: &[u8], from: u32, to: u32) -> Range<usize> {
    let from = (from as usize).min(raw.len());
    from..(to as usize).clamp(from, raw.len())
}

fn walk(raw: &[u8], m: &Message<'_>, id: usize, depth: usize, out: &mut Vec<Part>) {
    let Some(part) = m.parts.get(id).filter(|_| out.len() < MAX_PARTS) else {
        return;
    };
    let multipart = matches!(part.body, PartType::Multipart(_));
    let field = |name: &str| {
        (m.parts[id].headers.iter())
            .find(|h| h.name().eq_ignore_ascii_case(name))
            .map(|h| one_line(&raw[range(raw, h.offset_start(), h.offset_end())]))
            .unwrap_or_default()
    };
    let mime = match (part.content_type(), &part.body) {
        (Some(t), _) => match t.subtype() {
            Some(s) => format!("{}/{s}", t.ctype()).to_ascii_lowercase(),
            None => t.ctype().to_ascii_lowercase(),
        },
        (None, PartType::Message(_)) => "message/rfc822".into(),
        (None, _) => "text/plain".into(),
    };
    let content_type = match field("Content-Type") {
        t if t.is_empty() => mime.clone(),
        t => t,
    };
    let shown = (m.text_body.iter())
        .chain(&m.html_body)
        .any(|&b| b as usize == id)
        && part.attachment_name().is_none();
    // Of a plain and an HTML version, the reader shows the HTML.
    let shown = shown
        && (matches!(part.body, PartType::Html(_))
            || !(m.html_body.iter()).any(|&b| {
                matches!(
                    m.parts.get(b as usize).map(|p| &p.body),
                    Some(PartType::Html(_))
                )
            }));
    out.push(Part {
        id,
        depth,
        multipart,
        text: matches!(part.body, PartType::Text(_) | PartType::Html(_)),
        mime,
        content_type,
        encoding: field("Content-Transfer-Encoding").to_ascii_lowercase(),
        disposition: field("Content-Disposition"),
        name: part.attachment_name().unwrap_or_default().to_owned(),
        header: range(raw, part.offset_header, part.offset_body),
        body: range(raw, part.offset_body, part.offset_end),
        size: if multipart { 0 } else { part.contents().len() },
        shown,
    });
    if let PartType::Multipart(children) = &part.body {
        for &child in children {
            // A child comes after its parent, so a broken tree cannot loop.
            if child as usize > id {
                walk(raw, m, child as usize, depth + 1, out);
            }
        }
    }
}

/// A header field on one line.
fn one_line(value: &[u8]) -> String {
    String::from_utf8_lossy(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The regions of the message at `at` in `whole`.
fn region(whole: &[u8], at: usize, nesting: usize, out: &mut Vec<Region>) {
    let raw = &whole[at..];
    let Some(m) = parse(raw) else { return };
    for part in m.parts.iter().take(MAX_PARTS) {
        let mut add = |from, to, kind| {
            let r = range(raw, from, to);
            out.push(Region {
                bytes: at + r.start..at + r.end,
                kind,
            });
        };
        add(part.offset_header, part.offset_body, Kind::Header);
        let qp = part.encoding == Encoding::QuotedPrintable;
        let kind = match (&part.body, part.encoding) {
            (PartType::Multipart(_), _) => continue,
            (_, Encoding::Base64) => Kind::Base64,
            (PartType::Message(_), _) if nesting < MAX_NESTING => {
                let body = range(raw, part.offset_body, part.offset_end);
                // Only its own bytes: what follows it is the outer message's.
                region(&whole[..at + body.end], at + body.start, nesting + 1, out);
                continue;
            }
            (PartType::Html(_), _) => Kind::Html(qp),
            _ => Kind::Text,
        };
        add(part.offset_body, part.offset_end, kind);
    }
}

pub(super) fn bytes(raw: &[u8], part: &Part) -> Option<Vec<u8>> {
    // The bytes as sent: the parser turns text into UTF-8 and a saved file must not change.
    let message = parse(raw)?;
    let parsed = message.parts.get(part.id)?;
    match &parsed.body {
        PartType::Multipart(_) => Some(raw[part.body.clone()].to_vec()),
        PartType::Text(_) | PartType::Html(_) => {
            let body = &raw[part.body.clone()];
            match parsed.encoding {
                Encoding::None => Some(body.to_vec()),
                Encoding::Base64 => mail_parser::decoders::base64::base64_decode(body),
                Encoding::QuotedPrintable => {
                    mail_parser::decoders::quoted_printable::quoted_printable_decode(body)
                }
            }
            .or_else(|| Some(parsed.contents().to_vec()))
        }
        _ => Some(parsed.contents().to_vec()),
    }
}

pub(super) fn text(raw: &[u8], part: &Part) -> Option<String> {
    let message = parse(raw)?;
    match &message.parts.get(part.id)?.body {
        PartType::Text(t) | PartType::Html(t) => Some(t.to_string()),
        _ => None,
    }
}
