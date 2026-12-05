//! Compares the cells of matched rows (architecture.md §6, step 3). Normalisation order:
//! trim → ignore case → numbers as numbers → tolerance.

use rayon::prelude::*;

use super::keys::normalised;
use super::{DiffRow, Status, Text, Tolerance};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::number::{Number, NumberFormat, Reading, read_number};
use crate::record::{FieldParser, Record};
use rust_decimal::Decimal;

/// Row pairs per unit of work.
const CHUNK_PAIRS: usize = 16_384;

/// How two cells are compared.
pub(super) struct Rules {
    /// `(field in A, field in B)` of every column pair; `None` when ignored.
    pub fields: Vec<Option<(usize, usize)>>,
    pub trim: bool,
    pub fold: bool,
    /// Compare cells that read as numbers by value.
    pub numbers: bool,
    pub tolerance: Option<Tolerance>,
    /// Number format of each column pair in A and in B (used with `numbers`).
    pub formats: Vec<(NumberFormat, NumberFormat)>,
}

impl Rules {
    /// Words of the changed-column bitmask of one row.
    pub fn words(&self) -> usize {
        self.fields.len().div_ceil(64).max(1)
    }

    /// `true` when cell `a` of A and `b` of B count as the same for column pair `k`.
    /// A field a broken row lacks (`None`) only equals another missing field.
    fn same(&self, k: usize, a: Option<&[u8]>, b: Option<&[u8]>, scratch: &mut Scratch) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            return a.is_none() && b.is_none();
        };
        if a == b {
            return true;
        }
        let (a, b) = if self.trim {
            (a.trim_ascii(), b.trim_ascii())
        } else {
            (a, b)
        };
        if self.numbers {
            let (fa, fb) = self.formats.get(k).copied().unwrap_or_default();
            if let (Reading::Number(x), Reading::Number(y)) =
                (read_number(a, fa), read_number(b, fb))
            {
                return self.same_number(&x, &y);
            }
        }
        let a = normalised(a, false, self.fold, &mut scratch.a);
        let b = normalised(b, false, self.fold, &mut scratch.b);
        a == b
    }

    fn same_number(&self, x: &Number, y: &Number) -> bool {
        if x.currency != y.currency {
            return false;
        }
        let Some(diff) = x.value.checked_sub(y.value).map(|d| d.abs()) else {
            return false;
        };
        match self.tolerance {
            None => diff.is_zero(),
            Some(Tolerance::Absolute(t)) => diff <= t.abs(),
            Some(Tolerance::Percent(p)) => x
                .value
                .abs()
                .checked_mul(p.abs())
                .and_then(|m| m.checked_div(Decimal::ONE_HUNDRED))
                .is_some_and(|limit| diff <= limit),
        }
    }
}

#[derive(Default)]
struct Scratch {
    a: Vec<u8>,
    b: Vec<u8>,
}

/// Matched rows with their status, changed-column bitmasks and changes per column.
#[derive(Debug, Default)]
pub(super) struct Cells {
    pub rows: Vec<DiffRow>,
    /// [`Rules::words`] words per changed row, in the order of `DiffRow::mask`.
    pub masks: Vec<u64>,
    pub per_pair: Vec<u64>,
}

