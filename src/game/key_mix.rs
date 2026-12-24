//! ★ One step of a board cache key's fold: multiply, then shift the high
//! bits down.
//!
//! Multiplying by an odd constant carries a difference only toward the high
//! bits, so two inputs that differ only near the top of the word can cancel.
//! Two cities whose Power went from 0.0 to 2.0 on one turn (bit 62 of each
//! `f64`) left a seat's luxury key unchanged for about half of all id pairs
//! (#8298); a pillage flag at bit 56 does the same about once in 256 pairs.
//! The shift spreads each difference into bits the next multiplication
//! carries. [`Game::board_key_mix`](super::Game) folds the same way.

pub(in crate::game) trait KeyMix {
    fn key_mix(self) -> u64;
}

impl KeyMix for u64 {
    #[inline(always)]
    fn key_mix(self) -> u64 {
        let state = self.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        state ^ (state >> 29)
    }
}
