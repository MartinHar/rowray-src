//! Row views (step 09): which data rows the grid shows, and in what order, after a filter
//! and a sort. The file is never reordered: a view is a `Vec<u32>` of data row numbers
//! (architecture.md §4). Totals and search take a view and work on its positions.
//!
//! [`build_view`] runs on all cores in chunks that check for cancel and report progress.

mod date;
mod filter;
mod follow;
mod sort;

use rayon::prelude::*;

pub use date::{Instant, read_iso_date};
pub use filter::{
    Combine, Condition, Filter, FilterCounts, FilterError, FilterOp, RowFilter, RowSet,
};
pub use sort::{SortAs, SortInfo, SortKey};

use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::number::NumberFormat;
use crate::record::{FieldParser, Record};
use crate::search::Haystack;
use sort::{ChunkKeys, Keys, guess_kind};

/// Rows per unit of work (cancel and progress between units).
const CHUNK_ROWS: usize = 16_384;

/// The rows a grid shows: data row numbers in display order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowView {
    rows: Vec<u32>,
    /// Positions (in `rows`) of broken rows, ascending.
    broken: Vec<u32>,
    /// `rows` is ascending (filtered, not sorted).
    file_order: bool,
    /// Data rows in the file.
    total: u64,
    /// A filter was applied.
    filtered: bool,
    /// Cells the filter couldn't test as asked.
    pub filter_counts: FilterCounts,
    /// What each sort column was compared as.
    pub sort: Vec<SortInfo>,
}

impl RowView {
    /// Rows shown.
    pub fn len(&self) -> u64 {
        self.rows.len() as u64
    }

    /// No rows shown (the filter matched nothing).
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Data rows in the file (shown or not).
    pub fn total_rows(&self) -> u64 {
        self.total
    }

    /// A filter narrowed the rows.
    pub fn is_filtered(&self) -> bool {
        self.filtered
    }

    /// The rows are sorted.
    pub fn is_sorted(&self) -> bool {
        !self.sort.is_empty()
    }

    /// Data row shown at `pos`.
    pub fn row(&self, pos: u64) -> Option<u64> {
        let i = usize::try_from(pos).ok()?;
        self.rows.get(i).map(|&r| u64::from(r))
    }

    /// Data rows in display order.
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// Where data row `row` is shown, or `None` if the filter hides it. Binary search
    /// when the rows are in file order, else a scan (a few ms for 5 million rows).
    pub fn position_of(&self, row: u64) -> Option<u64> {
        let r = u32::try_from(row).ok()?;
        if self.file_order {
            self.rows.binary_search(&r).ok().map(|p| p as u64)
        } else {
            self.rows.iter().position(|&x| x == r).map(|p| p as u64)
        }
    }

    /// Positions of broken rows, ascending.
    pub fn broken_positions(&self) -> &[u32] {
        &self.broken
    }
}

/// Builds the view of `hay`'s rows that pass `filter`, sorted by `sort` (both optional;
/// `hay.view` is ignored: views start from the whole file). `formats` gives each field's
/// number format (missing: dot decimal). Progress counts rows.
///
/// # Errors
/// [`Error::Cancelled`], or [`Error::TooManyRows`] past `u32::MAX` data rows.
pub fn build_view(
    hay: &Haystack<'_>,
    filter: Option<&RowFilter>,
    sort: &[SortKey],
    formats: &[NumberFormat],
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<RowView, Error> {
    let n = hay.rows.row_count();
    let n32 = u32::try_from(n).map_err(|_| Error::TooManyRows)?;
    let filter = filter.filter(|f| !f.is_empty());
    let phases = u64::from(filter.is_some()) + u64::from(!sort.is_empty());
    progress.reset(n.saturating_mul(phases.max(1)));

    let mut view = RowView {
        total: n,
        filtered: filter.is_some(),
        file_order: true,
        ..RowView::default()
    };
    view.rows = match filter {
        Some(f) => filter_rows(hay, f, n32, cancel, progress, &mut view.filter_counts)?,
        None => (0..n32).collect(),
    };
    if !sort.is_empty() {
        let (order, info) = sort_rows(hay, &view.rows, sort, formats, n, cancel, progress)?;
        view.rows = order;
        view.sort = info;
        view.file_order = false;
    }
    cancel.check()?;
    view.broken = broken_positions(hay, &view.rows);
    progress.reset(1);
    progress.add(1);
    Ok(view)
}

fn units(n: usize) -> Vec<std::ops::Range<usize>> {
    (0..n)
        .step_by(CHUNK_ROWS)
        .map(|a| a..(a + CHUNK_ROWS).min(n))
        .collect()
}

fn raw<'a>(hay: &Haystack<'a>, row: u64) -> &'a [u8] {
    hay.raw(row)
}

