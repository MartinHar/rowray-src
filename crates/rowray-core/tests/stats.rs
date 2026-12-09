//! Totals of selected cells (step 07) against the fixture manifests, a naive reference
//! implementation, and the 1 GB reference file.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime};

use proptest::prelude::*;
use rowray_core::stats::{SAMPLE_ROWS, detect_formats};
use rowray_core::{
    CancelToken, CellBlock, CsvSource, Error, FieldParser, NumberFormat, OpenOptions, Progress,
    Reading, Record, RowIndex, Totals, compute_totals, read_number,
};
use rust_decimal::Decimal;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-stats-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Opened {
    source: CsvSource,
    index: RowIndex,
}

fn open(path: &Path, temp: &Path) -> Opened {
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
    Opened { source, index }
}

fn totals(o: &Opened, blocks: &[CellBlock], formats: &[Option<NumberFormat>]) -> Totals {
    compute_totals(
        rowray_core::Rows::of(&o.source, &o.index),
        blocks,
        formats,
        None,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap()
}

fn column(o: &Opened, field: usize) -> CellBlock {
    CellBlock {
        rows: 0..o.index.row_count(),
        fields: vec![field],
    }
}

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

#[test]
fn column_sums_match_the_transactions_manifest() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    // Big enough for several work chunks per column.
    let m =
        gen_fixtures::transactions::generate(&path, 12 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let o = open(&path, &dir.0);
    assert!(o.index.row_count() > 32_768);
    for want in &m.sums {
        let field = m.columns.iter().position(|c| *c == want.column).unwrap();
        let t = totals(&o, &[column(&o, field)], &[]);
        assert_eq!(t.sum, dec(&want.sum), "{}", want.column);
        assert!(!t.overflow);
        assert_eq!(t.numeric, want.numeric_count, "{}", want.column);
        assert_eq!(t.empty, want.empty_count, "{}", want.column);
        assert_eq!(t.skipped, 0, "{}", want.column);
        assert_eq!(t.missing, 0);
        assert_eq!(t.count, want.numeric_count);
    }
    // All five numeric columns at once: the sums add up.
    let fields: Vec<usize> = m
        .sums
        .iter()
        .map(|s| m.columns.iter().position(|c| *c == s.column).unwrap())
        .collect();
    let all = CellBlock {
        rows: 0..o.index.row_count(),
        fields,
    };
    let t = totals(&o, &[all], &[]);
    let want: Decimal = m.sums.iter().map(|s| dec(&s.sum)).sum();
    assert_eq!(t.sum, want);
}

#[test]
fn comma_decimal_file_totals_equal_the_dot_file() {
    let dir = TempDir::new("variants");
    gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let dot = open(&dir.0.join("comma_lf.csv"), &dir.0);
    let comma = open(&dir.0.join("comma_decimal.csv"), &dir.0);
    assert_eq!(dot.index.row_count(), comma.index.row_count());
    let numeric: Vec<usize> = gen_fixtures::row::NUMERIC.iter().map(|(c, _)| *c).collect();
    // Integers (quantity) read the same either way; the decimal columns are comma.
    let want: Vec<NumberFormat> = gen_fixtures::row::NUMERIC
        .iter()
        .map(|(_, scale)| {
            if *scale == 0 {
                NumberFormat::Dot
            } else {
                NumberFormat::Comma
            }
        })
        .collect();
    assert_eq!(
        detect_formats(rowray_core::Rows::of(&comma.source, &comma.index), &numeric),
        want
    );
    for &f in &numeric {
        let a = totals(&dot, &[column(&dot, f)], &[]);
        let b = totals(&comma, &[column(&comma, f)], &[]);
        assert_eq!(a, b, "field {f}");
        assert!(a.numeric > 0);
        // Read the comma file the wrong way: most values are left out, never misread.
        let mut wrong = vec![None; f + 1];
        wrong[f] = Some(NumberFormat::Dot);
        let w = totals(&comma, &[column(&comma, f)], &wrong);
        assert!(w.skipped > 0 || w.sum == a.sum, "field {f}");
    }
}

#[test]
fn numbers_table_totals() {
    let dir = TempDir::new("numbers");
    let manifest = gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let o = open(&dir.0.join("numbers.csv"), &dir.0);
    let t = totals(&o, &[column(&o, 1)], &[]);
    let numbers: Vec<Decimal> = manifest
        .numbers
        .iter()
        .filter_map(|c| c.value.as_deref().map(dec))
        .collect();
    let text = manifest.numbers.iter().filter(|c| c.kind == "text").count() as u64;
    let empty = manifest
        .numbers
        .iter()
        .filter(|c| c.kind == "empty")
        .count() as u64;
    assert_eq!(t.sum, numbers.iter().sum::<Decimal>());
    assert_eq!(t.numeric, numbers.len() as u64);
    assert_eq!(t.min, numbers.iter().min().copied());
    assert_eq!(t.max, numbers.iter().max().copied());
    assert_eq!(t.skipped, text);
    assert_eq!(t.empty, empty);
    assert_eq!(t.count, numbers.len() as u64 + text);
    assert_eq!(t.percent, 1);
    assert!(t.mixed_currencies());
    let codes: Vec<String> = t.currencies.iter().map(|(c, _)| c.to_string()).collect();
    assert_eq!(codes, ["AMD", "EUR", "USD"]);
    // The skipped cells are listed by row.
    let skipped_rows: Vec<u64> = t.skipped_cells.iter().map(|c| c.row).collect();
    let want_rows: Vec<u64> = manifest
        .numbers
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == "text")
        .map(|(i, _)| i as u64)
        .collect();
    assert_eq!(skipped_rows, want_rows);
}

