//! File check and column profile (step 14) against the fixture manifests, a naive reference
//! built on the `csv` crate, and the 1 GB reference file.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use gen_fixtures::manifest::Variant;
use proptest::prelude::*;
use rowray_core::check::{ColumnProfile, FileCheck, FindingKind, LineEnd, check_file};
use rowray_core::search::Haystack;
use rowray_core::stats::detect_formats;
use rowray_core::view::{
    Condition, Filter, FilterOp, RowFilter, RowSet, build_view, read_iso_date,
};
use rowray_core::{
    CancelToken, ColumnKind, CsvSource, NumberFormat, OpenOptions, Progress, Reading, RowIndex,
    detect_dialect, read_number,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-check-{name}-{}-{nanos}",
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

fn formats(o: &Opened) -> Vec<NumberFormat> {
    let fields: Vec<usize> = (0..o.index.expected_fields() as usize).collect();
    detect_formats(rowray_core::Rows::of(&o.source, &o.index), &fields)
}

fn check(o: &Opened) -> FileCheck {
    check_file(
        &Haystack::of(&o.source, &o.index),
        o.source.is_converted(),
        &formats(o),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap()
}

fn rows_of(c: &FileCheck, kind: &FindingKind) -> Vec<u64> {
    c.findings
        .iter()
        .find(|f| &f.kind == kind)
        .map(|f| f.rows.iter().map(|&r| u64::from(r)).collect())
        .unwrap_or_default()
}

fn variant(dir: &Path, file: &str) -> Variant {
    let m = gen_fixtures::variants::generate(dir, gen_fixtures::DEFAULT_SEED).unwrap();
    m.files.into_iter().find(|v| v.file == file).unwrap()
}

#[test]
fn broken_rows_findings_match_the_manifest() {
    let dir = TempDir::new("broken");
    let v = variant(&dir.0, "broken_rows.csv");
    let c = check(&open(&dir.0.join(&v.file), &dir.0));
    let mut want_counts: Vec<(u64, Vec<u64>)> = Vec::new();
    let mut want_quote = Vec::new();
    for b in &v.broken {
        if b.kind == "unterminated_quote" {
            want_quote.push(b.record);
        } else {
            match want_counts.iter_mut().find(|(f, _)| *f == b.fields) {
                Some((_, r)) => r.push(b.record),
                None => want_counts.push((b.fields, vec![b.record])),
            }
        }
    }
    for (fields, rows) in &want_counts {
        let kind = FindingKind::FieldCount {
            fields: *fields,
            expected: v.columns,
        };
        assert_eq!(&rows_of(&c, &kind), rows, "{fields} fields");
    }
    assert_eq!(rows_of(&c, &FindingKind::UnclosedQuote), want_quote);
    assert_eq!(c.breaking(), want_counts.len() + 1);
    // Breaking findings come first.
    assert!(
        c.findings[..c.breaking()]
            .iter()
            .all(|f| f.kind.breaks_rows())
    );
    assert_eq!(c.rows, v.rows);
}

#[test]
fn health_findings_and_profile_match_the_manifest() {
    let dir = TempDir::new("health");
    let v = variant(&dir.0, "health.csv");
    let m = v.checks.as_ref().unwrap();
    let o = open(&dir.0.join(&v.file), &dir.0);
    let c = check(&o);
    assert_eq!(c.breaking(), 0, "{:?}", c.findings);
    assert_eq!(rows_of(&c, &FindingKind::InvalidUtf8), m.invalid_utf8_rows);
    assert_eq!(rows_of(&c, &FindingKind::Spaces), m.space_rows);
    let count = |k: &FindingKind| c.findings.iter().find(|f| &f.kind == k).map(|f| f.count);
    assert_eq!(count(&FindingKind::Spaces), Some(m.space_cells));
    assert_eq!(rows_of(&c, &FindingKind::EmptyRows), m.empty_rows);
    assert_eq!(rows_of(&c, &FindingKind::BlankLines), m.blank_after_rows);
    assert_eq!(count(&FindingKind::BlankLines), Some(m.blank_lines));
    let mixed = FindingKind::MixedLineEnds { most: LineEnd::Lf };
    assert_eq!(rows_of(&c, &mixed), m.other_line_end_rows);
    for d in &m.duplicate_names {
        let kind = FindingKind::DuplicateNames {
            name: d.name.clone(),
            columns: d.columns.iter().map(|&c| c as usize).collect(),
        };
        assert!(c.findings.iter().any(|f| f.kind == kind), "{kind:?}");
    }
    let empty_names = FindingKind::EmptyNames {
        columns: m.empty_names.iter().map(|&c| c as usize).collect(),
    };
    assert!(c.findings.iter().any(|f| f.kind == empty_names));
    // Nothing else: every finding is one the manifest names.
    assert_eq!(c.findings.len(), 7, "{:?}", c.findings);

    assert_eq!(c.columns.len(), m.columns.len());
    for (p, want) in c.columns.iter().zip(&m.columns) {
        assert_eq!(p.empty, want.empty, "column {}", want.column);
        assert_eq!(p.missing, 0);
        assert_eq!(p.filled + p.empty, v.rows);
        assert!(p.unique.exact, "column {}", want.column);
        assert_eq!(p.unique.count, want.unique, "column {}", want.column);
        if let Some(min) = &want.min {
            assert_eq!(text(&p.min), *min, "column {} min", want.column);
            assert_eq!(text(&p.max), *want.max.as_ref().unwrap());
        }
    }
    assert_eq!(c.columns[0].kind, ColumnKind::Integer);
    assert_eq!(c.columns[3].kind, ColumnKind::Date);
    assert_eq!(c.columns[5].kind, ColumnKind::Text);
}

fn text(v: &Option<Vec<u8>>) -> String {
    String::from_utf8_lossy(v.as_deref().unwrap_or(b"")).into_owned()
}

#[test]
fn transactions_profile_matches_the_manifest_and_the_reference() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    let m = gen_fixtures::transactions::generate(&path, 2 << 20, 3).unwrap();
    let o = open(&path, &dir.0);
    let c = check(&o);
    assert_eq!(c.rows, m.rows);
    for s in &m.sums {
        let k = m.columns.iter().position(|n| *n == s.column).unwrap();
        assert_eq!(c.columns[k].empty, s.empty_count, "{}", s.column);
        assert!(matches!(
            c.columns[k].kind,
            ColumnKind::Integer | ColumnKind::Decimal
        ));
    }
    assert_matches_reference(o.source.bytes(), b',', &c);
}

/// Profile and row findings recomputed cell by cell from the `csv` crate's records.
fn assert_matches_reference(text: &[u8], delimiter: u8, c: &FileCheck) {
    let mut rd = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text);
    let recs: Vec<csv::ByteRecord> = rd.byte_records().map(Result::unwrap).collect();
    assert_eq!(recs.len() as u64, c.rows);
    let padded = |v: &[u8]| {
        v.first().is_some_and(|b| *b == b' ' || *b == b'\t')
            || v.last().is_some_and(|b| *b == b' ' || *b == b'\t')
            || v.starts_with(b"\xC2\xA0")
            || v.ends_with(b"\xC2\xA0")
    };
    let spaces: Vec<u64> = (0..recs.len())
        .filter(|&i| recs[i].iter().any(padded))
        .map(|i| i as u64)
        .collect();
    assert_eq!(rows_of(c, &FindingKind::Spaces), spaces);
    let empty: Vec<u64> = (0..recs.len())
        .filter(|&i| recs[i].iter().all(<[u8]>::is_empty))
        .map(|i| i as u64)
        .collect();
    assert_eq!(rows_of(c, &FindingKind::EmptyRows), empty);
    for p in &c.columns {
        let cells: Vec<Option<&[u8]>> = recs.iter().map(|r| r.get(p.column)).collect();
        let filled: Vec<&[u8]> = cells
            .iter()
            .flatten()
            .copied()
            .filter(|v| !v.is_empty())
            .collect();
        assert_eq!(
            p.missing,
            cells.iter().filter(|v| v.is_none()).count() as u64
        );
        assert_eq!(p.filled, filled.len() as u64);
        assert_eq!(p.empty, cells.len() as u64 - p.missing - p.filled);
        let unique: HashSet<&[u8]> = filled.iter().copied().collect();
        if p.unique.exact {
            assert_eq!(p.unique.count, unique.len() as u64, "column {}", p.column);
        } else {
            let err = (p.unique.count as f64 - unique.len() as f64).abs() / unique.len() as f64;
            assert!(
                err < 0.05,
                "column {}: {:?} vs {}",
                p.column,
                p.unique,
                unique.len()
            );
        }
        let (min, max) = reference_min_max(p, &filled);
        assert_eq!(p.min.as_deref(), min, "column {} min", p.column);
        assert_eq!(p.max.as_deref(), max, "column {} max", p.column);
    }
}

