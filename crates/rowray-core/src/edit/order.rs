//! Adding and deleting rows: the order list and its changes (step 21).

use crate::edit::{Edits, RowId};

/// Rows taken out and put in by one step, with their logical positions. Applied forward:
/// `removed` go (positions in the list before, ascending), then `added` come in
/// (positions in the list after, ascending). Back: the other way round, which restores the
/// list exactly.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowsChange {
    /// Rows taken out: (position before the change, row).
    pub removed: Vec<(u64, RowId)>,
    /// Rows put in: (position after the change, row).
    pub added: Vec<(u64, RowId)>,
}

impl RowsChange {
    /// `true` if it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.added.is_empty()
    }

    /// Bytes held (for the history cap).
    pub(crate) fn bytes(&self) -> usize {
        (self.removed.len() + self.added.len()) * 16
    }

    /// The logical position after this change of the row at `row` before it, or `None`
    /// if that row was removed. For keeping a sorted or filtered view's rows in step.
    pub fn map_row(&self, row: u64) -> Option<u64> {
        let gone = self.removed.partition_point(|&(p, _)| p < row);
        if self.removed.get(gone).is_some_and(|&(p, _)| p == row) {
            return None;
        }
        // Position among the rows kept, then shifted by the rows put in before it: the
        // j-th row put in (at final position a_j) comes before kept row i when
        // a_j - j <= i, and a_j - j never decreases.
        let kept = row - gone as u64;
        let (mut lo, mut hi) = (0usize, self.added.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.added[mid].0 - mid as u64 <= kept {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let before = lo;
        Some(kept + before as u64)
    }

    /// The same change the other way round (what undoing it does).
    #[must_use]
    pub fn inverse(&self) -> RowsChange {
        RowsChange {
            removed: self.added.clone(),
            added: self.removed.clone(),
        }
    }
}

impl Edits {
    /// Applies `change` forward or back. Builds the order list on the first change, and
    /// drops it again when the rows are the file's once more.
    pub(crate) fn change_rows(&mut self, file_rows: u64, change: &RowsChange, forward: bool) {
        if change.is_empty() {
            return;
        }
        let (out, into) = if forward {
            (&change.removed, &change.added)
        } else {
            (&change.added, &change.removed)
        };
        let order = self.order.get_or_insert_with(|| {
            // File rows are below `MAX_ROWS` (checked by the caller before editing rows).
            (0..file_rows as u32).map(RowId::file).collect()
        });
        remove_at(order, out);
        insert_at(order, into);
        for &(_, id) in out {
            self.count(id, false);
        }
        for &(_, id) in into {
            self.count(id, true);
        }
        if self.rows_added == 0 && self.rows_deleted == 0 {
            // Only file rows, none missing, and rows never move: the file's order.
            self.order = None;
        }
    }

    /// A row comes in (`shown`) or goes out: counters and its changes.
    fn count(&mut self, id: RowId, shown: bool) {
        match (id.is_added(), shown) {
            (true, true) => self.rows_added += 1,
            (true, false) => self.rows_added -= 1,
            (false, true) => self.rows_deleted -= 1,
            (false, false) => self.rows_deleted += 1,
        }
        let Some(cells) = self.patches.get(&id).map(|p| self.shown_cells(&p.cells)) else {
            return;
        };
        if let Some(p) = self.patches.get_mut(&id) {
            p.shown = shown;
        }
        if shown {
            self.cells += cells;
        } else {
            self.cells -= cells;
        }
    }
}

/// Removes the entries at `at`'s positions (ascending), in one pass.
fn remove_at(order: &mut Vec<RowId>, at: &[(u64, RowId)]) {
    if at.is_empty() {
        return;
    }
    if let [(p, id)] = at {
        let p = *p as usize;
        debug_assert_eq!(order.get(p), Some(id));
        order.remove(p);
        return;
    }
    let mut next = 0;
    let mut i = 0u64;
    order.retain(|id| {
        let gone = at.get(next).is_some_and(|&(p, _)| p == i);
        if gone {
            debug_assert_eq!(at[next].1, *id);
            next += 1;
        }
        i += 1;
        !gone
    });
}

/// Puts `at`'s rows in at their positions (ascending, in the list after), in one pass.
fn insert_at(order: &mut Vec<RowId>, at: &[(u64, RowId)]) {
    let Some(&(first, _)) = at.first() else {
        return;
    };
    let contiguous = at
        .iter()
        .enumerate()
        .all(|(k, &(p, _))| p == first + k as u64);
    if contiguous {
        let first = (first as usize).min(order.len());
        order.splice(first..first, at.iter().map(|&(_, id)| id));
        return;
    }
    let total = order.len() + at.len();
    let mut out = Vec::with_capacity(total);
    let mut old = order.drain(..);
    let mut next = 0;
    while out.len() < total {
        if at.get(next).is_some_and(|&(p, _)| p == out.len() as u64) {
            out.push(at[next].1);
            next += 1;
        } else if let Some(id) = old.next() {
            out.push(id);
        } else {
            // Positions past the end: put the rest at the end.
            out.extend(at[next..].iter().map(|&(_, id)| id));
            break;
        }
    }
    drop(old);
    *order = out;
}
