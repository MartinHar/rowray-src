use super::*;
use crate::dialect::{Dialect, LineEnding};
use crate::edit::{CellSet, empty_line};
use crate::index::RowIndex;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record as Fields};

const TEXT: &[u8] = b"h1,h2,h3\n1,\"a,b\",x\n2,,\"q\"\"\"\n3,\"l\nm\",z\n4\n";

fn index() -> RowIndex {
    let d = Dialect {
        delimiter: b',',
        has_header: true,
        line_ending: Some(LineEnding::Lf),
    };
    RowIndex::build(TEXT, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

fn read_all(rows: &Rows<'_>) -> Vec<Vec<Vec<u8>>> {
    let (mut p, mut r) = (FieldParser::new(b','), Fields::default());
    let mut out = Vec::new();
    rows.read_header(&mut p, &mut r);
    out.push(r.iter().map(<[u8]>::to_vec).collect());
    for row in 0..rows.row_count() {
        rows.read(row, &mut p, &mut r);
        out.push(r.iter().map(<[u8]>::to_vec).collect());
    }
    out
}

/// Makes random changes as the app does, journaling each; returns the edits and the
/// journal bytes, and the journal length before the last record.
fn session(ops: &[(u8, u64, usize, String)]) -> (Edits, Vec<u8>, usize) {
    let idx = index();
    let file = Rows::new(TEXT, &idx, b',');
    let n = idx.row_count();
    let mut e = Edits::new();
    let mut h = History::default();
    let mut bytes = encode_header(b"meta");
    let mut before_last = bytes.len();
    let mut journaled = 0usize;
    for (kind, row, field, value) in ops {
        let len = file.with_edits(&e).row_count();
        let step = match kind {
            0 if *row < len => {
                let cells: Vec<CellSet> = vec![(*row, *field % 3, value.as_bytes().into())];
                let cells = e
                    .set_cells(&file, &cells, &CancelToken::new(), &Progress::default())
                    .unwrap();
                Some(Step::cells(cells))
            }
            1 => {
                let ch = e.insert_rows(n, (*row).min(len), vec![empty_line(3, b',')]);
                Some(Step {
                    rows: Some(ch),
                    ..Step::default()
                })
            }
            2 if *row < len => {
                let ch = e.delete_rows(n, &[*row]);
                Some(Step {
                    rows: Some(ch),
                    ..Step::default()
                })
            }
            3 => Some(Step::columns(e.insert_columns(
                &file,
                *field,
                &[value.as_bytes()],
            ))),
            4 => Some(Step::columns(e.delete_columns(&file, &[*field]))),
            5 => Some(Step::columns(e.rename_column(
                &file,
                *field % 2,
                value.as_bytes(),
            ))),
            6 => {
                before_last = bytes.len();
                if let Some(s) = h.undo() {
                    e.apply(&file, s, false);
                    bytes.extend(encode_record(&Record::Undo));
                }
                None
            }
            7 => {
                before_last = bytes.len();
                if let Some(s) = h.redo() {
                    e.apply(&file, s, true);
                    bytes.extend(encode_record(&Record::Redo));
                }
                None
            }
            _ => None,
        };
        if let Some(st) = step.filter(|s| !s.is_empty()) {
            h.push(st);
            before_last = bytes.len();
            let added = e.added_since(journaled).to_vec();
            journaled = e.added_count();
            bytes.extend(encode_record(&Record::Step {
                added,
                step: h.last().unwrap(),
            }));
        }
    }
    (e, bytes, before_last)
}

proptest::proptest! {
    /// The journal of a random session replays to the same edits (and the same rows);
    /// cut anywhere inside its last record, the last record is dropped and counted.
    #[test]
    fn replay_rebuilds_the_edits_and_drops_a_torn_record(
        ops in proptest::collection::vec((0u8..8, 0u64..6, 0usize..4, "[a,\"\né]{0,4}"), 0..40),
        cut in 1usize..64,
    ) {
        let idx = index();
        let file = Rows::new(TEXT, &idx, b',');
        let (edits, bytes, before_last) = session(&ops);
        let j = read_journal(&bytes).unwrap();
        proptest::prop_assert_eq!(&j.meta, b"meta");
        proptest::prop_assert_eq!(j.dropped, 0);
        let (back, _, unfit) = replay(&file, &j.records);
        proptest::prop_assert_eq!(unfit, 0);
        proptest::prop_assert_eq!(
            read_all(&file.with_edits(&back)),
            read_all(&file.with_edits(&edits))
        );
        // A crash while writing the last record.
        if before_last < bytes.len() {
            // Strictly inside the record (a cut before it would leave a whole journal).
            let end = bytes.len() - cut.min(bytes.len() - before_last - 1);
            let torn = read_journal(&bytes[..end]).unwrap();
            proptest::prop_assert_eq!(torn.dropped, 1);
            proptest::prop_assert_eq!(torn.records.len() + 1, j.records.len());
            let (_, _, unfit) = replay(&file, &torn.records);
            proptest::prop_assert_eq!(unfit, 0);
        }
    }

    /// Random bytes after a valid header never panic: records are read or dropped.
    #[test]
    fn damaged_journals_are_dropped_not_read(tail in proptest::collection::vec(0u8..=255, 0..200)) {
        let idx = index();
        let file = Rows::new(TEXT, &idx, b',');
        let mut bytes = encode_header(b"m");
        bytes.extend(&tail);
        if let Some(j) = read_journal(&bytes) {
            let _ = replay(&file, &j.records);
        }
    }
}

#[test]
fn not_a_journal() {
    assert!(read_journal(b"").is_none());
    assert!(read_journal(b"RWJ0xxxx").is_none());
    // The header cut short.
    let h = encode_header(b"meta");
    assert!(read_journal(&h[..h.len() - 1]).is_none());
}

#[test]
fn a_damaged_middle_record_ends_the_journal() {
    let (_, mut bytes, _) = session(&[
        (0, 0, 0, "X".into()),
        (0, 1, 1, "Y".into()),
        (0, 2, 2, "Q".into()),
    ]);
    let j = read_journal(&bytes).unwrap();
    assert_eq!((j.records.len(), j.dropped), (3, 0));
    // Flip a byte in the second record's payload.
    let first = encode_header(b"meta").len();
    let len1 = u32::from_le_bytes(bytes[first..first + 4].try_into().unwrap()) as usize;
    let second = first + 12 + len1;
    bytes[second + 14] ^= 0xFF;
    let j = read_journal(&bytes).unwrap();
    assert_eq!((j.records.len(), j.dropped), (1, 1));
}

#[test]
fn a_cell_past_every_column_does_not_fit() {
    let idx = index();
    let file = Rows::new(TEXT, &idx, b',');
    let cell = |field| Record::Step {
        added: Vec::new(),
        step: Arc::new(Step {
            cells: vec![CellChange {
                at: CellAt {
                    row: RowId::file(0),
                    field,
                },
                before: Box::default(),
                after: b"v".to_vec().into_boxed_slice(),
            }],
            ..Step::default()
        }),
    };
    let (edits, _, unfit) = replay(&file, &[cell(2), cell(u32::MAX as usize)]);
    assert_eq!(unfit, 1);
    assert_eq!(edits.cell_count(), 1);
}

#[test]
fn a_row_shown_already_does_not_come_in_again() {
    let idx = index();
    let file = Rows::new(TEXT, &idx, b',');
    let rows = |removed: Vec<(u64, RowId)>, added: Vec<(u64, RowId)>| Record::Step {
        added: Vec::new(),
        step: Arc::new(Step {
            rows: Some(RowsChange { removed, added }),
            ..Step::default()
        }),
    };
    // File row 1 is shown: adding it again would show it twice.
    let (_, _, unfit) = replay(&file, &[rows(vec![], vec![(0, RowId::file(1))])]);
    assert_eq!(unfit, 1);
    // Deleted, then brought back (as an undo does): fits; twice: doesn't.
    let records = [
        rows(vec![(1, RowId::file(1))], vec![]),
        rows(vec![], vec![(1, RowId::file(1))]),
        rows(vec![], vec![(2, RowId::file(1))]),
    ];
    let (edits, _, unfit) = replay(&file, &records);
    assert_eq!(unfit, 1);
    assert!(edits.is_unchanged());
}
