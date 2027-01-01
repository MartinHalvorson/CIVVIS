//! A damaged home city under direct attack can use the remaining Faith.
//! At Ollantaytambo on turn 116 the Apostle left 325 Faith. Two attackers
//! were already in reach. A local defender cost 280 immediately, while the
//! city was about to start three turns of Field Cannon production.

use super::*;

impl AdvancedAi {
    pub(in crate::ai::advanced) fn native_frontier_faith_defender(
        &mut self,
        g: &mut Game,
        pid: usize,
    ) {
        if !self.plays_planning_rules()
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || self.base.bank_faith_for_apostle
            || g.players[pid].faith <= 0.0
            || !g.host_purchasable.iter().any(|(cid, menu)| {
                g.cities
                    .get(cid)
                    .is_some_and(|c| c.owner == pid && c.hp < CITY_MAX_HP)
                    && menu
                        .iter()
                        .any(|(key, q)| key.starts_with("unit:") && q.faith.is_some())
            })
        {
            return;
        }
        // The same supported, visible capturer, quiet capital, empty
        // two-tile garrison and city cooldown as the frontier Gold buy.
        let visible = g.player_vision_frame(pid);
        let Some(cid) = self.native_unguarded_frontier(g, pid, &visible) else {
            return;
        };
        let city = &g.cities[&cid];
        // The attack forecast can be quiet immediately after a hit. The
        // host records a fresh hit only across consecutive observations.
        // An older wound still needs a credible attack in reach.
        let hit = city.last_attacked != 0 && city.last_attacked == g.turn;
        if city.hp >= CITY_MAX_HP || !(hit || Self::imminent_city_attack(g, pid, cid, &visible)) {
            return;
        }
        let budget = g.players[pid].faith
            - (self.war_faith_reserve(g, pid)
                + self.counterweight_faith_reserve(g, pid)
                + self.counterweight_bank_held(g, pid))
            .max(self.culture_band_bank(g, pid));
        let menu = &g.host_purchasable[&cid];
        let (mut buys, _) = g.legal_purchase_actions_for_city(pid, cid);
        buys.retain(|action| {
            let Action::Buy {
                unit,
                currency,
                formation: 0,
                ..
            } = action
            else {
                return false;
            };
            // This last purchase must pay its own upkeep from current income.
            currency == "faith"
                && g.players[pid].gold_per_turn >= g.rules.units[unit].maintenance.max(0.0)
                && menu
                    .get(&format!("unit:{unit}"))
                    .and_then(|q| q.faith)
                    .is_some_and(|price| price > 0.0 && price <= budget)
        });
        let floor = DEFENDER_ERA_SHARE * Self::best_land_defender_power(g, pid, cid);
        let Some((action, item)) =
            Self::best_affordable_emergency_land_buy(g, &buys, cid, "faith", floor)
        else {
            return;
        };
        let before = g.players[pid].faith;
        if g.apply(pid, &action).is_ok() {
            self.threatened_defender_bought.insert(cid, g.turn);
            think!(self.journal(), Military, Decision,
                "{} buys a {} with remaining Faith", g.cities[&cid].name, Self::plain_item(&item);
                "A supported enemy is at the damaged city and no soldier is close. The defender costs {:.0} Faith.", before - g.players[pid].faith);
        }
    }
}

#[cfg(test)]
mod tests;
