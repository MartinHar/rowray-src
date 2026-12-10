//! Any bytes as recovery journal records, replayed on a small file: no panic, and the
//! rebuilt layer reads every row and the header. Records that don't fit the file stop the
//! replay (counted), never crash it. The bytes are cut into payloads (a length byte, then
//! that many bytes) framed with a valid checksum, so decoding is reached; the first byte
//! cuts that many bytes off the end (a torn last record).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::edit::Rows;
use rowray_core::edit::journal::{MAGIC, encode_header, read_journal, replay};
use rowray_core::{CancelToken, Dialect, FieldParser, Progress, Record, RowIndex};

const FILE: &[u8] = b"id,name,amount\r\n1,a,10\r\n2,b,20\r\n3,c,30\r\n";

fuzz_target!(|data: &[u8]| {
    let Some((&cut, mut rest)) = data.split_first() else {
        return;
    };
    let mut bytes = encode_header(b"{}");
    while let Some((&n, tail)) = rest.split_first() {
        let (payload, tail) = tail.split_at(tail.len().min(usize::from(n)));
        // encode_header frames its argument after the magic.
        bytes.extend_from_slice(&encode_header(payload)[MAGIC.len()..]);
        rest = tail;
    }
    bytes.truncate(bytes.len().saturating_sub(usize::from(cut % 16)));
    let Some(journal) = read_journal(&bytes) else {
        return;
    };
    assert!(journal.dropped <= 1);
    let dialect = Dialect {
        delimiter: b',',
        has_header: true,
        line_ending: None,
    };
    let index = RowIndex::build(FILE, &dialect, &CancelToken::new(), &Progress::default())
        .expect("a known delimiter");
    let file = Rows::new(FILE, &index, b',');
    let (edits, _history, unfit) = replay(&file, &journal.records);
    assert!(unfit as usize <= journal.records.len());
    let rows = file.with_edits(&edits);
    let mut parser = FieldParser::new(b',');
    let mut record = Record::default();
    for r in 0..rows.row_count().min(1000) {
        rows.read(r, &mut parser, &mut record);
    }
    let _ = rows.header();
});
