//! State of one file's grid: columns, layout, scroll position, cursor, detail pane and
//! Go to row. Drawing is in [`crate::ui::grid`]. Only the rows on screen are parsed, each
//! frame, from the mapped file through the row index (no row cache: one screen parses in
//! about 10 µs).

pub mod cell;
pub mod edit;
pub mod health;
pub mod layout;
pub mod out;
pub mod search;
pub mod selection;
pub mod totals;
pub mod view;

use std::sync::Arc;

use rowray_core::{
    BrokenRecord, ColumnKind, CsvSource, FieldParser, NumberFormat, Record, RowIndex, column_kinds,
    header_hash,
};

pub use health::{HealthState, HealthStatus, Page};
pub use layout::ColumnLayout;
pub use search::SearchState;
pub use selection::Selection;
pub use totals::{TotalsJob, TotalsStatus};
pub use view::ViewState;

/// Bytes of one row parsed for the grid. A longer row (one huge cell, or an unclosed
/// quote that runs to the end of the file) shows its first part; the cells past it show
/// [`ROW_CUT_MARK`] instead of a value.
pub const MAX_ROW_BYTES: usize = 256 << 10;
/// Shown in cells that lie past [`MAX_ROW_BYTES`] of a very long row.
pub const ROW_CUT_MARK: &str = "… (row too long to show here)";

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
        let widest = index.broken().iter().map(|b| b.fields).max().unwrap_or(0);
        let all = index.expected_fields().max(widest);
        let total = usize::try_from(all).map_or(MAX_COLUMNS, |n| n.min(MAX_COLUMNS));
        let expected = usize::try_from(index.expected_fields()).map_or(total, |n| n.min(total));
        let mut header = Vec::new();
        if let Some(range) = index.header_range() {
            let mut record = Record::default();
            let bytes = &source.bytes()[range];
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

/// Go to row: the text typed and the last error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoTo {
    /// What the user typed.
    pub text: String,
    /// Why the last attempt failed.
    pub error: Option<String>,
    /// Put the keyboard in the field on the next frame.
    pub focus: bool,
}

/// What the last frame drew (tests and the debug overlay).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawStats {
    /// First row on screen.
    pub first_row: u64,
    /// Rows parsed for the frame.
    pub rows_parsed: usize,
    /// Columns drawn (frozen and scrolling).
    pub columns_drawn: usize,
}

/// A cell drawn in the last frame (recorded only when [`GridState::record_cells`] is set).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnCell {
    /// Data row (0-based).
    pub row: u64,
    /// Column id.
    pub column: usize,
    /// Its text as drawn.
    pub text: String,
    /// Left edge on screen.
    pub x: f32,
    /// Top edge on screen.
    pub y: f32,
}

/// Toggles asked for from the grid's toolbar; the app takes them each frame (they change
/// saved settings).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShellRequests {
    /// Show spaces on or off.
    pub toggle_spaces: bool,
    /// The columns panel on or off.
    pub toggle_columns: bool,
    /// Compare this file with another one.
    pub compare_with: bool,
    /// Native Calm: the inspector's × (hide the inspector).
    pub close_inspector: bool,
    /// The Edit switch.
    pub toggle_edit: bool,
    /// Save the file.
    pub save: bool,
}

