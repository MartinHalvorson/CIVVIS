//! Nîhithaw, the Cree's own trait: `TRAIT_CIVILIZATION_CREE_TRADE_GAIN_TILES`
//! in `Expansion1_Civilizations_Major.xml`, three rows.
//!
//! - `TRAIT_POTTERY_TRADE_ROUTE`: one Trade Route more with Pottery.
//! - `TRAIT_POTTERY_ADD_TRADER`: a Trader in the capital, once (`RunOnce`,
//!   `Permanent`), with Pottery and a capital to put it in
//!   (`PLAYER_HAS_POTTERY_AND_CAPITAL`).
//! - `TRAIT_TRADE_GAIN_TILES_EN_ROUTE`, `GainTileRadius` 3: "Unclaimed tiles
//!   within 3 tiles of a Cree city come under Cree control when a Trader first
//!   moves into them."
//!
//! `civvis-t11-20261222T115503Z`, played as Poundmaker: Pottery on turn 24, the
//! capacity from 1 to 2 and a Trader in the capital on that turn. All 9 unowned
//! tiles its Traders entered within three tiles of a city were Cree at once,
//! and none of 7 farther out.
//!
//! The land is taken as the route leaves, all of it, because that is when the
//! engine lays the route's road too (`Game::do_trade_route`). A live board
//! takes neither the Trader nor the land from here: the host has handed them
//! out already, and shows both. Poundmaker's own rows are in `leader_routes.rs`.

use super::*;

/// `GainTileRadius`.
const CLAIM_RADIUS: i32 = 3;

/// The counter that keeps the Trader to one a game.
const TRADER_GRANTED: &str = "nihithaw_trader";

impl Game {
    fn has_nihithaw(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Cree")
    }

    pub(in crate::game) fn host_runs(&self, pid: usize) -> bool {
        pid == MIRRORED_SEAT && !self.host_observed.is_empty()
    }

    /// `TRAIT_POTTERY_TRADE_ROUTE`.
    pub(super) fn nihithaw_trade_routes(&self, pid: usize) -> i64 {
        i64::from(
            self.has_nihithaw(pid) && self.players[pid].techs.contains(&crate::name!("pottery")),
        )
    }

    /// `TRAIT_POTTERY_ADD_TRADER`. Asked when a technology completes and when
    /// a Settler founds, whichever of Pottery and the capital comes last.
    pub(in crate::game) fn grant_nihithaw_trader(&mut self, pid: usize) {
        if self.nihithaw_trade_routes(pid) == 0
            || self.host_runs(pid)
            || self.players[pid].counters.contains_key(TRADER_GRANTED)
        {
            return;
        }
        let Some(capital) = self
            .player_city_ids(pid)
            .into_iter()
            .find(|cid| self.cities[cid].is_capital)
        else {
            return;
        };
        if self
            .place_new_unit("trader", pid, self.cities[&capital].pos)
            .is_some()
        {
            self.players[pid]
                .counters
                .insert(TRADER_GRANTED.to_string(), 1);
        }
    }

    /// `TRAIT_TRADE_GAIN_TILES_EN_ROUTE`: every unclaimed tile the route
    /// crosses goes to the nearest Cree city within three tiles of it, the
    /// older city of two as near. A village or an Outpost there goes as it does
    /// under any other border.
    pub(super) fn claim_nihithaw_land(&mut self, pid: usize, from: Pos, to: Pos) {
        if !self.has_nihithaw(pid) || self.host_runs(pid) {
            return;
        }
        let cities = self.player_city_ids(pid);
        for &pos in self.route_walk(from, to).iter() {
            if self
                .map
                .get(pos)
                .is_none_or(|tile| tile.owner_city.is_some())
            {
                continue;
            }
            let nearest = cities
                .iter()
                .map(|&cid| (self.wdist(pos, self.cities[&cid].pos), cid))
                .min()
                .filter(|&(distance, _)| distance <= CLAIM_RADIUS);
            let Some((_, cid)) = nearest else {
                continue;
            };
            self.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cid);
            self.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
            self.take_sites_inside(cid, &[pos]);
        }
    }
}

#[cfg(test)]
mod tests;
