//! On-demand field parsing of one record (architecture.md §3), with `csv-core`.

use csv_core::{ReadFieldResult, ReadRecordResult, Reader, ReaderBuilder};

/// The fields of one record, unquoted (`""` read as `"`). Reuse one `Record` for many
/// rows: its buffers keep their capacity, so parsing visible rows allocates nothing.
#[derive(Debug, Clone, Default)]
pub struct Record {
    /// All field bytes, one after the other.
    data: Vec<u8>,
    /// End of each field in `data`.
    ends: Vec<usize>,
    /// Buffers reused by [`Record::project`].
    spare: (Vec<u8>, Vec<usize>),
}

impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data && self.ends == other.ends
    }
}

impl Eq for Record {}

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

    /// Replaces the fields with `order`'s: field `k` becomes the old field `order[k]`
    /// (empty if the record has none there). For a file whose columns were changed.
    pub fn project(&mut self, order: &[u32]) {
        let (mut data, mut ends) = std::mem::take(&mut self.spare);
        data.clear();
        ends.clear();
        for &f in order {
            if let Some(v) = self.get(f as usize) {
                data.extend_from_slice(v);
            }
            ends.push(data.len());
        }
        std::mem::swap(&mut self.data, &mut data);
        std::mem::swap(&mut self.ends, &mut ends);
        self.spare = (data, ends);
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

/// Fields at least this long may be handed over by [`FieldStream`] as too long (no bytes).
pub const STREAM_FIELD_BYTES: usize = 256;

/// Reads the fields of one record one at a time into a small fixed buffer, without
/// storing the record: for work that looks at a few short fields of many rows (totals).
/// Allocates nothing, however long the row; a field that doesn't fit is reported as too
/// long. Keep one per thread and reuse it.
#[derive(Debug)]
pub struct FieldStream {
    reader: Reader,
    buf: [u8; STREAM_FIELD_BYTES],
    delimiter: u8,
    /// A whole-record parser, for rows read through a column order.
    full: Option<Box<(FieldParser, Record)>>,
}

impl FieldStream {
    /// A stream for `delimiter`, with the same rules as [`FieldParser`].
    pub fn new(delimiter: u8) -> Self {
        FieldStream {
            reader: ReaderBuilder::new().delimiter(delimiter).build(),
            buf: [0; STREAM_FIELD_BYTES],
            delimiter,
            full: None,
        }
    }

    /// [`Self::for_each`] with the fields put in `order` first (see [`Record::project`]),
    /// for a file whose columns were changed; `None`: as stored.
    pub fn for_each_in(
        &mut self,
        raw: &[u8],
        order: Option<&[u32]>,
        mut f: impl FnMut(usize, Option<&[u8]>) -> bool,
    ) -> usize {
        let Some(order) = order else {
            return self.for_each(raw, f);
        };
        let delimiter = self.delimiter;
        let full = self
            .full
            .get_or_insert_with(|| Box::new((FieldParser::new(delimiter), Record::default())));
        let (parser, record) = &mut **full;
        parser.parse(raw, record);
        record.project(order);
        for (i, v) in record.iter().enumerate() {
            if !f(i, (v.len() < STREAM_FIELD_BYTES).then_some(v)) {
                return i + 1;
            }
        }
        record.len()
    }

    /// Calls `f(i, field)` for each field of the first record of `raw`, in order: the field
    /// as stored (unquoted), or `None` if it is [`STREAM_FIELD_BYTES`] or longer. Stops
    /// early when `f` returns `false`. Returns the number of fields handed over (all of
    /// them unless stopped).
    pub fn for_each(
        &mut self,
        raw: &[u8],
        mut f: impl FnMut(usize, Option<&[u8]>) -> bool,
    ) -> usize {
        self.reader.reset();
        let mut input = raw;
        let (mut i, mut len, mut long) = (0, 0, false);
        loop {
            let out = if long {
                &mut self.buf[..]
            } else {
                &mut self.buf[len..]
            };
            let (result, read, written) = self.reader.read_field(input, out);
            input = &input[read..];
            if !long {
                len += written;
            }
            match result {
                // An empty input tells `csv-core` the text ended; it then returns `Field`
                // or `End`, so this loop stops.
                ReadFieldResult::InputEmpty => {}
                ReadFieldResult::OutputFull => long = true,
                ReadFieldResult::Field { record_end } => {
                    let field = (!long).then(|| &self.buf[..len]);
                    i += 1;
                    if !f(i - 1, field) || record_end {
                        return i;
                    }
                    (len, long) = (0, false);
                }
                ReadFieldResult::End => return i,
            }
        }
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

    fn streamed(raw: &[u8], delimiter: u8) -> Vec<Option<Vec<u8>>> {
        let mut s = FieldStream::new(delimiter);
        let mut out = Vec::new();
        let n = s.for_each(raw, |i, f| {
            assert_eq!(i, out.len());
            out.push(f.map(<[u8]>::to_vec));
            true
        });
        assert_eq!(n, out.len());
        out
    }

    #[test]
    fn stream_matches_the_parser() {
        let long = "y".repeat(STREAM_FIELD_BYTES + 10);
        let raw = format!("a,\"q,\"\"x\"\"\",{long},,\"m\nl\"\nnext,row\n");
        let got = streamed(raw.as_bytes(), b',');
        let want: Vec<Option<Vec<u8>>> = vec![
            Some(b"a".to_vec()),
            Some(b"q,\"x\"".to_vec()),
            None,
            Some(Vec::new()),
            Some(b"m\nl".to_vec()),
        ];
        assert_eq!(got, want);
        assert!(streamed(b"\n\n", b',').is_empty());
        assert_eq!(streamed(b"\r\nx;y", b';').len(), 2);
        // Stops when asked.
        let mut s = FieldStream::new(b',');
        assert_eq!(s.for_each(b"1,2,3,4\n", |i, _| i < 1), 2);
    }

    proptest::proptest! {
        #[test]
        fn stream_equals_parser(raw in "[a\",\r\n;x]{0,40}", long in 0usize..2) {
            let mut text = raw.into_bytes();
            if long == 1 {
                text.splice(0..0, std::iter::repeat_n(b'z', STREAM_FIELD_BYTES * 2));
            }
            let mut p = FieldParser::new(b',');
            let mut r = Record::default();
            p.parse(&text, &mut r);
            let want: Vec<Option<Vec<u8>>> = r
                .iter()
                .map(|f| (f.len() < STREAM_FIELD_BYTES).then(|| f.to_vec()))
                .collect();
            let got = streamed(&text, b',');
            proptest::prop_assert_eq!(got, want);
        }
    }
}
