//! Find the closest reachable fog without building a set of all hidden plots.

use super::*;

impl Game {
    /// The exploration fallback has a different set of goals nearly every
    /// time it runs. Search from the legal first steps instead of collecting,
    /// sorting and seeding a reverse field with every eligible hidden tile.
    pub(crate) fn route_step_to_hidden(&self, uid: u32, pid: usize, dry_only: bool) -> Option<Pos> {
        let unit = self.units.get(&uid)?;
        let start = self.map.tiles.index_of(unit.pos)?;
        let explored = &self.players[pid].explored;
        let _memo = self.query_memo();
        let class = self.unit_traversal(uid)?;
        if self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        let zones = self.routing_zones(class);
        let tiles = self.map.tiles.values().as_slice();
        let hidden = |index: usize| {
            let tile = &tiles[index];
            !explored.contains(&tile.pos) && (!dry_only || !self.rules.is_water(tile))
        };
        let here = zones[start];
        if here == 0 {
            // A scenario can start the unit outside its traversal class.
            return self.first_route_step(uid, |p| {
                self.map
                    .tiles
                    .index_of(p)
                    .is_some_and(|i| zones[i] != 0 && hidden(i))
            });
        }
        if hidden(start) {
            return None;
        }

        // A nonzero label is exactly class_can_traverse. Preserve both
        // shortcuts from route_step_to_any. A singleton anywhere uses the
        // forward route, and a region without a goal needs no flood at all.
        let mut goal = None;
        let mut multiple = false;
        let mut in_region = false;
        for (i, &zone) in zones.iter().enumerate() {
            if zone == 0 || (multiple && zone != here) || !hidden(i) {
                continue;
            }
            in_region |= zone == here;
            multiple = goal.replace(tiles[i].pos).is_some();
            if multiple && in_region {
                break;
            }
        }
        if !in_region {
            return None;
        }
        if !multiple {
            let goal = goal?;
            return self.first_route_step(uid, |p| p == goal);
        }

        // The reverse field traverses the undirected graph of passable
        // tiles open to this owner. Walk the same edges in the other
        // direction. Only the first step also checks current occupancy.
        // Seeding in neighbour order preserves the first minimum on ties.
        let access = self.unit_territory_access(unit);
        let cities = self.city_by_pos.slots().as_slice();
        let blocked = self.encampment_blocks(unit);
        let open = |i| {
            zones[i] != 0
                && self.can_path_through_index(unit.owner, i, access.as_slice(), cities)
                && !blocked(tiles[i].pos)
        };
        let mut seen = crate::world::TileBits::with_capacity(tiles.len());
        let mut scratch = self.route_scratch.borrow_mut();
        let queue = &mut scratch.bfs_frontier;
        queue.clear();
        for &step in self.map.neighbor_indices(start).as_slice() {
            let i = step as usize;
            let pos = tiles[i].pos;
            if open(i) && self.can_enter_neighbor(uid, unit.pos, pos) {
                if hidden(i) {
                    return Some(pos);
                }
                seen.insert(i);
                queue.push_back((pos, i));
            }
        }
        // Leave the origin unmarked: a legal first step can lead back
        // through it toward an occupied neighbour on a later turn.
        while let Some((step, index)) = queue.pop_front() {
            for &neighbor in self.map.neighbor_indices(index).as_slice() {
                let i = neighbor as usize;
                if seen.contains(i) || self.cliff_ends_road(uid, &tiles[index], &tiles[i]) {
                    continue;
                }
                seen.insert(i);
                if open(i) {
                    if hidden(i) {
                        return Some(step);
                    }
                    queue.push_back((step, i));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
