//! `settler-trains-for-a-site-it-takes` (opt-in): the early city floor
//! (`early-settler-floor`) trains its Settler only in a city with a site in
//! reach that the walker's own Loyalty forecast passes.
//!
//! **Why (live Emperor to Deity Science seats, 2026-12-13/14).** The floor
//! asks only `has_practical_settle_site`, a search for any legal plot that
//! does not price Loyalty. The walker it trains asks the Loyalty forecast
//! before it walks (`settle_site_loyalty_verdict` on a Science seat), and on a
//! board the rivals have closed it refuses every site and stands stranded.
//! - `civvis-t12-20261213T184159Z` (Emperor, Science): the floor queued
//!   Settlers in Surabaya at t44, Majapahit at t46, Makassar at t48 and Badung
//!   at t49, "against a floor of 10 before turn 60". From t51 the walkers
//!   refused the sites ahead ("the native nearby-city pressure would leave the
//!   city losing 23.0 Loyalty a turn and revolting in about 5 turns"). Three
//!   Settlers stood out from t69 to t138, and the seat lost.
//! - `civvis-t12-20261214T003757Z` (Deity, Science): the walker refused three
//!   sites at t38 (losing 11 and 22 Loyalty a turn), then the floor queued
//!   Settlers at t44, t49 and t51. Two stood stranded from t67 to t102 ("no
//!   legal site is reachable") and one was lost at t102. The seat held 3
//!   cities and 25 technologies at t111 against 40 and 43.
//!
//! Across 65 Emperor-and-above live runs of those days, 18 had ten or more
//! turns with a stranded Settler. Two checks already exist:
//! `settler-brake-counts-the-wanderer-2` (armed) closes the pipeline once a
//! walker has been found stranded (1 of 907 Settler starts came during
//! stranding), and `holdable-land-keeps-settling` asks the walker's forecast
//! of its seat (`holdable_land_loyalty_refuses`). The floor, which started
//! most of these Settlers, asked neither, so it trained them before the first
//! walker learned the land was closed.
//!
//! **What it does.** For each city the floor would let train its Settler, the
//! gene ranks that city's settle sites within [`FLOOR_SITE_RADIUS`] tiles the
//! way the agent settles (`settle_sites`). It sets aside a site beside an
//! unresolved rival border (`exhaustion_site_unpriceable`) and asks the
//! walker's own Loyalty forecast (`holdable_land_loyalty_refuses`, the
//! question `settling.rs` asks before the walk) of the best
//! [`FLOOR_SITES_PRICED`] of them. A city where at least one site was priced
//! and every priced site is refused trains no floor Settler; another city with
//! a passing site still may. When no city qualifies the journal says why.
//!
//! A city with no ranked site at all is left to the existing checks. Seats
//! whose walker prices no Loyalty (no Science lane, no rate alarm, no frontier
//! guard) are never refused. Settlers already queued or walking are untouched.
//! The forecast reads only the board a human in the seat could see. Off,
//! nothing is read.

use super::*;

/// How far from the training city the floor looks for the walker's site: the
/// radius `holdable-land-keeps-settling` ranks its seats over.
pub(super) const FLOOR_SITE_RADIUS: i32 = 11;

/// How many of the city's best ranked sites are priced. The walker itself
/// asks its forecast of a few sites (three preferred, then one local) before
/// it falls back on the exhaustion search, so six is a generous reading of
/// "the land it would walk to".
pub(super) const FLOOR_SITES_PRICED: usize = 6;

/// What the gene found when every priced site was refused: how many were
/// priced, and the best one with its refusal.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FloorSiteRefusal {
    pub(super) priced: usize,
    pub(super) best: Pos,
    pub(super) why: String,
}

impl FloorSiteRefusal {
    pub(super) fn describe(&self) -> String {
        format!(
            "the walker would refuse all {} of its best sites within {FLOOR_SITE_RADIUS} tiles; \
             the best, {:?}: {}",
            self.priced, self.best, self.why
        )
    }
}

impl AdvancedAi {
    /// `Some` when the gene is on and the floor's Settler from `cid` would
    /// find no site its walker takes. `None` with the gene off, when a priced
    /// site passes, and when the city ranks no site at all.
    pub(super) fn floor_settler_lacks_a_site(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<FloorSiteRefusal> {
        if !self.settler_trains_for_a_site_it_takes {
            return None;
        }
        let from = g.cities.get(&cid)?.pos;
        let sites: Vec<Pos> = self
            .settle_sites(g, pid, from, FLOOR_SITE_RADIUS)
            .into_iter()
            .map(|(site, _)| site)
            .filter(|site| !g.blocked_city_sites.contains(site))
            .collect();
        Self::every_priced_site_refused(&sites, FLOOR_SITES_PRICED, |site| {
            self.floor_walker_refusal(g, pid, site)
        })
    }

    /// Why the walker would refuse `site`: a rival border that may hide the
    /// city pressing it, or its own Loyalty forecast. The same two questions
    /// `holdable-land-keeps-settling` asks of its seat.
    fn floor_walker_refusal(&self, g: &Game, pid: usize, site: Pos) -> Option<String> {
        if let Some(why) = self.exhaustion_site_unpriceable(g, pid, site) {
            return Some(why.to_string());
        }
        self.holdable_land_loyalty_refuses(g, pid, site)
            .then(|| "the walker's Loyalty forecast refuses it".to_string())
    }

    /// The first `priced` of `sites`, best first: `None` as soon as one is
    /// not refused, and for an empty list; otherwise how many were priced and
    /// the best one's refusal.
    pub(super) fn every_priced_site_refused(
        sites: &[Pos],
        priced: usize,
        mut refuses: impl FnMut(Pos) -> Option<String>,
    ) -> Option<FloorSiteRefusal> {
        let mut first: Option<(Pos, String)> = None;
        let mut count = 0;
        for &site in sites.iter().take(priced) {
            let why = refuses(site)?;
            count += 1;
            first.get_or_insert((site, why));
        }
        first.map(|(best, why)| FloorSiteRefusal {
            priced: count,
            best,
            why,
        })
    }
}

#[cfg(test)]
mod tests;
