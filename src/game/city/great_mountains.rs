//! Mit'a: what a Mountain is worth to the Inca.
//!
//! The shipped rows of `TRAIT_CIVILIZATION_GREAT_MOUNTAINS`:
//!
//! - `TRAIT_WORK_*_MOUNTAIN` lets citizens work Mountains. Every planner here
//!   already offers a city its Mountains; they paid nothing, so none was worked;
//! - `TRAIT_PRODUCTION_MOUNTAIN` pays 2 Production, and
//!   `TRAIT_PRODUCTION_MOUNTAIN_LATE` 1 more once the world is in the Industrial
//!   era;
//! - `TRAIT_TERRACE_*_MOUNTAIN` pays 1 Food for each Terrace Farm beside it.
//!
//! Checked on two live Deity games of 2026-12-22 (Pachacuti): worked Mountains
//! paid 2 Production up to world era 3 and 3 from world era 4.
//! `docs/FIDELITY.md`, "The Inca's Mountains", has the turns.

use super::*;

/// `ERA_INDUSTRIAL`, counting from the Ancient era's 0.
pub(super) const INDUSTRIAL: usize = 4;

impl Game {
    pub(super) fn has_great_mountains(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Inca")
    }

    /// What the trait adds to the plot at `pos`. The caller has checked the
    /// civilization.
    pub(super) fn add_great_mountains_plot(
        &self,
        pos: Pos,
        tile: &crate::world::Tile,
        yields: &mut Yields,
    ) {
        if tile.terrain != crate::name!("mountain") {
            return;
        }
        yields.production += if self.world_era >= INDUSTRIAL {
            3.0
        } else {
            2.0
        };
        let terrace = Some(crate::name!("terrace_farm"));
        yields.food += self
            .nbrs(pos)
            .iter()
            .filter_map(|near| self.map.tiles.get(near))
            .filter(|near| near.improvement == terrace && !near.pillaged)
            .count() as f64;
    }
}

#[cfg(test)]
mod tests;
