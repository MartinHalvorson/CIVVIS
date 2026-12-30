//! A string-keyed table for ruleset entries.
//!
//! The ruleset is consulted constantly: every unit action looks up its unit
//! spec, every sight ray its feature spec, every production check every
//! building in the game. A `BTreeMap<String, _>` charges a string comparison
//! per level of the tree for each of those, and profiling a simulated game
//! found string comparison to be the single largest cost in the engine.
//!
//! `SpecMap` keeps its keys sorted, so iteration order — which saves,
//! observations, and per-seed determinism all depend on — is exactly what the
//! `BTreeMap` gave. Beside them it keeps an open-addressed hash table, so a
//! lookup costs one comparison instead of seven. Hashing is only ever used to
//! find an entry, never to order one, so nothing about a game's outcome
//! depends on it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::name::Name;

const EMPTY: u32 = u32::MAX;
/// An empty slot of [`SpecMap::table`]: no entry index, no tag.
const EMPTY_SLOT: u64 = u64::MAX;
/// The largest name table has at most `u16::MAX` distinct keys, so
/// every zero-based entry index fits below this sentinel.
const EMPTY_INDEX: u16 = u16::MAX;

///
/// A copy shares every part with the map it was taken from until one of the
/// two is changed, and then only what changed is its own. Boards hold rules
/// that differ in a terrain or a few prerequisites, and each of those used to
/// be a whole ruleset more in memory. An `Arc` of a slice is read as a `Vec`
/// is: the entries are one pointer away.
#[derive(Clone, Debug)]
pub struct SpecMap<T> {
    keys: Arc<[Name]>,
    values: Arc<[T]>,
    /// Each key's text, index for index with `keys`, so a lookup by text
    /// confirms its hit without first reading the name registry's slot.
    texts: Arc<[&'static str]>,
    /// Open-addressed slots: the entry index in the low 32 bits and the high
    /// 32 bits of the key's hash above it ([`EMPTY_SLOT`] when unused). A
    /// probe that meets another key's slot rejects it on the tag, without
    /// reading that key's text — and a miss, which is most of what the
    /// engine asks of the effect tables, then reads no text at all.
    table: Arc<[u64]>,
    /// Entry index by [`Name::slot`], so a caller holding an interned name
    /// answers its lookup with one array read — no hash, no string compare.
    /// Slot zero stays empty. A slot past the end is a miss.
    by_slot: Arc<[u16]>,
    /// See [`Self::names_id`].
    names_id: u64,
}

/// A multiply-shift hash over whole eight-byte words, seeded with `state`.
/// Ruleset keys are short identifiers, so this is two multiplies for a
/// typical name — cheaper than the tree descent it replaces. The name
/// registry hashes with it too (`name::NameHasher`).
#[cfg(not(all(target_arch = "wasm32", feature = "embedded-orders")))]
#[inline]
pub fn hash_bytes(state: u64, bytes: &[u8]) -> u64 {
    const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut hash = state ^ SEED ^ (bytes.len() as u64);
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        hash = (hash ^ u64::from_le_bytes(*word)).wrapping_mul(SEED);
    }
    if !rest.is_empty() {
        hash = (hash ^ short_word(rest)).wrapping_mul(SEED);
    }
    hash ^ (hash >> 31)
}

/// See [`crate::residues`]. The tag of a slot is the whole hash.
#[cfg(all(target_arch = "wasm32", feature = "embedded-orders"))]
#[inline]
pub fn hash_bytes(state: u64, bytes: &[u8]) -> u64 {
    let mut key = crate::residues::Key::from(state).with(bytes.len() as u64);
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        key = key.with(u64::from_le_bytes(*word));
    }
    if !rest.is_empty() {
        key = key.with(short_word(rest));
    }
    let hash = u64::from(key.hash());
    hash | (hash << 32)
}

#[inline]
fn hash_key(key: &str) -> u64 {
    hash_bytes(0, key.as_bytes())
}

/// The part of a key's hash a table slot keeps beside the entry index: the
/// high half, which the slot position (the low bits) has not used.
#[inline]
fn slot_tag(hash: u64) -> u32 {
    (hash >> 32) as u32
}

