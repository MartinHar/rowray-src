//! `compare/`: files `a.csv` and `b.csv` with known differences, and `compare_manifest.json`.
//!
//! B is A with: removed rows, added rows, one changed cell in some rows (real value change,
//! case only, surrounding spaces only, same number written differently, ±0.01), duplicate
//! keys on each side, one empty key on each side, swapped neighbouring rows, reordered
//! columns and two renamed columns.

use crate::csvw::{Dialect, push_record};
use crate::manifest::{
    ChangedCell, ColumnMap, CompareManifest, DuplicateKey, KeyRef, file_name, write_json,
};
use crate::rng::Rng;
use crate::row::{COLUMNS, NUMERIC, Row, Style, col, fill, push_decimal};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Column order of B as indexes into `COLUMNS`.
pub const B_ORDER: [usize; 20] = [
    0, 3, 1, 2, 4, 6, 5, 7, 8, 9, 11, 10, 12, 13, 14, 16, 15, 17, 18, 19,
];
/// Renamed columns (A name → B name).
pub const RENAMED: [(usize, &str); 2] =
    [(col::AMOUNT, "total_amount"), (col::CUSTOMER, "customer")];
/// Ids of added rows start here (never used by A).
pub const ADDED_ID_BASE: u64 = 900_000_001;
/// Rows with `i % SWAP_EVERY == SWAP_AT` are written after the next row in B.
const SWAP_EVERY: u64 = 97;
const SWAP_AT: u64 = 50;
/// Average bytes per row, to turn a size into a row count.
pub const AVG_ROW_BYTES: u64 = 213;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Removed,
    Added,
    Value,
    CaseOnly,
    SpaceOnly,
    NumericFormat,
    SmallDelta,
    DupA,
    DupB,
}

const CYCLE: [Event; 10] = [
    Event::Removed,
    Event::Added,
    Event::Value,
    Event::CaseOnly,
    Event::SpaceOnly,
    Event::NumericFormat,
    Event::SmallDelta,
    Event::DupA,
    Event::DupB,
    Event::Value,
];

/// Options for one pair.
#[derive(Debug, Clone, Copy)]
pub struct Opts {
    pub rows: u64,
    /// About how many rows get an event (removed, added, changed or duplicated).
    pub changes: u64,
    pub seed: u64,
}

fn b_header() -> Vec<&'static str> {
    B_ORDER
        .iter()
        .map(|&c| {
            RENAMED
                .iter()
                .find(|r| r.0 == c)
                .map_or(COLUMNS[c], |r| r.1)
        })
        .collect()
}

struct Plan {
    stride: u64,
    seed: u64,
}

impl Plan {
    fn event(&self, i: u64) -> Option<Event> {
        let block = i / self.stride;
        let at = Rng::new(self.seed, 5, block).below(self.stride);
        (i % self.stride == at).then(|| CYCLE[(block % CYCLE.len() as u64) as usize])
    }
}

