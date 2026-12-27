//! `direct-corps-and-armies-buy-at-discount` (opt-in): during major war or
//! military pressure once Nationalism (Corps/Fleet) or Mobilization
//! (Army/Armada) is unlocked, directly purchases discounted Corps (`+10 CS`
//! at 1.5x cost) or Armies (`+17 CS` at 2.0x cost) with Gold or Faith in
//! cities with a Military Academy / Seaport instead of spending 2x-3x Gold and
//! 2x-3x strategic resources on uncombined singletons.
//!
//! Directly targets midgame/late-game survival (`90/119` eliminations occur
//! t100-174) and conquest firepower under 100% Civ VI tournament rules. Off by
//! default (`AdvancedAi::legacy()` and frozen rival chairs stay bit-identical).

use super::*;
use crate::shared_sort::SharedSort;

const DIRECT_FORMATION_GOLD_FLOOR: f64 = 120.0;
const DIRECT_FORMATION_THREAT_RATIO: f64 = 1.15;

impl AdvancedAi {
    /// Attempt one discounted direct Corps (`formation == 1`) or Army
    /// (`formation == 2`) Gold/Faith purchase when at war with a major or
    /// facing a stronger rival. Returns `true` if a formation was bought.
    pub(super) fn direct_corps_and_armies_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.direct_corps_and_armies_buy_at_discount || !self.plays_planning_rules() {
            return false;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        let my_power = g.military_power(pid).max(1.0);
        let strongest_rival = g
            .players
            .iter()
            .filter(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.has_met(pid, other.id)
                    && !g.same_team(pid, other.id)
                    && g.alliance_with(pid, other.id).is_none()
                    && !g.are_friends(pid, other.id)
            })
            .map(|other| g.military_power(other.id))
            .fold(0.0_f64, f64::max);
        let military_pressure = at_major_war
            || plan.threatened_city.is_some()
            || matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            || strongest_rival >= my_power * DIRECT_FORMATION_THREAT_RATIO;
        if !military_pressure {
            return false;
        }

        let bank_gold = g.players[pid].gold;
        let gpt = g.players[pid].gold_per_turn;
        let mut candidates: Vec<(u8, f64, bool, f64, Action)> = Vec::new();

        for action in g.legal_actions(pid) {
            let Action::Buy {
                city,
                unit,
                formation,
                currency,
            } = &action
            else {
                continue;
            };
            if *formation == 0 {
                continue;
            }
            if !matches!(currency.as_str(), "gold" | "faith") {
                continue;
            }
            let Some(spec) = g.rules.units.get_interned(*unit) else {
                continue;
            };
            if spec.class != "military"
                || spec.promotion_class == "recon"
                || spec.domain.as_deref() == Some("air")
            {
                continue;
            }
            let Some(cost) = g.purchase_quote(pid, &action) else {
                continue;
            };
            if currency == "gold" {
                if bank_gold < cost + DIRECT_FORMATION_GOLD_FLOOR && plan.threatened_city.is_none()
                {
                    continue;
                }
                if gpt < -2.0 && plan.threatened_city.is_none() {
                    continue;
                }
            }
            let base_power = spec
                .strength
                .max(spec.ranged_strength)
                .max(spec.bombard_strength);
            let effective_power = base_power + if *formation >= 2 { 17.0 } else { 10.0 };
            let at_threat = plan.threatened_city == Some(*city);
            candidates.push((*formation, effective_power, at_threat, cost, action));
        }

        candidates.sort_by_shared(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| b.0.cmp(&a.0))
                .then_with(|| b.1.total_cmp(&a.1))
                .then_with(|| a.3.total_cmp(&b.3))
        });

        if let Some((_, _, _, _, best)) = candidates.into_iter().next() {
            return g.apply(pid, &best).is_ok();
        }
        false
    }
}

#[cfg(test)]
mod tests;