/// One file's grid.
#[derive(Debug, Default)]
pub struct GridState {
    columns: Option<Arc<Columns>>,
    /// Index the columns were read from: (records, complete).
    columns_of: (u64, bool),
    /// Order, widths, hidden and frozen columns.
    pub layout: ColumnLayout,
    /// Top of the view in rows (row `scroll.floor()` is the first, partly scrolled).
    pub scroll: f64,
    /// Sideways scroll of the unfrozen columns, in points.
    pub scroll_x: f32,
    /// The cell under the keyboard cursor: (data row, visible column position).
    pub cursor: Option<(u64, usize)>,
    /// Bring this row into view on the next frame.
    pub scroll_to: Option<u64>,
    /// Bring this visible column position into view on the next frame.
    pub scroll_to_col: Option<usize>,
    /// The selected cells.
    pub selection: Selection,
    /// A drag that selects is under way.
    pub selecting: bool,
    /// Number format chosen per column id (`None`: detected).
    pub formats: Vec<Option<NumberFormat>>,
    /// What each column holds (type badges), from the first rows.
    pub kinds: Vec<ColumnKind>,
    /// The formats `kinds` were read with.
    kinds_formats: Vec<Option<NumberFormat>>,
    /// xxh3 hash of the header row (`None` without a header), once the columns are read.
    pub header_hash: Option<u64>,
    /// The app looked for a saved layout for this file.
    pub layout_loaded: bool,
    /// The layout last saved (or restored), to notice changes.
    pub layout_saved: Option<ColumnLayout>,
    /// Totals of the selection.
    pub totals: TotalsJob,
    /// The list of skipped cells is shown.
    pub skipped_open: bool,
    /// The cell detail pane is shown.
    pub detail_open: bool,
    /// Search: the text, options and results.
    pub search: SearchState,
    /// Sort and filter: which rows are shown, in what order.
    pub view: ViewState,
    /// The page shown: the rows, or the file's health.
    pub page: Page,
    /// The file check and column profile (step 14).
    pub health: HealthState,
    /// The Go to row field, while shown.
    pub goto: Option<GoTo>,
    /// Toggles for the app (Show spaces, columns panel).
    pub requests: ShellRequests,
    /// Copy and export.
    pub out: out::OutState,
    /// Editing: the Edit switch, the changed cells, undo and redo.
    pub edit: edit::EditState,
    /// What the last frame drew.
    pub stats: DrawStats,
    /// Test hook: record the drawn cells in [`drawn`](Self::drawn).
    pub record_cells: bool,
    /// Cells drawn in the last frame, if recorded.
    pub drawn: Vec<DrawnCell>,
    records: Vec<Record>,
    parser: Option<FieldParser>,
}

impl GridState {
    /// Reads the column names when the index changes (the full index can add extra
    /// columns); the layout keeps what the user did.
    pub fn sync(&mut self, source: &CsvSource, index: &RowIndex) {
        let of = (index.record_count(), index.is_complete());
        if self.columns.is_some() && self.columns_of == of {
            if self.kinds_formats != self.formats {
                self.read_kinds(source, index);
            }
            return;
        }
        let columns = Columns::new(source, index);
        if self.columns.is_none() {
            self.header_hash = header_hash(source, index);
        }
        self.layout.ensure_len(columns.len());
        self.formats.resize(columns.len(), None);
        self.columns = Some(Arc::new(columns));
        self.columns_of = of;
        self.read_kinds(source, index);
        let total = self.view.len(index);
        if let Some((r, _)) = &mut self.cursor
            && *r >= total
        {
            *r = total.saturating_sub(1);
        }
    }

    /// Guesses each column's kind from the first rows (about 200 rows; once per index and
    /// when a number format changes).
    fn read_kinds(&mut self, source: &CsvSource, index: &RowIndex) {
        let ids: Vec<usize> = (0..self.layout.len()).collect();
        self.kinds = column_kinds(self.edit.rows(source, index), &ids, &self.formats);
        self.kinds_formats = self.formats.clone();
    }

    /// Stops every worker job of this grid (before the file is released).
    pub fn stop_jobs(&mut self) {
        self.search.cancel();
        self.view.stop();
        self.health.stop();
        self.totals.cancel();
        self.out.stop();
    }

    /// Hands the current edit layer to the jobs (search, sort and filter, check), so what
    /// they start next reads it and what they showed is known to be out of date.
    pub fn share_edits(&mut self) {
        let snap = self.edit.snap();
        if self.search.edits.version != snap.version {
            self.search.edits = snap.clone();
            self.view.edits = snap.clone();
            self.health.edits = snap;
        }
    }

    /// Rows were added or deleted (already in the edit layer): the view follows, search
    /// will search it, and the edits are shared with the jobs.
    pub fn follow_rows(&mut self, change: &rowray_core::edit::RowsChange, forward: bool) {
        self.share_edits();
        self.view.follow(change, forward);
        self.search.rows = self.view.current().cloned();
        self.totals.clear();
    }

    /// The kind of column `id`.
    pub fn kind(&self, id: usize) -> ColumnKind {
        self.kinds.get(id).copied().unwrap_or(ColumnKind::Empty)
    }

