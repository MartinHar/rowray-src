//! Manifest types written next to fixtures and read back by tests. All decimals are exact
//! decimal strings, never floats.

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// Sum of one numeric column.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ColumnSum {
    pub column: String,
    /// Exact decimal sum of the non-empty cells.
    pub sum: String,
    /// Cells used in the sum.
    pub numeric_count: u64,
    /// Empty cells (not counted).
    pub empty_count: u64,
}

/// How many cells contain a needle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NeedleCount {
    pub needle: String,
    /// Cells containing the needle, case-sensitive.
    pub cells: u64,
    /// Cells containing the needle, ASCII case-insensitive.
    pub cells_case_insensitive: u64,
}

/// `<file>.manifest.json` for a `transactions` file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransactionsManifest {
    pub file: String,
    pub seed: u64,
    pub bytes: u64,
    /// Data records, header excluded.
    pub rows: u64,
    pub columns: Vec<String>,
    pub delimiter: String,
    pub line_ending: String,
    pub key_column: String,
    /// Records with a line break inside a quoted cell.
    pub rows_with_embedded_newline: u64,
    /// LF bytes in the file (more than `rows + 1` because of embedded newlines).
    pub physical_lines: u64,
    pub sums: Vec<ColumnSum>,
    pub needles: Vec<NeedleCount>,
}

/// A record the parser must flag.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrokenRecord {
    /// 0-based data record index (header excluded).
    pub record: u64,
    /// 1-based physical line where the record starts.
    pub line: u64,
    /// `too_many_fields`, `too_few_fields` or `unterminated_quote`.
    pub kind: String,
    /// Fields in this record (for unterminated quotes: as read to the end of the file).
    pub fields: u64,
}

/// One file in `variants/`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Variant {
    pub file: String,
    pub description: String,
    /// `utf-8`, `utf-8-bom`, `utf-16le`, `utf-16be`, `windows-1252`, `empty` or `binary`.
    pub encoding: String,
    /// `,` `;` `\t` `|`, or `None` for empty and binary files.
    pub delimiter: Option<String>,
    /// `lf` or `crlf` (`None` when there is no line ending).
    pub line_ending: Option<String>,
    pub has_header: bool,
    /// Data records, header excluded.
    pub rows: u64,
    /// Fields per regular record.
    pub columns: u64,
    /// `dot` or `comma`.
    pub decimal: String,
    pub trailing_newline: bool,
    pub broken: Vec<BrokenRecord>,
}

/// One row of `numbers.csv`: a raw cell and how the number rules read it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NumberCase {
    pub raw: String,
    /// Exact decimal value, or `None` when the cell is text or empty.
    pub value: Option<String>,
    /// `number`, `text` or `empty`.
    pub kind: String,
    pub note: String,
}

/// `variants/variants_manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VariantsManifest {
    pub seed: u64,
    pub files: Vec<Variant>,
    /// Expected reading of every row of `numbers.csv` (dot-decimal column format).
    pub numbers: Vec<NumberCase>,
}

/// A row present on one side only. `occurrence` is 1-based among rows with the same key,
/// in file order (duplicate keys are paired in order of appearance).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyRef {
    pub key: String,
    pub occurrence: u64,
}

/// One changed cell.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct ChangedCell {
    pub key: String,
    /// Column name in file A.
    pub column: String,
    pub a: String,
    pub b: String,
    /// `value`, `case_only`, `space_only` (surrounding spaces), `numeric_format` (same number,
    /// other text) or `small_delta` (differs by 0.01).
    pub kind: String,
}

/// A renamed column.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ColumnMap {
    pub a: String,
    pub b: String,
}

/// Duplicated key and how many rows carry it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DuplicateKey {
    pub key: String,
    pub count: u64,
}

/// `compare_manifest.json`: everything a key-based compare of A and B must find.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompareManifest {
    pub file_a: String,
    pub file_b: String,
    pub seed: u64,
    pub rows_a: u64,
    pub rows_b: u64,
    pub key_columns: Vec<String>,
    pub columns_a: Vec<String>,
    pub columns_b: Vec<String>,
    /// Renamed columns (all other columns keep their name, in another order).
    pub column_mapping: Vec<ColumnMap>,
    pub removed: Vec<KeyRef>,
    pub added: Vec<KeyRef>,
    pub changed: Vec<ChangedCell>,
    /// Matched rows with no changed cell (empty-key rows excluded).
    pub unchanged_rows: u64,
    pub duplicate_keys_a: Vec<DuplicateKey>,
    pub duplicate_keys_b: Vec<DuplicateKey>,
    /// 0-based data record indexes whose key cell is empty.
    pub empty_key_records_a: Vec<u64>,
    pub empty_key_records_b: Vec<u64>,
}

/// Writes any manifest as pretty JSON, creating the folder.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut text = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    text.push(b'\n');
    std::fs::write(path, text)
}

/// Reads a manifest written by [`write_json`].
pub fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> io::Result<T> {
    serde_json::from_slice(&std::fs::read(path)?).map_err(io::Error::other)
}

/// `<file>.manifest.json`.
pub fn manifest_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".manifest.json");
    name.into()
}

/// File name as a string.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
