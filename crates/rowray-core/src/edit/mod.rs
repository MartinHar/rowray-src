//! The edit layer (architecture.md §9, DECISIONS 035, 037): changes kept on top of the
//! mapped file, which is never written. Every reader goes through [`Rows`], so it sees the
//! edited values; an empty layer costs one `is_empty` check per row.
//!
//! An edited row keeps the values typed per column and the whole row re-encoded as one CSV
//! record (least quoting, no line end). Readers parse that line as they parse a mapped
//! record, so the field parser, the field stream and the search prefilter need no change.
//!
//! Rows (step 21): until the first insert or delete the rows are the file's, in its order,
//! at no cost. Then an order list of [`RowId`]s (4 bytes a row) says which row is where;
//! added rows keep their starting line in an append-only store. Row numbers given to
//! readers are positions in that order ("logical" rows); changes are kept per [`RowId`],
//! so they stay with their row when rows are added or deleted above it.

mod bulk;
mod columns;
mod history;
pub mod journal;
mod order;
mod paste;
mod replace;
mod review;
mod rows;

use std::collections::BTreeMap;

use crate::export::push_field;
use crate::record::{FieldParser, Record};

pub use bulk::CellSet;
pub use columns::{ColumnCounts, ColumnLayer, ColumnsChange, MAX_FIELDS};
pub use history::{CellChange, HISTORY_BYTES, History, Step};
pub use order::RowsChange;
pub use paste::{PasteFormat, Pasted, parse_paste};
pub use replace::{CellReplace, PREVIEW, REPLACE_LIMIT, ReplacePlan, plan_replace};
pub use review::{ReviewItem, cell_values, review};
pub use rows::Rows;

/// The high bit marks a row added since the file was opened.
const ADDED: u32 = 1 << 31;

/// Files with more data rows than this can't have rows added or deleted (they can't be
/// 1 GB or less anyway).
pub const MAX_ROWS: u64 = ADDED as u64;

/// A row of the edited file: a data row of the file (header excluded), or a row added
/// since it was opened. It stays the same when rows are added or deleted around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(u32);

impl RowId {
    /// Data row `row` of the file (below [`MAX_ROWS`]).
    pub const fn file(row: u32) -> Self {
        RowId(row & !ADDED)
    }

    /// Added row number `n` (in the order rows were added).
    const fn added(n: u32) -> Self {
        RowId(n | ADDED)
    }

    /// The file's data row, for a row of the file.
    pub fn file_row(self) -> Option<u32> {
        (self.0 & ADDED == 0).then_some(self.0)
    }

    /// The added row's number, for a row added since the file was opened.
    fn added_index(self) -> Option<usize> {
        (self.0 & ADDED != 0).then_some((self.0 & !ADDED) as usize)
    }

    /// `true` for a row added since the file was opened.
    pub fn is_added(self) -> bool {
        self.0 & ADDED != 0
    }
}

/// One cell: its row and field number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellAt {
    /// The row.
    pub row: RowId,
    /// Field number.
    pub field: usize,
}

/// The changed cells of one row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPatch {
    /// Field number → value as typed.
    cells: BTreeMap<usize, Box<[u8]>>,
    /// The row with its changes as one CSV record, without a line end.
    line: Box<[u8]>,
    /// `false` while the row is deleted (kept for undo).
    shown: bool,
}

impl RowPatch {
    /// Changed fields and their values, in field order.
    pub fn cells(&self) -> impl Iterator<Item = (usize, &[u8])> + '_ {
        self.cells.iter().map(|(&f, v)| (f, &v[..]))
    }

    /// The new value of `field`, if it was changed.
    pub fn get(&self, field: usize) -> Option<&[u8]> {
        self.cells.get(&field).map(|v| &v[..])
    }

    /// The row as one CSV record (no line end).
    pub fn line(&self) -> &[u8] {
        &self.line
    }

    fn bytes(&self) -> usize {
        self.line.len() + self.cells.values().map(|v| v.len() + 16).sum::<usize>()
    }
}

/// The changes to one file. Values are UTF-8, kept exactly as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    patches: BTreeMap<RowId, RowPatch>,
    /// The rows in order, once a row was added or deleted (`None`: the file's order).
    order: Option<Vec<RowId>>,
    /// Starting line of each added row (no line end), by [`RowId::added`] number.
    added: Vec<Box<[u8]>>,
    /// Changed cells in rows shown.
    cells: usize,
    /// Bytes of values and lines held (for the memory shown and the history cap).
    bytes: usize,
    /// Added rows shown.
    rows_added: u64,
    /// File rows deleted.
    rows_deleted: u64,
    /// The columns, once a column was added, deleted, renamed or moved (`None`: the
    /// file's).
    columns: Option<Box<ColumnLayer>>,
}

/// An empty layer, for readers of a file with no edits.
pub static NO_EDITS: Edits = Edits::new();

impl Edits {
    /// No changes.
    pub const fn new() -> Self {
        Edits {
            patches: BTreeMap::new(),
            order: None,
            added: Vec::new(),
            cells: 0,
            bytes: 0,
            rows_added: 0,
            rows_deleted: 0,
            columns: None,
        }
    }

