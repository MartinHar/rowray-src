//! Delimiter, header and line-ending detection from a sample (architecture.md §2).

use crate::encoding::SAMPLE;

/// Delimiters Rowray detects, in tie-break order.
pub const DELIMITERS: [u8; 4] = *b",;\t|";

/// Records looked at for detection.
const MAX_RECORDS: usize = 100;
/// Bytes kept per field for the header guess (enough to tell text from numbers).
const FIELD_KEEP: usize = 64;

/// How records end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n` (macOS, Linux).
    Lf,
    /// `\r\n` (Windows).
    CrLf,
    /// `\r` alone (old Mac files).
    Cr,
}

impl LineEnding {
    /// Short name for the status bar.
    pub fn name(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::CrLf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }
}

/// How to split the text into records and fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    /// Field delimiter.
    pub delimiter: u8,
    /// The first record holds column names.
    pub has_header: bool,
    /// The first line ending outside quotes; `None` for a single record with no line end.
    pub line_ending: Option<LineEnding>,
}

/// Detects the dialect of UTF-8 CSV text (BOM already removed).
///
/// * Delimiter: the candidate whose records most often have the same number of fields
///   (quotes respected), then the one giving more fields. `,` if no candidate splits
///   anything.
/// * Header: the first record has no number- or date-like cell.
///
/// # Example
/// ```
/// use rowray_core::{LineEnding, detect_dialect};
///
/// let d = detect_dialect(b"name;amount\r\n\"Doe; J\";1,5\r\nRoe;2\r\n");
/// assert_eq!(d.delimiter, b';');
/// assert!(d.has_header);
/// assert_eq!(d.line_ending, Some(LineEnding::CrLf));
/// ```
pub fn detect_dialect(text: &[u8]) -> Dialect {
    let truncated = text.len() > SAMPLE;
    let sample = &text[..text.len().min(SAMPLE)];
    let delimiter = detect_delimiter(sample, truncated);
    let records = sample_records(sample, delimiter, truncated);
    Dialect {
        delimiter,
        has_header: guess_header(&records),
        line_ending: detect_line_ending(sample),
    }
}

/// See [`detect_dialect`].
fn detect_delimiter(sample: &[u8], truncated: bool) -> u8 {
    let mut best: Option<(u8, usize, usize, usize)> = None; // (delim, same, n, fields)
    for d in DELIMITERS {
        let counts: Vec<usize> = sample_records(sample, d, truncated)
            .iter()
            .map(Vec::len)
            .collect();
        let Some((fields, same)) = mode(&counts) else {
            continue;
        };
        if fields < 2 {
            continue;
        }
        let n = counts.len();
        let better = match best {
            None => true,
            // same / n > b_same / b_n, then more fields.
            Some((_, b_same, b_n, b_fields)) => {
                let (l, r) = (same * b_n, b_same * n);
                l > r || (l == r && fields > b_fields)
            }
        };
        if better {
            best = Some((d, same, n, fields));
        }
    }
    best.map_or(b',', |b| b.0)
}

/// The most common value and how often it occurs (the smallest value on ties).
fn mode(values: &[usize]) -> Option<(usize, usize)> {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let mut best: Option<(usize, usize)> = None;
    for run in sorted.chunk_by(|a, b| a == b) {
        if best.is_none_or(|(_, n)| run.len() > n) {
            best = Some((run[0], run.len()));
        }
    }
    best
}

/// Up to [`MAX_RECORDS`] records of the sample, each field cut to [`FIELD_KEEP`] bytes.
/// When the sample was cut from a longer text, its last record may be incomplete and is
/// dropped (unless it is the only one).
fn sample_records(sample: &[u8], delimiter: u8, truncated: bool) -> Vec<Vec<Vec<u8>>> {
    let mut rdr = csv_core::ReaderBuilder::new().delimiter(delimiter).build();
    let mut input = sample;
    let mut out = [0u8; FIELD_KEEP];
    let mut field = Vec::new();
    let mut record = Vec::new();
    let mut records = Vec::new();
    let mut complete = false;
    while records.len() < MAX_RECORDS {
        let (result, read, written) = rdr.read_field(input, &mut out);
        input = &input[read..];
        let keep = written.min(FIELD_KEEP - field.len());
        field.extend_from_slice(&out[..keep]);
        match result {
            csv_core::ReadFieldResult::InputEmpty | csv_core::ReadFieldResult::OutputFull => {}
            csv_core::ReadFieldResult::Field { record_end } => {
                record.push(std::mem::take(&mut field));
                if record_end {
                    records.push(std::mem::take(&mut record));
                }
            }
            csv_core::ReadFieldResult::End => {
                complete = true;
                break;
            }
        }
    }
    if truncated && complete && records.len() > 1 {
        records.pop();
    }
    records
}

