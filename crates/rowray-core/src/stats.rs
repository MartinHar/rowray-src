//! Totals of selected cells (step 07): count, numeric count, sum, average, min, max and the
//! cells left out. Numbers are read with [`crate::number`] and added as exact decimals.
//!
//! A selection is a list of [`CellBlock`]s (rows × fields) that may overlap. They are cut
//! into row [`Segment`]s, each with the set of fields selected in it, so every cell counts
//! once. Rows are read with a [`FieldStream`] (no allocation, stops after the last selected
//! field) on all cores, in chunks that check for cancel and report progress.

use std::ops::Range;

use rayon::prelude::*;
use rust_decimal::Decimal;

use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::number::{Currency, FormatVote, NumberFormat, Reading, read_number};
use crate::record::FieldStream;
use crate::{CsvSource, RowIndex};

/// Rows sampled to detect a column's [`NumberFormat`].
pub const SAMPLE_ROWS: u64 = 200;
/// Skipped cells listed in [`Totals::skipped_cells`]; the rest are only counted.
pub const MAX_LISTED: usize = 1000;
/// Rows per unit of work (cancel and progress between units).
const CHUNK_ROWS: u64 = 32_768;

/// Selected cells: data rows `rows` (0-based, header excluded) × fields `fields`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CellBlock {
    /// Data rows.
    pub rows: Range<u64>,
    /// Field numbers (0-based), in any order.
    pub fields: Vec<usize>,
}

/// Rows in which the same fields are selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// Data rows.
    pub rows: Range<u64>,
    /// Field numbers, sorted, each once.
    pub fields: Vec<usize>,
}

/// Cuts overlapping blocks into segments that don't overlap: each selected cell lies in
/// exactly one segment. Rows past `row_count` are dropped.
pub fn segments(blocks: &[CellBlock], row_count: u64) -> Vec<Segment> {
    let clamp = |r: &Range<u64>| r.start.min(row_count)..r.end.min(row_count);
    let mut cuts: Vec<u64> = blocks
        .iter()
        .filter(|b| !b.fields.is_empty())
        .flat_map(|b| {
            let r = clamp(&b.rows);
            [r.start, r.end]
        })
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<Segment> = Vec::new();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let mut fields: Vec<usize> = blocks
            .iter()
            .filter(|bl| {
                let r = clamp(&bl.rows);
                r.start <= a && r.end >= b
            })
            .flat_map(|bl| bl.fields.iter().copied())
            .collect();
        fields.sort_unstable();
        fields.dedup();
        if fields.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.rows.end == a && last.fields == fields => last.rows.end = b,
            _ => out.push(Segment { rows: a..b, fields }),
        }
    }
    out
}

/// Selected cells in `segments`.
pub fn cell_count(segments: &[Segment]) -> u64 {
    segments
        .iter()
        .map(|s| (s.rows.end - s.rows.start).saturating_mul(s.fields.len() as u64))
        .fold(0, u64::saturating_add)
}

/// Bytes of the rows `segments` cover (to decide whether the work is small).
pub fn bytes_covered(index: &RowIndex, segments: &[Segment]) -> u64 {
    segments
        .iter()
        .filter(|s| !s.rows.is_empty())
        .map(|s| {
            let start = index.row_range(s.rows.start).map_or(0, |r| r.start);
            let end = index.row_range(s.rows.end - 1).map_or(start, |r| r.end);
            end.saturating_sub(start) as u64
        })
        .sum()
}

/// A cell: data row and field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CellRef {
    /// Data row (0-based).
    pub row: u64,
    /// Field (0-based).
    pub field: usize,
}

/// Totals of a selection. Every selected cell is in exactly one of `empty`, `numeric`,
/// `skipped` and `missing`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    /// Non-empty cells (numbers and text).
    pub count: u64,
    /// Empty cells (not counted).
    pub empty: u64,
    /// Cells used in the sum.
    pub numeric: u64,
    /// Non-empty cells that aren't numbers (left out of the sum).
    pub skipped: u64,
    /// Selected fields that broken rows don't have.
    pub missing: u64,
    /// Exact sum of the numbers (meaningless when `overflow` is set).
    pub sum: Decimal,
    /// The sum went past what a decimal holds exactly (28–29 digits).
    pub overflow: bool,
    /// Smallest number.
    pub min: Option<Decimal>,
    /// Largest number.
    pub max: Option<Decimal>,
    /// Numbers written as a percent (`12%` read as 0.12).
    pub percent: u64,
    /// Currencies seen, with the cells of each, sorted by code.
    pub currencies: Vec<(Currency, u64)>,
    /// The first [`MAX_LISTED`] skipped cells, by row then field.
    pub skipped_cells: Vec<CellRef>,
}

impl Totals {
    /// Sum / numeric count, rounded to 10 decimals without trailing zeros.
    pub fn average(&self) -> Option<Decimal> {
        if self.numeric == 0 || self.overflow {
            return None;
        }
        self.sum
            .checked_div(Decimal::from(self.numeric))
            .map(|a| a.round_dp(10).normalize())
    }