fn filter_rows(
    hay: &Haystack<'_>,
    filter: &RowFilter,
    n: u32,
    cancel: &CancelToken,
    progress: &Progress,
    counts: &mut FilterCounts,
) -> Result<Vec<u32>, Error> {
    // A row set (a finding's rows) narrows the rows first; rows past the end are dropped.
    let only = filter.only().map(|s| {
        let rows = s.rows();
        &rows[..rows.partition_point(|&r| r < n)]
    });
    let m = only.map_or(n as usize, <[u32]>::len);
    // Progress counts the file's rows: scale the set's units to them.
    let step = |len: usize| (len as u64).saturating_mul(u64::from(n)) / (m as u64).max(1);
    let parts: Vec<Result<(Vec<u32>, FilterCounts), Error>> = units(m)
        .into_par_iter()
        .map_init(
            || (FieldParser::new(hay.delimiter()), Record::default()),
            |(parser, record), unit| {
                cancel.check()?;
                let mut kept = Vec::new();
                let mut c = FilterCounts::default();
                for i in unit.clone() {
                    // `i` < `n`, which fits in `u32`.
                    let row = only.map_or(i as u32, |rows| rows[i]);
                    if !filter.has_conditions() {
                        kept.push(row);
                        continue;
                    }
                    parser.parse(raw(hay, u64::from(row)), record);
                    if filter.test(record, &mut c) {
                        kept.push(row);
                    }
                }
                progress.add(step(unit.len()));
                Ok((kept, c))
            },
        )
        .collect();
    let mut rows = Vec::new();
    for part in parts {
        let (kept, c) = part?;
        rows.extend_from_slice(&kept);
        counts.add(c);
    }
    Ok(rows)
}

fn sort_rows(
    hay: &Haystack<'_>,
    rows: &[u32],
    sort: &[SortKey],
    formats: &[NumberFormat],
    total: u64,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(Vec<u32>, Vec<SortInfo>), Error> {
    let format = |f: usize| formats.get(f).copied().unwrap_or_default();
    let mut parser = FieldParser::new(hay.delimiter());
    let mut record = Record::default();
    // Auto: the kind is guessed from the first rows shown.
    let mut sample: Vec<Record> = Vec::new();
    if sort.iter().any(|k| k.sort_as == SortAs::Auto) {
        for &row in rows.iter().take(200) {
            parser.parse(raw(hay, u64::from(row)), &mut record);
            sample.push(record.clone());
        }
    }
    let columns: Vec<(usize, SortAs, NumberFormat)> = sort
        .iter()
        .map(|k| {
            let kind = match k.sort_as {
                SortAs::Auto => guess_kind(
                    sample.iter().filter_map(|r| r.get(k.column)),
                    format(k.column),
                ),
                other => other,
            };
            (k.column, kind, format(k.column))
        })
        .collect();

    let m = rows.len();
    let step = |len: usize| (len as u64).saturating_mul(total) / (m as u64).max(1);
    let parts: Vec<Result<ChunkKeys, Error>> = units(m)
        .into_par_iter()
        .enumerate()
        .map_init(
            || (FieldParser::new(hay.delimiter()), Record::default()),
            |(parser, record), (id, unit)| {
                cancel.check()?;
                let mut keys = ChunkKeys::new(columns.len(), unit.len());
                for &row in &rows[unit.clone()] {
                    parser.parse(raw(hay, u64::from(row)), record);
                    // Chunk ids are below `m / CHUNK_ROWS`, far below `u32::MAX`.
                    keys.push(record, &columns, id as u32);
                }
                progress.add(step(unit.len()));
                Ok(keys)
            },
        )
        .collect();
    let mut all = Keys {
        columns: (0..columns.len()).map(|_| Vec::with_capacity(m)).collect(),
        arenas: Vec::new(),
        descending: sort.iter().map(|k| k.descending).collect(),
    };
    let mut info: Vec<SortInfo> = columns
        .iter()
        .map(|&(column, kind, _)| SortInfo {
            column,
            kind,
            others: 0,
            empty: 0,
        })
        .collect();
    for part in parts {
        let part = part?;
        for (k, keys) in part.keys.into_iter().enumerate() {
            all.columns[k].extend(keys);
            info[k].others += part.others[k];
            info[k].empty += part.empty[k];
        }
        all.arenas.push(part.arena);
    }
    cancel.check()?;
    let order = all.order(m);
    Ok((order.into_iter().map(|i| rows[i as usize]).collect(), info))
}

fn broken_positions(hay: &Haystack<'_>, rows: &[u32]) -> Vec<u32> {
    let index = hay.rows.index();
    let header = u64::from(index.has_header());
    let broken: Vec<u64> = index
        .broken()
        .iter()
        .filter_map(|b| b.record.checked_sub(header))
        .collect();
    if broken.is_empty() {
        return Vec::new();
    }
    rows.par_iter()
        .enumerate()
        .filter(|(_, r)| {
            hay.rows
                .source_row(u64::from(**r))
                .is_some_and(|s| broken.binary_search(&s).is_ok())
        })
        // Positions are below `rows.len()`, which fits in `u32`.
        .map(|(p, _)| p as u32)
        .collect()
}