#[inline]
fn slot_value(hash: u64, index: usize) -> u64 {
    debug_assert!(
        index < EMPTY as usize,
        "a SpecMap holds fewer than u32::MAX entries"
    );
    (u64::from(slot_tag(hash)) << 32) | index as u64
}

/// One to seven bytes as one word, read in place. Copying them into a zeroed
/// buffer instead compiles to a call to the C library's `memcpy`, which cost
/// more than the rest of the hash. Two overlapping reads cover every byte, so
/// two runs of the same length give the same word only when they are equal.
#[inline]
pub fn short_word(bytes: &[u8]) -> u64 {
    let n = bytes.len();
    debug_assert!((1..8).contains(&n), "{n} bytes is not a short word");
    if n >= 4 {
        let low = u32::from_le_bytes(bytes[..4].try_into().unwrap());
        let high = u32::from_le_bytes(bytes[n - 4..].try_into().unwrap());
        u64::from(low) | (u64::from(high) << 32)
    } else {
        // The first, middle and last bytes: all of them, for three or fewer.
        u64::from(bytes[0]) | (u64::from(bytes[n / 2]) << 8) | (u64::from(bytes[n - 1]) << 16)
    }
}

/// `a == b`, a word at a time and inline. A slice comparison calls the C
/// library's `memcmp`, and every string-keyed lookup pays one to confirm its
/// hit; for keys this short the call costs more than the comparison.
#[inline]
pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    let n = a.len();
    if n != b.len() {
        return false;
    }
    if n < 8 {
        return n == 0 || short_word(a) == short_word(b);
    }
    if n <= 16 {
        let a0 = u64::from_ne_bytes(a[..8].try_into().unwrap());
        let b0 = u64::from_ne_bytes(b[..8].try_into().unwrap());
        let a1 = u64::from_ne_bytes(a[n - 8..].try_into().unwrap());
        let b1 = u64::from_ne_bytes(b[n - 8..].try_into().unwrap());
        return ((a0 ^ b0) | (a1 ^ b1)) == 0;
    }
    let last = |bytes: &[u8]| u64::from_ne_bytes(bytes[n - 8..].try_into().unwrap());
    let (a_words, _) = a.as_chunks::<8>();
    let (b_words, _) = b.as_chunks::<8>();
    a_words
        .iter()
        .zip(b_words)
        .all(|(x, y)| u64::from_ne_bytes(*x) == u64::from_ne_bytes(*y))
        && last(a) == last(b)
}

/// What a [`SpecMap`] can be asked by. Text is hashed and its hit confirmed
/// byte for byte; an interned [`Name`] is one array read. Most of the engine
/// holds names (a city's buildings, a player's beliefs and cards), and before
/// this a `&Name` passed to `get` was turned into its text and hashed like
/// any string. Both paths find the same entry: a name's id is its text's.
pub trait SpecKey {
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize>;
}

impl SpecKey for &str {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position(self)
    }
}

impl SpecKey for &&str {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position(self)
    }
}

impl SpecKey for &String {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position(self)
    }
}

impl SpecKey for &&String {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position(self)
    }
}

impl SpecKey for Name {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position_of(self)
    }
}

impl SpecKey for &Name {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position_of(*self)
    }
}

impl SpecKey for &&Name {
    #[inline]
    fn position_in<T>(self, map: &SpecMap<T>) -> Option<usize> {
        map.position_of(**self)
    }
}

impl<T> Default for SpecMap<T> {
    fn default() -> Self {
        SpecMap {
            keys: Arc::default(),
            values: Arc::default(),
            texts: Arc::default(),
            table: Arc::default(),
            by_slot: Arc::default(),
            names_id: 0,
        }
    }
}

