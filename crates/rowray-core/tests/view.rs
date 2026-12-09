//! Row views (step 09): filter and sort against a slow reference (`csv` crate + `Vec`
//! sort), totals and search through a view, cancel, and the 1 GB reference file.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime};

use proptest::prelude::*;
use rowray_core::search::{Haystack, MAX_KEPT, Matcher, SearchMode, SearchQuery, search};
use rowray_core::view::{
    Combine, Condition, Filter, FilterCounts, FilterOp, RowFilter, RowView, SortAs, SortKey,
    build_view, read_iso_date,
};
use rowray_core::{
    CancelToken, CellBlock, CsvSource, Dialect, Error, LineEnding, NumberFormat, OpenOptions,
    Progress, Reading, RowIndex, compute_totals, read_number,
};
use rust_decimal::Decimal;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-view-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: &Path, temp: &Path) -> (CsvSource, RowIndex) {
    let opts = OpenOptions {
        temp_dir: Some(temp.to_path_buf()),
        ..OpenOptions::default()
    };
    let source = CsvSource::open(path, &opts, &CancelToken::new(), &Progress::default()).unwrap();
    let index = RowIndex::build(
        source.bytes(),
        &source.dialect(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    (source, index)
}

fn view_of(
    hay: &Haystack<'_>,
    filter: Option<&Filter>,
    sort: &[SortKey],
    formats: &[NumberFormat],
) -> RowView {
    let rf = filter.map(|f| RowFilter::new(f, formats).unwrap());
    build_view(
        hay,
        rf.as_ref(),
        sort,
        formats,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap()
}

fn cond(column: usize, op: FilterOp, value: &str) -> Condition {
    Condition {
        column,
        op,
        value: value.to_owned(),
        value2: String::new(),
    }
}

// --- Slow reference ----------------------------------------------------------------------

fn oracle_records(text: &[u8]) -> Vec<Vec<Vec<u8>>> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(text);
    rdr.byte_records()
        .map(|r| r.unwrap().iter().map(<[u8]>::to_vec).collect())
        .collect()
}

fn number(cell: &[u8]) -> Option<Decimal> {
    match read_number(cell, NumberFormat::Dot) {
        Reading::Number(n) => Some(n.value),
        _ => None,
    }
}

fn lower(b: &[u8]) -> String {
    String::from_utf8_lossy(b).to_lowercase()
}

/// One condition, the plain way; counts cells it couldn't test as asked.
fn naive_cond(c: &Condition, case: bool, row: &[Vec<u8>], counts: &mut FilterCounts) -> bool {
    let Some(cell) = row.get(c.column) else {
        counts.missing += 1;
        return c.op == FilterOp::Empty;
    };
    let fold = |b: &[u8]| {
        if case {
            String::from_utf8_lossy(b).into_owned()
        } else {
            lower(b)
        }
    };
    let (cell_t, value_t) = (fold(cell), fold(c.value.as_bytes()));
    let num = |counts: &mut FilterCounts| {
        let n = number(cell);
        if n.is_none() && !cell.is_empty() {
            counts.not_numbers += 1;
        }
        n
    };
    let v = |s: &str| Decimal::from_str(s).unwrap();
    match c.op {
        FilterOp::Contains => cell_t.contains(&value_t),
        FilterOp::NotContains => !cell_t.contains(&value_t),
        FilterOp::Equals => cell_t == value_t,
        FilterOp::NotEquals => cell_t != value_t,
        FilterOp::Empty => cell.is_empty(),
        FilterOp::NotEmpty => !cell.is_empty(),
        FilterOp::AtLeast => num(counts).is_some_and(|n| n >= v(&c.value)),
        FilterOp::AtMost => num(counts).is_some_and(|n| n <= v(&c.value)),
        FilterOp::Between => {
            let (a, b) = (v(&c.value), v(&c.value2));
            num(counts).is_some_and(|n| n >= a.min(b) && n <= a.max(b))
        }
        FilterOp::Regex => unreachable!("not generated"),
    }
}

/// Sort class and value of a cell, the plain way: 0 typed, 1 text, 2 empty.
fn naive_key(cell: Option<&Vec<u8>>, kind: SortAs) -> (u8, Option<Decimal>, Option<(i64, u32)>) {
    let Some(cell) = cell.filter(|c| !c.is_empty()) else {
        return (2, None, None);
    };
    match kind {
        SortAs::Number => number(cell).map_or((1, None, None), |n| (0, Some(n), None)),
        SortAs::Date => {
            read_iso_date(cell).map_or((1, None, None), |d| (0, None, Some((d.secs, d.nanos))))
        }
        _ => (1, None, None),
    }
}

fn naive_text(a: &[u8], b: &[u8]) -> Ordering {
    let la: Vec<u8> = a.iter().map(|c| c.to_ascii_lowercase()).collect();
    let lb: Vec<u8> = b.iter().map(|c| c.to_ascii_lowercase()).collect();
    la.cmp(&lb).then(a.cmp(b))
}

fn naive_view(
    records: &[Vec<Vec<u8>>],
    filter: Option<&Filter>,
    sort: &[(SortKey, SortAs)],
) -> (Vec<u32>, FilterCounts) {
    let mut counts = FilterCounts::default();
    let mut rows: Vec<u32> = (0..records.len() as u32)
        .filter(|&r| {
            let Some(f) = filter.filter(|f| !f.conditions.is_empty()) else {
                return true;
            };
            let oks: Vec<bool> = f
                .conditions
                .iter()
                .map(|c| naive_cond(c, f.match_case, &records[r as usize], &mut counts))
                .collect();
            match f.combine {
                Combine::All => oks.iter().all(|&o| o),
                Combine::Any => oks.iter().any(|&o| o),
            }
        })
        .collect();
    rows.sort_by(|&a, &b| {
        for (k, kind) in sort {
            let (ca, cb) = (
                records[a as usize].get(k.column),
                records[b as usize].get(k.column),
            );
            let (ka, kb) = (naive_key(ca, *kind), naive_key(cb, *kind));
            let mut o = ka.0.cmp(&kb.0);
            if o == Ordering::Equal && ka.0 != 2 {
                o = if ka.0 == 0 {
                    ka.1.cmp(&kb.1).then(ka.2.cmp(&kb.2))
                } else {
                    naive_text(ca.unwrap(), cb.unwrap())
                };
                if k.descending {
                    o = o.reverse();
                }
            }
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    });
    (rows, counts)
}

// --- Random files, filters and sorts -------------------------------------------------------

const CELLS: &[&str] = &[
    "",
    "1",
    "-2.5",
    "10",
    "10.0",
    "$3",
    "007",
    "abc",
    "Abc",
    "ab",
    "é",
    "É",
    "x,y",
    "q\"z",
    "2024-01-02",
    "2023-12-31T23:00:00-02:00",
    "2024-01-01T01:00Z",
    "n/a",
    " 2 ",
];

fn quote(cell: &str) -> String {
    if cell.contains([',', '"', '\n']) {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

fn csv_file() -> impl Strategy<Value = String> {
    let row = prop::collection::vec(prop::sample::select(CELLS), 2..=4);
    prop::collection::vec(row, 0..40).prop_map(|rows| {
        let mut s = String::from("a,b,c\n");
        for r in rows {
            let line: Vec<String> = r.iter().map(|c| quote(c)).collect();
            s.push_str(&line.join(","));
            s.push('\n');
        }
        s
    })
}

fn condition() -> impl Strategy<Value = Condition> {
    let text_ops = prop::sample::select(vec![
        FilterOp::Contains,
        FilterOp::NotContains,
        FilterOp::Equals,
        FilterOp::NotEquals,
        FilterOp::Empty,
        FilterOp::NotEmpty,
    ]);
    let num_ops =
        prop::sample::select(vec![FilterOp::AtLeast, FilterOp::AtMost, FilterOp::Between]);
    prop_oneof![
        (
            0usize..4,
            text_ops,
            prop::sample::select(&["a", "AB", "é", ",", "\"", "1"][..])
        )
            .prop_map(|(column, op, v)| cond(column, op, v)),
        (
            0usize..4,
            num_ops,
            prop::sample::select(&["0", "2.5", "-1", "10"][..]),
            prop::sample::select(&["3", "-3", "10.00"][..])
        )
            .prop_map(|(column, op, v, v2)| Condition {
                value2: v2.to_owned(),
                ..cond(column, op, v)
            }),
    ]
}

fn sort_key() -> impl Strategy<Value = SortKey> {
    (
        0usize..4,
        any::<bool>(),
        prop::sample::select(SortAs::ALL.to_vec()),
    )
        .prop_map(|(column, descending, sort_as)| SortKey {
            column,
            descending,
            sort_as,
        })
}

fn index_of(text: &[u8]) -> RowIndex {
    let d = Dialect {
        delimiter: b',',
        has_header: true,
        line_ending: Some(LineEnding::Lf),
    };
    RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn view_equals_the_slow_reference(
        text in csv_file(),
        conds in prop::collection::vec(condition(), 0..3),
        any_of in any::<bool>(),
        case in any::<bool>(),
        sort in prop::collection::vec(sort_key(), 0..3),
    ) {
        let index = index_of(text.as_bytes());
        let hay = Haystack {
            text: text.as_bytes(),
            delimiter: b',',
            index: &index,
            rows: None,
            edits: &rowray_core::edit::NO_EDITS,
        };
        let filter = Filter {
            conditions: conds,
            combine: if any_of { Combine::Any } else { Combine::All },
            match_case: case,
            only: None,
        };
        let view = view_of(&hay, Some(&filter), &sort, &[]);
        // The kinds Auto picked are checked in unit tests; the reference uses them.
        let kinds: Vec<(SortKey, SortAs)> =
            sort.iter().zip(&view.sort).map(|(k, i)| (*k, i.kind)).collect();
        prop_assert!(view.sort.iter().all(|i| i.kind != SortAs::Auto));
        let records = oracle_records(text.as_bytes());
        let (want, counts) = naive_view(&records, Some(&filter), &kinds);
        prop_assert_eq!(view.rows(), &want[..]);
        prop_assert_eq!(view.filter_counts, counts);
        prop_assert_eq!(view.total_rows(), records.len() as u64);
        for (p, &r) in view.rows().iter().enumerate() {
            prop_assert_eq!(view.position_of(u64::from(r)), Some(p as u64));
        }
    }
}

// --- Fixture checks --------------------------------------------------------------------------

/// The transactions columns used here.
const SYMBOL: usize = 5;
const AMOUNT: usize = 9;
const SETTLE_TIME: usize = 4;

#[test]
fn filtered_totals_sorted_amounts_and_search_in_a_view() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    let m =
        gen_fixtures::transactions::generate(&path, 4 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    assert_eq!(m.columns[SYMBOL], "symbol");
    assert_eq!(m.columns[AMOUNT], "amount");
    assert_eq!(m.columns[SETTLE_TIME], "settle_time");
    let (source, index) = open(&path, &dir.0);
    let hay = Haystack::of(&source, &index);
    let records = oracle_records(source.bytes());
    let symbol = String::from_utf8(records[0][SYMBOL].clone()).unwrap();

    // Filter one symbol, sort by amount (largest first).
    let filter = Filter {
        conditions: vec![cond(SYMBOL, FilterOp::Equals, &symbol)],
        match_case: true,
        ..Filter::default()
    };
    let sort = [SortKey {
        column: AMOUNT,
        descending: true,
        sort_as: SortAs::Auto,
    }];
    let view = view_of(&hay, Some(&filter), &sort, &[]);
    assert!(view.is_filtered() && view.is_sorted());
    assert_eq!(view.sort[0].kind, SortAs::Number);
    let mine: Vec<usize> = (0..records.len())
        .filter(|&r| records[r][SYMBOL] == symbol.as_bytes())
        .collect();
    assert_eq!(view.len(), mine.len() as u64);
    assert!(view.len() > 100);
    // Decimal order, ties in file order.
    let amounts: Vec<(Decimal, u32)> = view
        .rows()
        .iter()
        .map(|&r| (number(&records[r as usize][AMOUNT]).unwrap(), r))
        .collect();
    for w in amounts.windows(2) {
        assert!(
            w[0].0 > w[1].0 || (w[0].0 == w[1].0 && w[0].1 < w[1].1),
            "{w:?}"
        );
    }

    // Totals of the whole amount column of the view = the sum of the symbol's amounts.
    let want: Decimal = mine
        .iter()
        .map(|&r| number(&records[r][AMOUNT]).unwrap())
        .sum();
    let block = CellBlock {
        rows: 0..view.len(),
        fields: vec![AMOUNT],
    };
    let t = compute_totals(
        rowray_core::Rows::of(&source, &index),
        &[block],
        &[],
        Some(view.rows()),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(t.sum, want);
    assert_eq!(t.numeric, mine.len() as u64);
    // The first 10 rows shown: their amounts are the 10 largest.
    let t10 = compute_totals(
        rowray_core::Rows::of(&source, &index),
        &[CellBlock {
            rows: 0..10,
            fields: vec![AMOUNT],
        }],
        &[],
        Some(view.rows()),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(t10.max, Some(amounts[0].0));
    assert_eq!(t10.min, Some(amounts[9].0));

    // Search in the view: positions in view order; the count is the rows' count.
    let q = SearchQuery {
        text: "needle_common".into(),
        mode: SearchMode::Plain,
        match_case: false,
        whole_word: false,
        column: None,
    };
    let want = view
        .rows()
        .iter()
        .flat_map(|&r| records[r as usize].iter())
        .filter(|c| lower(c).contains("needle_common"))
        .count() as u64;
    let mut hits = Vec::new();
    let s = search(
        &hay.with_rows(Some(view.rows())),
        &Matcher::new(&q).unwrap(),
        MAX_KEPT,
        &CancelToken::new(),
        &Progress::default(),
        |b| hits.extend(b.hits),
    )
    .unwrap();
    assert_eq!(s.count, want);
    assert!(hits.windows(2).all(|w| w[0] < w[1]), "view order");
    for h in &hits {
        let r = view.row(h.row).unwrap() as usize;
        assert!(lower(&records[r][h.field]).contains("needle_common"));
    }

    // Sorting by date and time (with offsets): never decreasing in UTC.
    let by_time = view_of(
        &hay,
        None,
        &[SortKey {
            column: SETTLE_TIME,
            descending: false,
            sort_as: SortAs::Auto,
        }],
        &[],
    );
    assert_eq!(by_time.sort[0].kind, SortAs::Date);
    assert_eq!(by_time.sort[0].others, 0);
    let times: Vec<_> = by_time
        .rows()
        .iter()
        .map(|&r| read_iso_date(&records[r as usize][SETTLE_TIME]).unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn cancel_stops_the_view() {
    let dir = TempDir::new("cancel");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 1 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let (source, index) = open(&path, &dir.0);
    let cancel = CancelToken::new();
    cancel.cancel();
    let sort = [SortKey {
        column: AMOUNT,
        descending: false,
        sort_as: SortAs::Number,
    }];
    let r = build_view(
        &Haystack::of(&source, &index),
        None,
        &sort,
        &[],
        &cancel,
        &Progress::default(),
    );
    assert!(matches!(r, Err(Error::Cancelled)));
}

/// Sort and filter of the 1 GB reference file. Run with
/// `cargo test --release -p rowray-core --test view -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_sort_and_filter() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let (source, index) = open(&root.join("transactions_1g.csv"), &std::env::temp_dir());
    let hay = Haystack::of(&source, &index);
    let timed = |what: &str, filter: Option<&Filter>, sort: &[SortKey]| {
        let t0 = Instant::now();
        let v = view_of(&hay, filter, sort, &[]);
        let took = t0.elapsed();
        println!("{what}: {} rows in {took:?}", v.len());
        assert!(took < Duration::from_secs(5), "{what}: {took:?}");
        v
    };
    let key = |column, descending| SortKey {
        column,
        descending,
        sort_as: SortAs::Auto,
    };
    let v = timed("sort amount", None, &[key(AMOUNT, false)]);
    assert_eq!(v.len(), index.row_count());
    assert_eq!(v.sort[0].kind, SortAs::Number);
    timed("sort amount desc", None, &[key(AMOUNT, true)]);
    timed("sort symbol", None, &[key(SYMBOL, false)]);
    timed("sort settle_time", None, &[key(SETTLE_TIME, false)]);
    timed(
        "sort symbol, amount",
        None,
        &[key(SYMBOL, false), key(AMOUNT, true)],
    );
    let f = Filter {
        conditions: vec![cond(SYMBOL, FilterOp::Equals, "AAPL")],
        ..Filter::default()
    };
    timed("filter AAPL", Some(&f), &[]);
    timed("filter AAPL, sort amount", Some(&f), &[key(AMOUNT, true)]);
    let f = Filter {
        conditions: vec![Condition {
            value2: "1000".into(),
            ..cond(AMOUNT, FilterOp::Between, "100")
        }],
        ..Filter::default()
    };
    timed("filter amount 100..1000", Some(&f), &[]);
}
