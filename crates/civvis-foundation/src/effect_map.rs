//! The numeric effects a ruleset entry carries, keyed by name.
//!
//! A building's or a policy card's `effects` used to be a
//! `BTreeMap<String, f64>`, and the engine asks those maps one question far
//! more than any other: "does this entry grant *that* effect?", for every
//! building in a city and every card on a seat, many times per city yield.
//! A tree answers it with a string *ordering* comparison per entry it passes,
//! and the answer is nearly always "no". Measured on the site's world (seed 7,
//! turns ~150-210), those lookups under `city_building_effect` and
//! `policy_effect` were 2.5% of the stepping thread.
//!
//! An entry carries a handful of effects. Kept as a short vector in the same
//! key order, a lookup by text is a scan whose comparisons are equality tests
//! (unequal lengths reject without reading a byte), and a lookup by an
//! interned [`Name`] compares one integer per entry. Iteration, serialization
//! and every value are what the tree gave, so nothing that reads the map can
//! tell the difference except by the clock.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::name::Name;
use crate::specmap::SpecMap;

/// An effect's key as the effect lookups (`Game::policy_effect`,
/// `governor_effect`, `city_building_effect`, …) take it: its text, or the
/// [`Name`] that text interns to. A call site that writes
/// `crate::name!("shrine_food")` interns its literal once, and every lookup
/// after that is by integer: the effect index answers with one array read
/// (see [`crate::specmap::SpecKey`]) and an [`EffectMap`] compares ids, where
/// the text was hashed, probed and compared byte for byte on every call. A
/// name's id is its text's, so both find the same entry.
pub trait EffectKey: crate::specmap::SpecKey + Copy {
    /// The key's text, for the paths that are still keyed by it (runtime
    /// modifier bundles, read traces, per-turn aggregates).
    fn text(&self) -> &str;
    /// This key's value in `effects`.
    fn in_effects(self, effects: &EffectMap) -> Option<f64>;
}

impl EffectKey for &str {
    #[inline]
    fn text(&self) -> &str {
        self
    }

    #[inline]
    fn in_effects(self, effects: &EffectMap) -> Option<f64> {
        effects.get(self).copied()
    }
}

impl EffectKey for &String {
    #[inline]
    fn text(&self) -> &str {
        self.as_str()
    }

    #[inline]
    fn in_effects(self, effects: &EffectMap) -> Option<f64> {
        effects.get(self).copied()
    }
}

impl EffectKey for &&str {
    #[inline]
    fn text(&self) -> &str {
        self
    }

    #[inline]
    fn in_effects(self, effects: &EffectMap) -> Option<f64> {
        effects.get(self).copied()
    }
}

impl EffectKey for Name {
    #[inline]
    fn text(&self) -> &str {
        self.as_str()
    }

    #[inline]
    fn in_effects(self, effects: &EffectMap) -> Option<f64> {
        effects.get_name(self)
    }
}

impl EffectKey for &Name {
    #[inline]
    fn text(&self) -> &str {
        self.as_str()
    }

