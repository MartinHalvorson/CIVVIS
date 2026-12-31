//! The shortest road over dry land, for a march that would rather not embark.
//!
//! A siege train asks for one for each of its guns and soldiers, on every step. On sets and
//! queues of positions these searches were up to 9% of what a rival of the Steam mod thought
//! on a turn. This one goes by the places of tiles in their table, as the search for ordinary
//! roads does.
use crate::game::{movement, Game};
use crate::world::Tile;
use crate::Pos;
use std::cell::RefCell;

thread_local! {
    /// The number of the last search, and for each tile that of the last to look at it.
    static LOOKED: RefCell<(u32, Vec<u32>)> = const { RefCell::new((0, Vec::new())) };
}

impl Game {
    /// The search of [`Game::route_step_dry`]: ring after ring of tiles around the unit, none
    /// farther than `max_len` steps.
    pub(super) fn search_dry(
        &self,
        uid: u32,
        start: Pos,
        target: Pos,
        range: i32,
        max_len: usize,
    ) -> Option<(Pos, usize)> {
        let unit = self.units.get(&uid)?;
        let from = self.map.tiles.index_of(start)?;
        let tables = movement::movement_tables(&self.rules);
        let class = self.unit_traversal_for(unit, tables)?;
        let access = self.unit_territory_access(unit);
        let zones = self.routing_zones(class);
        let shut = access.iter().any(|&open| !open);
        let camps = self.encampment_blocks(unit);
        let tiles = self.map.tiles.values().as_slice();
        // [`Game::can_path_through_neighbor`], by the place of a tile.
        let open = |at: usize, tile: &Tile| {
            let landlord = tile.owner_city.filter(|_| shut);
            let landlord = landlord.and_then(|city| self.cities.owner_of(city));
            let city = self.city_by_pos.get_index(at);
            zones[at] != 0
                && landlord.is_none_or(|owner| access[owner])
                && city.is_none_or(|city| self.cities[&city].owner == unit.owner)
                && !camps(tile.pos)
        };
        let to_target = self.map.ruler(target);
        let _memo = self.query_memo();

        // Taken out while it is used, so a search within this one finds room.
        let (mut search, mut looked) = LOOKED.with(RefCell::take);
        search = search.wrapping_add(1);
        if search == 0 {
            looked.fill(0);
            search = 1;
        }
        if looked.len() < tiles.len() {
            looked.resize(tiles.len(), 0);
        }
        looked[from] = search;
        // Each tile with the first step of the road to it.
        let mut ring = vec![(from, from)];
        let mut outside = Vec::new();
        let mut found = None;
        'search: for steps in 1..=max_len {
            for &(at, first) in &ring {
                let beside = self.map.neighbor_indices(at);
                for &next in beside.as_slice() {
                    let next = next as usize;
                    if looked[next] == search {
                        continue;
                    }
                    let tile = &tiles[next];
                    if at == from {
                        // Who stands there now counts for the first step alone: a road that
                        // comes to the tile another way may go over it.
                        if tables.is_water(tile) || !self.can_enter_neighbor(uid, start, tile.pos) {
                            continue;
                        }
                        looked[next] = search;
                    } else {
                        looked[next] = search;
                        if tables.is_water(tile) || !open(next, tile) {
                            continue;
                        }
                    }
                    let first = if at == from { next } else { first };
                    if to_target.to(tile.pos) <= range {
                        found = Some((tiles[first].pos, steps));
                        break 'search;
                    }
                    outside.push((next, first));
                }
            }
            if outside.is_empty() {
                break;
            }
            std::mem::swap(&mut ring, &mut outside);
            outside.clear();
        }
        LOOKED.with(|kept| kept.replace((search, looked)));
        found
    }
}

#[cfg(test)]
mod tests;
