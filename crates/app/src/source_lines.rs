//! `SourceLines` (QML): the lines of a message's source, or of one of its parts, as a list model.
//! A row is a line or a fold (the rest of a long base64 body). The text of a row is made when it
//! shows, so a message of 25 MB opens at once. A search runs on a worker thread.

mod text;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qpoint.h");
        type QPoint = cxx_qt_lib::QPoint;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        // The colors of the pieces (`text::Colors`) as JSON, bound to the theme.
        #[qproperty(QString, colors, READ, WRITE = set_colors, NOTIFY)]
        // What the search looks for; empty for none.
        #[qproperty(QString, query, READ, WRITE = set_query, NOTIFY)]
        // The places it found (at most 9,999), and the one the person is at (from 1; 0: none).
        #[qproperty(i32, matches, READ, NOTIFY)]
        #[qproperty(i32, current, READ, NOTIFY)]
        // The characters of the longest line that shows, for a view that does not wrap.
        #[qproperty(i32, columns, READ, NOTIFY)]
        type SourceLines = super::SourceLinesRust;

        fn set_colors(self: Pin<&mut SourceLines>, colors: QString);
        fn set_query(self: Pin<&mut SourceLines>, query: QString);

        /// Shows the whole source of the message `key` (`OriginalMessage.key`), or one part of
        /// it (`part` from 0): its decoded text, or its body as it was sent. `loaded` follows.
        #[qinvokable]
        fn show(self: Pin<&mut SourceLines>, key: i32, part: i32, decoded: bool);
        /// Shows the lines behind the fold in this row.
        #[qinvokable]
        fn unfold(self: Pin<&mut SourceLines>, row: i32);
        /// Goes to the next (1) or previous (-1) match, around the ends.
        #[qinvokable]
        fn step(self: Pin<&mut SourceLines>, by: i32);
        /// The row of the current match (x) and its place in the row (y); -1 when there is none.
        #[qinvokable]
        #[cxx_name = "currentPlace"]
        fn current_place(self: &SourceLines) -> QPoint;
        /// The row that shows the byte `at` of the source.
        #[qinvokable]
        #[cxx_name = "rowAt"]
        fn row_at(self: &SourceLines, at: f64) -> i32;
        /// The source between two places (a row, and UTF-16 units in it), folded lines too.
        #[qinvokable]
        fn text(self: &SourceLines, row: i32, place: i32, to_row: i32, to_place: i32) -> QString;
        /// Puts `text` of the same places on the clipboard.
        #[qinvokable]
        fn copy(self: &SourceLines, row: i32, place: i32, to_row: i32, to_place: i32);

        /// Other lines are in the model.
        #[qsignal]
        fn loaded(self: Pin<&mut SourceLines>);
        /// The search has its answer.
        #[qsignal]
        fn searched(self: Pin<&mut SourceLines>);
    }

    impl cxx_qt::Threading for SourceLines {}

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginResetModel"]
        fn begin_reset_model(self: Pin<&mut SourceLines>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        fn end_reset_model(self: Pin<&mut SourceLines>);
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        fn begin_insert_rows(
            self: Pin<&mut SourceLines>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endInsertRows"]
        fn end_insert_rows(self: Pin<&mut SourceLines>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        fn begin_remove_rows(
            self: Pin<&mut SourceLines>,
            parent: &QModelIndex,
            first: i32,
            last: i32,
        );
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        fn end_remove_rows(self: Pin<&mut SourceLines>);
        #[inherit]
        fn index(self: &SourceLines, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[cxx_name = "dataChanged"]
        #[inherit]
        #[qsignal]
        fn data_changed(
            self: Pin<&mut SourceLines>,
            top_left: &QModelIndex,
            bottom_right: &QModelIndex,
            roles: &QList_i32,
        );

        #[cxx_override]
        fn data(self: &SourceLines, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &SourceLines) -> QHash_i32_QByteArray;
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &SourceLines, parent: &QModelIndex) -> i32;
    }
}

use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QPoint, QString, QVariant,
};
use hyperbox_mime::Original;
use hyperbox_mime::original::lines::{Match, What};
use text::Colors;

use crate::original_message::shared;

/// Qt's first role for a model's own use.
const USER_ROLE: i32 = 0x0100;
/// The line number, empty for the rest of a long line.
const NUMBER: i32 = USER_ROLE;
const HTML: i32 = USER_ROLE + 1;
/// A line that starts a part has room above it.
const PART: i32 = USER_ROLE + 2;
/// The lines and the bytes of a fold; 0 for a line.
const FOLD_LINES: i32 = USER_ROLE + 3;
const FOLD_BYTES: i32 = USER_ROLE + 4;
const ROLES: [(i32, &str); 5] = [
    (NUMBER, "number"),
    (HTML, "html"),
    (PART, "part"),
    (FOLD_LINES, "foldLines"),
    (FOLD_BYTES, "foldBytes"),
];

