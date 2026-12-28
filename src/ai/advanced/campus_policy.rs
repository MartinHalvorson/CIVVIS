//! The strategic deck may want both Campus multipliers and have room
//! for one. A city qualifying for Rationalism can still pay much less
//! than doubling the standing Campuses' adjacency. Price the two cards
//! on the observed board and protect the rest of the finished deck.

use super::*;

pub(super) struct CampusReview {
    government: String,
    card: Name,
    gain: f64,
}

impl AdvancedAi {
    pub(super) fn host_campus_review(&self, g: &Game, pid: usize) -> Option<CampusReview> {
        if g.host_policy_change_window(pid) != Some(true)
            || g.players[pid].pending_government.is_some()
            || self.active_victory_target(g).is_none()
            || g.in_anarchy(pid)
        {
            return None;
        }
        let menu = g.host_policy_choices.get(&pid)?;
        let government = g.players[pid].government.clone()?;
        let buildings = crate::name!("rationalism");
        let empirical = crate::name!("empirical_method");
        let adjacency = crate::name!("natural_philosophy");
        let industry = crate::name!("five_year_plan");
        let offered = |card| menu.contains(&card) || g.players[pid].policies.contains(&card);
        if !offered(buildings) {
            return None;
        }
        let card = [industry, empirical, adjacency]
            .into_iter()
            .find(|&p| offered(p))?;
        let mut trial = g.speculative_clone();
        let cities = g.player_city_ids(pid);
        // Fresh mirrors can miss fuel deliveries to Research Labs. Give
        // Rationalism the benefit of fully powered buildings in both
        // estimates. A missed delivery should never cost it the slot.
        for &cid in &cities {
            let demand = g.city_power_demand(&g.cities[&cid]);
            if demand > 0.0 {
                trial.players[pid].city_power.insert(cid, demand);
            }
        }
        // Hold the same other cards, specialists and buildings constant.
        // Only this private valuation can ignore slot counts. The actual
        // proposal below has to pass both game actions.
        let mut science = |policy| {
            let cards = &mut trial.players[pid].policies;
            for p in [industry, empirical, adjacency, buildings] {
                cards.remove(&p);
            }
            cards.insert(policy);
            trial.board_written();
            let _memo = trial.query_memo();
            cities
                .iter()
                .map(|cid| trial.city_yields(*cid).science)
                .sum::<f64>()
        };
        let gain = science(card) - science(buildings);
        // Keep the strategic choice on close calls. In 206 qualifying
        // same-turn city readings, estimating Rationalism from building
        // and power yields missed by one Science at the 90th percentile.
        (gain.is_finite() && gain > 1.0 + 1e-6).then_some(CampusReview {
            government,
            card,
            gain,
        })
    }

    pub(super) fn finish_host_campus_review(&self, g: &mut Game, pid: usize, review: CampusReview) {
        let CampusReview {
            government,
            card,
            gain,
        } = review;
        let player = &g.players[pid];
        if player.government.as_ref() != Some(&government)
            || player.pending_government.is_some()
            || g.in_anarchy(pid)
            || g.host_policy_change_window(pid) != Some(true)
        {
            return;
        }
        let Some(menu) = g.host_policy_choices.get(&pid) else {
            return;
        };
        let slots = g.gov_slots(pid);
        let capacity = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
        let cards = &player.policies;
        let buildings = crate::name!("rationalism");
        let empirical = crate::name!("empirical_method");
        let adjacency = crate::name!("natural_philosophy");
        let industry = crate::name!("five_year_plan");
        // Keep both when possible. Five-Year Plan also funds Production.
        if cards.len() as i64 != capacity
            || !cards.contains(&buildings)
            || cards.contains(&empirical)
            || cards.contains(&adjacency)
            || cards.contains(&industry)
            || !menu.contains(&card)
        {
            return;
        }
        let remove = Action::UnslotPolicy { policy: buildings };
        let slot = Action::SlotPolicy { policy: card };
        let mut trial = g.speculative_clone();
        if trial.apply(pid, &remove).is_err() || trial.apply(pid, &slot).is_err() {
            return;
        }
        if g.apply(pid, &remove).is_ok() && g.apply(pid, &slot).is_ok() {
            think!(self.journal(), Policies, Decision, "Slotting {} for {}", plain(&card), plain(&buildings);
                   "With full power, the standing Campuses project {gain:.1} more Science per turn in the same slot.");
        }
    }
}

#[cfg(test)]
mod tests;
