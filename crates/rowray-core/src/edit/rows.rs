//! [`Rows`]: the one way to read a file's rows, with its edits.

use std::ops::Range;

use crate::edit::{Edits, NO_EDITS, RowPatch};
use crate::index::RowIndex;
use crate::record::{FieldParser, Record};
use crate::source::CsvSource;

/// A file's rows as the user sees them: the mapped text through its row index, with the
/// edit layer on top. Cheap to copy; hand it to every reader.
#[derive(Debug, Clone, Copy)]
pub struct Rows<'a> {
    text: &'a [u8],
    index: &'a RowIndex,
    delimiter: u8,
    edits: &'a Edits,
}

impl<'a> Rows<'a> {
    /// The rows of an opened file, without edits.
    pub fn of(source: &'a CsvSource, index: &'a RowIndex) -> Self {
        Rows::new(source.bytes(), index, source.dialect().delimiter)
    }

    /// The rows of UTF-8 `text` indexed by `index`, without edits.
    pub fn new(text: &'a [u8], index: &'a RowIndex, delimiter: u8) -> Self {
        Rows {
            text,
            index,
            delimiter,
            edits: &NO_EDITS,
        }
    }

    /// The same rows with `edits` on top.
    #[must_use]
    pub fn with_edits(self, edits: &'a Edits) -> Self {
        Rows { edits, ..self }
    }

    /// The mapped text (UTF-8, as on disk or converted), without edits.
    pub fn text(&self) -> &'a [u8] {
        self.text
    }

    /// The row index.
    pub fn index(&self) -> &'a RowIndex {
        self.index
    }

    /// Field delimiter.
    pub fn delimiter(&self) -> u8 {
        self.delimiter
    }

    /// The edit layer (empty for none).
    pub fn edits(&self) -> &'a Edits {
        self.edits
    }

    /// Data rows (header excluded).
    pub fn row_count(&self) -> u64 {
        self.index.row_count()
    }

    /// Data row `row` as one record to parse: the edited line, or the mapped record (which
    /// may end with line ends). Empty past the end.
    #[inline]
    pub fn raw(&self, row: u64) -> &'a [u8] {
        if let Some(p) = self.edits.row(row) {
            return p.line();
        }
        self.original(row)
    }

    /// Data row `row` as mapped, without edits. Empty past the end.
    #[inline]
    pub fn original(&self, row: u64) -> &'a [u8] {
        self.index
            .row_range(row)
            .and_then(|r| self.text.get(r))
            .unwrap_or(&[])
    }

    /// The changes of data row `row`, if any.
    #[inline]
    pub fn patch(&self, row: u64) -> Option<&'a RowPatch> {
        self.edits.row(row)
    }

    /// Byte range of data row `row` in the mapped text (without edits).
    pub fn range(&self, row: u64) -> Option<Range<usize>> {
        self.index.row_range(row)
    }

    /// The header record (headers are not edited in this step). Empty without one.
    pub fn header(&self) -> &'a [u8] {
        self.index
            .header_range()
            .and_then(|r| self.text.get(r))
            .unwrap_or(&[])
    }

    /// Parses data row `row` (with its edits) into `record`.
    #[inline]
    pub fn read(&self, row: u64, parser: &mut FieldParser, record: &mut Record) {
        parser.parse(self.raw(row), record);
    }
}
