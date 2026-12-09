//! The edit layer (architecture.md §9, DECISIONS 035): changed cells kept on top of the
//! mapped file, which is never written. Every reader goes through [`Rows`], so it sees the
//! edited values; an empty layer costs one `is_empty` check per row.
//!
//! An edited row keeps the values typed per column and the whole row re-encoded as one CSV
//! record (least quoting, no line end). Readers parse that line as they parse a mapped
//! record, so the field parser, the field stream and the search prefilter need no change.

mod history;
mod rows;

use std::collections::BTreeMap;

use crate::export::push_field;
use crate::record::{FieldParser, Record};

pub use history::{CellChange, HISTORY_BYTES, History};
pub use rows::Rows;

/// One cell: data row (0-based, header excluded) and field number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellAt {
    /// Data row.
    pub row: u32,
    /// Field number.
    pub field: usize,
}

/// The changed cells of one data row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowPatch {
    /// Field number → value as typed.
    cells: BTreeMap<usize, Box<[u8]>>,
    /// The row with its changes as one CSV record, without a line end.
    line: Box<[u8]>,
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
}

/// Changed cells of one file, per data row. Values are UTF-8, kept exactly as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edits {
    rows: BTreeMap<u32, RowPatch>,
    /// Changed cells, all rows.
    cells: usize,
    /// Bytes of values and lines held (for the memory shown and the history cap).
    bytes: usize,
}

/// An empty layer, for readers of a file with no edits.
pub static NO_EDITS: Edits = Edits::new();

impl Edits {
    /// No changes.
    pub const fn new() -> Self {
        Edits {
            rows: BTreeMap::new(),
            cells: 0,
            bytes: 0,
        }
    }

    /// `true` when nothing is changed.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Cells whose value differs from the file.
    pub fn cell_count(&self) -> usize {
        self.cells
    }

    /// Rows with at least one changed cell.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Bytes of edited text held.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The changes of data row `row`, if any.
    #[inline]
    pub fn row(&self, row: u64) -> Option<&RowPatch> {
        if self.rows.is_empty() {
            return None;
        }
        self.rows.get(&u32::try_from(row).ok()?)
    }

    /// Edited rows in row order.
    pub fn rows(&self) -> impl Iterator<Item = (u32, &RowPatch)> + '_ {
        self.rows.iter().map(|(&r, p)| (r, p))
    }

    /// `true` if the cell's value differs from the file.
    pub fn is_changed(&self, row: u64, field: usize) -> bool {
        self.row(row).is_some_and(|p| p.cells.contains_key(&field))
    }

    /// Sets a cell to `value` and returns its value before. `original` is the row's record
    /// as mapped (from the row index, without edits), `delimiter` the file's. A value equal
    /// to the file's own is no longer a change. A field past the end of a short row makes
    /// the row longer (the fields between are empty).
    pub fn set(&mut self, original: &[u8], delimiter: u8, at: CellAt, value: &[u8]) -> Box<[u8]> {
        let mut parser = FieldParser::new(delimiter);
        let mut record = Record::default();
        parser.parse(original, &mut record);
        let file_value = record.get(at.field).unwrap_or(&[]);
        let patch = self.rows.remove(&at.row);
        let mut cells = patch.map(|p| {
            self.bytes -= p.bytes();
            self.cells -= p.cells.len();
            p.cells
        });
        let before: Box<[u8]> = cells
            .as_ref()
            .and_then(|c| c.get(&at.field).cloned())
            .unwrap_or_else(|| file_value.into());
        // An empty value in a field a short row lacks is no change either.
        let same_as_file = value == file_value;
        let cells_map = cells.get_or_insert_with(BTreeMap::new);
        if same_as_file {
            cells_map.remove(&at.field);
        } else {
            cells_map.insert(at.field, value.into());
        }
        if let Some(cells) = cells.filter(|c| !c.is_empty()) {
            let line = encode_line(&record, &cells, delimiter);
            let patch = RowPatch { cells, line };
            self.bytes += patch.bytes();
            self.cells += patch.cells.len();
            self.rows.insert(at.row, patch);
        }
        before
    }

    /// Removes every change.
    pub fn clear(&mut self) {
        *self = Edits::new();
    }
}

impl RowPatch {
    fn bytes(&self) -> usize {
        self.line.len() + self.cells.values().map(|v| v.len() + 16).sum::<usize>()
    }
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

#[cfg(test)]
mod tests;
