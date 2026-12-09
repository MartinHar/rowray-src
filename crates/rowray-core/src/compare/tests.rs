//! Unit tests of the compare engine on small texts, with forced hash collisions.

use super::*;
use crate::dialect::detect_dialect;

struct File {
    text: Vec<u8>,
    index: RowIndex,
    delimiter: u8,
}

fn file(text: &str) -> File {
    let text = text.as_bytes().to_vec();
    let dialect = detect_dialect(&text);
    let index =
        RowIndex::build(&text, &dialect, &CancelToken::new(), &Progress::default()).unwrap();
    File {
        text,
        index,
        delimiter: dialect.delimiter,
    }
}

impl File {
    fn text(&self) -> Text<'_> {
        Text::new(crate::edit::Rows::new(
            &self.text,
            &self.index,
            self.delimiter,
        ))
        .unwrap()
    }

    fn names(&self) -> Vec<String> {
        column_names(&self.text, &self.index, self.delimiter)
    }
}

fn xxh3(k: &[u8]) -> u64 {
    xxhash_rust::xxh3::xxh3_64(k)
}

fn with_hash(a: &File, b: &File, o: &CompareOptions, hash: fn(&[u8]) -> u64) -> Comparison {
    let formats = vec![(NumberFormat::Dot, NumberFormat::Dot); o.columns.pairs.len()];
    let (cancel, progress) = (CancelToken::new(), Progress::default());
    let r = run(&a.text(), &b.text(), o, formats, hash, &cancel, &progress).unwrap();
    assert_eq!(progress.fraction(), 1.0);
    r
}

fn by_key(a: &File, b: &File, keys: &[usize]) -> CompareOptions {
    let plan = ColumnPlan::by_name(&a.names(), &b.names(), &[]);
    CompareOptions::new(plan, CompareKey::Columns(keys.to_vec()))
}

/// `(status, a, b, changed pairs)` of one row.
type Summary = (Status, Option<u64>, Option<u64>, Vec<usize>);

fn summary(c: &Comparison) -> Vec<Summary> {
    c.rows()
        .iter()
        .map(|r| (r.status(), r.a(), r.b(), c.changed_pairs(r).collect()))
        .collect()
}

use Status::{Added, Changed, Removed, Unchanged};

#[test]
fn matches_by_key_in_any_order_and_places_added_rows() {
    let a = file("id,name,amount\n1,ann,10\n2,bob,20\n3,cy,30\n");
    let b = file("amount,id,name\n30,3,cy\n10,1,ann\n99,9,new\n21,2,bob\n");
    let c = with_hash(&a, &b, &by_key(&a, &b, &[0]), xxh3);
    assert_eq!(
        summary(&c),
        [
            (Unchanged, Some(0), Some(1), vec![]),
            (Added, None, Some(2), vec![]),
            (Changed, Some(1), Some(3), vec![2]),
            (Unchanged, Some(2), Some(0), vec![]),
        ]
    );
    assert_eq!(
        c.counts,
        Counts {
            unchanged: 2,
            changed: 1,
            removed: 0,
            added: 1
        }
    );
    assert_eq!(c.changed_per_pair, [0, 0, 1]);
    assert!(c.is_changed(&c.rows()[2], 2) && !c.is_changed(&c.rows()[2], 1));
}

#[test]
fn removed_rows_keep_their_place_in_a() {
    let a = file("id\n1\n2\n3\n");
    let b = file("id\n0\n1\n9\n3\n");
    let c = with_hash(&a, &b, &by_key(&a, &b, &[0]), xxh3);
    assert_eq!(
        summary(&c),
        [
            (Added, None, Some(0), vec![]),
            (Unchanged, Some(0), Some(1), vec![]),
            (Added, None, Some(2), vec![]),
            (Removed, Some(1), None, vec![]),
            (Unchanged, Some(2), Some(3), vec![]),
        ]
    );
    // Keys found in one file only.
    assert!(c.extra_a.is_empty() && c.extra_b.is_empty());
}

#[test]
fn duplicates_pair_in_order_and_empty_keys_are_listed() {
    let a = file("id,v\nk,a1\nk,a2\nk,a3\n,e\nz,1\n");
    let b = file("id,v\nk,a1\n,f\nk,b2\nz,1\nz,2\n");
    let c = with_hash(&a, &b, &by_key(&a, &b, &[0]), xxh3);
    assert_eq!(
        summary(&c),
        [
            (Unchanged, Some(0), Some(0), vec![]),
            (Changed, Some(1), Some(2), vec![1]),
            (Removed, Some(2), None, vec![]),
            (Unchanged, Some(4), Some(3), vec![]),
            (Added, None, Some(4), vec![]),
        ]
    );
    // Both left-over rows have their key in the other file, on fewer rows.
    assert_eq!(
        (c.extra_a.as_slice(), c.extra_b.as_slice()),
        (&[2][..], &[4][..])
    );
    assert_eq!(
        c.duplicates_a,
        [Duplicate {
            first_row: 0,
            count: 3
        }]
    );
    assert_eq!(
        c.duplicates_b,
        [
            Duplicate {
                first_row: 0,
                count: 2
            },
            Duplicate {
                first_row: 3,
                count: 2
            }
        ]
    );
    assert_eq!(
        (c.empty_keys_a.as_slice(), c.empty_keys_b.as_slice()),
        (&[3][..], &[1][..])
    );
}

