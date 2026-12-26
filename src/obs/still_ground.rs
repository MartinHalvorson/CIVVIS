//! Land nothing happened to, marked as the frame before marked it.
//!
//! ★★★ A FRAME DESCRIBED EVERY TILE OF THE GLOBE TO FIND THE FEW THAT CHANGED.
//! Fewer than a hundred of 3,242 do in a turn, and each was described and
//! hashed again on every frame.
//!
//! What a tile's document says comes from the tile, the six around it, a few
//! facts of the whole world and what the cities that have those seven bring to
//! their tiles ([`TileFacts`]). Where none of the seven was opened for writing
//! since the last frame, and no city that has one of them brings anything else
//! than it did, the mark is the same. A tile that asks more of its city, such as
//! one with a district, is always described.

use super::*;
use crate::game::TileFacts;
use crate::rules::Rules;
use std::sync::{Arc, Weak};

/// What the last frame this thread marked says of the land.
struct LastFrame {
    /// [`crate::world::TileGrid::state_id`] of the map it was drawn from.
    map: u64,
    rules: Weak<Rules>,
    world_era: usize,
    revealed: RevealedResources,
    marks: Vec<u64>,
    /// The tiles more went into than the seven and their cities' facts.
    busy: Vec<bool>,
    cities: BTreeMap<u32, TileFacts>,
}

thread_local! {
    static LAST: std::cell::RefCell<Option<LastFrame>> = const { std::cell::RefCell::new(None) };
}

/// The marks this frame has from the one before.
pub(super) struct StillGround {
    last: Option<LastFrame>,
    /// By tile index, this frame's [`LastFrame::busy`].
    busy: Vec<bool>,
    /// By tile index, whether something touched the tile or one beside it.
    touched: Vec<bool>,
    cities: BTreeMap<u32, TileFacts>,
}

impl StillGround {
    /// `planned` and `tourism` are the tiles the frame says more of than what
    /// lies there.
    pub(super) fn read(
        g: &Game,
        revealed: &RevealedResources,
        planned: &BTreeMap<Pos, Name>,
        tourism: &BTreeMap<Pos, f64>,
    ) -> Self {
        let tiles = g.map.tiles.values().as_slice();
        let last = LAST.with(|last| last.borrow_mut().take());
        let written = last.as_ref().and_then(|last| {
            let same_world = std::ptr::eq(last.rules.as_ptr(), Arc::as_ptr(&g.rules))
                && last.world_era == g.world_era
                && last.revealed == *revealed
                && last.marks.len() == tiles.len()
                // A board that mirrors a real game is told things from outside.
                && g.observed_leader_types.is_empty()
                && g.observed_tile_yield_adjustments.is_empty()
                && g.observed_appeal.is_empty();
            same_world.then(|| g.map.tiles.single_writes_since_state(last.map))?
        });
        let last = last.filter(|_| written.is_some());
        let cities: BTreeMap<u32, TileFacts> = (g.cities.values())
            .map(|city| (city.id, g.tile_facts(city)))
            .collect();
        let moved: BTreeSet<u32> = (cities.iter())
            .filter(|(id, facts)| {
                let before = last.as_ref().and_then(|last| last.cities.get(*id));
                !before.is_some_and(|before| before.same_as(facts))
            })
            .map(|(id, _)| *id)
            .collect();

        let mut touched = vec![false; tiles.len()];
        let mut with_neighbors = |index: usize| {
            touched[index] = true;
            for &near in g.map.neighbor_indices(index).as_slice() {
                touched[near as usize] = true;
            }
        };
        let mut busy = vec![false; tiles.len()];
        for (index, tile) in tiles.iter().enumerate() {
            let of_a_moved_city = tile.owner_city.is_some_and(|city| moved.contains(&city));
            // Fallout ends by the turn, with nothing written on the tile.
            if of_a_moved_city || tile.fallout_until != 0 {
                with_neighbors(index);
            }
            busy[index] = tile.owner_city.is_some() && g.asks_beyond_its_facts(tile);
        }
        for (_, _, pos) in written.unwrap_or_default() {
            if let Some(index) = pos.and_then(|pos| g.map.tiles.index_of(pos)) {
                with_neighbors(index);
            }
        }
        for pos in planned.keys().chain(tourism.keys()) {
            if let Some(index) = g.map.tiles.index_of(*pos) {
                busy[index] = true;
            }
        }
        Self {
            last,
            busy,
            touched,
            cities,
        }
    }

    /// Whether every tile has to be described.
    pub(super) fn knows_nothing(&self) -> bool {
        self.last.is_none()
    }

    /// The tile's mark, if it cannot have changed since the last frame.
    pub(super) fn mark(&self, index: usize) -> Option<u64> {
        let last = self.last.as_ref()?;
        (!self.touched[index] && !self.busy[index] && !last.busy[index]).then(|| last.marks[index])
    }

    /// Keep this frame's marks for the next one.
    pub(super) fn keep(self, g: &Game, revealed: RevealedResources, marks: &[u64]) {
        let frame = LastFrame {
            map: g.map.tiles.state_id(),
            rules: Arc::downgrade(&g.rules),
            world_era: g.world_era,
            revealed,
            marks: marks.to_vec(),
            busy: self.busy,
            cities: self.cities,
        };
        LAST.with(|last| *last.borrow_mut() = Some(frame));
    }
}

#[cfg(test)]
mod tests;
