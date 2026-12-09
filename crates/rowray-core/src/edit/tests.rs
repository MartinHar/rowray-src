use super::*;
use crate::dialect::{Dialect, LineEnding};
use crate::index::RowIndex;
use crate::job::{CancelToken, Progress};

fn index(text: &[u8]) -> RowIndex {
    let d = Dialect {
        delimiter: b',',
        has_header: true,
        line_ending: Some(LineEnding::Lf),
    };
    RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

fn fields(rows: &Rows<'_>, row: u64) -> Vec<String> {
    let mut p = FieldParser::new(rows.delimiter());
    let mut r = Record::default();
    rows.read(row, &mut p, &mut r);
    r.iter()
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect()
}

fn set(edits: &mut Edits, text: &[u8], idx: &RowIndex, row: u32, field: usize, v: &str) -> String {
    let original = Rows::new(text, idx, b',').original(u64::from(row));
    let before = edits.set(original, b',', CellAt { row, field }, v.as_bytes());
    String::from_utf8(before.into_vec()).unwrap()
}

#[test]
fn set_reads_back_and_quotes_least() {
    let text = b"id,name,note\n1,\"Doe, J\",x\n2,b,\"two\nlines\"\n";
    let idx = index(text);
    let mut e = Edits::new();
    assert!(e.is_empty());
    assert_eq!(set(&mut e, text, &idx, 0, 2, "say \"hi\""), "x");
    assert_eq!(e.cell_count(), 1);
    assert!(e.is_changed(0, 2) && !e.is_changed(0, 1) && !e.is_changed(1, 2));
    let rows = Rows::new(text, &idx, b',').with_edits(&e);
    assert_eq!(fields(&rows, 0), ["1", "Doe, J", "say \"hi\""]);
    assert_eq!(rows.raw(0), b"1,\"Doe, J\",\"say \"\"hi\"\"\"");
    assert_eq!(fields(&rows, 1), ["2", "b", "two\nlines"]);
    // The row without edits reads the mapped record.
    assert_eq!(rows.raw(1), b"2,b,\"two\nlines\"\n");
    assert_eq!(rows.original(0), b"1,\"Doe, J\",x\n");
}

#[test]
fn typing_the_file_value_back_is_no_change() {
    let text = b"a,b\n1,2\n";
    let idx = index(text);
    let mut e = Edits::new();
    set(&mut e, text, &idx, 0, 1, "9");
    set(&mut e, text, &idx, 0, 0, "8");
    assert_eq!(e.cell_count(), 2);
    assert_eq!(set(&mut e, text, &idx, 0, 1, "2"), "9");
    assert_eq!(e.cell_count(), 1);
    set(&mut e, text, &idx, 0, 0, "1");
    assert!(e.is_empty());
    assert_eq!(e.bytes(), 0);
}

#[test]
fn short_rows_grow_and_lone_empty_fields_are_quoted() {
    let text = b"a,b,c\n1\nz\n";
    let idx = index(text);
    let mut e = Edits::new();
    // An empty value where the row has no field is no change.
    set(&mut e, text, &idx, 0, 2, "");
    assert!(e.is_empty());
    set(&mut e, text, &idx, 0, 2, "x");
    let rows = Rows::new(text, &idx, b',').with_edits(&e);
    assert_eq!(fields(&rows, 0), ["1", "", "x"]);
    // A one-field row cleared stays one (empty) field, not an empty line.
    let mut e = Edits::new();
    set(&mut e, text, &idx, 1, 0, "");
    let rows = Rows::new(text, &idx, b',').with_edits(&e);
    assert_eq!(rows.raw(1), b"\"\"");
    assert_eq!(fields(&rows, 1), [""]);
}

#[test]
fn history_undoes_and_redoes_groups() {
    let mut h = History::default();
    let c = |row, before: &str, after: &str| CellChange {
        at: CellAt { row, field: 0 },
        before: before.as_bytes().into(),
        after: after.as_bytes().into(),
    };
    h.push(vec![c(0, "a", "b"), c(1, "x", "y")]);
    h.push(vec![c(0, "b", "b")]); // no change: no step
    assert!(h.can_undo() && !h.can_redo());
    let u = h.undo().unwrap();
    assert_eq!(u[0].at.row, 1, "undone last first");
    assert!(!h.can_undo() && h.can_redo());
    assert_eq!(h.redo().unwrap()[0].at.row, 0);
    h.undo();
    h.push(vec![c(2, "p", "q")]);
    assert!(!h.can_redo(), "a new step clears redo");
}

#[test]
fn history_drops_old_steps_over_the_limit() {
    let mut h = History::with_limit(200);
    for i in 0..10u32 {
        h.push(vec![CellChange {
            at: CellAt { row: i, field: 0 },
            before: vec![b'a'; 40].into(),
            after: vec![b'b'; 40].into(),
        }]);
    }
    assert!(h.dropped() > 0);
    let mut n = 0;
    while h.undo().is_some() {
        n += 1;
    }
    assert_eq!(n as u64 + h.dropped(), 10);
    // One step larger than the limit is still kept.
    let mut h = History::with_limit(10);
    h.push(vec![CellChange {
        at: CellAt { row: 0, field: 0 },
        before: vec![b'a'; 100].into(),
        after: Box::default(),
    }]);
    assert!(h.can_undo());
}

/// Values the property tests type: delimiters, quotes, line ends, Unicode, empty.
const VALUE: &str = "[a,\"\n\r é😀]{0,6}";

proptest::proptest! {
    /// Random edits, undos and redos against a `Vec<Vec<String>>` model.
    #[test]
    fn edits_undo_and_redo_match_the_model(
        ops in proptest::collection::vec((0u8..4, 0u32..4, 0usize..4, VALUE), 0..40)
    ) {
        let text = b"h1,h2,h3\n1,\"a,b\",x\n2,,\"q\"\"\"\n3,\"l\nm\",z\n4\n";
        let idx = index(text);
        let original: Vec<Vec<String>> =
            (0..4).map(|r| fields(&Rows::new(text, &idx, b','), r)).collect();
        let mut model = original.clone();
        let mut undo: Vec<Vec<Vec<String>>> = Vec::new();
        let mut redo: Vec<Vec<Vec<String>>> = Vec::new();
        let mut e = Edits::new();
        let mut h = History::default();
        let apply = |e: &mut Edits, ch: &[CellChange], after: bool| {
            for c in ch {
                let v = if after { &c.after } else { &c.before };
                let orig = Rows::new(text, &idx, b',').original(u64::from(c.at.row));
                e.set(orig, b',', c.at, v);
            }
        };
        for (kind, row, field, value) in ops {
            match kind {
                0 | 1 => {
                    let orig = Rows::new(text, &idx, b',').original(u64::from(row));
                    let at = CellAt { row, field };
                    let before = e.set(orig, b',', at, value.as_bytes());
                    let next = {
                        let mut m = model.clone();
                        let r = &mut m[row as usize];
                        if field >= r.len() && !value.is_empty() {
                            r.resize(field + 1, String::new());
                        }
                        if field < r.len() {
                            r[field].clone_from(&value);
                        }
                        m
                    };
                    if before.as_ref() != value.as_bytes() {
                        undo.push(model.clone());
                        redo.clear();
                    }
                    h.push(vec![CellChange { at, before, after: value.as_bytes().into() }]);
                    model = next;
                }
                2 => {
                    if let Some(ch) = h.undo() {
                        apply(&mut e, &ch, false);
                        redo.push(model.clone());
                        model = undo.pop().unwrap();
                    }
                }
                _ => {
                    if let Some(ch) = h.redo() {
                        apply(&mut e, &ch, true);
                        undo.push(model.clone());
                        model = redo.pop().unwrap();
                    }
                }
            }
            let rows = Rows::new(text, &idx, b',').with_edits(&e);
            for r in 0..4u64 {
                // A short row that got a field and then had it emptied again keeps its
                // length in the layer; compare without trailing empty fields.
                let trim = |mut v: Vec<String>| {
                    while v.len() > 1 && v.last().is_some_and(String::is_empty) { v.pop(); }
                    v
                };
                proptest::prop_assert_eq!(trim(fields(&rows, r)), trim(model[r as usize].clone()));
            }
        }
        while let Some(ch) = h.undo() {
            apply(&mut e, &ch, false);
        }
        proptest::prop_assert!(e.is_empty(), "undo of all returns the original");
    }
}
