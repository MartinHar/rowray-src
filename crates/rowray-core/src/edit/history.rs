//! Undo and redo (steps 20–21). Each step is rows added or deleted and a group of cell
//! changes with their values before and after, so undo puts the before values back and
//! the rows as they were, and redo does it again. A Delete on a selection, a paste, a
//! fill or a replace is one step.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::edit::{CellAt, ColumnsChange, RowsChange};

/// Bytes of text the history keeps before it drops its oldest steps.
pub const HISTORY_BYTES: usize = 64 << 20;

/// One cell's value before and after a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellChange {
    /// The cell.
    pub at: CellAt,
    /// Its value before.
    pub before: Box<[u8]>,
    /// Its value after.
    pub after: Box<[u8]>,
}

impl CellChange {
    fn bytes(&self) -> usize {
        self.before.len() + self.after.len() + 32
    }
}

/// One undo step: rows added or deleted first, then columns changed, then cells set
/// (applied by [`Edits::apply`](crate::edit::Edits::apply); undone the other way round).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    /// Rows added or deleted.
    pub rows: Option<RowsChange>,
    /// Columns added, deleted, renamed or moved.
    pub columns: Option<ColumnsChange>,
    /// Cells set, in order (logical columns as they were when the step was made).
    pub cells: Vec<CellChange>,
}

impl Step {
    /// Cell changes only.
    pub fn cells(cells: Vec<CellChange>) -> Self {
        Step {
            cells,
            ..Step::default()
        }
    }

    /// A column change only.
    pub fn columns(change: ColumnsChange) -> Self {
        Step {
            columns: Some(change),
            ..Step::default()
        }
    }

    /// `true` if it changes nothing.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
            && self.rows.as_ref().is_none_or(RowsChange::is_empty)
            && self.columns.as_ref().is_none_or(|c| c.before == c.after)
    }

    fn bytes(&self) -> usize {
        self.cells.iter().map(CellChange::bytes).sum::<usize>()
            + self.rows.as_ref().map_or(0, RowsChange::bytes)
            + self.columns.as_ref().map_or(0, ColumnsChange::bytes)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    /// Shared with the recovery journal's writer (no copy of a big step).
    step: Arc<Step>,
    bytes: usize,
}

/// Undo and redo steps, capped at a byte budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    undo: VecDeque<Kept>,
    redo: Vec<Kept>,
    bytes: usize,
    limit: usize,
    /// Steps dropped from the start to stay under the limit.
    dropped: u64,
}

impl Default for History {
    fn default() -> Self {
        History::with_limit(HISTORY_BYTES)
    }
}

impl History {
    /// A history that keeps about `limit` bytes of text.
    pub fn with_limit(limit: usize) -> Self {
        History {
            undo: VecDeque::new(),
            redo: Vec::new(),
            bytes: 0,
            limit,
            dropped: 0,
        }
    }

    /// Records a step (none for one that changes nothing). Clears redo. Drops the oldest
    /// steps if over the limit; the newest step is always kept.
    pub fn push(&mut self, mut step: Step) {
        step.cells.retain(|c| c.before != c.after);
        if step.is_empty() {
            return;
        }
        self.redo.clear();
        let bytes = step.bytes();
        self.bytes += bytes;
        self.undo.push_back(Kept {
            step: Arc::new(step),
            bytes,
        });
        while self.bytes > self.limit && self.undo.len() > 1 {
            if let Some(old) = self.undo.pop_front() {
                self.bytes -= old.bytes;
                self.dropped += 1;
            }
        }
    }

    /// The step to undo (apply it back), moved to redo.
    pub fn undo(&mut self) -> Option<&Step> {
        let kept = self.undo.pop_back()?;
        self.bytes -= kept.bytes;
        self.redo.push(kept);
        self.redo.last().map(|k| &*k.step)
    }

    /// The step to redo (apply it forward), moved back to undo.
    pub fn redo(&mut self) -> Option<&Step> {
        let kept = self.redo.pop()?;
        self.bytes += kept.bytes;
        self.undo.push_back(kept);
        self.undo.back().map(|k| &*k.step)
    }

    /// The step last recorded or redone (the next to undo).
    pub fn last(&self) -> Option<Arc<Step>> {
        self.undo.back().map(|k| Arc::clone(&k.step))
    }

    /// There is a step to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// There is a step to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Oldest steps dropped to stay under the limit (shown in the status line).
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Forgets every step (after a save or a discard).
    pub fn clear(&mut self) {
        let limit = self.limit;
        *self = History::with_limit(limit);
    }
}