#[derive(Debug, Clone, PartialEq)]
enum Row {
    Line(usize),
    Fold(Range<usize>),
}

impl Row {
    fn first(&self) -> usize {
        match self {
            Row::Line(line) => *line,
            Row::Fold(lines) => lines.start,
        }
    }
}

/// The lines on show: of a whole message, or of one part.
struct Page {
    original: Arc<Original>,
    rows: Vec<Row>,
    /// What the line numbers start after: a part counts from 1.
    before: usize,
}

impl Page {
    fn new(original: Arc<Original>, lines: Range<usize>) -> Self {
        let mut rows = Vec::new();
        let mut at = lines.start;
        for fold in &original.folds {
            if fold.start < at || fold.end > lines.end {
                continue;
            }
            rows.extend((at..fold.start).map(Row::Line));
            rows.push(Row::Fold(fold.clone()));
            at = fold.end;
        }
        rows.extend((at..lines.end).map(Row::Line));
        let before = (original.lines[lines].iter())
            .find(|l| l.number > 0)
            .map_or(0, |l| l.number - 1);
        Self {
            original,
            rows,
            before,
        }
    }

    fn whole(original: Arc<Original>) -> Self {
        let lines = 0..original.lines.len();
        Self::new(original, lines)
    }

    /// The body of a part as it was sent.
    fn sent(original: Arc<Original>, part: usize) -> Option<Self> {
        let body = original.parts.get(part)?.body.clone();
        let lines = original.lines.partition_point(|l| l.start < body.start)
            ..original.lines.partition_point(|l| l.start < body.end);
        Some(Self::new(original, lines))
    }

    /// The row that shows `line`.
    fn row_of(&self, line: usize) -> usize {
        self.rows
            .partition_point(|r| r.first() <= line)
            .saturating_sub(1)
    }

    fn columns(&self) -> usize {
        (self.rows.iter())
            .filter_map(|r| match r {
                Row::Line(line) => Some(*line),
                Row::Fold(_) => None,
            })
            .map(|line| {
                let l = &self.original.lines[line];
                l.end - l.start
            })
            .max()
            .unwrap_or(0)
    }

    fn text(&self, from: (usize, usize), to: (usize, usize)) -> String {
        let mut out = String::new();
        let mut first = true;
        for (at, row) in (self.rows.iter().enumerate())
            .take(to.0.saturating_add(1))
            .skip(from.0)
        {
            let lines = match row {
                Row::Line(line) => *line..line + 1,
                Row::Fold(lines) => lines.clone(),
            };
            for line in lines {
                // The rest of a long line is one line of the source.
                if !first && self.original.lines[line].number > 0 {
                    out.push('\n');
                }
                first = false;
                let text = self.original.text(line);
                let whole = matches!(row, Row::Fold(_));
                let start = if at == from.0 && !whole { from.1 } else { 0 };
                let end = (at == to.0 && !whole).then_some(to.1);
                out.push_str(text::cut(&text, start, end));
            }
        }
        out
    }
}

#[derive(Default)]
pub struct SourceLinesRust {
    colors: QString,
    query: QString,
    matches: i32,
    current: i32,
    columns: i32,
    ink: Colors,
    page: Option<Page>,
    found: Vec<Match>,
    /// Drops a late answer: of other lines, of another search.
    shows: u64,
    searches: u64,
}

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

