//! Time Serfdom to the Builders already finishing in a Culture or Science empire.

use super::*;
use crate::ai::advanced::VictoryTarget;

impl AdvancedAi {
    /// Extend the Colonization review to the ordinary policy pass. On
    /// 2026-12-06 through 11, 120 of 149 trained Builders observed after
    /// Feudalism through turn 125 in stock Deity Culture games arrived
    /// with three charges. A later free change cannot recover those charges.
    pub(super) fn culture_times_serfdom(&self, g: &Game, pid: usize) -> bool {
        self.colonization_earns_its_slot_2
            && !self.lane_lost
            && !g.victory_conditions.diplomatic
            && !g.victory_conditions.religious
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && g.players[pid].civics.contains(&crate::name!("feudalism"))
            && !g.players[pid]
                .civics
                .contains(&crate::name!("civil_engineering"))
            && !g.host_policy_change_blocked(pid)
    }

    /// Two Online turns, as in the native Colonization review. A host
    /// menu must supply its own remaining time during a free policy change.
    pub(super) fn builder_due_at_policy_change(g: &Game, cid: u32, item: &Item) -> bool {
        let pid = g.cities[&cid].owner;
        let horizon = g.game_speed.scale(4.0).max(1.0);
        if g.host_buildable.contains_key(&cid) || g.host_policy_change_window(pid).is_some() {
            return g.host_policy_change_window(pid) == Some(true)
                && g.host_production_turns(cid, item)
                    .is_some_and(|turns| turns >= 1.0 && turns <= horizon);
        }
        let rate = g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item));
        rate > 0.0 && g.item_remaining_cost_for_city(pid, cid, item) <= horizon * rate
    }
}

#[cfg(test)]
mod tests;
