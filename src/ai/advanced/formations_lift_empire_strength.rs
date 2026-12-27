//! `formations-lift-empire-strength`: form Corps, Armies, Fleets, and Armadas
//! decisively across all victory lanes to lift city defense strength, win
//! one-unit-per-tile land/naval fronts, and cut military maintenance Gold.
//!
//! **Why (Series 3 Game 2 live telemetry + `src/ai/advanced.rs:advanced_formations`).**
//! - Across all three CIVVIS seats in Series 3 Game 2 (including 42-unit
//!   `SiegeTheDay` at turn 238), CIVVIS issued **0** `CombineUnits` orders
//!   over 239 turns.
//! - Three bottlenecks in `advanced_formations` cause this:
//!   1. `reserve = (cities + 3).max(5)` blocks *all* combinations whenever
//!      `military.len() <= cities + 3` (e.g., 13 units on a 10-city empire),
//!      even though forming a single top-tier Melee or Ranged Corps (+10 CS)
//!      or Army (+17 CS) raises garrison defense strength and wins fronts
//!      exponentially (`30 * e^(0.04 * delta_CS)`).
//!   2. In non-native simulator runs (`!native_rules`), `advanced_formations`
//!      bypasses `Game::can_combine_units` and checks only `nationalism` /
//!      `mobilization` directly, missing naval/civ formation unlocks and
//!      differing from engine legality.
//!   3. Combinations only fire when two matching units *already* start a turn
//!      on adjacent hexes (`wdist == 1`); matching pairs sitting 2 tiles apart
//!      never step adjacent to merge.
//!
//! **What the gene does (100% general Civ VI tactical/operational mastery).**
//! - Replaces only the combination loop inside `advanced_formations` when
//!   enabled (exact no-op when off; all support-unit and settler linking stays
//!   verbatim).
//! - Always uses `Game::can_combine_units(pid, a, b)` for authoritative
//!   legality (land Corps/Armies, naval Fleets/Armadas, and civ unlocks).
//! - Exempts combinations that **strictly raise** the empire's best Melee CS
//!   or best Ranged CS from the unit-count reserve floor (provided at least 3
//!   military units exist), and lowers the ordinary reserve floor from
//!   `(cities + 3).max(5)` to `(cities / 2 + 3).max(4)`.
//! - Adds a bounded close-range staging merge (at most 1 per turn): when an
//!   identical, healthy (`hp >= 65`), unlinked pair with full combine
//!   eligibility sits `wdist == 2` apart outside a threatened city garrison,
//!   steps one unit adjacent to its partner and combines immediately.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use std::collections::HashSet;

use super::AdvancedAi;
use crate::game::{Action, Game};

fn unit_formation_bonus(formation: u8) -> f64 {
    match formation {
        1 => 10.0,
        2.. => 17.0,
        _ => 0.0,
    }
}

impl AdvancedAi {
    fn empire_peak_formation_strengths(g: &Game, pid: usize) -> (f64, f64) {
        let mut best_melee = 0.0_f64;
        let mut best_ranged = 0.0_f64;
        for uid in g.player_unit_ids(pid) {
            let unit = &g.units[&uid];
            let spec = &g.rules.units[unit.kind];
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            let bonus = unit_formation_bonus(unit.formation);
            if spec.strength > 0.0 {
                best_melee = best_melee.max(spec.strength + bonus);
            }
            if spec.ranged_strength > 0.0 {
                best_ranged = best_ranged.max(spec.ranged_strength + bonus);
            }
        }
        (best_melee, best_ranged)
    }

    fn pair_lifts_empire_peak(
        g: &Game,
        unit: u32,
        tier: u8,
        best_melee: f64,
        best_ranged: f64,
    ) -> bool {
        let spec = &g.rules.units[g.units[&unit].kind];
        let bonus = unit_formation_bonus(tier);
        let lifts_melee = spec.strength > 0.0 && spec.strength + bonus > best_melee + 0.5;
        let lifts_ranged =
            spec.ranged_strength > 0.0 && spec.ranged_strength + bonus > best_ranged + 0.5;
        lifts_melee || lifts_ranged
    }

