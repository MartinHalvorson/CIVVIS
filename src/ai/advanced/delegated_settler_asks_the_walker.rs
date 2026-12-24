//! `delegated-settler-asks-the-walker`: the delegated city governor starts a
//! Settler only from a city the walker's site gate (`settler-site-gate`)
//! would admit one from.
//!
//! **Why (live, 2026-12-12/13).** 166 of the 172 Settlers started at turn 60
//! or later in those two days' games were started by the delegated governor
//! (`BasicAi::pick_item`). Its only site test is `has_practical_settle_site`:
//! any legal tile within eight steps of any of our cities, or anywhere on the
//! map once Shipbuilding is known. It never asks what the walker will refuse
//! when the Settler arrives: a tile inside a rival's Loyalty sphere, a site
//! the exhaustion search cannot price, a seat another Settler already holds.
//! `rapid-city-expansion-2` puts the site gate in front of the strategic
//! scorer's Settlers; the delegated governor's Settlers bypassed it. 29 of
//! the 672 late Settlers were journalled stranded on their own birth tile
//! within two turns, 1,165 Settler-turns in all. Sweden
//! `civvis-t12-20261213T060716Z` (Immortal) journalled "Linköping holds its
//! settler | no site the walker would accept lies within reach" every turn
//! from t90 to t102, and "Västerås: 0 site(s), 0 acceptable". Meanwhile the
//! delegated governor started Settlers in Karlstad (t101) and Västerås
//! (t104). Both were stranded from the turn they stepped out: Västerås's at
//! t109, out 47 turns, and Karlstad's at t110, out 36. 47 late Settlers were
//! still out when their games ended.
//!
//! **What it does.** For each call of `delegated_cities`, each of our cities
//! with an empty queue is lent a cap: the Settler count (alive and queued)
//! below which `settler_site_gate` returns `Ok` for that city, computed from
//! the gate's own inputs and verdict. The governor's ordinary Settler arm
//! and the capital's after-completion Settler start one only while the
//! empire's Settlers are under that city's cap. A city with no cap (one with
//! a full queue, a seat with the gene off or already at its city target, any
//! call outside the delegation) reads only its own gates. Off, nothing
//! changes.

use super::*;

impl AdvancedAi {
    /// Per city of ours with an empty queue, the Settler count below which
    /// the site gate admits one more Settler from it. `None` with the gene
    /// off, for a minor or barbarian seat, and for an empire at its target.
    pub(super) fn delegated_settler_seat_caps(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<BTreeMap<u32, usize>> {
        if !self.delegated_settler_asks_the_walker || self.base.minor || self.base.barb {
            return None;
        }
        let cities = g.player_city_ids(pid);
        // Both Settler arms want room under the city target before they read a
        // cap. Settlers alive only add up while the governor queues, so an
        // empire already at its target starts none and needs no site scan.
        let settlers = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|unit| g.units[unit].kind == "settler")
            .count();
        if (cities.len() + settlers) as f64 >= self.base.w.city_target {
            return None;
        }
        Some(
            cities
                .into_iter()
                .filter(|cid| g.cities[cid].queue.is_empty())
                .map(|cid| (cid, self.settler_site_gate_cap(g, pid, g.cities[&cid].pos)))
                .collect(),
        )
    }

    /// The smallest Settler count at which `settler_site_gate` refuses a
    /// Settler from `from`: every count below it is admitted. The gate admits
    /// while it has a free seat for each Settler that holds no target yet,
    /// so the walk stops at the first refusal.
    pub(super) fn settler_site_gate_cap(&self, g: &Game, pid: usize, from: Pos) -> usize {
        let (sites, claimed, floor) = self.settler_site_gate_inputs(g, pid, from);
        // Every Settler that holds a target already has its seat, so the gate
        // decides only above `claimed.len()`. It cannot admit more Settlers
        // than it has sites for, which bounds the walk.
        let mut cap = claimed.len();
        while cap <= claimed.len() + sites.len()
            && Self::settler_site_gate_verdict(g, &sites, &claimed, cap, floor).is_ok()
        {
            cap += 1;
        }
        cap
    }
}

#[cfg(test)]
mod tests;
