//! One number out of many, for the keys and stamps of the sight caches.
//!
//! The Workshop's planner mixes in another way (`civvis_foundation::residues`),
//! and that build switch is why this has a file to itself: a file that holds one
//! runs `wasm-qualify` on every pull request that touches it, 14 to 21 minutes of
//! a runner.
//!
//! Moved out of `game.rs` (2026-12-27) word for word, but for what the rest of
//! `game` calls being `pub(super)`.

/// Mix a few numbers into one, for cache keys that must change whenever any
/// of their parts does.
#[inline]
pub(super) fn vision_key(parts: &[u64]) -> u64 {
    vision_key_iter(parts.iter().copied())
}

#[inline]
pub(super) fn vision_key_iter(parts: impl IntoIterator<Item = u64>) -> u64 {
    let mut key = VisionKey::new();
    for part in parts {
        key = key.with(part);
    }
    key.done()
}

/// A [`vision_key`] whose parts come one at a time.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
#[derive(Clone, Copy)]
pub(super) struct VisionKey(u64);

#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
impl VisionKey {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    #[inline]
    pub(super) fn new() -> Self {
        Self(Self::SEED)
    }

    #[inline]
    pub(super) fn with(self, part: u64) -> Self {
        let key = (self.0 ^ part).wrapping_mul(Self::SEED);
        Self(key ^ (key >> 29))
    }

    #[inline]
    pub(super) fn done(self) -> u64 {
        vision_avalanche(self.0)
    }
}

/// See `civvis_foundation::residues`.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
#[derive(Clone, Copy)]
pub(super) struct VisionKey(civvis_foundation::residues::Stamp);

#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
impl VisionKey {
    #[inline]
    pub(super) fn new() -> Self {
        Self(civvis_foundation::residues::Stamp::from(1))
    }

    #[inline]
    pub(super) fn with(self, part: u64) -> Self {
        Self(self.0.with(part))
    }

    #[inline]
    pub(super) fn done(self) -> u64 {
        self.0.spread()
    }
}

/// Spread every input bit over the whole word (MurmurHash3's `fmix64`).
///
/// Sight stamps are commutative wrapping sums of per-item keys (tiles,
/// cities, units), so an item may move without re-hashing the rest. A sum
/// is only as strong as its addends: one multiply after the last part
/// leaves a one-bit change (a unit stepping one tile along x, a hill, a
/// pillage) as a fixed difference of ±2^k·SEED, and two items stepping
/// the opposite way cancel about once in a million. Twelve-player Pangaea
/// hit it on turn 160: two Cuirassiers stepped apart and the seat was
/// handed the sight frame of where they had stood.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
#[inline]
pub(crate) fn vision_avalanche(mut key: u64) -> u64 {
    key ^= key >> 33;
    key = key.wrapping_mul(0xff51_afd7_ed55_8ccd);
    key ^= key >> 33;
    key = key.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    key ^ (key >> 33)
}

/// Its cubes do the same for a sum; see `civvis_foundation::residues`.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
#[inline]
pub(crate) fn vision_avalanche(key: u64) -> u64 {
    civvis_foundation::residues::Stamp::from(0)
        .with(key)
        .spread()
}
