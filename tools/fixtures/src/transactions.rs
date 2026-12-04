//! `transactions`: the main fixture, streamed to any size, with an exact manifest.

use crate::csvw::{Dialect, push_record};
use crate::manifest::{
    ColumnSum, NeedleCount, TransactionsManifest, file_name, manifest_path, write_json,
};
use crate::row::{
    COLUMNS, NEEDLE_COMMON, NEEDLE_RARE, NUMERIC, Needle, Row, Style, decimal_string, fill,
};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Running totals while rows are written.
#[derive(Debug, Default, Clone)]
pub struct Totals {
    pub rows: u64,
    pub newline_rows: u64,
    pub sums: [i128; 5],
    pub numeric: [u64; 5],
    pub empty: [u64; 5],
    pub rare: u64,
    pub common: u64,
    pub common_other_case: u64,
}

impl Totals {
    /// Adds one row.
    pub fn add(&mut self, row: &Row) {
        self.rows += 1;
        self.newline_rows += u64::from(row.has_newline());
        for (k, v) in row.nums.iter().enumerate() {
            match v {
                Some(v) => {
                    self.sums[k] += i128::from(*v);
                    self.numeric[k] += 1;
                }
                None => self.empty[k] += 1,
            }
        }
        match row.needle {
            Needle::None => {}
            Needle::Rare => self.rare += 1,
            Needle::Common => self.common += 1,
            Needle::CommonOtherCase => self.common_other_case += 1,
        }
    }

    /// Column sums for the manifest.
    pub fn column_sums(&self) -> Vec<ColumnSum> {
        NUMERIC
            .iter()
            .enumerate()
            .map(|(k, (c, scale))| ColumnSum {
                column: COLUMNS[*c].to_owned(),
                sum: decimal_string(self.sums[k], *scale),
                numeric_count: self.numeric[k],
                empty_count: self.empty[k],
            })
            .collect()
    }

    /// Needle cell counts for the manifest.
    pub fn needles(&self) -> Vec<NeedleCount> {
        vec![
            NeedleCount {
                needle: NEEDLE_RARE.to_owned(),
                cells: self.rare,
                cells_case_insensitive: self.rare,
            },
            NeedleCount {
                needle: NEEDLE_COMMON.to_owned(),
                cells: self.common,
                cells_case_insensitive: self.common + self.common_other_case,
            },
        ]
    }
}

/// Writes rows `0..` until the file holds at least `size` bytes (header included; the last
/// row may pass `size` by one row). Writes `<file>.manifest.json` too.
pub fn generate(path: &Path, size: u64, seed: u64) -> io::Result<TransactionsManifest> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut w = BufWriter::with_capacity(8 << 20, File::create(path)?);
    let mut buf = Vec::with_capacity(1024);
    push_record(&mut buf, COLUMNS, Dialect::COMMA);
    let mut bytes = buf.len() as u64;
    let mut lines = 1u64;
    w.write_all(&buf)?;
    let mut row = Row::default();
    let mut t = Totals::default();
    while bytes < size {
        buf.clear();
        fill(&mut row, seed, t.rows, Style::default());
        push_record(&mut buf, row.strs(), Dialect::COMMA);
        lines += memchr_count(&buf);
        bytes += buf.len() as u64;
        w.write_all(&buf)?;
        t.add(&row);
    }
    w.flush()?;
    let m = TransactionsManifest {
        file: file_name(path),
        seed,
        bytes,
        rows: t.rows,
        columns: COLUMNS.iter().map(|c| (*c).to_owned()).collect(),
        delimiter: ",".to_owned(),
        line_ending: "lf".to_owned(),
        key_column: COLUMNS[0].to_owned(),
        rows_with_embedded_newline: t.newline_rows,
        physical_lines: lines,
        sums: t.column_sums(),
        needles: t.needles(),
    };
    write_json(&manifest_path(path), &m)?;
    Ok(m)
}

fn memchr_count(b: &[u8]) -> u64 {
    b.iter().filter(|&&c| c == b'\n').count() as u64
}
