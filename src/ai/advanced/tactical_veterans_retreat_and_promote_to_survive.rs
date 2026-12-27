//! `tactical-veterans-retreat-and-promote-to-survive` (opt-in): protects elite
//! promoted combat units and wounded frontline troops inside the battle
//! planner through two pure Civ VI mechanics:
//!
//! 1. **Frontline emergency promotion heal (+50 HP):** after lethal kill shots
//!    have fired and before wounded rotation runs, any wounded military unit
//!    (`hp <= 60`) with moves left and an available promotion standing in danger
//!    (`upper_danger >= 20` or `hp <= 45`) immediately takes its best combat
//!    promotion (`Action::Promote`) for the instant +50 HP heal instead of
//!    dying or spending 4 turns retreating.
//! 2. **Multi-promotion veteran preservation:** marks wounded elite veterans
//!    (`promotions.len() >= 2`, `hp <= 55`, standing in `upper_danger >= 25`)
//!    for `rotate_wounded` so high-investment veterans withdraw to heal rather
//!    than trading off like raw recruits.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `tactical-veterans-retreat-and-promote-to-survive:`.

use super::battle_planner::DangerField;
use super::*;

const EMERGENCY_PROMOTE_MAX_HP: i32 = 60;
const EMERGENCY_PROMOTE_CRITICAL_HP: i32 = 45;
const EMERGENCY_PROMOTE_MIN_DANGER: f64 = 20.0;
const VETERAN_MIN_PROMOTIONS: usize = 2;
const VETERAN_PROTECT_MAX_HP: i32 = 55;
const VETERAN_PROTECT_MIN_DANGER: f64 = 25.0;

impl AdvancedAi {
    /// Emergency promotion-heal (+50 HP) for wounded frontline soldiers with
    /// earned promotions, and mark threatened multi-promotion veterans for
    /// `rotate_wounded`. Exact no-op when off or frozen.
    pub(super) fn protect_and_promote_frontline_veterans(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        field: &mut DangerField,
        doomed: &mut BTreeSet<u32>,
    ) -> u32 {
        if !self.tactical_veterans_retreat_and_promote_to_survive || !self.plays_planning_rules() {
            return 0;
        }
        let mut promoted = 0u32;
        let unit_ids = g.player_unit_ids(pid);
        for uid in unit_ids {
            let Some(u) = g.units.get(&uid) else {
                continue;
            };
            if u.moves_left <= 0.0 || self.battle_planner_ordered.contains(&uid) {
                continue;
            }
            let Some(spec) = g.rules.units.get(u.kind) else {
                continue;
            };
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            let hp = u.hp;
            let pos = u.pos;
            let promo_count = u.promotions.len();
            let danger = field.upper_danger(pos, uid);

            // 1. Emergency +50 HP promotion heal on the frontline.
            if hp <= EMERGENCY_PROMOTE_MAX_HP
                && (hp <= EMERGENCY_PROMOTE_CRITICAL_HP || danger >= EMERGENCY_PROMOTE_MIN_DANGER)
            {
                let promos = g.available_promotions(uid);
                if let Some(best_promo) = promos.iter().copied().max_by(|a, b| {
                    self.promotion_value(g, a, plan.strategy)
                        .total_cmp(&self.promotion_value(g, b, plan.strategy))
                        .then_with(|| b.cmp(a))
                }) {
                    if g.apply(
                        pid,
                        &Action::Promote {
                            unit: uid,
                            promotion: Name::new(best_promo),
                        },
                    )
                    .is_ok()
                    {
                        self.battle_planner_ordered.insert(uid);
                        promoted += 1;
                        think!(self.journal(), Military, Decision,
                            "Frontline emergency promotion ({}) heals unit {uid} from {hp} HP",
                            crate::reasoning::plain(best_promo);
                            "tactical-veterans-retreat-and-promote-to-survive: danger {danger:.0} \
                             at {:?}",
                            pos;
                            pos);
                        continue;
                    }
                }
            }

            // 2. Preserve wounded multi-promotion elite veterans via rotation.
            if promo_count >= VETERAN_MIN_PROMOTIONS
                && hp <= VETERAN_PROTECT_MAX_HP
                && danger >= VETERAN_PROTECT_MIN_DANGER
            {
                doomed.insert(uid);
            }
        }
        promoted
    }
}

#[cfg(test)]
mod tests;
