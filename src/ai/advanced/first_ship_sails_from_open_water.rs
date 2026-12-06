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
//! Among the cities the claim would build in (in time and inside the
//! closers' window), and again among those where it would buy, the cities
//! with open water ([`BasicAi::city_has_open_water`]: a coast or ocean
//! neighbour, or a Harbor on one) come first. When none of them can deliver
//! the ship, the claim goes ahead exactly as before, so the gene never costs
//! the Moment. Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// `first-ship-sails-from-open-water`: keep only the candidates whose
    /// city has open water when any has; all of them otherwise. Off, the
    /// candidates as given.
    pub(super) fn first_ship_open_water_first<T>(
        &self,
        g: &Game,
        candidates: Vec<T>,
        city: impl Fn(&T) -> u32,
    ) -> Vec<T> {
        if !self.first_ship_sails_from_open_water
            || !candidates
                .iter()
                .any(|candidate| BasicAi::city_has_open_water(g, city(candidate)))
        {
            return candidates;
        }
        candidates
            .into_iter()
            .filter(|candidate| BasicAi::city_has_open_water(g, city(candidate)))
            .collect()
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
