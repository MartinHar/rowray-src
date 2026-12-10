//! Compares two files (architecture.md §6, step 11): rows matched by key columns or by row
//! number, cells compared with optional normalisation and numeric tolerance.
//!
//! The result holds only row numbers, a status and a changed-column bitmask per row; cell
//! text is read from the files when shown. Peak memory is about 40 bytes per row of the
//! two files, whatever their width.

mod cells;
mod check;
mod columns;
mod join;
mod keys;
pub mod report;

use rayon::prelude::*;
use rust_decimal::Decimal;

pub use check::{KeyCheck, SUGGEST_SAMPLE, check_keys, suggest_key};
pub use columns::{ColumnPair, ColumnPlan, Rename, column_names, column_names_of};

use crate::edit::{Edits, Rows};
use crate::error::Error;
use crate::index::RowIndex;
use crate::job::{CancelToken, Progress};
use crate::number::NumberFormat;
use crate::record::{FieldParser, Record};
use crate::source::CsvSource;
use crate::stats::detect_formats;
use cells::Rules;
use keys::KeySpec;

/// "No row" in [`DiffRow`].
const NONE: u32 = u32::MAX;

/// How rows of A and B are matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareKey {
    /// Row 1 with row 1, and so on.
    RowNumber,
    /// By the values of these column pairs (indexes into [`ColumnPlan::pairs`]).
    Columns(Vec<usize>),
}

/// How far apart two numbers may be and still count as equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tolerance {
    /// `|a − b| ≤ value`.
    Absolute(Decimal),
    /// `|a − b| ≤ |a| × value / 100` (relative to file A).
    Percent(Decimal),
}

/// What to compare and how. Every option is off by default: cells must be equal byte for
/// byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareOptions {
    /// Columns compared.
    pub columns: ColumnPlan,
    /// How rows are matched.
    pub key: CompareKey,
    /// Column pairs (indexes into [`ColumnPlan::pairs`]) not compared.
    pub ignored: Vec<usize>,
    /// Ignore spaces around values (keys and cells).
    pub trim: bool,
    /// Ignore upper / lower case (keys and cells).
    pub ignore_case: bool,
    /// Cells that both read as numbers are compared by value (`1.50` = `1.5`), with the
    /// number format of each column detected per file. Keys are never read as numbers.
    pub numbers: bool,
    /// Allowed difference between numbers (turns on `numbers`).
    pub tolerance: Option<Tolerance>,
}

impl CompareOptions {
    /// Exact comparison of `columns`, rows matched by `key`.
    pub fn new(columns: ColumnPlan, key: CompareKey) -> Self {
        CompareOptions {
            columns,
            key,
            ignored: Vec::new(),
            trim: false,
            ignore_case: false,
            numbers: false,
            tolerance: None,
        }
    }
}

/// What happened to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// In both files, no compared cell differs.
    Unchanged,
    /// In both files, at least one compared cell differs.
    Changed,
    /// Only in file A.
    Removed,
    /// Only in file B.
    Added,
}

/// One row of the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffRow {
    a: u32,
    b: u32,
    status: Status,
    /// Changed row number (into the bitmasks), or `NONE`.
    mask: u32,
}

impl DiffRow {
    /// Data row in file A (0-based), unless added.
    pub fn a(&self) -> Option<u64> {
        (self.a != NONE).then_some(u64::from(self.a))
    }

    /// Data row in file B (0-based), unless removed.
    pub fn b(&self) -> Option<u64> {
        (self.b != NONE).then_some(u64::from(self.b))
    }

    /// What happened to the row.
    pub fn status(&self) -> Status {
        self.status
    }
}

/// A key found on more than one row of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Duplicate {
    /// First data row with the key (0-based).
    pub first_row: u32,
    /// Rows with the key.
    pub count: u32,
}

/// Rows of each status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub unchanged: u64,
    pub changed: u64,
    pub removed: u64,
    pub added: u64,
}

/// The result of [`compare`].
#[derive(Debug, Clone, Default)]
pub struct Comparison {
    /// Rows in A's order; an added row comes right after the matched row before it in B.
    rows: Vec<DiffRow>,
    masks: Vec<u64>,
    words: usize,
    /// Rows of each status.
    pub counts: Counts,
    /// Changed rows per column pair.
    pub changed_per_pair: Vec<u64>,
    /// Keys found more than once in A (sorted by first row). Their rows are paired with
    /// B's rows of the same key in order of appearance.
    pub duplicates_a: Vec<Duplicate>,
    /// Keys found more than once in B.
    pub duplicates_b: Vec<Duplicate>,
    /// Removed rows (sorted) whose key B has too, but on fewer rows: the rows past B's
    /// count are left over. Every other removed row's key is not in B at all.
    pub extra_a: Vec<u32>,
    /// Added rows (sorted) whose key A has too, on fewer rows.
    pub extra_b: Vec<u32>,
    /// Data rows of A whose key is empty: not matched, not in [`rows`](Self::rows).
    pub empty_keys_a: Vec<u32>,
    /// Data rows of B whose key is empty.
    pub empty_keys_b: Vec<u32>,
    /// Data rows flagged broken (wrong field count, open quote) in A and in B. They are
    /// compared as read; a field a row lacks differs from any value, even an empty one.
    pub broken_a: u64,
    pub broken_b: u64,
}

