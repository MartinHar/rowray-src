//! Shared helpers for the fixture tests.
#![allow(dead_code)]

use rust_decimal::Decimal;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// A temporary folder, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-fx-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }

    pub fn root(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// All records of UTF-8 CSV bytes, header included, any field count.
pub fn records(bytes: &[u8], delimiter: u8) -> Vec<Vec<String>> {
    with_lines(bytes, delimiter)
        .into_iter()
        .map(|(_, r)| r)
        .collect()
}

/// All records with the 1-based line they start on.
pub fn with_lines(bytes: &[u8], delimiter: u8) -> Vec<(u64, Vec<String>)> {
    let mut rd = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(bytes);
    let mut out = Vec::new();
    for rec in rd.records() {
        let rec = rec.unwrap();
        let line = rec.position().unwrap().line();
        out.push((line, rec.iter().map(str::to_owned).collect()));
    }
    out
}

/// Exact decimal from a cell written with a dot decimal.
pub fn dec(s: &str) -> Decimal {
    Decimal::from_str_exact(s).unwrap_or_else(|e| panic!("'{s}': {e}"))
}

/// Exact decimal from `1.234,56` style text.
pub fn dec_comma(s: &str) -> Decimal {
    dec(&s.replace('.', "").replace(',', "."))
}

/// Parses a manifest decimal.
pub fn manifest_dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}