    /// Rows shown (all data rows, or those of the sort and filter view).
    pub fn row_total(&self, index: &RowIndex) -> u64 {
        self.view.len(index)
    }

    /// The data row shown at grid row `pos` (see [`ViewState::file_row`]).
    pub fn file_row(&self, pos: u64) -> u64 {
        self.view.file_row(pos)
    }

    /// "Row 308 113 of 5 111 750": the file's row number of the cursor (or of the top row),
    /// also when the rows are sorted or filtered. `counting`: the index isn't complete.
    pub fn position_text(&self, index: &RowIndex, counting: bool) -> String {
        let total = self.row_total(index);
        let file_total = self.edit.row_count(index);
        let row = self
            .cursor
            .map_or(self.scroll.floor().max(0.0) as u64, |(r, _)| r);
        let of = if counting {
            format!("{}+ (counting…)", crate::ui::format_count(file_total))
        } else {
            crate::ui::format_count(file_total)
        };
        if total == 0 && self.view.current().is_some() {
            "No rows pass the filter".to_owned()
        } else if total == 0 {
            "No rows".to_owned()
        } else {
            let file_row = self.file_row(row.min(total - 1));
            format!(
                "Row {} of {of}",
                crate::ui::format_count(file_row.saturating_add(1))
            )
        }
    }

    /// The rows shown changed (a new sort or filter): back to the top, nothing selected.
    /// The search runs again on the new rows (the caller asks for it).
    pub fn rows_changed(&mut self) {
        self.scroll = 0.0;
        self.cursor = None;
        self.scroll_to = None;
        self.selection.clear();
        self.selecting = false;
        self.skipped_open = false;
        self.totals.clear();
    }

    /// The columns, once [`sync`](Self::sync) ran.
    pub fn columns(&self) -> Option<&Arc<Columns>> {
        self.columns.as_ref()
    }

    /// Parses grid rows `first..first + count` (fewer at the end), through the sort and
    /// filter view if there is one. The records are reused from frame to frame. Rows longer than [`MAX_ROW_BYTES`] are
    /// parsed up to that length (see [`row_is_cut`]).
    pub fn read_rows(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        first: u64,
        count: u64,
    ) -> &[Record] {
        let parser = self
            .parser
            .get_or_insert_with(|| FieldParser::new(source.dialect().delimiter));
        let end = first.saturating_add(count).min(self.view.len(index));
        let n = usize::try_from(end.saturating_sub(first)).unwrap_or(0);
        if self.records.len() < n {
            self.records.resize_with(n, Record::default);
        }
        let rows = self.edit.rows(source, index);
        for (k, record) in self.records.iter_mut().take(n).enumerate() {
            let raw = rows.raw(self.view.file_row(first + k as u64));
            parser.parse(&raw[..raw.len().min(MAX_ROW_BYTES)], record);
        }
        &self.records[..n]
    }

    /// The text of one cell at grid row `row`, for the detail pane (bytes as stored, the
    /// row cut as in the grid). `None` past the end of the row.
    pub fn cell_bytes(
        &mut self,
        source: &CsvSource,
        index: &RowIndex,
        row: u64,
        column: usize,
    ) -> Option<Vec<u8>> {
        let rows = self.read_rows(source, index, row, 1);
        rows.first()?.get(column).map(<[u8]>::to_vec)
    }
}

/// `true` if data row `row` is longer than [`MAX_ROW_BYTES`] (only its start is shown).
pub fn row_is_cut(index: &RowIndex, row: u64) -> bool {
    index
        .row_range(row)
        .is_some_and(|r| r.len() > MAX_ROW_BYTES)
}

/// The broken record of data row `row`, if it is broken (binary search).
pub fn broken_row(index: &RowIndex, row: u64) -> Option<&BrokenRecord> {
    let record = row + u64::from(index.has_header());
    let broken = index.broken();
    let i = broken.partition_point(|b| b.record < record);
    broken.get(i).filter(|b| b.record == record)
}

