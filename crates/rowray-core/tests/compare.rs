//! Compare engine (step 11) against the fixture manifests, a naive reference
//! implementation (proptest), and the 1 GB reference pair (time and peak heap).

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use gen_fixtures::manifest::CompareManifest;
use peak_alloc::PeakAlloc;
use proptest::prelude::*;
use rowray_core::compare::{
    ColumnPlan, CompareKey, CompareOptions, Comparison, Rename, Side, Status, Tolerance,
    check_keys, column_names, compare, suggest_key,
};
use rowray_core::{
    CancelToken, CsvSource, Decimal, FieldParser, OpenOptions, Progress, Record, RowIndex,
};

/// Counts heap use, for the 1 GB test's peak memory (the mapped files are not heap).
#[global_allocator]
static HEAP: PeakAlloc = PeakAlloc;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-compare-{name}-{}-{nanos}",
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

impl Opened {
    fn open(path: &Path, header: Option<bool>) -> Self {
        let opts = OpenOptions {
            has_header: header,
            ..OpenOptions::default()
        };
        let source =
            CsvSource::open(path, &opts, &CancelToken::new(), &Progress::default()).unwrap();
        let index = RowIndex::build(
            source.bytes(),
            &source.dialect(),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        Opened { source, index }
    }

    fn side(&self) -> Side<'_> {
        Side {
            source: &self.source,
            index: &self.index,
            edits: &rowray_core::edit::NO_EDITS,
        }
    }

    fn names(&self) -> Vec<String> {
        column_names(
            self.source.bytes(),
            &self.index,
            self.source.dialect().delimiter,
        )
    }

    /// Field `f` of data row `row`.
    fn cell(&self, row: u64, f: usize) -> String {
        let mut p = FieldParser::new(self.source.dialect().delimiter);
        let mut r = Record::default();
        p.parse(
            &self.source.bytes()[self.index.row_range(row).unwrap()],
            &mut r,
        );
        String::from_utf8(r.get(f).unwrap_or_default().to_vec()).unwrap()
    }

    /// 1-based occurrence of each row's value in field `f`, for the rows in `wanted`.
    fn occurrences(&self, f: usize, wanted: &[u64]) -> HashMap<u64, u64> {
        let keys: HashMap<String, ()> = wanted.iter().map(|&r| (self.cell(r, f), ())).collect();
        let mut seen: HashMap<String, u64> = HashMap::new();
        let mut out = HashMap::new();
        let mut p = FieldParser::new(self.source.dialect().delimiter);
        let mut r = Record::default();
        for row in 0..self.index.row_count() {
            p.parse(
                &self.source.bytes()[self.index.row_range(row).unwrap()],
                &mut r,
            );
            let k = String::from_utf8_lossy(r.get(f).unwrap_or_default()).into_owned();
            if keys.contains_key(&k) {
                let n = seen.entry(k).or_default();
                *n += 1;
                out.insert(row, *n);
            }
        }
        out.retain(|row, _| wanted.contains(row));
        out
    }
}

/// Options as the manifest describes the pair: key `id`, the renamed columns mapped.
fn manifest_options(a: &Opened, b: &Opened, m: &CompareManifest) -> CompareOptions {
    let renames: Vec<Rename> = m
        .column_mapping
        .iter()
        .map(|c| Rename {
            a: c.a.clone(),
            b: c.b.clone(),
        })
        .collect();
    let plan = ColumnPlan::by_name(&a.names(), &b.names(), &renames);
    let key = plan
        .pairs
        .iter()
        .position(|p| a.names()[p.a] == m.key_columns[0])
        .unwrap();
    CompareOptions::new(plan, CompareKey::Columns(vec![key]))
}

