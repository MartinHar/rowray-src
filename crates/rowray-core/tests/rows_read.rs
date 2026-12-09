//! Every reader sees rows added and deleted (step 21) at their new positions: search,
//! sort, filter, totals, the file check, copy and export.

use rowray_core::check::{FindingKind, check_file};
use rowray_core::edit::{CellAt, Edits, Rows, empty_line};
use rowray_core::search::{Haystack, search};
use rowray_core::view::{SortAs, SortKey, build_view};
use rowray_core::{
    CancelToken, CellBlock, Dialect, ExportOptions, LineEnding, Matcher, NumberFormat, Progress,
    RowIndex, SearchMode, SearchQuery, compute_totals, write_csv,
};

/// Row 1 ("2,bob,20,extra") has too many fields.
const TEXT: &[u8] = b"id,name,amount\n1,anna,10\n2,bob,20,extra\n3,carl,30\n";

fn index() -> RowIndex {
    let d = Dialect {
        delimiter: b',',
        has_header: true,
        line_ending: None,
    };
    RowIndex::build(TEXT, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

/// Adds "9,zoe,5" at the top and deletes anna: zoe, bob (broken), carl.
fn edited(file: &Rows<'_>) -> Edits {
    let mut e = Edits::new();
    let n = file.row_count();
    e.insert_rows(n, 0, vec![empty_line(3, b',')]);
    let id = file.with_edits(&e).id(0).unwrap();
    for (field, v) in ["9", "zoe", "5"].iter().enumerate() {
        e.set(file, CellAt { row: id, field }, v.as_bytes());
    }
    e.delete_rows(n, &[1]);
    e
}

#[test]
fn readers_see_rows_at_their_new_positions() {
    let idx = index();
    let file = Rows::new(TEXT, &idx, b',');
    let e = edited(&file);
    let rows = file.with_edits(&e);
    assert_eq!(rows.row_count(), 3);
    let hay = Haystack::of_rows(rows);

    let find = |text: &str| {
        let m = Matcher::new(&SearchQuery {
            text: text.into(),
            mode: SearchMode::Plain,
            match_case: false,
            whole_word: false,
            column: None,
        })
        .unwrap();
        let mut hits = Vec::new();
        let (c, p) = (CancelToken::new(), Progress::default());
        search(&hay, &m, 100, &c, &p, |b| hits.extend(b.hits)).unwrap();
        hits.iter().map(|h| h.row).collect::<Vec<_>>()
    };
    assert_eq!(find("zoe"), [0]);
    assert_eq!(find("carl"), [2]);
    assert!(find("anna").is_empty(), "the deleted row is gone");

    let sort = [SortKey {
        column: 2,
        descending: false,
        sort_as: SortAs::Number,
    }];
    let fmts = [NumberFormat::Dot; 3];
    let (c, p) = (CancelToken::new(), Progress::default());
    let v = build_view(&hay, None, &sort, &fmts, &c, &p).unwrap();
    assert_eq!(v.rows(), [0, 1, 2], "5, 20, 30");
    assert_eq!(v.broken_positions(), [1], "bob's row, now at position 1");

    let blocks = [CellBlock {
        rows: 0..3,
        fields: vec![2],
    }];
    let t = compute_totals(rows, &blocks, &[], None, &c, &p).unwrap();
    assert_eq!(t.sum.to_string(), "55");

    let check = check_file(&hay, false, &[], &c, &p).unwrap();
    assert_eq!(check.rows, 3);
    let broken = check
        .findings
        .iter()
        .find(|f| matches!(f.kind, FindingKind::FieldCount { .. }))
        .unwrap();
    assert_eq!(&broken.rows[..], [1]);

    let mut out = Vec::new();
    let opts = ExportOptions {
        fields: None,
        protect_formulas: false,
        delimiter: b',',
        line_ending: LineEnding::Lf,
        bom: false,
    };
    write_csv(rows, None, &opts, &mut out, &c, &p).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "id,name,amount\n9,zoe,5\n2,bob,20,extra\n3,carl,30\n"
    );
}
