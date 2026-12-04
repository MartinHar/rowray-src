//! Row index and field parsing against the `csv` crate (the oracle), on every fixture and
//! on generated input; broken records against `variants_manifest.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use proptest::prelude::*;
use rowray_core::{
    BrokenKind, CancelToken, CsvSource, Dialect, FieldParser, LineEnding, OpenOptions, Progress,
    Record, RowIndex,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-index-{name}-{}-{nanos}",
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

fn open(path: &Path, temp: &Path) -> CsvSource {
    let opts = OpenOptions {
        temp_dir: Some(temp.to_path_buf()),
        ..OpenOptions::default()
    };
    CsvSource::open(path, &opts, &CancelToken::new(), &Progress::default()).unwrap()
}

fn build(text: &[u8], dialect: &Dialect) -> RowIndex {
    RowIndex::build(text, dialect, &CancelToken::new(), &Progress::default()).unwrap()
}

fn no_header(delimiter: u8) -> Dialect {
    Dialect {
        delimiter,
        has_header: false,
        line_ending: Some(LineEnding::Lf),
    }
}

/// Every record's start offset and fields, as the `csv` crate reads them.
fn oracle(text: &[u8], delimiter: u8) -> Vec<(u64, Vec<Vec<u8>>)> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text);
    rdr.byte_records()
        .map(|r| {
            let r = r.unwrap();
            // `csv` gives the offset before skipped line ends; Rowray, the first byte.
            let mut start = r.position().unwrap().byte();
            while matches!(text.get(start as usize), Some(b'\r' | b'\n')) {
                start += 1;
            }
            (start, r.iter().map(<[u8]>::to_vec).collect())
        })
        .collect()
}

/// Asserts that the index and the parser see exactly what the `csv` crate sees.
fn assert_matches_oracle(text: &[u8], delimiter: u8, what: &str) {
    let want = oracle(text, delimiter);
    let index = build(text, &no_header(delimiter));
    assert_eq!(
        index.record_count(),
        want.len() as u64,
        "{what}: record count"
    );
    let mut parser = FieldParser::new(delimiter);
    let mut record = Record::default();
    for (i, (start, fields)) in want.iter().enumerate() {
        let range = index.record_range(i as u64).unwrap();
        assert_eq!(range.start as u64, *start, "{what}: start of record {i}");
        parser.parse(&text[range], &mut record);
        let got: Vec<&[u8]> = record.iter().collect();
        assert_eq!(got, *fields, "{what}: fields of record {i}");
    }
    // Field counts used for broken-row checks agree with the oracle too.
    let expected = index.expected_fields();
    let wrong: Vec<u64> = want
        .iter()
        .enumerate()
        .filter(|(_, (_, f))| f.len() as u64 != expected)
        .map(|(i, _)| i as u64)
        .collect();
    let flagged: Vec<u64> = index
        .broken()
        .iter()
        .filter(|b| b.kind != BrokenKind::UnterminatedQuote)
        .map(|b| b.record)
        .collect();
    let unterminated: Vec<u64> = index
        .broken()
        .iter()
        .filter(|b| b.kind == BrokenKind::UnterminatedQuote)
        .map(|b| b.record)
        .collect();
    let wrong: Vec<u64> = wrong
        .into_iter()
        .filter(|r| !unterminated.contains(r))
        .collect();
    assert_eq!(flagged, wrong, "{what}: wrong field counts");
}

#[test]
fn every_variant_matches_the_oracle() {
    let dir = TempDir::new("variants");
    let temp = TempDir::new("variants-tmp");
    let m = gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut checked = 0;
    for v in &m.files {
        if v.encoding == "empty" || v.encoding == "binary" {
            continue;
        }
        let s = open(&dir.0.join(&v.file), &temp.0);
        let d = s.dialect();
        assert_matches_oracle(s.bytes(), d.delimiter, &v.file);
        let index = build(s.bytes(), &d);
        assert_eq!(index.row_count(), v.rows, "{} rows", v.file);
        if v.broken.is_empty() {
            assert!(
                index.broken().is_empty(),
                "{}: {:?}",
                v.file,
                index.broken()
            );
            assert_eq!(index.expected_fields(), v.columns, "{} columns", v.file);
        }
        checked += 1;
    }
    assert!(checked >= 17, "{checked}");
}

