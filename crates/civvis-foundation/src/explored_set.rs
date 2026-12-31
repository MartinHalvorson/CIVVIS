//! A civilization's explored ground: ordered for iteration, hashed for lookup.
//!
//! `Player::explored` is asked "has this tile been seen?" from every corner of
//! the AI — exploration goals, naval recon, scout inference, the visibility
//! refresh — and as a `BTreeSet<Pos>` each answer was a tree descent. A
//! native profile of the site game put `BTreeSet<Pos>::contains` at 4.6% of
//! all self time, the largest single leaf in the engine.
//!
//! The ordered set stays: iteration, set algebra and saves read it exactly as
//! before, so nothing that depends on order can change. Beside it sits a
//! hashed copy that answers [`ExploredSet::contains`]. There is deliberately
//! no `DerefMut`: every write goes through a method here that updates both, so
//! the copy can never drift from the set it mirrors.
//!
//! Both live behind one `Arc`, shared until written. A `Player` is copied
//! whenever a shared seat is first written — a look-ahead clone tallying a
//! kill, the Loyalty forecast noting a historic moment — and that copy used
//! to deep-clone thousands of explored tiles twice over, then free them node
//! by node. Now it bumps a count; the first write to a shared set copies it
//! once, as the eager clone always did, and a write that changes nothing
//! (inserting a tile already seen) copies nothing at all.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

static NEXT_EXPLORED_STATE_ID: AtomicU64 = AtomicU64::new(1);

#[inline]
fn next_explored_state_id() -> u64 {
    NEXT_EXPLORED_STATE_ID.fetch_add(1, Ordering::Relaxed)
}

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::fast_map::FastSet;
use crate::Pos;

const BIT_W: u32 = 128;
const BIT_H: u32 = 256;

#[derive(Clone, Default)]
pub struct ExploredSet {
    sets: Arc<Sets>,
}

#[derive(Default)]
struct Sets {
    state_id: u64,
    len: usize,
    /// Dense 2D bitset indexed by offset column `col = q + (r >> 1)` and row `r`
    /// for `0 <= col < 128 && 0 <= r < 256` (2 `u64`s per row, ~736 bytes on a
    /// 74x46 map), keeping 100% of standard map coordinates — including negative
    /// axial `q` tiles — in L1 cache so `overflow` stays empty.
    bits: Vec<u64>,
    /// Fallback hashed index only for out-of-range coordinates.
    overflow: FastSet<Pos>,
    /// Lazily materialized ordered view for `Deref<Target = BTreeSet<Pos>>`,
    /// iteration, `Debug`, and `Serialize`. Kept empty on `Clone` so
    /// copy-on-write forks only copy the compact ~736-byte bitset.
    ordered: OnceLock<BTreeSet<Pos>>,
}

impl Clone for Sets {
    fn clone(&self) -> Self {
        Self {
            state_id: self.state_id,
            len: self.len,
            bits: self.bits.clone(),
            overflow: self.overflow.clone(),
            ordered: OnceLock::new(),
        }
    }
}

/// Non-pinning value snapshot of an [`ExploredSet`]: keeps only a monotonic
/// `state_id` and the compact ~736-byte inline 2D bitset (plus any out-of-range
/// overflow coordinates), never holding a strong or weak `Arc` reference to
/// `Sets` so live reveals mutate strictly in place with zero reallocation or
/// `BTreeSet<Pos>` deep clones.
#[derive(Clone, Default)]
pub struct ExploredSnapshot {
    state_id: u64,
    len: usize,
    bits: Vec<u64>,
    overflow: Vec<Pos>,
}

#[inline]
fn trimmed_bits(bits: &[u64]) -> &[u64] {
    let mut end = bits.len();
    while end > 0 && bits[end - 1] == 0 {
        end -= 1;
    }
    &bits[..end]
}

impl ExploredSnapshot {
    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn contains(&self, pos: &Pos) -> bool {
        if let Some((word, mask)) = Sets::bit_slot(*pos) {
            self.bits.get(word).is_some_and(|&w| (w & mask) != 0)
        } else {
            !self.overflow.is_empty() && self.overflow.binary_search(pos).is_ok()
        }
    }

