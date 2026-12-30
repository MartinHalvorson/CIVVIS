//! Start one short trade district while two Settlers carry on expanding.

use super::*;

impl AdvancedAi {
    // On turn 61 in 000413Z Paris had just finished a Settler. With two
    // already walking, the replay proposed a third over a four-turn Hub.
    // The first Hub in that game did not start until turn 99.
    // Let the fastest such city switch only before it has spent production.
    pub(super) fn first_trade_during_expansion(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        turns: f64,
    ) -> bool {
        if !self.trade_district_before_the_library
            || !self.trade_district_follows_the_campus
            || self.victory_target != Some(VictoryTarget::Science)
            || plan.strategy == GrandStrategy::Recovery
            || !(turns > 0.0 && turns <= g.game_speed.scale(12.0).max(1.0))
        {
            return false;
        }
        let city = &g.cities[&cid];
        if !matches!(city.queue.first(), Some(Item::Unit { unit }) if *unit == "settler")
            || city.production > 0.0
            || city.production_progress.values().any(|paid| *paid > 0.0)
        {
            return false;
        }
        let cities = g.player_city_ids(pid);
        let min_cities = if self.large_no_barbarians_planning_game(g) {
            5
        } else {
            TRADE_FLOOR_CITIES_PER_DISTRICT
        };
        cities.len() >= min_cities
            && cities
                .iter()
                .any(|c| g.cities[c].buildings.contains(&crate::name!("library")))
            && !cities
                .into_iter()
                .any(|c| Self::trade_district_held_or_queued(g, c))
    }
}

#[cfg(test)]
mod tests;
