//! Undo and redo of cell changes (step 20). Each step is a group of cell changes with
//! their values before and after, so undo puts the before values back and redo the after
//! values. Delete on a selection (later a paste or a replace) is one step.

use std::collections::VecDeque;

use crate::edit::CellAt;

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

/// One undo step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Step {
    changes: Vec<CellChange>,
    bytes: usize,
}

/// Undo and redo steps, capped at a byte budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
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

    /// Records a step (no step for an empty list or one that changes nothing). Clears
    /// redo. Drops the oldest steps if over the limit; the newest step is always kept.
    pub fn push(&mut self, changes: Vec<CellChange>) {
        let changes: Vec<CellChange> = changes
            .into_iter()
            .filter(|c| c.before != c.after)
            .collect();
        if changes.is_empty() {
            return;
        }
        self.redo.clear();
        let bytes = changes.iter().map(CellChange::bytes).sum();
        self.bytes += bytes;
        self.undo.push_back(Step { changes, bytes });
        while self.bytes > self.limit && self.undo.len() > 1 {
            if let Some(old) = self.undo.pop_front() {
                self.bytes -= old.bytes;
                self.dropped += 1;
            }
        }
    }

    /// The changes to undo (apply each `before`, last first), moved to redo.
    pub fn undo(&mut self) -> Option<Vec<CellChange>> {
        let step = self.undo.pop_back()?;
        self.bytes -= step.bytes;
        let out = step.changes.iter().rev().cloned().collect();
        self.redo.push(step);
        Some(out)
    }

    /// The changes to redo (apply each `after`, in order), moved back to undo.
    pub fn redo(&mut self) -> Option<Vec<CellChange>> {
        let step = self.redo.pop()?;
        self.bytes += step.bytes;
        let out = step.changes.clone();
        self.undo.push_back(step);
        Some(out)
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
