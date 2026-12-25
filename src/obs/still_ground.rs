//! Land nobody owns, marked as the frame before marked it.
//!
//! ★★★ A FRAME DESCRIBED EVERY TILE OF THE GLOBE TO FIND THE FEW THAT CHANGED.
//! Two tiles in three belong to nobody and nothing happens on them for whole
//! ages, and each was described and hashed again on every frame.
//!
//! What such a tile's document says comes from the tile, the six around it and
//! a few facts of the whole world. So where none of those tiles was opened for
//! writing since the last frame, and none is anybody's, the mark is the same.
//! An owner brings techs, Governors and Wonders into it, so owned land and the
//! tiles beside it are always described.

use super::*;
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
    /// The tiles more went into than the ground and the ground around it.
    busy: Vec<bool>,
}

thread_local! {
    static LAST: std::cell::RefCell<Option<LastFrame>> = const { std::cell::RefCell::new(None) };
}

/// The marks this frame has from the one before.
pub(super) struct StillGround {
    last: Option<LastFrame>,
    /// By tile index, this frame's [`LastFrame::busy`].
    busy: Vec<bool>,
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
        let mut busy = vec![false; tiles.len()];
        let mut with_neighbors = |index: usize| {
            busy[index] = true;
            for &near in g.map.neighbor_indices(index).as_slice() {
                busy[near as usize] = true;
            }
        };
        for (index, tile) in tiles.iter().enumerate() {
            // Fallout ends by the turn, with nothing written on the tile.
            if tile.owner_city.is_some() || tile.fallout_until != 0 {
                with_neighbors(index);
            }
        }
        let last = LAST.with(|last| last.borrow_mut().take());
        let written = last.as_ref().and_then(|last| {
            let same_world = std::ptr::eq(last.rules.as_ptr(), Arc::as_ptr(&g.rules))
                && last.world_era == g.world_era
                && last.revealed == *revealed
                && last.marks.len() == tiles.len()
                && g.observed_tile_yield_adjustments.is_empty()
                && g.observed_appeal.is_empty();
            same_world.then(|| g.map.tiles.single_writes_since_state(last.map))?
        });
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
            last: last.filter(|_| written.is_some()),
            busy,
        }
    }

    /// Whether every tile has to be described.
    pub(super) fn knows_nothing(&self) -> bool {
        self.last.is_none()
    }

    /// The tile's mark, if it cannot have changed since the last frame.
    pub(super) fn mark(&self, index: usize) -> Option<u64> {
        let last = self.last.as_ref()?;
        (!self.busy[index] && !last.busy[index]).then(|| last.marks[index])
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
        };
        LAST.with(|last| *last.borrow_mut() = Some(frame));
    }
}

#[cfg(test)]
mod tests;
