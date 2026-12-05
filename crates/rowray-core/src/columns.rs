//! What a column holds, for the type badges in the header and the columns panel, and a
//! fingerprint of the header row, so a saved column layout is only used on the same header.
//!
//! The kind is guessed from the first [`SAMPLE_ROWS`] rows, like the number format: a kind
//! wins when at least 80 % of the non-empty cells have it. It is only a label; sorting,
//! filtering and totals read every cell on its own.

use crate::number::{Reading, read_number};
use crate::record::FieldStream;
use crate::stats::{SAMPLE_ROWS, detect_formats};
use crate::view::{Instant, read_iso_date};
use crate::{CsvSource, Decimal, NumberFormat, RowIndex};

/// Longest value read as an ID (a code such as `ACC-004248` or a UUID).
const MAX_ID_LEN: usize = 64;

/// What most cells of a column hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnKind {
    /// Codes: leading-zero numbers (`007`) or letters with digits (`ACC-004248`).
    Id,
    /// Whole numbers.
    Integer,
    /// Numbers with decimals, a currency or a percent.
    Decimal,
    /// ISO dates, with or without a time.
    Date,
    /// Times of day (`13:55`, `13:55:02.250`).
    Time,
    /// Anything else.
    Text,
    /// No value in the sampled rows.
    Empty,
}

impl ColumnKind {
    /// The short badge: `ID`, `123`, `1.0`, `date`, `time`, `Aa`, `—`.
    pub fn badge(self) -> &'static str {
        match self {
            ColumnKind::Id => "ID",
            ColumnKind::Integer => "123",
            ColumnKind::Decimal => "1.0",
            ColumnKind::Date => "date",
            ColumnKind::Time => "time",
            ColumnKind::Text => "Aa",
            ColumnKind::Empty => "—",
        }
    }

    /// The kind in words, for a tooltip.
    pub fn describe(self) -> &'static str {
        match self {
            ColumnKind::Id => "IDs or codes (not added up)",
            ColumnKind::Integer => "whole numbers",
            ColumnKind::Decimal => "numbers with decimals",
            ColumnKind::Date => "dates (ISO)",
            ColumnKind::Time => "times of day",
            ColumnKind::Text => "text",
            ColumnKind::Empty => "empty in the first rows",
        }
    }
}

/// Kind counts of one column's cells (sampled for the badges, all of them in the column
/// profile of step 14).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Votes {
    pub(crate) filled: u64,
    pub(crate) id: u64,
    pub(crate) integer: u64,
    pub(crate) decimal: u64,
    pub(crate) date: u64,
    pub(crate) time: u64,
}

impl Votes {
    pub(crate) fn add(&mut self, cell: &[u8], format: NumberFormat) {
        self.add_read(cell, format);
    }

    /// Counts `cell` and returns what it was read as (the profile reuses the reading).
    pub(crate) fn add_read(&mut self, cell: &[u8], format: NumberFormat) -> CellRead {
        let cell = cell.trim_ascii();
        if cell.is_empty() {
            return CellRead::Empty;
        }
        self.filled += 1;
        if let Some(d) = read_iso_date(cell) {
            self.date += 1;
            CellRead::Date(d)
        } else if is_time(cell) {
            self.time += 1;
            CellRead::Other
        } else if let Reading::Number(n) = read_number(cell, format) {
            if n.value.scale() == 0 && n.currency.is_none() && !n.percent {
                self.integer += 1;
            } else {
                self.decimal += 1;
            }
            CellRead::Number(n.value)
        } else {
            if is_code(cell) {
                self.id += 1;
            }
            CellRead::Other
        }
    }

    /// Adds the counts of another part of the same column.
    pub(crate) fn merge(&mut self, o: Votes) {
        self.filled += o.filled;
        self.id += o.id;
        self.integer += o.integer;
        self.decimal += o.decimal;
        self.date += o.date;
        self.time += o.time;
    }

    pub(crate) fn result(self) -> ColumnKind {
        let most = |n: u64| n.saturating_mul(5) >= self.filled.saturating_mul(4);
        if self.filled == 0 {
            ColumnKind::Empty
        } else if most(self.date) {
            ColumnKind::Date
        } else if most(self.time) {
            ColumnKind::Time
        } else if self.id > 0 && most(self.id + self.integer) {
            // Codes mixed with plain numbers (`0042`, `1042`) are still codes.
            ColumnKind::Id
        } else if most(self.integer + self.decimal) {
            if self.decimal > 0 {
                ColumnKind::Decimal
            } else {
                ColumnKind::Integer
            }
        } else {
            ColumnKind::Text
        }
    }
}

/// What [`Votes::add_read`] read a cell as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellRead {
    /// Empty or only spaces.
    Empty,
    /// An ISO date.
    Date(Instant),
    /// A number (the format's rules).
    Number(Decimal),
    /// A time, a code or text.
    Other,
}

/// `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fff` (hours 0–23).
fn is_time(s: &[u8]) -> bool {
    let two = |a: u8, b: u8, max: u8| {
        a.is_ascii_digit() && b.is_ascii_digit() && (a - b'0') * 10 + (b - b'0') <= max
    };
    match s {
        [h1, h2, b':', m1, m2] => two(*h1, *h2, 23) && two(*m1, *m2, 59),
        [h1, h2, b':', m1, m2, b':', s1, s2, rest @ ..] => {
            two(*h1, *h2, 23)
                && two(*m1, *m2, 59)
                && two(*s1, *s2, 59)
                && match rest {
                    [] => true,
                    [b'.', frac @ ..] => {
                        (1..=9).contains(&frac.len()) && frac.iter().all(u8::is_ascii_digit)
                    }
                    _ => false,
                }
        }
        _ => false,
    }
}