/// Checks `c` against the manifest; with `real_only`, only changes of kind `value` count.
fn assert_matches_manifest(
    a: &Opened,
    b: &Opened,
    m: &CompareManifest,
    c: &Comparison,
    o: &CompareOptions,
    real_only: bool,
) {
    let plan = &o.columns;
    assert!(plan.only_a.is_empty() && plan.only_b.is_empty() && plan.unmatched_renames.is_empty());
    let key_a = plan.pairs[0].a;
    let key_b = plan.pairs[0].b;
    let rows = c.rows();
    let pick = |s: Status| rows.iter().filter(move |r| r.status() == s);

    let removed: Vec<u64> = pick(Status::Removed).map(|r| r.a().unwrap()).collect();
    let occ = a.occurrences(key_a, &removed);
    let mut got: Vec<(String, u64)> = removed
        .iter()
        .map(|&r| (a.cell(r, key_a), occ[&r]))
        .collect();
    let mut want: Vec<(String, u64)> = m
        .removed
        .iter()
        .map(|k| (k.key.clone(), k.occurrence))
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want, "removed");

    let added: Vec<u64> = pick(Status::Added).map(|r| r.b().unwrap()).collect();
    let occ = b.occurrences(key_b, &added);
    let mut got: Vec<(String, u64)> = added.iter().map(|&r| (b.cell(r, key_b), occ[&r])).collect();
    let mut want: Vec<(String, u64)> = m
        .added
        .iter()
        .map(|k| (k.key.clone(), k.occurrence))
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want, "added");

    let names = a.names();
    let mut got = Vec::new();
    for r in pick(Status::Changed) {
        for k in c.changed_pairs(r) {
            let p = plan.pairs[k];
            let (ra, rb) = (r.a().unwrap(), r.b().unwrap());
            got.push((
                a.cell(ra, key_a),
                names[p.a].clone(),
                a.cell(ra, p.a),
                b.cell(rb, p.b),
            ));
        }
    }
    let mut want: Vec<_> = m
        .changed
        .iter()
        .filter(|ch| !real_only || ch.kind == "value")
        .map(|ch| {
            (
                ch.key.clone(),
                ch.column.clone(),
                ch.a.clone(),
                ch.b.clone(),
            )
        })
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want, "changed cells");
    let rows_with_change = want.len() as u64; // one changed cell per changed row
    assert_eq!(c.counts.changed, rows_with_change);
    let all_changed = m.changed.len() as u64;
    assert_eq!(
        c.counts.unchanged,
        m.unchanged_rows + all_changed - rows_with_change
    );

    let dups = |o: &Opened, f: usize, d: &[rowray_core::compare::Duplicate]| {
        let mut v: Vec<(String, u64)> = d
            .iter()
            .map(|d| (o.cell(u64::from(d.first_row), f), u64::from(d.count)))
            .collect();
        v.sort();
        v
    };
    let mut want: Vec<(String, u64)> = m
        .duplicate_keys_a
        .iter()
        .map(|d| (d.key.clone(), d.count))
        .collect();
    want.sort();
    assert_eq!(dups(a, key_a, &c.duplicates_a), want, "duplicates in A");
    let mut want: Vec<(String, u64)> = m
        .duplicate_keys_b
        .iter()
        .map(|d| (d.key.clone(), d.count))
        .collect();
    want.sort();
    assert_eq!(dups(b, key_b, &c.duplicates_b), want, "duplicates in B");

    let widen = |v: &[u32]| v.iter().map(|&r| u64::from(r)).collect::<Vec<_>>();
    assert_eq!(widen(&c.empty_keys_a), m.empty_key_records_a);
    assert_eq!(widen(&c.empty_keys_b), m.empty_key_records_b);
    assert_eq!((c.broken_a, c.broken_b), (0, 0));
    assert_eq!(a.index.row_count(), m.rows_a);
    assert_eq!(b.index.row_count(), m.rows_b);
}

fn run(a: &Opened, b: &Opened, o: &CompareOptions) -> Comparison {
    let progress = Progress::default();
    let c = compare(a.side(), b.side(), o, &CancelToken::new(), &progress).unwrap();
    assert_eq!(progress.fraction(), 1.0);
    c
}