    #[inline]
    pub fn matches(&self, other: &ExploredSet) -> bool {
        if self.state_id != 0 && self.state_id == other.sets.state_id {
            return true;
        }
        if self.len != other.sets.len || self.overflow.len() != other.sets.overflow.len() {
            return false;
        }
        if trimmed_bits(&self.bits) != trimmed_bits(&other.sets.bits) {
            return false;
        }
        self.overflow.is_empty()
            || self
                .overflow
                .iter()
                .all(|pos| other.sets.overflow.contains(pos))
    }

    /// Whether `set` holds every position this did.
    pub fn is_subset_of(&self, set: &ExploredSet) -> bool {
        let now = |word: usize| set.sets.bits.get(word).copied().unwrap_or(0);
        (self.bits.iter().enumerate()).all(|(word, then)| then & !now(word) == 0)
            && (self.overflow.iter()).all(|pos| set.sets.overflow.contains(pos))
    }

    /// Append every position present in exactly one of `self` or `other`.
    /// When neither set has out-of-range overflow coordinates (100% of
    /// standard maps), runs a single ~92-word XOR scan over the inline 2D
    /// bitsets instead of walking a 1,500-node `BTreeSet::symmetric_difference`.
    pub fn symmetric_difference_into(&self, other: &ExploredSet, out: &mut Vec<Pos>) {
        if self.state_id != 0 && self.state_id == other.sets.state_id {
            return;
        }
        let a_bits = &self.bits;
        let b_bits = &other.sets.bits;
        let n = a_bits.len().max(b_bits.len());
        for w in 0..n {
            let aw = a_bits.get(w).copied().unwrap_or(0);
            let bw = b_bits.get(w).copied().unwrap_or(0);
            let mut diff = aw ^ bw;
            if diff != 0 {
                let row = (w >> 1) as i32;
                let col_hi = ((w & 1) << 6) as i32;
                let row_half = row >> 1;
                while diff != 0 {
                    let bit = diff.trailing_zeros() as i32;
                    diff &= diff - 1;
                    let col = col_hi | bit;
                    let q = col.wrapping_sub(row_half);
                    out.push((q, row));
                }
            }
        }
        if !self.overflow.is_empty() || !other.sets.overflow.is_empty() {
            for &pos in &self.overflow {
                if !other.sets.overflow.contains(&pos) {
                    out.push(pos);
                }
            }
            for &pos in &other.sets.overflow {
                if self.overflow.binary_search(&pos).is_err() {
                    out.push(pos);
                }
            }
        }
    }
}

impl Sets {
    #[inline]
    fn bit_slot(pos: Pos) -> Option<(usize, u64)> {
        let uy = pos.1 as u32;
        if uy < BIT_H {
            // `pos.0 -> pos.0.wrapping_add(pos.1 >> 1)` is a bijection on `i32`
            // for every fixed `pos.1`, so distinct positions never collide while
            // every valid standard hex-map tile (`0 <= col < 128`) lands inline.
            let ux = pos.0.wrapping_add(pos.1 >> 1) as u32;
            if ux < BIT_W {
                let word = ((uy << 1) | (ux >> 6)) as usize;
                return Some((word, 1u64 << (ux & 63)));
            }
        }
        None
    }

    #[inline]
    fn contains_index(&self, pos: &Pos) -> bool {
        if let Some((word, mask)) = Self::bit_slot(*pos) {
            self.bits.get(word).is_some_and(|&w| (w & mask) != 0)
        } else {
            !self.overflow.is_empty() && self.overflow.contains(pos)
        }
    }

    #[inline]
    fn insert_index(&mut self, pos: Pos) {
        if let Some((word, mask)) = Self::bit_slot(pos) {
            if word >= self.bits.len() {
                let new_len = (word | 1) + 1;
                self.bits.resize(new_len, 0);
            }
            self.bits[word] |= mask;
        } else {
            self.overflow.insert(pos);
        }
    }

    #[inline]
    fn remove_index(&mut self, pos: &Pos) {
        if let Some((word, mask)) = Self::bit_slot(*pos) {
            if let Some(slot) = self.bits.get_mut(word) {
                *slot &= !mask;
            }
        } else if !self.overflow.is_empty() {
            self.overflow.remove(pos);
        }
    }

