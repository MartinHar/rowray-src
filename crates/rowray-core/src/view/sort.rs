//! Sorting rows (step 09) by one or more columns, each ascending or descending, compared as
//! text, number or ISO date.
//!
//! Each row's key is read once (exact decimals, never floats; dates moved to UTC), then the
//! row numbers are sorted with a stable parallel merge sort: rows with equal keys keep
//! their file order.
//!
//! Order within a column: values of the column's kind (numbers or dates) first, then cells
//! that aren't of that kind, by text, then empty cells. Empty cells (and fields that broken
//! rows lack) are always last, in both directions. Text compares letters without regard to
//! ASCII case first (`apple` < `Banana`), then byte for byte (`B` < `b`); other characters
//! compare by Unicode code point.

use std::cmp::Ordering;

use rayon::prelude::*;
use rust_decimal::Decimal;

use super::date::{Instant, read_iso_date};
use crate::number::{NumberFormat, Reading, read_number};
use crate::record::Record;

/// How a column is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SortAs {
    /// Picked from the first rows: dates, numbers, or text.
    #[default]
    Auto,
    /// Text.
    Text,
    /// Numbers (the column's number format).
    Number,
    /// ISO 8601 dates and times.
    Date,
}

impl SortAs {
    /// Every choice, in menu order.
    pub const ALL: [SortAs; 4] = [SortAs::Auto, SortAs::Text, SortAs::Number, SortAs::Date];

    /// Name in the UI.
    pub fn label(self) -> &'static str {
        match self {
            SortAs::Auto => "Auto",
            SortAs::Text => "Text",
            SortAs::Number => "Number",
            SortAs::Date => "Date (ISO)",
        }
    }
}

/// One column of a sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SortKey {
    /// Field (0-based).
    pub column: usize,
    /// Largest first.
    pub descending: bool,
    /// How to compare.
    pub sort_as: SortAs,
}

/// What a sort column was compared as, and the cells that weren't of that kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortInfo {
    /// Field.
    pub column: usize,
    /// Text, Number or Date (never Auto).
    pub kind: SortAs,
    /// Non-empty cells that aren't numbers or dates (placed after them).
    pub others: u64,
    /// Empty cells and missing fields (placed last).
    pub empty: u64,
}

/// One cell's sort key.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Key {
    Number(Decimal),
    Date(Instant),
    /// Bytes in an arena: (arena, offset, length).
    Text(u32, u32, u32),
    Empty,
}

impl Key {
    fn class(&self) -> u8 {
        match self {
            Key::Number(_) | Key::Date(_) => 0,
            Key::Text(..) => 1,
            Key::Empty => 2,
        }
    }
}

/// Rows a kind is guessed from.
const SAMPLE: usize = 200;

/// The kind of `cells` for [`SortAs::Auto`]: dates or numbers when at least 80 % of the
/// non-empty cells are, else text.
pub(crate) fn guess_kind<'a>(
    cells: impl Iterator<Item = &'a [u8]>,
    format: NumberFormat,
) -> SortAs {
    let (mut filled, mut dates, mut numbers) = (0u32, 0u32, 0u32);
    for cell in cells.take(SAMPLE) {
        if cell.is_empty() {
            continue;
        }
        filled += 1;
        if read_iso_date(cell).is_some() {
            dates += 1;
        } else if matches!(read_number(cell, format), Reading::Number(_)) {
            numbers += 1;
        }
    }
    if filled == 0 {
        SortAs::Text
    } else if dates * 5 >= filled * 4 {
        SortAs::Date
    } else if numbers * 5 >= filled * 4 {
        SortAs::Number
    } else {
        SortAs::Text
    }
}

/// Keys of one chunk of rows: one `Vec<Key>` per sort column, and the chunk's text arena.
pub(crate) struct ChunkKeys {
    pub(crate) keys: Vec<Vec<Key>>,
    pub(crate) arena: Vec<u8>,
    pub(crate) others: Vec<u64>,
    pub(crate) empty: Vec<u64>,
}

impl ChunkKeys {
    pub(crate) fn new(columns: usize, rows: usize) -> Self {
        ChunkKeys {
            keys: (0..columns).map(|_| Vec::with_capacity(rows)).collect(),
            arena: Vec::new(),
            others: vec![0; columns],
            empty: vec![0; columns],
        }
    }

