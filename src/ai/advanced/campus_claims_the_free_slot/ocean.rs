//! Give an established religious expedition a first Campus for the ocean crossing.

use super::*;

impl AdvancedAi {
    /// Persia had nine cities and had converted both known rivals at turn
    /// 90 in 113524Z. It was still researching its way to Cartography with
    /// no Campus. Ask for one idle queue while the exploration goal is live.
    pub(super) fn claim_ocean_campus(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !g.victory_conditions.religious
            || plan.rush
            || plan.strategy == GrandStrategy::Recovery
            || !self.religion_corps_needs_ocean(g, pid)
            || Self::empire_has_a_campus(g, pid)
        {
            return false;
        }
        let cities = g.player_city_ids(pid);
        if cities.len() < 3 {
            return false;
        }
        // Compare with district build costs, which use the speed's cost
        // multiplier. The policy duration curve would allow 12 Online turns.
        let budget = g.game_speed.scale(18.0).max(1.0);
        let best = cities
            .into_iter()
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                if !city.queue.is_empty()
                    // Releasing a host order can leave a paid build behind
                    // an empty queue, as with Barcelona's Settler on turn 77.
                    || city.production_progress.values().any(|paid| *paid > 0.0)
                    || city.pop < 3
                    || plan.threatened_city == Some(cid)
                    || (city.last_attacked != 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    || city.hp < CITY_MAX_HP
                    || city.wall_hp < g.city_max_wall_hp(city)
                    || !Self::city_holds_family(g, city, "shrine")
                {
                    return None;
                }
                let item = BasicAi::first_campus_item_with_budget(g, pid, cid, budget)?;
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    g.item_cost_for_city(pid, cid, &item) / g.city_yields(cid).production.max(0.5)
                });
                (turns > 0.0 && turns <= budget).then_some((turns, cid, item))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((turns, city, item)) = best else {
            return false;
        };
        if g.apply(pid, &Action::Produce { city, item }).is_err() {
            return false;
        }
        think!(self.journal(), Cities, Decision, "{} starts a Campus for Cartography", g.cities[&city].name;
               "religion-seat-charts-the-rivals: a {turns:.1}-turn first Campus in an idle Shrine city while our spreaders still need to cross the ocean");
        true
    }
}

#[cfg(test)]
mod tests;