    /// The positions here that are not in `bits`, and those of `overflow`, in no order.
    fn beyond<'a>(&self, bits: &[u64], overflow: impl IntoIterator<Item = &'a Pos>) -> Vec<Pos> {
        let mut out = Vec::new();
        for (at, &word) in self.bits.iter().enumerate() {
            let mut left = word & !bits.get(at).copied().unwrap_or(0);
            let row = (at >> 1) as i32;
            while left != 0 {
                let column = ((at & 1) << 6) as i32 | left.trailing_zeros() as i32;
                left &= left - 1;
                out.push((column.wrapping_sub(row >> 1), row));
            }
        }
        out.extend(overflow);
        out
    }

    #[inline]
    fn ordered(&self) -> &BTreeSet<Pos> {
        // The bits come row by row and the set is ordered by column, so this collects them
        // first: a set is built from a sorted list several times faster than by inserts.
        self.ordered
            .get_or_init(|| self.beyond(&[], &self.overflow).into_iter().collect())
    }

    fn ordered_mut(&mut self) -> &mut BTreeSet<Pos> {
        if self.ordered.get().is_none() {
            let built = self.ordered().clone();
            let _ = self.ordered.set(built);
        }
        self.ordered
            .get_mut()
            .expect("ordered set materialized immediately above")
    }
}

