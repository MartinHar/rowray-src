//! Column profile (step 14): per column, what it holds, how many cells are empty, how many
//! distinct values it has, and its smallest and largest value. Built in parts (one per
//! worker) that merge in file order.

use xxhash_rust::xxh3::xxh3_64;

use super::distinct::{Distinct, DistinctCount};
use crate::columns::{CellRead, Votes};
use crate::view::Instant;
use crate::{ColumnKind, Decimal, NumberFormat};

/// What one column holds, over every data row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnProfile {
    /// Field (0-based).
    pub column: usize,
    /// What most cells hold (the badge rules, over every cell).
    pub kind: ColumnKind,
    /// The number format the cells were read with.
    pub format: NumberFormat,
    /// Cells with a value (anything but an empty string; spaces count as a value).
    pub filled: u64,
    /// Empty cells (no characters at all, as the "is empty" filter tests).
    pub empty: u64,
    /// Rows too short to have this field (broken rows).
    pub missing: u64,
    /// Distinct non-empty values, compared exactly as stored.
    pub unique: DistinctCount,
    /// Cells with a value that aren't of `kind` (text in a number column, …).
    pub not_kind: u64,
    /// Smallest value, as stored: by value for numbers, by time for dates, else as text.
    pub min: Option<Vec<u8>>,
    /// Largest value, as stored.
    pub max: Option<Vec<u8>>,
}

impl ColumnProfile {
    /// Non-empty cells that repeat a value seen before in the column (`filled − unique`);
    /// estimated when `unique` is.
    pub fn duplicated(&self) -> u64 {
        self.filled.saturating_sub(self.unique.count)
    }
}

/// The smallest and largest of something, with the cell as stored.
#[derive(Debug, Clone)]
struct Range<T> {
    min: Option<(T, Vec<u8>)>,
    max: Option<(T, Vec<u8>)>,
}

impl<T> Default for Range<T> {
    fn default() -> Self {
        Range {
            min: None,
            max: None,
        }
    }
}

impl<T: Ord + Copy> Range<T> {
    /// Keeps the first of equal values (file order).
    fn add(&mut self, value: T, cell: &[u8]) {
        let set = |slot: &mut Option<(T, Vec<u8>)>| {
            let (v, raw) = slot.get_or_insert_with(|| (value, Vec::new()));
            *v = value;
            raw.clear();
            raw.extend_from_slice(cell);
        };
        if self.min.as_ref().is_none_or(|(m, _)| value < *m) {
            set(&mut self.min);
        }
        if self.max.as_ref().is_none_or(|(m, _)| value > *m) {
            set(&mut self.max);
        }
    }

    /// Adds a later part of the column.
    fn merge(&mut self, o: Range<T>) {
        if let Some((v, raw)) = o.min
            && self.min.as_ref().is_none_or(|(m, _)| v < *m)
        {
            self.min = Some((v, raw));
        }
        if let Some((v, raw)) = o.max
            && self.max.as_ref().is_none_or(|(m, _)| v > *m)
        {
            self.max = Some((v, raw));
        }
    }

    fn take(self) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        (self.min.map(|m| m.1), self.max.map(|m| m.1))
    }
}

/// Text order of cells as stored (bytes; for UTF-8 this is code point order).
#[derive(Debug, Clone, Default)]
struct TextRange {
    min: Option<Vec<u8>>,
    max: Option<Vec<u8>>,
}

impl TextRange {
    fn add(&mut self, cell: &[u8]) {
        if self.min.as_deref().is_none_or(|m| cell < m) {
            let m = self.min.get_or_insert_with(Vec::new);
            m.clear();
            m.extend_from_slice(cell);
        }
        if self.max.as_deref().is_none_or(|m| cell > m) {
            let m = self.max.get_or_insert_with(Vec::new);
            m.clear();
            m.extend_from_slice(cell);
        }
    }

    fn merge(&mut self, o: TextRange) {
        if let Some(v) = o.min
            && self.min.as_ref().is_none_or(|m| v < *m)
        {
            self.min = Some(v);
        }
        if let Some(v) = o.max
            && self.max.as_ref().is_none_or(|m| v > *m)
        {
            self.max = Some(v);
        }
    }
}

/// One column's profile of a part of the file.
#[derive(Debug, Clone)]
pub(crate) struct ColumnAcc {
    format: NumberFormat,
    votes: Votes,
    filled: u64,
    empty: u64,
    missing: u64,
    distinct: Distinct,
    numbers: Range<Decimal>,
    dates: Range<Instant>,
    text: TextRange,
}

impl ColumnAcc {
    pub(crate) fn new(format: NumberFormat, unique_limit: usize) -> Self {
        ColumnAcc {
            format,
            votes: Votes::default(),
            filled: 0,
            empty: 0,
            missing: 0,
            distinct: Distinct::new(unique_limit),
            numbers: Range::default(),
            dates: Range::default(),
            text: TextRange::default(),
        }
    }

