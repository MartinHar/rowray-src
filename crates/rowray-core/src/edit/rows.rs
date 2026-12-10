//! [`Rows`]: the one way to read a file's rows, with its edits.

use std::ops::Range;

use crate::edit::{Edits, NO_EDITS, RowId, RowPatch};
use crate::index::RowIndex;
use crate::record::{FieldParser, FieldStream, Record};
use crate::source::CsvSource;

/// A file's rows as the user sees them: the mapped text through its row index, with the
/// edit layer on top. Row numbers are logical (positions once rows were added or
/// deleted; the file's data rows before). Cheap to copy; hand it to every reader.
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

    /// Data rows shown (header excluded): the file's, plus rows added, less rows deleted.
    #[inline]
    pub fn row_count(&self) -> u64 {
        self.edits.logical_rows(self.index.row_count())
    }

    /// `true` once rows were added or deleted: row numbers are no longer the file's.
    #[inline]
    pub fn is_reordered(&self) -> bool {
        self.edits.order().is_some()
    }

    /// The row at logical position `row`, if there is one.
    #[inline]
    pub fn id(&self, row: u64) -> Option<RowId> {
        match self.edits.order() {
            Some(o) => usize::try_from(row).ok().and_then(|i| o.get(i)).copied(),
            None => (row < self.index.row_count()).then(|| RowId::file(row as u32)),
        }
    }

    /// The logical position of row `id`, if it is shown (a search through the order list
    /// once rows were added or deleted).
    pub fn position_of(&self, id: RowId) -> Option<u64> {
        match self.edits.order() {
            Some(o) => o.iter().position(|&r| r == id).map(|p| p as u64),
            None => id
                .file_row()
                .map(u64::from)
                .filter(|&r| r < self.index.row_count()),
        }
    }

    /// The file's data row shown at logical position `row` (`None` for an added row).
    #[inline]
    pub fn source_row(&self, row: u64) -> Option<u64> {
        if self.edits.order().is_none() {
            return (row < self.index.row_count()).then_some(row);
        }
        self.id(row)?.file_row().map(u64::from)
    }

    /// Row `row` as one record to parse: the edited line, the mapped record (which may end
    /// with line ends), or an added row's line. Empty past the end.
    #[inline]
    pub fn raw(&self, row: u64) -> &'a [u8] {
        if self.edits.is_empty() {
            return self.file_original(row);
        }
        match self.id(row) {
            Some(id) => self.raw_id(id),
            None => &[],
        }
    }

    /// Row `id` as one record to parse, with its changes.
    pub fn raw_id(&self, id: RowId) -> &'a [u8] {
        if let Some(p) = self.edits.patch(id) {
            return p.line();
        }
        self.original_id(id)
    }

    /// Row `row` without cell changes: as mapped (with its line end) for a file row, the
    /// starting line for an added row. Empty past the end.
    #[inline]
    pub fn original(&self, row: u64) -> &'a [u8] {
        if self.edits.order().is_none() {
            return self.file_original(row);
        }
        self.id(row).map_or(&[], |id| self.original_id(id))
    }

    fn original_id(&self, id: RowId) -> &'a [u8] {
        match id.file_row() {
            Some(r) => self.file_original(u64::from(r)),
            None => self.edits.added_line(id).unwrap_or(&[]),
        }
    }

    /// The file's data row `row` as mapped (with its line end). Empty past the end.
    #[inline]
    pub fn file_original(&self, row: u64) -> &'a [u8] {
        self.index
            .row_range(row)
            .and_then(|r| self.text.get(r))
            .unwrap_or(&[])
    }

    /// The changes of the row at logical position `row`, if any.
    #[inline]
    pub fn patch(&self, row: u64) -> Option<&'a RowPatch> {
        if self.edits.is_empty() {
            return None;
        }
        self.edits.patch(self.id(row)?)
    }

    /// `true` if the cell at logical row `row`, logical column `column` was changed.
    pub fn is_changed(&self, row: u64, column: usize) -> bool {
        self.changed(row, column).is_some()
    }

    /// `true` if the row at logical position `row` has a changed cell in a column shown.
    pub fn row_changed(&self, row: u64) -> bool {
        self.patch(row).is_some_and(|p| match self.edits.columns() {
            None => true,
            Some(l) => p.cells().any(|(f, _)| l.column_of(f).is_some()),
        })
    }

    /// The value typed in the cell at logical row `row`, logical column `column`, if it
    /// was changed.
    pub fn changed(&self, row: u64, column: usize) -> Option<&'a [u8]> {
        self.patch(row)?.get(self.edits.field_of(column))
    }

    /// Columns shown: the file's fields (header and widest row), or the column layer's.
    pub fn column_count(&self) -> usize {
        match self.edits.columns() {
            Some(l) => l.order().len(),
            None => self.file_fields(),
        }
    }

    /// The file's own field count: its header's or widest row's.
    pub fn file_fields(&self) -> usize {
        let widest = self
            .index
            .broken()
            .iter()
            .map(|b| b.fields)
            .max()
            .unwrap_or(0);
        usize::try_from(self.index.expected_fields().max(widest)).unwrap_or(usize::MAX)
    }

    /// `true` if the file is read with a header row.
    pub fn has_header(&self) -> bool {
        self.index.has_header()
    }

    /// Puts `record` (a row parsed from [`Self::raw`]) in logical column order, once
    /// columns were changed. Nothing to do before.
    #[inline]
    pub fn project(&self, record: &mut Record) {
        if let Some(l) = self.edits.columns() {
            record.project(l.order());
        }
    }

    /// Byte range in the mapped text of the file row at logical position `row`.
    pub fn range(&self, row: u64) -> Option<Range<usize>> {
        self.index.row_range(self.source_row(row)?)
    }

    /// The header record, with column changes (in logical order, without a line end).
    /// Empty without one.
    pub fn header(&self) -> &'a [u8] {
        match self.edits.columns() {
            Some(l) => l.header(),
            None => self.file_header(),
        }
    }

    /// The file's own header record as mapped. Empty without one.
    pub fn file_header(&self) -> &'a [u8] {
        self.index
            .header_range()
            .and_then(|r| self.text.get(r))
            .unwrap_or(&[])
    }

    /// Parses row `row` (with its edits) into `record`, in logical column order.
    #[inline]
    pub fn read(&self, row: u64, parser: &mut FieldParser, record: &mut Record) {
        parser.parse(self.raw(row), record);
        self.project(record);
    }

    /// Calls `f(column, field)` for each field of row `row` in logical column order, as
    /// [`FieldStream::for_each`] does.
    #[inline]
    pub fn stream(
        &self,
        row: u64,
        stream: &mut FieldStream,
        f: impl FnMut(usize, Option<&[u8]>) -> bool,
    ) -> usize {
        stream.for_each_in(self.raw(row), self.edits.columns().map(|l| l.order()), f)
    }

    /// Parses the header (with column changes) into `record`.
    pub fn read_header(&self, parser: &mut FieldParser, record: &mut Record) {
        parser.parse(self.header(), record);
    }
}