#[test]
fn forced_hash_collisions_give_the_same_result() {
    let a = file("id,k2,v\n1,x,a\n2,x,b\n2,x,b\n3,y,c\n4,x,d\n,,e\n7,x,g\n");
    let b = file("id,k2,v\n4,x,D\n2,x,b\n1,x,a\n5,x,e\n2,x,z\n7,X,g\n3,y,c\n");
    for keys in [&[0][..], &[0, 1]] {
        let mut o = by_key(&a, &b, keys);
        for case in [false, true] {
            o.ignore_case = case;
            let good = with_hash(&a, &b, &o, xxh3);
            for bad in [
                |_: &[u8]| 7,
                |k: &[u8]| xxh3(k) & 1,
                |k: &[u8]| xxh3(k) << 63,
            ] {
                let c = with_hash(&a, &b, &o, bad);
                assert_eq!(summary(&c), summary(&good));
                assert_eq!(c.counts, good.counts);
                assert_eq!(c.duplicates_a, good.duplicates_a);
                assert_eq!(c.duplicates_b, good.duplicates_b);
                assert_eq!(c.empty_keys_a, good.empty_keys_a);
            }
        }
    }
}

#[test]
fn key_normalisation_follows_the_options() {
    let a = file("id,v\n Ab ,1\n");
    let b = file("id,v\nab,1\n");
    let mut o = by_key(&a, &b, &[0]);
    assert_eq!(with_hash(&a, &b, &o, xxh3).counts.added, 1);
    o.trim = true;
    assert_eq!(with_hash(&a, &b, &o, xxh3).counts.added, 1);
    o.ignore_case = true;
    let c = with_hash(&a, &b, &o, xxh3);
    assert_eq!((c.counts.unchanged, c.counts.added), (1, 0));
}

#[test]
fn row_number_mode_pairs_by_place() {
    let a = file("x\n1\n2\n3\n");
    let b = file("x\n1\n5\n");
    let plan = ColumnPlan::by_position(1, 1);
    let c = with_hash(
        &a,
        &b,
        &CompareOptions::new(plan, CompareKey::RowNumber),
        xxh3,
    );
    assert_eq!(
        summary(&c),
        [
            (Unchanged, Some(0), Some(0), vec![]),
            (Changed, Some(1), Some(1), vec![0]),
            (Removed, Some(2), None, vec![]),
        ]
    );
}

#[test]
fn ignored_columns_and_missing_fields() {
    let a = file("id,a,b\n1,x,y\n2,x,y\n3,x,\n");
    let b = file("id,a,b\n1,Q,y\n2,x\n3,x,\n");
    let mut o = by_key(&a, &b, &[0]);
    o.ignored = vec![1];
    let c = with_hash(&a, &b, &o, xxh3);
    // Row 2 of B lacks field `b`: that differs even from an empty value.
    assert_eq!(c.counts.changed, 1);
    assert_eq!(c.changed_pairs(&c.rows()[1]).collect::<Vec<_>>(), [2]);
    assert_eq!((c.broken_a, c.broken_b), (0, 1));
}

#[test]
fn wide_files_use_several_mask_words() {
    let header: Vec<String> = (0..130).map(|i| format!("c{i}")).collect();
    let row = |v: &str| format!("{}{v}", "0,".repeat(129));
    let a = file(&format!("{}\n{}\n", header.join(","), row("a")));
    let b = file(&format!("{}\n{}\n", header.join(","), row("b")));
    let c = with_hash(&a, &b, &by_key(&a, &b, &[0]), xxh3);
    assert_eq!(c.changed_pairs(&c.rows()[0]).collect::<Vec<_>>(), [129]);
}

#[test]
fn bad_keys_are_refused() {
    let a = file("id\n1\n");
    let (cancel, progress) = (CancelToken::new(), Progress::default());
    let mut o = by_key(&a, &a, &[]);
    let r = run(&a.text(), &a.text(), &o, vec![], xxh3, &cancel, &progress);
    assert!(matches!(r, Err(Error::NoKeyColumns)));
    o.key = CompareKey::Columns(vec![3]);
    let r = run(&a.text(), &a.text(), &o, vec![], xxh3, &cancel, &progress);
    assert!(matches!(r, Err(Error::KeyColumnMissing)));
    cancel.cancel();
    o.key = CompareKey::Columns(vec![0]);
    let r = run(&a.text(), &a.text(), &o, vec![], xxh3, &cancel, &progress);
    assert!(matches!(r, Err(Error::Cancelled)));
}
