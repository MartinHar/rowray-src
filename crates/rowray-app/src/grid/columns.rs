//! Names of the grid's columns: the header's, "Column N" without one, and "extra N" for
//! the fields of rows wider than the header.

use rowray_core::edit::Edits;
use rowray_core::{CsvSource, FieldParser, Record, RowIndex};

use super::{MAX_ROW_BYTES, cell};

/// Most columns the grid shows. A file (or one broken row) with more fields would
/// otherwise make the grid allocate a name and a layout entry per field; the fields past
/// this are counted and reported, never silently dropped.
pub const MAX_COLUMNS: usize = 16_384;

/// Names of the grid's columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Columns {
    names: Vec<String>,
    expected: usize,
    /// Columns past [`MAX_COLUMNS`] that the grid doesn't show.
    not_shown: u64,
}

impl Columns {
    /// Header names as stored ("Column N" without a header, or for a header with fewer
    /// names), plus "extra N" columns for rows with more fields than expected, so no field
    /// is out of sight.
    pub fn new(source: &CsvSource, index: &RowIndex) -> Self {
        Columns::with_edits(source, index, &rowray_core::edit::NO_EDITS)
    }

    /// [`Self::new`] with the column changes of `edits` (added, deleted, renamed columns;
    /// no extra columns then: every row has every column).
    pub fn with_edits(source: &CsvSource, index: &RowIndex, edits: &Edits) -> Self {
        let rows = rowray_core::edit::Rows::of(source, index).with_edits(edits);
        let widest = index.broken().iter().map(|b| b.fields).max().unwrap_or(0);
        let all = match edits.columns() {
            Some(l) => l.order().len() as u64,
            None => index.expected_fields().max(widest),
        };
        let total = usize::try_from(all).map_or(MAX_COLUMNS, |n| n.min(MAX_COLUMNS));
        let expected = match edits.columns() {
            Some(_) => total,
            None => usize::try_from(index.expected_fields()).map_or(total, |n| n.min(total)),
        };
        let mut header = Vec::new();
        if index.has_header() && (index.header_range().is_some() || edits.columns().is_some()) {
            let mut record = Record::default();
            let bytes = rows.header();
            FieldParser::new(source.dialect().delimiter)
                .parse(&bytes[..bytes.len().min(MAX_ROW_BYTES)], &mut record);
            header.extend(
                record
                    .iter()
                    .map(|f| cell::grid_text(f, 200).text)
                    .take(total),
            );
        }
        let names = (0..total)
            .map(|i| match header.get(i) {
                Some(n) => n.clone(),
                None if i < expected => format!("Column {}", i + 1),
                None => format!("extra {}", i + 1 - expected),
            })
            .collect();
        Columns {
            names,
            expected,
            not_shown: all.saturating_sub(total as u64),
        }
    }

    /// Columns the file has past [`MAX_COLUMNS`], which the grid doesn't show.
    pub fn not_shown(&self) -> u64 {
        self.not_shown
    }

    /// Column count, extra columns included.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// No columns (an empty file).
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Name of column `id`.
    pub fn name(&self, id: usize) -> &str {
        self.names.get(id).map_or("", String::as_str)
    }

    /// `true` for a column only some broken rows have.
    pub fn is_extra(&self, id: usize) -> bool {
        id >= self.expected
    }

    /// Columns every row should have (the header's count), without extra columns.
    pub fn expected(&self) -> usize {
        self.expected
    }
}
