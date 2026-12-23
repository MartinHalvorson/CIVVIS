//! `statue-routes-start-early`: idle Traders start their routes from the city
//! that will build the Statue of Liberty before the build begins, as well as
//! during it. It extends `statue-city-starts-the-routes` and does nothing
//! without it.
//!
//! **Why.** That gene took the Statue's city from 18 to 23 Production and won
//! 499 of 800 paired Deity maps against 441. A Trader joins only when its old
//! route ends, and routes outlast the build. In the 116 live six-player games
//! that started the Statue (2026-12-12 to 12-23, every victory on):
//!
//! - the seat ran 5 routes as the build began, and 1 started in its city;
//! - a route lasted a median 23 turns, the build 16;
//! - 4 routes had started in the 20 turns before it, all from other cities.
//!   Each would have paid the build its Production until it ended.
//!
//! The city is known by then. In 242 simulated wins the Statue's Harbor stood
//! at a median turn 102 and Civil Engineering came at 117.
//!
//! **What it does.** While Civil Engineering is at most
//! [`EARLY_ROUTES_STANDARD_TURNS`] of our Culture away, the Statue is open and
//! this seat reaches for it, the city that will build it counts as the
//! wonder's city for the routes: of our cities with a Harbor that leaves the
//! Statue a site, the one with the most Production. The premium, the transfer
//! and the native order are `statue-city-starts-the-routes`' own. A city that
//! already builds a wonder for points comes first, and once Civil Engineering
//! is adopted only the queue decides. Off, nothing changes.

use super::*;

/// How near Civil Engineering must be, in standard turns (20 on Online). A
/// route started sooner ends before the build begins.
pub(super) const EARLY_ROUTES_STANDARD_TURNS: u32 = 40;

impl AdvancedAi {
    /// The city of ours that will build the Statue of Liberty and the wonder on
    /// its site, while Civil Engineering is near and not yet adopted. `None`
    /// with the gene off.
    pub(super) fn statue_city_to_be(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        let civic = crate::name!("civil_engineering");
        if !self.statue_routes_start_early
            || g.players[pid].civics.contains(&civic)
            || !self.statue_harbor_seat(g)
            || !self.diplo_wonder_claim_on(g)
            || !Self::statue_still_open(g)
        {
            return None;
        }
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let ours = g.player_city_ids(pid);
        let builds_one = |cid: &u32| {
            g.cities[cid]
                .queue
                .first()
                .is_some_and(|item| super::diplo_wonder_claim::diplomatic_points(g, item) > 0.0)
        };
        if ours.iter().any(builds_one) {
            return None;
        }
        let culture: f64 = ours.iter().map(|cid| g.city_yields(*cid).culture).sum();
        let near = culture * f64::from(g.standard_duration(EARLY_ROUTES_STANDARD_TURNS));
        if Self::government_route_cost(g, pid, civic) > near {
            return None;
        }
        ours.into_iter()
            .filter_map(|cid| {
                let site = Self::statue_site_beside_the_harbor(g, &g.cities[&cid])?;
                Some((g.city_yields(cid).production, cid, site))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid, pos)| {
                let wonder = crate::name!("statue_of_liberty");
                (cid, Item::Wonder { wonder, pos })
            })
    }
}

#[cfg(test)]
mod tests;
