//! The native trade quote is the amount *with the observed deck*. It
//! stays fixed through a governor's what-if. Check the marginal income of
//! the routes once the strategic plan has finished arranging the seats.

use super::*;
use crate::rules::Yields;

/// Only direct economic income can be compared this way. In particular,
/// the value of a Builder charge, a production window, a Great Person
/// point, housing or an Amenity is not in these six numbers.
fn direct_income(card: Name) -> bool {
    matches!(
        card.as_str(),
        "natural_philosophy"
            | "rationalism"
            | "aesthetics"
            | "grand_opera"
            | "town_charters"
            | "free_market"
            | "naval_infrastructure"
            | "economic_union"
            | "scripture"
            | "simultaneum"
    )
}

fn income(g: &Game, cities: &[u32]) -> Yields {
    let _memo = g.query_memo();
    let mut total = Yields::default();
    for &id in cities {
        total.add(g.city_yields(id));
    }
    total
}

fn dominates(gain: Yields) -> bool {
    let amounts = [
        gain.food,
        gain.production,
        gain.gold,
        gain.science,
        gain.culture,
        gain.faith,
    ];
    amounts.iter().all(|v| *v >= -1e-6) && amounts.iter().any(|v| *v >= 1.0 - 1e-6)
}

impl AdvancedAi {
    /// One same-slot improvement at a free change. Keep the strategic
    /// choice whenever the routes would cost even one of the six yields.
    pub(super) fn compare_route_income(&self, g: &mut Game, pid: usize) {
        if g.host_policy_change_window(pid) != Some(true)
            || g.observed_route_yields.is_empty()
            || g.players[pid].pending_government.is_some()
            || g.in_anarchy(pid)
        {
            return;
        }
        let Some(menu) = g.host_policy_choices.get(&pid) else {
            return;
        };
        let held = &g.players[pid].policies;
        let donors: Vec<_> = held
            .iter()
            .copied()
            .filter(|&card| direct_income(card) && g.rules.policies[card].slot == "economic")
            .collect();
        if donors.is_empty() {
            return;
        }
        let offers: Vec<_> = g
            .available_policies(pid)
            .into_iter()
            .filter(|&card| {
                matches!(
                    card.as_str(),
                    "caravansaries"
                        | "trade_confederation"
                        | "triangular_trade"
                        | "market_economy"
                        | "ecommerce"
                ) && menu.contains(&card)
                    && !held.contains(&card)
                    && g.rules.policies[card].slot == "economic"
            })
            .collect();
        if offers.is_empty() {
            return;
        }

        let cities = g.player_city_ids(pid);
        let mut probe = g.speculative_clone();
        // A route the planner has just ordered is still only a proposal.
        probe
            .routes
            .retain(|r| g.observed_route_yields.contains_key(&(r.origin, r.dest)));
        if !probe.routes.iter().any(|r| r.owner == pid) {
            return;
        }
        // As in the Campus review, give the incumbent the benefit of
        // fully powered buildings when deliveries are missing on a mirror.
        for &cid in &cities {
            let demand = g.city_power_demand(&g.cities[&cid]);
            if demand > 0.0 {
                probe.players[pid].city_power.insert(cid, demand);
            }
        }
        // Model BOTH decks on the same route base. Only the difference
        // matters. The actual host quote still pays the live city, even
        // when the destination or its districts are partly hidden.
        probe.observed_route_yields = Default::default();
        probe.board_written();
        let current = income(&probe, &cities);
        let w = &self.base.w;
        let mut best = None;
        let mut best_score = 0.0;
        for old in donors {
            probe.players[pid].policies.remove(&old);
            for &new in &offers {
                let mut gain = probe.with_toggled_policy(pid, new, false, |p| income(p, &cities));
                gain.add_scaled(current, -1.0);
                if !dominates(gain) {
                    continue;
                }
                let score = w.pol_food * gain.food
                    + w.pol_production * gain.production
                    + w.pol_gold * gain.gold
                    + w.pol_faith * gain.faith
                    + w.pol_science * gain.science
                    + w.pol_culture * gain.culture;
                if score > best_score {
                    best_score = score;
                    best = Some((old, new, gain));
                }
            }
            probe.players[pid].policies.insert(old);
        }
        let Some((old, new, gain)) = best else {
            return;
        };
        let remove = Action::UnslotPolicy { policy: old };
        let slot = Action::SlotPolicy { policy: new };
        if probe.apply(pid, &remove).is_err()
            || probe.apply(pid, &slot).is_err()
            || g.apply(pid, &remove).is_err()
            || g.apply(pid, &slot).is_err()
        {
            return;
        }
        think!(self.journal(), Policies, Decision,
               "Slotted {} over {} for the current routes", plain(&new), plain(&old);
               "At a free change, modeled gain per turn {:+.1} Science, {:+.1} Culture, {:+.1} Gold, {:+.1} Faith, {:+.1} Production, {:+.1} Food",
               gain.science,gain.culture,gain.gold,gain.faith,gain.production,gain.food);
    }
}

#[cfg(test)]
mod tests;
