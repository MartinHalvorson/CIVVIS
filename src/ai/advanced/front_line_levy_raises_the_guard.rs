//! `front-line-levy-raises-the-guard`: strategic-controller urgency gate for
//! wartime City-State military levies across all victory lanes.
//!
//! See `ai/front_line_levy_raises_the_guard.rs` for the front-line distance
//! and force-quality filter in `BasicAi`.

use super::*;

/// When our military power already exceeds this multiple of combined war-enemy
/// power and no home city is threatened, hold our wartime Gold instead of
/// levying City-State forces.
const LEVY_OVERKILL_RATIO: f64 = 2.0;

/// Below this power ratio against the strongest war enemy, any lane treats a
/// front-line levy as urgent (smaller Gold reserve share).
const LEVY_URGENT_POWER_RATIO: f64 = 1.15;

/// Below this power ratio against combined war enemies, non-Conquest/Recovery
/// lanes still levy a front-line City-State using the standard wartime reserve.
const LEVY_DEFENSIVE_POWER_RATIO: f64 = 1.60;

impl AdvancedAi {
    /// Whether `front-line-levy-raises-the-guard` is enabled on this seat.
    pub fn front_line_levy_raises_the_guard_on(&self) -> bool {
        self.base.front_line_levy_raises_the_guard
    }

    /// Decide whether `diplomacy` should attempt a wartime City-State levy and
    /// whether it is `urgent` (20% reserve vs 40% reserve).
    ///
    /// With the gene off (or on frozen/legacy chairs), returns the exact
    /// shipped behavior: `Some(true)` only in `Conquest | Recovery` while at
    /// war with a living major.
    pub(super) fn front_line_levy_urgency(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        my_power: f64,
    ) -> Option<bool> {
        let enemies = self.one_war_enemies(g, pid);
        if enemies.is_empty() {
            return None;
        }
        if !self.base.front_line_levy_raises_the_guard || !self.plays_planning_rules() {
            return matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            .then_some(true);
        }
        let strongest_enemy = enemies
            .iter()
            .map(|&rival| g.military_power(rival))
            .fold(0.0, f64::max);
        let total_enemy: f64 = enemies.iter().map(|&rival| g.military_power(rival)).sum();
        if plan.threatened_city.is_none()
            && total_enemy > 0.0
            && my_power >= LEVY_OVERKILL_RATIO * total_enemy
        {
            return None;
        }
        if matches!(
            plan.strategy,
            GrandStrategy::Conquest | GrandStrategy::Recovery
        ) || plan.threatened_city.is_some()
            || my_power < LEVY_URGENT_POWER_RATIO * strongest_enemy
        {
            return Some(true);
        }
        (my_power < LEVY_DEFENSIVE_POWER_RATIO * total_enemy).then_some(false)
    }
}

#[cfg(test)]
mod tests;
