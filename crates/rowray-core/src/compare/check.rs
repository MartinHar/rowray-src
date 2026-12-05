//! Before comparing: duplicate and empty keys of both files (shown on the setup screen, so
//! they are known before the results), and a suggested key column.

use std::collections::HashSet;

use super::{ColumnPlan, CompareKey, CompareOptions, Duplicate, Side, Text, join, key_spec, keys};
use crate::error::Error;
use crate::index::RowIndex;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// Rows of A looked at by [`suggest_key`].
pub const SUGGEST_SAMPLE: u64 = 1000;

/// Keys that can't be matched one to one, per file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyCheck {
    /// Keys found more than once in A (sorted by first row).
    pub duplicates_a: Vec<Duplicate>,
    /// Keys found more than once in B.
    pub duplicates_b: Vec<Duplicate>,
    /// Data rows of A whose key is empty.
    pub empty_a: Vec<u32>,
    /// Data rows of B whose key is empty.
    pub empty_b: Vec<u32>,
}

/// Finds the duplicate and empty keys of `a` and `b` for the key and options of
/// `options`, as [`compare`](super::compare) would (nothing to find when matching by row
/// number). Progress counts rows read.
///
/// # Errors
/// As [`compare`](super::compare).
pub fn check_keys(
    a: Side,
    b: Side,
    options: &CompareOptions,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<KeyCheck, Error> {
    let ta = Text::new(a.source.bytes(), a.index, a.source.dialect().delimiter)?;
    let tb = Text::new(b.source.bytes(), b.index, b.source.dialect().delimiter)?;
    progress.reset(u64::from(ta.rows) + u64::from(tb.rows));
    if options.key == CompareKey::RowNumber {
        progress.add(progress.total());
        return Ok(KeyCheck::default());
    }
    let spec = key_spec(options, xxhash_rust::xxh3::xxh3_64)?;
    let (table_a, table_b) = rayon::join(
        || keys::key_table(&ta, &spec, false, cancel, progress),
        || keys::key_table(&tb, &spec, true, cancel, progress),
    );
    let (table_a, table_b) = (table_a?, table_b?);
    let mut in_a = join::join(&ta, &tb, &spec, &table_a.entries, &[], cancel)?;
    let mut in_b = join::join(&ta, &tb, &spec, &[], &table_b.entries, cancel)?;
    in_a.dup_a.sort_unstable_by_key(|d| d.first_row);
    in_b.dup_b.sort_unstable_by_key(|d| d.first_row);
    Ok(KeyCheck {
        duplicates_a: in_a.dup_a,
        duplicates_b: in_b.dup_b,
        empty_a: table_a.empty,
        empty_b: table_b.empty,
    })
}

/// A column pair (index into `plan.pairs`) that looks like a key: filled and distinct in at
/// least 95 % of the first [`SUGGEST_SAMPLE`] rows of A (the setup screen then shows the
/// exact duplicates). Names like `id`, `…_id`, `key`, `ref` come first,
/// then the leftmost. `None` if no column qualifies.
pub fn suggest_key(
    bytes: &[u8],
    index: &RowIndex,
    delimiter: u8,
    plan: &ColumnPlan,
    names_a: &[String],
) -> Option<usize> {
    let rows = index.row_count().min(SUGGEST_SAMPLE);
    let mut seen: Vec<HashSet<Vec<u8>>> = vec![HashSet::new(); plan.pairs.len()];
    let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
    for row in 0..rows {
        let raw = index
            .row_range(row)
            .and_then(|r| bytes.get(r))
            .unwrap_or(&[]);
        parser.parse(raw, &mut record);
        for (k, p) in plan.pairs.iter().enumerate() {
            let cell = record.get(p.a).unwrap_or(&[]).trim_ascii();
            if !cell.is_empty() && !seen[k].contains(cell) {
                seen[k].insert(cell.to_vec());
            }
        }
    }
    // Filled and distinct in at least 95 % of the sample.
    let ok: Vec<bool> = seen
        .iter()
        .map(|s| rows > 0 && s.len() as u64 * 100 >= rows * 95)
        .collect();
    let rank = |k: usize| {
        let name = names_a
            .get(plan.pairs[k].a)
            .map(|n| n.trim().to_lowercase())
            .unwrap_or_default();
        if name == "id" {
            0
        } else if name.ends_with("_id") || name.ends_with(" id") || name.ends_with("id") {
            1
        } else if ["key", "ref", "code", "number", "no"]
            .iter()
            .any(|w| name.contains(w))
        {
            2
        } else {
            3
        }
    };
    (0..plan.pairs.len())
        .filter(|&k| ok[k])
        .min_by_key(|&k| (rank(k), k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::detect_dialect;

    #[test]
    fn suggests_a_unique_filled_column_with_a_key_name_first() {
        let text = b"name,code,txn_id,x\na,1,7,q\nb,2,8,q\nc,3,9,r\n";
        let d = detect_dialect(text);
        let index = RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap();
        let names: Vec<String> = ["name", "code", "txn_id", "x"].map(String::from).to_vec();
        let plan = ColumnPlan::by_position(4, 4);
        assert_eq!(suggest_key(text, &index, b',', &plan, &names), Some(2));
        let text = b"name,x\na,q\n,q\nb,q\n";
        let index = RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap();
        let plan = ColumnPlan::by_position(2, 2);
        assert_eq!(suggest_key(text, &index, b',', &plan, &names), None);
    }
}