/// Writes `a.csv`, `b.csv` and `compare_manifest.json` into `dir`.
pub fn generate(dir: &Path, o: Opts) -> io::Result<CompareManifest> {
    std::fs::create_dir_all(dir)?;
    let (pa, pb) = (dir.join("a.csv"), dir.join("b.csv"));
    let mut wa = BufWriter::with_capacity(8 << 20, File::create(&pa)?);
    let mut wb = BufWriter::with_capacity(8 << 20, File::create(&pb)?);
    let d = Dialect::COMMA;
    let b_cols = b_header();
    let mut buf = Vec::new();
    push_record(&mut buf, COLUMNS, d);
    wa.write_all(&buf)?;
    buf.clear();
    push_record(&mut buf, b_cols.iter().copied(), d);
    wb.write_all(&buf)?;

    let plan = Plan {
        stride: (o.rows / o.changes.max(1)).max(2),
        seed: o.seed,
    };
    let empty_a = o.rows / 2;
    let mut empty_b = o.rows / 3;
    if empty_b % SWAP_EVERY == SWAP_AT {
        empty_b += 1;
    }
    let mut m = CompareManifest {
        file_a: file_name(&pa),
        file_b: file_name(&pb),
        seed: o.seed,
        rows_a: 0,
        rows_b: 0,
        key_columns: vec![COLUMNS[col::ID].to_owned()],
        columns_a: COLUMNS.iter().map(|c| (*c).to_owned()).collect(),
        columns_b: b_cols.iter().map(|c| (*c).to_owned()).collect(),
        column_mapping: RENAMED
            .iter()
            .map(|(c, b)| ColumnMap {
                a: COLUMNS[*c].to_owned(),
                b: (*b).to_owned(),
            })
            .collect(),
        removed: Vec::new(),
        added: Vec::new(),
        changed: Vec::new(),
        unchanged_rows: 0,
        duplicate_keys_a: Vec::new(),
        duplicate_keys_b: Vec::new(),
        empty_key_records_a: Vec::new(),
        empty_key_records_b: Vec::new(),
    };

    let (mut row, mut extra) = (Row::default(), Row::default());
    let mut added = 0u64;
    let mut chunk_b: Vec<u8> = Vec::new();
    let mut pending: Option<(Vec<u8>, u64)> = None;
    for i in 0..o.rows {
        fill(&mut row, o.seed, i, Style::default());
        let key = row.fields[col::ID].clone();
        let ev = plan.event(i);
        // File A.
        buf.clear();
        push_record(&mut buf, row.strs(), d);
        m.rows_a += 1;
        if ev == Some(Event::DupA) {
            push_record(&mut buf, row.strs(), d);
            m.rows_a += 1;
            m.duplicate_keys_a.push(dup(&key));
            m.removed.push(key_ref(&key, 2));
        }
        if i == empty_a {
            fill(&mut extra, o.seed ^ 0xE, i, Style::default());
            extra.fields[col::ID].clear();
            m.empty_key_records_a.push(m.rows_a);
            push_record(&mut buf, extra.strs(), d);
            m.rows_a += 1;
        }
        wa.write_all(&buf)?;

        // File B (built as a chunk so it can be swapped with the next row's chunk).
        chunk_b.clear();
        let mut records = 0u64;
        let mut changed = false;
        match ev {
            Some(Event::Removed) => m.removed.push(key_ref(&key, 1)),
            Some(
                e @ (Event::Value
                | Event::CaseOnly
                | Event::SpaceOnly
                | Event::NumericFormat
                | Event::SmallDelta),
            ) => {
                changed = true;
                m.changed.push(change(&mut row, e, i));
            }
            _ => {}
        }
        if ev != Some(Event::Removed) {
            push_b(&mut chunk_b, &row, d);
            records += 1;
        }
        if ev == Some(Event::DupB) {
            push_b(&mut chunk_b, &row, d);
            records += 1;
            m.duplicate_keys_b.push(dup(&key));
            m.added.push(key_ref(&key, 2));
        }
        if ev == Some(Event::Added) {
            fill(&mut extra, o.seed ^ 0xADD, i, Style::default());
            extra.fields[col::ID] = (ADDED_ID_BASE + added).to_string();
            added += 1;
            push_b(&mut chunk_b, &extra, d);
            records += 1;
            m.added.push(key_ref(&extra.fields[col::ID], 1));
        }
        if i == empty_b {
            fill(&mut extra, o.seed ^ 0xE0, i, Style::default());
            extra.fields[col::ID].clear();
            m.empty_key_records_b.push(m.rows_b + records);
            push_b(&mut chunk_b, &extra, d);
            records += 1;
        }
        if !changed && ev != Some(Event::Removed) {
            m.unchanged_rows += 1;
        }
        if let Some((p, n)) = pending.take() {
            wb.write_all(&chunk_b)?;
            wb.write_all(&p)?;
            m.rows_b += records + n;
        } else if i % SWAP_EVERY == SWAP_AT && i + 1 < o.rows {
            pending = Some((chunk_b.clone(), records));
        } else {
            wb.write_all(&chunk_b)?;
            m.rows_b += records;
        }
    }
    if let Some((p, n)) = pending {
        wb.write_all(&p)?;
        m.rows_b += n;
    }
    wa.flush()?;
    wb.flush()?;
    write_json(&dir.join("compare_manifest.json"), &m)?;
    Ok(m)
}