    /// `true` when the rows and columns are the file's: none changed, added or deleted.
    /// (Readers then read the file as it is.)
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.cells == 0 && self.order.is_none() && self.columns.is_none()
    }

    /// `true` if saving would change nothing: no cell, row or column change shown.
    pub fn is_unchanged(&self) -> bool {
        self.cells == 0
            && self.rows_added == 0
            && self.rows_deleted == 0
            && self.column_counts().is_empty()
    }

    /// Cells whose value differs from the file (or was typed in an added row), in rows
    /// and columns shown.
    pub fn cell_count(&self) -> usize {
        self.cells
    }

    /// Rows shown with at least one changed cell.
    pub fn row_count(&self) -> usize {
        self.patches().count()
    }

    /// Rows added (and not deleted again).
    pub fn rows_added(&self) -> u64 {
        self.rows_added
    }

    /// Rows of the file deleted.
    pub fn rows_deleted(&self) -> u64 {
        self.rows_deleted
    }

    /// Bytes of edited text held.
    pub fn bytes(&self) -> usize {
        self.bytes + self.added.iter().map(|l| l.len()).sum::<usize>()
    }

    /// Rows ever added (their starting lines are kept for undo; the store only grows).
    pub fn added_count(&self) -> usize {
        self.added.len()
    }

    /// Starting lines of the rows added from number `from` on (for the recovery journal).
    pub fn added_since(&self, from: usize) -> &[Box<[u8]>] {
        self.added.get(from..).unwrap_or(&[])
    }

    /// The order list, once rows were added or deleted.
    pub fn order(&self) -> Option<&[RowId]> {
        self.order.as_deref()
    }

    /// The changes of row `id`, if any (also while it is deleted).
    #[inline]
    pub fn patch(&self, id: RowId) -> Option<&RowPatch> {
        if self.patches.is_empty() {
            return None;
        }
        self.patches.get(&id)
    }

    /// Rows shown with changes, by [`RowId`] (file rows in file order, then added rows).
    pub fn patches(&self) -> impl Iterator<Item = (RowId, &RowPatch)> + '_ {
        self.patches
            .iter()
            .filter(|(_, p)| p.shown)
            .map(|(&r, p)| (r, p))
    }

    /// The starting line of an added row (no line end).
    pub fn added_line(&self, id: RowId) -> Option<&[u8]> {
        id.added_index()
            .and_then(|i| self.added.get(i))
            .map(|l| &l[..])
    }

    /// `true` if the cell (logical column) differs from the file.
    pub fn is_changed(&self, at: CellAt) -> bool {
        let field = self.field_of(at.field);
        self.patch(at.row)
            .is_some_and(|p| p.cells.contains_key(&field))
    }

    /// Changed cells of `cells` in columns shown.
    fn shown_cells(&self, cells: &BTreeMap<usize, Box<[u8]>>) -> usize {
        match &self.columns {
            None => cells.len(),
            Some(l) => cells.keys().filter(|&&f| l.column_of(f).is_some()).count(),
        }
    }

    /// Counts the changed cells shown again (after a column change).
    fn recount(&mut self) {
        self.cells = self
            .patches
            .values()
            .filter(|p| p.shown)
            .map(|p| self.shown_cells(&p.cells))
            .sum();
    }

    /// Sets a cell to `value` and returns its value before. `file` gives the file's rows
    /// (its edits aren't read). A value equal to the row's own (the file's, or an added
    /// row's starting value) is no longer a change. A field past the end of a short row
    /// makes the row longer (the fields between are empty).
    pub fn set(&mut self, file: &Rows<'_>, at: CellAt, value: &[u8]) -> Box<[u8]> {
        let mut parser = FieldParser::new(file.delimiter());
        self.set_with(file, at, value, &mut parser, &mut Record::default())
    }

    /// [`Self::set`] with a parser and record to reuse (making a parser costs more than
    /// setting a cell).
    pub(crate) fn set_with(
        &mut self,
        file: &Rows<'_>,
        at: CellAt,
        value: &[u8],
        parser: &mut FieldParser,
        record: &mut Record,
    ) -> Box<[u8]> {
        let delimiter = file.delimiter();
        let at = CellAt {
            row: at.row,
            field: self.field_of(at.field),
        };
        if at.field == usize::MAX {
            return Box::default(); // No such column.
        }
        match at.row.file_row() {
            Some(r) => parser.parse(file.file_original(u64::from(r)), record),
            None => parser.parse(self.added_line(at.row).unwrap_or(&[]), record),
        }
        let record = &*record;
        let file_value = record.get(at.field).unwrap_or(&[]);
        let old = self.patches.remove(&at.row);
        let shown = old.as_ref().is_none_or(|p| p.shown);
        let mut cells = old.map(|p| {
            self.bytes -= p.bytes();
            if p.shown {
                self.cells -= self.shown_cells(&p.cells);
            }
            p.cells
        });
        let before: Box<[u8]> = cells
            .as_ref()
            .and_then(|c| c.get(&at.field).cloned())
            .unwrap_or_else(|| file_value.into());
        // An empty value in a field a short row lacks is no change either.
        let cells_map = cells.get_or_insert_with(BTreeMap::new);
        if value == file_value {
            cells_map.remove(&at.field);
        } else {
            cells_map.insert(at.field, value.into());
        }
        if let Some(cells) = cells.filter(|c| !c.is_empty()) {
            let line = encode_line(record, &cells, delimiter);
            let patch = RowPatch { cells, line, shown };
            self.bytes += patch.bytes();
            if shown {
                self.cells += self.shown_cells(&patch.cells);
            }
            self.patches.insert(at.row, patch);
        }
        before
    }

    /// Adds rows starting as `lines` (CSV records without line ends) at logical position
    /// `at` (past the end: at the end). `file_rows`: the file's data rows.
    pub fn insert_rows(&mut self, file_rows: u64, at: u64, lines: Vec<Box<[u8]>>) -> RowsChange {
        let at = at.min(self.logical_rows(file_rows));
        let added = lines
            .into_iter()
            .enumerate()
            .map(|(k, line)| {
                let id = RowId::added(self.added.len() as u32);
                self.added.push(line);
                (at + k as u64, id)
            })
            .collect();
        let change = RowsChange {
            removed: Vec::new(),
            added,
        };
        self.change_rows(file_rows, &change, true);
        change
    }

    /// Deletes the rows at logical positions `rows` (any order; repeats and positions past
    /// the end ignored). Their changes are kept for undo.
    pub fn delete_rows(&mut self, file_rows: u64, rows: &[u64]) -> RowsChange {
        let n = self.logical_rows(file_rows);
        let mut rows: Vec<u64> = rows.iter().copied().filter(|&r| r < n).collect();
        rows.sort_unstable();
        rows.dedup();
        let removed = rows
            .into_iter()
            .map(|r| (r, self.id_at(file_rows, r)))
            .collect();
        let change = RowsChange {
            removed,
            added: Vec::new(),
        };
        self.change_rows(file_rows, &change, true);
        change
    }

    /// Applies an undo step forward (redo) or back (undo).
    pub fn apply(&mut self, file: &Rows<'_>, step: &Step, forward: bool) {
        let file_rows = file.index().row_count();
        if forward {
            if let Some(rows) = &step.rows {
                self.change_rows(file_rows, rows, true);
            }
            if let Some(c) = &step.columns {
                self.set_columns(c.after.clone());
            }
            for c in &step.cells {
                self.set(file, c.at, &c.after);
            }
        } else {
            for c in step.cells.iter().rev() {
                self.set(file, c.at, &c.before);
            }
            if let Some(c) = &step.columns {
                self.set_columns(c.before.clone());
            }
            if let Some(rows) = &step.rows {
                self.change_rows(file_rows, rows, false);
            }
        }
    }

    /// Rows shown: the file's, or the order list's.
    pub fn logical_rows(&self, file_rows: u64) -> u64 {
        self.order.as_ref().map_or(file_rows, |o| o.len() as u64)
    }

    /// The row at logical position `row` (which must be below [`Self::logical_rows`]).
    fn id_at(&self, file_rows: u64, row: u64) -> RowId {
        match &self.order {
            Some(o) => o[row as usize],
            None => {
                debug_assert!(row < file_rows);
                RowId::file(row as u32)
            }
        }
    }

    /// Removes every change.
    pub fn clear(&mut self) {
        *self = Edits::new();
    }
}

