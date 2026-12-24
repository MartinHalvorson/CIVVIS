//! The Last Best West: what Tundra and Snow are worth to Canada.
//!
//! The shipped rows of `TRAIT_LEADER_LAST_BEST_WEST`:
//!
//! - `TUNDRA_FARMS` opens flat Tundra to Farms, and `TUNDRA_HILLS_FARMS` opens
//!   Tundra Hills with Civil Engineering, the civic that opens every other
//!   hill to them. Snow is never farmland;
//! - `{TUNDRA,SNOW}[_HILLS]_{FARMS,CAMPS}_FOOD` pay 2 Food and
//!   `..._{MINES,LUMBER_MILLS}_PRODUCTION` 2 Production.
//!
//! Checked on two live Deity games of 2026-12-22 (Canada, Laurier): a Mine on
//! Snow Hills pays 4 Production before any upgrade, and a Camp on Tundra Deer
//! 4 Food. `docs/FIDELITY.md`, "Canada's Tundra", has the counts.
//!
//! The half price of Tundra and Snow plots and the doubled strategic resources
//! under them are not modelled. The live seat reads both from the host.

use super::*;

impl Game {
    pub(super) fn has_last_best_west(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Canada")
    }

    /// Whether `pid` may farm the ground of `tile` that the Farm's own terrain
    /// list leaves out. Hills ask for Civil Engineering where every Farm does.
    pub(super) fn last_best_west_farmland(&self, pid: usize, tile: &crate::world::Tile) -> bool {
        tile.terrain == crate::name!("tundra") && self.has_last_best_west(pid)
    }

    /// What the trait adds to `improvement` on `terrain` for `pid`.
    pub(crate) fn last_best_west_yields(
        &self,
        pid: usize,
        terrain: Name,
        improvement: Name,
    ) -> Yields {
        if self.has_last_best_west(pid) {
            Self::last_best_west_plot(terrain, improvement)
        } else {
            Yields::default()
        }
    }

    /// [`Game::last_best_west_yields`] for a caller that has checked the
    /// civilization.
    pub(super) fn last_best_west_plot(terrain: Name, improvement: Name) -> Yields {
        let mut yields = Yields::default();
        if terrain != crate::name!("tundra") && terrain != crate::name!("snow") {
            return yields;
        }
        if improvement == crate::name!("farm") || improvement == crate::name!("camp") {
            yields.food = 2.0;
        } else if improvement == crate::name!("mine") || improvement == crate::name!("lumber_mill")
        {
            yields.production = 2.0;
        }
        yields
    }
}

#[cfg(test)]
mod tests;
