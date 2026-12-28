//! The regular policy review runs before production. At the last free
//! opportunity, check the builds the cities actually chose. Keep the deck
//! unless a Settler or land combat unit can finish at least one turn sooner.
//! We need only our own queues, yields and legal offers.

use super::*;

// Charge Urban Planning for every city for four turns, even if the current
// build finishes earlier. Never credit output past the end of a unit.
const HORIZON: f64 = 4.0;

fn target(g: &Game, cid: u32) -> bool {
    let Some(item @ Item::Unit { unit }) = g.cities[&cid].queue.first() else {
        return false;
    };
    if g.host_production_turns(cid, item)
        .is_some_and(|t| !t.is_finite() || t <= 1.0)
    {
        return false;
    }
    let spec = &g.rules.units[unit];
    unit == "settler"
        || (spec.class == "military"
            && spec.promotion_class != "recon"
            && matches!(spec.domain.as_deref(), None | Some("land")))
}

fn multiplier(g: &Game, pid: usize, cid: u32) -> f64 {
    g.item_prod_mult(pid, cid, g.cities[&cid].queue.first())
}

fn gain(g: &Game, after: &Game, pid: usize, cities: &[u32], targets: &[u32]) -> Option<f64> {
    let mut net = 0.0;
    let mut sooner = false;
    for &cid in cities {
        let before_mult = multiplier(g, pid, cid);
        let after_mult = multiplier(after, pid, cid);
        // Even a one-turn Builder, ship, wonder or wall keeps its bonus.
        if after_mult < before_mult {
            return None;
        }
        let production = g.city_yields(cid).production;
        let new_production = after.city_yields(cid).production;
        net -= HORIZON * (production - new_production).max(0.0) * after_mult.max(1.0);
        if after_mult <= before_mult || !targets.contains(&cid) {
            continue;
        }
        let item = &g.cities[&cid].queue[0];
        let left = g.item_remaining_cost_for_city(pid, cid, item);
        let old_rate = production * before_mult;
        let new_rate = new_production * after_mult;
        if old_rate <= 0.0 || new_rate <= old_rate || left <= old_rate {
            continue;
        }
        sooner |= (left / new_rate).ceil() < (left / old_rate).ceil();
        // Count only through the last turn before the old completion.
        let turns = HORIZON.min((left / old_rate).ceil() - 1.0);
        net += left.min(turns * production * after_mult) - turns * old_rate;
    }
    (sooner && net > 0.0).then_some(net)
}

impl AdvancedAi {
    pub(super) fn review_queue_production_cards(&self, g: &mut Game, pid: usize) {
        if !self.queue_production_cards
            || g.current != pid
            || g.winner.is_some()
            || g.players[pid].pending_government.is_some()
            || g.players[pid].government.is_none()
            || g.in_anarchy(pid)
            || g.policy_deck_closed(pid)
            || g.has_open_policy_slot(pid)
        {
            return;
        }
        if (!g.host_observed.is_empty() || !g.host_policy_choices.is_empty())
            && (g.host_policy_change_window(pid) != Some(true)
                || !g.host_policy_choices.contains_key(&pid))
        {
            return;
        }
        let cities = g.player_city_ids(pid);
        let targets: Vec<_> = cities
            .iter()
            .copied()
            .filter(|&cid| target(g, cid))
            .collect();
        if targets.is_empty() {
            return;
        }
        // As in deck_queue, skip cards whose effects no target reads.
        let reads = {
            let trace = g.trace_policy_reads(pid);
            for &cid in &targets {
                multiplier(g, pid, cid);
            }
            trace.finish()
        };
        let mut best = None;
        for card in g.available_queue_cards(pid) {
            if reads.card_is_inert(&g.rules, card) {
                continue;
            }
            for &old in g.players[pid].policies.iter() {
                // A Classical Republic can use its wildcard for Agoge even
                // if it currently holds a third economic card. Let SlotPolicy
                // check the whole deck, including any wildcard it needs.
                if !g.is_queue_card(old) && old != "urban_planning" {
                    continue;
                }
                let mut trial = g.speculative_clone();
                if trial
                    .apply(pid, &Action::UnslotPolicy { policy: old })
                    .is_err()
                    || trial
                        .apply(pid, &Action::SlotPolicy { policy: card })
                        .is_err()
                {
                    continue;
                }
                if let Some(net) = gain(g, &trial, pid, &cities, &targets) {
                    if best.is_none_or(|(score, _, _)| net > score) {
                        best = Some((net, old, card));
                    }
                }
            }
        }
        let Some((net, old, card)) = best else { return };
        if g.apply(pid, &Action::UnslotPolicy { policy: old }).is_ok()
            && g.apply(pid, &Action::SlotPolicy { policy: card }).is_ok()
        {
            think!(self.journal(), Policies, Decision, "Slotting {} for {}", plain(&card), plain(&old);
                   "Current queues save a turn and gain {net:.1} Production over four turns.");
        }
    }
}

#[cfg(test)]
mod tests;