impl<T> SpecMap<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// One number for the names this table holds: tables of one number hold
    /// the same names. A copy keeps it, whatever is written to its values, and
    /// an added or a removed name draws a new one. For answers that depend on
    /// the names alone.
    #[inline]
    pub fn names_id(&self) -> u64 {
        self.names_id
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Rebuild the lookup table. Called whenever an entry is added or removed,
    /// which happens when the ruleset is loaded and when a mod patches it —
    /// never during play.
    fn reindex(&mut self) {
        let capacity = (self.keys.len() * 2).next_power_of_two().max(8);
        let mut table = vec![EMPTY_SLOT; capacity];
        let mask = capacity - 1;
        for (index, key) in self.keys.iter().enumerate() {
            let hash = hash_key(key);
            let mut slot = hash as usize & mask;
            while table[slot] != EMPTY_SLOT {
                slot = (slot + 1) & mask;
            }
            table[slot] = slot_value(hash, index);
        }
        self.table = table.into();
        self.texts = self.keys.iter().map(|key| key.as_str()).collect();
        let span = self
            .keys
            .iter()
            .map(|key| key.slot())
            .max()
            .map_or(0, |top| top + 1);
        let mut by_slot = vec![EMPTY_INDEX; span];
        for (index, key) in self.keys.iter().enumerate() {
            by_slot[key.slot()] = index as u16;
        }
        self.by_slot = by_slot.into();
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.names_id = NEXT.fetch_add(1, Ordering::Relaxed);
    }

    /// Position of an interned key: one array read, no hashing and no string
    /// comparison.
    #[inline]
    pub fn position_of(&self, key: Name) -> Option<usize> {
        match self.by_slot.get(key.slot()) {
            Some(&index) if index != EMPTY_INDEX => Some(index as usize),
            _ => None,
        }
    }

    #[inline]
    pub fn position_str(&self, key: &str) -> Option<usize> {
        self.position(key)
    }

    #[inline]
    pub fn value_at(&self, index: usize) -> Option<&T> {
        self.values.get(index)
    }

    #[inline]
    pub fn get_interned(&self, key: Name) -> Option<&T> {
        self.position_of(key).map(|index| &self.values[index])
    }

    #[inline]
    pub fn contains_name(&self, key: Name) -> bool {
        self.position_of(key).is_some()
    }

    #[inline]
    fn position(&self, key: &str) -> Option<usize> {
        if self.table.is_empty() {
            return None;
        }
        let mask = self.table.len() - 1;
        let hash = hash_key(key);
        let tag = slot_tag(hash);
        let mut slot = hash as usize & mask;
        loop {
            let value = self.table[slot];
            if value == EMPTY_SLOT {
                return None;
            }
            let index = value as u32 as usize;
            if (value >> 32) as u32 == tag
                && same_bytes(self.texts[index].as_bytes(), key.as_bytes())
            {
                return Some(index);
            }
            slot = (slot + 1) & mask;
        }
    }

    #[inline]
    pub fn get(&self, key: impl SpecKey) -> Option<&T> {
        key.position_in(self).map(|index| &self.values[index])
    }

    /// Return the existing interned key alongside its value without interning again.
    #[inline]
    pub fn get_key_value(&self, key: impl SpecKey) -> Option<(&Name, &T)> {
        key.position_in(self)
            .map(|index| (&self.keys[index], &self.values[index]))
    }

    /// Return the dense slot index alongside the existing interned key without interning again.
    #[inline]
    pub fn get_index_key(&self, key: impl SpecKey) -> Option<(usize, Name)> {
        key.position_in(self).map(|index| (index, self.keys[index]))
    }

    #[inline]
    pub fn contains_key(&self, key: impl SpecKey) -> bool {
        key.position_in(self).is_some()
    }

    #[inline]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &Name> + ExactSizeIterator {
        self.keys.iter()
    }

    /// The keys that begin with `stem`, in order. A binary search finds the
    /// first of them, where a walk over [`Self::keys`] reads every one.
    pub fn keys_beginning<'a>(&'a self, stem: &'a str) -> impl Iterator<Item = &'static str> + 'a {
        let first = self.texts.partition_point(|text| *text < stem);
        self.texts[first..]
            .iter()
            .copied()
            .take_while(move |text| text.starts_with(stem))
    }

    #[inline]
    pub fn values(&self) -> std::slice::Iter<'_, T> {
        self.values.iter()
    }

    pub fn clear(&mut self) {
        *self = SpecMap::default();
    }

    #[inline]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&Name, &T)> + ExactSizeIterator {
        self.keys.iter().zip(self.values.iter())
    }
}