/// Smallest and largest cell by the profile's kind; the first of equal values.
fn reference_min_max<'a>(
    p: &ColumnProfile,
    filled: &[&'a [u8]],
) -> (Option<&'a [u8]>, Option<&'a [u8]>) {
    let cmp = |a: &[u8], b: &[u8]| -> Option<Ordering> {
        match p.kind {
            ColumnKind::Integer | ColumnKind::Decimal => {
                match (read_number(a, p.format), read_number(b, p.format)) {
                    (Reading::Number(x), Reading::Number(y)) => Some(x.value.cmp(&y.value)),
                    _ => None,
                }
            }
            ColumnKind::Date => Some(read_iso_date(a)?.cmp(&read_iso_date(b)?)),
            _ => Some(a.cmp(b)),
        }
    };
    let usable: Vec<&[u8]> = filled
        .iter()
        .copied()
        .filter(|v| cmp(v, v).is_some())
        .collect();
    if p.kind == ColumnKind::Empty || usable.is_empty() {
        return (None, None);
    }
    let mut min = usable[0];
    let mut max = usable[0];
    for &v in &usable[1..] {
        if cmp(v, min) == Some(Ordering::Less) {
            min = v;
        }
        if cmp(v, max) == Some(Ordering::Greater) {
            max = v;
        }
    }
    (Some(min), Some(max))
}

