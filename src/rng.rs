//! A tiny pseudo-random generator for the games.
//!
//! The SAMD21 has no hardware random number generator; callers seed this one
//! from timing and touch-sensor noise (see `stir` in `main.rs`).

/// Xorshift32 pseudo-random generator; plenty for shuffling game colours.
pub struct XorShift(u32);

impl XorShift {
    /// Seeds the generator; a zero seed, which would stick at zero, is replaced.
    pub fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    /// A value below `bound`, which must be non-zero.
    pub fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;

        // u32 always fits usize on the 32-bit target and on 64-bit hosts.
        usize::try_from(self.0).unwrap_or(0) % bound
    }

    /// Shuffles `items` in place (Fisher–Yates).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.below(last + 1));
        }
    }
}
