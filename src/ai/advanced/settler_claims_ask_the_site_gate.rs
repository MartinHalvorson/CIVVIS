//! `settler-claims-ask-the-site-gate`: the early city floor's claim and the
//! banked-Settler claim ask the same per-city site gate the production arm
//! already asks before they put a Settler in a queue. A city whose reach holds
//! no free seat the walker would take trains no Settler for either claim.
//!
//! ## What the live runs say (6-player Small, 2026-12-12 to 12-13)
//!
//! - Under `rapid-city-expansion-2` the production arm prices a Settler only
//!   when `settler_site_gate` finds a seat no live Settler holds, worth the
//!   gate's floor, outside every visible rival's sphere. The two claims that
//!   queue Settlers around that arm ask only `has_practical_settle_site`: is
//!   any legal plot reachable at all. A legal plot is not a seat: it may sit
//!   inside a rival's Loyalty, be spoken for by a Settler already walking, or
//!   be worth nothing.
//! - Run civvis-t12-20261213T184159Z (Emperor, Science, lost to a rival's
//!   Science at t199). The empire stood at four cities from t44 to t138
//!   against rivals going from 8 to 34. At t46 the arm journalled
//!   "Majapahit holds its settler | 1 free seat(s) for 1 settler(s) still
//!   without one; a new settler would have nowhere to go", and over t48 to t50
//!   the floor (`no-city-limit`: a floor of 10) started Settlers in Makassar
//!   and Badung anyway. The three Settlers built at t51, t66 and t69 lived 72
//!   to 103 turns each: their near sites were refused for native Loyalty
//!   pressure, the last-resort tiers walked them to fog that proved to be
//!   water (39 such drops in the run) and to sites worth −36.6 and −84.5, and
//!   they founded at t138, t154 and t159 across the map. At t156 the
//!   holdable-land claim read "Surabaya: 0 site(s), 0 acceptable, 0
//!   holdable", and at t161 "Majapahit takes its banked Settler back | 45
//!   production is already in it and the empire is still 2 short of its 10
//!   cities": the last three Settlers (t161 to t163) never founded.
//! - Across 146 recent runs, Settlers alive 30 turns or more were a tenth of
//!   all Settlers but held a third to over half of all Settler-turns, in wins
//!   and losses alike (Deity losses: 19 of 132 Settlers, 1,188 of 2,112
//!   Settler-turns).
//!
//! ## What the gene does
//!
//! Both claims, for each city they would queue in, ask
//! `settler_site_gate(g, pid, city, settlers)` with the Settlers already alive
//! or at the head of a queue. On a hold (no site, every seat claimed, or the
//! best free seat under the gate's floor) the city is passed over and the
//! hold is journalled as "{city} trains no {claim} Settler". The early floor's
//! `score-seat-expands-hard` and `no-city-limit` variants run through the same
//! claim and are gated the same way. Nothing else changes: the production arm,
//! the walker and the holdable-land claim keep their own checks. Exact no-op
//! with the gene off.
use super::*;

impl AdvancedAi {
    /// Whether the site gate holds a Settler claim in `cid`. `settlers` counts
    /// the Settlers alive and at the head of a queue, as the production arm's
    /// `counts.settlers` does. False with the gene off; on a hold the reason is
    /// journalled under `claim`.
    pub(super) fn settler_claim_gate_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        settlers: usize,
        claim: &str,
    ) -> bool {
        if !self.settler_claims_ask_the_site_gate {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        match self.settler_site_gate(g, pid, city.pos, settlers) {
            Ok(_) => false,
            Err(hold) => {
                think!(self.journal(), Expansion, Detail,
                       "{} trains no {claim} Settler", city.name;
                       "settler-claims-ask-the-site-gate: {}; {settlers} Settler(s) alive or \
                        queued", hold.describe());
                true
            }
        }
    }
}

#[cfg(test)]
mod tests;