/// What changes a map. An entry comes or goes only while rules are loaded or a
/// mod patches them, and takes copies of the lists; a table of many entries is
/// collected at once.
impl<T: Clone> SpecMap<T> {
    #[inline]
    pub fn get_interned_mut(&mut self, key: Name) -> Option<&mut T> {
        self.position_of(key)
            .map(|index| &mut Arc::make_mut(&mut self.values)[index])
    }

    #[inline]
    pub fn get_mut(&mut self, key: impl SpecKey) -> Option<&mut T> {
        key.position_in(self)
            .map(|index| &mut Arc::make_mut(&mut self.values)[index])
    }

    pub fn insert(&mut self, key: String, value: T) -> Option<T> {
        let key = Name::new(&key);
        match self.keys.binary_search(&key) {
            Ok(index) => Some(std::mem::replace(
                &mut Arc::make_mut(&mut self.values)[index],
                value,
            )),
            Err(index) => {
                let mut keys = self.keys.to_vec();
                keys.insert(index, key);
                self.keys = keys.into();
                let mut values = self.values.to_vec();
                values.insert(index, value);
                self.values = values.into();
                self.reindex();
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<T> {
        let index = self
            .keys
            .binary_search_by(|probe| probe.as_str().cmp(key))
            .ok()?;
        let mut keys = self.keys.to_vec();
        keys.remove(index);
        self.keys = keys.into();
        let mut values = self.values.to_vec();
        let value = values.remove(index);
        self.values = values.into();
        self.reindex();
        Some(value)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str, &mut T) -> bool) {
        let mut index = 0;
        let mut kept = Vec::with_capacity(self.keys.len());
        let mut values = self.values.to_vec();
        values.retain_mut(|value| {
            let keeping = keep(&self.keys[index], value);
            kept.push(keeping);
            index += 1;
            keeping
        });
        self.values = values.into();
        let mut decision = kept.into_iter();
        let mut keys = self.keys.to_vec();
        keys.retain(|_| decision.next().unwrap_or(true));
        self.keys = keys.into();
        self.reindex();
    }

    #[inline]
    pub fn values_mut(&mut self) -> std::slice::IterMut<'_, T> {
        Arc::make_mut(&mut self.values).iter_mut()
    }

    #[inline]
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&Name, &mut T)> {
        self.keys
            .iter()
            .zip(Arc::make_mut(&mut self.values).iter_mut())
    }

    pub fn into_values(self) -> std::vec::IntoIter<T> {
        self.values.to_vec().into_iter()
    }
}

impl<T> std::ops::Index<&str> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &str) -> &T {
        self.get(key)
            .unwrap_or_else(|| panic!("no ruleset entry named {key:?}"))
    }
}

impl<T> std::ops::Index<&String> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &String) -> &T {
        &self[key.as_str()]
    }
}

impl<T> std::ops::Index<String> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: String) -> &T {
        &self[key.as_str()]
    }
}

impl<T> std::ops::Index<&&str> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &&str) -> &T {
        &self[*key]
    }
}

impl<T> std::ops::Index<&&String> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &&String) -> &T {
        &self[(*key).as_str()]
    }
}

impl<T> std::ops::Index<&&Name> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &&Name) -> &T {
        &self[**key]
    }
}

impl<T> std::ops::Index<Name> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: Name) -> &T {
        self.get_interned(key)
            .unwrap_or_else(|| panic!("no ruleset entry named {:?}", key.as_str()))
    }
}

impl<T> std::ops::Index<&Name> for SpecMap<T> {
    type Output = T;

    #[inline]
    fn index(&self, key: &Name) -> &T {
        &self[*key]
    }
}

impl<'a, T> IntoIterator for &'a SpecMap<T> {
    type Item = (&'a Name, &'a T);
    type IntoIter = std::iter::Zip<std::slice::Iter<'a, Name>, std::slice::Iter<'a, T>>;

