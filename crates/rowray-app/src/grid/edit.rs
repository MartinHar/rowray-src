//! Editing one file (step 20): the Edit switch, the edit layer, undo and redo, and the
//! cell editor. The layer is shared with worker jobs as an `Arc` snapshot; a change while a
//! job holds one copies the layer (cheap: only edited rows are held).

use std::sync::Arc;

use rowray_core::edit::{CellAt, CellChange, Edits, History, Rows, RowsChange, Step};
use rowray_core::{CsvSource, RowIndex};

/// The edit layer as a job reads it, and its version.
#[derive(Debug, Clone, Default)]
pub struct EditSnap {
    /// The edited cells.
    pub edits: Arc<Edits>,
    /// [`EditState::version`] when taken.
    pub version: u64,
}

/// The cell being typed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellEditor {
    /// Logical row (the file's data row until rows are added or deleted).
    pub row: u64,
    /// Field (column id).
    pub column: usize,
    /// The text typed so far.
    pub text: String,
    /// Put the keyboard in the editor on the next frame.
    pub focus: bool,
    /// The editor was opened by typing a character: the caret goes to the end.
    pub typed: bool,
}

/// What an undo or redo did.
#[derive(Debug, Clone)]
pub struct Applied {
    /// Rows added or deleted, and whether it was applied forward (redo) or back (undo).
    pub rows: Option<(RowsChange, bool)>,
    /// Where to put the cursor: logical row and field (`None`: keep the column).
    pub first: Option<(u64, Option<usize>)>,
}

/// One file's edits.
#[derive(Debug, Default)]
pub struct EditState {
    /// Editing is on for this tab (the Edit switch).
    pub on: bool,
    edits: Arc<Edits>,
    history: History,
    /// Bumped on every change, so results computed before it are known to be out of date.
    version: u64,
    /// The cell editor, while open.
    pub editor: Option<CellEditor>,
    /// A message for the status line (history dropped old steps, nothing to undo…).
    pub note: Option<String>,
}

/// The rows of `source` without edits (the file as mapped).
fn base<'a>(source: &'a CsvSource, index: &'a RowIndex) -> Rows<'a> {
    Rows::of(source, index)
}

impl EditState {
    /// The edit layer and its version, for jobs.
    pub fn snap(&self) -> EditSnap {
        EditSnap {
            edits: Arc::clone(&self.edits),
            version: self.version,
        }
    }

    /// The edit layer.
    pub fn edits(&self) -> &Arc<Edits> {
        &self.edits
    }

    /// Changes so far (0 before the first edit, and after a save).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Rows shown: the file's, plus rows added, less rows deleted.
    pub fn row_count(&self, index: &RowIndex) -> u64 {
        self.edits.logical_rows(index.row_count())
    }

    /// There are unsaved changes.
    pub fn is_dirty(&self) -> bool {
        !self.edits.is_empty()
    }

