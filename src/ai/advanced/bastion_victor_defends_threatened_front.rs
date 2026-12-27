//! `bastion-victor-defends-threatened-front`: when any city is actively
//! threatened on any victory lane, appoint Victor directly into that front
//! city (3-turn establishment, +5 CS + +4 Loyalty), reassign Victor whenever a
//! different city becomes the threatened front, and prioritize Garrison
//! Commander (+5 CS) and Embrasure (+1 extra City Ranged Strike per turn).
//!
//! Why:
//! - On Expansion, Science, Culture, Religion, and Diplomacy lanes,
//!   `governor_priority` ranks Victor 5th or 6th behind peaceful economy
//!   governors even while an enemy army is besieging a border city, and never
//!   reassigns Victor when the front shifts.
//! - Live/sim forensics show seats losing Science races lose ~5.6 cities to
//!   rival invasions versus 2.7 in wins; Victor + Embrasure doubles walled city
//!   ranged fire and establishes in 3 turns instead of 5.
//!
//! Opt-in (`bastion_victor_defends_threatened_front = false`), gated on
//! `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Emergency Victor appointment, front reassignment, and defensive
    /// promotion pass when `plan.threatened_city` is under siege/threat.
    /// Exact no-op when the gene is off or `!self.plays_planning_rules()`.
    pub(super) fn defend_front_with_victor(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.bastion_victor_defends_threatened_front || !self.plays_planning_rules() {
            return;
        }
        let Some(threatened) = plan.threatened_city else {
            return;
        };
        if !g
            .cities
            .get(&threatened)
            .is_some_and(|city| city.owner == pid)
        {
            return;
        }
        if !g.at_war_with_a_major(pid) && plan.strategy != GrandStrategy::Recovery {
            return;
        }

        let victor = crate::name!("victor");
        let existing = g.players[pid].governor_roster.get(victor).cloned();

        if let Some(state) = existing {
            // Reassign Victor to the currently threatened city if seated elsewhere
            // and not neutralized.
            if state.city != Some(threatened) && state.disabled_until <= g.turn {
                let _ = g.apply(
                    pid,
                    &Action::ReassignGovernor {
                        governor: victor,
                        city: threatened,
                    },
                );
            }
        } else if g.governor_titles_available(pid) > 0 {
            let _ = g.apply(
                pid,
                &Action::AppointGovernor {
                    governor: victor,
                    city: threatened,
                },
            );
        }

        // While the front stays threatened and titles are free, promote Victor
        // along the defensive wall-fire path: Garrison Commander (+5 CS) ->
        // Embrasure (+1 extra City Ranged Strike/turn) -> Defense Logistics.
        while g.governor_titles_available(pid) > 0
            && g.players[pid].governor_roster.contains_key(victor)
        {
            let available = g.available_governor_promotions(pid, "victor");
            let next_promo = ["garrison_commander", "embrasure", "defense_logistics"]
                .iter()
                .find(|&&promo| available.iter().any(|cand| cand == promo));
            let Some(&promo) = next_promo else {
                break;
            };
            if g.apply(
                pid,
                &Action::PromoteGovernor {
                    governor: victor,
                    promotion: Name::new(promo),
                },
            )
            .is_err()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
