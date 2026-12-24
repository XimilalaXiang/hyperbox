//! The checked Threads of a list (multi-select, Hyperbox UI ActionBar README):
//! the Threads in the order they were checked, the anchor of a Shift range, and a drag over the
//! checkboxes.

use std::collections::HashSet;

use hyperbox_core::contract::model::ThreadId;

#[derive(Default)]
pub(super) struct Selection {
    /// In check order: the last one is the top card of the reader's summary.
    checked: Vec<ThreadId>,
    set: HashSet<ThreadId>,
    /// The last Thread checked or unchecked one at a time; a range starts here.
    anchor: Option<ThreadId>,
    /// The checks from before the running Shift range. A range replaces the last one, so
    /// `Shift K` after `Shift J` shrinks it, and rows checked outside it stay checked.
    base: Option<Vec<ThreadId>>,
    /// The running drag over the checkboxes: the checks from before it, and whether it checks.
    drag: Option<Drag>,
}

struct Drag {
    base: Vec<ThreadId>,
    check: bool,
}

impl Selection {
    pub(super) fn contains(&self, id: ThreadId) -> bool {
        self.set.contains(&id)
    }

    pub(super) fn ids(&self) -> &[ThreadId] {
        &self.checked
    }

    pub(super) fn is_empty(&self) -> bool {
        self.checked.is_empty()
    }

    /// `X`, a click on the checkbox, `Ctrl` click: checks or unchecks one Thread.
    pub(super) fn toggle(&mut self, id: ThreadId) {
        if self.set.remove(&id) {
            self.checked.retain(|c| *c != id);
        } else {
            self.set.insert(id);
            self.checked.push(id);
        }
        self.anchor = Some(id);
        self.base = None;
        self.drag = None;
    }

    /// `Shift J`, `Shift K`, `Shift` click: checks the rows from the anchor to `to` in `order`
    /// (the list's rows). With no anchor in the list, `from` becomes the anchor.
    pub(super) fn range(&mut self, order: &[ThreadId], from: usize, to: usize) {
        if order.is_empty() {
            return;
        }
        let at = |id: ThreadId| order.iter().position(|o| *o == id);
        let to = to.min(order.len() - 1);
        self.drag = None;
        let anchor = match self.anchor.and_then(at) {
            Some(i) => i,
            None => {
                let i = from.min(order.len() - 1);
                self.anchor = Some(order[i]);
                self.base = None;
                i
            }
        };
        let base = self
            .base
            .get_or_insert_with(|| self.checked.clone())
            .clone();
        // From the anchor toward `to`, so the row the cursor reached is checked last.
        let span: Vec<ThreadId> = if anchor <= to {
            order[anchor..=to].to_vec()
        } else {
            order[to..=anchor].iter().rev().copied().collect()
        };
        let inside: HashSet<ThreadId> = span.iter().copied().collect();
        self.checked = base.into_iter().filter(|id| !inside.contains(id)).collect();
        self.checked.extend(span);
        self.set = self.checked.iter().copied().collect();
    }

    /// `Ctrl A` (every row of the list) and Select unread (the unread ones): replaces the checks
    /// with `order`. The first row counts as checked last, so the summary's deck shows the top of
    /// the list.
    pub(super) fn all(&mut self, order: &[ThreadId]) {
        self.checked = order.iter().rev().copied().collect();
        self.set = order.iter().copied().collect();
        self.base = None;
        self.drag = None;
    }

    /// A press on the checkbox of `order[from]` starts to drag. The drag checks rows when that
    /// row was not checked, and unchecks them when it was. The row becomes the anchor.
    pub(super) fn begin_drag(&mut self, order: &[ThreadId], from: usize) {
        let Some(&id) = order.get(from) else {
            return;
        };
        self.drag = Some(Drag {
            base: self.checked.clone(),
            check: !self.contains(id),
        });
        self.anchor = Some(id);
        self.base = None;
    }