    fn into_iter(self) -> Self::IntoIter {
        self.keys.iter().zip(self.values.iter())
    }
}

impl<T> FromIterator<(String, T)> for SpecMap<T> {
    fn from_iter<I: IntoIterator<Item = (String, T)>>(iter: I) -> Self {
        let ordered: BTreeMap<String, T> = iter.into_iter().collect();
        SpecMap::from(ordered)
    }
}

impl<T> FromIterator<(Name, T)> for SpecMap<T> {
    /// A table of what was worked out about some of the ruleset's names.
    fn from_iter<I: IntoIterator<Item = (Name, T)>>(iter: I) -> Self {
        let ordered: BTreeMap<Name, T> = iter.into_iter().collect();
        let mut map = SpecMap::default();
        let (keys, values): (Vec<Name>, Vec<T>) = ordered.into_iter().unzip();
        map.keys = keys.into();
        map.values = values.into();
        map.reindex();
        map
    }
}

impl<T: Clone> Extend<(String, T)> for SpecMap<T> {
    fn extend<I: IntoIterator<Item = (String, T)>>(&mut self, iter: I) {
        for (key, value) in iter {
            self.insert(key, value);
        }
    }
}

impl<T> From<BTreeMap<String, T>> for SpecMap<T> {
    fn from(entries: BTreeMap<String, T>) -> Self {
        let mut keys = Vec::with_capacity(entries.len());
        let mut values = Vec::with_capacity(entries.len());
        for (key, value) in entries {
            keys.push(Name::new(&key));
            values.push(value);
        }
        let mut map = SpecMap {
            keys: keys.into(),
            values: values.into(),
            ..SpecMap::default()
        };
        map.reindex();
        map
    }
}

impl<T: PartialEq> PartialEq for SpecMap<T> {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys && self.values == other.values
    }
}

impl<T: Serialize> Serialize for SpecMap<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for SpecMap<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<String, T>::deserialize(deserializer).map(SpecMap::from)
    }
}

#[cfg(test)]
mod tests {
    use super::{same_bytes, Arc, Name, SpecMap, EMPTY_INDEX};

    #[test]
    fn keeps_entries_in_key_order() {
        let mut map = SpecMap::new();
        map.insert("warrior".to_string(), 1);
        map.insert("archer".to_string(), 2);
        map.insert("slinger".to_string(), 3);
        let keys: Vec<&str> = map.keys().map(|name| name.as_str()).collect();
        assert_eq!(keys, ["archer", "slinger", "warrior"]);
        assert_eq!(map.values().copied().collect::<Vec<_>>(), [2, 3, 1]);
    }

    #[test]
    fn the_keys_of_a_stem_are_those_a_walk_finds() {
        let words = "a ab ab_ ab_a ab_b aba b government_plaza neighborhood";
        let map: SpecMap<usize> = (words.split(' ').enumerate())
            .map(|(value, key)| (key.to_string(), value))
            .collect();
        for stem in "a ab ab_ ab_b ab_c abb b c government_ z"
            .split(' ')
            .chain([""])
        {
            let walked = words.split(' ').filter(|key| key.starts_with(stem));
            assert!(map.keys_beginning(stem).eq(walked), "{stem:?}");
        }
        assert_eq!(SpecMap::<i32>::new().keys_beginning("a").count(), 0);
    }

    #[test]
    fn a_table_of_rows_is_asked_by_name() {
        let [archer, slinger, warrior] = ["archer", "slinger", "warrior"].map(Name::new);
        let rows: SpecMap<i32> = [(warrior, 1), (archer, 2)].into_iter().collect();
        assert_eq!(rows.get_interned(archer), Some(&2));
        assert_eq!(rows.get_interned(warrior), Some(&1));
        assert_eq!(rows.get_interned(slinger), None);
        assert!(rows.keys().eq([&archer, &warrior]));
        assert_eq!((rows["archer"], rows.len()), (2, 2));
        // Of two rows for one name the later stands, as in any map.
        let rows: SpecMap<i32> = [(archer, 1), (archer, 2)].into_iter().collect();
        assert_eq!((rows[archer], rows.len()), (2, 1));
        let none: SpecMap<i32> = std::iter::empty::<(Name, i32)>().collect();
        assert_eq!(none.get_interned(archer), None);
    }