#[test]
fn broken_rows_report_missing_fields_and_huge_cells_are_text() {
    let dir = TempDir::new("broken");
    let path = dir.0.join("b.csv");
    let huge = "9".repeat(100_000);
    fs::write(&path, format!("a,b,c\n1,2,3\n4,5\n7,\"{huge}\",9,10\n")).unwrap();
    let o = open(&path, &dir.0);
    let all = CellBlock {
        rows: 0..3,
        fields: vec![0, 1, 2, 3],
    };
    let t = totals(&o, &[all], &[]);
    // Row 1 lacks c and the extra field; row 0 lacks the extra field.
    assert_eq!(t.missing, 3);
    assert_eq!(t.numeric, 8);
    assert_eq!(t.sum, dec("41"));
    assert_eq!(t.skipped, 1);
    assert_eq!(t.cells(), 12);
}

#[test]
fn cancel_stops_the_job() {
    let dir = TempDir::new("cancel");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 1 << 20, 1).unwrap();
    let o = open(&path, &dir.0);
    let cancel = CancelToken::new();
    cancel.cancel();
    let r = compute_totals(
        rowray_core::Rows::of(&o.source, &o.index),
        &[column(&o, 9)],
        &[],
        None,
        &cancel,
        &Progress::default(),
    );
    assert!(matches!(r, Err(Error::Cancelled)));
}

/// The same totals, one cell at a time from a set (each cell once by construction).
fn naive(o: &Opened, blocks: &[CellBlock]) -> Totals {
    let mut cells = BTreeSet::new();
    for b in blocks {
        for r in b.rows.start..b.rows.end.min(o.index.row_count()) {
            for &f in &b.fields {
                cells.insert((r, f));
            }
        }
    }
    let fields: Vec<usize> = cells
        .iter()
        .map(|c| c.1)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let formats = detect_formats(rowray_core::Rows::of(&o.source, &o.index), &fields);
    let format = |f: usize| formats[fields.iter().position(|x| *x == f).unwrap()];
    let mut parser = FieldParser::new(o.source.dialect().delimiter);
    let mut rec = Record::default();
    let mut t = Totals::default();
    let mut sum = Decimal::ZERO;
    for (r, f) in cells {
        parser.parse(&o.source.bytes()[o.index.row_range(r).unwrap()], &mut rec);
        match rec.get(f).map(|v| read_number(v, format(f))) {
            None => t.missing += 1,
            Some(Reading::Empty) => t.empty += 1,
            Some(Reading::Text) => {
                t.count += 1;
                t.skipped += 1;
            }
            Some(Reading::Number(n)) => {
                t.count += 1;
                t.numeric += 1;
                sum += n.value;
                t.min = t.min.into_iter().chain([n.value]).min();
                t.max = t.max.into_iter().chain([n.value]).max();
            }
        }
    }
    t.sum = sum;
    t
}

