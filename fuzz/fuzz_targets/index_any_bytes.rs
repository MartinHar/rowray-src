//! Any bytes through the row index and field parser: no panic, and the same records and
//! fields as the `csv` crate. The first byte picks the delimiter and the header flag.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::{CancelToken, DELIMITERS, Dialect, FieldParser, Progress, Record, RowIndex};

fuzz_target!(|data: &[u8]| {
    let Some((&first, text)) = data.split_first() else {
        return;
    };
    let delimiter = DELIMITERS[usize::from(first) % DELIMITERS.len()];
    let dialect = Dialect {
        delimiter,
        has_header: first & 0x80 != 0,
        line_ending: None,
    };
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default())
        .expect("a known delimiter is accepted");
    let prefix = RowIndex::build_prefix(text, &dialect, usize::from(first & 7))
        .expect("a known delimiter is accepted");
    for r in 0..prefix.record_count() {
        assert_eq!(prefix.record_range(r), index.record_range(r));
    }

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text);
    let mut parser = FieldParser::new(delimiter);
    let mut record = Record::default();
    let mut n = 0u64;
    for want in rdr.byte_records() {
        let want = want.expect("csv reads any bytes");
        let range = index.record_range(n).expect("same record count");
        parser.parse(&text[range], &mut record);
        assert!(record.iter().eq(want.iter()), "fields of record {n}");
        n += 1;
    }
    assert_eq!(index.record_count(), n);
    for b in index.broken() {
        assert!(b.record < n && b.line >= 1);
    }
});