    /// Upgraded Corps/Army/Fleet/Armada combination pass for
    /// `formations-lift-empire-strength`.
    pub(super) fn combine_formations_for_strength(&self, g: &mut Game, pid: usize) {
        let native_rules = pid == crate::game::MIRRORED_SEAT && !g.host_observed.is_empty();
        let cities = g.player_city_ids(pid).len();
        let reserve = (cities / 2 + 3).max(4);
        let military: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .collect();
        if military.len() < 3 {
            return;
        }
        let max_ordinary = military.len().saturating_sub(reserve);
        let (mut best_melee, mut best_ranged) = Self::empire_peak_formation_strengths(g, pid);

        let mut pairs = Vec::new();
        for (index, &unit) in military.iter().enumerate() {
            for &with in &military[index + 1..] {
                if self.combination_refused(unit, with) {
                    continue;
                }
                let Some(tier) = g.can_combine_units(pid, unit, with) else {
                    continue;
                };
                let a = &g.units[&unit];
                let b = &g.units[&with];
                let lifts = Self::pair_lifts_empire_peak(g, unit, tier, best_melee, best_ranged);
                let army = i64::from(tier == 2);
                let score = i64::from(lifts) * 400
                    + army * 100
                    + a.xp.max(b.xp)
                    + a.hp.max(b.hp) as i64 / 10;
                pairs.push((
                    std::cmp::Reverse(score),
                    lifts,
                    tier,
                    unit.min(with),
                    unit.max(with),
                ));
            }
        }
        pairs.sort_unstable();

        let capital_formation = if native_rules && !pairs.is_empty() {
            Self::native_capital_formation_anchor(g, pid)
        } else {
            None
        };
        let mut used = HashSet::new();
        let mut ordinary_combined = 0usize;
        let mut total_combined = 0usize;
        for (_, _initial_lifts, tier, unit, with) in pairs {
            if !used.insert(unit) || !used.insert(with) {
                continue;
            }
            let remaining_military = military.len().saturating_sub(total_combined);
            if remaining_military < 3 {
                break;
            }
            let lifts_now = Self::pair_lifts_empire_peak(g, unit, tier, best_melee, best_ranged);
            if !lifts_now && ordinary_combined >= max_ordinary {
                continue;
            }
            let (actor, partner) =
                Self::native_capital_formation_order(g, capital_formation, unit, with);
            if g.apply(
                pid,
                &Action::CombineUnits {
                    unit: actor,
                    with: partner,
                },
            )
            .is_ok()
            {
                total_combined += 1;
                if !lifts_now {
                    ordinary_combined += 1;
                }
                (best_melee, best_ranged) = Self::empire_peak_formation_strengths(g, pid);
            }
        }

        // Close-range staging merge (at most 1 per turn): if two healthy,
        // identical, combine-eligible units stand 2 hexes apart and neither is
        // defending a threatened city, step one adjacent and combine.
        let current_military: Vec<u32> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let spec = &g.rules.units[g.units[uid].kind];
                spec.class == "military" && spec.domain.as_deref() != Some("air")
            })
            .collect();
        if current_military.len() < 3 {
            return;
        }
        let has_corps_civic = g.players[pid].civics.contains(&crate::name!("nationalism"));
        let has_army_civic = g.players[pid]
            .civics
            .contains(&crate::name!("mobilization"));
        if !has_corps_civic && !has_army_civic {
            return;
        }
        let threatened_pos = self
            .plan
            .as_ref()
            .and_then(|plan| plan.threatened_city)
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| c.pos);

        let mut staging: Option<(i64, u32, u32)> = None;
        for (i, &u1) in current_military.iter().enumerate() {
            let a = &g.units[&u1];
            let spec = &g.rules.units[a.kind];
            if !spec.can_formations
                || !spec.can_combine
                || a.linked_to.is_some()
                || a.levied_from.is_some()
                || a.hp < 65
                || a.moves_left < 2.0
                || threatened_pos.is_some_and(|tp| a.pos == tp)
            {
                continue;
            }
            for &u2 in &current_military[i + 1..] {
                if self.combination_refused(u1, u2) {
                    continue;
                }
                let b = &g.units[&u2];
                if a.kind != b.kind
                    || b.linked_to.is_some()
                    || b.levied_from.is_some()
                    || b.hp < 65
                    || b.moves_left <= 0.0
                    || g.wdist(a.pos, b.pos) != 2
                    || threatened_pos.is_some_and(|tp| b.pos == tp)
                {
                    continue;
                }
                let tier = match (a.formation, b.formation) {
                    (0, 0) if has_corps_civic => 1,
                    (0, 1) | (1, 0) if has_army_civic => 2,
                    _ => continue,
                };
                let lifts = Self::pair_lifts_empire_peak(g, u1, tier, best_melee, best_ranged);
                if !lifts && current_military.len() <= reserve {
                    continue;
                }
                let score = i64::from(lifts) * 400 + i64::from(tier == 2) * 100 + a.xp.max(b.xp);
                if staging.as_ref().is_none_or(|(old, ..)| score > *old) {
                    staging = Some((score, u1, u2));
                }
            }
        }
        if let Some((_, mover, anchor)) = staging {
            let target_pos = g.units[&anchor].pos;
            if self.base.step_toward(g, pid, mover, target_pos)
                && g.can_combine_units(pid, anchor, mover).is_some()
            {
                let _ = g.apply(
                    pid,
                    &Action::CombineUnits {
                        unit: anchor,
                        with: mover,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::VictoryTarget;

    fn corps_formation_board() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 32, 20, 95_601, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        // 5 cities -> stock reserve = 8, so 4 units cannot combine when off.
        for x in [6, 10, 14, 18, 22] {
            g.found_city_for(0, crate::hex::offset_to_axial(x, 10), None);
        }
        g.found_city_for(1, crate::hex::offset_to_axial(28, 16), None);
        g.players[0].civics.insert(crate::name!("nationalism"));
        let u1 = g.spawn_test_unit("line_infantry", 0, crate::hex::offset_to_axial(8, 12));
        let u2 = g.spawn_test_unit("line_infantry", 0, crate::hex::offset_to_axial(9, 12));
        g.spawn_test_unit("field_cannon", 0, crate::hex::offset_to_axial(12, 12));
        g.spawn_test_unit("field_cannon", 0, crate::hex::offset_to_axial(16, 12));
        g.board_written();
        (g, u1, u2)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().formations_lift_empire_strength);
        assert!(!AdvancedAi::legacy().formations_lift_empire_strength);
        let mut ai = AdvancedAi::new();
        ai.enable_formations_lift_empire_strength();
        assert!(ai.formations_lift_empire_strength);
        ai.disable_formations_lift_empire_strength();
        assert!(!ai.formations_lift_empire_strength);
    }

    #[test]
    fn forms_peak_strength_corps_even_below_stock_city_reserve() {
        let (mut g_off, _, _) = corps_formation_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        off.advanced_formations(&mut g_off, 0);
        let off_corps = g_off
            .units
            .values()
            .filter(|u| u.owner == 0 && u.formation >= 1)
            .count();
        assert_eq!(
            off_corps, 0,
            "off: stock cities+3 reserve blocks Corps with 4 units on 5 cities"
        );

        let (mut g_on, _, _) = corps_formation_board();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_formations_lift_empire_strength();
        on.advanced_formations(&mut g_on, 0);
        let on_corps = g_on
            .units
            .values()
            .filter(|u| u.owner == 0 && u.formation >= 1)
            .count();
        assert_eq!(
            on_corps, 1,
            "on: forms Line Infantry Corps to lift peak empire melee strength (+10 CS)"
        );
    }
}
