//! Counting distinct values in bounded memory (step 14, DECISIONS 023).
//!
//! Each value is hashed (xxh3, 64 bits). The counter keeps the `k` smallest distinct
//! hashes it has seen ("k minimum values"). While a column has at most `k` distinct values
//! nothing is dropped and the count is exact. Past that, the `k`-th smallest hash tells how
//! dense the hashes are, which estimates the count with a relative error of about
//! `1 / sqrt(k)` (≈ 0.8 % for `k` = 16 384). Counters of parts of a file merge exactly.

/// Distinct values of a column: a count, exact or estimated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DistinctCount {
    /// The count (estimated when `exact` is false).
    pub count: u64,
    /// `false` when there were more distinct values than the counter keeps.
    pub exact: bool,
}

/// The `k` smallest distinct hashes seen.
#[derive(Debug, Clone)]
pub(crate) struct Distinct {
    k: usize,
    /// Kept hashes; sorted and deduplicated after [`compact`](Self::compact), with new ones
    /// appended after that.
    buf: Vec<u64>,
    /// Some hash was dropped: only hashes up to `limit` are kept.
    truncated: bool,
    /// The largest kept hash once truncated.
    limit: u64,
}

impl Distinct {
    /// A counter that is exact up to `k` distinct values (`k` ≥ 2).
    pub(crate) fn new(k: usize) -> Self {
        Distinct {
            k: k.max(2),
            buf: Vec::new(),
            truncated: false,
            limit: u64::MAX,
        }
    }

    /// Counts a value by its hash.
    #[inline]
    pub(crate) fn add(&mut self, hash: u64) {
        if self.truncated && hash > self.limit {
            return;
        }
        self.buf.push(hash);
        if self.buf.len() >= 2 * self.k {
            self.compact();
        }
    }

    /// Adds every hash of `other` (a counter of another part of the same column).
    pub(crate) fn merge(&mut self, other: Distinct) {
        if other.truncated {
            self.limit = if self.truncated {
                self.limit.min(other.limit)
            } else {
                other.limit
            };
            self.truncated = true;
        }
        self.buf.extend(other.buf);
        self.compact();
    }

    /// Sorts, drops repeats and keeps the `k` smallest.
    fn compact(&mut self) {
        self.buf.sort_unstable();
        self.buf.dedup();
        if self.truncated {
            // Hashes above the limit may be missing from a merged part: drop them all.
            let keep = self.buf.partition_point(|&h| h <= self.limit);
            self.buf.truncate(keep);
        }
        if self.buf.len() > self.k {
            self.buf.truncate(self.k);
            self.truncated = true;
        }
        if self.truncated {
            // `buf` holds at least `k` ≥ 2 hashes here: each truncation keeps `k`, and a
            // merge only lowers the limit to a part's own `k`-th hash.
            self.limit = self.buf.last().copied().unwrap_or(u64::MAX);
        }
    }

    /// The count so far.
    pub(crate) fn count(&mut self) -> DistinctCount {
        self.compact();
        if !self.truncated {
            return DistinctCount {
                count: self.buf.len() as u64,
                exact: true,
            };
        }
        // KMV estimate (k − 1) / u, with u the k-th smallest hash as a fraction of the
        // hash range. A count of values, not money: a float is fine here.
        let k = self.buf.len().max(2) as f64;
        let u = (self.limit as f64 + 1.0) / 18_446_744_073_709_551_616.0;
        let estimate = ((k - 1.0) / u).round();
        DistinctCount {
            // Never below what was seen for sure.
            count: (estimate as u64).max(self.buf.len() as u64),
            exact: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xxhash_rust::xxh3::xxh3_64;

    fn hash(i: u64) -> u64 {
        xxh3_64(&i.to_le_bytes())
    }

    #[test]
    fn exact_up_to_k_with_repeats() {
        let mut d = Distinct::new(1000);
        for round in 0..5 {
            for i in 0..1000 {
                d.add(hash(i));
            }
            assert_eq!(d.count().count, 1000, "round {round}");
        }
        assert!(d.count().exact);
        let mut few = Distinct::new(1000);
        for i in 0..100_000 {
            few.add(hash(i % 7));
        }
        assert_eq!(
            few.count(),
            DistinctCount {
                count: 7,
                exact: true
            }
        );
        assert_eq!(Distinct::new(10).count().count, 0);
    }

    #[test]
    fn estimate_past_k_is_close() {
        for n in [5_000u64, 100_000, 1_000_000] {
            let mut d = Distinct::new(4096);
            for i in 0..n {
                d.add(hash(i));
                d.add(hash(i / 2));
            }
            let c = d.count();
            assert!(!c.exact);
            let err = (c.count as f64 - n as f64).abs() / n as f64;
            // 1/sqrt(4096) ≈ 1.6 %; 5 sigma.
            assert!(err < 0.08, "{n}: {} ({err})", c.count);
        }
    }

    #[test]
    fn merging_parts_equals_one_pass() {
        for (n, k) in [(500u64, 1000usize), (50_000, 1000), (3000, 1000)] {
            let mut one = Distinct::new(k);
            let mut parts: Vec<Distinct> = (0..4).map(|_| Distinct::new(k)).collect();
            for i in 0..n {
                // Every value goes to two parts: repeats across parts.
                let h = hash(i * 31 % n);
                one.add(h);
                parts[(i % 4) as usize].add(h);
                parts[((i + 1) % 4) as usize].add(h);
            }
            let mut merged = Distinct::new(k);
            for p in parts {
                merged.merge(p);
            }
            assert_eq!(merged.count(), one.count(), "{n}");
        }
    }
}