    #[inline]
    fn in_effects(self, effects: &EffectMap) -> Option<f64> {
        effects.get_name(*self)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EffectMap {
    /// In ascending key order, as the `BTreeMap` iterated.
    entries: Vec<(String, f64)>,
    /// `Name::id` of each key, index for index.
    /// Each key interned, index for index with `entries`.
    names: Vec<Name>,
}

impl EffectMap {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[inline]
    fn position(&self, key: &str) -> Option<usize> {
        // Inline word compares rather than `==`, which calls the C library's
        // `memcmp` for every entry whose key has the same length.
        self.entries
            .iter()
            .position(|(entry, _)| crate::specmap::same_bytes(entry.as_bytes(), key.as_bytes()))
    }

    #[inline]
    pub fn get(&self, key: &str) -> Option<&f64> {
        self.position(key).map(|index| &self.entries[index].1)
    }

    #[inline]
    pub fn get_mut(&mut self, key: &str) -> Option<&mut f64> {
        self.position(key).map(|index| &mut self.entries[index].1)
    }

    #[inline]
    pub fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// The value for an interned key: one integer comparison per entry.
    #[inline]
    pub fn get_name(&self, key: Name) -> Option<f64> {
        self.names
            .iter()
            .position(|entry| *entry == key)
            .map(|index| self.entries[index].1)
    }

    pub fn insert(&mut self, key: String, value: f64) -> Option<f64> {
        match self
            .entries
            .binary_search_by(|(entry, _)| entry.as_str().cmp(key.as_str()))
        {
            Ok(index) => Some(std::mem::replace(&mut self.entries[index].1, value)),
            Err(index) => {
                self.names.insert(index, Name::new(&key));
                self.entries.insert(index, (key, value));
                None
            }
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<f64> {
        let index = self.position(key)?;
        self.names.remove(index);
        Some(self.entries.remove(index).1)
    }

    #[inline]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&String, &f64)> + ExactSizeIterator {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    /// Every entry by its interned key, in key order.
    #[inline]
    pub fn iter_named(&self) -> impl Iterator<Item = (Name, f64)> + '_ {
        self.names
            .iter()
            .zip(&self.entries)
            .map(|(name, (_, value))| (*name, *value))
    }

    #[inline]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &String> + ExactSizeIterator {
        self.entries.iter().map(|(key, _)| key)
    }

    #[inline]
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &f64> + ExactSizeIterator {
        self.entries.iter().map(|(_, value)| value)
    }
}

/// What `N` effects are worth to each entry that has one of them: the policy
/// cards that pay an Amenity, say, with what each pays. Asked by name, and
/// added up over the names somebody holds.
#[derive(Clone, Debug)]
pub struct EffectRows<const N: usize> {
    effects: [Name; N],
    rows: SpecMap<[f64; N]>,
}

impl<const N: usize> EffectRows<N> {
    pub fn of<'a>(
        effects: [Name; N],
        entries: impl IntoIterator<Item = (&'a Name, &'a EffectMap)>,
    ) -> Self {
        let rows = entries.into_iter().filter_map(|(&name, worth)| {
            let row = effects.map(|effect| worth.get_name(effect).unwrap_or(0.0));
            row.iter().any(|&worth| worth != 0.0).then_some((name, row))
        });
        let rows = rows.collect();
        Self { effects, rows }
    }

    /// The effects, in the order of a row.
    #[inline]
    pub fn effects(&self) -> &[Name; N] {
        &self.effects
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    #[inline]
    pub fn get(&self, name: Name) -> Option<&[f64; N]> {
        self.rows.get_interned(name)
    }

    /// What `effect`, one of the table's, is worth to `name`.
    pub fn worth(&self, name: Name, effect: Name) -> f64 {
        let at = self.effects.iter().position(|named| *named == effect);
        let at = at.expect("an effect of the table");
        self.get(name).map_or(0.0, |row| row[at])
    }

    /// Each effect, over all of `held`.
    #[inline]
    pub fn sum<'a>(&self, held: impl IntoIterator<Item = &'a Name>) -> [f64; N] {
        let mut sum = [0.0; N];
        if self.is_empty() {
            return sum;
        }
        for row in held.into_iter().filter_map(|&name| self.get(name)) {
            for (total, worth) in sum.iter_mut().zip(row) {
                *total += worth;
            }
        }
        sum
    }
}

impl<'a> IntoIterator for &'a EffectMap {
    type Item = (&'a String, &'a f64);
    type IntoIter = std::iter::Map<
        std::slice::Iter<'a, (String, f64)>,
        fn(&'a (String, f64)) -> (&'a String, &'a f64),
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter().map(|(key, value)| (key, value))
    }
}

impl From<BTreeMap<String, f64>> for EffectMap {
    fn from(map: BTreeMap<String, f64>) -> Self {
        let names = map.keys().map(|key| Name::new(key)).collect();
        EffectMap {
            entries: map.into_iter().collect(),
            names,
        }
    }
}

impl FromIterator<(String, f64)> for EffectMap {
    fn from_iter<I: IntoIterator<Item = (String, f64)>>(iter: I) -> Self {
        EffectMap::from(iter.into_iter().collect::<BTreeMap<_, _>>())
    }
}

impl Extend<(String, f64)> for EffectMap {
    fn extend<I: IntoIterator<Item = (String, f64)>>(&mut self, iter: I) {
        for (key, value) in iter {
            self.insert(key, value);
        }
    }
}

impl std::ops::Index<&str> for EffectMap {
    type Output = f64;

