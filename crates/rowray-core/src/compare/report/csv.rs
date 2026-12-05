//! The differences as CSV: one line per changed cell, added row or removed row.

use std::io::{self, Write};

use super::{CHECK_ROWS, ReportInput, Rows, status_word};
use crate::compare::Status;
use crate::dialect::LineEnding;
use crate::error::Error;
use crate::export::{line_end, push_field};
use crate::job::{CancelToken, Progress};

/// What [`write_diff_csv`] wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffCsvStats {
    /// Lines written after the header line.
    pub lines: u64,
    /// Values that got a `'` in front (formula protection).
    pub protected: u64,
}

/// Writes every difference as CSV to `out`:
/// `status,row_a,row_b,<key columns>,column,value_a,value_b`.
///
/// A changed row gives one line per changed column, with both values. An added or removed
/// row gives one line with its key and no column. Row numbers are data rows counted from 1,
/// as in the app; key values come from A (from B for an added row). Values are written as
/// stored; a field a broken row lacks is written empty. The file is comma-separated with
/// file A's line ending, and a UTF-8 byte order mark if A has one. With `protect`, values a
/// spreadsheet could run as formulas get `'` in front.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::Write`] if `out` fails.
pub fn write_diff_csv<W: Write>(
    input: &ReportInput,
    protect: bool,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<DiffCsvStats, Error> {
    let io = |source: io::Error| Error::Write {
        place: "the report".to_owned(),
        source,
    };
    let (names_a, _) = input.columns();
    let pairs = &input.options.columns.pairs;
    let keys = input.key_pairs();
    let ending = input
        .a
        .source
        .dialect()
        .line_ending
        .unwrap_or(LineEnding::Lf);
    let mut stats = DiffCsvStats::default();
    let mut line = Vec::new();
    let put = |line: &mut Vec<u8>, k: usize, v: &[u8], stats: &mut DiffCsvStats| {
        put_field(line, k, v, protect, stats);
    };
    if input.a.source.has_bom() {
        out.write_all(b"\xEF\xBB\xBF").map_err(io)?;
    }
    let name = |f: usize| names_a.get(f).map_or("", String::as_str).as_bytes();
    let mut header: Vec<&[u8]> = vec![b"status", b"row_a", b"row_b"];
    header.extend(keys.iter().map(|&k| name(pairs[k].a)));
    header.extend([&b"column"[..], b"value_a", b"value_b"]);
    for (k, v) in header.iter().enumerate() {
        put(&mut line, k, v, &mut stats);
    }
    line.extend_from_slice(line_end(ending));
    out.write_all(&line).map_err(io)?;

    let (mut ra, mut rb) = (Rows::new(input.a), Rows::new(input.b));
    progress.reset(input.difference_count());
    let mut key_values: Vec<Vec<u8>> = Vec::new();
    for (n, row) in input.differences().enumerate() {
        if (n as u64).is_multiple_of(CHECK_ROWS) {
            cancel.check()?;
            progress.add(CHECK_ROWS.min(input.difference_count() - n as u64));
        }
        let row_no = |r: Option<u64>| r.map_or_else(String::new, |r| (r + 1).to_string());
        let (row_a, row_b) = (row_no(row.a()), row_no(row.b()));
        // Key values: from A, or from B for an added row.
        key_values.clear();
        let from_b = row.a().is_none();
        let record = match (row.a(), row.b()) {
            (Some(a), _) => ra.read(a),
            (None, Some(b)) => rb.read(b),
            (None, None) => continue,
        };
        for &k in &keys {
            let f = if from_b { pairs[k].b } else { pairs[k].a };
            key_values.push(record.get(f).unwrap_or(&[]).to_vec());
        }
        let begin = |line: &mut Vec<u8>, stats: &mut DiffCsvStats| {
            line.clear();
            let word = status_word(row.status()).as_bytes();
            put_field(line, 0, word, protect, stats);
            put_field(line, 1, row_a.as_bytes(), protect, stats);
            put_field(line, 2, row_b.as_bytes(), protect, stats);
            for (i, v) in key_values.iter().enumerate() {
                put_field(line, 3 + i, v, protect, stats);
            }
        };
        let after_keys = 3 + keys.len();
        if row.status() == Status::Changed {
            let (Some(a), Some(b)) = (row.a(), row.b()) else {
                continue;
            };
            let changed: Vec<usize> = input.comparison.changed_pairs(row).collect();
            // Both records are needed at once: copy A's changed values first.
            let rec_a = ra.read(a);
            let values_a: Vec<Vec<u8>> = changed
                .iter()
                .map(|&p| rec_a.get(pairs[p].a).unwrap_or(&[]).to_vec())
                .collect();
            let rec_b = rb.read(b);
            for (&p, va) in changed.iter().zip(&values_a) {
                begin(&mut line, &mut stats);
                put(&mut line, after_keys, name(pairs[p].a), &mut stats);
                put(&mut line, after_keys + 1, va, &mut stats);
                let vb = rec_b.get(pairs[p].b).unwrap_or(&[]);
                put(&mut line, after_keys + 2, vb, &mut stats);
                line.extend_from_slice(line_end(ending));
                out.write_all(&line).map_err(io)?;
                stats.lines += 1;
            }
        } else {
            begin(&mut line, &mut stats);
            for i in 0..3 {
                put(&mut line, after_keys + i, b"", &mut stats);
            }
            line.extend_from_slice(line_end(ending));
            out.write_all(&line).map_err(io)?;
            stats.lines += 1;
        }
    }
    out.flush().map_err(io)?;
    Ok(stats)
}

/// Appends field `k` of a line.
fn put_field(line: &mut Vec<u8>, k: usize, v: &[u8], protect: bool, stats: &mut DiffCsvStats) {
    if k > 0 {
        line.push(b',');
    }
    if push_field(line, v, b',', protect, false) {
        stats.protected += 1;
    }
}