/// The next broken data row after `row` (wrapping to the first), if any.
pub fn next_broken_row(index: &RowIndex, after: Option<u64>) -> Option<u64> {
    let header = u64::from(index.has_header());
    let rows = || {
        index
            .broken()
            .iter()
            .filter_map(move |b| b.record.checked_sub(header))
    };
    match after {
        Some(r) => rows().find(|&x| x > r).or_else(|| rows().next()),
        None => rows().next(),
    }
}

/// Parses a typed row number (`1 234`, `1,234`, `1234`): 1-based, within `1..=total`.
///
/// # Errors
/// A user-facing message.
pub fn parse_row_number(text: &str, total: u64) -> Result<u64, String> {
    let digits: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',' && *c != '_' && *c != '\'')
        .collect();
    let range = || {
        if total == 0 {
            "This file has no rows.".to_owned()
        } else {
            format!("Rows go from 1 to {}.", crate::ui::format_count(total))
        }
    };
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("Type a row number. {}", range()))?;
    if n == 0 || n > total {
        return Err(range());
    }
    Ok(n - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rowray_core::{CancelToken, OpenOptions, Progress};

    fn open(text: &[u8]) -> (CsvSource, RowIndex, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "rowray-grid-{}-{}.csv",
            std::process::id(),
            text.len()
        ));
        std::fs::write(&path, text).unwrap();
        let source = CsvSource::open(
            &path,
            &OpenOptions::default(),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        let index = RowIndex::build(
            source.bytes(),
            &source.dialect(),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        (source, index, path)
    }

    #[test]
    fn columns_rows_and_broken_rows() {
        let (source, index, path) =
            open(b"id,name,note\n007,a,x\n2,b\n3,c,y,EXTRA,MORE\n4,\"multi\nline\",z\n");
        let mut grid = GridState::default();
        grid.sync(&source, &index);
        let cols = grid.columns().unwrap().clone();
        assert_eq!(cols.len(), 5);
        assert_eq!(cols.name(0), "id");
        assert_eq!(cols.name(3), "extra 1");
        assert!(cols.is_extra(4) && !cols.is_extra(2));
        assert_eq!(grid.layout.visible().len(), 5);
        let rows = grid.read_rows(&source, &index, 0, 100);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].get(0), Some(&b"007"[..]));
        assert_eq!(rows[2].get(4), Some(&b"MORE"[..]));
        assert_eq!(rows[3].get(1), Some(&b"multi\nline"[..]));
        assert_eq!(grid.read_rows(&source, &index, 3, 10).len(), 1);
        assert!(grid.read_rows(&source, &index, 9, 10).is_empty());
        assert_eq!(
            grid.cell_bytes(&source, &index, 0, 0).as_deref(),
            Some(&b"007"[..])
        );
        assert!(broken_row(&index, 0).is_none());
        assert_eq!(broken_row(&index, 1).map(|b| b.line), Some(3));
        assert!(broken_row(&index, 2).is_some());
        assert_eq!(next_broken_row(&index, None), Some(1));
        assert_eq!(next_broken_row(&index, Some(1)), Some(2));
        assert_eq!(next_broken_row(&index, Some(2)), Some(1));
        assert!(!row_is_cut(&index, 0));
        drop(source);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn columns_are_capped_and_the_rest_counted() {
        // One broken row with 30 000 fields.
        let mut text = b"a,b\n1,2\n".to_vec();
        text.extend(std::iter::repeat_n(b',', 29_999));
        text.push(b'\n');
        let (source, index, path) = open(&text);
        let cols = Columns::new(&source, &index);
        assert_eq!(cols.len(), MAX_COLUMNS);
        assert_eq!(cols.not_shown(), 30_000 - MAX_COLUMNS as u64);
        assert_eq!(cols.name(0), "a");
        drop(source);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn row_numbers() {
        assert_eq!(parse_row_number("1", 10), Ok(0));
        assert_eq!(parse_row_number(" 1,000 ", 5000), Ok(999));
        assert_eq!(parse_row_number("1\u{202f}000", 5000), Ok(999));
        assert!(parse_row_number("0", 10).is_err());
        assert!(parse_row_number("11", 10).is_err());
        assert!(parse_row_number("abc", 10).is_err());
        assert_eq!(
            parse_row_number("1", 0),
            Err("This file has no rows.".to_owned())
        );
    }
}
