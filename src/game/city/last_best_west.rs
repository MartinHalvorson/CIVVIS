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
//! - `{TUNDRA,SNOW}[_HILLS]_PLOT_COST`, -50 percent: 12 Gold where another plot
//!   costs 25, 27 where it costs 55;
//! - `{TUNDRA,SNOW}[_HILLS]_RESOURCE_EXTRACTION`, +100 percent: a source under
//!   them yields 4 Iron or Niter a turn and 6 Coal or Oil. A policy card's extra
//!   unit is doubled with it, and so is all else that a source brings
//!   (`Game::source_counts`).

use super::*;

impl Game {
    pub(in crate::game) fn has_last_best_west(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Canada")
    }

    /// What a plot of `terrain` costs Canada where any other costs `price`. A
    /// live seat has its prices from the host's own menu.
    pub(in crate::game) fn last_best_west_plot_price(price: f64, terrain: Name) -> f64 {
        if Self::is_last_best_west(terrain) {
            (price / 2.0 + 1e-9).floor()
        } else {
            price
        }
    }

    pub(in crate::game) fn is_last_best_west(terrain: Name) -> bool {
        terrain == crate::name!("tundra") || terrain == crate::name!("snow")
    }

    /// Whether `pid` may farm the ground of `tile` that the Farm's own terrain
    /// list leaves out. Hills ask for Civil Engineering where every Farm does.
    /// BBG opens the Desert to Mali in the same way (`BBG_MALI_FARM_DESERT[_HILL]`).
    pub(super) fn leader_farmland(&self, pid: usize, tile: &crate::world::Tile) -> bool {
        (tile.terrain == crate::name!("tundra") && self.has_last_best_west(pid))
            || (tile.terrain == crate::name!("desert")
                && self.base_ruleset.uses_bbg()
                && self.owns_civ_unique(pid, "Mali"))
    }

    /// What the trait adds to `improvement` on `terrain` for `pid`.
    pub(crate) fn last_best_west_yields(
        &self,
        pid: usize,
        terrain: Name,
        improvement: Name,
    ) -> Yields {
        if self.has_last_best_west(pid) {
            self.last_best_west_plot(terrain, improvement)
        } else {
            Yields::default()
        }
    }

    /// [`Game::last_best_west_yields`] for a caller that has checked the
    /// civilization.
    pub(super) fn last_best_west_plot(&self, terrain: Name, improvement: Name) -> Yields {
        let mut yields = Yields::default();
        if !Self::is_last_best_west(terrain) {
            return yields;
        }
        if improvement == crate::name!("farm") || improvement == crate::name!("camp") {
            yields.food = 2.0;
        } else if improvement == crate::name!("mine") || improvement == crate::name!("lumber_mill")
        {
            yields.production = 2.0;
        } else if improvement == crate::name!("pasture")
            && terrain == crate::name!("tundra")
            && self.base_ruleset.uses_bbg()
        {
            // `BBG_TUNDRA[_HILLS]_PASTURES_FOOD_CANADA` leaves Snow out.
            yields.food = 1.0;
        }
        yields
    }
}

#[cfg(test)]
mod tests;