/// A record of `fields` empty fields with `delimiter`, as a new row starts.
pub fn empty_line(fields: usize, delimiter: u8) -> Box<[u8]> {
    if fields <= 1 {
        // One empty field alone would be a blank line, which readers skip.
        return b"\"\"".to_vec().into_boxed_slice();
    }
    vec![delimiter; fields - 1].into_boxed_slice()
}

/// `record` with `cells` put in, as one CSV record with the least quoting.
fn encode_line(record: &Record, cells: &BTreeMap<usize, Box<[u8]>>, delimiter: u8) -> Box<[u8]> {
    let last = cells.keys().next_back().map_or(0, |&f| f + 1);
    let n = record.len().max(last);
    let mut line = Vec::with_capacity(64);
    for i in 0..n {
        if i > 0 {
            line.push(delimiter);
        }
        let v = cells
            .get(&i)
            .map(|v| &v[..])
            .or_else(|| record.get(i))
            .unwrap_or(&[]);
        push_field(&mut line, v, delimiter, false, n == 1);
    }
    line.into_boxed_slice()
}

/// `fields` as one CSV record with the least quoting (an added or pasted row).
pub fn encode_fields<'f>(
    fields: impl ExactSizeIterator<Item = &'f [u8]>,
    delimiter: u8,
) -> Box<[u8]> {
    let n = fields.len();
    let mut line = Vec::with_capacity(64);
    for (i, v) in fields.enumerate() {
        if i > 0 {
            line.push(delimiter);
        }
        push_field(&mut line, v, delimiter, false, n == 1);
    }
    if n == 0 {
        return empty_line(1, delimiter);
    }
    line.into_boxed_slice()
}

#[cfg(test)]
mod tests;