#[test]
fn broken_rows_match_the_manifest() {
    let dir = TempDir::new("broken");
    let m = gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let v = m
        .files
        .iter()
        .find(|v| v.file == "broken_rows.csv")
        .unwrap();
    let s = open(&dir.0.join(&v.file), &dir.0.join("tmp"));
    let index = build(s.bytes(), &s.dialect());
    assert_eq!(index.expected_fields(), v.columns);
    let got: Vec<(u64, u64, &str, u64)> = index
        .broken()
        .iter()
        .map(|b| {
            let kind = match b.kind {
                BrokenKind::TooManyFields => "too_many_fields",
                BrokenKind::TooFewFields => "too_few_fields",
                BrokenKind::UnterminatedQuote => "unterminated_quote",
            };
            (b.record - 1, b.line, kind, b.fields)
        })
        .collect();
    let want: Vec<(u64, u64, &str, u64)> = v
        .broken
        .iter()
        .map(|b| (b.record, b.line, b.kind.as_str(), b.fields))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn transactions_and_compare_pair_match_the_oracle() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    let m =
        gen_fixtures::transactions::generate(&path, 2 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let s = open(&path, &dir.0.join("tmp"));
    assert_matches_oracle(s.bytes(), b',', "transactions");
    let index = build(s.bytes(), &s.dialect());
    assert_eq!(index.row_count(), m.rows);
    assert!(index.broken().is_empty());
    assert_eq!(index.expected_fields(), m.columns.len() as u64);

    let cmp = dir.0.join("cmp");
    gen_fixtures::compare::generate(
        &cmp,
        gen_fixtures::compare::Opts {
            rows: 2000,
            changes: 100,
            seed: gen_fixtures::DEFAULT_SEED,
        },
    )
    .unwrap();
    for f in ["a.csv", "b.csv"] {
        let s = open(&cmp.join(f), &dir.0.join("tmp"));
        assert_matches_oracle(s.bytes(), b',', f);
    }
}

#[test]
fn prefix_index_is_the_start_of_the_full_one() {
    let dir = TempDir::new("prefix");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 1 << 20, 7).unwrap();
    let s = open(&path, &dir.0.join("tmp"));
    let full = build(s.bytes(), &s.dialect());
    let prefix = RowIndex::build_prefix(s.bytes(), &s.dialect(), 200).unwrap();
    assert!(!prefix.is_complete());
    assert_eq!(prefix.row_count(), 199);
    assert_eq!(prefix.header_range(), full.header_range());
    for r in 0..199 {
        assert_eq!(prefix.row_range(r), full.row_range(r));
    }
}

/// Text made of the bytes that matter to CSV, plus a multi-byte character.
fn csvish() -> impl Strategy<Value = Vec<u8>> {
    let pieces = prop::sample::select(vec![
        &b"a"[..],
        b"bc",
        b",",
        b";",
        b"\"",
        b"\"\"",
        b"\n",
        b"\r",
        b"\r\n",
        b" ",
        "Ձ".as_bytes(),
    ]);
    prop::collection::vec(pieces, 0..200).prop_map(|v| v.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn generated_text_matches_the_oracle(text in csvish(), semicolon in any::<bool>()) {
        let delimiter = if semicolon { b';' } else { b',' };
        assert_matches_oracle(&text, delimiter, "proptest");
    }

    #[test]
    fn prefix_agrees_with_full(text in csvish(), n in 0usize..40) {
        let d = no_header(b',');
        let full = build(&text, &d);
        let prefix = RowIndex::build_prefix(&text, &d, n).unwrap();
        prop_assert_eq!(prefix.record_count(), full.record_count().min(n as u64));
        for r in 0..prefix.record_count() {
            prop_assert_eq!(prefix.record_range(r), full.record_range(r));
        }
        if prefix.is_complete() {
            prop_assert_eq!(&prefix, &full);
        }
    }
}

/// Indexing speed on the 1 GB reference file (step 04 targets: first rows < 1 s, full
/// index < 10 s). Run with
/// `cargo test --release -p rowray-core --test index -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_indexes_quickly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let path = root.join("transactions_1g.csv");
    let manifest: gen_fixtures::manifest::TransactionsManifest =
        serde_json_from(&root.join("transactions_1g.csv.manifest.json"));

    let t = Instant::now();
    let s = open(&path, &std::env::temp_dir());
    let prefix = RowIndex::build_prefix(s.bytes(), &s.dialect(), 1000).unwrap();
    let mut parser = FieldParser::new(s.dialect().delimiter);
    let mut record = Record::default();
    for r in 0..prefix.row_count() {
        parser.parse(&s.bytes()[prefix.row_range(r).unwrap()], &mut record);
        assert_eq!(record.len(), 20);
    }
    let first = t.elapsed();

    let t = Instant::now();
    let index = build(s.bytes(), &s.dialect());
    let full = t.elapsed();
    let mb = s.bytes().len() as f64 / 1e6;
    println!(
        "first 1000 rows parsed {first:?}; full index {full:?} ({:.0} MB/s), {} rows",
        mb / full.as_secs_f64(),
        index.row_count()
    );
    assert_eq!(index.row_count(), manifest.rows);
    assert!(index.broken().is_empty());
    assert!(first < Duration::from_secs(1), "{first:?}");
    assert!(full < Duration::from_secs(10), "{full:?}");
}

fn serde_json_from<T: serde::de::DeserializeOwned>(path: &Path) -> T {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