    /// The drag reached `to`: the rows from the anchor to `to` take the drag's state, and every
    /// other row has its state from before the drag, so a drag back gives rows back.
    pub(super) fn drag_to(&mut self, order: &[ThreadId], to: usize) {
        let Some(drag) = &self.drag else {
            return;
        };
        let Some(from) = self.anchor.and_then(|a| order.iter().position(|o| *o == a)) else {
            return;
        };
        let to = to.min(order.len() - 1);
        // From the anchor toward `to`, so the row under the pointer is checked last.
        let span: Vec<ThreadId> = if from <= to {
            order[from..=to].to_vec()
        } else {
            order[to..=from].iter().rev().copied().collect()
        };
        let inside: HashSet<ThreadId> = span.iter().copied().collect();
        self.checked = drag
            .base
            .iter()
            .copied()
            .filter(|id| !inside.contains(id))
            .collect();
        if drag.check {
            self.checked.extend(span);
        }
        self.set = self.checked.iter().copied().collect();
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Drops the Threads the list no longer shows (an action took them out, a sync moved them).
    /// True when the selection changed.
    pub(super) fn retain(&mut self, shown: &HashSet<ThreadId>) -> bool {
        let before = self.checked.len();
        self.checked.retain(|id| shown.contains(id));
        if self.checked.len() == before {
            return false;
        }
        self.set.retain(|id| shown.contains(id));
        if let Some(base) = &mut self.base {
            base.retain(|id| shown.contains(id));
        }
        if let Some(drag) = &mut self.drag {
            drag.base.retain(|id| shown.contains(id));
        }
        if self.anchor.is_some_and(|id| !shown.contains(&id)) {
            self.anchor = None;
            self.base = None;
            self.drag = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[i64]) -> Vec<ThreadId> {
        v.iter().copied().map(ThreadId).collect()
    }

    fn checked(s: &Selection) -> Vec<i64> {
        s.ids().iter().map(|id| id.0).collect()
    }

    #[test]
    fn a_range_grows_and_shrinks_from_the_anchor_and_keeps_other_checks() {
        let order = ids(&[1, 2, 3, 4, 5, 6]);
        let mut s = Selection::default();
        s.toggle(ThreadId(6));
        s.toggle(ThreadId(2));
        // Shift J twice from row 2 (index 1), then Shift K once.
        s.range(&order, 1, 2);
        s.range(&order, 2, 3);
        assert_eq!(checked(&s), [6, 2, 3, 4]);
        s.range(&order, 3, 2);
        assert_eq!(checked(&s), [6, 2, 3]);
        // Past the anchor upward: the range turns around it.
        s.range(&order, 2, 0);
        assert_eq!(checked(&s), [6, 2, 1]);
    }

    #[test]
    fn a_range_with_no_anchor_starts_at_the_cursor() {
        let order = ids(&[1, 2, 3, 4]);
        let mut s = Selection::default();
        s.range(&order, 1, 2);
        assert_eq!(checked(&s), [2, 3]);
        // A toggle ends the range: the next range starts from the new anchor.
        s.toggle(ThreadId(4));
        s.range(&order, 3, 3);
        assert_eq!(checked(&s), [2, 3, 4]);
    }

    #[test]
    fn a_drag_checks_from_an_unchecked_row_and_gives_rows_back_when_it_turns() {
        let order = ids(&[1, 2, 3, 4, 5, 6]);
        let mut s = Selection::default();
        s.toggle(ThreadId(5));
        s.begin_drag(&order, 1);
        s.drag_to(&order, 1);
        assert_eq!(checked(&s), [5, 2]);
        s.drag_to(&order, 4);
        assert_eq!(checked(&s), [2, 3, 4, 5]);
        // Back past the start: rows 3 to 5 have their old state again (5 stays checked).
        s.drag_to(&order, 0);
        assert_eq!(checked(&s), [5, 2, 1]);
        // A Shift range after the drag starts from the drag's first row.
        s.range(&order, 0, 2);
        assert_eq!(checked(&s), [5, 1, 2, 3]);
    }

    #[test]
    fn a_drag_from_a_checked_row_unchecks() {
        let order = ids(&[1, 2, 3, 4, 5]);
        let mut s = Selection::default();
        s.all(&order);
        s.begin_drag(&order, 3);
        s.drag_to(&order, 1);
        assert_eq!(checked(&s), [5, 1]);
        s.drag_to(&order, 3);
        assert_eq!(checked(&s), [5, 3, 2, 1]);
        // A second drag from a row the first one unchecked checks again.
        s.drag_to(&order, 2);
        s.begin_drag(&order, 3);
        s.drag_to(&order, 4);
        assert_eq!(checked(&s), [2, 1, 4, 5]);
    }

    #[test]
    fn a_drag_ends_when_its_first_row_leaves_the_list() {
        let order = ids(&[1, 2, 3]);
        let mut s = Selection::default();
        s.begin_drag(&order, 0);
        s.drag_to(&order, 1);
        assert!(s.retain(&ids(&[2, 3]).into_iter().collect()));
        s.drag_to(&ids(&[2, 3]), 1);
        assert_eq!(checked(&s), [2]);
    }

    #[test]
    fn rows_that_leave_the_list_leave_the_selection() {
        let order = ids(&[1, 2, 3]);
        let mut s = Selection::default();
        s.all(&order);
        assert!(!s.retain(&ids(&[1, 2, 3]).into_iter().collect()));
        assert!(s.retain(&ids(&[3]).into_iter().collect()));
        assert_eq!(checked(&s), [3]);
        assert!(s.contains(ThreadId(3)) && !s.contains(ThreadId(1)));
        s.toggle(ThreadId(3));
        assert!(s.is_empty());
    }
}
