//! What Australia and Brazil get out of Appeal, and Pedro's refund.
//!
//! Each row is a trait of the shipped database:
//!
//! - `TRAIT_CIVILIZATION_LAND_DOWN_UNDER`: a Campus, Commercial Hub, Holy Site
//!   or Theater Square earns 1 of its own yield on a Charming tile and 2 more
//!   on a Breathtaking one. The game's text lists it with the adjacency lines,
//!   so it is added there and an adjacency card doubles it.
//! - `TRAIT_AMAZON_RAINFOREST_EXTRA_APPEAL`: each Rainforest tile Brazil owns
//!   gives the tiles beside it 2 more Appeal, whoever owns them.
//! - `TRAIT_GREAT_PERSON_REFUND`: Pedro gets 20% of a Great Person's price back.
//!
//! `docs/FIDELITY.md`, "Appeal for Australia and Brazil", has what the logged
//! games showed.

use super::*;

/// `RequiredAppeal` of the Charming and the Breathtaking rows.
const CHARMING: i32 = 2;
const BREATHTAKING: i32 = 4;

/// What one Rainforest tile of Brazil's adds to each tile beside it.
const AMAZON_APPEAL: i32 = 2;

/// What one Floodplains tile of the Ptolemaic Cleopatra's adds to each beside it.
const PTOLEMAIC_APPEAL: i32 = 2;

/// `Amount` of `TRAIT_GREAT_PERSON_REFUND`, as a share of the price.
const PEDRO_REFUND: f64 = 0.2;

impl Game {
    /// What a district of `family` at `at` earns `pid` for the Appeal of its
    /// own tile.
    #[inline]
    pub(super) fn appeal_adjacency(&self, pid: usize, family: Name, at: Pos) -> Option<Yields> {
        if self.players[pid].civ.as_bytes() != b"Australia" {
            return None;
        }
        self.land_down_under(pid, family, at)
    }

    #[cold]
    #[inline(never)]
    fn land_down_under(&self, pid: usize, family: Name, at: Pos) -> Option<Yields> {
        let mut paid = Yields::default();
        let earned = if family == crate::name!("campus") {
            &mut paid.science
        } else if family == crate::name!("commercial_hub") {
            &mut paid.gold
        } else if family == crate::name!("holy_site") {
            &mut paid.faith
        } else if family == crate::name!("theater_square") {
            &mut paid.culture
        } else {
            return None;
        };
        if !self.owns_civ_unique(pid, "Australia") {
            return None;
        }
        let appeal = self.tile_appeal(at);
        *earned = match appeal {
            BREATHTAKING.. => 3.0,
            CHARMING.. => 1.0,
            _ => return None,
        };
        Some(paid)
    }

    /// Appeal the Rainforest on `tile` gives its neighbours over what every
    /// Rainforest does.
    #[inline]
    pub(super) fn amazon_appeal(&self, tile: &crate::world::Tile) -> i32 {
        let Some(owner) = tile.owner_city.and_then(|city| self.cities.owner_of(city)) else {
            return 0;
        };
        if self.owns_civ_unique(owner, "Brazil") {
            AMAZON_APPEAL
        } else {
            0
        }
    }

    /// `CLEOPATRA_FLOODPLAINS_APPEAL` and its two siblings: "Owned Floodplains
    /// tiles grant +1 Appeal to adjacent tiles instead of usual -1" for the
    /// Ptolemaic Cleopatra.
    pub(super) fn ptolemaic_appeal(&self, tile: &crate::world::Tile) -> i32 {
        let owner = tile.owner_city.and_then(|city| self.cities.owner_of(city));
        if owner.is_some_and(|owner| self.led_by_the_ptolemaic_cleopatra(owner)) {
            PTOLEMAIC_APPEAL
        } else {
            0
        }
    }

    pub(super) fn led_by_the_ptolemaic_cleopatra(&self, pid: usize) -> bool {
        self.owns_civ_unique(pid, "Egypt")
            && self
                .observed_leader_types
                .get(&pid)
                .is_some_and(|leader| leader == "LEADER_CLEOPATRA_ALT")
    }

    /// Great Person points `pid` gets back for one that cost `price`, recruited
    /// or patronized.
    pub(super) fn great_person_refund(&self, pid: usize, price: f64) -> f64 {
        if self.owns_civ_unique(pid, "Brazil") {
            price * PEDRO_REFUND
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests;
