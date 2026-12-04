//! Row offset index (architecture.md §3): where every record starts, and which records are
//! broken. Fields are parsed on demand with [`FieldParser`](crate::FieldParser).

mod scan;

use std::ops::Range;

use crate::dialect::Dialect;
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use scan::{Cursor, Found, next_record};

/// Bytes scanned between two cancel checks and progress updates.
const CHUNK: usize = 4 << 20;
/// Records looked at to find the usual field count of a file without a header.
const EXPECTED_SAMPLE: usize = 100;

/// Why a record is flagged. Broken records stay in the index and are shown as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenKind {
    /// More fields than [`RowIndex::expected_fields`].
    TooManyFields,
    /// Fewer fields than [`RowIndex::expected_fields`].
    TooFewFields,
    /// A quoted field is never closed: the record runs to the end of the file.
    UnterminatedQuote,
}

impl BrokenKind {
    /// Short, user-facing description.
    pub fn describe(self) -> &'static str {
        match self {
            BrokenKind::TooManyFields => "too many fields",
            BrokenKind::TooFewFields => "too few fields",
            BrokenKind::UnterminatedQuote => "quote never closed",
        }
    }
}

/// A flagged record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrokenRecord {
    /// 0-based record number; record 0 is the header when the file has one.
    pub record: u64,
    /// 1-based physical line where the record starts (as a text editor counts lines).
    pub line: u64,
    /// What is wrong.
    pub kind: BrokenKind,
    /// Fields in the record (for an unterminated quote: as read to the end of the file).
    pub fields: u64,
}

/// Start offsets of all records of a text, plus the broken ones.
///
/// Record numbers count every record, the header included; data row `r` is record
/// `r + 1` when the file has a header (see [`row_range`](Self::row_range)).
///
/// # Example
/// ```
/// use rowray_core::{CancelToken, FieldParser, Progress, Record, RowIndex, detect_dialect};
///
/// let text = b"id,note\n1,\"two\nlines\"\n2,plain\n";
/// let dialect = detect_dialect(text);
/// let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default())?;
/// assert_eq!(index.row_count(), 2);
///
/// let mut parser = FieldParser::new(dialect.delimiter);
/// let mut record = Record::default();
/// parser.parse(&text[index.row_range(0).unwrap()], &mut record);
/// assert_eq!(record.get(1), Some(&b"two\nlines"[..]));
/// # Ok::<(), rowray_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowIndex {
    /// Start offset of every record.
    starts: Vec<u64>,
    /// Where the scan stopped: the text length when complete.
    end: u64,
    has_header: bool,
    expected_fields: u64,
    broken: Vec<BrokenRecord>,
    complete: bool,
}

impl RowIndex {
    /// Indexes the whole text (UTF-8, BOM removed). Progress counts bytes; the job stops
    /// with [`Error::Cancelled`] soon after `cancel` is set. Run it on a worker.
    ///
    /// # Errors
    /// [`Error::Cancelled`], or [`Error::BadDelimiter`] for a quote or line-end delimiter.
    pub fn build(
        text: &[u8],
        dialect: &Dialect,
        cancel: &CancelToken,
        progress: &Progress,
    ) -> Result<Self, Error> {
        check_delimiter(dialect.delimiter)?;
        progress.reset(text.len() as u64);
        let mut index = Self::empty(text, dialect);
        let mut cur = Cursor::START;
        let mut done = 0;
        while cur.pos < text.len() {
            cancel.check()?;
            let stop = cur.pos.saturating_add(CHUNK);
            while cur.pos < stop {
                let Some(found) = next_record(text, dialect.delimiter, &mut cur) else {
                    break;
                };
                index.push(found);
            }
            progress.add((cur.pos - done) as u64);
            done = cur.pos;
        }
        index.end = text.len() as u64;
        index.complete = true;
        Ok(index)
    }

    /// Indexes only the first `max_records` records (header included), so the first rows
    /// can be shown while [`build`](Self::build) runs. Fast for any `max_records` that fits
    /// on a screen; [`is_complete`](Self::is_complete) tells whether the text ended first.
    ///
    /// # Errors
    /// [`Error::BadDelimiter`] for a quote or line-end delimiter.
    pub fn build_prefix(text: &[u8], dialect: &Dialect, max_records: usize) -> Result<Self, Error> {
        check_delimiter(dialect.delimiter)?;
        let mut index = Self::empty(text, dialect);
        let mut cur = Cursor::START;
        while index.starts.len() < max_records {
            let Some(found) = next_record(text, dialect.delimiter, &mut cur) else {
                break;
            };
            index.push(found);
        }
        // Done if no record is left (only line ends remain). Otherwise the last range ends
        // where the next record starts, as in the full index.
        let mut probe = cur;
        match next_record(text, dialect.delimiter, &mut probe) {
            None => {
                index.complete = true;
                index.end = text.len() as u64;
            }
            Some(next) => index.end = next.start as u64,
        }
        Ok(index)
    }