fn block() -> impl Strategy<Value = CellBlock> {
    (
        0u64..60,
        0u64..30,
        proptest::collection::vec(0usize..7, 1..4),
    )
        .prop_map(|(a, n, fields)| CellBlock {
            rows: a..a + n,
            fields,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Overlapping blocks count each cell once.
    #[test]
    fn overlapping_blocks_count_each_cell_once(blocks in proptest::collection::vec(block(), 1..6)) {
        let dir = TempDir::new("overlap");
        let path = dir.0.join("o.csv");
        let mut text = String::from("a,b,c,d,e,f\n");
        for i in 0..70u64 {
            let fields = 4 + (i % 3) as usize; // some rows short or long
            let row: Vec<String> = (0..fields)
                .map(|f| match (i + f as u64) % 5 {
                    0 => String::new(),
                    1 => "x".into(),
                    2 => format!("({i}.{f})"),
                    _ => format!("{}", i * 7 + f as u64),
                })
                .collect();
            text.push_str(&row.join(","));
            text.push('\n');
        }
        fs::write(&path, text).unwrap();
        let o = open(&path, &dir.0);
        let got = totals(&o, &blocks, &[]);
        let want = naive(&o, &blocks);
        prop_assert_eq!(got.sum, want.sum);
        prop_assert_eq!(got.numeric, want.numeric);
        prop_assert_eq!(got.count, want.count);
        prop_assert_eq!(got.empty, want.empty);
        prop_assert_eq!(got.skipped, want.skipped);
        prop_assert_eq!(got.missing, want.missing);
        prop_assert_eq!(got.min, want.min);
        prop_assert_eq!(got.max, want.max);
    }
}

#[test]
fn detection_samples_only_the_first_rows() {
    let dir = TempDir::new("detect");
    let path = dir.0.join("d.csv");
    let mut text = String::from("v\n");
    for _ in 0..SAMPLE_ROWS {
        text.push_str("\"1,5\"\n");
    }
    for _ in 0..1000 {
        text.push_str("1.5\n");
    }
    fs::write(&path, text).unwrap();
    let o = open(&path, &dir.0);
    assert_eq!(
        detect_formats(rowray_core::Rows::of(&o.source, &o.index), &[0]),
        [NumberFormat::Comma]
    );
}

/// Full-column totals on the 1 GB reference file. Run with
/// `cargo test --release -p rowray-core --test stats -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_column_totals() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let manifest: gen_fixtures::manifest::TransactionsManifest =
        serde_json::from_slice(&fs::read(root.join("transactions_1g.csv.manifest.json")).unwrap())
            .unwrap();
    let o = open(&root.join("transactions_1g.csv"), &std::env::temp_dir());
    for want in &manifest.sums {
        let field = manifest
            .columns
            .iter()
            .position(|c| *c == want.column)
            .unwrap();
        let t0 = Instant::now();
        let t = totals(&o, &[column(&o, field)], &[]);
        let took = t0.elapsed();
        println!(
            "{}: sum {} over {} cells in {took:?}",
            want.column, t.sum, t.numeric
        );
        assert_eq!(t.sum, dec(&want.sum));
        assert_eq!(t.numeric, want.numeric_count);
        assert!(took < Duration::from_secs(5), "{took:?}");
    }
    let t0 = Instant::now();
    let all = CellBlock {
        rows: 0..o.index.row_count(),
        fields: (0..20).collect(),
    };
    let t = totals(&o, &[all], &[]);
    println!(
        "all 20 columns: {} cells, {} numbers, {} skipped in {:?}",
        t.cells(),
        t.numeric,
        t.skipped,
        t0.elapsed()
    );
}

#[test]
fn column_kinds_and_header_hash() {
    use rowray_core::columns::{ColumnKind, column_kinds, header_hash};
    let dir = TempDir::new("kinds");
    let write = |name: &str, text: &str| {
        let p = dir.0.join(name);
        fs::write(&p, text).unwrap();
        p
    };
    let a = write(
        "a.csv",
        "id,date,time,symbol,qty,amount,account,note\n\
         100001,2026-11-26,13:55:02,AAPL,225,99998.24,ACC-004248,\n\
         100002,2026-11-27,09:30:00,MSFT,10,\"1.234,50\",ACC-000017, padded \n\
         100003,2026-11-28,16:00:00,NVDA,7,12.00,ACC-000020,\n",
    );
    let o = open(&a, &dir.0);
    let all: Vec<usize> = (0..8).collect();
    let kinds = column_kinds(rowray_core::Rows::of(&o.source, &o.index), &all, &[]);
    use ColumnKind::*;
    assert_eq!(
        kinds,
        [Integer, Date, Time, Text, Integer, Text, Id, Text],
        "amount: one cell isn't a dot-decimal number, so 2 of 3 is below 80 %"
    );
    // The column's chosen format is used: comma decimal reads 1.234,50, but then 99998.24
    // isn't a number in that format either, so amount stays text.
    let mut formats = vec![None; 8];
    formats[5] = Some(NumberFormat::Comma);
    assert_eq!(
        column_kinds(rowray_core::Rows::of(&o.source, &o.index), &[5], &formats),
        [Text]
    );
    // Asked for a subset and out of order.
    assert_eq!(
        column_kinds(rowray_core::Rows::of(&o.source, &o.index), &[6, 0], &[]),
        [Id, Integer]
    );
    // Same header, other rows: same hash. Other header: another hash. No header: none.
    let b = write(
        "b.csv",
        "id,date,time,symbol,qty,amount,account,note\n1,2,3,4,5,6,7,8\n",
    );
    let c = write(
        "c.csv",
        "id,date,time,symbol,qty,amount,account,notes\n1,2,3,4,5,6,7,8\n",
    );
    let h = |p: &Path| {
        let o = open(p, &dir.0);
        header_hash(&o.source, &o.index)
    };
    assert!(h(&a).is_some());
    assert_eq!(h(&a), h(&b));
    assert_ne!(h(&a), h(&c));
    let d = write("d.csv", "1,2,3\n4,5,6\n7,8,9\n");
    assert_eq!(h(&d), None);
}
