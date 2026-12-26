//! An ordered set of [`Name`]s with a bit for each.
//!
//! What a player knows and holds — technologies, civics, policy cards — is asked
//! about far more often than it changes. A `BTreeSet<Name>` compares text at
//! every node it passes on the way to an answer; here the answer is one bit.
//! It reads out in the order of the text, as a `BTreeSet` does, and is saved the
//! same way. A copy shares the names until one of the two is written to.

use crate::name::Name;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Default)]
struct Held {
    /// Bit `id % 64` of word `id / 64` for each name.
    bits: Vec<u64>,
    /// In the order of the text.
    names: Vec<Name>,
}

#[derive(Clone, Default)]
pub struct NameSet(Arc<Held>);

/// A [`Name`], or the text of one.
pub trait NameKey {
    /// Its place in `names`, or where it would go.
    fn place(&self, names: &[Name]) -> Result<usize, usize>;

    #[inline]
    fn is_in(&self, set: &NameSet) -> bool {
        self.place(&set.0.names).is_ok()
    }
}

impl NameKey for Name {
    fn place(&self, names: &[Name]) -> Result<usize, usize> {
        names.binary_search(self)
    }

    #[inline]
    fn is_in(&self, set: &NameSet) -> bool {
        let id = self.id() as usize;
        let word = set.0.bits.get(id / 64).copied().unwrap_or(0);
        word >> (id % 64) & 1 == 1
    }
}

impl NameKey for str {
    fn place(&self, names: &[Name]) -> Result<usize, usize> {
        names.binary_search_by(|name| name.as_str().cmp(self))
    }
}

impl NameSet {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn contains<K: NameKey + ?Sized>(&self, name: &K) -> bool {
        name.is_in(self)
    }

    /// Whether `name` was not there yet.
    pub fn insert(&mut self, name: Name) -> bool {
        if self.contains(&name) {
            return false;
        }
        let held = Arc::make_mut(&mut self.0);
        let id = name.id() as usize;
        if held.bits.len() <= id / 64 {
            held.bits.resize(id / 64 + 1, 0);
        }
        held.bits[id / 64] |= 1 << (id % 64);
        let at = held.names.partition_point(|other| *other < name);
        held.names.insert(at, name);
        true
    }

    /// Whether `name` was there.
    pub fn remove<K: NameKey + ?Sized>(&mut self, name: &K) -> bool {
        let Ok(at) = name.place(&self.0.names) else {
            return false;
        };
        let held = Arc::make_mut(&mut self.0);
        let id = held.names.remove(at).id() as usize;
        held.bits[id / 64] &= !(1 << (id % 64));
        true
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Name) -> bool) {
        let gone: Vec<Name> = self.iter().copied().filter(|name| !keep(name)).collect();
        for name in gone {
            self.remove(&name);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn iter(&self) -> std::slice::Iter<'_, Name> {
        self.0.names.iter()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.0.names.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.0.names.is_empty()
    }

    pub fn difference<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a Name> {
        self.iter().filter(|name| !other.contains(*name))
    }

    pub fn is_subset(&self, other: &Self) -> bool {
        self.iter().all(|name| other.contains(name))
    }
}

impl PartialEq for NameSet {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.names == other.0.names
    }
}

impl Eq for NameSet {}

impl fmt::Debug for NameSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl Extend<Name> for NameSet {
    fn extend<I: IntoIterator<Item = Name>>(&mut self, names: I) {
        for name in names {
            self.insert(name);
        }
    }
}

impl FromIterator<Name> for NameSet {
    fn from_iter<I: IntoIterator<Item = Name>>(names: I) -> Self {
        let mut set = Self::default();
        set.extend(names);
        set
    }
}

impl<const N: usize> From<[Name; N]> for NameSet {
    fn from(names: [Name; N]) -> Self {
        names.into_iter().collect()
    }
}

impl<'a> IntoIterator for &'a NameSet {
    type Item = &'a Name;
    type IntoIter = std::slice::Iter<'a, Name>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for NameSet {
    type Item = Name;
    type IntoIter = std::vec::IntoIter<Name>;
    fn into_iter(self) -> Self::IntoIter {
        let held = Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone());
        held.names.into_iter()
    }
}

impl Serialize for NameSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.names.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for NameSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Vec::<Name>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Whatever is done to it, it answers as the `BTreeSet` it stands in for.
    #[test]
    fn it_answers_as_an_ordered_set_does() {
        let names: Vec<Name> = (0..300)
            .map(|n| Name::new(&format!("name set {}", n * 7919 % 300)))
            .collect();
        let (mut set, mut plain) = (NameSet::new(), BTreeSet::new());
        let mut rng = crate::rng::Rng::new(5);
        for step in 0..600 {
            let name = names[rng.below(names.len())];
            let before = (set.clone(), plain.clone());
            if rng.below(5) < 3 {
                assert_eq!(set.insert(name), plain.insert(name));
            } else if step % 2 == 0 {
                assert_eq!(set.remove(&name), plain.remove(&name));
            } else {
                assert_eq!(set.remove(name.as_str()), plain.remove(&name));
            }
            assert!(set.iter().eq(plain.iter()), "step {step}");
            assert!(before.0.iter().eq(before.1.iter()), "a copy changed");
            assert_eq!(set == before.0, plain == before.1);
            assert_eq!(set.is_subset(&before.0), plain.is_subset(&before.1));
            assert!(set.difference(&before.0).eq(plain.difference(&before.1)));
            for name in &names {
                assert_eq!(set.contains(name), plain.contains(name));
                assert_eq!(set.contains(name.as_str()), plain.contains(name));
            }
        }
        let saved = serde_json::to_string(&set).unwrap();
        assert_eq!(saved, serde_json::to_string(&plain).unwrap());
        assert_eq!(serde_json::from_str::<NameSet>(&saved).unwrap(), set);
        set.retain(|name| name.len() % 2 == 0);
        plain.retain(|name| name.len() % 2 == 0);
        assert!(set.into_iter().eq(plain));
    }
}
