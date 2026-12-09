//! What one worker gathers over its rows: row findings and column profiles.

use memchr::memmem;

use super::LineEnd;
use super::LineEnds;
use super::profile::ColumnAcc;
use crate::NumberFormat;
use crate::record::Record;

/// `�` (U+FFFD) in UTF-8: what the conversion writes for bytes it can't read.
const REPLACEMENT: &[u8] = "\u{FFFD}".as_bytes();

/// Findings and profiles of a run of rows.
pub(super) struct Part {
    /// Rows with bad text (invalid UTF-8, or `�` from the conversion).
    pub(super) bad_text: Vec<u32>,
    /// Rows with a value that starts or ends with a space.
    pub(super) spaces: Vec<u32>,
    pub(super) space_cells: u64,
    pub(super) empty_rows: Vec<u32>,
    /// Rows followed by blank lines, and how many blank lines.
    pub(super) blank_before: Vec<u32>,
    pub(super) blank_lines: u64,
    pub(super) line_ends: LineEnds,
    pub(super) columns: Vec<ColumnAcc>,
}

impl Part {
    pub(super) fn new(formats: &[NumberFormat], unique_limit: usize) -> Self {
        Part {
            bad_text: Vec::new(),
            spaces: Vec::new(),
            space_cells: 0,
            empty_rows: Vec::new(),
            blank_before: Vec::new(),
            blank_lines: 0,
            line_ends: LineEnds::default(),
            columns: formats
                .iter()
                .map(|&f| ColumnAcc::new(f, unique_limit))
                .collect(),
        }
    }

    /// Checks data row `row`: its bytes as stored (`raw`) and its fields.
    #[inline]
    /// `raw`: the record parsed (with edits); `original`: as mapped, for its line end.
    pub(super) fn add_row(
        &mut self,
        row: u32,
        raw: &[u8],
        original: &[u8],
        record: &Record,
        converted: bool,
    ) {
        let bad = if converted {
            memmem::find(raw, REPLACEMENT).is_some()
        } else {
            std::str::from_utf8(raw).is_err()
        };
        if bad {
            self.bad_text.push(row);
        }
        let (end, blanks) = ending(original);
        self.line_ends.add(end);
        if blanks > 0 {
            self.blank_before.push(row);
            self.blank_lines += blanks;
        }

        let mut spaced = 0;
        let mut all_empty = true;
        for cell in record.iter() {
            spaced += u64::from(padded(cell));
            all_empty &= cell.is_empty();
        }
        if spaced > 0 {
            self.spaces.push(row);
            self.space_cells += spaced;
        }
        if all_empty {
            self.empty_rows.push(row);
        }
        for (c, acc) in self.columns.iter_mut().enumerate() {
            acc.add(record.get(c));
        }
    }

    /// Adds the next run of rows.
    pub(super) fn merge(&mut self, o: Part) {
        self.bad_text.extend(o.bad_text);
        self.spaces.extend(o.spaces);
        self.space_cells += o.space_cells;
        self.empty_rows.extend(o.empty_rows);
        self.blank_before.extend(o.blank_before);
        self.blank_lines += o.blank_lines;
        self.line_ends.merge(o.line_ends);
        for (a, b) in self.columns.iter_mut().zip(o.columns) {
            a.merge(b);
        }
    }
}

/// A value that starts or ends with a space, a tab or a non-breaking space (what Show
/// spaces marks).
fn padded(cell: &[u8]) -> bool {
    let space = |b: u8| b == b' ' || b == b'\t';
    match (cell.first(), cell.last()) {
        (Some(&a), Some(&z)) => {
            space(a) || space(z) || cell.starts_with(b"\xC2\xA0") || cell.ends_with(b"\xC2\xA0")
        }
        _ => false,
    }
}

/// Line breaks in `s` (`\r\n` counts once).
pub(super) fn count_breaks(s: &[u8]) -> u64 {
    let mut n = 0;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'\r' if s.get(i + 1) == Some(&b'\n') => {
                n += 1;
                i += 2;
                continue;
            }
            b'\r' | b'\n' => n += 1,
            _ => {}
        }
        i += 1;
    }
    n
}

/// How a record's bytes (as the index gives them: the record, its line end, then any blank
/// lines) end: the line end, and the blank lines after it.
pub(super) fn ending(raw: &[u8]) -> (Option<LineEnd>, u64) {
    let body = raw
        .iter()
        .rposition(|&b| b != b'\n' && b != b'\r')
        .map_or(0, |p| p + 1);
    let tail = &raw[body..];
    let end = if tail.starts_with(b"\r\n") {
        Some(LineEnd::Crlf)
    } else if tail.starts_with(b"\n") {
        Some(LineEnd::Lf)
    } else if tail.starts_with(b"\r") {
        Some(LineEnd::Cr)
    } else {
        None
    };
    (end, count_breaks(tail).saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_and_blank_lines() {
        assert_eq!(ending(b"a,b\n"), (Some(LineEnd::Lf), 0));
        assert_eq!(ending(b"a,b\r\n"), (Some(LineEnd::Crlf), 0));
        assert_eq!(ending(b"a,b\r"), (Some(LineEnd::Cr), 0));
        assert_eq!(ending(b"a,b"), (None, 0));
        assert_eq!(ending(b"a,b\n\n\n"), (Some(LineEnd::Lf), 2));
        assert_eq!(ending(b"a,b\r\n\r\n"), (Some(LineEnd::Crlf), 1));
        assert_eq!(ending(b"a,\"x\n\"\n"), (Some(LineEnd::Lf), 0));
        assert_eq!(count_breaks(b"\r\n\n\r\r"), 4);
    }

    #[test]
    fn padded_values() {
        for c in [" a", "a ", "\ta", "\u{a0}a", "a\u{a0}", " "] {
            assert!(padded(c.as_bytes()), "{c:?}");
        }
        for c in ["", "a", "a b"] {
            assert!(!padded(c.as_bytes()), "{c:?}");
        }
    }
}
