//! A negative test for a single retreat query. A positive answer still
//! goes to the usual movement flood and evacuation rules.

use super::*;

impl BasicAi {
    pub(super) fn out_of_reach(&self, g: &Game, pid: usize, here: Pos) -> bool {
        // The evaluator can keep an earlier reading across our own moves.
        // Don't substitute a distance on this board for that reading.
        if self.envelope_cache_across_own_moves || Self::envelope_audit_enabled() {
            return false;
        }
        // Check every non-unit source, including fallout and district fire.
        if Self::anything_can_reach(g, pid, here, &[]) || !g.ordinary_step_floor() {
            return false;
        }
        let mut war = WarMemo::new(g, pid);
        for enemy in g.units.values() {
            if enemy.owner == pid || !war.at_war_with(enemy.owner) {
                continue;
            }
            let spec = &g.rules.units[enemy.kind];
            if spec.class != "military" || !(spec.is_melee_capable() || spec.has_ranged_attack()) {
                continue;
            }
            // Count even an undetected unit as possible. Only the full
            // check decides whether it can actually threaten this plot.
            let range = g.unit_attack_range(enemy.id).max(1);
            let (origin, radius) = if spec.domain.as_deref() == Some("air") {
                (g.air_operation_origin(enemy.id), range)
            } else {
                let Some(steps) = g.max_approach_steps(enemy.id) else {
                    return false;
                };
                (enemy.pos, steps.saturating_add(range))
            };
            if g.wdist_capped(origin, here, radius) <= radius {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
