//! Editing one file (step 20): the Edit switch, the edit layer, undo and redo, and the
//! cell editor. The layer is shared with worker jobs as an `Arc` snapshot; a change while a
//! job holds one copies the layer (cheap: only edited rows are held).

mod columns;

use std::sync::Arc;

use rowray_core::edit::journal::Record;
use rowray_core::edit::{CellSet, Edits, History, Rows, RowsChange, Step};
use rowray_core::{CancelToken, CsvSource, Progress, RowIndex};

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

/// A change to make as one undo step: rows added at a logical position (as CSV lines),
/// then cells set (logical rows after the rows are added).
#[derive(Debug, Clone, Default)]
pub struct Change {
    /// Where to add rows, and their starting lines.
    pub insert: Option<(u64, Vec<Box<[u8]>>)>,
    /// Cells to set.
    pub cells: Vec<CellSet>,
}

impl Change {
    /// Cells and rows it touches (to decide between now and a worker).
    pub fn size(&self) -> usize {
        self.cells.len() + self.insert.as_ref().map_or(0, |(_, l)| l.len())
    }
}

/// A change was made.
#[derive(Debug, Clone)]
pub struct Changed {
    /// Rows added or deleted (views follow them).
    pub rows: Option<RowsChange>,
}

pub use columns::ColumnMove;

/// What an undo or redo did.
#[derive(Debug, Clone)]
pub struct Applied {
    /// Rows added or deleted, and whether it was applied forward (redo) or back (undo).
    pub rows: Option<(RowsChange, bool)>,
    /// Where the columns went, if columns changed.
    pub columns: Option<ColumnMove>,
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
    /// A big change running on a worker (editing waits).
    pub bulk: Option<crate::grid::bulk::BulkJob>,
    /// A question before a change.
    pub confirm: Option<Confirm>,
    /// Find & replace.
    pub replace: crate::grid::replace::ReplaceState,
    /// The Rename column window, while open.
    pub rename: Option<RenameColumn>,
    /// The Review changes window.
    pub review: crate::grid::review::ReviewState,
    /// The recovery journal, while one is kept (step 22).
    journal: Option<crate::grid::journal::JournalWriter>,
    /// Restored from a journal made against a file that changed since: only Save As.
    pub save_as_only: bool,
}

/// The Rename column window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameColumn {
    /// Column id.
    pub column: usize,
    /// The name typed.
    pub text: String,
    /// Put the keyboard in the field (all selected) on the next frame.
    pub focus: bool,
}

impl RenameColumn {
    /// Renaming `column`, now named `name`.
    pub fn new(column: usize, name: &str) -> Self {
        RenameColumn {
            column,
            text: name.to_owned(),
            focus: true,
        }
    }
}

/// A question before a change.
#[derive(Debug, Clone)]
pub enum Confirm {
    /// Delete these logical rows (more than [`CONFIRM_ROWS`]).
    DeleteRows(Vec<u64>),
    /// A paste reaches past the last row: add `rows` rows and paste.
    AddRows {
        /// The paste with the rows to add.
        change: Change,
        /// Rows it adds.
        rows: u64,
        /// What was left out, if anything (columns past the last one).
        note: Option<String>,
    },
}

/// Deleting more rows than this asks first.
pub const CONFIRM_ROWS: usize = 1_000;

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

    /// There are unsaved changes (a column added and deleted again is none).
    pub fn is_dirty(&self) -> bool {
        !self.edits.is_unchanged()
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
        let cells = cells
            .into_iter()
            .map(|(r, f, v)| (r, f, v.into_boxed_slice()))
            .collect();
        let change = Change {
            insert: None,
            cells,
        };
        self.apply(source, index, change).is_some()
    }

    /// Makes `change` now, as one undo step (small changes: big ones run as a
    /// [`BulkJob`](crate::grid::bulk::BulkJob)). `None` if nothing changed.
    pub fn apply(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        change: Change,
    ) -> Option<Changed> {
        let file = base(source, index);
        let edits = Arc::make_mut(&mut self.edits);
        let rows = change
            .insert
            .map(|(at, lines)| edits.insert_rows(index.row_count(), at, lines));
        // Never cancelled: the token is this call's own.
        let cells = edits
            .set_cells(
                &file,
                &change.cells,
                &CancelToken::new(),
                &Progress::default(),
            )
            .unwrap_or_default();
        self.record(Step {
            rows,
            cells,
            ..Step::default()
        })
    }

    /// Takes the layer a bulk job made from this one (same version) and its step.
    pub fn adopt(&mut self, edits: Edits, step: Step) -> Option<Changed> {
        self.edits = Arc::new(edits);
        self.record(step)
    }

    /// Deletes the rows at logical positions `rows`, as one undo step.
    pub fn delete_rows(&mut self, index: &RowIndex, rows: &[u64]) -> Option<Changed> {
        let ch = Arc::make_mut(&mut self.edits).delete_rows(index.row_count(), rows);
        self.record(Step {
            rows: Some(ch),
            ..Step::default()
        })
    }

    fn record(&mut self, mut step: Step) -> Option<Changed> {
        step.rows = step.rows.filter(|r| !r.is_empty());
        step.cells.retain(|c| c.before != c.after);
        if step.is_empty() {
            return None;
        }
        let rows = step.rows.clone();
        let dropped = self.history.dropped();
        self.history.push(step);
        if let (Some(j), Some(step)) = (self.journal.as_mut(), self.history.last()) {
            j.step(&self.edits, step);
        }
        self.changed(dropped);
        Some(Changed { rows })
    }

    /// Undoes the last step (`None`: nothing to undo).
    pub fn undo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Applied> {
        let Some(step) = self.history.undo() else {
            self.note = Some("Nothing to undo.".into());
            return None;
        };
        let step = step.clone();
        if let Some(j) = self.journal.as_mut() {
            j.write(&Record::Undo);
        }
        Some(self.put(source, index, &step, false))
    }

    /// Redoes the last undone step.
    pub fn redo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Applied> {
        let Some(step) = self.history.redo() else {
            self.note = Some("Nothing to redo.".into());
            return None;
        };
        let step = step.clone();
        if let Some(j) = self.journal.as_mut() {
            j.write(&Record::Redo);
        }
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
            columns: step.columns.as_ref().map(|ch| ColumnMove::of(ch, forward)),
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
        self.journal = None;
        self.save_as_only = false;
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
        self.journal = None;
        self.save_as_only = false;
    }

    /// Nothing was changed yet: no edits and nothing to undo or redo (a journal started
    /// now holds every change).
    pub fn is_fresh(&self) -> bool {
        self.edits.is_empty() && !self.history.can_undo() && !self.history.can_redo()
    }

    /// A journal is kept.
    pub fn is_journaled(&self) -> bool {
        self.journal.is_some()
    }

    /// Starts keeping a journal (only while [`is_fresh`](Self::is_fresh), or right after a
    /// restore, so it holds every change).
    pub fn set_journal(&mut self, journal: Option<crate::grid::journal::JournalWriter>) {
        self.journal = journal;
    }

    /// Takes a layer and history rebuilt from a journal (all as one version).
    pub fn restore(&mut self, edits: Edits, history: History) {
        self.edits = Arc::new(edits);
        self.history = history;
        self.editor = None;
        self.version += 1;
    }
}
