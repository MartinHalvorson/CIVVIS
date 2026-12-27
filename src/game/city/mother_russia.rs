//! Mother Russia: Tundra pays Russia a Faith and a Production, and a new
//! Russian city opens with five tiles beyond its first ring.
//!
//! The shipped rows, `Base/Assets/Gameplay/Data/Civilizations.xml`:
//! `TRAIT_INCREASED_TUNDRA_{FAITH,PRODUCTION}` and their `_HILLS_` pair
//! (`MODIFIER_PLAYER_ADJUST_PLOT_YIELD`, Amount 1), and `TRAIT_INCREASED_TILES`
//! (`MODIFIER_PLAYER_ADJUST_CITY_TILES`, Amount 5).
//!
//! Checked on five live Deity games of 2026-12-23 (Russia, Peter):
//!
//! - bare Tundra pays 1 Food; ours pays 1 Food, 1 Production and 1 Faith (all
//!   83 plots read), and Tundra Hills 1, 2 and 1;
//! - a City Center on flat Tundra pays 2 Food, 2 Production and 1 Faith, so
//!   the bonus comes on top of the center's minimum;
//! - all 56 cities opened on eleven tiles beside the center. 55 had their six
//!   neighbours and five of the second ring; the one with a neighbour already
//!   taken had six of the second ring;
//! - in the five capitals those were the second-ring tiles border growth
//!   prices lowest (`Game::border_influence_cost`), and no third-ring resource
//!   was taken though it prices lower.
//!
//! The Blizzard rows of Gathering Storm are in `Game::storm_harm`. Peter's own
//! trait is in `trade_routes/leader_routes.rs`.

use super::*;

/// `CivilizationLevels.StartingTilesForCity` of a civilization and of a city-state.
const FOUNDING_TILES: usize = 6;
const CITY_STATE_FOUNDING_TILES: usize = 5;
/// `TRAIT_INCREASED_TILES`.
const RUSSIAN_TILES: usize = 5;

impl Game {
    pub(super) fn has_mother_russia(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Russia")
    }

    /// What Mother Russia adds to `yields`, the pay of a plot of hers. The caller
    /// has checked the civilization.
    pub(super) fn add_mother_russia_plot(tile: &crate::world::Tile, yields: &mut Yields) {
        if tile.terrain != crate::name!("tundra") {
            return;
        }
        yields.production += 1.0;
        yields.faith += 1.0;
    }

    /// How many tiles beside its center a new city of `owner` opens with.
    pub(super) fn opening_tiles(&self, owner: usize) -> usize {
        if self.players[owner].is_minor {
            return CITY_STATE_FOUNDING_TILES;
        }
        let settlements = self.pantheon_effect(owner, crate::name!("new_city_tiles")) as usize;
        let russian = if self.has_mother_russia(owner) {
            RUSSIAN_TILES
        } else {
            0
        };
        FOUNDING_TILES + settlements + russian + self.opening_era().tiles
    }

    /// The tiles `city` holds that its Culture cannot have taken, for a board
    /// read from the host, which does not say how a tile came: its center and
    /// first ring, what it opened with, and what its Wonders brought. Bought
    /// tiles cannot be told apart.
    pub(crate) fn tiles_that_came_free(&self, city: &City) -> usize {
        1 + self.opening_tiles(city.owner)
            + city.wonders.len() * crate::game::completion::WONDER_FREE_TILES
    }

    /// The tiles a new city opens with past what it got of its first ring: one for each it
    /// had to do without, five for Russia, and two for the league's Religious Settlements, by
    /// the same kind of row (`BBG_RELIGIOUS_SETTLEMENT_TILE_GRAB_MODIFIER`). They are the ones
    /// its borders would grow to. Of 107 logged cities that missed one to four tiles of the
    /// ring, 91 opened with just as many beyond it and 8 of Russia's with five more. Ties go to
    /// the lower position: the stock draw is random, and a turn planned on a copy of the board
    /// has to find the same land when it is played.
    pub(in crate::game) fn claim_opening_tiles(&mut self, cid: u32) {
        let Some(city) = self.cities.get(&cid) else {
            return;
        };
        let wanted = self.opening_tiles(city.owner);
        while self.cities[&cid].owned_tiles.len() <= wanted {
            let Some(&pos) = self.next_border_tiles(cid).first() else {
                return;
            };
            let claimed = self.map.tiles.get_mut(&pos).unwrap();
            claimed.change_hands(Some(cid));
            self.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
}

#[cfg(test)]
mod tests;