    #[inline]
    fn index(&self, key: &str) -> &f64 {
        self.get(key)
            .unwrap_or_else(|| panic!("no effect named {key}"))
    }
}

impl Serialize for EffectMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.iter())
    }
}

impl<'de> Deserialize<'de> for EffectMap {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::<String, f64>::deserialize(deserializer).map(EffectMap::from)
    }
}

#[cfg(test)]
mod tests {
    use super::{EffectMap, EffectRows};
    use crate::name::Name;
    use std::collections::BTreeMap;

    fn tree() -> BTreeMap<String, f64> {
        [("zeta", 1.0), ("alpha", 2.5), ("mid_key", -3.0), ("b", 0.0)]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect()
    }

    #[test]
    fn rows_hold_what_each_name_is_worth_and_add_up() {
        let effects = |pairs: &[(&str, f64)]| {
            let pairs = pairs
                .iter()
                .map(|&(effect, worth)| (effect.to_string(), worth));
            EffectMap::from(pairs.collect::<BTreeMap<_, _>>())
        };
        let [housing, amenity] = ["city_housing", "city_amenities"].map(Name::new);
        let [both, one, neither] = ["both", "one", "neither"].map(Name::new);
        let cards = [
            (
                both,
                effects(&[("city_housing", 2.0), ("city_amenities", 1.0)]),
            ),
            (one, effects(&[("city_amenities", 0.5), ("gold", 9.0)])),
            (neither, effects(&[("gold", 9.0), ("city_housing", 0.0)])),
        ];
        let entries = cards.iter().map(|(name, effects)| (name, effects));
        let rows = EffectRows::of([housing, amenity], entries);
        assert_eq!(rows.get(both), Some(&[2.0, 1.0]));
        assert_eq!(rows.get(neither), None);
        assert_eq!(rows.worth(one, amenity), 0.5);
        assert_eq!(rows.worth(one, housing), 0.0);
        assert_eq!(rows.worth(neither, housing), 0.0);
        assert_eq!(rows.sum(&[both, neither, one]), [2.0, 1.5]);
        assert_eq!(rows.sum(&[]), [0.0, 0.0]);
    }

    #[test]
    fn reads_iterates_and_serializes_as_the_tree_did() {
        let tree = tree();
        let map = EffectMap::from(tree.clone());
        assert_eq!(map.len(), tree.len());
        assert!(map.iter().eq(tree.iter()));
        assert!(map.keys().eq(tree.keys()));
        for key in ["zeta", "alpha", "mid_key", "b", "missing", ""] {
            assert_eq!(map.get(key), tree.get(key));
            assert_eq!(map.contains_key(key), tree.contains_key(key));
            assert_eq!(map.get_name(Name::new(key)), tree.get(key).copied());
        }
        assert_eq!(
            serde_json::to_string(&map).unwrap(),
            serde_json::to_string(&tree).unwrap()
        );
        let back: EffectMap = serde_json::from_str(&serde_json::to_string(&tree).unwrap()).unwrap();
        assert_eq!(back, map);
    }

    #[test]
    fn inserts_and_removes_keep_order_and_names_in_step() {
        let mut tree = tree();
        let mut map = EffectMap::from(tree.clone());
        assert_eq!(map.insert("c".into(), 9.0), tree.insert("c".into(), 9.0));
        assert_eq!(
            map.insert("alpha".into(), 7.0),
            tree.insert("alpha".into(), 7.0)
        );
        assert_eq!(map.remove("zeta"), tree.remove("zeta"));
        assert_eq!(map.remove("zeta"), tree.remove("zeta"));
        assert!(map.iter().eq(tree.iter()));
        for key in ["c", "alpha", "zeta", "b", "mid_key"] {
            assert_eq!(map.get_name(Name::new(key)), tree.get(key).copied());
        }
    }
}
