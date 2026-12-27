//! `upkeep-cards-price-gold-saved`: price unit-maintenance discount policies
//! (`levee_en_masse` `-2` Gold/unit, `conscription` `-1` Gold/unit) by actual
//! Gold/turn saved across standing military units, ahead of low-leverage
//! Military cards like `limes` when unit upkeep drains the treasury.
//!
//! Why:
//! - In live Series 3 Game 4 (`p3` t177), the empire paid 237 Gold/turn in unit
//!   maintenance (`-52.7` net GPT) while keeping `limes` slotted at priority #1
//!   and leaving `conscription` unslotted until Gold dropped below `400`
//!   (`recovery_reserve`), because `relieve_the_upkeep` waited for treasury
//!   collapse and ran *before* `hasten_the_walls` (`deck.lead_with("limes")`).
//! - The moment `conscription` finally slotted on t178, net GPT jumped from
//!   `-52.7` to `+10.4` (`+63.1` Gold/turn in one card!).
//!
//! Uses only own units, own treasury/GPT, own available policies, and standard
//! Civ VI unit upkeep rules. Opt-in (`upkeep_cards_price_gold_saved = false`)
//! and gated on `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Total Gold/turn saved across `pid`'s standing units if a maintenance
    /// discount of `discount_per_unit` (`1.0` for `conscription`, `2.0` for
    /// `levee_en_masse`) is applied (bounded per unit by its actual upkeep).
    pub(super) fn upkeep_card_gold_saved(g: &Game, pid: usize, discount_per_unit: f64) -> f64 {
        if discount_per_unit <= 0.0 {
            return 0.0;
        }
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = g.units.get(&uid)?;
                let spec = g.rules.units.get(unit.kind)?;
                let upkeep = Game::formation_upkeep(spec, unit.formation);
                (upkeep > 0.0).then_some(upkeep.min(discount_per_unit))
            })
            .sum()
    }

    /// Best available or already-slotted unit-maintenance discount policy and
    /// its real per-turn Gold savings for `pid` when the gene is on. Returns
    /// `None` when the gene is off, `!self.plays_planning_rules()`, or when
    /// savings do not clear the income-sensitive threshold.
    pub(super) fn priced_upkeep_policy(&self, g: &Game, pid: usize) -> Option<(&'static str, f64)> {
        if !self.upkeep_cards_price_gold_saved
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
        {
            return None;
        }
        let player = &g.players[pid];
        let mut best: Option<(&'static str, f64)> = None;
        for card in ["levee_en_masse", "conscription"] {
            let name = crate::name!(card);
            if !player.policies.contains(&name) && !g.policy_available(pid, name) {
                continue;
            }
            let discount = g
                .rules
                .policies
                .get(name)
                .and_then(|spec| spec.effects.get("unit_maintenance_discount"))
                .copied()
                .unwrap_or(0.0);
            let saved = Self::upkeep_card_gold_saved(g, pid, discount);
            if best.is_none_or(|(_, old)| saved > old + 1e-9) {
                best = Some((card, saved));
            }
        }
        let (card, saved) = best?;
        let current_discount = g.unit_maintenance_discount(pid);
        let already_held = player.policies.contains(&crate::name!(card));
        // Estimate baseline GPT without upkeep relief so slotting the card does
        // not immediately look "no longer needed" on the very next turn.
        let unassisted_gpt = if already_held {
            player.gold_per_turn - Self::upkeep_card_gold_saved(g, pid, current_discount)
        } else {
            player.gold_per_turn
        };

        let urgent_deficit = unassisted_gpt < 0.0 && saved >= 6.0;
        let tight_income = unassisted_gpt < 20.0 && saved >= 14.0;
        let massive_army_savings = saved >= 28.0;

        (urgent_deficit || tight_income || massive_army_savings).then_some((card, saved))
    }
}

#[cfg(test)]
mod tests;
