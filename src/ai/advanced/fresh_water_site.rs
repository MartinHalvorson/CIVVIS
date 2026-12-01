//! Price fresh water in both settlement rankings.
//!
//! The housing term `(housing - 2) * 4` pays fresh water +12 and coast +4.
//! With the `coastal-city-sites` base of +6, that puts fresh water only 2
//! points ahead of coast-only land on sites worth 100-150.
//!
//! Live Deity games, 11-05, non-capital cities at least 30 turns old at t100:
//!
//! | water | housing | n | pop | within one of housing |
//! |---|---:|---:|---:|---:|
//! | dry | 2 | 23 | 5.7 | 91% |
//! | coast | 3 | 67 | 6.1 | 66% |
//! | fresh | 5 | 64 | 6.8 | 25% |
//!
//! An Aqueduct is not buildable in 55-67% of capped cities at any stage, so a
//! capped seat tends to stay capped. Of 239 dry or coast-only cities founded
//! across 79 live games, 67 had a legal fresh-water plot within two tiles at
//! founding (42 within one): the seat was a choice, not the map's.
//!
//! The default adds four points to fresh water, enough to decide close calls
//! without crowding out substantially better sites. The existing opt-in
//! `fresh-water-prices-the-site` keeps its original twelve-point total.

use super::AdvancedAi;
use crate::game::Game;
use crate::Pos;

const DEFAULT_FRESH_WATER_SITE_BONUS: f64 = 4.0;
const TREATMENT_FRESH_WATER_SITE_BONUS: f64 = 12.0;

impl AdvancedAi {
    /// Extra credit beyond the base housing or prefilter water term.
    pub(super) fn fresh_water_site_bonus(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        if !g.city_site_water(pid, pos).0 {
            0.0
        } else if self.fresh_water_prices_the_site {
            TREATMENT_FRESH_WATER_SITE_BONUS
        } else {
            DEFAULT_FRESH_WATER_SITE_BONUS
        }
    }
}

#[cfg(test)]
mod tests;
