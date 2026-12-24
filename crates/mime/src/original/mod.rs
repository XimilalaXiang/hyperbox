//! A message as its bytes are, for people who want to see them: [`lines`] of the source with what
//! each piece of a line is (for the colors), the MIME tree ([`parts`]), what the receiving server
//! checked ([`checks`]) and the way the message came ([`path`]).
//!
//! Every byte is a stranger's: nothing here panics, and what a sender could write themselves is
//! never shown as the word of the receiving server.

pub mod checks;
pub mod lines;
pub mod parts;
pub mod path;

use std::ops::Range;
use std::sync::Arc;

use checks::Checks;
use lines::{Line, Match};
use parts::Part;
use path::Path;

/// One message, read once.
#[derive(Debug, Clone)]
pub struct Original {
    pub raw: Arc<[u8]>,
    pub lines: Vec<Line>,
    /// The base64 bodies whose lines stay folded, as ranges of `lines`.
    pub folds: Vec<Range<usize>>,
    /// The number of lines as an editor counts them.
    pub line_count: usize,
    pub parts: Vec<Part>,
    pub checks: Checks,
    pub path: Path,
}

impl Original {
    /// Reads `raw`. `authserv` is the authserv-id of the account's receiving server, when its
    /// provider documents one.
    pub fn read(raw: Vec<u8>, authserv: Option<&str>) -> Self {
        let raw: Arc<[u8]> = raw.into();
        let (parts, regions) = parts::read(&raw);
        let (lines, folds) = lines::index(&raw, &regions);
        let path = path::read(&raw);
        let checks = checks::read(&raw, authserv, &path);
        Self {
            line_count: lines.iter().filter(|l| l.number > 0).count(),
            lines,
            folds,
            parts,
            checks,
            path,
            raw,
        }
    }

    /// The decoded text of a text part, as an original of its own: one body, with no parts.
    pub fn decoded(&self, part: usize) -> Option<Self> {
        let kind = match self.parts.get(part)?.mime.as_str() {
            "text/html" => parts::Kind::Html(false),
            _ => parts::Kind::Text,
        };
        let raw: Arc<[u8]> = self.part_text(part)?.into_bytes().into();
        let body = parts::Region {
            bytes: 0..raw.len(),
            kind,
        };
        let (lines, folds) = lines::index(&raw, &[body]);
        Some(Self {
            line_count: lines.iter().filter(|l| l.number > 0).count(),
            lines,
            folds,
            parts: Vec::new(),
            checks: Checks::default(),
            path: Path::default(),
            raw,
        })
    }

    /// The line that holds the byte `at`.
    pub fn line_at(&self, at: usize) -> usize {
        self.lines
            .partition_point(|l| l.start <= at)
            .saturating_sub(1)
    }

    /// The text of a line as it shows: bytes that are no UTF-8 as U+FFFD.
    pub fn text(&self, line: usize) -> std::borrow::Cow<'_, str> {
        match self.lines.get(line) {
            Some(l) => String::from_utf8_lossy(&self.raw[l.start..l.end]),
            None => "".into(),
        }
    }

    /// Every place that `needle` is in, without case, in the order of the source; at most
    /// [`lines::MAX_MATCHES`]. Base64 is skipped: a word found there means nothing.
    pub fn find(&self, needle: &str) -> Vec<Match> {
        lines::find(self, needle)
    }

    /// The decoded bytes of a part.
    pub fn part_bytes(&self, part: usize) -> Option<Vec<u8>> {
        parts::bytes(&self.raw, self.parts.get(part)?)
    }

    /// The text of a text part, as its charset says.
    pub fn part_text(&self, part: usize) -> Option<String> {
        parts::text(&self.raw, self.parts.get(part)?)
    }
}

#[cfg(test)]
mod tests;
