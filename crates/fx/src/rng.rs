//! The particle engine's random numbers (06 §4.6): xoshiro256**, each birth with a stream of its own. The algorithm is
//! this file, never a platform's or a library's, so a stored seed keeps its picture.

/// SplitMix64's step, and the constant the inputs are set apart with.
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// The group number of what a block draws for itself (a shatter's cells), apart from every particle group.
pub const BLOCK_STREAM: u32 = u32::MAX;

/// SplitMix64's finaliser.
const fn finish(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// One stream of random numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng([u64; 4]);

impl Rng {
    /// The stream of birth number `birth` (0-based, births over the cap counted) of group `group` of block `block`
    /// (0-based in its effect), in a block with seed `seed`. Every input passes a whole finaliser before the next is
    /// added, so inputs that differ by one share nothing.
    #[must_use]
    pub fn birth(seed: u32, block: u32, group: u32, birth: u64) -> Self {
        let mut h = finish(u64::from(seed).wrapping_add(GOLDEN));
        for input in [u64::from(block), u64::from(group), birth] {
            h = finish(h.wrapping_add(GOLDEN).wrapping_add(input));
        }
        let mut state = [0; 4];
        for s in &mut state {
            h = h.wrapping_add(GOLDEN);
            *s = finish(h);
        }
        Self::from_state(state)
    }

    /// A generator at a state; the one state it cannot leave is replaced.
    #[must_use]
    pub const fn from_state(state: [u64; 4]) -> Self {
        if state[0] | state[1] | state[2] | state[3] == 0 { Self([GOLDEN, 0, 0, 0]) } else { Self(state) }
    }

    /// The state.
    #[must_use]
    pub const fn state(&self) -> [u64; 4] {
        self.0
    }

    /// The next 64 bits.
    pub const fn next_u64(&mut self) -> u64 {
        let s = &mut self.0;
        let out = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        out
    }

    /// A number in [0, 1), a multiple of 2^-53.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }

    /// A number in [`a`, `b`), or `a` when they are equal.
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }

    /// A whole number below `n`; 0 when `n` is 0.
    pub fn below(&mut self, n: u32) -> u32 {
        let high = self.next_u64() >> 32;
        u32::try_from((high * u64::from(n)) >> 32).unwrap_or(0)
    }
}