#[test]
fn equals_the_fixture_manifests() {
    let dir = TempDir::new("manifest");
    for (k, (rows, changes, seed)) in [
        (2000, 100, gen_fixtures::DEFAULT_SEED),
        (30_000, 900, 7),
        (500, 499, 3),
    ]
    .into_iter()
    .enumerate()
    {
        let d = dir.0.join(k.to_string());
        let opts = gen_fixtures::compare::Opts {
            rows,
            changes,
            seed,
        };
        let m = gen_fixtures::compare::generate(&d, opts).unwrap();
        let (a, b) = (
            Opened::open(&d.join("a.csv"), None),
            Opened::open(&d.join("b.csv"), None),
        );

        let mut o = manifest_options(&a, &b, &m);
        assert!(o.columns.order_differs);
        let c = run(&a, &b, &o);
        assert_matches_manifest(&a, &b, &m, &c, &o, false);
        let check = check_keys(
            a.side(),
            b.side(),
            &o,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(check.duplicates_a, c.duplicates_a);
        assert_eq!(check.duplicates_b, c.duplicates_b);
        assert_eq!(
            (&check.empty_a, &check.empty_b),
            (&c.empty_keys_a, &c.empty_keys_b)
        );
        let names = a.names();
        let suggested = suggest_key(
            rowray_core::Rows::new(a.source.bytes(), &a.index, b','),
            &o.columns,
            &names,
        );
        assert_eq!(suggested, Some(0), "id is suggested");

        // Trim, ignore case and numbers within 0.01: only the real value changes remain.
        o.trim = true;
        o.ignore_case = true;
        o.tolerance = Some(Tolerance::Absolute(Decimal::new(1, 2)));
        let c = run(&a, &b, &o);
        assert_matches_manifest(&a, &b, &m, &c, &o, true);
    }
}

#[test]
fn ignored_columns_hide_their_changes() {
    let dir = TempDir::new("ignored");
    let opts = gen_fixtures::compare::Opts {
        rows: 3000,
        changes: 150,
        seed: 11,
    };
    let m = gen_fixtures::compare::generate(&dir.0, opts).unwrap();
    let (a, b) = (
        Opened::open(&dir.0.join("a.csv"), None),
        Opened::open(&dir.0.join("b.csv"), None),
    );
    let mut o = manifest_options(&a, &b, &m);
    let names = a.names();
    o.ignored = (0..o.columns.pairs.len())
        .filter(|&k| names[o.columns.pairs[k].a] != "status")
        .collect();
    let c = run(&a, &b, &o);
    let want = m.changed.iter().filter(|ch| ch.column == "status").count() as u64;
    assert_eq!(c.counts.changed, want);
    assert_eq!(c.changed_per_pair.iter().sum::<u64>(), want);
}

// ---- Property tests against a naive reference ----

/// Rows of `(key, value 1, value 2)`; a few keys so duplicates and empty keys happen.
fn rows() -> impl Strategy<Value = Vec<(String, String, String)>> {
    let key = prop::sample::select(vec!["", "a", "b", "c", "d", " a", "A", "e e"]);
    let val = prop::sample::select(vec!["", "x", "X", " x", "1", "1.0", "y"]);
    prop::collection::vec((key, val.clone(), val), 0..40).prop_map(|v| {
        v.into_iter()
            .map(|(k, x, y)| (k.to_owned(), x.to_owned(), y.to_owned()))
            .collect()
    })
}

fn write(path: &Path, rows: &[(String, String, String)]) {
    let mut w = csv::Writer::from_path(path).unwrap();
    w.write_record(["key", "v1", "v2"]).unwrap();
    for r in rows {
        w.write_record([&r.0, &r.1, &r.2]).unwrap();
    }
    w.flush().unwrap();
}

type Row = (Status, Option<u64>, Option<u64>, Vec<usize>);

/// The comparison done the slow, obvious way.
fn reference(
    a: &[(String, String, String)],
    b: &[(String, String, String)],
    trim: bool,
    case: bool,
) -> Vec<Row> {
    let norm = |s: &str| {
        let s = if trim { s.trim() } else { s };
        if case { s.to_lowercase() } else { s.to_owned() }
    };
    let group = |rows: &[(String, String, String)]| {
        let mut m: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for (i, r) in rows.iter().enumerate() {
            let k = norm(&r.0);
            if !k.is_empty() {
                m.entry(k).or_default().push(i as u64);
            }
        }
        m
    };
    let (ga, gb) = (group(a), group(b));
    let mut out = Vec::new();
    for (k, ra) in &ga {
        let rb = gb.get(k).map_or(&[][..], Vec::as_slice);
        for (i, &x) in ra.iter().enumerate() {
            let Some(&y) = rb.get(i) else {
                out.push((Status::Removed, Some(x), None, vec![]));
                continue;
            };
            let (p, q) = (&a[x as usize], &b[y as usize]);
            let cells = [(&p.0, &q.0), (&p.1, &q.1), (&p.2, &q.2)];
            let changed: Vec<usize> = (0..3)
                .filter(|&c| norm(cells[c].0) != norm(cells[c].1))
                .collect();
            let s = if changed.is_empty() {
                Status::Unchanged
            } else {
                Status::Changed
            };
            out.push((s, Some(x), Some(y), changed));
        }
    }
    for (k, rb) in &gb {
        let n = ga.get(k).map_or(0, Vec::len);
        out.extend(
            rb.iter()
                .skip(n)
                .map(|&y| (Status::Added, None, Some(y), vec![])),
        );
    }
    out.sort();
    out
}

fn summary(c: &Comparison) -> Vec<Row> {
    let mut v: Vec<Row> = c
        .rows()
        .iter()
        .map(|r| (r.status(), r.a(), r.b(), c.changed_pairs(r).collect()))
        .collect();
    v.sort();
    v
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn matches_the_naive_reference(ra in rows(), rb in rows(), trim: bool, case: bool) {
        let dir = TempDir::new("prop");
        let (pa, pb) = (dir.0.join("a.csv"), dir.0.join("b.csv"));
        write(&pa, &ra);
        write(&pb, &rb);
        let (a, b) = (Opened::open(&pa, Some(true)), Opened::open(&pb, Some(true)));
        let plan = ColumnPlan::by_name(&a.names(), &b.names(), &[]);
        let mut o = CompareOptions::new(plan, CompareKey::Columns(vec![0]));
        o.trim = trim;
        o.ignore_case = case;
        let ab = run(&a, &b, &o);
        prop_assert_eq!(summary(&ab), reference(&ra, &rb, trim, case));

        // Swapping the files swaps added and removed.
        let ba = run(&b, &a, &o);
        let swapped: Vec<Row> = {
            let mut v: Vec<Row> = summary(&ab).into_iter().map(|(s, x, y, ch)| {
                let s = match s { Status::Added => Status::Removed, Status::Removed => Status::Added, s => s };
                (s, y, x, ch)
            }).collect();
            v.sort();
            v
        };
        prop_assert_eq!(summary(&ba), swapped);
        prop_assert_eq!((ab.counts.added, ab.counts.removed), (ba.counts.removed, ba.counts.added));

        // A file against itself: nothing differs.
        let aa = run(&a, &a, &o);
        prop_assert_eq!(aa.counts.changed + aa.counts.added + aa.counts.removed, 0);
        prop_assert_eq!(aa.counts.unchanged + aa.empty_keys_a.len() as u64, ra.len() as u64);
    }
}

/// The 1 GB reference pair: the manifest, the time (< 60 s) and the peak heap (< 1.5 GB;
/// the mapped files are not counted). Run it in release:
/// `cargo test --release -p rowray-core --test compare -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/compare/1g"]
fn reference_pair_1g() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/compare/1g");
    let m: CompareManifest =
        gen_fixtures::manifest::read_json(&root.join("compare_manifest.json")).unwrap();
    let (a, b) = (
        Opened::open(&root.join("a.csv"), None),
        Opened::open(&root.join("b.csv"), None),
    );
    let mut o = manifest_options(&a, &b, &m);
    for pass in ["exact", "trim, case, tolerance 0.01"] {
        HEAP.reset_peak_usage();
        let before = HEAP.current_usage();
        let t = Instant::now();
        let c = run(&a, &b, &o);
        let took = t.elapsed();
        let peak = HEAP.peak_usage().saturating_sub(before);
        println!(
            "compare 1 GB pair ({pass}): {:.2} s, peak heap {} MB, result {} MB, {:?}",
            took.as_secs_f64(),
            peak >> 20,
            (HEAP.current_usage() - before) >> 20,
            c.counts
        );
        assert_matches_manifest(&a, &b, &m, &c, &o, pass != "exact");
        assert!(took.as_secs() < 60 && peak < 1_500_000_000);
        o.trim = true;
        o.ignore_case = true;
        o.tolerance = Some(Tolerance::Absolute(Decimal::new(1, 2)));
    }
}
