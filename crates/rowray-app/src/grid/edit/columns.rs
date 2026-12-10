//! Column changes from the grid (step 22): add, delete, rename and save the column order,
//! each one undo step.

use std::sync::Arc;

use rowray_core::edit::{ColumnsChange, Edits, Rows, Step};
use rowray_core::{CsvSource, RowIndex};

use super::EditState;

/// Where the grid's columns went: `map[old id]` = new id (`None`: deleted), and the
/// column count after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnMove {
    /// Old column id → new id.
    pub map: Vec<Option<usize>>,
    /// Columns after the change.
    pub count: usize,
}

impl ColumnMove {
    /// The move made by `change`, forward (do, redo) or back (undo).
    pub fn of(change: &ColumnsChange, forward: bool) -> Self {
        let (map, count) = change.map(forward);
        ColumnMove { map, count }
    }
}

impl EditState {
    /// Adds an empty column before column `at` (past the end: at the end).
    pub fn insert_column(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        at: usize,
        name: &str,
    ) -> Option<ColumnMove> {
        self.columns(source, index, |e, file| {
            e.insert_columns(file, at, &[name.as_bytes()])
        })
    }

    /// Deletes columns `columns` (column ids). One column always stays.
    pub fn delete_columns(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        columns: &[usize],
    ) -> Option<ColumnMove> {
        self.columns(source, index, |e, file| e.delete_columns(file, columns))
    }

    /// Names column `column` `name` (the file's own name back: not renamed).
    pub fn rename_column(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        column: usize,
        name: &str,
    ) -> Option<ColumnMove> {
        self.columns(source, index, |e, file| {
            e.rename_column(file, column, name.as_bytes())
        })
    }

    /// Makes `order` (column ids left to right, every id once) the columns' order in the
    /// file, as saved.
    pub fn reorder_columns(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        order: &[usize],
    ) -> Option<ColumnMove> {
        self.columns(source, index, |e, file| e.reorder_columns(file, order))
    }

    fn columns(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        change: impl FnOnce(&mut Edits, &Rows<'_>) -> ColumnsChange,
    ) -> Option<ColumnMove> {
        let file = Rows::of(source, index);
        let ch = change(Arc::make_mut(&mut self.edits), &file);
        if ch.before == ch.after {
            return None;
        }
        let moved = ColumnMove::of(&ch, true);
        self.record(Step::columns(ch))?;
        Some(moved)
    }
}
