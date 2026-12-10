//! Writing a file whose columns were changed (step 22): every record is written again
//! from its fields in the new column order, with the file's line end; the header gets the
//! new names. Rows the index found broken are written with the full column count and
//! counted.

use std::io::Write;

use super::{Sink, broken_kind, ends_with_break, line_end};
use crate::edit::{ColumnLayer, Rows, encode_fields};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// Rows between checks for cancel.
const STEP_ROWS: u64 = 4096;

pub(super) fn write_columns<W: Write>(
    rows: &Rows<'_>,
    layer: &ColumnLayer,
    sink: &mut Sink<'_, W>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(), Error> {
    let text = rows.text();
    let eol = line_end(rows);
    let n = rows.row_count();
    let mut wrote_line = false;
    if rows.has_header() {
        sink.text(layer.header())?;
        wrote_line = true;
    }
    let (mut parser, mut record) = (FieldParser::new(rows.delimiter()), Record::default());
    for row in 0..n {
        if row % STEP_ROWS == 0 {
            cancel.check()?;
        }
        if wrote_line {
            sink.text(eol)?;
        }
        rows.read(row, &mut parser, &mut record);
        sink.text(&encode_fields(record.iter(), rows.delimiter()))?;
        wrote_line = true;
        if let Some(file_row) = rows.source_row(row) {
            progress.add(rows.file_original(file_row).len() as u64);
            sink.stats.broken_rewritten += u64::from(broken_kind(rows, file_row).is_some());
        }
        if let Some(p) = rows.patch(row) {
            sink.stats.rows_changed += 1;
            sink.stats.cells_changed += p
                .cells()
                .filter(|&(f, _)| layer.column_of(f).is_some())
                .count() as u64;
        }
    }
    // A final line end when the file had one.
    if wrote_line && (text.is_empty() || ends_with_break(text)) {
        sink.text(eol)?;
    }
    Ok(())
}