    /// Counts one cell (`None`: the row has no such field).
    #[inline]
    pub(crate) fn add(&mut self, cell: Option<&[u8]>) {
        let Some(cell) = cell else {
            self.missing += 1;
            return;
        };
        if cell.is_empty() {
            self.empty += 1;
            return;
        }
        self.filled += 1;
        self.distinct.add(xxh3_64(cell));
        self.text.add(cell);
        match self.votes.add_read(cell, self.format) {
            CellRead::Number(n) => self.numbers.add(n, cell),
            CellRead::Date(d) => self.dates.add(d, cell),
            CellRead::Empty | CellRead::Other => {}
        }
    }

    /// Adds the next part of the column (later rows).
    pub(crate) fn merge(&mut self, o: ColumnAcc) {
        self.votes.merge(o.votes);
        self.filled += o.filled;
        self.empty += o.empty;
        self.missing += o.missing;
        self.distinct.merge(o.distinct);
        self.numbers.merge(o.numbers);
        self.dates.merge(o.dates);
        self.text.merge(o.text);
    }

    pub(crate) fn finish(mut self, column: usize) -> ColumnProfile {
        let kind = self.votes.result();
        let v = self.votes;
        // Cells only spaces aren't counted by the votes; they aren't of any kind either.
        let spaces_only = self.filled - v.filled;
        let not_kind = spaces_only
            + match kind {
                ColumnKind::Integer | ColumnKind::Decimal => v.filled - v.integer - v.decimal,
                ColumnKind::Date => v.filled - v.date,
                ColumnKind::Time => v.filled - v.time,
                ColumnKind::Id => v.filled - v.id - v.integer,
                ColumnKind::Text | ColumnKind::Empty => 0,
            };
        let (min, max) = match kind {
            ColumnKind::Integer | ColumnKind::Decimal => self.numbers.take(),
            ColumnKind::Date => self.dates.take(),
            ColumnKind::Id | ColumnKind::Time | ColumnKind::Text => (self.text.min, self.text.max),
            ColumnKind::Empty => (None, None),
        };
        ColumnProfile {
            column,
            kind,
            format: self.format,
            filled: self.filled,
            empty: self.empty,
            missing: self.missing,
            unique: self.distinct.count(),
            // Only spaces in every cell: no kind, nothing to call "not of the kind".
            not_kind: if kind == ColumnKind::Empty {
                0
            } else {
                not_kind
            },
            min,
            max,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(cells: &[Option<&str>]) -> ColumnProfile {
        let mut a = ColumnAcc::new(NumberFormat::Dot, 1000);
        for c in cells {
            a.add(c.map(str::as_bytes));
        }
        a.finish(0)
    }

    fn s(v: &Option<Vec<u8>>) -> &str {
        std::str::from_utf8(v.as_deref().unwrap_or(b"-")).unwrap()
    }

    #[test]
    fn numbers_by_value_as_stored() {
        let p = profile(&[
            Some("10.50"),
            Some("9"),
            Some(""),
            Some("-3.0"),
            Some("10.5"),
            None,
            Some("n/a"),
            Some("-3"),
            Some("100"),
            Some("2"),
        ]);
        assert_eq!(p.kind, ColumnKind::Decimal);
        assert_eq!((p.filled, p.empty, p.missing), (8, 1, 1));
        assert_eq!((s(&p.min), s(&p.max)), ("-3.0", "100"));
        assert_eq!(p.unique.count, 8);
        assert!(p.unique.exact);
        assert_eq!(p.not_kind, 1);
        assert_eq!(p.duplicated(), 0);
    }

    #[test]
    fn dates_text_and_duplicates() {
        let d = profile(&[
            Some("2026-11-27"),
            Some("2026-11-10T23:00:00Z"),
            Some("2026-11-27"),
        ]);
        assert_eq!(d.kind, ColumnKind::Date);
        assert_eq!(
            (s(&d.min), s(&d.max)),
            ("2026-11-10T23:00:00Z", "2026-11-27")
        );
        assert_eq!((d.unique.count, d.duplicated()), (2, 1));

        let t = profile(&[Some("MSFT"), Some("AAPL"), Some(" ZZ"), Some("AAPL")]);
        assert_eq!(t.kind, ColumnKind::Text);
        assert_eq!((s(&t.min), s(&t.max)), (" ZZ", "MSFT"));
        assert_eq!(t.duplicated(), 1);

        let e = profile(&[Some(""), Some("  "), None]);
        assert_eq!(e.kind, ColumnKind::Empty);
        assert_eq!((e.filled, e.empty, e.missing, e.not_kind), (1, 1, 1, 0));
        assert!(e.min.is_none());
    }

    #[test]
    fn merged_parts_equal_one_pass() {
        let cells = ["5", "1", "", "1", "x", "2026-01-01", "7", "0.5", "1.0"];
        let mut one = ColumnAcc::new(NumberFormat::Dot, 1000);
        let mut a = ColumnAcc::new(NumberFormat::Dot, 1000);
        let mut b = ColumnAcc::new(NumberFormat::Dot, 1000);
        for (i, c) in cells.iter().enumerate() {
            one.add(Some(c.as_bytes()));
            if i < 4 { &mut a } else { &mut b }.add(Some(c.as_bytes()));
        }
        a.merge(b);
        assert_eq!(a.finish(3), one.finish(3));
    }
}
