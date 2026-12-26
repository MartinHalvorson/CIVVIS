//! How a Barbarian Scout with nothing to report looks round.
//!
//! It moves by the exploring every computer player's units share, which is in
//! the game's library alone (docs/FIDELITY.md, "How a Barbarian Scout looks for
//! cities"). It does not know where the cities are. It takes the tile in reach
//! that uncovers the most, away from anything that could attack it there.

use super::*;
use crate::explored_set::ExploredSet;

/// How often a unit may set out in one turn, while it has movement left.
const TRIES: usize = 3;
/// How far from an enemy a tile can lie and still be under attack from it.
const FARTHEST_THREAT: i32 = 12;
/// How far a City Center or an Encampment shoots while its walls stand.
const WALLS_REACH: i32 = 2;

/// What a side learns from some tiles.
#[derive(Clone, Copy, Default)]
struct View {
    /// How many of them it has never seen.
    new: usize,
    /// Whether one that it knows has a road.
    road: bool,
}

impl View {
    fn add(&mut self, tile: &Tile, known: &ExploredSet) {
        if known.contains(&tile.pos) {
            self.road |= tile.road > 0;
        } else {
            self.new += 1;
        }
    }

    /// More tiles never do worse than fewer of the same ones.
    fn beats(self, best: View) -> bool {
        self.new > best.new || (self.new > 0 && self.road && !best.road)
    }
}

impl Game {
    /// A turn of looking round. `taken` holds the tiles this turn's other
    /// Scouts have set out for.
    pub(super) fn barbarian_scout_explores(&mut self, scout: u32, taken: &mut Vec<Pos>) {
        // More than half gone, it stays where it is.
        if self.units[&scout].hp < 50 {
            return;
        }
        for turn in 0..TRIES {
            let from = self.units[&scout].pos;
            let mut to = self.tile_that_uncovers_most(scout, taken);
            if to.is_none() && turn == 0 {
                to = self.nearest_unseen_tile(scout, taken);
            }
            let Some(to) = to else {
                return;
            };
            taken.push(to);
            self.barbarian_scout_walks(scout, to, 0);
            let still_there = self.units.get(&scout);
            if still_there.is_none_or(|unit| unit.pos == from || unit.moves_left <= 0.0) {
                return;
            }
        }
    }

    /// The tile the unit can stop on this turn from which it would see the most
    /// tiles its side has never seen. A tile that overlooks a road goes before
    /// the first that does not. Without anything new in reach, `None`.
    fn tile_that_uncovers_most(&self, scout: u32, taken: &[Pos]) -> Option<Pos> {
        let unit = &self.units[&scout];
        let known = &self.players[unit.owner].explored;
        let sight = self.unit_sight(scout);
        let mut stops = self.reachable(scout);
        stops.retain(|at| {
            let tile = &self.map.tiles[at];
            // Whoever owns land is at war with the Barbarians.
            tile.owner_city.is_none()
                && *at != unit.pos
                && known.contains(at)
                && !taken.contains(at)
                && self.unit_ids_at(*at).is_empty()
        });
        if stops.is_empty() {
            return None;
        }
        let threatened = self.threatened_tiles(unit.owner, unit.pos);
        stops.retain(|at| {
            let slot = self.map.tiles.index_of(*at);
            !slot.is_some_and(|slot| threatened.contains(slot))
        });
        let through_woods = self.unit_sees_through_woods(unit);
        let tiles = self.map.tiles.values().as_slice();
        let (mut best, mut best_view) = (None, View::default());
        self.with_tls_height_field(None, |heights| {
            for at in stops {
                // Lines of sight are dear, and most stops would not win with
                // everything round them in view.
                let mut in_range = View::default();
                let map = &self.map;
                map.for_each_disk_tile(at, sight, |slot, _, _| in_range.add(&tiles[slot], known));
                if !in_range.beats(best_view) {
                    continue;
                }
                let height = self.see_from_level(at);
                let seen =
                    self.visible_tiles_from(heights, at, sight, height, through_woods, false);
                let mut view = View::default();
                seen.iter().for_each(|slot| view.add(&tiles[slot], known));
                if view.beats(best_view) {
                    best = Some(at);
                    view.road |= best_view.road;
                    best_view = view;
                }
            }
        });
        best
    }

    /// The nearest tile of this landmass, or of this sea, that its side has
    /// never seen and the unit has a way to.
    fn nearest_unseen_tile(&self, scout: u32, taken: &[Pos]) -> Option<Pos> {
        let unit = &self.units[&scout];
        let known = &self.players[unit.owner].explored;
        let wet = self.rules.units[unit.kind].domain.as_deref() == Some("sea");
        let tiles = self.map.tiles.values().as_slice();
        let start = self.map.tiles.index_of(unit.pos)?;
        let mut met = TileBits::with_capacity(tiles.len());
        met.insert(start);
        let mut unreachable = None;
        let mut edge = vec![start];
        while !edge.is_empty() {
            let mut next = Vec::new();
            for at in edge {
                for near in self.map.neighbor_indices(at).as_slice() {
                    let slot = *near as usize;
                    let tile = &tiles[slot];
                    let open = self.rules.is_passable(tile) && self.rules.is_water(tile) == wet;
                    if !open || met.contains(slot) {
                        continue;
                    }
                    met.insert(slot);
                    let near = tile.pos;
                    if !known.contains(&near)
                        && !taken.contains(&near)
                        && self.unit_ids_at(near).is_empty()
                        && self
                            .route_step_with_unreachable(scout, near, 0, &mut unreachable)
                            .is_some()
                    {
                        return Some(near);
                    }
                    next.push(slot);
                }
            }
            edge = next;
        }
        None
    }

    /// Every tile near `from` that something `player` sees and is at war with
    /// could attack in its next turn.
    fn threatened_tiles(&self, player: usize, from: Pos) -> TileBits {
        let mut tiles = TileBits::with_capacity(self.map.tiles.len());
        let mut add = |at: Pos, range: i32| {
            let map = &self.map;
            map.for_each_disk_tile(at, range, |slot, _, _| tiles.insert(slot));
        };
        let seen = self.player_visibility_bits(player);
        let sees = |at: Pos| {
            let slot = self.map.tiles.index_of(at);
            slot.is_some_and(|slot| seen.contains(slot))
        };
        let near = |at: Pos| self.wdist_capped(from, at, FARTHEST_THREAT) <= FARTHEST_THREAT;
        for (id, unit) in &self.units {
            let spec = &self.rules.units[unit.kind];
            if unit.owner == player
                || spec.class != "military"
                || !sees(unit.pos)
                || !near(unit.pos)
                || !self.is_at_war(player, unit.owner)
            {
                continue;
            }
            let range = self.unit_attack_range(*id);
            add(unit.pos, range);
            if spec.domain.as_deref() == Some("air") {
                continue;
            }
            for at in self.threat_reach_arc(*id).iter() {
                add(*at, range);
            }
        }
        for city in self.cities.values() {
            if !near(city.pos) || !self.is_at_war(player, city.owner) {
                continue;
            }
            if city.wall_hp > 0 && sees(city.pos) {
                add(city.pos, WALLS_REACH);
            }
            for district in self.defending_districts(city) {
                if district.wall_hp > 0 && sees(district.pos) {
                    add(district.pos, WALLS_REACH);
                }
            }
        }
        tiles
    }
}

#[cfg(test)]
#[path = "scouting_tests.rs"]
mod tests;
