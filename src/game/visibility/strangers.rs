//! Whom a player meets by seeing them.
//!
//! A unit, a city or a tile of its land makes an empire meetable. In 222 live games to
//! turn 60 our own move brought an unmet empire's land into sight 96 times with no unit of
//! theirs in sight, and every one of them was met by the next frame the log holds. (Land
//! that grows into sight already held waits for the next look there: 7 of 8. Here it
//! counts at once.)
use super::*;

#[cfg(test)]
mod tests;

/// Where one player can be met. Each half is drawn again when what it was drawn from has
/// changed, so every viewer asks the same drawing.
#[derive(Default)]
pub(in crate::game) struct Whereabouts {
    /// The tiles its cities own: the words of a [`TileBits`] that have any, by
    /// their place. A city's land lies in a few of them.
    land: Vec<(u32, u64)>,
    /// The tile grid and the borders that `land` was drawn from.
    land_of: Option<(TileNumbers, u64)>,
    /// The tiles its units stand on.
    units: Vec<u32>,
    /// The tile grid and the places that `units` was drawn from.
    units_of: Option<(TileNumbers, u64)>,
}

/// Which grid gave the tiles their numbers.
type TileNumbers = (usize, usize);

impl Game {
    /// Meet everyone who stands or owns land in `visible`, which is all or part of what
    /// `pid` sees.
    pub(super) fn meet_everyone_in(&mut self, pid: usize, visible: &TileBits) {
        if self.visibility_suppressed {
            return;
        }
        let meets_people = |player: &Player| !player.is_barbarian && !player.is_free_city;
        let Some(viewer) = self.players.get(pid).filter(|seat| meets_people(seat)) else {
            return;
        };
        let arena = self.is_arena();
        let in_sight: Vec<usize> = self
            .players
            .iter()
            .filter(|other| other.id != pid && meets_people(other) && (other.alive || arena))
            .map(|other| other.id)
            .filter(|other| !viewer.met.contains(other))
            .filter(|&other| self.is_somewhere_in(other, visible))
            .collect();
        for other in in_sight {
            self.record_contact_in_sight(pid, other);
        }
    }

    /// Whether a unit of `pid` stands in `visible`, or any of its land lies there.
    fn is_somewhere_in(&self, pid: usize, visible: &TileBits) -> bool {
        let tiles = &self.map.tiles;
        let numbers = (Arc::as_ptr(tiles.slot_arc()) as usize, tiles.len());
        let mut kept = self.vision_frames.whereabouts.borrow_mut();
        if kept.len() <= pid {
            kept.resize_with(pid + 1, Whereabouts::default);
        }
        let Whereabouts {
            land,
            land_of,
            units,
            units_of,
        } = &mut kept[pid];
        let borders = self.cities.with_vision_stamps(|stamps| stamps.owned(pid));
        if *land_of != Some((numbers, borders)) {
            *land_of = Some((numbers, borders));
            land.clear();
            self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter()
                    .flat_map(|cid| &self.cities[cid].owned_tiles)
                    .filter_map(|pos| tiles.index_of(*pos))
                    .for_each(|tile| {
                        let (word, bit) = ((tile / 64) as u32, 1 << (tile % 64));
                        match land.last_mut().filter(|(last, _)| *last == word) {
                            Some((_, tiles)) => *tiles |= bit,
                            None => land.push((word, bit)),
                        }
                    });
            });
        }
        let seen = visible.words();
        if land.iter().any(|&(word, tiles)| {
            seen.get(word as usize)
                .is_some_and(|seen| seen & tiles != 0)
        }) {
            return true;
        }
        let places = self.units.owner_sight_epoch(pid);
        if *units_of != Some((numbers, places)) {
            *units_of = Some((numbers, places));
            units.clear();
            self.units.with_owner_ids(pid, |uids| {
                units.extend(
                    uids.iter()
                        .filter_map(|uid| tiles.index_of(self.units.get(uid)?.pos))
                        .map(|tile| tile as u32),
                );
            });
        }
        units.iter().any(|&tile| visible.contains(tile as usize))
    }
}