impl ExploredSet {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.sets.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.sets.len == 0
    }

    #[inline]
    pub fn contains(&self, pos: &Pos) -> bool {
        self.sets.contains_index(pos)
    }

    #[inline]
    pub fn state_id(&self) -> u64 {
        self.sets.state_id
    }

    /// Raw inline 2D explored bitset (`2` `u64` words per row `0 <= row < 256`,
    /// bit `col & 63` of word `(row << 1) | (col >> 6)` for `0 <= col < 128`).
    /// Every canonical coordinate with `0 <= q + (r >> 1) < 128` and
    /// `0 <= r < 256` lives exclusively in this slice regardless of `overflow`.
    #[inline]
    pub fn inline_offset_bits(&self) -> &[u64] {
        self.sets.bits.as_slice()
    }

    /// The offset columns (`q + (r >> 1)`) this ground lies in, bit `col & 63`
    /// of word `col >> 6`, and the positions outside the inline grid for the
    /// caller to place. No walk over the ground.
    pub fn columns(&self) -> ([u64; 2], impl Iterator<Item = &Pos>) {
        let rows = self.sets.bits.as_chunks::<2>().0;
        let columns = rows
            .iter()
            .fold([0; 2], |seen, row| [seen[0] | row[0], seen[1] | row[1]]);
        (columns, self.sets.overflow.iter())
    }

    #[inline]
    pub fn insert(&mut self, pos: Pos) -> bool {
        // Asked on the shared copy first, so a tile already seen — most of
        // what a visibility refresh inserts — never unshares the set.
        if self.sets.contains_index(&pos) {
            return false;
        }
        let sets = Arc::make_mut(&mut self.sets);
        sets.state_id = next_explored_state_id();
        sets.len += 1;
        sets.insert_index(pos);
        if let Some(ordered) = sets.ordered.get_mut() {
            ordered.insert(pos);
        }
        true
    }

    #[inline]
    pub fn remove(&mut self, pos: &Pos) -> bool {
        if !self.sets.contains_index(pos) {
            return false;
        }
        let sets = Arc::make_mut(&mut self.sets);
        sets.state_id = next_explored_state_id();
        sets.len -= 1;
        sets.remove_index(pos);
        if let Some(ordered) = sets.ordered.get_mut() {
            ordered.remove(pos);
        }
        true
    }

    pub fn clear(&mut self) {
        if self.sets.len != 0 {
            self.sets = Arc::new(Sets {
                state_id: next_explored_state_id(),
                len: 0,
                bits: Vec::new(),
                overflow: FastSet::default(),
                ordered: OnceLock::new(),
            });
        }
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Pos) -> bool) {
        if self.sets.len == 0 {
            return;
        }
        let sets = Arc::make_mut(&mut self.sets);
        sets.state_id = next_explored_state_id();
        let _ = sets.ordered_mut();
        let bits = &mut sets.bits;
        let overflow = &mut sets.overflow;
        let ordered = sets
            .ordered
            .get_mut()
            .expect("ordered set materialized immediately above");
        ordered.retain(|pos| {
            let kept = keep(pos);
            if !kept {
                if let Some((word, mask)) = Sets::bit_slot(*pos) {
                    if let Some(slot) = bits.get_mut(word) {
                        *slot &= !mask;
                    }
                } else if !overflow.is_empty() {
                    overflow.remove(pos);
                }
            }
            kept
        });
        sets.len = ordered.len();
    }

    /// Capture a compact non-pinning snapshot for cross-turn caches.
    pub fn snapshot(&self) -> ExploredSnapshot {
        let mut overflow = Vec::new();
        if !self.sets.overflow.is_empty() {
            overflow.extend(self.sets.overflow.iter().copied());
            overflow.sort_unstable();
        }
        ExploredSnapshot {
            state_id: self.sets.state_id,
            len: self.sets.len,
            bits: self.sets.bits.clone(),
            overflow,
        }
    }

    /// The positions here that `known` does not hold, in order.
    pub fn beyond(&self, known: &Self) -> Vec<Pos> {
        let unknown = |pos: &&Pos| !known.contains(pos);
        let overflow = self.sets.overflow.iter().filter(unknown);
        let mut beyond = self.sets.beyond(&known.sets.bits, overflow);
        beyond.sort_unstable();
        beyond
    }

    /// The ordered set, for callers that need a `BTreeSet` by value.
    pub fn to_btree(&self) -> BTreeSet<Pos> {
        self.sets.ordered().clone()
    }

    fn diff_bits_from_subset(
        new_bits: &[u64],
        new_len: usize,
        old_bits: &[u64],
        old_len: usize,
        limit: usize,
        out: &mut Vec<Pos>,
    ) -> bool {
        if new_len < old_len || new_len - old_len > limit {
            return false;
        }
        let n = new_bits.len().max(old_bits.len());
        let start_len = out.len();
        for w in 0..n {
            let nw = new_bits.get(w).copied().unwrap_or(0);
            let ow = old_bits.get(w).copied().unwrap_or(0);
            if (ow & !nw) != 0 {
                out.truncate(start_len);
                return false;
            }
            let mut diff = nw & !ow;
            if diff != 0 {
                let row = (w >> 1) as i32;
                let col_hi = ((w & 1) << 6) as i32;
                let row_half = row >> 1;
                while diff != 0 {
                    let bit = diff.trailing_zeros() as i32;
                    diff &= diff - 1;
                    let col = col_hi | bit;
                    let q = col.wrapping_sub(row_half);
                    out.push((q, row));
                    if out.len() - start_len > limit {
                        out.truncate(start_len);
                        return false;
                    }
                }
            }
        }
        true
    }

    /// If `old` is a subset of `self`, both live entirely within the inline 2D
    /// bitset (`overflow.is_empty()`), and `self.len() - old.len() <= limit`,
    /// appends every position in `self \ old` to `out` and returns `true`.
    /// Returns `false` otherwise (clearing nothing already in `out` before
    /// returning, though callers pass an empty scratch `Vec`).
    #[cfg(test)]
    pub(crate) fn diff_from_subset(&self, old: &Self, limit: usize, out: &mut Vec<Pos>) -> bool {
        if !self.sets.overflow.is_empty() || !old.sets.overflow.is_empty() {
            return false;
        }
        Self::diff_bits_from_subset(
            &self.sets.bits,
            self.sets.len,
            &old.sets.bits,
            old.sets.len,
            limit,
            out,
        )
    }

    #[inline]
    pub fn diff_from_snapshot(
        &self,
        old: &ExploredSnapshot,
        limit: usize,
        out: &mut Vec<Pos>,
    ) -> bool {
        if !self.sets.overflow.is_empty() || !old.overflow.is_empty() {
            return false;
        }
        Self::diff_bits_from_subset(
            &self.sets.bits,
            self.sets.len,
            &old.bits,
            old.len,
            limit,
            out,
        )
    }
}

impl std::ops::Deref for ExploredSet {
    type Target = BTreeSet<Pos>;

    #[inline]
    fn deref(&self) -> &BTreeSet<Pos> {
        self.sets.ordered()
    }
}

impl From<BTreeSet<Pos>> for ExploredSet {
    fn from(ordered: BTreeSet<Pos>) -> Self {
        let len = ordered.len();
        let mut bits = Vec::new();
        let mut overflow = FastSet::default();
        for &pos in &ordered {
            if let Some((word, mask)) = Sets::bit_slot(pos) {
                if word >= bits.len() {
                    bits.resize((word | 1) + 1, 0);
                }
                bits[word] |= mask;
            } else {
                overflow.insert(pos);
            }
        }
        let sets = Sets {
            state_id: next_explored_state_id(),
            len,
            bits,
            overflow,
            ordered: OnceLock::from(ordered),
        };
        Self {
            sets: Arc::new(sets),
        }
    }
}

