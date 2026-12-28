//! The state hash and the seeded scatter, on the owner's hash kernels.

use hash_kernels::splitmix64;

/// Folds a state into 64 bits.
#[derive(Default)]
pub struct Hasher(u64);

impl Hasher {
    pub fn word(&mut self, value: u64) {
        self.0 = splitmix64(self.0 ^ value);
    }

    pub fn real(&mut self, value: f64) {
        self.word(value.to_bits());
    }

    pub fn text(&mut self, value: &str) {
        self.word(value.len() as u64);
        for byte in value.bytes() {
            self.word(u64::from(byte));
        }
    }

    #[must_use]
    pub fn finish(&self) -> u64 {
        self.0
    }
}

/// A stream of scatter fixed by a seed and a label: the simulation's only randomness.
pub struct Scatter {
    key: u64,
    drawn: u64,
}

impl Scatter {
    #[must_use]
    pub fn new(seed: u64, label: u64) -> Self {
        Self {
            key: splitmix64(splitmix64(seed) ^ label),
            drawn: 0,
        }
    }

    pub fn word(&mut self) -> u64 {
        self.drawn += 1;
        splitmix64(self.key ^ self.drawn)
    }

    /// A value in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.word() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A value in `[low, high)`.
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// An index drawn by the running totals of the weights.
    ///
    /// # Panics
    ///
    /// Without weights.
    pub fn by(&mut self, totals: &[f64]) -> usize {
        let all = totals.last().expect("something to draw from");
        let at = self.unit() * all;
        totals
            .partition_point(|total| *total <= at)
            .min(totals.len() - 1)
    }
}