impl Comparison {
    /// Every matched, removed and added row.
    pub fn rows(&self) -> &[DiffRow] {
        &self.rows
    }

    /// `true` if column pair `pair` differs in `row`.
    pub fn is_changed(&self, row: &DiffRow, pair: usize) -> bool {
        self.mask(row)
            .and_then(|m| m.get(pair / 64))
            .is_some_and(|w| w & (1 << (pair % 64)) != 0)
    }

    /// Column pairs that differ in `row`, in order.
    pub fn changed_pairs<'s>(&'s self, row: &DiffRow) -> impl Iterator<Item = usize> + 's {
        let mask = self.mask(row).unwrap_or(&[]);
        mask.iter().enumerate().flat_map(|(w, &bits)| {
            (0..64)
                .filter(move |i| bits & (1 << i) != 0)
                .map(move |i| w * 64 + i)
        })
    }

    fn mask(&self, row: &DiffRow) -> Option<&[u64]> {
        if row.mask == NONE {
            return None;
        }
        let at = row.mask as usize * self.words;
        self.masks.get(at..at + self.words)
    }
}

/// One opened file to compare.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    pub source: &'a CsvSource,
    /// Its complete row index.
    pub index: &'a RowIndex,
    /// Its edited cells ([`NO_EDITS`](crate::edit::NO_EDITS) for none).
    pub edits: &'a Edits,
}

impl<'a> Side<'a> {
    /// A file without edits.
    pub fn new(source: &'a CsvSource, index: &'a RowIndex) -> Self {
        Side {
            source,
            index,
            edits: &crate::edit::NO_EDITS,
        }
    }

    /// Its rows, with its edits.
    pub fn rows(&self) -> Rows<'a> {
        Rows::of(self.source, self.index).with_edits(self.edits)
    }
}

/// Compares `a` with `b`. Progress counts rows read; runs on all cores.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::NoKeyColumns`] / [`Error::KeyColumnMissing`] for a bad
/// key; [`Error::TooManyRows`] past 4 294 967 294 rows.
pub fn compare(
    a: Side,
    b: Side,
    options: &CompareOptions,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Comparison, Error> {
    let formats = if options.numbers || options.tolerance.is_some() {
        let fa: Vec<usize> = options.columns.pairs.iter().map(|p| p.a).collect();
        let fb: Vec<usize> = options.columns.pairs.iter().map(|p| p.b).collect();
        let da = detect_formats(a.rows(), &fa);
        let db = detect_formats(b.rows(), &fb);
        da.into_iter().zip(db).collect()
    } else {
        Vec::new()
    };
    let ta = Text::new(a.rows())?;
    let tb = Text::new(b.rows())?;
    run(
        &ta,
        &tb,
        options,
        formats,
        xxhash_rust::xxh3::xxh3_64,
        cancel,
        progress,
    )
}

/// The data rows of one file.
#[derive(Clone, Copy)]
struct Text<'a> {
    data: Rows<'a>,
    index: &'a RowIndex,
    delimiter: u8,
    rows: u32,
}

impl<'a> Text<'a> {
    fn new(data: Rows<'a>) -> Result<Self, Error> {
        let rows = u32::try_from(data.row_count())
            .ok()
            .filter(|&r| r != NONE)
            .ok_or(Error::TooManyRows)?;
        Ok(Text {
            data,
            index: data.index(),
            delimiter: data.delimiter(),
            rows,
        })
    }

    fn parse(&self, row: u32, parser: &mut FieldParser, record: &mut Record) {
        self.data.read(u64::from(row), parser, record);
    }

    fn broken_rows(&self) -> u64 {
        let header = u64::from(self.index.has_header());
        let broken = self.index.broken().iter();
        broken.filter(|r| r.record >= header).count() as u64
    }
}

