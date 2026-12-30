//! `religion-seat-slots-the-orders`: a Religion-target founder with an Apostle
//! can put Religious Orders into a slot held by a lower-ranked Economic card.
//!
//! Native Russia civvis-20261110T001935Z unlocked Reformed Church at t84,
//! with three Apostles and Religious Orders on the observed menu, but the
//! card stayed out until t103. Scripture and Urban Planning were wanted too,
//! so their membership in the portfolio protected them regardless of rank.
//! This opt-in lets the existing ordering resolve that specific conflict.
//! Earlier timed and emergency cards keep their rank; the existing solvency
//! guard still protects amenities and upkeep. Closed host windows stay closed.
//! Other typed slots cannot donate wanted cards through wildcard capacity.
//! Scripture stays with Work Ethic: its adjacency also feeds Production,
//! which makes that Faith card part of the Russian seat's industrial base.
//!
//! Shipped Base/Assets/Gameplay/Data/Policies.xml:179 assigns
//! POLICY_RELIGIOUS_ORDERS to SLOT_ECONOMIC at CIVIC_REFORMED_CHURCH;
//! Base/Assets/Text/en_US/Civics_Text.xml:770 describes the +5 theological edge.
//! This is an unpriced experiment, not evidence of a higher victory rate.

use super::*;

impl AdvancedAi {
    pub(super) fn religion_orders_may_displace(
        &self,
        g: &Game,
        pid: usize,
        desired: &[&str],
        incoming: &str,
        current: &str,
    ) -> bool {
        let bbg_auto = g.base_ruleset.uses_bbg() && self.plays_planning_rules();
        if !(self.religion_seat_slots_the_orders || bbg_auto)
            || incoming != "religious_orders"
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.rules.policies[current].slot != "economic"
        {
            return false;
        }
        let Some(religion) = g.players[pid].religion.as_deref() else {
            return false;
        };
        if current == "scripture"
            && g.players[pid]
                .religion_beliefs
                .iter()
                .any(|belief| belief == "work_ethic")
        {
            return false;
        }
        // Under planning rules, never evict Simultaneum (+100% / +200% BBG
        // Holy Site building Faith) to slot Religious Orders when the empire
        // holds Holy Site buildings — let an ordinary Economic card give way
        // instead of cutting the Faith income that buys Apostles.
        if self.plays_planning_rules() && current == "simultaneum" {
            let has_holy_site_building = g.player_city_ids(pid).into_iter().any(|cid| {
                g.cities[&cid].buildings.iter().any(|b| {
                    g.rules.buildings[b]
                        .district
                        .is_some_and(|d| g.district_family(d) == "holy_site")
                })
            });
            if has_holy_site_building {
                return false;
            }
        }
        // Under BBG 7.5.1, Religious Orders adds +50% foreign spread strength
        // (`religious_unit_foreign_spread_pct: 50`) on top of +5 theological
        // strength, amplifying both Missionaries and Apostles.
        let bbg_spread_bonus = g
            .rules
            .policies
            .get("religious_orders")
            .and_then(|spec| spec.effects.get("religious_unit_foreign_spread_pct"))
            .is_some_and(|&pct| pct > 0.0);
        if !g.units.values().any(|unit| {
            unit.owner == pid
                && (unit.kind == "apostle" || (bbg_spread_bonus && unit.kind == "missionary"))
                && unit.religion.as_deref() == Some(religion)
        }) {
            return false;
        }
        match (
            desired.iter().position(|card| *card == incoming),
            desired.iter().position(|card| *card == current),
        ) {
            (Some(ours), Some(theirs)) => ours < theirs,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