    #[test]
    fn sparse_name_slots_survive_removal_and_reindexing() {
        let early = Name::new("early_test_slot");
        let gap = Name::new("unused_test_slot");
        let late = Name::new("late_test_slot");
        let mut map = SpecMap::new();
        map.insert(late.to_string(), 3);
        map.insert(early.to_string(), 1);
        assert_eq!(map.by_slot[0], EMPTY_INDEX);
        assert_eq!(map.by_slot[gap.slot()], EMPTY_INDEX);
        assert_eq!((map[early], map[late]), (1, 3));
        assert_eq!(map.remove(early.as_str()), Some(1));
        assert_eq!(map.get_interned(early), None);
        assert_eq!(map[late], 3);
        map.clear();
        assert_eq!(map.get_interned(late), None);
        map.insert(gap.to_string(), 2);
        assert_eq!(map[gap], 2);
        assert_eq!(map.get_interned(late), None);
    }

    #[test]
    fn a_copy_shares_its_entries_until_one_of_the_two_is_changed() {
        let words = ["archer", "slinger", "warrior"];
        let map: SpecMap<String> = (words.iter())
            .map(|key| (key.to_string(), key.to_string()))
            .collect();
        let shared = |a: &SpecMap<String>, b: &SpecMap<String>| {
            (
                std::ptr::eq(a.values().as_slice(), b.values().as_slice()),
                Arc::ptr_eq(&a.by_slot, &b.by_slot) && Arc::ptr_eq(&a.table, &b.table),
            )
        };
        let mut copy = map.clone();
        assert_eq!(shared(&map, &copy), (true, true));
        // Asking for a name nobody has changes nothing.
        assert!(copy.get_mut("knight").is_none());
        assert_eq!(shared(&map, &copy), (true, true));
        // A changed entry leaves the other map as it was, and the names shared.
        copy.get_mut("archer").unwrap().push('s');
        assert_eq!(shared(&map, &copy), (false, true));
        assert_eq!(
            (map["archer"].as_str(), copy["archer"].as_str()),
            ("archer", "archers")
        );
        // So does every other way to change one.
        let mut copy = map.clone();
        copy.values_mut().for_each(String::clear);
        let mut copy = map.clone();
        copy.iter_mut().for_each(|(_, value)| value.clear());
        let mut copy = map.clone();
        *copy.get_interned_mut(Name::new("slinger")).unwrap() = String::new();
        let mut copy = map.clone();
        copy.insert("warrior".to_string(), String::new());
        copy.insert("knight".to_string(), String::new());
        assert_eq!(
            (copy.len(), copy.remove("archer").as_deref()),
            (4, Some("archer"))
        );
        let mut copy = map.clone();
        copy.retain(|key, value| {
            value.clear();
            key != "slinger"
        });
        assert!(copy
            .keys()
            .map(|key| key.as_str())
            .eq(["archer", "warrior"]));
        copy.clear();
        assert!(copy.is_empty() && copy.get("archer").is_none());
        assert!(map
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .eq(words.map(|key| (key, key))));
        assert!(words.iter().all(|key| map[*key] == *key));
    }

    #[test]
    fn a_copy_has_the_number_of_its_names_until_one_comes_or_goes() {
        let mut map: SpecMap<i32> = [("archer".to_string(), 1)].into_iter().collect();
        let names = map.names_id();
        let mut copy = map.clone();
        *copy.get_mut("archer").unwrap() = 4;
        assert_eq!(copy.insert("archer".to_string(), 5), Some(4));
        assert_eq!(copy.names_id(), names);
        copy.insert("slinger".to_string(), 2);
        let more = copy.names_id();
        assert_eq!(copy.remove("slinger"), Some(2));
        copy.retain(|_, _| true);
        map.clear();
        assert_eq!(map.names_id(), SpecMap::<i32>::new().names_id());
        let alike: SpecMap<i32> = [("archer".to_string(), 1)].into_iter().collect();
        let ids = [
            names,
            more,
            copy.names_id(),
            map.names_id(),
            alike.names_id(),
        ];
        assert_eq!(std::collections::BTreeSet::from(ids).len(), ids.len());
    }