impl FromIterator<Pos> for ExploredSet {
    fn from_iter<I: IntoIterator<Item = Pos>>(iter: I) -> Self {
        let mut sets = Sets {
            state_id: next_explored_state_id(),
            len: 0,
            bits: Vec::new(),
            overflow: FastSet::default(),
            ordered: OnceLock::new(),
        };
        for pos in iter {
            if !sets.contains_index(&pos) {
                sets.len += 1;
                sets.insert_index(pos);
            }
        }
        Self {
            sets: Arc::new(sets),
        }
    }
}

impl Extend<Pos> for ExploredSet {
    fn extend<I: IntoIterator<Item = Pos>>(&mut self, iter: I) {
        let mut iter = iter.into_iter();
        let Some(first) = iter.find(|pos| !self.sets.contains_index(pos)) else {
            return;
        };
        let sets = Arc::make_mut(&mut self.sets);
        sets.state_id = next_explored_state_id();
        sets.len += 1;
        sets.insert_index(first);
        if let Some(ordered) = sets.ordered.get_mut() {
            ordered.insert(first);
        }
        for pos in iter {
            if !sets.contains_index(&pos) {
                sets.len += 1;
                sets.insert_index(pos);
                if let Some(ordered) = sets.ordered.get_mut() {
                    ordered.insert(pos);
                }
            }
        }
    }
}

impl<'a> Extend<&'a Pos> for ExploredSet {
    fn extend<I: IntoIterator<Item = &'a Pos>>(&mut self, iter: I) {
        self.extend(iter.into_iter().copied());
    }
}

impl<'a> IntoIterator for &'a ExploredSet {
    type Item = &'a Pos;
    type IntoIter = std::collections::btree_set::Iter<'a, Pos>;

    fn into_iter(self) -> Self::IntoIter {
        self.sets.ordered().iter()
    }
}

impl PartialEq for ExploredSet {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.sets, &other.sets) {
            return true;
        }
        if self.sets.state_id != 0 && self.sets.state_id == other.sets.state_id {
            return true;
        }
        self.sets.len == other.sets.len
            && self.sets.overflow.len() == other.sets.overflow.len()
            && trimmed_bits(&self.sets.bits) == trimmed_bits(&other.sets.bits)
            && (self.sets.overflow.is_empty() || self.sets.overflow == other.sets.overflow)
    }
}

impl Eq for ExploredSet {}

impl std::fmt::Debug for ExploredSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.sets.ordered().fmt(f)
    }
}

