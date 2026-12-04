//! The compare manifest is recomputed with a naive key-based diff of the two files.

mod common;

use common::*;
use gen_fixtures::compare::{self, Opts};
use gen_fixtures::manifest::{ChangedCell, CompareManifest, KeyRef, read_json};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

/// What a slow, obvious compare finds.
struct Naive {
    removed: Vec<KeyRef>,
    added: Vec<KeyRef>,
    changed: Vec<ChangedCell>,
    unchanged: u64,
    dup_a: Vec<(String, u64)>,
    dup_b: Vec<(String, u64)>,
    empty_a: Vec<u64>,
    empty_b: Vec<u64>,
}

fn kind(a: &str, b: &str) -> &'static str {
    let num = |s: &str| Decimal::from_str_exact(s).ok();
    if a.to_lowercase() == b.to_lowercase() {
        "case_only"
    } else if a.trim() == b.trim() {
        "space_only"
    } else if let (Some(x), Some(y)) = (num(a), num(b)) {
        if x == y {
            "numeric_format"
        } else if (x - y).abs() == Decimal::new(1, 2) {
            "small_delta"
        } else {
            "value"
        }
    } else {
        "value"
    }
}

type Groups = BTreeMap<String, Vec<Vec<String>>>;

fn group(data: &[Vec<String>], key: usize) -> (Groups, Vec<u64>) {
    let (mut g, mut empty) = (Groups::new(), Vec::new());
    for (k, r) in data.iter().enumerate() {
        if r[key].is_empty() {
            empty.push(k as u64);
        } else {
            g.entry(r[key].clone()).or_default().push(r.clone());
        }
    }
    (g, empty)
}

fn dups(g: &Groups) -> Vec<(String, u64)> {
    g.iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, v)| (k.clone(), v.len() as u64))
        .collect()
}

fn naive(a: &[Vec<String>], b: &[Vec<String>], m: &CompareManifest) -> Naive {
    // Column of B for each column of A, by name through the mapping.
    let b_name = |a: &str| {
        m.column_mapping
            .iter()
            .find(|c| c.a == a)
            .map_or(a.to_owned(), |c| c.b.clone())
    };
    let to_b: Vec<usize> = m
        .columns_a
        .iter()
        .map(|n| m.columns_b.iter().position(|x| *x == b_name(n)).unwrap())
        .collect();
    let (ga, empty_a) = group(a, 0);
    let (gb, empty_b) = group(b, to_b[0]);
    let mut n = Naive {
        removed: vec![],
        added: vec![],
        changed: vec![],
        unchanged: 0,
        dup_a: dups(&ga),
        dup_b: dups(&gb),
        empty_a,
        empty_b,
    };
    for (key, rows_a) in &ga {
        let rows_b = gb.get(key).map_or(&[][..], |v| &v[..]);
        for (occ, ra) in rows_a.iter().enumerate() {
            let Some(rb) = rows_b.get(occ) else {
                n.removed.push(KeyRef {
                    key: key.clone(),
                    occurrence: occ as u64 + 1,
                });
                continue;
            };
            let before = n.changed.len();
            for (c, name) in m.columns_a.iter().enumerate() {
                let (va, vb) = (&ra[c], &rb[to_b[c]]);
                if va != vb {
                    n.changed.push(ChangedCell {
                        key: key.clone(),
                        column: name.clone(),
                        a: va.clone(),
                        b: vb.clone(),
                        kind: kind(va, vb).to_owned(),
                    });
                }
            }
            n.unchanged += u64::from(n.changed.len() == before);
        }
    }
    for (key, rows_b) in &gb {
        let in_a = ga.get(key).map_or(0, Vec::len);
        for occ in in_a..rows_b.len() {
            n.added.push(KeyRef {
                key: key.clone(),
                occurrence: occ as u64 + 1,
            });
        }
    }
    n
}

fn sorted<T: Ord + Clone>(v: &[T]) -> Vec<T> {
    let mut v = v.to_vec();
    v.sort();
    v
}

#[test]
fn manifest_matches_a_naive_compare() {
    let t = TempDir::new("compare");
    let m = compare::generate(
        t.root(),
        Opts {
            rows: 4_000,
            changes: 200,
            seed: 42,
        },
    )
    .unwrap();
    assert_eq!(
        m,
        read_json::<CompareManifest>(&t.path("compare_manifest.json")).unwrap()
    );
    let a = records(&std::fs::read(t.path("a.csv")).unwrap(), b',');
    let b = records(&std::fs::read(t.path("b.csv")).unwrap(), b',');
    assert_eq!(a[0], m.columns_a);
    assert_eq!(b[0], m.columns_b);
    assert_ne!(a[0], b[0]);
    let (a, b) = (&a[1..], &b[1..]);
    assert_eq!((a.len() as u64, b.len() as u64), (m.rows_a, m.rows_b));

    let n = naive(a, b, &m);
    assert_eq!(sorted(&n.removed), sorted(&m.removed));
    assert_eq!(sorted(&n.added), sorted(&m.added));
    assert_eq!(sorted(&n.changed), sorted(&m.changed));
    assert_eq!(n.unchanged, m.unchanged_rows);
    let md = |d: &[gen_fixtures::manifest::DuplicateKey]| {
        sorted(
            &d.iter()
                .map(|d| (d.key.clone(), d.count))
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(n.dup_a, md(&m.duplicate_keys_a));
    assert_eq!(n.dup_b, md(&m.duplicate_keys_b));
    assert_eq!(n.empty_a, m.empty_key_records_a);
    assert_eq!(n.empty_b, m.empty_key_records_b);

    // Every kind of difference is present.
    for k in [
        "value",
        "case_only",
        "space_only",
        "numeric_format",
        "small_delta",
    ] {
        assert!(m.changed.iter().any(|c| c.kind == k), "no {k} change");
    }
    assert!(m.removed.iter().any(|r| r.occurrence == 1));
    assert!(m.removed.iter().any(|r| r.occurrence == 2));
    assert!(m.added.iter().any(|r| r.occurrence == 1));
    assert!(m.added.iter().any(|r| r.occurrence == 2));
    assert_eq!(
        (m.empty_key_records_a.len(), m.empty_key_records_b.len()),
        (1, 1)
    );

    // Rows in B are not in A's order.
    let keys_b: Vec<u64> = b.iter().filter_map(|r| r[0].parse().ok()).collect();
    assert!(
        keys_b
            .windows(2)
            .any(|w| w[0] > w[1] && w[0] < compare::ADDED_ID_BASE)
    );
}