    /// An index with no records yet, and the field count records are checked against.
    fn empty(text: &[u8], dialect: &Dialect) -> Self {
        RowIndex {
            starts: Vec::new(),
            end: 0,
            has_header: dialect.has_header,
            expected_fields: expected_fields(text, dialect),
            broken: Vec::new(),
            complete: false,
        }
    }

    fn push(&mut self, found: Found) {
        let record = self.starts.len() as u64;
        self.starts.push(found.start as u64);
        let kind = if found.unterminated {
            BrokenKind::UnterminatedQuote
        } else if found.fields > self.expected_fields {
            BrokenKind::TooManyFields
        } else if found.fields < self.expected_fields {
            BrokenKind::TooFewFields
        } else {
            return;
        };
        self.broken.push(BrokenRecord {
            record,
            line: found.line,
            kind,
            fields: found.fields,
        });
    }

    /// All records, header included.
    pub fn record_count(&self) -> u64 {
        self.starts.len() as u64
    }

    /// Data rows (records without the header).
    pub fn row_count(&self) -> u64 {
        self.record_count()
            .saturating_sub(u64::from(self.has_header && !self.starts.is_empty()))
    }

    /// The first record is the header.
    pub fn has_header(&self) -> bool {
        self.has_header
    }

    /// Bytes of record `record`, to give to [`FieldParser::parse`](crate::FieldParser::parse).
    /// May end with line ends and empty lines, which the parser skips.
    pub fn record_range(&self, record: u64) -> Option<Range<usize>> {
        let i = usize::try_from(record).ok()?;
        let start = *self.starts.get(i)?;
        let end = self.starts.get(i + 1).copied().unwrap_or(self.end);
        // Offsets come from a slice in memory, so they fit in `usize`.
        Some(start as usize..end as usize)
    }

    /// Bytes of data row `row` (0-based, header excluded).
    pub fn row_range(&self, row: u64) -> Option<Range<usize>> {
        self.record_range(row.checked_add(u64::from(self.has_header))?)
    }

    /// Bytes of the header record, if the file has one.
    pub fn header_range(&self) -> Option<Range<usize>> {
        if self.has_header {
            self.record_range(0)
        } else {
            None
        }
    }

    /// Fields a record should have: the header's, or (without a header) the most common
    /// count among the first 100 records.
    pub fn expected_fields(&self) -> u64 {
        self.expected_fields
    }

    /// Broken records in file order. Never dropped from the index.
    pub fn broken(&self) -> &[BrokenRecord] {
        &self.broken
    }

    /// `false` for a prefix index that stopped before the end of the text.
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Bytes covered by the index (the whole text once complete).
    pub fn indexed_bytes(&self) -> u64 {
        self.end
    }
}

fn check_delimiter(delimiter: u8) -> Result<(), Error> {
    if matches!(delimiter, b'"' | b'\r' | b'\n') {
        Err(Error::BadDelimiter { delimiter })
    } else {
        Ok(())
    }
}

