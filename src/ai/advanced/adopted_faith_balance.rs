//! Count usable counter-faith Missionaries when funding religious defense.

use super::AdvancedAi;
use crate::game::Game;

impl AdvancedAi {
    pub(super) fn religious_defense_missionary_count(
        &self,
        g: &Game,
        pid: usize,
        threat: &str,
    ) -> usize {
        // Count the same faiths this seat can recruit for home defense.
        let counterfaith_only =
            g.victory_conditions.religious && self.counterweight_lane_for(g, pid);
        g.units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "missionary")
            .filter(|unit| {
                !counterfaith_only
                    || (unit.charges > 0
                        && unit.religion.as_deref().is_some_and(|faith| {
                            faith != threat && self.counterfaith_is_safe(g, pid, faith)
                        }))
            })
            .count()
    }
}

#[cfg(test)]
mod tests;
