//! CPython's `random.Random(seed)` - MT19937 with `getrandbits`-based `randint` and the
//! two-word `random()` - because every compat draw goes through it.

use super::*;

// ---------------------------------------------------------------------------
// CPython random.Random
// ---------------------------------------------------------------------------

pub(crate) const MT_N: usize = 624;
pub(crate) const MT_M: usize = 397;
pub(crate) const MATRIX_A: u32 = 0x9908_b0df;
pub(crate) const UPPER_MASK: u32 = 0x8000_0000;
pub(crate) const LOWER_MASK: u32 = 0x7fff_ffff;

/// CPython's `random.Random` (MT19937, int seeding, `getrandbits`-based `randint`).
///
/// This is not the map's RNG; it is the oracle's Python stream, and every compat action draw
/// (`wisp_pick`, `gamble_pick`, `supply_pick`, `roll_h0ax`, high/cheap shops, kill gold, dice)
/// consumes it in the same order as `ordr/env.py` + `ordr/episode.py`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PyRandom {
    pub(crate) mt: Vec<u32>,
    pub(crate) mti: usize,
}

impl PyRandom {
    /// `random.Random(seed)` for a non-negative integer seed (`random_seed` -> `init_by_array`).
    pub fn new(seed: u64) -> Self {
        let mut key = Vec::new();
        let mut n = seed;
        while n != 0 {
            key.push((n & 0xffff_ffff) as u32);
            n >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut rng = Self {
            mt: vec![0; MT_N],
            mti: MT_N,
        };
        rng.init_genrand(19_650_218);
        rng.init_by_array(&key);
        rng
    }

    pub(crate) fn init_genrand(&mut self, seed: u32) {
        self.mt[0] = seed;
        for index in 1..MT_N {
            let prev = self.mt[index - 1];
            self.mt[index] = 1_812_433_253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(index as u32);
        }
        self.mti = MT_N;
    }

    pub(crate) fn init_by_array(&mut self, key: &[u32]) {
        let mut i = 1usize;
        let mut j = 0usize;
        let mut k = MT_N.max(key.len());
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= MT_N {
                self.mt[0] = self.mt[MT_N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
            k -= 1;
        }
        let mut k = MT_N - 1;
        while k > 0 {
            let prev = self.mt[i - 1];
            self.mt[i] = (self.mt[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= MT_N {
                self.mt[0] = self.mt[MT_N - 1];
                i = 1;
            }
            k -= 1;
        }
        self.mt[0] = 0x8000_0000;
        self.mti = MT_N;
    }

    /// One tempered MT19937 output word.
    pub fn genrand_uint32(&mut self) -> u32 {
        if self.mti >= MT_N {
            for kk in 0..(MT_N - MT_M) {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] = self.mt[kk + MT_M] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            for kk in (MT_N - MT_M)..(MT_N - 1) {
                let y = (self.mt[kk] & UPPER_MASK) | (self.mt[kk + 1] & LOWER_MASK);
                self.mt[kk] =
                    self.mt[kk + MT_M - MT_N] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            }
            let y = (self.mt[MT_N - 1] & UPPER_MASK) | (self.mt[0] & LOWER_MASK);
            self.mt[MT_N - 1] =
                self.mt[MT_M - 1] ^ (y >> 1) ^ if y & 1 != 0 { MATRIX_A } else { 0 };
            self.mti = 0;
        }
        let mut y = self.mt[self.mti];
        self.mti += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// `getrandbits(k)` for `k <= 32` (the only width `randrange`/`choice` need here).
    pub fn getrandbits(&mut self, k: u32) -> u64 {
        debug_assert!(k <= 32);
        u64::from(self.genrand_uint32() >> (32 - k))
    }

    /// `_randbelow(n)`: rejection sampling on `getrandbits(n.bit_length())`.
    pub fn randbelow(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0);
        let k = 64 - n.leading_zeros();
        loop {
            let r = self.getrandbits(k);
            if r < n {
                return r;
            }
        }
    }

    /// `randint(a, b)` = `a + _randbelow(b - a + 1)` (inclusive).
    pub fn randint(&mut self, low: i64, high: i64) -> i64 {
        let width = (high - low + 1) as u64;
        low + self.randbelow(width) as i64
    }

    /// `random()`: `(a*2^26 + b) / 2^53`.
    pub fn random(&mut self) -> f64 {
        let a = u64::from(self.genrand_uint32() >> 5);
        let b = u64::from(self.genrand_uint32() >> 6);
        (a as f64 * 67_108_864.0 + b as f64) / 9_007_199_254_740_992.0
    }

    /// `random.choice(seq)`.
    pub fn choice<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.randbelow(items.len() as u64) as usize].clone()
    }
}
