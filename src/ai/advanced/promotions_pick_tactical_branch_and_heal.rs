//! `promotions-pick-tactical-branch-and-heal`: replace blind
//! `sum(effects.values().abs())` military promotion picking with Civ VI
//! tactical promotion rankings that recognize zero-numeric-effect Tier-4 and
//! mobility/utility unlocks (`expert_marksman`, `elite_guard`, `breakthrough`,
//! `forward_observers`, `coincidence_rangefinding`, `long_range`, `drop_tanks`,
//! `wolfpack`, `expert_crew`, `depredation`, `tactical_maintenance`).
//!
//! Why:
//! - `BasicAi::prepare_unit_formations` ranks military promotions solely by
//!   `g.rules.promotions[name].effects.values().map(|v| v.abs()).sum()`.
//! - In `data/promotions.json`, game-deciding Tier-4 promotions (`expert_marksman`
//!   extra attack, `elite_guard` extra attack, `breakthrough` extra attack,
//!   `forward_observers` +1 Siege range, `coincidence_rangefinding` +1 Naval
//!   range, `long_range` +2 Bomber range, `wolfpack` extra Sub attack) carry
//!   `effects = None` (score `0.0`), and `expert_crew` (move-and-shoot Siege),
//!   `depredation` (1-MP pillage), and `tactical_maintenance` (Bomber heal
//!   after attack) score `1.0` — causing the AI to systematically skip the
//!   strongest promotions in Civilization VI!
//!
//! Runs right before `advanced_units` (leaving Apostle and Rock Band
//! promotions untouched). Uses only own units and standard Civ VI promotion
//! rules. Opt-in (`promotions_pick_tactical_branch_and_heal = false`) and
//! gated on `self.plays_planning_rules()`.

use super::*;
use crate::shared_sort::SharedSort;

impl AdvancedAi {
    /// Score a military promotion by real Civ VI tactical impact, falling back
    /// to numeric effect sum for unknown/modded promotions.
    pub(super) fn tactical_promotion_score(g: &Game, promotion: Name) -> f64 {
        let curated = match promotion.as_str() {
            // Tier-4 game-changers (+1 attack/turn or +1/+2 range) — `effects` is empty in JSON!
            "expert_marksman"
            | "elite_guard"
            | "breakthrough"
            | "forward_observers"
            | "coincidence_rangefinding" => 1_000.0,
            "long_range" | "wolfpack" => 950.0,
            "drop_tanks" => 900.0,

            // Elite mobility / attack / sustain unlocks (`effects` is only 1.0 in JSON!).
            "expert_crew" | "tactical_maintenance" => 850.0,
            "depredation" => 800.0,
            "supply_fleet" | "auxiliary_ships" | "ground_crews" => 520.0,
            "commando" | "helmsman" | "pursuit" | "swift_keel" | "redeploy" => 420.0,

            // High-value city/district siege & anti-city promotions.
            "shells" | "rolling_barrage" | "urban_warfare" => 480.0,
            "incendiaries" | "bombardment" => 430.0,

            // Premier combat-strength tier-1/2 branch anchors.
            "battlecry" | "tortoise" | "volley" | "garrison" | "crew_weapons" | "charge"
            | "barding" | "line_of_battle" | "preparatory_fire" | "close_air_support"
            | "strafe" | "tank_buster" | "dogfighting" => 360.0,
            "arrow_storm" | "shrapnel" | "grape_shot" | "marauding" | "rout" | "armor_piercing"
            | "reactive_armor" | "embolon" | "reinforced_hull" | "homing_torpedoes"
            | "box_formation" | "evasive_maneuvers" | "cockpit_armor" | "interceptor"
            | "echelon" | "thrust" | "schiltron" | "caparison" | "coursers" => 310.0,

            // Moderate / situational promotions.
            "zweihander"
            | "emplacement"
            | "suppression"
            | "double_envelopment"
            | "square"
            | "choke_points"
            | "hold_the_line"
            | "convoy"
            | "torpedo_bomber"
            | "advanced_rangefinding"
            | "spiking_the_guns"
            | "loot"
            | "boarding" => 200.0,
            "amphibious" | "escort_mobility" | "rutter" | "silent_running" | "observation"
            | "proximity_fuses" | "creeping_attack" | "superfortress" => 120.0,
            _ => 0.0,
        };
        if curated > 0.0 {
            curated
        } else {
            g.rules
                .promotions
                .get(promotion)
                .map(|spec| spec.effects.values().map(|v| v.abs()).sum::<f64>())
                .unwrap_or(0.0)
        }
    }

    /// Promote eligible military units using Civ VI tactical promotion values,
    /// processing wounded units first so they immediately receive their +50 HP
    /// combat heal. Leaves Apostle and Rock Band promotions untouched. Exact
    /// no-op when the gene is off or `!self.plays_planning_rules()`.
    pub(super) fn promote_military_units_tactically(&self, g: &mut Game, pid: usize) {
        if !self.promotions_pick_tactical_branch_and_heal
            || !self.plays_planning_rules()
            || !g.players[pid].is_major()
        {
            return;
        }
        let mut candidates: Vec<(i32, u32)> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = g.units.get(&uid)?;
                if unit.moves_left <= 0.0 {
                    return None;
                }
                let spec = g.rules.units.get(unit.kind)?;
                if spec.class != "military" {
                    return None;
                }
                Some((unit.hp, uid))
            })
            .collect();
        // Wounded units promote first (receiving +50 HP heal); deterministic tiebreak by uid.
        candidates.sort_by_key_shared(|&(hp, uid)| (hp, uid));

        for (_, uid) in candidates {
            let offered = g.available_promotions(uid);
            if offered.is_empty() {
                continue;
            }
            let Some(best) = offered.into_iter().max_by(|a, b| {
                Self::tactical_promotion_score(g, *a)
                    .total_cmp(&Self::tactical_promotion_score(g, *b))
                    .then_with(|| b.cmp(a))
            }) else {
                continue;
            };
            let _ = g.apply(
                pid,
                &Action::Promote {
                    unit: uid,
                    promotion: best,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests;