    /// The file's rows with the edits on top.
    pub fn rows<'a>(&'a self, source: &'a CsvSource, index: &'a RowIndex) -> Rows<'a> {
        base(source, index).with_edits(&self.edits)
    }

    /// Sets cells (logical row, field, value), as one undo step. Values are kept exactly
    /// as typed. Returns `true` if anything changed.
    pub fn set_cells(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        cells: impl IntoIterator<Item = (u64, usize, Vec<u8>)>,
    ) -> bool {
        self.change(source, index, None, cells)
    }

    /// Rows added or deleted (already applied) and then cells set, as one undo step.
    fn change(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        rows: Option<RowsChange>,
        cells: impl IntoIterator<Item = (u64, usize, Vec<u8>)>,
    ) -> bool {
        let file = base(source, index);
        let mut changes = Vec::new();
        for (row, field, value) in cells {
            let Some(id) = file.with_edits(&self.edits).id(row) else {
                continue;
            };
            let at = CellAt { row: id, field };
            let before = Arc::make_mut(&mut self.edits).set(&file, at, &value);
            if *before != *value {
                changes.push(CellChange {
                    at,
                    before,
                    after: value.into_boxed_slice(),
                });
            }
        }
        let step = Step {
            rows: rows.filter(|r| !r.is_empty()),
            cells: changes,
        };
        if step.is_empty() {
            return false;
        }
        let dropped = self.history.dropped();
        self.history.push(step);
        self.changed(dropped);
        true
    }

    /// Adds rows starting as `lines` at logical position `at`, then sets `cells` (in the
    /// new numbering), as one undo step. Returns the rows change (for views to follow).
    pub fn insert_rows(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        at: u64,
        lines: Vec<Box<[u8]>>,
        cells: impl IntoIterator<Item = (u64, usize, Vec<u8>)>,
    ) -> Option<RowsChange> {
        if lines.is_empty() {
            return None;
        }
        let ch = Arc::make_mut(&mut self.edits).insert_rows(index.row_count(), at, lines);
        self.change(source, index, Some(ch.clone()), cells);
        Some(ch)
    }

    /// Deletes the rows at logical positions `rows`, as one undo step.
    pub fn delete_rows(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        rows: &[u64],
    ) -> Option<RowsChange> {
        let ch = Arc::make_mut(&mut self.edits).delete_rows(index.row_count(), rows);
        if ch.is_empty() {
            return None;
        }
        self.change(source, index, Some(ch.clone()), []);
        Some(ch)
    }

    /// Undoes the last step (`None`: nothing to undo).
    pub fn undo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Applied> {
        let Some(step) = self.history.undo() else {
            self.note = Some("Nothing to undo.".into());
            return None;
        };
        let step = step.clone();
        Some(self.put(source, index, &step, false))
    }

    /// Redoes the last undone step.
    pub fn redo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Applied> {
        let Some(step) = self.history.redo() else {
            self.note = Some("Nothing to redo.".into());
            return None;
        };
        let step = step.clone();
        Some(self.put(source, index, &step, true))
    }

    fn put(&mut self, source: &CsvSource, index: &RowIndex, step: &Step, forward: bool) -> Applied {
        let file = base(source, index);
        Arc::make_mut(&mut self.edits).apply(&file, step, forward);
        self.changed(self.history.dropped());
        let rows = file.with_edits(&self.edits);
        let first = match step.cells.first() {
            Some(c) => rows.position_of(c.at.row).map(|r| (r, Some(c.at.field))),
            None => step.rows.as_ref().and_then(|ch| {
                let shown = if forward { &ch.added } else { &ch.removed };
                let gone = if forward { &ch.removed } else { &ch.added };
                shown
                    .first()
                    .or(gone.first())
                    .map(|&(p, _)| (p.min(rows.row_count().saturating_sub(1)), None))
            }),
        };
        Applied {
            rows: step.rows.clone().map(|ch| (ch, forward)),
            first,
        }
    }

    fn changed(&mut self, dropped_before: u64) {
        self.version += 1;
        self.note = (self.history.dropped() > dropped_before).then(|| {
            format!(
                "Undo keeps the last {} MB of changes: the oldest steps were dropped.",
                rowray_core::edit::HISTORY_BYTES >> 20
            )
        });
    }

    /// There is a step to undo / redo.
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// There is a step to redo.
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The changes were saved: the file now holds them. Results made with them stay up to
    /// date (the version is kept).
    pub fn saved(&mut self) {
        self.edits = Arc::default();
        self.history.clear();
        self.editor = None;
    }

    /// Forgets every change (Discard). Editing stays on or off.
    pub fn clear(&mut self) {
        if !self.edits.is_empty() || self.history.can_undo() || self.history.can_redo() {
            self.version += 1;
        }
        self.edits = Arc::default();
        self.history.clear();
        self.editor = None;
        self.note = None;
    }
}
