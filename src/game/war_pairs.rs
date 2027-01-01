//! Who is at war with whom.
//!
//! Whether two seats are at war is asked some fifty thousand times a turn late in a game, and
//! answered each time by a search of the ordered pairs; the pairs themselves change only when
//! a war begins or ends. So each seat has a row of bits beside them, one for every seat its
//! pairs name, which the same calls write.
//!
//! The bits are shared by the copies of a board, as the pairs are. A table of them in `Game`
//! itself cost more to copy than it saved (#7640).

use std::collections::{btree_set, BTreeSet};
use std::ops::Deref;
use std::sync::Arc;

type Pair = (usize, usize);

/// The seats that have a bit. Of a pair that names a later one, only the pairs know.
const SEATS: usize = 64;

/// The pairs of seats at war, in order. Copies share them until one is written.
#[derive(Clone, Default)]
pub struct WarPairs(Arc<Wars>);

#[derive(Clone)]
struct Wars {
    pairs: BTreeSet<Pair>,
    /// A new number at every write: where two are equal, so are the pairs. No pairs: 0.
    written: u64,
    /// Bit `b` of row `a` is set where `(a, b)` is one of the pairs.
    rows: [u64; SEATS],
}

impl Default for Wars {
    fn default() -> Self {
        Self {
            pairs: BTreeSet::new(),
            written: 0,
            rows: [0; SEATS],
        }
    }
}

impl Wars {
    fn mark(&mut self, (a, b): Pair, at_war: bool) {
        self.written = super::next_cow_state_id();
        if a < SEATS && b < SEATS {
            let bit = 1 << b;
            if at_war {
                self.rows[a] |= bit;
            } else {
                self.rows[a] &= !bit;
            }
        }
    }
}

impl WarPairs {
    /// Whether `pair` is one of them, in this order.
    #[inline]
    pub fn contains(&self, pair: &Pair) -> bool {
        let &(a, b) = pair;
        if a < SEATS && b < SEATS {
            (self.0.rows[a] >> b) & 1 == 1
        } else {
            self.0.pairs.contains(pair)
        }
    }

    /// Equal on two reads when no war began or ended in between.
    #[inline]
    pub(super) fn written(&self) -> u64 {
        self.0.written
    }

    /// Whether `pair` was not there before.
    pub fn insert(&mut self, pair: Pair) -> bool {
        if self.contains(&pair) {
            return false;
        }
        let wars = Arc::make_mut(&mut self.0);
        wars.mark(pair, true);
        wars.pairs.insert(pair)
    }

    /// Whether `pair` was there.
    pub fn remove(&mut self, pair: &Pair) -> bool {
        if !self.contains(pair) {
            return false;
        }
        let wars = Arc::make_mut(&mut self.0);
        wars.mark(*pair, false);
        wars.pairs.remove(pair)
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn retain(&mut self, stays: impl FnMut(&Pair) -> bool) {
        let mut pairs = self.0.pairs.clone();
        pairs.retain(stays);
        *self = pairs.into_iter().collect();
    }
}

/// Everything that only reads the pairs.
impl Deref for WarPairs {
    type Target = BTreeSet<Pair>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0.pairs
    }
}

impl PartialEq for WarPairs {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.pairs == other.0.pairs
    }
}

impl Eq for WarPairs {}

impl std::fmt::Debug for WarPairs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.pairs.fmt(f)
    }
}

impl Extend<Pair> for WarPairs {
    fn extend<I: IntoIterator<Item = Pair>>(&mut self, pairs: I) {
        for pair in pairs {
            self.insert(pair);
        }
    }
}

impl FromIterator<Pair> for WarPairs {
    fn from_iter<I: IntoIterator<Item = Pair>>(pairs: I) -> Self {
        let mut wars = Self::default();
        wars.extend(pairs);
        wars
    }
}

impl IntoIterator for WarPairs {
    type Item = Pair;
    type IntoIter = btree_set::IntoIter<Pair>;

    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.0).pairs.into_iter()
    }
}

impl<'a> IntoIterator for &'a WarPairs {
    type Item = &'a Pair;
    type IntoIter = btree_set::Iter<'a, Pair>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.pairs.iter()
    }
}

#[cfg(test)]
mod tests;
