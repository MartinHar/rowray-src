//! The writer once rows were added or deleted (step 21).

use super::*;
use crate::dialect::Dialect;
use crate::edit::{Edits, empty_line};
use crate::index::RowIndex;

fn index(text: &[u8], has_header: bool) -> RowIndex {
    let d = Dialect {
        delimiter: b',',
        has_header,
        line_ending: None,
    };
    RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

fn save(text: &[u8], idx: &RowIndex, e: &Edits) -> (Vec<u8>, SaveStats) {
    let rows = Rows::new(text, idx, b',').with_edits(e);
    let mut out = Vec::new();
    let stats = write_rows(
        rows,
        SaveFormat::utf8(false),
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    (out, stats)
}

#[test]
fn added_rows_take_the_file_line_end() {
    let text = b"a,b\r\n1,2\r\n3,4\r\n";
    let idx = index(text, true);
    let mut e = Edits::new();
    e.insert_rows(2, 1, vec![empty_line(2, b',')]);
    let (out, stats) = save(text, &idx, &e);
    assert_eq!(out, b"a,b\r\n1,2\r\n,\r\n3,4\r\n");
    assert_eq!((stats.rows_added, stats.rows_deleted), (1, 0));
    // Deleting it again: the order list goes, and the file is saved as it was.
    e.delete_rows(2, &[1]);
    assert!(e.is_empty());
    assert_eq!(save(text, &idx, &e).0, text);
}

#[test]
fn a_last_row_without_line_end_gets_one_when_rows_follow() {
    let text = b"a,b\n1,2\n3,4";
    let idx = index(text, true);
    let mut e = Edits::new();
    e.insert_rows(2, 2, vec![b"5,6".to_vec().into()]);
    // The file had no final line end: the last row keeps having none.
    assert_eq!(save(text, &idx, &e).0, b"a,b\n1,2\n3,4\n5,6");
    let mut e = Edits::new();
    e.insert_rows(2, 0, vec![b"0,0".to_vec().into()]);
    e.delete_rows(2, &[1]);
    assert_eq!(save(text, &idx, &e).0, b"a,b\n0,0\n3,4");
}

#[test]
fn an_unclosed_quote_no_longer_last_is_written_from_its_cells() {
    let text = b"a,b\n1,\"open\n2,3\n";
    let idx = index(text, true);
    assert_eq!(idx.row_count(), 1);
    let mut e = Edits::new();
    e.insert_rows(1, 1, vec![b"9,9".to_vec().into()]);
    let (out, stats) = save(text, &idx, &e);
    assert_eq!(out, b"a,b\n1,\"open\n2,3\n\"\n9,9\n");
    assert_eq!(stats.broken_rewritten, 1);
    // Still last (a row added above): kept as it is.
    let mut e = Edits::new();
    e.insert_rows(1, 0, vec![b"9,9".to_vec().into()]);
    assert_eq!(save(text, &idx, &e).0, b"a,b\n9,9\n1,\"open\n2,3\n");
}

#[test]
fn headers_with_no_line_end_or_no_header_at_all() {
    let text = b"a,b";
    let idx = index(text, true);
    let mut e = Edits::new();
    e.insert_rows(0, 0, vec![empty_line(2, b',')]);
    assert_eq!(save(text, &idx, &e).0, b"a,b\r\n,");
    // An empty file read with a header: an empty header line keeps the row a data row.
    let idx = index(b"", true);
    let mut e = Edits::new();
    e.insert_rows(0, 0, vec![b"x".to_vec().into()]);
    assert_eq!(save(b"", &idx, &e).0, b"\"\"\r\nx\r\n");
}
