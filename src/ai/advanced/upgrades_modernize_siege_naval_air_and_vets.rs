//! `upgrades-modernize-siege-naval-air-and-vets`: all-lane Gold modernization
//! pass covering Siege, Naval, Air, and veteran/frontline combat units across
//! every victory lane.
//!
//! Why:
//! - In `src/ai/advanced/empire_turn.rs::modernize_the_army`, non-Domination
//!   lanes rely on `modernize_science_core`, which only runs on Science seats,
//!   explicitly excludes `siege`, `sea`, and `air` units, upgrades at most 1
//!   unit per turn, and requires standing within 3 tiles of an own district city.
//! - Upgrading promoted Siege, Naval, Air, and veteran combat units with surplus
//!   Gold — especially while holding a 50% upgrade discount card (`professional_army`
//!   or `force_modernization`) or fighting a major war — yields far higher combat
//!   strength per Gold than buying fresh units from scratch.
//!
//! Uses only own units, own treasury/upkeep/policies, visible enemies, and
//! standard Civ VI rules. Opt-in (`upgrades_modernize_siege_naval_air_and_vets = false`)
//! and gated on `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// All-lane Gold modernization pass for Siege, Naval, Air, and veteran /
    /// frontline combat units, respecting `besieged_capital_holds_the_chest`,
    /// air-wing strategic reserves, treasury floors, and incremental upkeep.
    /// Exact no-op when the gene is off or `!self.plays_planning_rules()`.
    pub(super) fn modernize_siege_naval_air_and_vets(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.upgrades_modernize_siege_naval_air_and_vets
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
            || self.besieged_capital_holds_the_chest(g, pid)
        {
            return;
        }

        let at_war = g.at_war_with_a_major(pid);
        let discount_active = g.players[pid].policies.iter().any(|pol| {
            g.rules
                .policies
                .get(*pol)
                .and_then(|spec| spec.effects.get("upgrade_gold_discount_pct"))
                .copied()
                .unwrap_or(0.0)
                > 0.0
        });
        let n_cities = g.player_city_ids(pid).len() as f64;
        let reserve = if at_war || discount_active {
            40.0 + 10.0 * n_cities
        } else {
            100.0 + 25.0 * n_cities
        };
        let max_upgrades = if at_war || discount_active { 3 } else { 2 };

        let target_pos = plan
            .target_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| c.pos);
        let threatened_pos = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| c.pos);

        let visible_enemy_positions: Vec<Pos> = if at_war {
            g.units
                .values()
                .filter(|u| {
                    u.owner != pid
                        && g.is_at_war(pid, u.owner)
                        && g.unit_visible_to(u.id, pid)
                        && g.rules.units[u.kind].class == "military"
                })
                .map(|u| u.pos)
                .collect()
        } else {
            Vec::new()
        };

        for _ in 0..max_upgrades {
            let gold = g.players[pid].gold;
            let gpt = g.players[pid].gold_per_turn;
            if gold <= reserve {
                break;
            }
            let best = g
                .player_unit_ids(pid)
                .into_iter()
                .filter_map(|uid| {
                    let unit = &g.units[&uid];
                    let from = &g.rules.units[unit.kind];
                    if from.class != "military" || from.promotion_class == "recon" {
                        return None;
                    }
                    let (target, price, res_cost) = g.unit_gold_upgrade_offer(pid, uid)?;
                    if gold - price < reserve {
                        return None;
                    }
                    if !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, res_cost) {
                        return None;
                    }
                    let to = &g.rules.units[target];
                    let upkeep = (Game::formation_upkeep(to, unit.formation)
                        - Game::formation_upkeep(from, unit.formation))
                    .max(0.0);
                    let upkeep_ok = gpt >= upkeep
                        || (at_war && (gold - price - reserve) >= upkeep.max(1.0) * 8.0);
                    if !upkeep_ok {
                        return None;
                    }
                    let gain = to.strength.max(to.ranged_attack_strength())
                        - from.strength.max(from.ranged_attack_strength());
                    if gain < 4.0 {
                        return None;
                    }

                    let vet_mult = 1.0
                        + 0.25 * (unit.promotions.len().min(4) as f64)
                        + 0.20 * (unit.formation as f64);
                    let role_mult = if from.siege {
                        1.45
                    } else if from.domain.as_deref() == Some("air") {
                        1.35
                    } else if from.domain.as_deref() == Some("sea") {
                        1.25
                    } else if from.has_ranged_attack() {
                        1.15
                    } else {
                        1.0
                    };
                    let near_front = at_war
                        && (target_pos.is_some_and(|p| g.wdist(unit.pos, p) <= 7)
                            || threatened_pos.is_some_and(|p| g.wdist(unit.pos, p) <= 6)
                            || visible_enemy_positions
                                .iter()
                                .any(|&ep| g.wdist(unit.pos, ep) <= 5));
                    let front_mult = if near_front { 1.30 } else { 1.0 };

                    // At peace without a discount card, focus surplus Gold on
                    // high-value Siege/Air/Naval/veteran/Corps upgrades.
                    let priority_unit = from.siege
                        || matches!(from.domain.as_deref(), Some("sea" | "air"))
                        || !unit.promotions.is_empty()
                        || unit.formation > 0;
                    if !at_war && !discount_active && !priority_unit {
                        return None;
                    }

                    let score = (gain / price.max(1.0)) * vet_mult * role_mult * front_mult;
                    Some((score, std::cmp::Reverse(uid), uid))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

            let Some((_, _, uid)) = best else {
                break;
            };
            if g.apply(pid, &Action::UpgradeUnit { unit: uid }).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