/// See [`RowIndex::expected_fields`]. Ties go to the count seen first. 0 for an empty text.
fn expected_fields(text: &[u8], dialect: &Dialect) -> u64 {
    let mut cur = Cursor::START;
    let take = if dialect.has_header {
        1
    } else {
        EXPECTED_SAMPLE
    };
    let mut counts: Vec<(u64, usize)> = Vec::new(); // (fields, times), in first-seen order
    for _ in 0..take {
        let Some(found) = next_record(text, dialect.delimiter, &mut cur) else {
            break;
        };
        match counts.iter_mut().find(|(f, _)| *f == found.fields) {
            Some((_, n)) => *n += 1,
            None => counts.push((found.fields, 1)),
        }
    }
    let mut best = (0, 0);
    for &(fields, n) in &counts {
        if n > best.1 {
            best = (fields, n);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::LineEnding;

    fn dialect(has_header: bool) -> Dialect {
        Dialect {
            delimiter: b',',
            has_header,
            line_ending: Some(LineEnding::Lf),
        }
    }

    fn build(text: &str, has_header: bool) -> RowIndex {
        RowIndex::build(
            text.as_bytes(),
            &dialect(has_header),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
    }

    #[test]
    fn rows_and_header() {
        let text = "a,b\n1,2\n\n3,4";
        let idx = build(text, true);
        assert_eq!(idx.record_count(), 3);
        assert_eq!(idx.row_count(), 2);
        assert_eq!(&text[idx.header_range().unwrap()], "a,b\n");
        assert_eq!(&text[idx.row_range(0).unwrap()], "1,2\n\n");
        assert_eq!(&text[idx.row_range(1).unwrap()], "3,4");
        assert_eq!(idx.row_range(2), None);
        assert_eq!(idx.row_range(u64::MAX), None);
        assert!(idx.broken().is_empty());
        assert!(idx.is_complete());

        let idx = build(text, false);
        assert_eq!(idx.row_count(), 3);
        assert_eq!(idx.header_range(), None);
        assert_eq!(&text[idx.row_range(0).unwrap()], "a,b\n");
    }

    #[test]
    fn empty_text() {
        let idx = build("", true);
        assert_eq!((idx.record_count(), idx.row_count()), (0, 0));
        assert_eq!(idx.expected_fields(), 0);
        let idx = build("\n\n", false);
        assert_eq!(idx.record_count(), 0);
    }

    #[test]
    fn broken_records_are_flagged_with_lines() {
        let text = "a,b,c\n1,2,3\n1,2\n\"x\ny\",2,3,4\n1,2,\"open\nquote";
        let idx = build(text, true);
        assert_eq!(idx.row_count(), 4);
        let got: Vec<_> = idx
            .broken()
            .iter()
            .map(|b| (b.record, b.line, b.kind, b.fields))
            .collect();
        assert_eq!(
            got,
            [
                (2, 3, BrokenKind::TooFewFields, 2),
                (3, 4, BrokenKind::TooManyFields, 4),
                (4, 6, BrokenKind::UnterminatedQuote, 3),
            ]
        );
    }

    #[test]
    fn without_header_the_usual_count_wins() {
        // The first record is the odd one.
        let idx = build("1,2,3\n1,2\n3,4\n5,6\n", false);
        assert_eq!(idx.expected_fields(), 2);
        assert_eq!(idx.broken().len(), 1);
        assert_eq!(idx.broken()[0].record, 0);
        assert_eq!(idx.broken()[0].kind, BrokenKind::TooManyFields);
        // Tie: the first count seen.
        assert_eq!(build("1,2,3\n1,2\n", false).expected_fields(), 3);
    }

    #[test]
    fn prefix_stops_early_and_matches_the_full_index() {
        let text = "h\n".to_owned() + &"x,y\n".repeat(1000);
        let full = build(&text, true);
        let prefix = RowIndex::build_prefix(text.as_bytes(), &dialect(true), 11).unwrap();
        assert!(!prefix.is_complete());
        assert_eq!(prefix.row_count(), 10);
        for r in 0..10 {
            assert_eq!(prefix.row_range(r), full.row_range(r));
        }
        assert_eq!(prefix.indexed_bytes(), 2 + 4 * 10);
        let all = RowIndex::build_prefix(text.as_bytes(), &dialect(true), 5000).unwrap();
        assert!(all.is_complete());
        assert_eq!(all, full);
        // Exactly as many records as exist: complete, trailing line end included.
        let exact = RowIndex::build_prefix(text.as_bytes(), &dialect(true), 1001).unwrap();
        assert_eq!(exact, full);
    }

    #[test]
    fn cancel_and_progress() {
        let text = "x,y\n".repeat(3 * CHUNK / 4);
        let cancel = CancelToken::new();
        cancel.cancel();
        let p = Progress::default();
        let r = RowIndex::build(text.as_bytes(), &dialect(false), &cancel, &p);
        assert!(matches!(r, Err(Error::Cancelled)));

        let p = Progress::default();
        let idx =
            RowIndex::build(text.as_bytes(), &dialect(false), &CancelToken::new(), &p).unwrap();
        assert_eq!(idx.row_count(), (3 * CHUNK / 4) as u64);
        assert_eq!(
            (p.done(), p.total()),
            (text.len() as u64, text.len() as u64)
        );
    }

    #[test]
    fn quote_and_line_end_delimiters_are_refused() {
        for d in *b"\"\n\r" {
            let dl = Dialect {
                delimiter: d,
                ..dialect(false)
            };
            let r = RowIndex::build(b"a", &dl, &CancelToken::new(), &Progress::default());
            assert!(matches!(r, Err(Error::BadDelimiter { .. })));
            assert!(RowIndex::build_prefix(b"a", &dl, 1).is_err());
        }
    }
}