fn push_b(out: &mut Vec<u8>, row: &Row, d: Dialect) {
    push_record(out, B_ORDER.iter().map(|&c| row.fields[c].as_str()), d);
}

fn key_ref(key: &str, occurrence: u64) -> KeyRef {
    KeyRef {
        key: key.to_owned(),
        occurrence,
    }
}

fn dup(key: &str) -> DuplicateKey {
    DuplicateKey {
        key: key.to_owned(),
        count: 2,
    }
}

/// Changes one cell of `row` (which becomes the B row) and describes the change.
fn change(row: &mut Row, e: Event, i: u64) -> ChangedCell {
    let amount_k = NUMERIC.iter().position(|n| n.0 == col::AMOUNT).unwrap_or(2);
    let (c, kind) = match e {
        Event::Value => {
            let c = [col::AMOUNT, col::STATUS, col::NOTE, col::QUANTITY, 3][(i % 5) as usize];
            (c, "value")
        }
        Event::CaseOnly => (col::STATUS, "case_only"),
        Event::SpaceOnly => (col::CUSTOMER, "space_only"),
        Event::NumericFormat => (col::AMOUNT, "numeric_format"),
        _ => (col::AMOUNT, "small_delta"),
    };
    let a = row.fields[c].clone();
    let b = match (e, c) {
        (Event::Value, col::AMOUNT) => decimal(row.nums[amount_k].unwrap_or(0) + 10_000, 2),
        (Event::Value, col::STATUS) => if a == "FILLED" { "PARTIAL" } else { "FILLED" }.into(),
        (Event::Value, col::NOTE) => format!("Corrected: {a}"),
        (Event::Value, col::QUANTITY) => (a.parse::<i64>().unwrap_or(0) + 1).to_string(),
        (Event::Value, _) => "2019-12-31".into(),
        (Event::CaseOnly, _) => a.to_lowercase(),
        (Event::SpaceOnly, _) => format!(" {a} "),
        (Event::NumericFormat, _) => format!("{a}0"),
        _ => decimal(row.nums[amount_k].unwrap_or(0) + 1, 2),
    };
    row.fields[c] = b.clone();
    ChangedCell {
        key: row.fields[col::ID].clone(),
        column: COLUMNS[c].to_owned(),
        a,
        b,
        kind: kind.to_owned(),
    }
}

fn decimal(v: i64, scale: u32) -> String {
    let mut s = String::new();
    push_decimal(&mut s, v, scale, false, false);
    s
}

/// Rows for a pair of about `size` bytes per file.
pub fn rows_for_size(size: u64) -> u64 {
    (size / AVG_ROW_BYTES).max(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_header_renames_and_reorders() {
        let h = b_header();
        assert_eq!(h.len(), COLUMNS.len());
        assert!(h.contains(&"total_amount") && h.contains(&"customer"));
        let mut sorted = B_ORDER;
        sorted.sort_unstable();
        assert_eq!(sorted, std::array::from_fn(|k| k));
    }

    #[test]
    fn every_event_kind_occurs() {
        let p = Plan {
            stride: 20,
            seed: 42,
        };
        let evs: Vec<Event> = (0..2000).filter_map(|i| p.event(i)).collect();
        assert_eq!(evs.len(), 100);
        for e in CYCLE {
            assert!(evs.contains(&e), "{e:?}");
        }
    }
}
