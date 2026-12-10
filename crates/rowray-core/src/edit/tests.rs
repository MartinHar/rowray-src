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
    let file = Rows::new(text, idx, b',');
    let at = CellAt {
        row: RowId::file(row),
        field,
    };
    let before = edits.set(&file, at, v.as_bytes());
    String::from_utf8(before.into_vec()).unwrap()
}

fn at(row: u32, field: usize) -> CellAt {
    CellAt {
        row: RowId::file(row),
        field,
    }
}

#[test]
fn set_reads_back_and_quotes_least() {
    let text = b"id,name,note\n1,\"Doe, J\",x\n2,b,\"two\nlines\"\n";
    let idx = index(text);
    let mut e = Edits::new();
    assert!(e.is_empty());
    assert_eq!(set(&mut e, text, &idx, 0, 2, "say \"hi\""), "x");
    assert_eq!(e.cell_count(), 1);
    assert!(e.is_changed(at(0, 2)) && !e.is_changed(at(0, 1)) && !e.is_changed(at(1, 2)));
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
        at: at(row, 0),
        before: before.as_bytes().into(),
        after: after.as_bytes().into(),
    };
    h.push(Step::cells(vec![c(0, "a", "b"), c(1, "x", "y")]));
    h.push(Step::cells(vec![c(0, "b", "b")])); // no change: no step
    assert!(h.can_undo() && !h.can_redo());
    assert_eq!(h.undo().unwrap().cells.len(), 2);
    assert!(!h.can_undo() && h.can_redo());
    assert_eq!(h.redo().unwrap().cells[0].at, at(0, 0));
    h.undo();
    h.push(Step::cells(vec![c(2, "p", "q")]));
    assert!(!h.can_redo(), "a new step clears redo");
}

#[test]
fn history_drops_old_steps_over_the_limit() {
    let mut h = History::with_limit(200);
    for i in 0..10u32 {
        h.push(Step::cells(vec![CellChange {
            at: at(i, 0),
            before: vec![b'a'; 40].into(),
            after: vec![b'b'; 40].into(),
        }]));
    }
    assert!(h.dropped() > 0);
    let mut n = 0;
    while h.undo().is_some() {
        n += 1;
    }
    assert_eq!(n as u64 + h.dropped(), 10);
    // One step larger than the limit is still kept.
    let mut h = History::with_limit(10);
    h.push(Step::cells(vec![CellChange {
        at: at(0, 0),
        before: vec![b'a'; 100].into(),
        after: Box::default(),
    }]));
    assert!(h.can_undo());
}

#[test]
fn rows_insert_delete_and_undo() {
    let text = b"a,b\n1,2\n3,4\n5,6\n";
    let idx = index(text);
    let file = Rows::new(text, &idx, b',');
    let mut e = Edits::new();
    let n = idx.row_count();
    let added = e.insert_rows(n, 1, vec![empty_line(2, b',')]);
    assert!(!e.is_empty());
    assert_eq!((e.rows_added(), e.rows_deleted()), (1, 0));
    let rows = file.with_edits(&e);
    assert_eq!(rows.row_count(), 4);
    assert_eq!(fields(&rows, 1), ["", ""]);
    assert_eq!(fields(&rows, 2), ["3", "4"]);
    assert_eq!(rows.source_row(2), Some(1));
    assert_eq!(rows.source_row(1), None);
    // Type into the new row; delete a file row with a change.
    let new = rows.id(1).unwrap();
    e.set(&file, CellAt { row: new, field: 0 }, b"n");
    e.set(&file, at(2, 1), b"X");
    assert_eq!(e.cell_count(), 2);
    let deleted = e.delete_rows(n, &[3, 3, 99]);
    assert_eq!(deleted.removed, vec![(3, RowId::file(2))]);
    assert_eq!(e.cell_count(), 1, "a deleted row's changes don't count");
    let rows = file.with_edits(&e);
    assert_eq!(rows.row_count(), 3);
    assert_eq!(fields(&rows, 1), ["n", ""]);
    assert_eq!(rows.position_of(RowId::file(2)), None);
    assert_eq!(deleted.map_row(2), Some(2));
    assert_eq!(deleted.map_row(3), None);
    // Back: the row and its change return; then the added row goes.
    let step = |rows| Step {
        rows: Some(rows),
        ..Step::default()
    };
    e.apply(&file, &step(deleted), false);
    assert_eq!(e.cell_count(), 2);
    assert_eq!(fields(&file.with_edits(&e), 3), ["5", "X"]);
    e.set(&file, CellAt { row: new, field: 0 }, b"");
    e.set(&file, at(2, 1), b"6");
    e.apply(&file, &step(added), false);
    assert!(
        e.is_empty(),
        "the order list goes when rows are the file's again"
    );
    assert!(e.order().is_none());
}

