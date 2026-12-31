//! Which of a city's tiles its citizens can reach, on a globe.
//!
//! Every citizen plan measured the way from the city to each of its tiles. Neither ever moves,
//! so the list is kept until the city holds other tiles. On a flat map measuring a distance
//! costs less than looking a list up.

use super::*;
use crate::fast_map::FastMap;
use crate::world::Topology;
use std::cell::RefCell;
use std::rc::Rc;

/// A list, and all that it was measured from.
struct InReach {
    world: Topology,
    centre: Pos,
    range: i32,
    owned: Vec<Pos>,
    tiles: Rc<[Pos]>,
}

/// How many lists are kept before all of them are dropped.
const KEPT: usize = 512;

thread_local! {
    /// By the city's number and how many tiles it holds: a seat that has seen only part of a
    /// rival city's land reads the same city with fewer. The lists belong to no board, for each
    /// says what it was measured from.
    static IN_REACH: RefCell<FastMap<(u32, usize), InReach>> = RefCell::default();
}

impl Game {
    /// The tiles of `city` within `range` of it, without the one it stands on, in the order in
    /// which it holds them. `None` on a flat map.
    pub(super) fn tiles_in_reach(&self, city: &City, range: i32) -> Option<Rc<[Pos]>> {
        let world = self.map.topology;
        world.lattice()?;
        IN_REACH.with(|kept| {
            let mut kept = kept.borrow_mut();
            let key = (city.id, city.owned_tiles.len());
            if let Some(list) = kept.get(&key) {
                if list.centre == city.pos
                    && list.range == range
                    && list.world == world
                    && list.owned == city.owned_tiles
                {
                    return Some(Rc::clone(&list.tiles));
                }
            }
            let tiles: Rc<[Pos]> = (city.owned_tiles.iter().copied())
                .filter(|&pos| pos != city.pos && self.wdist_capped(city.pos, pos, range) <= range)
                .collect();
            if kept.len() >= KEPT {
                kept.clear();
            }
            let list = InReach {
                world,
                centre: city.pos,
                range,
                owned: city.owned_tiles.clone(),
                tiles: Rc::clone(&tiles),
            };
            kept.insert(key, list);
            Some(tiles)
        })
    }
}

#[cfg(test)]
mod tests;
