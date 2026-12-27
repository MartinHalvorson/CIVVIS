//! `russia-settles-the-tundra`: a Russian seat's site score reads what Mother
//! Russia pays on frozen ground.
//!
//! The shipped rows, `Base/Assets/Gameplay/Data/Civilizations.xml:480-497`:
//! `TRAIT_INCREASED_TUNDRA_FAITH` and `TRAIT_INCREASED_TUNDRA_PRODUCTION` are
//! `MODIFIER_PLAYER_ADJUST_PLOT_YIELD` over `PLOT_HAS_TUNDRA_REQUIREMENTS`,
//! Amount 1 each, and the `_HILLS_` pair does the same over
//! `PLOT_HAS_TUNDRA_HILLS_REQUIREMENTS`. So every Tundra plot pays +1 Faith
//! and +1 Production, hills or not.
//!
//! The site forecast prices a plot from `Rules::tile_yields`, which has no
//! owner, so a Russian seat read plain Tundra as 1 Food. Plains pay 2 yields
//! and Grassland 2, and Tundra pays Russia 3. The mirror corrects a tile once
//! the seat owns it (`observed_tile_yield_adjustments`), which is after the
//! Settler has gone somewhere else, so the correction cannot reach this
//! decision. `capital-leaves-the-frost` already leaves Russia alone, on the
//! same reasoning.
//!
//! Apply both yields to the founding plot after the City Center minimum.
//! Kazan on wooded flat Tundra (civvis-t12-20261207T120421Z, turn 23)
//! lost the Woods and paid 2 Food, 2 Production and 1 Faith. The shortlist
//! and the growth forecast both credit the center and the worked ring.
//!
//! The engine pays Mother Russia's Tundra yields on owned land since
//! 2026-12-23 (`game/city/mother_russia.rs`). A headless read of a Russian
//! seat before that could show this gene's harm but not its benefit. Off, and
//! for any other civilization, nothing here runs.

use super::AdvancedAi;
use crate::game::Game;
use crate::rules::Yields;
use crate::world::Tile;
use crate::Pos;

/// What Mother Russia adds to a Tundra plot, flat or hills.
#[allow(non_snake_case)]
#[inline(always)]
fn MOTHER_RUSSIA_TUNDRA_FAITH() -> f64 { crate::ai::knobs::f(1058, 1.0) }
#[allow(non_snake_case)]
#[inline(always)]
fn MOTHER_RUSSIA_TUNDRA_PRODUCTION() -> f64 { crate::ai::knobs::f(1059, 1.0) }

impl AdvancedAi {
    /// What this seat's Mother Russia pays on `tile`. Zero with the gene off,
    /// for any civilization but Russia, and off Tundra.
    pub(super) fn mother_russia_tile_yields(&self, g: &Game, pid: usize, tile: &Tile) -> Yields {
        if !self.russia_settles_the_tundra
            || tile.terrain != "tundra"
            || g.players.get(pid).is_none_or(|seat| seat.civ != "Russia")
        {
            return Yields::default();
        }
        Yields {
            faith: MOTHER_RUSSIA_TUNDRA_FAITH(),
            production: MOTHER_RUSSIA_TUNDRA_PRODUCTION(),
            ..Yields::default()
        }
    }

    /// Use the shortlist's own weights for the free center and its neighbors.
    pub(super) fn mother_russia_prefilter_credit(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        if !self.russia_settles_the_tundra
            || g.players.get(pid).is_none_or(|seat| seat.civ != "Russia")
        {
            return 0.0;
        }
        let credit =
            |tile| Self::settlement_yield_value(self.mother_russia_tile_yields(g, pid, tile));
        let ring: f64 = g
            .nbrs(pos)
            .into_iter()
            .filter_map(|neighbour| g.map.get(neighbour))
            .map(credit)
            .sum();
        ring + Self::PREFILTER_CENTER_WEIGHT * credit(&g.map.tiles[&pos])
    }
}

#[cfg(test)]
mod tests;