#[test]
fn map_row_follows_adds_and_deletes() {
    let ch = RowsChange {
        removed: vec![(1, RowId::file(1)), (4, RowId::file(4))],
        added: vec![(0, RowId::added(0)), (3, RowId::added(1))],
    };
    // Before: 0 1 2 3 4 5 → kept 0 2 3 5 → after: A 0 2 B 3 5
    let after: Vec<Option<u64>> = (0..6).map(|r| ch.map_row(r)).collect();
    assert_eq!(after, [Some(1), None, Some(2), Some(4), None, Some(5)]);
}

/// Values the property tests type: delimiters, quotes, line ends, Unicode, empty.
const VALUE: &str = "[a,\"\n\r é😀]{0,6}";

/// A row as the model holds it, compared without trailing empty fields (a short row that
/// got a field and had it emptied again keeps its length in the layer).
fn trim(mut v: Vec<String>) -> Vec<String> {
    while v.len() > 1 && v.last().is_some_and(String::is_empty) {
        v.pop();
    }
    v
}

/// The model: rows, header and column count (`None` before a column change: the rows keep
/// their own lengths).
#[derive(Clone)]
struct Model {
    rows: Vec<Vec<String>>,
    header: Vec<String>,
    width: Option<usize>,
}

impl Model {
    /// Columns a cell can be set in.
    fn columns(&self) -> usize {
        self.width.unwrap_or(3)
    }

    /// Starts the column layer: every row gets the full column count.
    fn widen(&mut self) -> usize {
        let w = self.columns();
        for r in &mut self.rows {
            r.resize(w.max(r.len()), String::new());
        }
        self.width = Some(w);
        w
    }

    fn set(&mut self, row: usize, field: usize, value: &str) {
        let r = &mut self.rows[row];
        if field >= r.len() && !value.is_empty() {
            r.resize(field + 1, String::new());
        }
        if field < r.len() {
            r[field] = value.to_owned();
        }
    }
}

fn header(rows: &Rows<'_>) -> Vec<String> {
    let mut r = Record::default();
    rows.read_header(&mut FieldParser::new(b','), &mut r);
    r.iter()
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect()
}