    /// More than one currency among the numbers.
    pub fn mixed_currencies(&self) -> bool {
        self.currencies.len() > 1
    }

    /// Cells looked at (empty, numbers, text and missing).
    pub fn cells(&self) -> u64 {
        self.count + self.empty + self.missing
    }

    fn add_number(&mut self, value: Decimal) {
        self.numeric += 1;
        self.add_sum(value);
        self.min = Some(self.min.map_or(value, |m| m.min(value)));
        self.max = Some(self.max.map_or(value, |m| m.max(value)));
    }

    fn add_sum(&mut self, value: Decimal) {
        if self.overflow {
            return;
        }
        // `Decimal` rounds rather than fail when the exact sum needs more than 96 bits; a
        // smaller scale than the inputs' means digits were dropped.
        let want_scale = self.sum.scale().max(value.scale());
        match self.sum.checked_add(value) {
            Some(s) if s.scale() >= want_scale => self.sum = s,
            _ => self.overflow = true,
        }
    }

    fn add_currency(&mut self, c: Currency, n: u64) {
        match self.currencies.binary_search_by(|(x, _)| x.cmp(&c)) {
            Ok(i) => self.currencies[i].1 += n,
            Err(i) => self.currencies.insert(i, (c, n)),
        }
    }

    fn skip(&mut self, cell: CellRef) {
        self.skipped += 1;
        if self.skipped_cells.len() < MAX_LISTED {
            self.skipped_cells.push(cell);
        }
    }

    /// Adds `later` (cells after these in file order).
    fn merge(&mut self, later: Totals) {
        self.count += later.count;
        self.empty += later.empty;
        self.skipped += later.skipped;
        self.missing += later.missing;
        self.percent += later.percent;
        if later.overflow {
            self.overflow = true;
        }
        if later.numeric > 0 {
            self.numeric += later.numeric;
            self.add_sum(later.sum);
            self.min = self.min.into_iter().chain(later.min).min();
            self.max = self.max.into_iter().chain(later.max).max();
        }
        for (c, n) in later.currencies {
            self.add_currency(c, n);
        }
        let room = MAX_LISTED - self.skipped_cells.len();
        self.skipped_cells
            .extend(later.skipped_cells.into_iter().take(room));
    }
}

/// The number format of each of `fields`, detected from the first [`SAMPLE_ROWS`] rows.
pub fn detect_formats(source: &CsvSource, index: &RowIndex, fields: &[usize]) -> Vec<NumberFormat> {
    let Some(&last) = fields.iter().max() else {
        return Vec::new();
    };
    // Field → its place in `fields` (a field listed twice gets the first).
    let mut slot = vec![usize::MAX; last + 1];
    for (k, &f) in fields.iter().enumerate().rev() {
        slot[f] = k;
    }
    let mut votes = vec![FormatVote::default(); fields.len()];
    let mut stream = FieldStream::new(source.dialect().delimiter);
    let bytes = source.bytes();
    for row in 0..index.row_count().min(SAMPLE_ROWS) {
        let raw = index
            .row_range(row)
            .and_then(|r| bytes.get(r))
            .unwrap_or(&[]);
        stream.for_each(raw, |i, field| {
            if let (Some(f), Some(&k)) = (field, slot.get(i))
                && k != usize::MAX
            {
                votes[k].add(f);
            }
            i < last
        });
    }
    fields.iter().map(|&f| votes[slot[f]].result()).collect()
}

