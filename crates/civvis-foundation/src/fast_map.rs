//! A fast, deterministic hash map for the engine's point lookups: the
//! indexes of what stands where and the memos a read-only query scope keeps.

use std::hash::{BuildHasherDefault, Hasher};

/// Hashes small keys (map positions, ids, interned names and tuples of them)
/// a machine word at a time: a rotate, an xor and a multiply per word, and
/// MurmurHash3's 64-bit finalizer to spread the result over the whole word.
///
/// It has no random state, so it hashes the same everywhere it runs, wasm
/// included. A map it serves must never be iterated for anything a game can
/// observe: the order its buckets fall in is not the order of its keys.
///
/// The standard library's own maps draw their keys at random, and in a browser
/// from the addresses of two values. There, where a map's entries fall, and
/// with it which of the map's functions a turn enters, depends on where the
/// engine's memory lies. The site's engine is split by the functions its
/// opening worlds enter (`beta/engine_halves.mjs`), counted on an engine whose
/// memory lies a little differently, and a build now and then could not be
/// split (2026-12-27). So everything the browser runs takes [`FastMap`] and
/// [`FastSet`]: `shipping_code_draws_no_random_hash_keys`.
#[derive(Default, Clone, Copy)]
pub struct FastHasher(u64);

impl FastHasher {
    #[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
    #[inline]
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(29) ^ word).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }

    /// See [`crate::residues`].
    #[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
    #[inline]
    fn mix(&mut self, word: u64) {
        self.0 = crate::residues::Key::from(self.0).with(word).state();
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, tail) = bytes.as_chunks::<8>();
        for word in words {
            self.mix(u64::from_le_bytes(*word));
        }
        let tail_word = if tail.is_empty() {
            0
        } else {
            crate::specmap::short_word(tail) ^ ((tail.len() as u64) << 56)
        };
        self.mix(tail_word);
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.mix(u64::from(value));
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.mix(u64::from(value));
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.mix(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.mix(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.mix(value as u64);
    }

    #[inline]
    fn write_i32(&mut self, value: i32) {
        self.mix(u64::from(value as u32));
    }

    #[inline]
    fn write_i64(&mut self, value: i64) {
        self.mix(value as u64);
    }

    #[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
    #[inline]
    fn finish(&self) -> u64 {
        u64::from(crate::residues::Key::from(self.0).hash())
    }

    /// MurmurHash3's 64-bit finalizer.
    #[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
    #[inline]
    fn finish(&self) -> u64 {
        let mut hash = self.0;
        hash ^= hash >> 33;
        hash = hash.wrapping_mul(0xff51_afd7_ed55_8ccd);
        hash ^= hash >> 33;
        hash = hash.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        hash ^ (hash >> 33)
    }
}

/// A hash map keyed through [`FastHasher`]: for lookups by key, never for
/// walking in key order.
pub type FastMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// A hash set keyed through [`FastHasher`]: for membership, never for walking
/// in key order.
pub type FastSet<K> = std::collections::HashSet<K, BuildHasherDefault<FastHasher>>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::Hash;

    fn hash(value: impl Hash) -> u64 {
        let mut hasher = FastHasher::default();
        value.hash(&mut hasher);
        hasher.finish()
    }

    /// Shipping files that may name std's own types, each with its reason.
    const NOT_RANDOM: [(&str, &str); 4] = [
        (
            "crates/civvis-foundation/src/fast_map.rs",
            "makes the two types",
        ),
        (
            "crates/civvis-foundation/src/name.rs",
            "the names' registry has a fixed hasher of its own",
        ),
        (
            "src/game/pathfinding.rs",
            "a route takes its goals however the caller hashes them",
        ),
        ("src/game/combat_scenarios.rs", "tests, all of it"),
    ];

    /// The rule of this module, held by walking the source: a map with random
    /// keys enters other functions of its own from one run to the next.
    #[test]
    fn shipping_code_draws_no_random_hash_keys() {
        let word = |line: &str, name: &str| {
            line.match_indices(name).any(|(at, _)| {
                let part = |c: char| c.is_alphanumeric() || c == '_';
                !line[..at].ends_with(part) && !line[at + name.len()..].starts_with(part)
            })
        };
        let named = |source: &str| -> Vec<usize> {
            (1..)
                .zip(source.lines())
                .filter(|(_, line)| {
                    ["HashMap", "HashSet", "RandomState"]
                        .iter()
                        .any(|name| word(line, name))
                })
                .map(|(number, _)| number)
                .collect()
        };
        assert_eq!(
            named("let a = HashSet::new();\nmy_HashMap\nHashMapped"),
            [1]
        );

        let sources = crate::shared_sort::tests::shipping_sources();
        let mut offences = Vec::new();
        for (file, source) in &sources {
            if !NOT_RANDOM.iter().any(|(path, _)| path == file) {
                offences.extend(named(source).iter().map(|line| format!("{file}:{line}")));
            }
        }
        assert!(
            offences.is_empty(),
            "these lines name std's randomly keyed map or set, which can keep the site's \
             engine from being split in two: take `crate::fast_map`'s `FastMap` or `FastSet` \
             (`default()` in place of `new()`): {offences:#?}"
        );
        for (path, reason) in NOT_RANDOM {
            assert!(
                sources
                    .iter()
                    .any(|(file, source)| file == path && !named(source).is_empty()),
                "{path} is excused ({reason}) and names neither type any more: \
                 take it off NOT_RANDOM"
            );
        }
    }

    #[test]
    fn nearby_keys_hash_apart_and_the_same_key_hashes_alike() {
        let mut seen = std::collections::HashSet::new();
        for q in -40..40 {
            for r in -40..40 {
                assert!(seen.insert(hash((q, r))), "({q}, {r}) collided");
            }
        }
        assert_eq!(hash((3, -7)), hash((3, -7)));
        assert_ne!(hash((3, -7)), hash((-7, 3)));
        assert_ne!(hash("ab"), hash("ab\0"));
        let mut map: FastMap<(i32, i32), u32> = FastMap::default();
        map.insert((1, 2), 3);
        assert_eq!(map.get(&(1, 2)), Some(&3));
        assert_eq!(map.get(&(2, 1)), None);
    }
}
