//! Search (step 08) against the fixture manifests, a slow reference search (the `csv` crate
//! and naive matching), and the 1 GB reference file.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use proptest::prelude::*;
use rowray_core::search::{Haystack, MAX_KEPT, SearchBatch, SearchSummary, search};
use rowray_core::stats::CellRef;
use rowray_core::{
    CancelToken, CsvSource, Dialect, Error, LineEnding, Matcher, OpenOptions, Progress, RowIndex,
    SearchMode, SearchQuery,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-search-{name}-{}-{nanos}",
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

fn query(
    text: &str,
    mode: SearchMode,
    case: bool,
    word: bool,
    column: Option<usize>,
) -> SearchQuery {
    SearchQuery {
        text: text.to_owned(),
        mode,
        match_case: case,
        whole_word: word,
        column,
    }
}

/// Runs a search; returns the summary and all batches' hits, checking the batches add up.
fn run(hay: &Haystack<'_>, q: &SearchQuery, keep: usize) -> (SearchSummary, Vec<CellRef>) {
    let m = Matcher::new(q).unwrap();
    let mut hits = Vec::new();
    let mut count = 0;
    let s = search(
        hay,
        &m,
        keep,
        &CancelToken::new(),
        &Progress::default(),
        |b: SearchBatch| {
            count += b.count;
            hits.extend(b.hits);
        },
    )
    .unwrap();
    assert_eq!(count, s.count);
    assert_eq!(hits.len(), s.kept);
    (s, hits)
}

#[test]
fn needle_counts_match_the_transactions_manifest() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    // Many work units, several batches.
    let m =
        gen_fixtures::transactions::generate(&path, 12 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let (source, index) = open(&path, &dir.0);
    let hay = Haystack::of(&source, &index);
    assert!(index.row_count() > 40_000);
    let note = m.columns.iter().position(|c| c == "note").unwrap();
    for n in &m.needles {
        for column in [None, Some(note)] {
            let (s, hits) = run(
                &hay,
                &query(&n.needle, SearchMode::Plain, true, false, column),
                MAX_KEPT,
            );
            assert_eq!(s.count, n.cells, "{} {column:?}", n.needle);
            assert!(hits.iter().all(|c| c.field == note));
            assert!(hits.windows(2).all(|w| w[0] < w[1]), "file order");
            let (s, _) = run(
                &hay,
                &query(&n.needle, SearchMode::Plain, false, false, column),
                MAX_KEPT,
            );
            assert_eq!(s.count, n.cells_case_insensitive, "{} no case", n.needle);
        }
        // The same as a regex (no fast path) and as a whole word.
        let (s, _) = run(
            &hay,
            &query(&n.needle, SearchMode::Regex, false, false, None),
            MAX_KEPT,
        );
        assert_eq!(s.count, n.cells_case_insensitive);
        let (s, _) = run(
            &hay,
            &query(&n.needle, SearchMode::Plain, true, true, None),
            MAX_KEPT,
        );
        assert_eq!(s.count, n.cells, "whole word {}", n.needle);
    }
    // The other column has none.
    let (s, _) = run(
        &hay,
        &query("needle", SearchMode::Plain, false, false, Some(0)),
        MAX_KEPT,
    );
    assert_eq!(s.count, 0);
}

#[test]
fn only_the_first_hits_are_kept_but_all_are_counted() {
    let dir = TempDir::new("keep");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 4 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let (source, index) = open(&path, &dir.0);
    let hay = Haystack::of(&source, &index);
    let q = query("1", SearchMode::Plain, true, false, None);
    let (all, all_hits) = run(&hay, &q, usize::MAX);
    assert!(all.count > 50_000);
    let (some, hits) = run(&hay, &q, 1234);
    assert_eq!(some.count, all.count);
    assert_eq!(hits, all_hits[..1234]);
}

#[test]
fn cancel_stops_the_search() {
    let dir = TempDir::new("cancel");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 4 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let (source, index) = open(&path, &dir.0);
    let m = Matcher::new(&query("a", SearchMode::Regex, true, false, None)).unwrap();
    let cancel = CancelToken::new();
    let mut batches = 0;
    // One thread: a batch is 4 units of 4096 rows, so this file takes several.
    assert!(index.row_count() > 4 * 4096);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let r = pool.install(|| {
        search(
            &Haystack::of(&source, &index),
            &m,
            MAX_KEPT,
            &cancel,
            &Progress::default(),
            |_| {
                batches += 1;
                cancel.cancel();
            },
        )
    });
    assert!(matches!(r, Err(Error::Cancelled)));
    assert_eq!(batches, 1);
}

// --- Slow reference search ------------------------------------------------------------

/// Every data record's fields, as the `csv` crate reads them.
fn oracle_records(text: &[u8], delimiter: u8, header: bool) -> Vec<Vec<Vec<u8>>> {
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(header)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text);
    rdr.byte_records()
        .map(|r| r.unwrap().iter().map(<[u8]>::to_vec).collect())
        .collect()
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Naive plain-text match: every place the text starts, case folded by lowercasing.
fn naive_match(cell: &[u8], needle: &str, case: bool, word: bool) -> bool {
    let fold = |s: &str| -> Vec<char> {
        if case {
            s.chars().collect()
        } else {
            s.to_lowercase().chars().collect()
        }
    };
    let hay = fold(&String::from_utf8_lossy(cell));
    let n = fold(needle);
    if n.is_empty() || n.len() > hay.len() {
        return false;
    }
    (0..=hay.len() - n.len()).any(|i| {
        hay[i..i + n.len()] == n[..]
            && (!word
                || ((i == 0 || !is_word(hay[i - 1]))
                    && hay.get(i + n.len()).is_none_or(|&c| !is_word(c))))
    })
}

fn naive_search(text: &[u8], delimiter: u8, header: bool, q: &SearchQuery) -> Vec<CellRef> {
    let mut out = Vec::new();
    for (row, fields) in oracle_records(text, delimiter, header).iter().enumerate() {
        for (field, f) in fields.iter().enumerate() {
            if q.column.is_some_and(|c| c != field) {
                continue;
            }
            if naive_match(f, &q.text, q.match_case, q.whole_word) {
                out.push(CellRef {
                    row: row as u64,
                    field,
                });
            }
        }
    }
    out
}

fn index_of(text: &[u8], delimiter: u8, header: bool) -> RowIndex {
    let d = Dialect {
        delimiter,
        has_header: header,
        line_ending: Some(LineEnding::Lf),
    };
    RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap()
}

fn fast_search(text: &[u8], delimiter: u8, header: bool, q: &SearchQuery) -> Vec<CellRef> {
    let index = index_of(text, delimiter, header);
    let hay = Haystack {
        text,
        delimiter,
        index: &index,
        rows: None,
        edits: &rowray_core::edit::NO_EDITS,
    };
    run(&hay, q, usize::MAX).1
}

#[test]
fn quotes_line_breaks_and_broken_rows() {
    let text = "id,name,note\n\
                1,\"Smith, Ann\",\"line one\nline two\"\n\
                2,\"say \"\"hi\"\"\",x\n\
                3,\"ab\"cd,short\n\
                4,only two\n\
                5,a,b,EXTRA hi,more\n\
                6,\"open quote, hi\n7,never,closed\n"
        .as_bytes();
    for (needle, word) in [
        ("hi", false),
        ("hi", true),
        ("bc", false),
        ("Smith, Ann", false),
        ("one\nline", false),
        ("say \"hi\"", false),
        ("\"", false),
        ("EXTRA", true),
        ("closed", false),
    ] {
        for case in [true, false] {
            let q = query(needle, SearchMode::Plain, case, word, None);
            let want = naive_search(text, b',', true, &q);
            assert_eq!(fast_search(text, b',', true, &q), want, "{needle:?}");
        }
    }
    let q = query("hi", SearchMode::Plain, false, false, None);
    let rows: Vec<u64> = fast_search(text, b',', true, &q)
        .iter()
        .map(|c| c.row)
        .collect();
    assert_eq!(rows, [1, 4, 5]);
    // `"ab"cd` reads as `abcd` (the raw text has no `bc`).
    let q = query("bc", SearchMode::Plain, true, false, None);
    assert_eq!(
        fast_search(text, b',', true, &q),
        [CellRef { row: 2, field: 1 }]
    );
    // One column; a column some rows don't have.
    let q = query("hi", SearchMode::Plain, false, false, Some(3));
    assert_eq!(
        fast_search(text, b',', true, &q),
        [CellRef { row: 4, field: 3 }]
    );
    // The header is never a result.
    let q = query("name", SearchMode::Plain, true, false, None);
    assert!(fast_search(text, b',', true, &q).is_empty());
    assert_eq!(fast_search(text, b',', false, &q).len(), 1);
}

fn csv_text() -> impl Strategy<Value = String> {
    "[ab,\"\n \\-_éÉAx;]{0,120}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn plain_search_equals_the_slow_reference(
        text in csv_text(),
        needle in "[abAéÉ_x\" ,\\-]{1,3}",
        case in any::<bool>(),
        word in any::<bool>(),
        column in proptest::option::of(0usize..4),
        header in any::<bool>(),
        semicolon in any::<bool>(),
    ) {
        let delimiter = if semicolon { b';' } else { b',' };
        let q = query(&needle, SearchMode::Plain, case, word, column);
        let want = naive_search(text.as_bytes(), delimiter, header, &q);
        prop_assert_eq!(fast_search(text.as_bytes(), delimiter, header, &q), want);
    }

    #[test]
    fn regex_of_escaped_text_equals_plain(
        text in csv_text(),
        needle in "[abAé_x ,]{1,3}",
        case in any::<bool>(),
        word in any::<bool>(),
    ) {
        let plain = query(&needle, SearchMode::Plain, case, word, None);
        let re = query(&regex::escape(&needle), SearchMode::Regex, case, word, None);
        prop_assert_eq!(
            fast_search(text.as_bytes(), b',', false, &re),
            fast_search(text.as_bytes(), b',', false, &plain)
        );
    }
}

