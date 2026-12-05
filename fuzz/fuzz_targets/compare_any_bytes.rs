//! Any two files through the compare engine: no panic, and every row of each file is
//! accounted for (matched, only in one file, or an empty key). The first byte picks the
//! options; the second splits the rest into file A and file B.
#![no_main]

use std::path::PathBuf;

use libfuzzer_sys::fuzz_target;
use rowray_core::compare::{ColumnPlan, CompareKey, CompareOptions, Side, Tolerance, compare};
use rowray_core::{CancelToken, CsvSource, Decimal, OpenOptions, Progress, RowIndex};

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("rowray-fuzz-compare-{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp folder");
    d
}

/// Opens `bytes` as a file; `None` for what the loader refuses (empty, binary …).
fn open(name: &str, bytes: &[u8]) -> Option<(CsvSource, RowIndex)> {
    let path = dir().join(name);
    std::fs::write(&path, bytes).expect("write");
    let source = CsvSource::open(
        &path,
        &OpenOptions::default(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .ok()?;
    let index = RowIndex::build(
        source.bytes(),
        &source.dialect(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .ok()?;
    Some((source, index))
}

fuzz_target!(|data: &[u8]| {
    let [opts, split, rest @ ..] = data else {
        return;
    };
    let at = usize::from(*split).min(rest.len());
    let (Some((sa, ia)), Some((sb, ib))) = (open("a.csv", &rest[..at]), open("b.csv", &rest[at..]))
    else {
        return;
    };
    let width = |s: &CsvSource, i: &RowIndex| {
        rowray_core::compare::column_names(s.bytes(), i, s.dialect().delimiter).len()
    };
    let plan = ColumnPlan::by_position(width(&sa, &ia), width(&sb, &ib));
    let by_key = opts & 1 != 0 && !plan.pairs.is_empty();
    let key = if by_key {
        CompareKey::Columns(vec![0])
    } else {
        CompareKey::RowNumber
    };
    let mut options = CompareOptions::new(plan, key);
    options.trim = opts & 2 != 0;
    options.ignore_case = opts & 4 != 0;
    options.numbers = opts & 8 != 0;
    options.tolerance = match opts >> 4 & 3 {
        1 => Some(Tolerance::Absolute(Decimal::new(1, 2))),
        2 => Some(Tolerance::Percent(Decimal::new(5, 1))),
        _ => None,
    };
    let a = Side {
        source: &sa,
        index: &ia,
    };
    let b = Side {
        source: &sb,
        index: &ib,
    };
    let Ok(c) = compare(a, b, &options, &CancelToken::new(), &Progress::default()) else {
        return;
    };
    let n = c.counts;
    let matched = n.unchanged + n.changed;
    assert_eq!(
        matched + n.removed + c.empty_keys_a.len() as u64,
        ia.row_count(),
        "rows of A"
    );
    assert_eq!(
        matched + n.added + c.empty_keys_b.len() as u64,
        ib.row_count(),
        "rows of B"
    );
    assert_eq!(c.rows().len() as u64, matched + n.added + n.removed);
});