/// `true` if the first record has no number- or date-like cell.
fn guess_header(records: &[Vec<Vec<u8>>]) -> bool {
    records
        .first()
        .is_some_and(|first| !first.iter().any(|cell| looks_numeric(cell)))
}

/// A loose check for numbers, amounts, dates and times (`12`, `-1,234.5`, `$5`, `(50)`,
/// `12%`, `2024-01-31`, `31/01/2024`, `2024-01-31T09:30:00Z`). Column names like `c0001`
/// or `Q1 2024` are not numeric.
fn looks_numeric(cell: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(cell) else {
        return false;
    };
    let s = s.trim();
    let mut digits = 0;
    let mut letters = 0;
    for c in s.chars() {
        match c {
            '0'..='9' => digits += 1,
            'T' | 'Z' | 'e' | 'E' => letters += 1,
            '.' | ',' | '+' | '-' | '(' | ')' | '%' | '$' | '€' | '£' | '¥' | '/' | ':' | ' ' =>
                {}
            _ => return false,
        }
    }
    digits > 0 && letters <= 2
}

/// The first line ending outside quotes.
fn detect_line_ending(sample: &[u8]) -> Option<LineEnding> {
    let mut in_quotes = false;
    for (i, &b) in sample.iter().enumerate() {
        match b {
            b'"' => in_quotes = !in_quotes,
            b'\n' if !in_quotes => return Some(LineEnding::Lf),
            b'\r' if !in_quotes => {
                return Some(match sample.get(i + 1) {
                    Some(b'\n') => LineEnding::CrLf,
                    // A sample cut right after `\r`: can't tell, assume CRLF.
                    None if sample.len() == SAMPLE => LineEnding::CrLf,
                    _ => LineEnding::Cr,
                });
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delim(text: &str) -> u8 {
        detect_dialect(text.as_bytes()).delimiter
    }

    #[test]
    fn delimiters() {
        assert_eq!(delim("a,b,c\n1,2,3\n"), b',');
        assert_eq!(delim("a;b\n1,5;2,5\n3;4\n"), b';');
        assert_eq!(delim("a\tb\n\"x\ty\"\t2\n"), b'\t');
        assert_eq!(delim("a|b|c\nx;y|1|2\nz|3|4\n"), b'|');
        // Quoted delimiters don't count.
        assert_eq!(delim("a;b\n\"1,2,3\";x\n\"4,5\";y\n"), b';');
        // One column: default comma.
        assert_eq!(delim("name\nAnn\nBob\n"), b',');
        assert_eq!(delim(""), b',');
    }

    #[test]
    fn headers() {
        assert!(detect_dialect(b"id,amount\n1,2\n").has_header);
        assert!(!detect_dialect(b"1,2\n3,4\n").has_header);
        assert!(!detect_dialect(b"Ann,2024-01-31\nBob,2024-02-01\n").has_header);
        assert!(detect_dialect(b"c0001,c0002\n1,2\n").has_header);
        assert!(detect_dialect(b"Q1 2024,Total\n1,2\n").has_header);
        assert!(!detect_dialect(b"x,\"(1,234.50)\"\n").has_header);
        assert!(!detect_dialect(b"").has_header);
    }

    #[test]
    fn numeric_cells() {
        for s in [
            "12",
            "-1,234.5",
            "$5",
            "(50)",
            "12%",
            "1e3",
            "2024-01-31T09:30:00Z",
            " 7 ",
        ] {
            assert!(looks_numeric(s.as_bytes()), "{s}");
        }
        for s in ["", "id", "c0001", "TX-1", "Q1 2024", "-", "e"] {
            assert!(!looks_numeric(s.as_bytes()), "{s}");
        }
    }

    #[test]
    fn line_endings() {
        let le = |s: &str| detect_dialect(s.as_bytes()).line_ending;
        assert_eq!(le("a,b\n"), Some(LineEnding::Lf));
        assert_eq!(le("\"x\ny\",b\r\n"), Some(LineEnding::CrLf));
        assert_eq!(le("a\rb\r"), Some(LineEnding::Cr));
        assert_eq!(le("a,b"), None);
    }

    #[test]
    fn huge_first_cell_keeps_the_header() {
        let text = format!("note,id\n\"{}\",1\n", "x".repeat(2 * SAMPLE));
        let d = detect_dialect(text.as_bytes());
        assert_eq!(d.delimiter, b',');
        assert!(d.has_header);
    }
}
