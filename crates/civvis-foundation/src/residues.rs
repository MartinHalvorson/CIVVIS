//! Hashes for the planner that runs as Lua.
//!
//! The Workshop mod carries the planner as Lua 5.1, whose only numbers are
//! doubles. A product or an exclusive or of 64 bits takes forty and more of
//! its instructions there, a remainder takes one. So these hashes are
//! remainders by primes just below 2^16: the product of two of them stays
//! below 2^32.
//!
//! A word `w` turns each remainder `t` into `t * factor + w`. That alone would
//! be a poor stamp to add up over units or cities. It changes by the same
//! amount for a step east wherever the unit stands, so a second unit stepping
//! west would cancel the first. The cube taken at the end has no such pairs:
//! `(x + d)^3 - x^3` takes a value for at most two `x`.
//!
//! Only the `embedded-orders` build for wasm32 uses them. A hash finds an
//! entry or tells two states apart, so no decision depends on its kind.

/// For each remainder: its prime, the factor for what came before, and the
/// factor for the upper half of a word. The factors are primitive roots.
const LANES: [[u32; 3]; 4] = [
    [65_521, 28_705, 35_894],
    [65_519, 35_894, 29_231],
    [65_497, 29_231, 20_230],
    [65_479, 20_230, 28_705],
];

#[inline(always)]
fn step(t: u32, word: u64, [prime, before, upper]: [u32; 3]) -> u32 {
    let t = (t * before + word as u32 % prime) % prime;
    (t + (word >> 32) as u32 % prime * upper) % prime
}

#[inline(always)]
fn cube(t: u32, [prime, ..]: [u32; 3]) -> u32 {
    t * t % prime * t % prime
}

/// Two remainders, for a table that is searched by hash.
#[derive(Clone, Copy)]
pub struct Key(u32, u32);

impl Key {
    /// Go on from an earlier [`Self::state`], or from any number.
    #[inline]
    pub fn from(state: u64) -> Self {
        let state = state as u32;
        Self(state & 0xffff, state >> 16)
    }

    #[inline]
    pub fn state(self) -> u64 {
        u64::from(self.0 | (self.1 << 16))
    }

    #[inline]
    pub fn with(self, word: u64) -> Self {
        Self(step(self.0, word, LANES[0]), step(self.1, word, LANES[1]))
    }

    /// The hash of everything added.
    #[inline]
    pub fn hash(self) -> u32 {
        cube(self.0, LANES[0]) | (cube(self.1, LANES[1]) << 16)
    }
}

/// Four remainders, for a stamp that tells one state of the board from another.
#[derive(Clone, Copy)]
pub struct Stamp(Key, u32, u32);

impl Stamp {
    /// Go on from an earlier [`Self::state`], or from any number.
    #[inline]
    pub fn from(state: u64) -> Self {
        let upper = (state >> 32) as u32;
        Self(Key::from(state), upper & 0xffff, upper >> 16)
    }

    /// Everything added, for a chain that goes on.
    #[inline]
    pub fn state(self) -> u64 {
        self.0.state() | (u64::from(self.1 | (self.2 << 16)) << 32)
    }

    #[inline]
    pub fn with(self, word: u64) -> Self {
        Self(
            self.0.with(word),
            step(self.1, word, LANES[2]),
            step(self.2, word, LANES[3]),
        )
    }