fn run(
    a: &Text,
    b: &Text,
    options: &CompareOptions,
    formats: Vec<(NumberFormat, NumberFormat)>,
    hash: fn(&[u8]) -> u64,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Comparison, Error> {
    let plan = &options.columns;
    progress.reset(2 * (u64::from(a.rows) + u64::from(b.rows)));
    let mut result = Comparison {
        words: 0,
        broken_a: a.broken_rows(),
        broken_b: b.broken_rows(),
        ..Comparison::default()
    };
    let mut joined = match &options.key {
        CompareKey::RowNumber => {
            let n = a.rows.min(b.rows);
            progress.add(u64::from(a.rows) + u64::from(b.rows));
            join::Joined {
                pairs: (0..n).map(|r| (r, r)).collect(),
                removed: (n..a.rows).collect(),
                added: (n..b.rows).collect(),
                ..join::Joined::default()
            }
        }
        CompareKey::Columns(_) => {
            let spec = key_spec(options, hash)?;
            let (table_a, table_b) = rayon::join(
                || keys::key_table(a, &spec, false, cancel, progress),
                || keys::key_table(b, &spec, true, cancel, progress),
            );
            let (table_a, table_b) = (table_a?, table_b?);
            result.empty_keys_a = table_a.empty;
            result.empty_keys_b = table_b.empty;
            join::join(a, b, &spec, &table_a.entries, &table_b.entries, cancel)?
        }
    };
    cancel.check()?;
    joined.pairs.par_sort_unstable();
    let rules = Rules {
        fields: plan
            .pairs
            .iter()
            .enumerate()
            .map(|(k, p)| (!options.ignored.contains(&k)).then_some((p.a, p.b)))
            .collect(),
        trim: options.trim,
        fold: options.ignore_case,
        numbers: options.numbers || options.tolerance.is_some(),
        tolerance: options.tolerance,
        formats,
    };
    let cells = cells::compare_pairs(a, b, &rules, &joined.pairs, cancel, progress)?;
    result.words = rules.words();
    result.masks = cells.masks;
    result.changed_per_pair = cells.per_pair;
    result.counts = Counts {
        changed: (result.masks.len() / result.words) as u64,
        unchanged: (cells.rows.len() - result.masks.len() / result.words) as u64,
        removed: joined.removed.len() as u64,
        added: joined.added.len() as u64,
    };
    result.rows = order(cells.rows, &joined, b.rows);
    joined.dup_a.sort_unstable_by_key(|d| d.first_row);
    joined.dup_b.sort_unstable_by_key(|d| d.first_row);
    result.duplicates_a = joined.dup_a;
    result.duplicates_b = joined.dup_b;
    joined.extra_a.sort_unstable();
    joined.extra_b.sort_unstable();
    result.extra_a = joined.extra_a;
    result.extra_b = joined.extra_b;
    progress.add(progress.total());
    Ok(result)
}

/// How keys are built for `options` (key columns by pair).
fn key_spec(options: &CompareOptions, hash: fn(&[u8]) -> u64) -> Result<KeySpec, Error> {
    let CompareKey::Columns(keys) = &options.key else {
        return Err(Error::NoKeyColumns);
    };
    if keys.is_empty() {
        return Err(Error::NoKeyColumns);
    }
    let pairs = &options.columns.pairs;
    let key_pairs = keys
        .iter()
        .map(|&k| pairs.get(k).copied().ok_or(Error::KeyColumnMissing))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(KeySpec {
        fields_a: key_pairs.iter().map(|p| p.a).collect(),
        fields_b: key_pairs.iter().map(|p| p.b).collect(),
        trim: options.trim,
        fold: options.ignore_case,
        hash,
    })
}

/// All rows in A's order; an added row right after the matched row before it in B (rows
/// added before any match come first).
fn order(matched: Vec<DiffRow>, joined: &join::Joined, rows_b: u32) -> Vec<DiffRow> {
    // For each row of B: the A row it is matched with, then (for the others) the A row of
    // the last matched B row before it.
    let mut anchor = vec![NONE; rows_b as usize];
    for r in &matched {
        anchor[r.b as usize] = r.a;
    }
    let mut last = NONE;
    for a in &mut anchor {
        if *a == NONE {
            *a = last;
        } else {
            last = *a;
        }
    }
    let mut rows = matched;
    rows.reserve_exact(joined.removed.len() + joined.added.len());
    rows.extend(joined.removed.iter().map(|&a| DiffRow {
        a,
        b: NONE,
        status: Status::Removed,
        mask: NONE,
    }));
    rows.extend(joined.added.iter().map(|&b| DiffRow {
        a: NONE,
        b,
        status: Status::Added,
        mask: NONE,
    }));
    // NONE + 1 wraps to 0: added rows with no match before them come first.
    rows.par_sort_unstable_by_key(|r| match r.status {
        Status::Added => (anchor[r.b as usize].wrapping_add(1), 1u8, r.b),
        _ => (r.a.wrapping_add(1), 0, r.b),
    });
    rows
}

#[cfg(test)]
mod tests;
