//! Any bytes plus random cell edits → save (UTF-8, as is) → index the result again: the
//! row count is the same, every edited cell reads back as typed, and every row not edited
//! is byte for byte what it was. The first byte picks the delimiter and the header flag,
//! the second the number of edits; each edit takes a row, a field and up to 7 value bytes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::edit::{CellAt, Edits, Rows};
use rowray_core::save::{SaveFormat, write_rows};
use rowray_core::{CancelToken, DELIMITERS, Dialect, FieldParser, Progress, Record, RowIndex};

/// Value pieces: plain text, every delimiter, quotes, line ends and a multi-byte char.
const PIECES: [&str; 11] = ["a", "\"", ",", ";", "\t", "|", "\n", "\r", " ", "é", "0"];

fuzz_target!(|data: &[u8]| {
    let [first, ops, rest @ ..] = data else {
        return;
    };
    let delimiter = DELIMITERS[usize::from(*first) % DELIMITERS.len()];
    let dialect = Dialect {
        delimiter,
        has_header: first & 0x80 != 0,
        line_ending: None,
    };
    let ops = usize::from(*ops % 8);
    let (script, text) = rest.split_at(rest.len().min(ops * 10));
    let (cancel, progress) = (CancelToken::new(), Progress::default());
    let index = RowIndex::build(text, &dialect, &cancel, &progress).expect("a known delimiter");
    let rows = index.row_count();
    if rows == 0 {
        return;
    }

    let mut edits = Edits::new();
    for op in script.chunks(10) {
        let [row, field, len, value @ ..] = op else {
            break;
        };
        let at = CellAt {
            row: u32::from(*row) % rows as u32,
            field: usize::from(*field % 6),
        };
        let value: String = value
            .iter()
            .take(usize::from(*len % 8))
            .map(|&b| PIECES[usize::from(b) % PIECES.len()])
            .collect();
        let original = Rows::new(text, &index, delimiter).raw(u64::from(at.row));
        edits.set(original, delimiter, at, value.as_bytes());
    }

    let before = Rows::new(text, &index, delimiter).with_edits(&edits);
    let mut out = Vec::new();
    write_rows(before, SaveFormat::utf8(false), &mut out, &cancel, &progress).expect("saved");

    let again = RowIndex::build(&out, &dialect, &cancel, &progress).expect("a known delimiter");
    assert_eq!(again.row_count(), rows, "row count kept");
    let after = Rows::new(&out, &again, delimiter);
    let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
    for row in 0..rows {
        match edits.row(row) {
            Some(patch) => {
                after.read(row, &mut parser, &mut record);
                for (field, value) in patch.cells() {
                    assert_eq!(record.get(field), Some(value), "edited cell reads back");
                }
            }
            None => assert_eq!(after.original(row), before.original(row), "row unchanged"),
        }
    }
    assert_eq!(after.header(), before.header(), "header unchanged");
});