proptest::proptest! {
    /// Random cell edits, row inserts, duplicates and deletes, block sets (paste, fill),
    /// replace-all, column inserts, deletes, renames and reorders, undos and redos against
    /// a `Vec<Vec<String>>` model.
    #[test]
    fn edits_undo_and_redo_match_the_model(
        ops in proptest::collection::vec((0u8..13, 0u64..6, 0usize..4, VALUE), 0..50)
    ) {
        let text = b"h1,h2,h3\n1,\"a,b\",x\n2,,\"q\"\"\"\n3,\"l\nm\",z\n4\n";
        let idx = index(text);
        let file = Rows::new(text, &idx, b',');
        let n = idx.row_count();
        let mut model = Model {
            rows: (0..n).map(|r| fields(&file, r)).collect(),
            header: header(&file),
            width: None,
        };
        let mut undo: Vec<Model> = Vec::new();
        let mut redo: Vec<Model> = Vec::new();
        let mut e = Edits::new();
        let mut h = History::default();
        for (kind, row, field, value) in ops {
            let len = model.rows.len() as u64;
            let field = field % model.columns();
            let was = model.clone();
            let step = match kind {
                0 | 1 if row < len => {
                    let id = file.with_edits(&e).id(row).unwrap();
                    let at = CellAt { row: id, field };
                    let before = e.set(&file, at, value.as_bytes());
                    model.set(row as usize, field, &value);
                    (before.as_ref() != value.as_bytes()).then(|| {
                        Step::cells(vec![CellChange { at, before, after: value.as_bytes().into() }])
                    })
                }
                2 => {
                    let at = row.min(len);
                    let ch = e.insert_rows(n, at, vec![empty_line(3, b',')]);
                    model.rows.insert(at as usize, vec![String::new(); model.columns()]);
                    Some(Step { rows: Some(ch), ..Step::default() })
                }
                3 if row < len => {
                    let line: Box<[u8]> = file.with_edits(&e).raw(row).into();
                    let line = if line.ends_with(b"\n") { line[..line.len() - 1].into() } else { line };
                    let ch = e.insert_rows(n, row + 1, vec![line]);
                    model.rows.insert(row as usize + 1, model.rows[row as usize].clone());
                    Some(Step { rows: Some(ch), ..Step::default() })
                }
                4 if row < len => {
                    let mut del = vec![row];
                    if field.is_multiple_of(2) && row + 2 < len { del.push(row + 2); }
                    let ch = e.delete_rows(n, &del);
                    for &d in del.iter().rev() { model.rows.remove(d as usize); }
                    Some(Step { rows: Some(ch), ..Step::default() })
                }
                7 if row < len => {
                    // A block: the same value in up to 3 rows of one column (paste, fill).
                    let end = (row + 3).min(len);
                    let cells: Vec<CellSet> = (row..end)
                        .map(|r| (r, field, value.as_bytes().into()))
                        .collect();
                    let changes = e
                        .set_cells(&file, &cells, &CancelToken::new(), &Progress::default())
                        .unwrap();
                    for r in row as usize..end as usize {
                        model.set(r, field, &value);
                    }
                    (!changes.is_empty()).then(|| Step::cells(changes))
                }
                8 => {
                    // Replace every "a" by the value, all columns, as the app does.
                    let m = crate::search::Matcher::new(&crate::search::SearchQuery {
                        text: "a".into(),
                        mode: crate::search::SearchMode::Plain,
                        match_case: true,
                        whole_word: false,
                        column: None,
                    })
                    .unwrap();
                    let hay = crate::search::Haystack::of_rows(file.with_edits(&e));
                    let plan = plan_replace(
                        &hay, &m, value.as_bytes(), false, usize::MAX,
                        &CancelToken::new(), &Progress::default(),
                    )
                    .unwrap();
                    let cells: Vec<CellSet> =
                        plan.cells.into_iter().map(|c| (c.row, c.field, c.after)).collect();
                    let changes = e
                        .set_cells(&file, &cells, &CancelToken::new(), &Progress::default())
                        .unwrap();
                    for r in &mut model.rows {
                        for f in r.iter_mut() {
                            *f = f.replace('a', &value);
                        }
                    }
                    (!changes.is_empty()).then(|| Step::cells(changes))
                }
                9 => {
                    // A new column, named `value`, before column `field` (or at the end).
                    let w = model.widen();
                    let at = (row as usize) % (w + 1);
                    let ch = e.insert_columns(&file, at, &[value.as_bytes()]);
                    for r in &mut model.rows {
                        r.insert(at, String::new());
                    }
                    model.header.insert(at, value.clone());
                    model.width = Some(w + 1);
                    Some(Step::columns(ch))
                }
                10 => {
                    let w = model.widen();
                    let ch = e.delete_columns(&file, &[field]);
                    if w > 1 {
                        for r in &mut model.rows {
                            r.remove(field);
                        }
                        model.header.remove(field);
                        model.width = Some(w - 1);
                    }
                    Some(Step::columns(ch))
                }
                11 => {
                    model.widen();
                    let ch = e.rename_column(&file, field, value.as_bytes());
                    model.header[field].clone_from(&value);
                    Some(Step::columns(ch))
                }
                12 => {
                    // Save the column order: last column first.
                    let w = model.widen();
                    let order: Vec<usize> = std::iter::once(w - 1).chain(0..w - 1).collect();
                    let ch = e.reorder_columns(&file, &order);
                    for r in &mut model.rows {
                        r.rotate_right(1);
                    }
                    model.header.rotate_right(1);
                    Some(Step::columns(ch))
                }
                5 => {
                    if let Some(st) = h.undo() {
                        e.apply(&file, st, false);
                        redo.push(model.clone());
                        model = undo.pop().unwrap();
                    }
                    None
                }
                6 => {
                    if let Some(st) = h.redo() {
                        e.apply(&file, st, true);
                        undo.push(model.clone());
                        model = redo.pop().unwrap();
                    }
                    None
                }
                _ => None,
            };
            if let Some(st) = step.filter(|st| !st.is_empty()) {
                undo.push(was);
                redo.clear();
                h.push(st);
            } else if kind != 5 && kind != 6 {
                // Nothing changed in the layer, so nothing in the model either.
                model = was;
            }
            let rows = file.with_edits(&e);
            proptest::prop_assert_eq!(rows.row_count(), model.rows.len() as u64);
            for r in 0..model.rows.len() as u64 {
                proptest::prop_assert_eq!(trim(fields(&rows, r)), trim(model.rows[r as usize].clone()));
            }
            proptest::prop_assert_eq!(trim(header(&rows)), trim(model.header.clone()));
            // Review lists exactly the cells whose value differs from the row's own (the
            // file's, or an added row's start), and every added and deleted row.
            let items = review(&rows, &CancelToken::new()).unwrap();
            let listed: Vec<(u64, usize)> = items
                .iter()
                .filter_map(|i| match *i {
                    ReviewItem::Cell(r, c) => Some((r, c)),
                    _ => None,
                })
                .collect();
            let (mut p, mut rec) = (FieldParser::new(b','), Record::default());
            let mut differ = Vec::new();
            for r in 0..rows.row_count() {
                for c in 0..rows.column_count() {
                    let (before, _) = cell_values(&rows, r, c, &mut p, &mut rec);
                    let now = fields(&rows, r).get(c).cloned().unwrap_or_default();
                    if before != now.as_bytes() {
                        differ.push((r, c));
                    }
                }
            }
            proptest::prop_assert_eq!(listed, differ);
            let added = items.iter().filter(|i| matches!(i, ReviewItem::RowAdded(_))).count();
            let deleted = items.iter().filter(|i| matches!(i, ReviewItem::RowDeleted(_))).count();
            proptest::prop_assert_eq!(added as u64, e.rows_added());
            proptest::prop_assert_eq!(deleted as u64, e.rows_deleted());
            proptest::prop_assert_eq!(
                e.rows_added() as i64 - e.rows_deleted() as i64,
                model.rows.len() as i64 - n as i64
            );
        }
        // Saved and read back: the model's rows and header.
        let mut out = Vec::new();
        crate::save::write_rows(
            file.with_edits(&e),
            crate::save::SaveFormat::utf8(false),
            &mut out,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        let back_idx = index(&out);
        let back = Rows::new(&out, &back_idx, b',');
        proptest::prop_assert_eq!(back.row_count(), model.rows.len() as u64);
        for r in 0..model.rows.len() as u64 {
            proptest::prop_assert_eq!(trim(fields(&back, r)), trim(model.rows[r as usize].clone()));
        }
        proptest::prop_assert_eq!(trim(header(&back)), trim(model.header.clone()));
        while let Some(st) = h.undo() {
            e.apply(&file, st, false);
        }
        proptest::prop_assert!(e.is_empty(), "undo of all returns the original");
    }
}
