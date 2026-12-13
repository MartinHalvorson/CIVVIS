//! `barbarian-front-keeps-the-settlers`: at peace with every major, the
//! `no-city-limit` front rule keeps only the threatened city's own queue,
//! not every city within `NO_CITY_LIMIT_FRONT_TILES` of it.
//!
//! **The finding (live 2026-12-11/12).**
//! - The holdable-land claim passes over a city within six tiles of the
//!   plan's threatened city ("at the threatened city"). The rule was written
//!   for a war front, and in a compact empire six tiles is nearly every city.
//! - Across 97 live runs, at peace with every major, the claim declined on
//!   1,530 turns. The front rule passed over cities on 266 of them, in 66
//!   games, and on 130 it passed over every city but at most one, so a single
//!   barbarian raider near one city stopped the whole empire's expansion.
//! - Live Science civvis-t12-20261212T200228Z met no major until turn 100.
//!   Barbarian boards (Defend Aachen, Berlin, Ulm, Cologne) set the threatened
//!   city from turn 60, and the claim read "4 cities and 0 walking against
//!   10; cities passed over: 3 at the threatened city" turn after turn. The
//!   empire held 4 cities from turn 51 to 81 and 5 at turn 100. It reached
//!   turn 188 with 42 technologies against Korea's 76.
//!
//! **What the gene does (on).** While we are at war with no major
//! (`at_war_with_a_major`), a city near the threatened one is not passed
//! over for that alone. Each city still answers the claim's own tests: a
//! raider in its ring, a recent attack, the war at its gates, its population
//! and its queue. The threatened city itself still keeps its queue, and at
//! war with a major the whole front waits as before.
//!
//! Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// Whether the `no-city-limit` front rule keeps `cid`'s queue from a
    /// Settler: `cid` is the plan's threatened city or within
    /// `NO_CITY_LIMIT_FRONT_TILES` of it. With
    /// `barbarian-front-keeps-the-settlers` on and no war with a major, only
    /// the threatened city itself.
    pub(super) fn no_city_limit_front_holds(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
    ) -> bool {
        if Self::no_city_limit_city_is_clear(g, plan, cid) {
            return false;
        }
        if !self.barbarian_front_keeps_the_settlers || Self::at_war_with_a_major(g, pid) {
            return true;
        }
        plan.threatened_city == Some(cid)
    }
}

#[cfg(test)]
mod tests;