    /// Adds the keys of `record` for `columns` (field, kind, format); `arena_id` is this
    /// chunk's number.
    pub(crate) fn push(
        &mut self,
        record: &Record,
        columns: &[(usize, SortAs, NumberFormat)],
        arena_id: u32,
    ) {
        for (k, &(field, kind, format)) in columns.iter().enumerate() {
            let key = match record.get(field) {
                None => Key::Empty,
                Some([]) => Key::Empty,
                Some(cell) => {
                    let typed = match kind {
                        SortAs::Number => match read_number(cell, format) {
                            Reading::Number(n) => Some(Key::Number(n.value)),
                            _ => None,
                        },
                        SortAs::Date => read_iso_date(cell).map(Key::Date),
                        SortAs::Text | SortAs::Auto => None,
                    };
                    match typed {
                        Some(key) => key,
                        None => {
                            if kind != SortAs::Text {
                                self.others[k] += 1;
                            }
                            self.text(cell, arena_id)
                        }
                    }
                }
            };
            if matches!(key, Key::Empty) {
                self.empty[k] += 1;
            }
            self.keys[k].push(key);
        }
    }

    fn text(&mut self, cell: &[u8], arena_id: u32) -> Key {
        // A chunk holds at most a few thousand rows of a file mapped in memory, so its
        // arena stays far below 4 GiB; a cell that would pass it compares by its start.
        let at = self.arena.len();
        let room = (u32::MAX as usize).saturating_sub(at);
        let take = cell.len().min(room);
        self.arena.extend_from_slice(&cell[..take]);
        Key::Text(arena_id, at as u32, take as u32)
    }
}

/// Compares text: letters without regard to ASCII case, then byte for byte.
pub(crate) fn cmp_text(a: &[u8], b: &[u8]) -> Ordering {
    let folded = a
        .iter()
        .map(u8::to_ascii_lowercase)
        .cmp(b.iter().map(u8::to_ascii_lowercase));
    folded.then_with(|| a.cmp(b))
}

/// All keys, and the order they give.
pub(crate) struct Keys {
    pub(crate) columns: Vec<Vec<Key>>,
    pub(crate) arenas: Vec<Vec<u8>>,
    pub(crate) descending: Vec<bool>,
}

impl Keys {
    fn bytes(&self, arena: u32, at: u32, len: u32) -> &[u8] {
        self.arenas
            .get(arena as usize)
            .and_then(|a| a.get(at as usize..at as usize + len as usize))
            .unwrap_or(&[])
    }

    fn cmp_key(&self, a: &Key, b: &Key, descending: bool) -> Ordering {
        let class = a.class().cmp(&b.class());
        if class != Ordering::Equal {
            // Typed values, then text, then empty: in both directions.
            return class;
        }
        let o = match (a, b) {
            (Key::Number(x), Key::Number(y)) => x.cmp(y),
            (Key::Date(x), Key::Date(y)) => x.cmp(y),
            (Key::Text(xa, xo, xl), Key::Text(ya, yo, yl)) => {
                cmp_text(self.bytes(*xa, *xo, *xl), self.bytes(*ya, *yo, *yl))
            }
            _ => Ordering::Equal,
        };
        if descending { o.reverse() } else { o }
    }

    /// Positions `0..n` in sorted order (stable).
    pub(crate) fn order(&self, n: usize) -> Vec<u32> {
        // `n` fits in `u32`: the caller checked the row count.
        let mut idx: Vec<u32> = (0..n as u32).collect();
        idx.par_sort_by(|&i, &j| {
            for (k, col) in self.columns.iter().enumerate() {
                let o = self.cmp_key(&col[i as usize], &col[j as usize], self.descending[k]);
                if o != Ordering::Equal {
                    return o;
                }
            }
            Ordering::Equal
        });
        idx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_order() {
        let mut v: Vec<&[u8]> = vec![b"banana", b"Apple", b"apple", b"B", b"b", b"a10", b"a2"];
        v.sort_by(|a, b| cmp_text(a, b));
        let want: Vec<&[u8]> = vec![b"a10", b"a2", b"Apple", b"apple", b"B", b"b", b"banana"];
        assert_eq!(v, want);
        assert_eq!(cmp_text("é".as_bytes(), b"f"), Ordering::Greater);
    }

    #[test]
    fn guesses() {
        let g = |cells: &[&str]| guess_kind(cells.iter().map(|c| c.as_bytes()), NumberFormat::Dot);
        assert_eq!(g(&["2024-01-01", "2024-01-02T10:00", ""]), SortAs::Date);
        assert_eq!(g(&["1", "$2.50", "(3)", "4", "n/a"]), SortAs::Number);
        assert_eq!(g(&["1", "x", "y"]), SortAs::Text);
        assert_eq!(g(&["007", "008", "009", "010", "011"]), SortAs::Text);
        assert_eq!(g(&["", ""]), SortAs::Text);
    }
}
