//! How a Barbarian Scout with nothing to report looks round.
//!
//! It moves by the exploring every computer player's units share, which is in
//! the game's library alone (docs/FIDELITY.md, "How a Barbarian Scout looks for
//! cities"). It does not know where the cities are. It takes the tile in reach
//! that uncovers the most, away from anything that could attack it there.

use super::*;

/// How often a unit may set out in one turn, while it has movement left.
const TRIES: usize = 3;
/// How far from an enemy a tile can lie and still be under attack from it.
const FARTHEST_THREAT: i32 = 12;
/// How far a City Center or an Encampment shoots while its walls stand.
const WALLS_REACH: i32 = 2;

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
        let threatened = self.threatened_tiles(unit.owner, unit.pos);
        stops.retain(|at| !threatened.contains(at));
        let through_woods = self.unit_sees_through_woods(unit);
        let tiles = self.map.tiles.values().as_slice();
        let (mut best, mut most, mut by_a_road) = (None, 0, false);
        self.with_tls_height_field(None, |heights| {
            for at in stops {
                let height = self.see_from_level(at);
                let seen =
                    self.visible_tiles_from(heights, at, sight, height, through_woods, false);
                let (mut new, mut road) = (0, false);
                for tile in seen.iter().map(|slot| &tiles[slot]) {
                    if known.contains(&tile.pos) {
                        road |= tile.road > 0;
                    } else {
                        new += 1;
                    }
                }
                if new > most || (new > 0 && road && !by_a_road) {
                    (best, most) = (Some(at), new);
                    by_a_road |= road;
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
        let mut met = BTreeSet::from([unit.pos]);
        let mut edge = vec![unit.pos];
        while !edge.is_empty() {
            let mut next = Vec::new();
            for at in edge {
                for near in self.nbrs(at) {
                    let Some(tile) = self.map.get(near) else {
                        continue;
                    };
                    let open = self.rules.is_passable(tile) && self.rules.is_water(tile) == wet;
                    if !open || !met.insert(near) {
                        continue;
                    }
                    if !known.contains(&near)
                        && !taken.contains(&near)
                        && self.unit_ids_at(near).is_empty()
                        && self.route_step(scout, near, 0).is_some()
                    {
                        return Some(near);
                    }
                    next.push(near);
                }
            }
            edge = next;
        }
        None
    }

    /// Every tile near `from` that something `player` sees and is at war with
    /// could attack in its next turn.
    fn threatened_tiles(&self, player: usize, from: Pos) -> BTreeSet<Pos> {
        let mut tiles = BTreeSet::new();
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
                || !near(unit.pos)
                || !sees(unit.pos)
                || !self.is_at_war(player, unit.owner)
            {
                continue;
            }
            let range = self.unit_attack_range(*id);
            if spec.domain.as_deref() == Some("air") {
                tiles.extend(self.wdisk(unit.pos, range));
                continue;
            }
            tiles.extend(self.wdisk(unit.pos, range));
            for at in self.threat_reach_arc(*id).iter() {
                tiles.extend(self.wdisk(*at, range));
            }
        }
        for city in self.cities.values() {
            if !near(city.pos) || !self.is_at_war(player, city.owner) {
                continue;
            }
            if city.wall_hp > 0 && sees(city.pos) {
                tiles.extend(self.wdisk(city.pos, WALLS_REACH));
            }
            for district in self.defending_districts(city) {
                if district.wall_hp > 0 && sees(district.pos) {
                    tiles.extend(self.wdisk(district.pos, WALLS_REACH));
                }
            }
        }
        tiles
    }
}

#[cfg(test)]
#[path = "scouting_tests.rs"]
mod tests;