/// Searches of the 1 GB reference file. Run with
/// `cargo test --release -p rowray-core --test search -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_search() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let manifest: gen_fixtures::manifest::TransactionsManifest =
        serde_json::from_slice(&fs::read(root.join("transactions_1g.csv.manifest.json")).unwrap())
            .unwrap();
    let (source, index) = open(&root.join("transactions_1g.csv"), &std::env::temp_dir());
    let hay = Haystack::of(&source, &index);
    let timed = |q: &SearchQuery| {
        let t0 = Instant::now();
        let (s, _) = run(&hay, q, MAX_KEPT);
        let took = t0.elapsed();
        println!(
            "{:?} {:?} case {} word {}: {} cells in {took:?}",
            q.mode, q.text, q.match_case, q.whole_word, s.count
        );
        assert!(took < Duration::from_secs(3), "{took:?}");
        s.count
    };
    for n in &manifest.needles {
        assert_eq!(
            timed(&query(&n.needle, SearchMode::Plain, true, false, None)),
            n.cells
        );
        assert_eq!(
            timed(&query(&n.needle, SearchMode::Plain, false, false, None)),
            n.cells_case_insensitive
        );
        assert_eq!(
            timed(&query(&n.needle, SearchMode::Regex, false, false, None)),
            n.cells_case_insensitive
        );
    }
    timed(&query("Yerevan", SearchMode::Plain, false, true, None));
    timed(&query(
        r"^-?\d+\.\d{2}$",
        SearchMode::Regex,
        true,
        false,
        None,
    ));
    timed(&query("0", SearchMode::Plain, true, false, None));
}