    #[test]
    fn finds_replaces_and_removes() {
        let mut map = SpecMap::new();
        for name in ["a", "bb", "ccc", "dddddddd", "eeeeeeeee", "f"] {
            map.insert(name.to_string(), name.len());
        }
        for name in ["a", "bb", "ccc", "dddddddd", "eeeeeeeee", "f"] {
            assert_eq!(map.get(name), Some(&name.len()));
            assert_eq!(
                map.get_key_value(name),
                Some((&Name::new(name), &name.len()))
            );
            assert!(map.contains_key(name));
        }
        assert_eq!(map.get("missing"), None);
        assert_eq!(map.get_key_value("missing"), None);
        assert_eq!(map.insert("bb".to_string(), 99), Some(2));
        assert_eq!(map["bb"], 99);
        assert_eq!(map.get_key_value("bb"), Some((&Name::new("bb"), &99)));
        assert_eq!(map.remove("bb"), Some(99));
        assert_eq!(map.get("bb"), None);
        assert_eq!(map.get_key_value("bb"), None);
        assert_eq!(map.len(), 5);
    }

    /// Every length a word boundary can split, each with a one-byte change
    /// at every position: the inline comparison agrees with `==` on every
    /// pair, and the table finds every key.
    #[test]
    fn keys_of_every_length_compare_and_hash_exactly() {
        let keys: Vec<String> = (0..=24u8)
            .flat_map(|len| {
                let base: Vec<u8> = (0..len).map(|i| b'a' + i % 26).collect();
                let changed = (0..usize::from(len)).map({
                    let base = base.clone();
                    move |at| {
                        let mut bytes = base.clone();
                        bytes[at] = b'Z';
                        bytes
                    }
                });
                std::iter::once(base).chain(changed)
            })
            .map(|bytes| String::from_utf8(bytes).unwrap())
            .collect();
        for a in &keys {
            for b in &keys {
                assert_eq!(
                    same_bytes(a.as_bytes(), b.as_bytes()),
                    a == b,
                    "{a:?} vs {b:?}"
                );
            }
        }
        let map: SpecMap<usize> = keys.iter().cloned().zip(0..).collect();
        assert_eq!(map.len(), keys.len());
        for (index, key) in keys.iter().enumerate() {
            assert_eq!(map.get(key), Some(&index), "{key:?}");
        }
        assert_eq!(map.get("Zabc"), None);
    }

    /// A name and its text find the same entry through every lookup, so a
    /// caller that holds a `Name` and now skips the hash reads exactly what
    /// it read by text. A name interned after the table was built, or one
    /// the table never held, misses by both routes.
    #[test]
    // The borrows are the point: each key type takes its own path.
    #[allow(clippy::needless_borrows_for_generic_args)]
    fn a_name_and_its_text_find_the_same_entry() {
        let mut map: SpecMap<usize> = SpecMap::new();
        for (index, text) in ["campus", "campus_x", "theater", "theater2", "a"]
            .into_iter()
            .enumerate()
        {
            map.insert(text.to_string(), index);
        }
        for text in ["campus", "campus_x", "theater", "theater2", "a", "missing"] {
            let name = Name::new(text);
            let owned = text.to_string();
            assert_eq!(map.get(name), map.get(text), "{text}");
            assert_eq!(map.get(&name), map.get(&owned), "{text}");
            assert_eq!(map.get(&&name), map.get(&text), "{text}");
            assert_eq!(map.get_key_value(name), map.get_key_value(text), "{text}");
            assert_eq!(map.contains_key(&name), map.contains_key(text), "{text}");
        }
        let late = Name::new("interned_after_the_table_was_built");
        assert_eq!(map.get(late), None);
        assert!(!map.contains_key(late));
        if let Some(value) = map.get_mut(Name::new("theater")) {
            *value = 40;
        }
        assert_eq!(map["theater"], 40);
    }
}
