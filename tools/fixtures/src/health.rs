//! `variants/health.csv`: a file with one of everything the file check (step 14) looks
//! for, and the expected findings and column profile in its manifest entry.
//!
//! The invalid UTF-8 bytes sit between the start, middle and end samples that encoding
//! detection reads (64 KiB each), so the file is still detected as UTF-8.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use crate::manifest::{Checks, ColumnCheck, DuplicateName, Variant};
use crate::row::{COLUMNS, Row, Style, fill};
use crate::variants::{Enc, spec, variant};

/// Data rows of `health.csv`.
pub const HEALTH_ROWS: u64 = 2_000;
/// Rows where every field is empty.
const EMPTY_ROWS: [u64; 2] = [150, 1500];
/// Rows ending with CRLF (all others: LF).
const CRLF_ROWS: [u64; 3] = [700, 701, 1800];
/// Rows followed by blank lines, and how many.
const BLANK_AFTER: [(u64, u64); 2] = [(300, 1), (1200, 2)];
/// Rows whose note gets bytes that aren't UTF-8.
const BAD_UTF8_ROWS: [u64; 2] = [500, 1400];
/// Column whose header repeats column 5 (`symbol`), and the column with no name.
const DUP_NAME_COLUMN: usize = 14;
const EMPTY_NAME_COLUMN: usize = 19;

/// A value that starts or ends with a space, a tab or a non-breaking space.
fn padded(v: &[u8]) -> bool {
    let sp = |b: &u8| *b == b' ' || *b == b'\t';
    v.first().is_some_and(sp)
        || v.last().is_some_and(sp)
        || v.starts_with(b"\xC2\xA0")
        || v.ends_with(b"\xC2\xA0")
}

fn push_field(out: &mut Vec<u8>, f: &[u8]) {
    if f.iter().any(|&b| matches!(b, b',' | b'"' | b'\n' | b'\r')) {
        out.push(b'"');
        for &b in f {
            if b == b'"' {
                out.push(b'"');
            }
            out.push(b);
        }
        out.push(b'"');
    } else {
        out.extend_from_slice(f);
    }
}

fn push_row(out: &mut Vec<u8>, fields: &[Vec<u8>], eol: &[u8]) {
    for (k, f) in fields.iter().enumerate() {
        if k > 0 {
            out.push(b',');
        }
        push_field(out, f);
    }
    out.extend_from_slice(eol);
}

/// Per column: empty cells, distinct values, and min / max by the column's plain order.
#[derive(Default)]
struct ColumnStats {
    empty: u64,
    seen: HashSet<Vec<u8>>,
    min: Option<Vec<u8>>,
    max: Option<Vec<u8>>,
}

/// Compares two cells.
type Order = fn(&[u8], &[u8]) -> std::cmp::Ordering;

/// Order of a column's values: `id` by value, `trade_date` and `symbol` as text.
fn ordered_columns(c: usize) -> Option<Order> {
    fn by_value(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        let n = |v: &[u8]| std::str::from_utf8(v).ok()?.parse::<i64>().ok();
        n(a).cmp(&n(b))
    }
    fn as_text(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        a.cmp(b)
    }
    match COLUMNS[c] {
        "id" => Some(by_value),
        "trade_date" | "symbol" => Some(as_text),
        _ => None,
    }
}

/// Writes `health.csv` into `dir` and returns its manifest entry.
pub fn health(dir: &Path, seed: u64) -> io::Result<Variant> {
    let mut names: Vec<Vec<u8>> = COLUMNS.iter().map(|n| n.as_bytes().to_vec()).collect();
    names[DUP_NAME_COLUMN] = b"symbol".to_vec();
    names[EMPTY_NAME_COLUMN].clear();
    let mut out = Vec::new();
    push_row(&mut out, &names, b"\n");

    let mut c = Checks {
        duplicate_names: vec![DuplicateName {
            name: "symbol".into(),
            columns: vec![5, DUP_NAME_COLUMN as u64],
        }],
        empty_names: vec![EMPTY_NAME_COLUMN as u64],
        ..Checks::default()
    };
    let mut stats: Vec<ColumnStats> = (0..COLUMNS.len()).map(|_| ColumnStats::default()).collect();
    let mut row = Row::default();
    for i in 0..HEALTH_ROWS {
        fill(&mut row, seed, i, Style::default());
        let mut f: Vec<Vec<u8>> = row.fields.iter().map(|v| v.as_bytes().to_vec()).collect();
        if EMPTY_ROWS.contains(&i) {
            f.iter_mut().for_each(Vec::clear);
        } else {
            if i % 97 == 5 {
                f[16].push(b' ');
            }
            if i % 211 == 3 {
                f[5].insert(0, b' ');
            }
            if i == 333 {
                f[13].insert(0, b'\t');
            }
            if i == 444 {
                f[10].extend_from_slice("\u{a0}".as_bytes());
            }
            if BAD_UTF8_ROWS.contains(&i) {
                f[17].extend_from_slice(b" \xFF\xFEbad");
            }
        }

        let spaced = f.iter().filter(|v| padded(v)).count() as u64;
        if spaced > 0 {
            c.space_rows.push(i);
            c.space_cells += spaced;
        }
        if f.iter().all(Vec::is_empty) {
            c.empty_rows.push(i);
        }
        if BAD_UTF8_ROWS.contains(&i) {
            c.invalid_utf8_rows.push(i);
        }
        for (k, v) in f.iter().enumerate() {
            let s = &mut stats[k];
            if v.is_empty() {
                s.empty += 1;
                continue;
            }
            s.seen.insert(v.clone());
            if let Some(cmp) = ordered_columns(k) {
                if s.min.as_ref().is_none_or(|m| cmp(v, m).is_lt()) {
                    s.min = Some(v.clone());
                }
                if s.max.as_ref().is_none_or(|m| cmp(v, m).is_gt()) {
                    s.max = Some(v.clone());
                }
            }
        }

        let crlf = CRLF_ROWS.contains(&i);
        if crlf {
            c.other_line_end_rows.push(i);
        }
        push_row(&mut out, &f, if crlf { b"\r\n" } else { b"\n" });
        if let Some(&(_, n)) = BLANK_AFTER.iter().find(|(r, _)| *r == i) {
            c.blank_after_rows.push(i);
            c.blank_lines += n;
            out.extend(std::iter::repeat_n(b'\n', n as usize));
        }
    }
    let text = |v: Option<Vec<u8>>| v.map(|v| String::from_utf8_lossy(&v).into_owned());
    c.columns = stats
        .into_iter()
        .enumerate()
        .map(|(k, s)| ColumnCheck {
            column: k as u64,
            empty: s.empty,
            unique: s.seen.len() as u64,
            min: text(s.min),
            max: text(s.max),
        })
        .collect();
    std::fs::write(dir.join("health.csv"), out)?;

    let mut v = variant(
        &spec("health.csv", "", Enc::Utf8, b','),
        HEALTH_ROWS,
        COLUMNS.len() as u64,
    );
    v.description = "File check: padded values, empty rows, blank lines, a few CRLF rows, \
                     invalid UTF-8, duplicate and empty header names"
        .into();
    v.checks = Some(c);
    Ok(v)
}
