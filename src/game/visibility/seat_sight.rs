//! Sight of a player's units. Try the entire list first. For six units
//! or more, reuse the parts of the list that have not moved or changed.

use super::*;
use std::cell::RefCell;

#[cfg(test)]
mod tests;

const BUCKETS: usize = 16;
const WAYS: usize = 8;
const HASH_START: u64 = 0x517c_c1b7_2722_0a95;

impl UnitVisionSig {
    #[inline]
    fn bucket(self) -> usize {
        self.uid as usize % BUCKETS
    }

    #[inline]
    fn hash_into(self, hash: u64) -> u64 {
        let unit = (u64::from(self.uid) << 32) | u64::from(self.kind_id);
        let at = (u64::from(self.origin.0 as u32) << 32) | u64::from(self.origin.1 as u32);
        mix(mix(mix(hash, unit), at), u64::from(self.promo_packed))
    }
}

#[inline]
fn mix(hash: u64, value: u64) -> u64 {
    let next = (hash ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    next ^ (next >> 29)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    stamp: u64,
    tiles: usize,
    hash: u64,
}

struct Entry<T> {
    key: Key,
    units: Vec<UnitVisionSig>,
    sight: T,
}

/// Whole lists and sparse buckets use the same exact comparison and
/// replacement order. Even equal hashes need equal lists.
struct Recent<T> {
    slots: [Option<Entry<T>>; WAYS],
    next: usize,
}

impl<T> Default for Recent<T> {
    fn default() -> Self {
        Self {
            slots: [const { None }; WAYS],
            next: 0,
        }
    }
}

impl<T> Recent<T> {
    #[inline]
    fn sight(
        &mut self,
        key: Key,
        units: &mut Vec<UnitVisionSig>,
        fill: impl FnOnce(&[UnitVisionSig], Option<T>) -> T,
    ) -> &T {
        if let Some(at) = self.slots.iter().position(|entry| {
            entry
                .as_ref()
                .is_some_and(|old| old.key == key && old.units == *units)
        }) {
            return &self.slots[at].as_ref().unwrap().sight;
        }
        let slot = &mut self.slots[self.next];
        self.next = (self.next + 1) % WAYS;
        // Give the caller back the old list as scratch. Recycle the old
        // sight when possible and only publish the entry after filling it.
        let (spare, previous) = match slot.take() {
            Some(old) => (old.units, Some(old.sight)),
            None => (Vec::new(), None),
        };
        let sight = fill(units, previous);
        let saved = std::mem::replace(units, spare);
        &slot
            .insert(Entry {
                key,
                units: saved,
                sight,
            })
            .sight
    }
}

type Sparse = Vec<(usize, u64)>;

#[derive(Default)]
struct Seat {
    whole: Recent<SharedSight>,
    buckets: [Recent<Sparse>; BUCKETS],
}

struct Seats {
    rules: std::sync::Weak<Rules>,
    players: Vec<Seat>,
}

fn seat<'a>(
    slots: &'a mut [Option<Seats>; VIS_TLS_CACHE_SLOTS],
    rules: &Arc<Rules>,
    pid: usize,
) -> &'a mut Seat {
    if let Some(at) = slots.iter().position(|s| {
        s.as_ref()
            .is_some_and(|c| std::ptr::eq(c.rules.as_ptr(), Arc::as_ptr(rules)))
    }) {
        slots[..=at].rotate_right(1);
    } else {
        slots.rotate_right(1);
        slots[0] = Some(Seats {
            rules: Arc::downgrade(rules),
            players: Vec::new(),
        });
    }
    let players = &mut slots[0].as_mut().unwrap().players;
    if players.len() <= pid {
        players.resize_with(pid + 1, Seat::default);
    }
    &mut players[pid]
}

#[derive(Default)]
struct PerThread {
    rules: [Option<Seats>; VIS_TLS_CACHE_SLOTS],
    lists: Lists,
}

#[derive(Default)]
struct Lists {
    all: Vec<UnitVisionSig>,
    groups: [Vec<UnitVisionSig>; BUCKETS],
    scratch: TileBits,
}

thread_local! {
    static LISTS: RefCell<PerThread> = RefCell::new(PerThread::default());
}