fn check_text(text: &[u8]) -> FileCheck {
    let mut dialect = detect_dialect(text);
    dialect.delimiter = b',';
    dialect.has_header = true;
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default()).unwrap();
    let hay = Haystack {
        text,
        delimiter: b',',
        index: &index,
        rows: None,
        edits: &rowray_core::edit::NO_EDITS,
    };
    check_file(&hay, false, &[], &CancelToken::new(), &Progress::default()).unwrap()
}

fn cell() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just(" ".to_owned()),
        Just(" x".to_owned()),
        Just("x\t".to_owned()),
        Just("\u{a0}y".to_owned()),
        "[a-c]{1,2}",
        "-?[0-9]{1,3}(\\.[0-9]{1,2})?",
        Just("2024-03-01".to_owned()),
        Just("2023-12-31T10:00:00Z".to_owned()),
        Just("\"q,\"\"\"".to_owned()),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn random_files_match_the_reference(
        rows in prop::collection::vec(prop::collection::vec(cell(), 1..5), 1..60),
        kind in 0u8..3,
    ) {
        let mut text = b"a,b,c\n".to_vec();
        for r in &rows {
            // Mostly numbers, dates or text, so each kind of column gets tried.
            let r: Vec<String> = r.iter().map(|v| match kind {
                0 => v.clone(),
                1 => v.trim_matches(|c: char| c.is_alphabetic()).to_owned(),
                _ => v.replace(['-', '.'], ""),
            }).collect();
            text.extend_from_slice(r.join(",").as_bytes());
            text.push(b'\n');
        }
        let c = check_text(&text);
        // Some rows are only "\n" (one empty cell), which are blank lines, not rows.
        assert_matches_reference(&text, b',', &c);
    }
}

#[test]
fn a_row_set_narrows_the_view_and_combines_with_conditions_and_sort() {
    let text = b"n,s\n5,a\n4,b\n3,a\n2,b\n1,a\n";
    let dialect = detect_dialect(text);
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default()).unwrap();
    let hay = Haystack {
        text,
        delimiter: b',',
        index: &index,
        rows: None,
        edits: &rowray_core::edit::NO_EDITS,
    };
    let set = RowSet::new("Spaces", Arc::from(vec![0u32, 2, 3, 4, 99]));
    let mut filter = Filter {
        only: Some(set.clone()),
        ..Filter::default()
    };
    let view = |f: &Filter, sort: &[rowray_core::view::SortKey]| {
        let rf = RowFilter::new(f, &[]).unwrap();
        build_view(
            &hay,
            Some(&rf),
            sort,
            &[],
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
    };
    // Rows past the end of the file are dropped.
    assert_eq!(view(&filter, &[]).rows(), [0, 2, 3, 4]);
    assert!(view(&filter, &[]).is_filtered());
    filter.conditions.push(Condition {
        column: 1,
        op: FilterOp::Equals,
        value: "a".into(),
        value2: String::new(),
    });
    let sort = [rowray_core::view::SortKey {
        column: 0,
        descending: false,
        sort_as: rowray_core::view::SortAs::Number,
    }];
    assert_eq!(view(&filter, &sort).rows(), [4, 2, 0]);
    // Equal by identity: the same list compares equal, a copy doesn't.
    assert_eq!(set.clone(), set);
    assert_ne!(set, RowSet::new("Spaces", Arc::from(set.rows().to_vec())));
}

#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_check() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let o = open(&root.join("transactions_1g.csv"), &std::env::temp_dir());
    let f = formats(&o);
    let progress = Progress::default();
    let t = Instant::now();
    let c = check_file(
        &Haystack::of(&o.source, &o.index),
        false,
        &f,
        &CancelToken::new(),
        &progress,
    )
    .unwrap();
    let took = t.elapsed();
    eprintln!(
        "1 GB check: {took:.2?}, {} rows, {} findings, unique limit {}",
        c.rows,
        c.findings.len(),
        c.unique_limit
    );
    for p in &c.columns {
        eprintln!(
            "  {:>2} {:?} empty {} unique {}{} min {} max {}",
            p.column,
            p.kind,
            p.empty,
            if p.unique.exact { "" } else { "≈" },
            p.unique.count,
            text(&p.min),
            text(&p.max)
        );
    }
    assert_eq!(progress.done(), progress.total());
    assert!(c.findings.iter().all(|f| !f.kind.breaks_rows()));
    let m: gen_fixtures::manifest::TransactionsManifest =
        serde_json::from_slice(&fs::read(root.join("transactions_1g.csv.manifest.json")).unwrap())
            .unwrap();
    assert_eq!(c.rows, m.rows);
    for s in &m.sums {
        let k = m.columns.iter().position(|n| *n == s.column).unwrap();
        assert_eq!(c.columns[k].empty, s.empty_count, "{}", s.column);
    }
}
