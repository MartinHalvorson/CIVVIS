//! What several units see together outlives a change of ground they are far from.
//!
//! What a seat's units see together is kept under the stamp of everything a sight ray reads.
//! Any tile that changes what can be seen across it, Woods cleared or a district laid
//! anywhere in the world, moves that stamp. Each unit's own ray outlived it
//! ([`Game::rebase_ray_cache`]), and what they saw together was put together again from the
//! same rays: over turns 110 to 170 that was 58% of the time spent on it.
//!
//! So a sight is kept with the ground it was put together on ([`SightGround`]), and it still
//! holds where every ray in it does: no tile changed since is within a unit's reach and
//! [`RAY_KEEP_MARGIN`], and each unit stands as high as it did.

use super::*;
use crate::game::vision_memo::RAY_KEEP_MARGIN;
use crate::world::Ruler;

/// The parts of a stamp of sight.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::game) struct SightGround {
    /// The sum of what the rays read of each tile.
    pub(in crate::game) map: u64,
    /// The map's shape and the fog.
    pub(in crate::game) rest: [u64; 5],
    /// The cities, which only say how high a viewer stands.
    pub(in crate::game) cities: u64,
}

/// Tells which of the sights kept on earlier ground still hold.
pub(super) struct Carry<'g> {
    game: &'g Game,
    unit_vis: &'g UnitVisionTable,
    names: &'g VisibilityNames,
    /// The ground now. None where the board has moved on from the stamp asked under.
    ground: Option<SightGround>,
    /// The tiles changed since the ground last asked about, unless they are too many to tell.
    changed: Option<(u64, Option<Vec<Ruler<'g>>>)>,
}

impl<'g> Carry<'g> {
    pub(super) fn new(
        game: &'g Game,
        unit_vis: &'g UnitVisionTable,
        names: &'g VisibilityNames,
        stamp: u64,
    ) -> Self {
        Self {
            game,
            unit_vis,
            names,
            ground: game.sight_ground(stamp),
            changed: None,
        }
    }

    pub(super) fn ground(&self) -> Option<SightGround> {
        self.ground
    }

    /// How high each of `sigs` stands, as one number, to keep with what they see.
    pub(super) fn heights(&self, sigs: &[UnitVisionSig]) -> Option<u64> {
        self.ground?;
        let tiles = self.game.map.tiles.values().as_slice();
        Some(sigs.iter().fold(0, |heights: u64, sig| {
            let height = self.game.map.tiles.index_of(sig.origin).map_or(0, |index| {
                self.game.see_from_level_at_with_tables(
                    index,
                    &tiles[index],
                    self.unit_vis,
                    self.names,
                )
            });
            heights
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(height as i64 as u64)
                .rotate_left(7)
        }))
    }

    /// Whether what `sigs` saw on the ground `then`, standing at `heights`, is what they see
    /// now. Without `heights`, only while no city changed.
    pub(super) fn holds(
        &mut self,
        then: Option<SightGround>,
        heights: Option<u64>,
        sigs: &[UnitVisionSig],
    ) -> bool {
        let (Some(then), Some(now)) = (then, self.ground) else {
            return false;
        };
        then.rest == now.rest
            && self.is_out_of_reach(then.map, sigs)
            && (then.cities == now.cities || (heights.is_some() && heights == self.heights(sigs)))
    }

    /// Whether no tile that changed since `map` can be on a ray of `sigs`.
    fn is_out_of_reach(&mut self, map: u64, sigs: &[UnitVisionSig]) -> bool {
        let (game, unit_vis) = (self.game, self.unit_vis);
        if self.changed.as_ref().is_none_or(|(since, _)| *since != map) {
            let changed = game.ground_changed_since(map);
            let changed = changed.map(|tiles| tiles.iter().map(|at| game.map.ruler(*at)).collect());
            self.changed = Some((map, changed));
        }
        let Some((_, Some(changed))) = &self.changed else {
            return false;
        };
        changed.is_empty()
            || sigs.iter().all(|sig| {
                sig.radius(unit_vis).is_some_and(|radius| {
                    let reach = radius.saturating_add(RAY_KEEP_MARGIN);
                    changed.iter().all(|tile| !tile.reaches(sig.origin, reach))
                })
            })
    }

    /// For debug builds: whether `sigs` see just the tiles `seen`, by rays cast afresh.
    pub(super) fn sees_the_same(
        &self,
        sigs: &[UnitVisionSig],
        seen: impl Iterator<Item = (usize, u64)>,
    ) -> bool {
        let mut heights = self.game.height_field();
        let mut fresh = TileBits::with_capacity(self.game.map.tiles.len());
        for sig in sigs {
            let (Some(entry), Some(radius)) = (
                self.unit_vis.entries.get(sig.kind_id as usize),
                sig.radius(self.unit_vis),
            ) else {
                return false;
            };
            let woods = entry.flags & UV_SEE_THROUGH_WOODS != 0 || sig.promo_packed & 1 != 0;
            let height = self.game.see_from_level(sig.origin);
            let flying = entry.flags & UV_FLYING != 0;
            let rays = self.game.visible_tiles_from(
                &mut heights,
                sig.origin,
                radius,
                height,
                woods,
                flying,
            );
            for (into, word) in fresh.words_mut().iter_mut().zip(rays.words()) {
                *into |= word;
            }
        }
        let mut kept = vec![0; fresh.words().len()];
        for (at, word) in seen {
            kept[at] |= word;
        }
        kept == fresh.words()
    }
}

impl SeatUnitVisionCache {
    /// What the units `sigs` saw together on earlier ground, moved to `stamp` if it still
    /// holds.
    pub(super) fn carry_whole(
        &mut self,
        carry: &mut Carry<'_>,
        stamp: u64,
        tiles_len: usize,
        sig_hash: u64,
        sigs: &[UnitVisionSig],
    ) -> Option<SharedSight> {
        let slot = self.whole.iter_mut().find(|slot| {
            slot.sight.is_some()
                && slot.tiles_len == tiles_len
                && slot.sig_hash == sig_hash
                && slot.sigs == sigs
                && carry.holds(slot.ground, slot.heights, sigs)
        })?;
        slot.stamp = stamp;
        slot.ground = carry.ground();
        let sight = slot.sight.clone()?;
        debug_assert!(
            carry.sees_the_same(sigs, sight.bits().words().iter().copied().enumerate()),
            "what a seat's units saw together went stale"
        );
        Some(sight)
    }
}

impl UnitBucketPair {
    /// The same of a few of a seat's units: which of its ways holds them.
    pub(super) fn carry(
        &mut self,
        carry: &mut Carry<'_>,
        stamp: u64,
        sigs: &[UnitVisionSig],
        same: impl Fn(&UnitBucketSparseSlot) -> bool,
    ) -> Option<usize> {
        let way = (self.ways.iter())
            .position(|slot| same(slot) && carry.holds(slot.ground, slot.heights, sigs))?;
        let slot = &mut self.ways[way];
        slot.stamp = stamp;
        slot.ground = carry.ground();
        debug_assert!(
            carry.sees_the_same(
                sigs,
                slot.words.iter().map(|(at, word)| (*at as usize, *word))
            ),
            "what some of a seat's units saw together went stale"
        );
        Some(way)
    }
}

#[cfg(test)]
mod tests;