impl qobject::SourceLines {
    fn show(mut self: Pin<&mut Self>, key: i32, part: i32, decoded: bool) {
        let asked = {
            let mut rust = self.as_mut().rust_mut();
            rust.shows += 1;
            rust.shows
        };
        let Some(original) = shared(key) else {
            return self.set_page(None);
        };
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let page = match usize::try_from(part) {
                Err(_) => Some(Page::whole(original)),
                Ok(part) if decoded => original.decoded(part).map(Arc::new).map(Page::whole),
                Ok(part) => Page::sent(original, part),
            };
            let _ = qt.queue(move |this| {
                if this.shows == asked {
                    this.set_page(page);
                }
            });
        });
    }

    fn set_page(mut self: Pin<&mut Self>, page: Option<Page>) {
        self.as_mut().begin_reset_model();
        {
            let mut rust = self.as_mut().rust_mut();
            rust.columns = page.as_ref().map_or(0, |p| count(p.columns()));
            rust.page = page;
            rust.found.clear();
        }
        self.as_mut().end_reset_model();
        self.as_mut().columns_changed();
        self.as_mut().loaded();
        self.search();
    }

    fn set_colors(mut self: Pin<&mut Self>, colors: QString) {
        if self.colors == colors {
            return;
        }
        {
            let mut rust = self.as_mut().rust_mut();
            rust.ink = Colors::read(&colors.to_string());
            rust.colors = colors;
        }
        self.as_mut().colors_changed();
        self.texts_changed();
    }

    fn set_query(mut self: Pin<&mut Self>, query: QString) {
        if self.query == query {
            return;
        }
        self.as_mut().rust_mut().query = query;
        self.as_mut().query_changed();
        self.search();
    }

    fn search(mut self: Pin<&mut Self>) {
        let asked = {
            let mut rust = self.as_mut().rust_mut();
            rust.searches += 1;
            rust.searches
        };
        let query = self.query.to_string();
        let original = self.page.as_ref().map(|p| Arc::clone(&p.original));
        let Some(original) = original.filter(|_| !query.is_empty()) else {
            return self.set_found(Vec::new());
        };
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let found = original.find(&query);
            let _ = qt.queue(move |this| {
                if this.searches == asked {
                    this.set_found(found);
                }
            });
        });
    }

    fn set_found(mut self: Pin<&mut Self>, found: Vec<Match>) {
        if found.is_empty() && self.found.is_empty() && self.matches == 0 {
            return self.searched();
        }
        {
            let mut rust = self.as_mut().rust_mut();
            rust.matches = count(found.len());
            rust.current = i32::from(!found.is_empty());
            rust.found = found;
        }
        self.as_mut().matches_changed();
        self.as_mut().current_changed();
        self.as_mut().texts_changed();
        self.searched();
    }

    fn step(mut self: Pin<&mut Self>, by: i32) {
        if self.matches == 0 {
            return;
        }
        let next = (self.current - 1 + by).rem_euclid(self.matches) + 1;
        self.as_mut().rust_mut().current = next;
        self.as_mut().current_changed();
        self.texts_changed();
    }

    /// Every row makes its text again: the view asks only for the rows on screen.
    fn texts_changed(mut self: Pin<&mut Self>) {
        let rows = self.row_count(&QModelIndex::default());
        if rows == 0 {
            return;
        }
        let first = self.index(0, 0, &QModelIndex::default());
        let last = self.index(rows - 1, 0, &QModelIndex::default());
        let mut roles = QList::default();
        roles.append(HTML);
        self.as_mut().data_changed(&first, &last, &roles);
    }

    fn unfold(mut self: Pin<&mut Self>, row: i32) {
        let Some(at) = usize::try_from(row).ok() else {
            return;
        };
        let Some(Row::Fold(lines)) = (self.page.as_ref()).and_then(|p| p.rows.get(at)).cloned()
        else {
            return;
        };
        let parent = QModelIndex::default();
        self.as_mut().begin_remove_rows(&parent, row, row);
        if let Some(page) = &mut self.as_mut().rust_mut().page {
            page.rows.remove(at);
        }
        self.as_mut().end_remove_rows();
        let last = row + count(lines.len()) - 1;
        self.as_mut().begin_insert_rows(&parent, row, last);
        if let Some(page) = &mut self.as_mut().rust_mut().page {
            page.rows.splice(at..at, lines.map(Row::Line));
        }
        self.as_mut().end_insert_rows();
        let columns = self.page.as_ref().map_or(0, |p| count(p.columns()));
        if columns != self.columns {
            self.as_mut().rust_mut().columns = columns;
            self.columns_changed();
        }
    }

    fn at_current(&self) -> Option<&Match> {
        self.found.get(usize::try_from(self.current - 1).ok()?)
    }

    fn current_place(&self) -> QPoint {
        match (&self.page, self.at_current()) {
            (Some(page), Some(m)) => QPoint::new(
                count(page.row_of(m.line)),
                count(text::place(&page.original.text(m.line), m.start)),
            ),
            _ => QPoint::new(-1, -1),
        }
    }

    fn row_at(&self, at: f64) -> i32 {
        (self.page.as_ref()).map_or(-1, |p| {
            count(p.row_of(p.original.line_at(at.max(0.0) as usize)))
        })
    }

    fn text(&self, row: i32, place: i32, to_row: i32, to_place: i32) -> QString {
        let at = |n: i32| usize::try_from(n).unwrap_or(0);
        let text = (self.page.as_ref())
            .map(|p| p.text((at(row), at(place)), (at(to_row), at(to_place))))
            .unwrap_or_default();
        QString::from(&text)
    }

    fn copy(&self, row: i32, place: i32, to_row: i32, to_place: i32) {
        crate::original_message::qobject::hyperbox_app_copy_text(
            &self.text(row, place, to_row, to_place),
        );
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let row = usize::try_from(index.row())
            .ok()
            .and_then(|r| Some((self.page.as_ref()?, self.page.as_ref()?.rows.get(r)?)));
        let Some((page, row)) = row else {
            return QVariant::default();
        };
        let lines = &page.original.lines;
        match (role, row) {
            (NUMBER, Row::Line(line)) if lines[*line].number > 0 => QVariant::from(&QString::from(
                &(lines[*line].number - page.before).to_string(),
            )),
            (NUMBER, _) => QVariant::from(&QString::default()),
            (HTML, Row::Line(line)) => {
                let from = self.found.partition_point(|m| m.line < *line);
                let to = self.found.partition_point(|m| m.line <= *line);
                QVariant::from(&QString::from(&text::html(
                    &page.original,
                    *line,
                    &self.ink,
                    &self.found[from..to],
                    self.at_current(),
                )))
            }
            (HTML, _) => QVariant::from(&QString::default()),
            (PART, Row::Line(line)) => QVariant::from(
                &(lines[*line].what == What::Boundary
                    && !page.original.text(*line).trim_end().ends_with("--")),
            ),
            (PART, _) => QVariant::from(&false),
            (FOLD_LINES, Row::Fold(range)) => QVariant::from(&count(
                lines[range.clone()].iter().filter(|l| l.number > 0).count(),
            )),
            (FOLD_BYTES, Row::Fold(range)) => {
                QVariant::from(&((lines[range.end - 1].end - lines[range.start].start) as f64))
            }
            (FOLD_LINES, _) => QVariant::from(&0),
            (FOLD_BYTES, _) => QVariant::from(&0.0),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut names = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in ROLES {
            names.insert(role, QByteArray::from(name));
        }
        names
    }

    fn row_count(&self, parent: &QModelIndex) -> i32 {
        if parent.is_valid() {
            0
        } else {
            self.page.as_ref().map_or(0, |p| count(p.rows.len()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail() -> Arc<Original> {
        let base64 = "JVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcKJVBERi0xLjcK\r\n".repeat(9);
        let raw = format!(
            "Content-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\nContent-Type: text/html\r\n\
             Content-Transfer-Encoding: quoted-printable\r\n\r\n<p title=3D\"a\">caf=C3=A9</p>\r\n\
             two\r\n--b\r\nContent-Type: application/pdf\r\nContent-Transfer-Encoding: base64\r\n\r\n\
             {base64}--b--\r\n"
        );
        Arc::new(Original::read(raw.into_bytes(), None))
    }

    #[test]
    fn a_fold_is_one_row_and_its_lines_are_in_a_copy() {
        let page = Page::whole(mail());
        let fold = (page.rows.iter())
            .position(|r| matches!(r, Row::Fold(_)))
            .expect("the base64 folds");
        assert!(page.rows.len() < page.original.lines.len());
        // A line behind the fold is at the fold, the next one after it.
        let Row::Fold(lines) = &page.rows[fold] else {
            unreachable!()
        };
        assert_eq!(page.row_of(lines.start + 3), fold);
        assert_eq!(page.row_of(lines.end), fold + 1);
        let copy = page.text((fold - 1, 4), (fold + 1, 2));
        assert_eq!(copy.lines().count(), 1 + lines.len() + 1);
        assert!(copy.starts_with("Ri0x") && copy.ends_with("\n--"), "{copy}");
    }

    #[test]
    fn a_part_counts_its_lines_from_one() {
        let o = mail();
        let sent = Page::sent(Arc::clone(&o), 1).unwrap();
        assert_eq!(
            sent.original.lines[sent.rows[0].first()].number - sent.before,
            1
        );
        assert_eq!(
            sent.text((0, 0), (9, 99)).trim_end(),
            "<p title=3D\"a\">caf=C3=A9</p>\ntwo"
        );
        let decoded = Page::whole(Arc::new(o.decoded(1).unwrap()));
        assert_eq!(decoded.before, 0);
        assert_eq!(
            decoded.text((0, 0), (9, 99)).trim_end(),
            "<p title=\"a\">café</p>\ntwo"
        );
        assert!(Page::sent(o, 9).is_none());
    }

    #[test]
    fn a_long_line_copies_as_one() {
        let o = Original::read(
            format!("\r\n{}\r\nend\r\n", "x".repeat(2500)).into_bytes(),
            None,
        );
        let page = Page::whole(Arc::new(o));
        let copy = page.text((1, 10), (4, 3));
        assert_eq!(copy.lines().count(), 2);
        assert_eq!(copy.lines().next().unwrap().len(), 2490);
        assert_eq!(page.columns(), 1000);
    }
}