impl Serialize for ExploredSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.sets.ordered().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ExploredSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeSet::<Pos>::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::ExploredSet;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    #[test]
    fn every_write_keeps_the_index_in_step_with_the_set() {
        let mut set = ExploredSet::new();
        assert!(set.insert((3, 4)));
        assert!(!set.insert((3, 4)));
        set.extend([(1, 1), (2, 2), (5, 5)]);
        set.extend(&[(7, 7)]);
        assert!(set.remove(&(2, 2)));
        assert!(!set.remove(&(2, 2)));
        set.retain(|pos| pos.0 != 5);
        for probe in [(1, 1), (2, 2), (3, 4), (5, 5), (7, 7), (9, 9)] {
            assert_eq!(set.contains(&probe), set.iter().any(|pos| *pos == probe));
        }
        assert_eq!(
            set.iter().copied().collect::<Vec<_>>(),
            vec![(1, 1), (3, 4), (7, 7)]
        );
        set.clear();
        assert!(!set.contains(&(1, 1)));
    }

    #[test]
    fn a_copy_is_shared_until_either_side_writes() {
        let mut original: ExploredSet = [(1, 1), (2, 2)].into_iter().collect();
        let mut copy = original.clone();
        assert!(std::sync::Arc::ptr_eq(&original.sets, &copy.sets));
        // A tile already seen changes nothing, so it unshares nothing.
        assert!(!copy.insert((1, 1)));
        assert!(!copy.remove(&(9, 9)));
        assert!(std::sync::Arc::ptr_eq(&original.sets, &copy.sets));
        assert!(copy.insert((3, 3)));
        assert!(!std::sync::Arc::ptr_eq(&original.sets, &copy.sets));
        assert!(copy.contains(&(3, 3)) && !original.contains(&(3, 3)));
        assert!(original.remove(&(2, 2)));
        assert!(copy.contains(&(2, 2)) && !original.contains(&(2, 2)));
        assert_eq!(copy.iter().count(), 3);
        assert_eq!(original.iter().copied().collect::<Vec<_>>(), vec![(1, 1)]);
    }

    #[test]
    fn serializes_exactly_as_the_ordered_set() {
        let ordered: BTreeSet<_> = [(4, -1), (0, 2), (-3, 9), (127, 255), (128, 0), (5, 300)]
            .into_iter()
            .collect();
        let mut set = ExploredSet::from(ordered.clone());
        let json = serde_json::to_string(&set).unwrap();
        assert_eq!(json, serde_json::to_string(&ordered).unwrap());
        let back: ExploredSet = serde_json::from_str(&json).unwrap();
        assert_eq!(back, set);
        for pos in [(4, -1), (0, 2), (-3, 9), (127, 255), (128, 0), (5, 300)] {
            assert!(back.contains(&pos), "missing {pos:?}");
        }
        assert!(!back.contains(&(127, 254)));
        assert!(!back.contains(&(128, 1)));
        assert!(set.remove(&(127, 255)));
        assert!(set.remove(&(128, 0)));
        assert!(!set.contains(&(127, 255)));
        assert!(!set.contains(&(128, 0)));
        set.retain(|p| p.1 >= 0 && p.1 < 256);
        assert!(!set.contains(&(4, -1)));
        assert!(!set.contains(&(5, 300)));
        assert!(set.contains(&(0, 2)));
        assert!(set.contains(&(-3, 9)));
    }

    #[test]
    fn negative_axial_q_standard_map_coords_stay_inline_without_collisions() {
        let mut set = ExploredSet::new();
        let samples = [
            (0, 0),
            (73, 0),
            (-1, 2),
            (-1, 3),
            (-22, 45),
            (51, 45),
            (-127, 255),
            (0, 255),
        ];
        for pos in samples {
            assert!(set.insert(pos), "duplicate insert for {pos:?}");
        }
        assert!(
            set.sets.overflow.is_empty(),
            "standard offset-column tiles should stay in bits without touching overflow"
        );
        for pos in samples {
            assert!(set.contains(&pos), "missing {pos:?}");
            assert!(!set.contains(&(pos.0 + 1, pos.1)), "collision near {pos:?}");
            assert!(!set.contains(&(pos.0 - 1, pos.1)), "collision near {pos:?}");
        }
        assert!(set.remove(&(-22, 45)));
        assert!(!set.contains(&(-22, 45)));
        assert!(set.contains(&(51, 45)));
    }

    #[test]
    fn the_ground_beyond_another_set_is_their_ordered_difference() {
        let mut roll = 7_u32;
        let mut some = |outside: i32| -> ExploredSet {
            let mut next = |below: u32| {
                roll = roll.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((roll >> 8) % below) as i32
            };
            let inside = (0..600).map(|_| (next(90) - 25, next(46)));
            let mut set: ExploredSet = inside.collect();
            set.extend((0..outside).map(|_| (200 + next(9), next(9) - 4)));
            set
        };
        for (here, there) in [(0, 0), (12, 0), (0, 12), (12, 12)] {
            let (ours, theirs) = (some(here), some(there));
            let plain: Vec<_> = ours.to_btree().difference(&theirs).copied().collect();
            assert!(plain.len() > 100);
            assert_eq!(ours.beyond(&theirs), plain);
            assert!(ours.beyond(&ours).is_empty());
            let every: BTreeSet<_> = ours.beyond(&ExploredSet::new()).into_iter().collect();
            assert_eq!(every, ours.to_btree());
            assert_eq!(ours.len(), every.len());
        }
    }

    #[test]
    fn diff_from_subset_matches_btree_difference() {
        let mut old = ExploredSet::new();
        for pos in [(0, 0), (-1, 2), (-22, 45), (51, 45), (73, 0)] {
            old.insert(pos);
        }
        let mut cur = old.clone();
        let added = [(-1, 3), (-127, 255), (0, 255), (64, 10), (63, 10)];
        for pos in added {
            cur.insert(pos);
        }
        let mut out = Vec::new();
        assert!(cur.diff_from_subset(&old, 8, &mut out));
        out.sort();
        let mut expected: Vec<_> = added.to_vec();
        expected.sort();
        assert_eq!(out, expected);

        // Limit rejection leaves `out` untouched.
        let mut capped = Vec::new();
        assert!(!cur.diff_from_subset(&old, 4, &mut capped));
        assert!(capped.is_empty());

        // Non-subset rejection.
        let mut not_superset = cur.clone();
        not_superset.remove(&(-22, 45));
        let mut ns_out = Vec::new();
        assert!(!not_superset.diff_from_subset(&old, 8, &mut ns_out));
        assert!(ns_out.is_empty());
    }

    #[test]
    fn snapshot_tracks_mutations_without_pinning_arc() {
        let mut set = ExploredSet::new();
        for pos in [(0, 0), (-1, 2), (51, 45), (-200, 300)] {
            set.insert(pos);
        }
        let snap = set.snapshot();
        assert_eq!(Arc::strong_count(&set.sets), 1);
        assert_eq!(Arc::weak_count(&set.sets), 0);
        assert!(snap.matches(&set));
        assert!(snap.contains(&(-200, 300)));
        assert!(!snap.contains(&(5, 5)));

        // Mutating in place must not reallocate `Sets` (strong_count stays 1)
        // yet must invalidate the snapshot via `state_id`.
        let ptr_before = Arc::as_ptr(&set.sets);
        assert!(set.insert((5, 5)));
        assert_eq!(Arc::as_ptr(&set.sets), ptr_before);
        assert!(!snap.matches(&set));
        assert!(snap.is_subset_of(&set));

        // Reverting back to the exact same contents matches again via fallback.
        assert!(set.remove(&(5, 5)));
        assert!(snap.matches(&set));
        for gone in [(51, 45), (-200, 300)] {
            let mut less = set.clone();
            less.remove(&gone);
            assert!(snap.is_subset_of(&set) && !snap.is_subset_of(&less));
        }

        // Diff against snapshot on an inline-only set matches added positions.
        let mut inline_set = ExploredSet::new();
        inline_set.insert((1, 2));
        inline_set.insert((-3, 10));
        let inline_snap = inline_set.snapshot();
        inline_set.insert((4, 10));
        let mut diff = Vec::new();
        assert!(inline_set.diff_from_snapshot(&inline_snap, 4, &mut diff));
        assert_eq!(diff, vec![(4, 10)]);

        // Symmetric difference matches BTreeSet::symmetric_difference for both
        // inline and overflow coordinates (additions and removals).
        let mut a = ExploredSet::new();
        for pos in [(0, 0), (-1, 2), (51, 45), (-200, 300)] {
            a.insert(pos);
        }
        let snap_a = a.snapshot();
        let mut b = a.clone();
        b.remove(&(-1, 2));
        b.remove(&(-200, 300));
        b.insert((10, 12));
        b.insert((500, 600));
        let mut sym = Vec::new();
        snap_a.symmetric_difference_into(&b, &mut sym);
        sym.sort();
        let mut expected: Vec<crate::Pos> = a.symmetric_difference(&b).copied().collect();
        expected.sort();
        assert_eq!(sym, expected);
    }

    #[test]
    fn lazy_ordered_stays_unmaterialized_across_cow_clones_and_mutations() {
        let a: ExploredSet = [(0, 0), (-1, 2), (51, 45), (-200, 300)]
            .into_iter()
            .collect();
        assert!(a.sets.ordered.get().is_none());
        assert_eq!(a.len(), 4);
        assert!(!a.is_empty());
        assert!(a.sets.ordered.get().is_none());

        let mut b = a.clone();
        assert!(b.insert((10, 12)));
        assert!(b.sets.ordered.get().is_none());
        assert_ne!(a, b);
        assert!(a.sets.ordered.get().is_none());
        assert!(b.sets.ordered.get().is_none());

        // Materializing `a` and then cloning + mutating `c` leaves `c`'s ordered
        // view unmaterialized while keeping exact parity on later iteration.
        let a_vec: Vec<_> = a.iter().copied().collect();
        assert!(a.sets.ordered.get().is_some());
        let mut c = a.clone();
        assert!(c.remove(&(-1, 2)));
        assert!(c.sets.ordered.get().is_none());
        c.extend([(10, 12), (-1, 2)]);
        assert_eq!(c, b);
        assert_eq!(
            c.iter().copied().collect::<Vec<_>>(),
            b.iter().copied().collect::<Vec<_>>()
        );
        assert_eq!(a_vec, vec![(-200, 300), (-1, 2), (0, 0), (51, 45)]);
    }
}