    /// The stamp of everything added, fit to be summed with others.
    #[inline]
    pub fn spread(self) -> u64 {
        let upper = cube(self.1, LANES[2]) | (cube(self.2, LANES[3]) << 16);
        u64::from(self.0.hash()) | (u64::from(upper) << 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};

    fn stamp(parts: &[i64]) -> u64 {
        let start = Stamp::from(1);
        parts
            .iter()
            .fold(start, |stamp, &part| stamp.with(part as u64))
            .spread()
    }

    /// What a state may hold at most, so that no step can overflow. A debug
    /// build checks the arithmetic itself.
    #[test]
    fn the_largest_numbers_stay_below_two_to_the_thirty_two() {
        let mut full = Stamp::from(u64::MAX);
        for _ in 0..9 {
            assert_ne!(full.spread(), 0);
            full = full.with(u64::MAX);
        }
        for [prime, before, upper] in LANES {
            for factor in [before, upper] {
                assert!(u64::from(prime) * u64::from(factor) + u64::from(prime) < 1 << 32);
                // A primitive root: no proper divisor of the order gives 1.
                let power = |mut n: u32| {
                    let (mut base, mut out) = (u64::from(factor % prime), 1u64);
                    while n > 0 {
                        if n & 1 == 1 {
                            out = out * base % u64::from(prime);
                        }
                        base = base * base % u64::from(prime);
                        n >>= 1;
                    }
                    out
                };
                assert_eq!(power(prime - 1), 1);
                if factor == before {
                    let order = prime - 1;
                    assert!((2..=order).all(|d| order % d != 0 || power(order / d) != 1));
                }
            }
        }
    }

    /// Two units that step in opposite directions must not leave the sum of
    /// their stamps as it was, wherever they stand.
    #[test]
    fn the_same_step_changes_the_stamp_by_another_amount_everywhere() {
        let mut changes = HashSet::new();
        let mut stamps = HashSet::new();
        for id in 1..60 {
            for q in -20..20 {
                for r in 0..30 {
                    let here = stamp(&[id, q, r]);
                    assert!(stamps.insert(here));
                    for (dq, dr) in [(1, 0), (0, 1), (1, -1)] {
                        let there = stamp(&[id, q + dq, r + dr]);
                        assert!(changes.insert(there.wrapping_sub(here)), "{id} {q} {r}");
                    }
                }
            }
        }
        assert!(changes
            .iter()
            .all(|&by| !changes.contains(&by.wrapping_neg())));
    }

    #[test]
    fn order_length_and_both_halves_of_a_word_count() {
        let half = 1i64 << 32;
        let parts: [&[i64]; 10] = [
            &[],
            &[0],
            &[0, 0],
            &[1, 2],
            &[2, 1],
            &[-1, 0],
            &[0, -1],
            &[half],
            &[half + 1],
            &[1, 1],
        ];
        let all: BTreeSet<u64> = parts.iter().map(|parts| stamp(parts)).collect();
        assert_eq!(all.len(), parts.len());
        // A chain goes on from its state as if it had never stopped.
        let begun = Stamp::from(7).with(3).with(u64::MAX - 4);
        assert_eq!(
            Stamp::from(begun.state()).with(9).state(),
            begun.with(9).state()
        );
        let begun = Key::from(7).with(3).with(u64::MAX - 4);
        assert_eq!(
            Key::from(begun.state()).with(9).hash(),
            begun.with(9).hash()
        );
    }

    /// A table takes the place from the low bits and a mark from the top
    /// seven. Tiles and small numbers must fill both like chance does.
    #[test]
    fn nearby_tiles_spread_over_a_table() {
        let tiles = (-40..90).flat_map(|q: i32| (0..60).map(move |r: i32| (q, r)));
        let tiles = tiles.map(|(q, r)| Key::from(0).with(q as u32 as u64).with(r as u64).hash());
        let ids = (0..7_800u64).map(|id| Key::from(0).with(id).hash());
        for hashes in [tiles.collect::<Vec<_>>(), ids.collect()] {
            let (mut places, mut marks) = ([0u32; 8192], [0u32; 128]);
            for hash in hashes {
                places[hash as usize % 8192] += 1;
                marks[hash as usize >> 25] += 1;
            }
            assert!(places.iter().all(|&count| count < 9), "{places:?}");
            assert!(
                marks.iter().all(|&count| (20..110).contains(&count)),
                "{marks:?}"
            );
        }
    }
}
