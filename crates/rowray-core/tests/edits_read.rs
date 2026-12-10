//! Every reader sees edited values (step 20): search, sort, filter, totals, column kinds,
//! checks, copy, export and compare all read through the edit layer.

use std::fs;
use std::path::PathBuf;

use rowray_core::check::check_file;
use rowray_core::compare::{ColumnPlan, CompareKey, CompareOptions, Side, compare};
use rowray_core::edit::{CellAt, Edits, RowId, Rows};
use rowray_core::search::{Haystack, search};
use rowray_core::view::{
    Combine, Condition, Filter, FilterOp, RowFilter, SortAs, SortKey, build_view,
};
use rowray_core::{
    CancelToken, CellBlock, CopyFormat, CopyOptions, CsvSource, ExportOptions, Matcher,
    NumberFormat, OpenOptions, Progress, RowIndex, SearchMode, SearchQuery, compute_totals,
    copy_text, write_csv,
};

struct File {
    path: PathBuf,
    source: Option<CsvSource>,
    index: RowIndex,
}

impl File {
    fn new(text: &[u8]) -> Self {
        let path = std::env::temp_dir().join(format!(
            "rowray-edits-read-{}-{:?}.csv",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        fs::write(&path, text).unwrap();
        let s = CsvSource::open(
            &path,
            &OpenOptions::default(),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        let index = RowIndex::build(
            s.bytes(),
            &s.dialect(),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        File {
            path,
            source: Some(s),
            index,
        }
    }

    fn rows(&self) -> Rows<'_> {
        Rows::of(self.source.as_ref().unwrap(), &self.index)
    }
}

impl Drop for File {
    fn drop(&mut self) {
        self.source = None;
        let _ = fs::remove_file(&self.path);
    }
}

fn set(f: &File, e: &mut Edits, row: u32, field: usize, v: &str) {
    let at = CellAt {
        row: RowId::file(row),
        field,
    };
    e.set(&f.rows(), at, v.as_bytes());
}

const TEXT: &[u8] = b"id,name,amount\n1,anna,10\n2,bob,20\n3,carl,30\n";

fn edited(f: &File) -> Edits {
    let mut e = Edits::new();
    set(f, &mut e, 1, 1, "zed, the second"); // bob → zed…
    set(f, &mut e, 2, 2, "5"); // 30 → 5
    set(f, &mut e, 0, 1, " spaced ");
    e
}

#[test]
fn search_sort_filter_and_totals_see_edits() {
    let f = File::new(TEXT);
    let e = edited(&f);
    let rows = f.rows().with_edits(&e);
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
        search(
            &hay,
            &m,
            100,
            &CancelToken::new(),
            &Progress::default(),
            |b| hits.extend(b.hits),
        )
        .unwrap();
        hits.iter().map(|h| (h.row, h.field)).collect::<Vec<_>>()
    };
    assert_eq!(find("zed"), [(1, 1)]);
    assert!(find("bob").is_empty(), "the old value is gone");

    // Sort by amount, numbers: 5 (row 2), 10, 20.
    let sort = [SortKey {
        column: 2,
        descending: false,
        sort_as: SortAs::Number,
    }];
    let fmts = [NumberFormat::Dot; 3];
    let v = build_view(
        &hay,
        None,
        &sort,
        &fmts,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(v.rows(), [2, 0, 1]);
    // Filter name contains "zed".
    let filter = Filter {
        conditions: vec![Condition {
            column: 1,
            op: FilterOp::Contains,
            value: "zed".into(),
            value2: String::new(),
        }],
        combine: Combine::All,
        match_case: false,
        only: None,
    };
    let rf = RowFilter::new(&filter, &fmts).unwrap();
    let v = build_view(
        &hay,
        Some(&rf),
        &[],
        &fmts,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(v.rows(), [1]);

    let t = compute_totals(
        rows,
        &[CellBlock {
            rows: 0..3,
            fields: vec![2],
        }],
        &[],
        None,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(t.sum.to_string(), "35");
}

#[test]
fn checks_copy_export_and_compare_see_edits() {
    let f = File::new(TEXT);
    let e = edited(&f);
    let rows = f.rows().with_edits(&e);

    let check = check_file(
        &Haystack::of_rows(rows),
        false,
        &[],
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    let spaces = check
        .findings
        .iter()
        .find(|x| x.kind == rowray_core::check::FindingKind::Spaces)
        .map(|x| x.count);
    assert_eq!(spaces, Some(1), "the spaced value is found");
    assert_eq!(check.columns[2].max.as_deref(), Some(&b"20"[..]));

    let names = ["id".to_owned(), "name".to_owned(), "amount".to_owned()];
    let copied = copy_text(
        rows,
        None,
        &[CellBlock {
            rows: 1..3,
            fields: vec![1, 2],
        }],
        &CopyOptions {
            format: CopyFormat::Tsv,
            headers: false,
            order: &[],
            names: &names,
            limit: 1 << 20,
        },
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert!(
        copied.text.starts_with("zed, the second\t20"),
        "{:?}",
        copied.text
    );
    assert!(copied.text.contains("carl\t5"));

    let mut out = Vec::new();
    write_csv(
        rows,
        None,
        &ExportOptions::like(f.source.as_ref().unwrap()),
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "id,name,amount\n1, spaced ,10\n2,\"zed, the second\",20\n3,carl,5\n"
    );

    // The file against itself with edits: the three edited cells differ.
    let s = f.source.as_ref().unwrap();
    let plan = ColumnPlan::by_position(3, 3);
    let opts = CompareOptions::new(plan, CompareKey::Columns(vec![0]));
    let a = Side::new(s, &f.index);
    let b = Side {
        edits: &e,
        ..Side::new(s, &f.index)
    };
    let c = compare(a, b, &opts, &CancelToken::new(), &Progress::default()).unwrap();
    assert_eq!((c.counts.changed, c.counts.unchanged), (3, 0));
    assert_eq!(c.changed_per_pair, [0, 2, 1]);
}

#[test]
fn readers_see_added_renamed_and_deleted_columns() {
    let f = File::new(TEXT);
    let file = f.rows();
    let mut e = Edits::new();
    e.insert_columns(&file, 1, &[b"tag"]);
    set(&f, &mut e, 0, 1, "hello"); // logical column 1: the new one
    e.rename_column(&file, 2, b"person");
    set(&f, &mut e, 1, 3, "99"); // amount of bob, then the column goes
    e.delete_columns(&file, &[3]);
    assert_eq!(
        e.cell_count(),
        1,
        "a change in a deleted column isn't counted"
    );
    let rows = file.with_edits(&e);
    assert_eq!(rows.column_count(), 3);
    assert!(rows.is_changed(0, 1) && !rows.is_changed(0, 2));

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
        search(
            &hay,
            &m,
            100,
            &CancelToken::new(),
            &Progress::default(),
            |b| {
                hits.extend(b.hits);
            },
        )
        .unwrap();
        hits.iter().map(|h| (h.row, h.field)).collect::<Vec<_>>()
    };
    assert_eq!(find("hello"), [(0, 1)]);
    assert_eq!(find("carl"), [(2, 2)]);
    assert!(
        find("99").is_empty() && find("30").is_empty(),
        "deleted column not searched"
    );

    let filter = Filter {
        conditions: vec![Condition {
            column: 2,
            op: FilterOp::Contains,
            value: "bob".into(),
            value2: String::new(),
        }],
        combine: Combine::All,
        match_case: false,
        only: None,
    };
    let fmts = [NumberFormat::Dot; 3];
    let rf = RowFilter::new(&filter, &fmts).unwrap();
    let v = build_view(
        &hay,
        Some(&rf),
        &[],
        &fmts,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(v.rows(), [1]);

    let t = compute_totals(
        rows,
        &[CellBlock {
            rows: 0..3,
            fields: vec![0, 1],
        }],
        &[],
        None,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(
        t.sum.to_string(),
        "6",
        "ids 1+2+3; the new column has one text value"
    );

    let mut out = Vec::new();
    write_csv(
        rows,
        None,
        &ExportOptions::like(f.source.as_ref().unwrap()),
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "id,tag,person\n1,hello,anna\n2,,bob\n3,,carl\n"
    );
    assert_eq!(
        rowray_core::compare::column_names_of(&rows),
        ["id", "tag", "person"]
    );
    let check = check_file(&hay, false, &[], &CancelToken::new(), &Progress::default()).unwrap();
    assert_eq!(check.columns.len(), 3);
}
