//! Matches the rows of A and B by key (architecture.md §6, steps 2–4): a merge of the two
//! sorted `(hash, row)` tables, in parallel over ranges of the hash. Every hash hit is
//! checked on the real key bytes, so a hash collision never pairs different keys.

use rayon::prelude::*;

use super::keys::{KeyReader, KeySpec};
use super::{Duplicate, Text};
use crate::error::Error;
use crate::job::CancelToken;

/// Ranges of the hash (by its top bits) joined in parallel.
const PART_BITS: u32 = 10;
/// Runs joined between two cancel checks.
const CHECK_EVERY: usize = 4096;

/// Rows matched by key, and those left over.
#[derive(Debug, Default)]
pub(super) struct Joined {
    /// `(row in A, row in B)`.
    pub pairs: Vec<(u32, u32)>,
    pub removed: Vec<u32>,
    pub added: Vec<u32>,
    pub dup_a: Vec<Duplicate>,
    pub dup_b: Vec<Duplicate>,
    /// Removed (added) rows whose key B (A) has too, on fewer rows.
    pub extra_a: Vec<u32>,
    pub extra_b: Vec<u32>,
}

impl Joined {
    fn append(&mut self, mut other: Joined) {
        self.pairs.append(&mut other.pairs);
        self.removed.append(&mut other.removed);
        self.added.append(&mut other.added);
        self.dup_a.append(&mut other.dup_a);
        self.dup_b.append(&mut other.dup_b);
        self.extra_a.append(&mut other.extra_a);
        self.extra_b.append(&mut other.extra_b);
    }
}

/// Joins the sorted tables `ta` (A) and `tb` (B).
pub(super) fn join(
    a: &Text,
    b: &Text,
    spec: &KeySpec,
    ta: &[(u64, u32)],
    tb: &[(u64, u32)],
    cancel: &CancelToken,
) -> Result<Joined, Error> {
    let parts: Vec<Result<Joined, Error>> = (0..1u64 << PART_BITS)
        .into_par_iter()
        .map_init(
            || Merge {
                a,
                b,
                spec,
                reader: KeyReader::new(a, b),
                key_a: Vec::new(),
                key_b: Vec::new(),
                out: Joined::default(),
            },
            |m, p| {
                cancel.check()?;
                m.out = Joined::default();
                m.run(part(ta, p), part(tb, p), cancel)?;
                Ok(std::mem::take(&mut m.out))
            },
        )
        .collect();
    let mut all = Joined::default();
    for p in parts {
        all.append(p?);
    }
    Ok(all)
}

/// The entries of `table` whose hash starts with the bits `p`.
fn part(table: &[(u64, u32)], p: u64) -> &[(u64, u32)] {
    let shift = 64 - PART_BITS;
    let lo = table.partition_point(|e| e.0 >> shift < p);
    let hi = table.partition_point(|e| e.0 >> shift <= p);
    &table[lo..hi]
}

struct Merge<'t, 'a> {
    a: &'t Text<'a>,
    b: &'t Text<'a>,
    spec: &'t KeySpec,
    reader: KeyReader,
    key_a: Vec<u8>,
    key_b: Vec<u8>,
    out: Joined,
}

impl Merge<'_, '_> {
    fn run(
        &mut self,
        ta: &[(u64, u32)],
        tb: &[(u64, u32)],
        cancel: &CancelToken,
    ) -> Result<(), Error> {
        let (mut i, mut j, mut runs) = (0, 0, 0usize);
        while i < ta.len() || j < tb.len() {
            runs += 1;
            if runs % CHECK_EVERY == 0 {
                cancel.check()?;
            }
            let h = match (ta.get(i), tb.get(j)) {
                (Some(x), Some(y)) => x.0.min(y.0),
                (Some(x), None) => x.0,
                (None, Some(y)) => y.0,
                (None, None) => break,
            };
            let ie = i + ta[i..].iter().take_while(|e| e.0 == h).count();
            let je = j + tb[j..].iter().take_while(|e| e.0 == h).count();
            let (ra, rb) = (&ta[i..ie], &tb[j..je]);
            match (ra, rb) {
                ([x], []) => self.out.removed.push(x.1),
                ([], [y]) => self.out.added.push(y.1),
                ([x], [y]) if self.same_key(x.1, y.1) => self.out.pairs.push((x.1, y.1)),
                _ => self.group(ra, rb),
            }
            (i, j) = (ie, je);
        }
        Ok(())
    }

    fn same_key(&mut self, row_a: u32, row_b: u32) -> bool {
        self.reader
            .key(self.a, self.spec, false, row_a, &mut self.key_a);
        self.reader
            .key(self.b, self.spec, true, row_b, &mut self.key_b);
        self.key_a == self.key_b
    }

    /// Rows that share a hash: grouped by their real key, then paired in order of
    /// appearance. A key found more than once in a file is a duplicate.
    fn group(&mut self, ra: &[(u64, u32)], rb: &[(u64, u32)]) {
        let mut rows: Vec<(Vec<u8>, bool, u32)> = Vec::with_capacity(ra.len() + rb.len());
        for (side_b, run) in [(false, ra), (true, rb)] {
            let text = if side_b { self.b } else { self.a };
            for &(_, row) in run {
                let mut key = Vec::new();
                self.reader.key(text, self.spec, side_b, row, &mut key);
                rows.push((key, side_b, row));
            }
        }
        rows.sort_unstable();
        for same in rows.chunk_by(|x, y| x.0 == y.0) {
            // Sorted by side then row: A's rows first, each side in file order.
            let split = same.partition_point(|r| !r.1);
            let (in_a, in_b) = same.split_at(split);
            for (x, y) in in_a.iter().zip(in_b) {
                self.out.pairs.push((x.2, y.2));
            }
            let extra_a = in_a.iter().skip(in_b.len()).map(|r| r.2);
            let extra_b = in_b.iter().skip(in_a.len()).map(|r| r.2);
            if in_b.is_empty() {
                self.out.removed.extend(extra_a);
            } else {
                self.out.removed.extend(extra_a.clone());
                self.out.extra_a.extend(extra_a);
            }
            if in_a.is_empty() {
                self.out.added.extend(extra_b);
            } else {
                self.out.added.extend(extra_b.clone());
                self.out.extra_b.extend(extra_b);
            }
            for (list, rows) in [(&mut self.out.dup_a, in_a), (&mut self.out.dup_b, in_b)] {
                if let [first, _, ..] = rows {
                    list.push(Duplicate {
                        first_row: first.2,
                        count: rows.len() as u32,
                    });
                }
            }
        }
    }
}
