//! How far one unit is from many tiles.
//!
//! [`Game::route_distance`] looks for one destination at a time. A Rock Band
//! asks how far it is to every stage abroad, up to a hundred a turn, and each
//! answer was a search of its own. One walk over the map from the unit has the
//! fewest steps to each. The road it then takes is the one of fewest turns,
//! which can have more.

use super::*;

/// No route ends here.
const UNREACHED: u16 = u16::MAX;

/// The steps from where one unit stands to every tile it can walk to. A trip
/// through the mountains is one step, as it is for the search.
pub(crate) struct RouteLengths {
    uid: u32,
    /// `None` where only the search itself knows: a map with too many tiles
    /// for the numbers kept here.
    walked: Option<Walked>,
}

struct Walked {
    start: Pos,
    class: TraversalClass,
    zones: Arc<Vec<u32>>,
    territory_access: Arc<Vec<bool>>,
    steps: Vec<u16>,
}

impl RouteLengths {
    /// The fewest steps to `to` on the board the walk was made on: no more than
    /// `route_distance(uid, to, 0)`, and nothing where that finds no road.
    pub(crate) fn to(&self, g: &Game, to: Pos) -> Option<usize> {
        let Some(walked) = &self.walked else {
            return g.route_distance(self.uid, to, 0);
        };
        if to == walked.start {
            return Some(0);
        }
        let index = g.map.tiles.index_of(to)?;
        let steps = walked.steps[index];
        if steps == UNREACHED {
            return None;
        }
        // The search turns these down before it sets out, unless the tile is
        // beside the unit and its very next step.
        let tile = &g.map.tiles.values().as_slice()[index];
        let tables = movement::movement_tables(&g.rules);
        if !tables_let_in(g, tables, walked.class, index, tile) {
            return None;
        }
        if steps > 1 || g.wdist_capped(walked.start, to, 1) > 1 {
            let start_zone = g
                .map
                .tiles
                .index_of(walked.start)
                .map_or(0, |at| walked.zones[at]);
            let elsewhere = start_zone != 0 && walked.zones[index] != start_zone;
            let shut = tile
                .owner_city
                .and_then(|city| g.cities.owner_of(city))
                .is_some_and(|owner| !walked.territory_access[owner]);
            if elsewhere || shut {
                return None;
            }
        }
        Some(usize::from(steps))
    }
}

fn tables_let_in(
    g: &Game,
    tables: &movement::MovementTables,
    class: TraversalClass,
    index: usize,
    tile: &Tile,
) -> bool {
    tables.can_traverse_indexed(class, index, tile, g.city_by_pos.slots().as_slice())
}

impl Game {
    /// The fewest steps to any number of destinations, from one walk.
    ///
    /// The walk keeps no path, and forgets the one kept for this unit: the
    /// next step toward the destination it chooses is searched for afresh.
    pub(crate) fn route_lengths(&self, uid: u32) -> RouteLengths {
        RouteLengths {
            uid,
            walked: self.walk_for_lengths(uid),
        }
    }

    fn walk_for_lengths(&self, uid: u32) -> Option<Walked> {
        let unit = self.units.get(&uid)?;
        let map_tiles = self.map.tiles.values().as_slice();
        if map_tiles.len() >= usize::from(UNREACHED) {
            return None;
        }
        let start = unit.pos;
        let start_index = self.map.tiles.index_of(start)?;
        let class = self.unit_traversal_for(unit, movement::movement_tables(&self.rules))?;
        let _memo = self.movement_query_memo();
        let zones = self.routing_zones(class);
        let territory_access = self.unit_territory_access(unit);
        let mut steps = vec![UNREACHED; map_tiles.len()];
        steps[start_index] = 0;
        self.routing
            .borrow_mut()
            .paths
            .retain(|route| route.unit != uid);
        if !self.formation_movement_locked_by_zoc_for(unit) {
            let ground = RoadGround::new(self, unit, &zones, &territory_access);
            let tunnels = self.tunnels();
            let through = |from| self.tunnel_exits(tunnels.as_deref()?, unit, from);
            // The first step is a real one, past whoever stands there now.
            let mut reached: Vec<u16> = Vec::with_capacity(map_tiles.len());
            let beside = self.map.neighbor_indices(start_index);
            let beside = beside.as_slice().iter().map(|&next| next as usize);
            let exits = through(start_index);
            for next in beside.chain(exits.as_deref().unwrap_or_default().iter().copied()) {
                if self.can_enter_neighbor(uid, start, map_tiles[next].pos) {
                    steps[next] = 1;
                    reached.push(next as u16);
                }
            }
            let table = self.map.cached_neighbor_indices();
            let mut at = 0;
            while let Some(&from) = reached.get(at) {
                at += 1;
                let from = usize::from(from);
                let further = steps[from] + 1;
                let from_tile = &map_tiles[from];
                // Inline the same check in both loops. Calling it out of line
                // costs a call for every edge, even to a tile already reached.
                let mut visit = {
                    #[inline(always)]
                    |index: usize| {
                        let distance = &mut steps[index];
                        if *distance == UNREACHED
                            && ground.open(self, index)
                            && !self.cliff_ends_road(uid, from_tile, &map_tiles[index])
                        {
                            *distance = further;
                            reached.push(index as u16);
                        }
                    }
                };
                // Visit the ordinary edges in map order, then any tunnel exits.
                let uncached;
                let beside = match table {
                    Some(table) => &table[from],
                    None => {
                        uncached = self.map.neighbor_indices(from);
                        &uncached
                    }
                };
                for &next in beside.as_slice() {
                    visit(next as usize);
                }
                if let Some(exits) = through(from) {
                    for &next in exits.iter() {
                        visit(next);
                    }
                }
            }
        }
        Some(Walked {
            start,
            class,
            zones,
            territory_access,
            steps,
        })
    }
}

#[cfg(test)]
mod tests;
