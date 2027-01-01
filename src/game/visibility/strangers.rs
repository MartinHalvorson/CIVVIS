//! Whom a player meets by seeing them.
//!
//! A unit, a city or a tile of its land makes an empire meetable. In 222 live games to
//! turn 60 our own move brought an unmet empire's land into sight 96 times with no unit of
//! theirs in sight, and every one of them was met by the next frame the log holds. (Land
//! that grows into sight already held waits for the next look there: 7 of 8. Here it
//! counts at once.)
//!
//! A computer player that is seen has met whoever sees it. A person who is seen has met
//! them only if the person sees something of theirs too: `GameCore_XP2.dll` (`9ea2d8`)
//! asks whether they can see the place they are looked at from. So a Scout that finds a
//! person's border from beyond the person's own sight is not known to them yet, and two
//! people meet only when each sees the other.
use super::*;

#[cfg(test)]
mod tests;

/// Where one player can be met. Each half is drawn again when what it was drawn from has
/// changed, so every viewer asks the same drawing.
#[derive(Default)]
pub(in crate::game) struct Whereabouts {
    /// The tiles its cities own.
    land: TileBits,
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
    /// `pid` sees. Nothing outside the words `span` of it is set.
    pub(super) fn meet_everyone_in(
        &mut self,
        pid: usize,
        visible: &TileBits,
        span: (usize, usize),
    ) {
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
            .filter(|&other| self.is_somewhere_in(other, visible, span))
            .collect();
        for other in in_sight {
            let looked_from = if self.is_human_seat(other) {
                let theirs = self.player_visibility_bits(other);
                let from =
                    (self.first_unit_in(pid, &theirs)).or_else(|| self.first_land_in(pid, &theirs));
                if from.is_none() {
                    continue;
                }
                from
            } else {
                None
            };
            self.record_contact_in_sight(pid, other, |game| {
                (game.first_land_in(other, visible))
                    .or(looked_from)
                    .or_else(|| game.first_unit_in(other, visible))
            });
        }
    }

    /// Whether anybody whom `pid` could still meet has a unit or land within `radius` of
    /// `pos`, in sight from there or not. Asked before a sight is worked out only for
    /// [`Self::meet_everyone_in`].
    pub(super) fn a_stranger_is_near(&self, pid: usize, pos: Pos, radius: i32) -> bool {
        let Some(viewer) = self.players.get(pid) else {
            return false;
        };
        let stranger = |other: usize| other != pid && !viewer.met.contains(&other);
        !viewer.is_barbarian
            && !viewer.is_free_city
            && self.wdisk(pos, radius).into_iter().any(|near| {
                let land = self.map.get(near).and_then(|tile| tile.owner_city);
                // Not `owner_of`: its table of all owners is drawn up again after each city laid.
                land.and_then(|city| self.cities.get(&city))
                    .is_some_and(|city| stranger(city.owner))
                    || (self.unit_ids_at(near).iter())
                        .any(|uid| self.units.get(uid).is_some_and(|unit| stranger(unit.owner)))
            })
    }

    /// The first tile on the map of `pid`'s land that lies in `visible`.
    fn first_land_in(&self, pid: usize, visible: &TileBits) -> Option<Pos> {
        let tiles = &self.map.tiles;
        self.player_city_ids(pid)
            .iter()
            .flat_map(|cid| &self.cities[cid].owned_tiles)
            .filter_map(|pos| Some((tiles.index_of(*pos)?, *pos)))
            .filter(|(tile, _)| visible.contains(*tile))
            .min()
            .map(|(_, pos)| pos)
    }

    /// The first tile on the map with a unit of `pid`'s that lies in `visible`.
    fn first_unit_in(&self, pid: usize, visible: &TileBits) -> Option<Pos> {
        self.player_unit_ids(pid)
            .iter()
            .map(|uid| self.units[uid].pos)
            .filter_map(|pos| Some((self.map.tiles.index_of(pos)?, pos)))
            .filter(|(tile, _)| visible.contains(*tile))
            .min()
            .map(|(_, pos)| pos)
    }

    /// Whether a unit of `pid` stands in `visible`, or any of its land lies there.
    fn is_somewhere_in(&self, pid: usize, visible: &TileBits, span: (usize, usize)) -> bool {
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
                    .for_each(|tile| land.insert(tile));
            });
        }
        if land.meets_in_span(visible, span) {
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