/// A code: a leading-zero number (`007`), or letters and digits with `-`, `_`, `.`, `:`
/// or `/` and no spaces (`ACC-004248`, a UUID).
fn is_code(s: &[u8]) -> bool {
    if s.len() > MAX_ID_LEN {
        return false;
    }
    if s.len() > 1 && s[0] == b'0' && s.iter().all(u8::is_ascii_digit) {
        return true;
    }
    let allowed = |b: &u8| b.is_ascii_alphanumeric() || b"-_.:/".contains(b);
    s.iter().all(allowed)
        && s.iter().any(u8::is_ascii_digit)
        && s.iter().any(u8::is_ascii_alphabetic)
}

/// The kind of each of `fields`, from the first [`SAMPLE_ROWS`] rows. Numbers are read in
/// each field's chosen format (`formats`, by field; `None` or missing: detected).
pub fn column_kinds(
    source: &CsvSource,
    index: &RowIndex,
    fields: &[usize],
    formats: &[Option<NumberFormat>],
) -> Vec<ColumnKind> {
    let Some(&last) = fields.iter().max() else {
        return Vec::new();
    };
    let detected = detect_formats(source, index, fields);
    let mut format = vec![NumberFormat::default(); last + 1];
    let mut slot = vec![usize::MAX; last + 1];
    for (k, &f) in fields.iter().enumerate().rev() {
        slot[f] = k;
        format[f] = formats.get(f).copied().flatten().unwrap_or(detected[k]);
    }
    let mut votes = vec![Votes::default(); fields.len()];
    let mut stream = FieldStream::new(source.dialect().delimiter);
    let bytes = source.bytes();
    for row in 0..index.row_count().min(SAMPLE_ROWS) {
        let raw = index
            .row_range(row)
            .and_then(|r| bytes.get(r))
            .unwrap_or(&[]);
        stream.for_each(raw, |i, field| {
            if let Some(&k) = slot.get(i)
                && k != usize::MAX
            {
                match field {
                    Some(f) => votes[k].add(f, format[i]),
                    // Too long for the stream's buffer: a long value is text.
                    None => votes[k].filled += 1,
                }
            }
            i < last
        });
    }
    fields.iter().map(|&f| votes[slot[f]].result()).collect()
}

/// A fingerprint of the header row (xxh3 of its bytes as stored); `None` without a header.
pub fn header_hash(source: &CsvSource, index: &RowIndex) -> Option<u64> {
    let range = index.header_range()?;
    source.bytes().get(range).map(xxhash_rust::xxh3::xxh3_64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(cells: &[&str]) -> ColumnKind {
        let mut v = Votes::default();
        for c in cells {
            v.add(c.as_bytes(), NumberFormat::Dot);
        }
        v.result()
    }

    #[test]
    fn kinds_from_cells() {
        assert_eq!(
            kind(&["100001", "100002", "-5", "1,234"]),
            ColumnKind::Integer
        );
        assert_eq!(kind(&["1.50", "2", "3"]), ColumnKind::Decimal);
        assert_eq!(kind(&["$5", "7"]), ColumnKind::Decimal);
        assert_eq!(kind(&["12%", "3"]), ColumnKind::Decimal);
        assert_eq!(kind(&["007", "0042", "1042"]), ColumnKind::Id);
        assert_eq!(kind(&["ACC-004248", "ACC-000017"]), ColumnKind::Id);
        assert_eq!(
            kind(&["5f0c2a1e-8b9d-4c3e-a1f2-0b9c8d7e6f5a"]),
            ColumnKind::Id
        );
        assert_eq!(
            kind(&["2026-11-26", "2026-11-27T10:00:00Z"]),
            ColumnKind::Date
        );
        assert_eq!(
            kind(&["13:55:02", "09:30", "23:59:59.250"]),
            ColumnKind::Time
        );
        assert_eq!(kind(&["AAPL", "MSFT"]), ColumnKind::Text);
        assert_eq!(kind(&["", "  ", ""]), ColumnKind::Empty);
        // 80 %: four numbers and one word are numbers; three and two are text.
        assert_eq!(kind(&["1", "2", "3", "4", "n/a"]), ColumnKind::Integer);
        assert_eq!(kind(&["1", "2", "3", "x", "y"]), ColumnKind::Text);
        // Empty cells don't vote.
        assert_eq!(kind(&["1", "", "", "2"]), ColumnKind::Integer);
    }

    #[test]
    fn times_and_codes() {
        for t in [
            "00:00",
            "23:59",
            "12:30:45",
            "12:30:45.1",
            "12:30:45.123456789",
        ] {
            assert!(is_time(t.as_bytes()), "{t}");
        }
        for t in [
            "24:00",
            "12:60",
            "1:30",
            "12:30:45.",
            "12:30:45.1234567890",
            "12:30:4",
        ] {
            assert!(!is_time(t.as_bytes()), "{t}");
        }
        for c in ["007", "A1", "INV-2024/001", "x_1.2:3"] {
            assert!(is_code(c.as_bytes()), "{c}");
        }
        for c in ["0", "ABC", "12", "AB 12", "a+1", &"A1".repeat(40)] {
            assert!(!is_code(c.as_bytes()), "{c}");
        }
    }

    #[test]
    fn badges_are_short_and_distinct() {
        let all = [
            ColumnKind::Id,
            ColumnKind::Integer,
            ColumnKind::Decimal,
            ColumnKind::Date,
            ColumnKind::Time,
            ColumnKind::Text,
            ColumnKind::Empty,
        ];
        let badges: std::collections::HashSet<_> = all.iter().map(|k| k.badge()).collect();
        assert_eq!(badges.len(), all.len());
        assert!(all.iter().all(|k| k.badge().chars().count() <= 4));
    }
}