impl Lists {
    #[inline]
    fn union(
        &mut self,
        seat: &mut Seat,
        key: Key,
        buckets: Option<&[u64; BUCKETS]>,
        mut add: impl FnMut(&mut TileBits, UnitVisionSig) -> (usize, usize),
    ) -> SharedSight {
        let Self {
            all,
            groups,
            scratch,
        } = self;
        seat.whole
            .sight(key, all, |units, previous| {
                let mut whole = previous
                    .and_then(|s| s.into_reusable_bits(key.tiles))
                    .unwrap_or_else(|| TileBits::with_capacity(key.tiles));
                if let Some(hashes) = buckets {
                    for group in &mut *groups {
                        group.clear();
                    }
                    for &sig in units {
                        groups[sig.bucket()].push(sig);
                    }
                    let words = whole.words_mut();
                    scratch.words_mut().resize(words.len(), 0);
                    for (i, group) in groups.iter_mut().enumerate() {
                        if group.is_empty() {
                            continue;
                        }
                        let key = Key {
                            hash: hashes[i],
                            ..key
                        };
                        let sparse = seat.buckets[i].sight(key, group, |part, previous| {
                            sparse_sight(scratch, part, previous.unwrap_or_default(), &mut add)
                        });
                        for &(at, bits) in sparse {
                            words[at] |= bits;
                        }
                    }
                } else {
                    for &sig in units {
                        add(&mut whole, sig);
                    }
                }
                SharedSight::new(Arc::new(whole))
            })
            .clone()
    }
}

/// A group often has only one or two units. Copy just the words it
/// touched and clear them for the next group.
fn sparse_sight(
    scratch: &mut TileBits,
    units: &[UnitVisionSig],
    mut words: Sparse,
    add: &mut impl FnMut(&mut TileBits, UnitVisionSig) -> (usize, usize),
) -> Sparse {
    let mut first = scratch.words().len();
    let mut end = 0;
    for &sig in units {
        let (lo, hi) = add(scratch, sig);
        if lo < hi {
            first = first.min(lo);
            end = end.max(hi);
        }
    }
    words.clear();
    if first < end {
        for (offset, word) in scratch.words_mut()[first..end].iter_mut().enumerate() {
            if *word != 0 {
                words.push((first + offset, std::mem::take(word)));
            }
        }
    }
    words
}

impl Game {
    pub(super) fn sight_of_units(
        &self,
        pid: usize,
        ids: &[u32],
        bonus: Option<&SeatSight<'_>>,
        heights: &mut HeightField,
    ) -> SharedSight {
        let table = UnitVisionTable::get(&self.rules);
        let grid = &self.map.tiles;
        let tiles = grid.values().as_slice();
        let stamp = heights.stamp;
        let names = VisibilityNames::get();
        LISTS.with_borrow_mut(|PerThread { rules, lists }| {
            let grouped = ids.len() >= 6;
            let mut buckets = [HASH_START; BUCKETS];
            let mut hash = HASH_START;
            lists.all.clear();
            for &uid in ids {
                let Some(unit) = self.units.get(&uid) else {
                    continue;
                };
                let promo_packed = if unit.promotions.is_empty() && bonus.is_none() {
                    0
                } else {
                    let delta = table.promo_sight(unit)
                        + bonus.map_or(0, |seat| self.unit_sight_from_seat(seat, unit));
                    ((delta as i16 as u16 as u32) << 1)
                        | u32::from(table.promo_see_through_woods(unit))
                };
                let sig = UnitVisionSig {
                    uid,
                    origin: unit.air_patrol_pos.unwrap_or(unit.pos),
                    kind_id: unit.kind.id(),
                    promo_packed,
                };
                if LISTS_ARE_HASHED {
                    let target = if grouped {
                        &mut buckets[sig.bucket()]
                    } else {
                        &mut hash
                    };
                    *target = sig.hash_into(*target);
                }
                lists.all.push(sig);
            }
            if grouped && LISTS_ARE_HASHED {
                hash = buckets
                    .iter()
                    .copied()
                    .fold(hash ^ lists.all.len() as u64, mix);
            }
            let key = Key {
                stamp,
                tiles: tiles.len(),
                hash,
            };
            let mut cache = None;
            let mut lookup = None;
            let player = seat(rules, &self.rules, pid);
            lists.union(player, key, grouped.then_some(&buckets), |into, sig| {
                self.union_unit_sig_with_cache(
                    into,
                    heights,
                    stamp,
                    sig,
                    table,
                    names,
                    grid,
                    tiles,
                    lookup.get_or_insert_with(|| self.map.tile_lookup()),
                    &mut cache,
                )
            })
        })
    }
}