/// Compares every pair (sorted by A row, so both files are read mostly in order).
pub(super) fn compare_pairs(
    a: &Text,
    b: &Text,
    rules: &Rules,
    pairs: &[(u32, u32)],
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Cells, Error> {
    let words = rules.words();
    let parts: Vec<Result<Cells, Error>> = pairs
        .par_chunks(CHUNK_PAIRS)
        .map_init(
            || {
                let parsers = (FieldParser::new(a.delimiter), FieldParser::new(b.delimiter));
                (
                    parsers,
                    Record::default(),
                    Record::default(),
                    Scratch::default(),
                )
            },
            |((pa, pb), ra, rb, scratch), chunk| {
                cancel.check()?;
                let mut out = Cells {
                    rows: Vec::with_capacity(chunk.len()),
                    masks: Vec::new(),
                    per_pair: vec![0; rules.fields.len()],
                };
                let mut mask = vec![0u64; words];
                for &(row_a, row_b) in chunk {
                    a.parse(row_a, pa, ra);
                    b.parse(row_b, pb, rb);
                    mask.fill(0);
                    for (k, f) in rules.fields.iter().enumerate() {
                        let Some((fa, fb)) = *f else { continue };
                        if !rules.same(k, ra.get(fa), rb.get(fb), scratch) {
                            mask[k / 64] |= 1 << (k % 64);
                            out.per_pair[k] += 1;
                        }
                    }
                    let changed = mask.iter().any(|&w| w != 0);
                    let at = out.masks.len() / words;
                    if changed {
                        out.masks.extend_from_slice(&mask);
                    }
                    out.rows.push(DiffRow {
                        a: row_a,
                        b: row_b,
                        status: if changed {
                            Status::Changed
                        } else {
                            Status::Unchanged
                        },
                        mask: if changed { at as u32 } else { u32::MAX },
                    });
                }
                progress.add(2 * chunk.len() as u64);
                Ok(out)
            },
        )
        .collect();
    let mut all = Cells {
        rows: Vec::with_capacity(pairs.len()),
        masks: Vec::new(),
        per_pair: vec![0; rules.fields.len()],
    };
    for part in parts {
        let part = part?;
        let offset = (all.masks.len() / words) as u32;
        all.rows.extend(part.rows.into_iter().map(|mut r| {
            if r.mask != u32::MAX {
                r.mask += offset;
            }
            r
        }));
        all.masks.extend_from_slice(&part.masks);
        for (t, n) in all.per_pair.iter_mut().zip(part.per_pair) {
            *t += n;
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(trim: bool, fold: bool, numbers: bool, tolerance: Option<Tolerance>) -> Rules {
        Rules {
            fields: vec![Some((0, 0))],
            trim,
            fold,
            numbers,
            tolerance,
            formats: vec![(NumberFormat::Dot, NumberFormat::Dot)],
        }
    }

    fn same(r: &Rules, a: &str, b: &str) -> bool {
        r.same(
            0,
            Some(a.as_bytes()),
            Some(b.as_bytes()),
            &mut Scratch::default(),
        )
    }

    #[test]
    fn exact_by_default() {
        let r = rules(false, false, false, None);
        assert!(same(&r, "abc", "abc"));
        assert!(!same(&r, "abc", "ABC"));
        assert!(!same(&r, "1.50", "1.5"));
        assert!(!same(&r, " x", "x"));
        assert!(r.same(0, None, None, &mut Scratch::default()));
        assert!(!r.same(0, None, Some(b""), &mut Scratch::default()));
    }

    #[test]
    fn each_rule_on_its_own() {
        assert!(same(&rules(true, false, false, None), " x\t", "x"));
        assert!(!same(&rules(true, false, false, None), "X", "x"));
        assert!(same(&rules(false, true, false, None), "Ärger", "äRGER"));
        let n = rules(false, false, true, None);
        assert!(same(&n, "1.50", "1.5"));
        assert!(same(&n, "$1,000", "$1000.00"));
        assert!(!same(&n, "$100", "€100"));
        assert!(!same(&n, "100", "100.01"));
        assert!(!same(&n, "007", "7"), "IDs stay text");
    }

    #[test]
    fn tolerance_absolute_and_percent() {
        let abs = rules(
            false,
            false,
            true,
            Some(Tolerance::Absolute(Decimal::new(1, 2))),
        );
        assert!(same(&abs, "10.00", "10.01"));
        assert!(same(&abs, "10.01", "10.00"));
        assert!(!same(&abs, "10.00", "10.02"));
        let pct = rules(false, false, true, Some(Tolerance::Percent(Decimal::ONE)));
        assert!(same(&pct, "200", "202"));
        assert!(!same(&pct, "200", "202.01"));
        assert!(!same(&pct, "0", "0.001"));
        assert!(!same(&pct, "x", "y"));
    }
}
