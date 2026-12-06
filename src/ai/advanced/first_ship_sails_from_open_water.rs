//! `first-ship-sails-from-open-water` (opt-in): the first ship
//! `first-ship-closes-the-dark-age` builds or buys comes from a city with
//! open water whenever one can deliver it, not from a city whose only water
//! is a lake.
//!
//! ## Why (live T11/T12 Lv 8 Deity games, 2026-12-05 00:00Z to 2026-12-06 14:00Z)
//!
//! The age closer picks the city that finishes the cheapest ship fastest, and
//! a city beside a lake can build a Galley. In 50 games the claim fired 108
//! times: 30 claims in 13 games went to a city whose only water was a lake.
//! In 8 of those 13 games the seat held a city on open water at the same
//! moment (`civvis-t11-20261205T205800Z`: Nekhen's lake while ỉwnw and
//! Memphis stood on the coast; `civvis-t11-20261206T070053Z`: St. Petersburg
//! while Yaroslavl and Tver did). Every lake hull we replayed came from this
//! claim. A ship on a lake never leaves it (26 lake-trapped hulls in 10 of 190
//! games), so it explores nothing, meets nobody and still draws its Gold
//! upkeep for the rest of the game, as the base AI's own lake measurement in
//! `BasicAi::city_has_open_water` describes. The Historic Moment is the same
//! wherever the ship is built.
//!
//! ## What the gene does
//!
//! Among the cities the claim would build in (in time; the closers' window
//! then applies to the city chosen), and again among those where it would
//! buy, the best city with open water ([`BasicAi::city_has_open_water`]: a
//! coast or ocean neighbour, or a Harbor on one) is tried first. When there
//! is none, or the host refuses it (journalled), the original pick follows
//! exactly as before, so the gene never costs the Moment. Off, nothing
//! changes.

use super::*;

impl AdvancedAi {
    /// `first-ship-sails-from-open-water`: the best of `candidates` (by
    /// `order`) whose city has open water, when it is not the `original`
    /// pick already. `None` with the gene off, with no candidate on open
    /// water, or when the original pick is that city.
    pub(super) fn first_ship_port<T: Clone>(
        &self,
        g: &Game,
        candidates: &[T],
        original: Option<u32>,
        city: impl Fn(&T) -> u32,
        order: impl Fn(&T, &T) -> std::cmp::Ordering,
    ) -> Option<T> {
        if !self.first_ship_sails_from_open_water {
            return None;
        }
        candidates
            .iter()
            .filter(|candidate| BasicAi::city_has_open_water(g, city(candidate)))
            .min_by(|a, b| order(a, b))
            .filter(|port| Some(city(port)) != original)
            .cloned()
    }

    /// Journal the port's refusal: the claim then falls back to the original
    /// pick.
    pub(super) fn journal_first_ship_port_refused(&self, g: &Game, city: u32, why: &str) {
        think!(self.journal(), Military, Detail,
            "{} cannot take the first ship", g.cities[&city].name;
            "first-ship-sails-from-open-water: {why}; the original pick follows");
    }

    /// Journal a pick the gene moved off a lake: `chosen` instead of the
    /// `lake` city the claim would otherwise have used.
    pub(super) fn journal_first_ship_off_the_lake(&self, g: &Game, chosen: u32, lake: Option<u32>) {
        let Some(lake) = lake.filter(|lake| *lake != chosen) else {
            return;
        };
        think!(self.journal(), Military, Detail,
            "{} takes the first ship from {}", g.cities[&chosen].name, g.cities[&lake].name;
            "first-ship-sails-from-open-water: {}'s only water is a lake; {} has open water",
            g.cities[&lake].name, g.cities[&chosen].name);
    }
}
