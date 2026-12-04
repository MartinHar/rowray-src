//! On-demand field parsing of one record (architecture.md §3), with `csv-core`.

use csv_core::{ReadRecordResult, Reader, ReaderBuilder};

/// The fields of one record, unquoted (`""` read as `"`). Reuse one `Record` for many
/// rows: its buffers keep their capacity, so parsing visible rows allocates nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    /// All field bytes, one after the other.
    data: Vec<u8>,
    /// End of each field in `data`.
    ends: Vec<usize>,
}

impl Record {
    /// Number of fields (0 only before the first parse, or for a range with no record).
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    /// `true` if there are no fields.
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Field `i`, as stored (quotes removed).
    pub fn get(&self, i: usize) -> Option<&[u8]> {
        let end = *self.ends.get(i)?;
        Some(&self.data[self.start(i)..end])
    }

    /// All fields in order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &[u8]> + '_ {
        (0..self.len()).map(|i| &self.data[self.start(i)..self.ends[i]])
    }

    fn start(&self, i: usize) -> usize {
        if i == 0 { 0 } else { self.ends[i - 1] }
    }

    fn clear(&mut self) {
        self.data.clear();
        self.ends.clear();
    }
}

/// Splits one record into fields. Keep one per thread and reuse it.
#[derive(Debug)]
pub struct FieldParser {
    reader: Reader,
}

impl FieldParser {
    /// A parser for `delimiter`, with the same rules as [`RowIndex`](crate::RowIndex).
    pub fn new(delimiter: u8) -> Self {
        FieldParser {
            reader: ReaderBuilder::new().delimiter(delimiter).build(),
        }
    }

    /// Parses the first record of `raw` into `out`: normally a range from
    /// [`RowIndex::record_range`](crate::RowIndex::record_range). Line ends and empty lines
    /// before or after it are skipped; anything after its end is ignored.
    pub fn parse(&mut self, raw: &[u8], out: &mut Record) {
        out.clear();
        self.reader.reset();
        if out.data.len() < raw.len() {
            // Fields are never longer than the raw text (quotes only shrink).
            out.data.resize(raw.len().max(64), 0);
        }
        if out.ends.capacity() == 0 {
            out.ends.resize(32, 0);
        } else {
            out.ends.resize(out.ends.capacity(), 0);
        }
        let mut input = raw;
        let (mut nout, mut nend) = (0, 0);
        loop {
            let (result, read, written, ended) =
                self.reader
                    .read_record(input, &mut out.data[nout..], &mut out.ends[nend..]);
            input = &input[read..];
            nout += written;
            nend += ended;
            match result {
                // An empty input tells `csv-core` the text ended; it then returns `Record`
                // or `End`, so this loop stops.
                ReadRecordResult::InputEmpty => {}
                ReadRecordResult::OutputFull => {
                    let len = (out.data.len() * 2).max(64);
                    out.data.resize(len, 0);
                }
                ReadRecordResult::OutputEndsFull => {
                    let len = out.ends.len() * 2;
                    out.ends.resize(len, 0);
                }
                ReadRecordResult::Record => break,
                ReadRecordResult::End => {
                    nend = 0;
                    break;
                }
            }
        }
        out.ends.truncate(nend);
        let used = out.ends.last().copied().unwrap_or(0);
        out.data.truncate(used);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(raw: &str, delimiter: u8) -> Vec<String> {
        let mut p = FieldParser::new(delimiter);
        let mut r = Record::default();
        p.parse(raw.as_bytes(), &mut r);
        r.iter()
            .map(|f| String::from_utf8(f.to_vec()).unwrap())
            .collect()
    }

    #[test]
    fn splits_and_unquotes() {
        assert_eq!(fields("a,b,c\n", b','), ["a", "b", "c"]);
        assert_eq!(
            fields("\"x\ny\",\"say \"\"hi\"\"\",\n", b','),
            ["x\ny", "say \"hi\"", ""]
        );
        assert_eq!(fields("007;1,5\r\n\r\n", b';'), ["007", "1,5"]);
        assert_eq!(fields("\"open", b','), ["open"]);
        assert_eq!(fields("a,b\nc,d\n", b','), ["a", "b"]);
        assert!(fields("\n\n", b',').is_empty());
        assert!(fields("", b',').is_empty());
    }

    #[test]
    fn long_and_wide_records_grow_the_buffers() {
        let long = "x".repeat(100_000);
        assert_eq!(fields(&format!("\"{long}\",y"), b','), [long.as_str(), "y"]);
        let wide = vec!["v"; 5000].join(",");
        assert_eq!(fields(&wide, b',').len(), 5000);
    }

    #[test]
    fn reuse_keeps_results_independent() {
        let mut p = FieldParser::new(b',');
        let mut r = Record::default();
        p.parse(b"\"a\nb\",c,d,e\n", &mut r);
        assert_eq!(r.len(), 4);
        p.parse(b"x\n", &mut r);
        assert_eq!(r.len(), 1);
        assert_eq!(r.get(0), Some(&b"x"[..]));
        assert_eq!(r.get(1), None);
    }
}