/// Totals of the cells in `blocks`. A field with no format in `formats` (indexed by field)
/// is detected from the first rows. With `view`, the blocks' rows are positions in it
/// (what the grid shows) and skipped cells are listed by position.
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set.
pub fn compute_totals(
    source: &CsvSource,
    index: &RowIndex,
    blocks: &[CellBlock],
    formats: &[Option<NumberFormat>],
    view: Option<&[u32]>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Totals, Error> {
    let shown = view.map_or(index.row_count(), |v| v.len() as u64);
    let segs = segments(blocks, shown);
    let mut fields: Vec<usize> = segs.iter().flat_map(|s| s.fields.iter().copied()).collect();
    fields.sort_unstable();
    fields.dedup();
    let undecided: Vec<usize> = fields
        .iter()
        .copied()
        .filter(|&f| formats.get(f).copied().flatten().is_none())
        .collect();
    let detected = detect_formats(source, index, &undecided);
    let width = fields.last().map_or(0, |&f| f + 1);
    let mut fmt = vec![NumberFormat::Dot; width];
    for &f in &fields {
        fmt[f] = formats.get(f).copied().flatten().unwrap_or_default();
    }
    for (f, d) in undecided.iter().zip(detected) {
        fmt[*f] = d;
    }

    let work: Vec<(usize, Range<u64>)> = segs
        .iter()
        .enumerate()
        .flat_map(|(k, s)| {
            (s.rows.start..s.rows.end)
                .step_by(CHUNK_ROWS as usize)
                .map(move |a| (k, a..(a + CHUNK_ROWS).min(s.rows.end)))
        })
        .collect();
    progress.reset(segs.iter().map(|s| s.rows.end - s.rows.start).sum());
    let delimiter = source.dialect().delimiter;
    let parts: Vec<Result<Totals, Error>> = work
        .par_iter()
        .map_init(
            || FieldStream::new(delimiter),
            |stream, (k, rows)| {
                cancel.check()?;
                let seg = &segs[*k];
                let t = chunk(source.bytes(), index, view, stream, seg, rows.clone(), &fmt);
                progress.add(rows.end - rows.start);
                Ok(t)
            },
        )
        .collect();
    let mut total = Totals::default();
    for part in parts {
        total.merge(part?);
    }
    Ok(total)
}

fn chunk(
    bytes: &[u8],
    index: &RowIndex,
    view: Option<&[u32]>,
    stream: &mut FieldStream,
    seg: &Segment,
    rows: Range<u64>,
    fmt: &[NumberFormat],
) -> Totals {
    let mut t = Totals::default();
    let Some(&last) = seg.fields.last() else {
        return t;
    };
    for row in rows {
        let file_row = match view {
            // Segments were cut to the view's length, so `row` is inside it.
            Some(v) => usize::try_from(row)
                .ok()
                .and_then(|i| v.get(i))
                .map_or(u64::MAX, |&r| u64::from(r)),
            None => row,
        };
        let raw = index
            .row_range(file_row)
            .and_then(|r| bytes.get(r))
            .unwrap_or(&[]);
        let mut next = 0; // position in seg.fields
        stream.for_each(raw, |i, field| {
            if seg.fields.get(next) != Some(&i) {
                return i < last;
            }
            next += 1;
            let cell = CellRef { row, field: i };
            match field.map(|f| read_number(f, fmt[i])) {
                Some(Reading::Empty) => t.empty += 1,
                Some(Reading::Number(n)) => {
                    t.count += 1;
                    t.add_number(n.value);
                    if n.percent {
                        t.percent += 1;
                    }
                    if let Some(c) = n.currency {
                        t.add_currency(c, 1);
                    }
                }
                Some(Reading::Text) | None => {
                    t.count += 1;
                    t.skip(cell);
                }
            }
            i < last
        });
        t.missing += (seg.fields.len() - next) as u64;
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(rows: Range<u64>, fields: &[usize]) -> CellBlock {
        CellBlock {
            rows,
            fields: fields.to_vec(),
        }
    }

    #[test]
    fn segments_cut_overlaps_once() {
        let s = segments(&[block(0..10, &[1, 2]), block(5..20, &[2, 3])], 100);
        assert_eq!(
            s,
            vec![
                Segment {
                    rows: 0..5,
                    fields: vec![1, 2]
                },
                Segment {
                    rows: 5..10,
                    fields: vec![1, 2, 3]
                },
                Segment {
                    rows: 10..20,
                    fields: vec![2, 3]
                },
            ]
        );
        assert_eq!(cell_count(&s), 10 + 15 + 20);
        // Same block twice, and rows past the end.
        let s = segments(
            &[block(0..10, &[0]), block(0..10, &[0]), block(8..50, &[0])],
            12,
        );
        assert_eq!(
            s,
            vec![Segment {
                rows: 0..12,
                fields: vec![0]
            }]
        );
        assert!(segments(&[block(3..3, &[1]), block(0..5, &[])], 10).is_empty());
    }

    #[test]
    fn merge_keeps_order_min_max_and_overflow() {
        let mut a = Totals::default();
        a.add_number(Decimal::new(5, 0));
        a.skip(CellRef { row: 1, field: 0 });
        let mut b = Totals::default();
        b.add_number(Decimal::new(-15, 1));
        b.add_number(Decimal::new(9, 0));
        b.skip(CellRef { row: 7, field: 2 });
        a.merge(b);
        assert_eq!(a.numeric, 3);
        assert_eq!(a.sum, Decimal::new(125, 1));
        assert_eq!(a.min, Some(Decimal::new(-15, 1)));
        assert_eq!(a.max, Some(Decimal::new(9, 0)));
        assert_eq!(a.skipped_cells.len(), 2);
        assert_eq!(a.skipped_cells[1].row, 7);
        assert_eq!(a.average(), Some(Decimal::new(41666666667, 10)));
        let mut big = Totals::default();
        big.add_number(Decimal::MAX);
        big.add_number(Decimal::ONE);
        assert!(big.overflow);
        assert_eq!(big.average(), None);
        // A sum that would need more digits than a decimal has is not rounded silently.
        let mut fine = Totals::default();
        fine.add_number(Decimal::from_i128_with_scale(10i128.pow(27), 0));
        fine.add_number(Decimal::new(1, 2));
        assert!(fine.overflow);
    }
}
