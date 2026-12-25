//! Small self-contained xoshiro256++ RNG (stable across versions; serializable).
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Rng {
    s: [u64; 4],
    /// Every combat blow lands at its mean. See [`Rng::with_mean_blows`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mean_blows: bool,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut sm = seed;
        let mut next = move || {
            sm = sm.wrapping_add(0x9E3779B97F4A7C15);
            let mut z = sm;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
            z ^ (z >> 31)
        };
        Rng {
            s: [next(), next(), next(), next()],
            mean_blows: false,
        }
    }

    /// The same stream for a board that plans and never plays: a blow on it
    /// lands at the mean of its roll. The draw is still taken, so the stream
    /// moves as it would have.
    pub fn with_mean_blows(self) -> Self {
        Rng {
            mean_blows: true,
            ..self
        }
    }

    /// Whether this stream belongs to a board that only plans.
    #[inline]
    pub fn mean_blows(&self) -> bool {
        self.mean_blows
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[0]
            .wrapping_add(self.s[3])
            .rotate_left(23)
            .wrapping_add(self.s[0]);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    #[inline]
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    #[inline]
    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f64()
    }

    /// Uniform in [0, n). n must be > 0.
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// Uniform integer in [a, b] inclusive.
    #[inline]
    pub fn randint(&mut self, a: i32, b: i32) -> i32 {
        a + self.below((b - a + 1) as usize) as i32
    }

    #[inline]
    pub fn chance(&mut self, p: f64) -> bool {
        self.f64() < p
    }

    /// Weighted index choice.
    pub fn weighted(&mut self, weights: &[f64]) -> usize {
        let total: f64 = weights.iter().sum();
        let mut x = self.f64() * total;
        for (i, w) in weights.iter().enumerate() {
            if x < *w {
                return i;
            }
            x -= *w;
        }
        weights.len() - 1
    }
}

/// The seed a test fixture builds its world from, overridable from the
/// environment.
///
/// A fixture that needs "a map with a campus site next to the capital" gets one
/// by naming a seed. Any change to generation re-rolls what that seed produces,
/// so the seed has to be re-picked — and searching for one costs a full rebuild
/// per attempt unless it can be varied from outside. `CIVVIS_FIXTURE_SEED_<KEY>`
/// varies it. Nothing but the search uses the override; the committed default
/// is what runs. Kept unconditional (not `#[cfg(test)]`) so downstream
/// workspace crates can call it from their test targets.
pub fn fixture_seed(key: &str, default: u64) -> u64 {
    std::env::var(format!("CIVVIS_FIXTURE_SEED_{key}"))
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(default)
}
