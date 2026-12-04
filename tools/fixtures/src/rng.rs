//! Small deterministic PRNG (SplitMix64). No dependency, stable across platforms and versions,
//! so a seed always gives the same bytes.

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// SplitMix64 finaliser: a good 64-bit hash of `z`.
pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(GOLDEN);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Generator state.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// Independent stream for item `i` of stream `stream` under `seed`.
    pub fn new(seed: u64, stream: u64, i: u64) -> Self {
        Rng(mix(seed ^ mix(stream ^ mix(i))))
    }

    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(GOLDEN);
        mix(self.0)
    }

    /// Uniform in `0..n` (`n > 0`; returns 0 for `n == 0`).
    pub fn below(&mut self, n: u64) -> u64 {
        ((u128::from(self.next_u64()) * u128::from(n)) >> 64) as u64
    }

    /// Uniform in `lo..=hi`.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        let span = hi.abs_diff(lo) + 1;
        lo.wrapping_add(self.below(span) as i64)
    }

    /// True with probability `num / den`.
    pub fn chance(&mut self, num: u64, den: u64) -> bool {
        self.below(den) < num
    }

    /// A random element of a non-empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        // Pools are non-empty constants; `below(len)` is always a valid index.
        &items[self.below(items.len() as u64) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_inputs_same_numbers() {
        let a: Vec<u64> = (0..5).map(|_| Rng::new(42, 1, 7).next_u64()).collect();
        assert!(a.windows(2).all(|w| w[0] == w[1]));
        assert_ne!(Rng::new(42, 1, 7).next_u64(), Rng::new(42, 1, 8).next_u64());
        assert_ne!(Rng::new(42, 1, 7).next_u64(), Rng::new(43, 1, 7).next_u64());
    }

    #[test]
    fn known_value_is_stable() {
        // Guards against accidental changes to the generator (would change every fixture).
        assert_eq!(mix(0), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn bounds() {
        let mut r = Rng::new(1, 2, 3);
        for _ in 0..10_000 {
            assert!(r.below(7) < 7);
            let v = r.range(-5, 5);
            assert!((-5..=5).contains(&v));
        }
    }
}
