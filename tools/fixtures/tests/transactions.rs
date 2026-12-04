//! `transactions` files: determinism, golden bytes, and every manifest number recomputed
//! independently with the `csv` crate and `rust_decimal`.

mod common;

use common::*;
use gen_fixtures::manifest::{TransactionsManifest, manifest_path, read_json};
use gen_fixtures::{compare, transactions, variants};
use rust_decimal::Decimal;
use std::path::Path;

fn same_dir_contents(a: &Path, b: &Path) {
    let mut names: Vec<_> = std::fs::read_dir(a)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| e.file_name())
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for n in names {
        let (x, y) = (
            std::fs::read(a.join(&n)).unwrap(),
            std::fs::read(b.join(&n)).unwrap(),
        );
        assert!(x == y, "{n:?} differs between runs");
    }
}

#[test]
fn same_seed_gives_identical_bytes() {
    let t = TempDir::new("det");
    for run in ["1", "2"] {
        let dir = t.path(run);
        transactions::generate(&dir.join("t.csv"), 256 << 10, 7).unwrap();
        variants::generate(&dir.join("variants"), 7).unwrap();
        let o = compare::Opts {
            rows: 3_000,
            changes: 150,
            seed: 7,
        };
        compare::generate(&dir.join("compare"), o).unwrap();
    }
    for sub in ["", "variants", "compare"] {
        same_dir_contents(&t.path("1").join(sub), &t.path("2").join(sub));
    }
    // Another seed gives other bytes.
    transactions::generate(&t.path("t8.csv"), 256 << 10, 8).unwrap();
    assert_ne!(
        std::fs::read(t.path("1/t.csv")).unwrap(),
        std::fs::read(t.path("t8.csv")).unwrap()
    );
}

/// Small fixture compared byte for byte with the committed copy.
/// Regenerate on purpose with `GEN_FIXTURES_BLESS=1 cargo test -p gen-fixtures golden`.
#[test]
fn golden_small_fixture() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let t = TempDir::new("golden");
    let file = t.path("transactions_4k.csv");
    transactions::generate(&file, 4 << 10, 42).unwrap();
    let man = manifest_path(&file);
    let pairs = [
        (file.clone(), golden.join("transactions_4k.csv")),
        (man, golden.join("transactions_4k.csv.manifest.json")),
    ];
    if std::env::var_os("GEN_FIXTURES_BLESS").is_some() {
        for (new, old) in &pairs {
            std::fs::copy(new, old).unwrap();
        }
    }
    for (new, old) in &pairs {
        let (n, o) = (std::fs::read(new).unwrap(), std::fs::read(old).unwrap());
        assert!(n == o, "{} changed; bless only if intended", old.display());
    }
}

#[test]
fn manifest_matches_an_independent_count() {
    let t = TempDir::new("manifest");
    let file = t.path("t.csv");
    // About 10 000 rows: has embedded newlines, empty fees and both needles.
    let m = transactions::generate(&file, 2 << 20, 42).unwrap();
    assert_eq!(
        m,
        read_json::<TransactionsManifest>(&manifest_path(&file)).unwrap()
    );
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(m.bytes, bytes.len() as u64);
    assert_eq!(
        m.physical_lines,
        bytes.iter().filter(|&&b| b == b'\n').count() as u64
    );

    let recs = records(&bytes, b',');
    assert_eq!(recs[0], m.columns);
    let data = &recs[1..];
    assert_eq!(data.len() as u64, m.rows);
    assert!(data.iter().all(|r| r.len() == m.columns.len()));
    let nl = data
        .iter()
        .filter(|r| r.iter().any(|c| c.contains('\n')))
        .count();
    assert_eq!(nl as u64, m.rows_with_embedded_newline);
    assert!(nl > 0, "the file should contain quoted line breaks");

    for s in &m.sums {
        let c = m.columns.iter().position(|n| *n == s.column).unwrap();
        let mut sum = Decimal::ZERO;
        let (mut numeric, mut empty) = (0u64, 0u64);
        for r in data {
            if r[c].is_empty() {
                empty += 1;
            } else {
                sum += dec(&r[c]);
                numeric += 1;
            }
        }
        assert_eq!(sum, manifest_dec(&s.sum), "{}", s.column);
        assert_eq!(
            (numeric, empty),
            (s.numeric_count, s.empty_count),
            "{}",
            s.column
        );
    }
    assert!(m.sums.iter().any(|s| s.empty_count > 0));

    for n in &m.needles {
        let lower = n.needle.to_ascii_lowercase();
        let cells = data.iter().flatten();
        let cs = cells.clone().filter(|c| c.contains(&n.needle)).count() as u64;
        let ci = cells
            .filter(|c| c.to_ascii_lowercase().contains(&lower))
            .count() as u64;
        assert_eq!(
            (cs, ci),
            (n.cells, n.cells_case_insensitive),
            "{}",
            n.needle
        );
        assert!(n.cells > 0, "{}", n.needle);
    }
    let common = &m.needles[1];
    assert!(common.cells_case_insensitive > common.cells);

    // Values keep their stored form: leading-zero accounts and 2-decimal amounts exist.
    assert!(
        data.iter()
            .any(|r| r[2].starts_with('0') && r[2].len() == 8)
    );
    assert!(data.iter().any(|r| r[9].starts_with('-')));
    assert!(data.iter().any(|r| r[16].contains(", ")));
    assert!(data.iter().any(|r| r[16].contains('"')));
}
