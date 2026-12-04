//! The record scanner behind [`RowIndex`](super::RowIndex).
//!
//! It splits text into records with exactly the rules `csv-core` uses with its defaults
//! (checked against the `csv` crate in `tests/index.rs`):
//!
//! * a quote is special only at the start of a field; elsewhere it is an ordinary byte;
//! * inside quotes, `""` is a quote and the delimiter, `\r` and `\n` are ordinary bytes;
//! * after the closing quote the field goes on unquoted until a delimiter or line end;
//! * `\r`, `\n` and `\r\n` end a record, and empty lines are skipped (no record);
//! * at the end of the text an open quote ends the field (Rowray flags the record).

use memchr::{memchr, memchr_iter};

/// Where the scan is: always at a record boundary between calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cursor {
    /// Byte offset.
    pub pos: usize,
    /// 1-based physical line at `pos`.
    pub line: u64,
}

impl Cursor {
    pub(crate) const START: Cursor = Cursor { pos: 0, line: 1 };
}

/// One record found by [`next_record`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Found {
    /// Offset of the first byte.
    pub start: usize,
    /// 1-based physical line where the record starts.
    pub line: u64,
    /// Number of fields (at least 1).
    pub fields: u64,
    /// The text ended inside a quoted field.
    pub unterminated: bool,
}

/// Finds the next record at or after `cur`, and leaves `cur` just after it (on its line
/// end, or at the end of the text). `None` when only empty lines are left.
pub(crate) fn next_record(text: &[u8], delimiter: u8, cur: &mut Cursor) -> Option<Found> {
    let n = text.len();
    let mut i = cur.pos;
    // Line ends before the record: the previous record's own, then empty lines.
    while i < n {
        match text[i] {
            b'\n' => cur.line += 1,
            b'\r' => {
                if text.get(i + 1) != Some(&b'\n') {
                    cur.line += 1;
                }
            }
            _ => break,
        }
        i += 1;
    }
    if i >= n {
        cur.pos = n;
        return None;
    }
    let start = i;
    let line = cur.line;
    let mut fields = 1;
    'field: loop {
        if text.get(i) == Some(&b'"') {
            i += 1;
            loop {
                let Some(k) = memchr(b'"', &text[i..]) else {
                    cur.line += line_breaks(text, i, n);
                    cur.pos = n;
                    return Some(Found {
                        start,
                        line,
                        fields,
                        unterminated: true,
                    });
                };
                cur.line += line_breaks(text, i, i + k);
                i += k + 1;
                if text.get(i) == Some(&b'"') {
                    i += 1; // `""`: an escaped quote, still inside.
                } else {
                    break;
                }
            }
        }
        // Unquoted (or after the closing quote): up to a delimiter or line end.
        while i < n {
            let b = text[i];
            if b == delimiter {
                fields += 1;
                i += 1;
                continue 'field;
            }
            if b == b'\n' || b == b'\r' {
                break;
            }
            i += 1;
        }
        cur.pos = i;
        return Some(Found {
            start,
            line,
            fields,
            unterminated: false,
        });
    }
}

/// Line breaks (`\n`, `\r\n`, or a lone `\r`) in `text[from..to]`. A `\r` at `to - 1`
/// followed by `\n` at `to` is not counted here: the `\n` is counted where it is scanned.
fn line_breaks(text: &[u8], from: usize, to: usize) -> u64 {
    let span = &text[from..to];
    let lf = memchr_iter(b'\n', span).count();
    let lone_cr = memchr_iter(b'\r', span)
        .filter(|&k| text.get(from + k + 1) != Some(&b'\n'))
        .count();
    (lf + lone_cr) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (start, line, fields, unterminated) of every record.
    fn records(text: &str, delimiter: u8) -> Vec<(usize, u64, u64, bool)> {
        let mut cur = Cursor::START;
        let mut out = Vec::new();
        while let Some(f) = next_record(text.as_bytes(), delimiter, &mut cur) {
            out.push((f.start, f.line, f.fields, f.unterminated));
        }
        assert_eq!(cur.pos, text.len());
        out
    }

    #[test]
    fn plain_records_and_line_ends() {
        assert_eq!(
            records("a,b\nc,d,e\r\nf\rg", b','),
            [
                (0, 1, 2, false),
                (4, 2, 3, false),
                (11, 3, 1, false),
                (13, 4, 1, false)
            ]
        );
        assert_eq!(records("", b','), []);
        assert_eq!(records("\n\r\n\r", b','), []);
    }

    #[test]
    fn empty_lines_are_skipped_but_counted() {
        assert_eq!(
            records("\n\na\r\n\r\nb\n", b','),
            [(2, 3, 1, false), (7, 5, 1, false)]
        );
    }

    #[test]
    fn quotes() {
        // Newline, delimiter and `""` inside quotes.
        assert_eq!(
            records("\"x\ny,\"\"z\",2\nnext\n", b','),
            [(0, 1, 2, false), (12, 3, 1, false)]
        );
        // A quote that does not start a field is ordinary.
        assert_eq!(
            records("a\"b,c\nd\n", b','),
            [(0, 1, 2, false), (6, 2, 1, false)]
        );
        // Text after the closing quote continues the field.
        assert_eq!(records("\"ab\"c\"d,e\n", b','), [(0, 1, 2, false)]);
        // Trailing delimiter: an empty last field.
        assert_eq!(records("a,\n", b','), [(0, 1, 2, false)]);
        // Lone CR inside quotes counts as a line.
        assert_eq!(
            records("\"a\rb\"\nc\n", b','),
            [(0, 1, 1, false), (6, 3, 1, false)]
        );
        // CRLF inside quotes counts once.
        assert_eq!(
            records("\"a\r\nb\"\nc\n", b','),
            [(0, 1, 1, false), (7, 3, 1, false)]
        );
    }

    #[test]
    fn unterminated_quote_runs_to_the_end() {
        assert_eq!(
            records("a,b\nc,\"d\ne,f\n", b','),
            [(0, 1, 2, false), (4, 2, 2, true)]
        );
        assert_eq!(records("\"", b','), [(0, 1, 1, true)]);
    }

    #[test]
    fn other_delimiters() {
        assert_eq!(records("a;b,c;d\n", b';'), [(0, 1, 3, false)]);
        assert_eq!(records("a\tb\n", b'\t'), [(0, 1, 2, false)]);
    }
}
