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

/// Whether a list is hashed before it is compared. A cache that compares the
/// whole list on a hit is right without its hash, which only tells it sooner that
/// a list differs. In the Workshop's Lua the 64-bit multiplies of the hash cost
/// more than that saves.
pub(super) const LISTS_ARE_HASHED: bool =
    !cfg!(all(target_arch = "wasm32", feature = "embedded-orders"));

/// The addend of one unit in a sum over units, from pairs of words.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
#[derive(Clone, Copy)]
pub(super) struct UnitKey(u64);

#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
impl UnitKey {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    #[inline(always)]
    pub(super) fn of(a: u64, b: u64) -> Self {
        let mut key = (Self::SEED ^ a).wrapping_mul(Self::SEED);
        key ^= key >> 29;
        key = (key ^ b).wrapping_mul(Self::SEED);
        Self(key ^ (key >> 29))
    }

    #[inline(always)]
    pub(super) fn and(self, a: u64, b: u64) -> Self {
        Self::of(Self::of(self.0, a).0, b)
    }

    /// See [`vision_avalanche`].
    #[inline]
    pub(super) fn done(self) -> u64 {
        vision_avalanche(self.0)
    }
}

/// See `civvis_foundation::residues`. Its cubes come once, at the end.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
#[derive(Clone, Copy)]
pub(super) struct UnitKey(VisionKey);

#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
impl UnitKey {
    #[inline]
    pub(super) fn of(a: u64, b: u64) -> Self {
        Self(VisionKey::new().with(a).with(b))
    }

    #[inline]
    pub(super) fn and(self, a: u64, b: u64) -> Self {
        Self(self.0.with(a).with(b))
    }

    #[inline]
    pub(super) fn done(self) -> u64 {
        self.0.done()
    }
}

/// One number out of a roster, three words a unit and now and then one more.
/// A desktop processor takes the three in lanes of their own, side by side.
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
pub(crate) struct RosterKey([u64; 3]);

#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
impl RosterKey {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

    #[inline(always)]
    fn mix(lane: u64, word: u64) -> u64 {
        let lane = (lane ^ word).wrapping_mul(Self::SEED);
        lane ^ (lane >> 29)
    }

    pub(crate) fn new() -> Self {
        Self([
            Self::SEED,
            Self::SEED ^ 0x9e37_79b9_7f4a_7c15,
            Self::SEED ^ 0xbf58_476d_1ce4_e5b9,
        ])
    }

    #[inline(always)]
    pub(crate) fn unit(&mut self, words: [u64; 3]) {
        for (lane, word) in self.0.iter_mut().zip(words) {
            *lane = Self::mix(*lane, word);
        }
    }

    /// A word that only some units have. The others say in theirs that it comes.
    #[inline(always)]
    pub(crate) fn more(&mut self, lane: usize, word: u64) {
        self.0[lane] = Self::mix(self.0[lane], word);
    }

    pub(crate) fn done(self) -> u64 {
        let [a, b, c] = self.0;
        Self::mix(
            Self::mix(a, b ^ 0x94d0_49bb_1331_11eb),
            c ^ 0x517c_c1b7_2722_0a95,
        )
    }
}

/// See `civvis_foundation::residues`. Lua takes one word after the other.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
pub(crate) struct RosterKey(VisionKey);

#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
impl RosterKey {
    pub(crate) fn new() -> Self {
        Self(VisionKey::new())
    }

    #[inline(always)]
    pub(crate) fn unit(&mut self, [a, b, c]: [u64; 3]) {
        self.0 = self.0.with(a).with(b).with(c);
    }

    #[inline(always)]
    pub(crate) fn more(&mut self, _lane: usize, word: u64) {
        self.0 = self.0.with(word);
    }

    pub(crate) fn done(self) -> u64 {
        self.0.done()
    }
}
