//! Any bytes plus random cell edits, added and deleted rows → save (UTF-8, as is) →
//! index the result again: the same rows with the same values as the edited view, and
//! (with no rows added or deleted) every row not edited byte for byte what it was. The
//! first byte picks the delimiter and the header flag, the second the number of
//! operations; each takes a kind, a row, a field and up to 6 value bytes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::edit::{CellAt, Edits, Rows, empty_line};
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
    let file_rows = index.row_count();
    let file = Rows::new(text, &index, delimiter);
    let fields = usize::try_from(index.expected_fields()).unwrap_or(1).min(64);

    let mut edits = Edits::new();
    for op in script.chunks(10) {
        let [kind, row, field, len, value @ ..] = op else {
            break;
        };
        let shown = edits.logical_rows(file_rows);
        let row = u64::from(*row);
        match kind % 4 {
            0 | 1 if shown > 0 => {
                let id = file.with_edits(&edits).id(row % shown).expect("row in range");
                let value: String = value
                    .iter()
                    .take(usize::from(*len % 7))
                    .map(|&b| PIECES[usize::from(b) % PIECES.len()])
                    .collect();
                let at = CellAt {
                    row: id,
                    field: usize::from(*field % 6),
                };
                edits.set(&file, at, value.as_bytes());
            }
            2 => {
                edits.insert_rows(file_rows, row % (shown + 1), vec![empty_line(fields, delimiter)]);
            }
            3 if shown > 0 => {
                edits.delete_rows(file_rows, &[row % shown]);
            }
            _ => {}
        }
    }

    let before = file.with_edits(&edits);
    let mut out = Vec::new();
    write_rows(before, SaveFormat::utf8(false), &mut out, &cancel, &progress).expect("saved");

    let again = RowIndex::build(&out, &dialect, &cancel, &progress).expect("a known delimiter");
    let rows = before.row_count();
    assert_eq!(again.row_count(), rows, "row count kept");
    let after = Rows::new(&out, &again, delimiter);
    let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
    let mut want = Record::default();
    for row in 0..rows {
        before.read(row, &mut parser, &mut want);
        after.read(row, &mut parser, &mut record);
        assert!(record.iter().eq(want.iter()), "row {row} reads back as shown");
        if !before.is_reordered() && before.patch(row).is_none() {
            assert_eq!(after.original(row), before.original(row), "row unchanged");
        }
    }
    // Rows added or deleted: the header may get a line end, be written from its cells
    // (an unclosed quote) or be added empty (none in the file); its values stay.
    let (a, b) = (after.header(), before.header());
    if before.is_reordered() {
        let (mut ha, mut hb) = (Record::default(), Record::default());
        parser.parse(a, &mut ha);
        parser.parse(b, &mut hb);
        if b.is_empty() {
            assert!(ha.iter().all(<[u8]>::is_empty), "empty header");
        } else {
            assert!(ha.iter().eq(hb.iter()), "header values unchanged");
        }
    } else {
        assert_eq!(a, b, "header unchanged");
    }
});
