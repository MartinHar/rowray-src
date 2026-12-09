//! Editing one file (step 20): the Edit switch, the edit layer, undo and redo, and the
//! cell editor. The layer is shared with worker jobs as an `Arc` snapshot; a change while a
//! job holds one copies the layer (cheap: only edited rows are held).

use std::sync::Arc;

use rowray_core::edit::{CellAt, CellChange, Edits, History, Rows};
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
    /// Data row in the file.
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

    /// There are unsaved changes.
    pub fn is_dirty(&self) -> bool {
        !self.edits.is_empty()
    }

    /// The file's rows with the edits on top.
    pub fn rows<'a>(&'a self, source: &'a CsvSource, index: &'a RowIndex) -> Rows<'a> {
        base(source, index).with_edits(&self.edits)
    }

    /// Sets cells, as one undo step. Values are kept exactly as typed. Returns `true` if
    /// anything changed.
    pub fn set_cells(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        cells: impl IntoIterator<Item = (CellAt, Vec<u8>)>,
    ) -> bool {
        let rows = base(source, index);
        let delimiter = rows.delimiter();
        let edits = Arc::make_mut(&mut self.edits);
        let mut changes = Vec::new();
        for (at, value) in cells {
            let before = edits.set(rows.original(u64::from(at.row)), delimiter, at, &value);
            if *before != *value {
                changes.push(CellChange {
                    at,
                    before,
                    after: value.into_boxed_slice(),
                });
            }
        }
        if changes.is_empty() {
            return false;
        }
        let dropped = self.history.dropped();
        self.history.push(changes);
        self.changed(dropped);
        true
    }

    /// Undoes the last step; returns the cells it put back (`None`: nothing to undo).
    pub fn undo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Vec<CellAt>> {
        let Some(changes) = self.history.undo() else {
            self.note = Some("Nothing to undo.".into());
            return None;
        };
        Some(self.put(source, index, &changes, false))
    }

    /// Redoes the last undone step; returns the cells it set.
    pub fn redo(&mut self, source: &CsvSource, index: &RowIndex) -> Option<Vec<CellAt>> {
        let Some(changes) = self.history.redo() else {
            self.note = Some("Nothing to redo.".into());
            return None;
        };
        Some(self.put(source, index, &changes, true))
    }

    fn put(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        changes: &[CellChange],
        after: bool,
    ) -> Vec<CellAt> {
        let rows = base(source, index);
        let edits = Arc::make_mut(&mut self.edits);
        for c in changes {
            let v = if after { &c.after } else { &c.before };
            edits.set(
                rows.original(u64::from(c.at.row)),
                rows.delimiter(),
                c.at,
                v,
            );
        }
        self.changed(self.history.dropped());
        changes.iter().map(|c| c.at).collect()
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
