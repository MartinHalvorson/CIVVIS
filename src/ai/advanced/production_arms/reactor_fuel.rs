//! Do not replace a fueled native power plant with one that cannot run.

use super::*;

impl AdvancedAi {
    // Deity Greece 20261204T084335Z t168: Athens left six Coal per
    // turn for zero Uranium stock and income, lost full power, and
    // eventually spent another project switching back to Coal.
    pub(super) fn native_reactor_switch_lacks_fuel(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        item: &Item,
        target: &str,
    ) -> bool {
        if pid != crate::game::MIRRORED_SEAT || g.host_observed.is_empty() {
            return false;
        }
        let Some(current) = Self::current_power_plant(city).filter(|&fuel| fuel != target) else {
            return false;
        };
        let player = &g.players[pid];
        let Some(income) = g.observed_strategic_income_adjustments.get(&pid) else {
            return false;
        };
        // A missing export is not evidence of zero. Both stock and gross
        // income must be present for the modeled live fuel to be trusted.
        let fuel = |name: &str| {
            let key = Name::new(name);
            let stock = *player.strategic_resources.get(&key)?;
            let _ = income.get(&key)?;
            let per_turn = g.strategic_resource_rate(pid, name);
            (stock.is_finite() && per_turn.is_finite()).then_some((stock, per_turn))
        };
        let Some((stock, rate)) = fuel(target) else {
            return false;
        };
        stock <= f64::EPSILON
            && rate <= f64::EPSILON
            && fuel(current).is_some_and(|(stock, rate)| stock > 0.0 || rate > 0.0)
            && g.item_invested_production(city.id, item) <= 0.0
    }
}

#[cfg(test)]
mod tests;
