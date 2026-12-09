//! Reading pasted text into cells (step 21), as Copy writes it: tab-separated (Rowray's
//! default, Excel, Numbers, Google Sheets) or comma-separated, with quotes around values
//! that hold a delimiter, a quote or a line break, and `\n` or `\r\n` between rows.

use crate::dialect::Dialect;
use crate::error::Error;
use crate::export::COPY_LIMIT;
use crate::index::RowIndex;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// How pasted text was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteFormat {
    /// One value, put in as it is.
    Value,
    /// Tab-separated rows.
    Tsv,
    /// Comma-separated rows.
    Csv,
    /// Lines without tabs or a regular comma pattern: one column.
    Lines,
}

/// Pasted cells, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pasted {
    /// Values, each row as many as it had.
    pub rows: Vec<Vec<Box<[u8]>>>,
    /// How the text was read.
    pub format: PasteFormat,
}

impl Pasted {
    /// The widest row.
    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// Reads pasted text. A tab anywhere means tab-separated. Text on one line without tabs
/// is one value, as it is (a copied cell; Excel adds a line end, which is dropped). Several
/// lines without tabs are comma-separated when every line splits into the same number
/// (two or more) of comma fields, otherwise one column.
///
/// # Errors
/// [`Error::PasteTooLarge`] over [`COPY_LIMIT`].
pub fn parse_paste(text: &str) -> Result<Pasted, Error> {
    if text.len() > COPY_LIMIT {
        return Err(Error::PasteTooLarge {
            limit_mb: (COPY_LIMIT >> 20) as u64,
        });
    }
    let body = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    if !body.contains('\t') && !body.contains(['\n', '\r']) {
        return Ok(Pasted {
            rows: vec![vec![body.as_bytes().into()]],
            format: PasteFormat::Value,
        });
    }
    if body.contains('\t') {
        return Ok(Pasted {
            rows: records(body.as_bytes(), b'\t'),
            format: PasteFormat::Tsv,
        });
    }
    let csv = records(body.as_bytes(), b',');
    let width = csv.first().map_or(0, Vec::len);
    if width >= 2 && csv.iter().all(|r| r.len() == width) {
        return Ok(Pasted {
            rows: csv,
            format: PasteFormat::Csv,
        });
    }
    Ok(Pasted {
        // Tab-separated with no tabs: one value a line, quoted line breaks kept.
        rows: records(body.as_bytes(), b'\t'),
        format: PasteFormat::Lines,
    })
}

/// Every record of `text` (blank lines skipped), split on `delimiter` with quotes.
fn records(text: &[u8], delimiter: u8) -> Vec<Vec<Box<[u8]>>> {
    let dialect = Dialect {
        delimiter,
        has_header: false,
        line_ending: None,
    };
    // Not cancelled, and the delimiter is one the index knows.
    let Ok(index) = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default())
    else {
        return vec![vec![text.into()]];
    };
    let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
    (0..index.row_count())
        .filter_map(|r| index.row_range(r))
        .map(|range| {
            parser.parse(&text[range], &mut record);
            record.iter().map(Into::into).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(p: &Pasted) -> Vec<Vec<String>> {
        p.rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| String::from_utf8_lossy(v).into_owned())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn one_value_is_kept_as_it_is() {
        for (text, want) in [("Doe, J", "Doe, J"), ("\"q\"\r\n", "\"q\""), ("", "")] {
            let p = parse_paste(text).unwrap();
            assert_eq!(p.format, PasteFormat::Value);
            assert_eq!(cells(&p), [[want]]);
        }
    }

    #[test]
    fn tab_separated_with_quotes_and_crlf() {
        let p = parse_paste("a\tb\r\n\"two\nlines\"\t\"say \"\"hi\"\"\"\r\nc\r\n").unwrap();
        assert_eq!(p.format, PasteFormat::Tsv);
        assert_eq!(
            cells(&p),
            [vec!["a", "b"], vec!["two\nlines", "say \"hi\""], vec!["c"]]
        );
        assert_eq!(p.columns(), 2);
    }

    #[test]
    fn comma_separated_only_when_regular() {
        let p = parse_paste("1,\"a,b\"\n2,c\n").unwrap();
        assert_eq!(p.format, PasteFormat::Csv);
        assert_eq!(cells(&p), [["1", "a,b"], ["2", "c"]]);
        // Values with commas in one column (not the same count on every line): lines.
        let p = parse_paste("Doe, J\nSmith\n1,234.56\n").unwrap();
        assert_eq!(p.format, PasteFormat::Lines);
        assert_eq!(cells(&p), [["Doe, J"], ["Smith"], ["1,234.56"]]);
    }

    #[test]
    fn too_large_is_refused() {
        let big = "x".repeat(COPY_LIMIT + 1);
        assert!(matches!(
            parse_paste(&big),
            Err(Error::PasteTooLarge { .. })
        ));
    }
}
