//! `promotions-follow-combat-tree`: general Civ VI tournament military
//! promotion tree valuation across every combat class and victory lane.
//!
//! **Why (`src/ai/advanced.rs::promotion_value` + Series 3 live telemetry).**
//! - Stock `promotion_value` weights every `defend_*` / `*_defense` effect by
//!   `3.0 * amount` and every offensive effect by `3.5 * amount`, falling back
//!   to `2.0 * amount` for unrecognized effect keys. That creates severe
//!   systematic distortions across almost every Civ VI military promotion tree:
//!   1. **Ranged (Archers, Crossbowmen, Field Cannons, Machine Guns):**
//!      `garrison` (`district_defense: +10` = 30.0) ALWAYS beats `volley`
//!      (`ranged_vs_land: +5` = 17.5) and `emplacement` (`defend_city_attack:
//!      +10` = 30.0) ALWAYS beats `arrow_storm` (`ranged_vs_units: +7` = 24.5)
//!      — even in open-field warfare (observed directly in Series 3 Game 3,
//!      where CIVVIS Archers took Garrison over Volley). Taking `garrison`
//!      permanently locks the unit out of `arrow_storm` (+12 total ranged CS
//!      against every enemy unit!).
//!   2. **Siege (Catapults, Trebuchets, Bombards, Artillery, Rocket Artillery):**
//!      `grape_shot` (`+7` vs land = 24.5) beats `crew_weapons` (`+7` defending
//!      all attacks = 21.0) outside active wall sieges, permanently locking
//!      siege guns out of `shells` (`+10` vs district defenses / walls).
//!   3. **Light Cavalry (Horsemen, Coursers, Cavalry, Helicopters):**
//!      `depredation` (`pillage_cost: 1`, 1-MP pillaging — one of the strongest
//!      tempo/healing promotions in Civ VI) scores only `14.0`, losing to
//!      `double_envelopment` (36.0), `escort_mobility` (32.0), and `pursuit`
//!      (20.0).
//!   4. **Melee (Warriors, Swordsmen, Men-at-Arms, Musketmen, Infantry):**
//!      `urban_warfare` (`district_melee: +10` — +10 CS attacking cities and
//!      districts) hits the fallback `_ => 2.0` (only `20.0`), losing to
//!      `zweihander` (`24.5`), `tortoise` (`30.0`), and `commando` (`34.0`).
//!   5. **Air Bombers & Fighters:**
//!      `tactical_maintenance` (`heal_after_attack: 1` — heals every turn even
//!      after bombing) and `ground_crews` (`heal_on_patrol: 1`) hit `_ => 2.0`
//!      (only `2.0` points, dead last!). Worse, `torpedo_bomber` (`air_vs_naval:
//!      +17` = 34.0) ALWAYS beats `close_air_support` (`air_vs_land: +12` = 24.0)
//!      even on land campaigns, permanently locking Bombers out of `long_range`
//!      (`+2 Range`)!
//!
//! **The rule (100% Civ VI tournament-legal, class- & tree-aware).**
//! - Hooks into `promotion_value` (`src/ai/advanced.rs`) for military combat
//!   classes only (leaving Rock Bands, Apostles, Spies, and non-combat trees
//!   untouched). Exact no-op when off.
//! - Prices previously unmapped high-impact effects (`district_melee`,
//!   `heal_after_attack`, `heal_on_patrol`, `heal_enemy_territory`,
//!   `heal_neutral_territory`, `air_vs_land`, `air_vs_naval`, `pillage_cost`)
//!   and adds lookahead tree-unlock value for key branch openers (`volley ->
//!   arrow_storm`, `crew_weapons -> shells`, `caparison -> depredation`,
//!   `close_air_support -> long_range`, `bombardment -> rolling_barrage`).
//! - Preserves defensive adaptations under `GrandStrategy::Recovery` (keeping
//!   `garrison` and `tortoise` high when fighting a defensive survival war).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

impl AdvancedAi {
    /// Class- and tree-aware promotion value for military combat units.
    /// Returns `None` when the gene is off or for non-military promotion trees
    /// (Rock Bands, Apostles, Scouts) so stock scoring handles them unchanged.
    pub(super) fn combat_tree_promotion_value(
        &self,
        g: &Game,
        name: &str,
        strategy: GrandStrategy,
    ) -> Option<f64> {
        if !self.promotions_follow_combat_tree || !self.plays_planning_rules() {
            return None;
        }
        let promotion = g.rules.promotions.get(name)?;
        if !matches!(
            promotion.class.as_str(),
            "melee"
                | "ranged"
                | "heavy_cavalry"
                | "light_cavalry"
                | "anti_cavalry"
                | "siege"
                | "naval_melee"
                | "naval_ranged"
                | "naval_raider"
                | "air_bomber"
                | "air_fighter"
        ) {
            return None;
        }

        let offensive_posture = strategy != GrandStrategy::Recovery;
        let mut value = promotion.tier as f64 * 4.0;
        for (effect, amount) in &promotion.effects {
            let weight = match effect.as_str() {
                // Tier-4 / Tier-3 game-changers: Double Attack, +Range, Move&Shoot.
                "extra_attacks" => 95.0,
                "range" => 65.0,
                "attack_after_move" => 58.0,
                "move_after_attack" => 46.0,
                // Sustained combat & tempo engines previously mispriced at 2.0-14.0.
                "heal_after_attack" => 68.0,
                "pillage_cost" => 56.0,
                "heal_on_patrol" => 46.0,
                "heal_anywhere" => 42.0,
                "heal_enemy_territory" => 4.2,
                "heal_neutral_territory" => 2.2,
                // City/district & ranged firepower.
                "district_melee" => 4.6,
                "ranged_vs_units" => 5.6,
                "ranged_vs_land" => 5.4,
                "ranged_vs_district" => 4.6,
                "air_vs_land" => 3.8,
                "air_vs_naval" => 1.8,
                "attack_vs_melee_ranged" => {
                    if strategy == GrandStrategy::Conquest {
                        4.8
                    } else {
                        3.8
                    }
                }
                "district_defense" => {
                    if offensive_posture {
                        2.1
                    } else {
                        3.5
                    }
                }
                "defend_city_attack" => {
                    if offensive_posture {
                        2.2
                    } else {
                        3.0
                    }
                }
                "defend_all" => 4.2,
                "defend_ranged" => 3.2,
                "movement" => 24.0,
                "zone_of_control" => 26.0,
                "escort_mobility" => 22.0,
                "support_multiplier" | "flanking_multiplier" => 15.0,
                "sight" | "see_through_woods" => 16.0,
                "scale_cliffs" | "amphibious" => 14.0,
                "combat_all" => 4.5,
                eff if eff.starts_with("attack_")
                    || eff.starts_with("ranged_")
                    || eff.starts_with("siege_")
                    || eff.starts_with("vs_") =>
                {
                    3.5
                }
                eff if eff.starts_with("defend_") || eff.ends_with("_defense") => 3.0,
                _ => 2.0,
            };
            value += weight * amount;
        }

        // Branch-opener lookahead bonuses for Civ VI's defining promotion lines:
        // taking these unlocks the highest-impact Tier 2/3 follow-ups.
        value += match name {
            // Ranged: Volley (+5) -> Arrow Storm (+7 = +12 permanent ranged CS).
            "volley" if offensive_posture => 10.0,
            "arrow_storm" => 12.0,
            // Siege: Crew Weapons (+7 def all) unlocks Shells (+10 vs walls).
            "crew_weapons" => 10.0,
            "shells" => 12.0,
            // Light Cavalry: Caparison unlocks Depredation (1-MP pillage).
            "caparison" => 12.0,
            "depredation" => 12.0,
            // Air Bomber: Close Air Support unlocks Long Range (+2 range!).
            "close_air_support" => 16.0,
            // Naval Ranged: Bombardment -> Rolling Barrage (+17 vs coastal cities).
            "bombardment" => 8.0,
            "rolling_barrage" => 10.0,
            _ => 0.0,
        };

        let scaled = match strategy {
            GrandStrategy::Conquest => value * 1.18,
            GrandStrategy::Recovery => {
                value
                    + promotion
                        .effects
                        .iter()
                        .filter(|(effect, _)| {
                            effect.starts_with("defend_") || effect.ends_with("_defense")
                        })
                        .map(|(_, amount)| *amount * 1.5)
                        .sum::<f64>()
            }
            _ => value,
        };
        Some(scaled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_game() -> Game {
        Game::new_full(2, 24, 16, 943_101, 200, 0, false)
    }

    #[test]
    fn off_by_default_preserves_stock_promotion_values() {
        let g = test_game();
        let ai = AdvancedAi::new();
        assert!(!ai.promotions_follow_combat_tree);
        assert!(!AdvancedAi::legacy().promotions_follow_combat_tree);
        assert_eq!(
            ai.combat_tree_promotion_value(&g, "volley", GrandStrategy::Expansion),
            None
        );
        // Stock ranks Garrison above Volley even outside Recovery.
        assert!(
            ai.promotion_value(&g, "garrison", GrandStrategy::Expansion)
                > ai.promotion_value(&g, "volley", GrandStrategy::Expansion)
        );
    }

    #[test]
    fn ranged_prefers_volley_and_arrow_storm_on_offense_and_garrison_in_recovery() {
        let g = test_game();
        let mut ai = AdvancedAi::new();
        ai.enable_promotions_follow_combat_tree();

        assert!(
            ai.promotion_value(&g, "volley", GrandStrategy::Expansion)
                > ai.promotion_value(&g, "garrison", GrandStrategy::Expansion),
            "Volley (+5 vs land -> Arrow Storm) beats Garrison in open-field play"
        );
        assert!(
            ai.promotion_value(&g, "arrow_storm", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "emplacement", GrandStrategy::Conquest),
            "Arrow Storm (+7 vs all units) beats Emplacement"
        );
        assert!(
            ai.promotion_value(&g, "garrison", GrandStrategy::Recovery)
                > ai.promotion_value(&g, "volley", GrandStrategy::Recovery),
            "Recovery survival defense still prioritizes Garrison"
        );
    }

    #[test]
    fn siege_cavalry_melee_and_bomber_trees_pick_high_impact_branches() {
        let g = test_game();
        let mut ai = AdvancedAi::new();
        ai.enable_promotions_follow_combat_tree();

        // Siege: Crew Weapons -> Shells beats Grape Shot -> Shrapnel.
        assert!(
            ai.promotion_value(&g, "crew_weapons", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "grape_shot", GrandStrategy::Conquest)
        );
        assert!(
            ai.promotion_value(&g, "shells", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "shrapnel", GrandStrategy::Conquest)
        );
        // Light Cavalry: Caparison -> Depredation (1-MP pillage) beats flanking.
        assert!(
            ai.promotion_value(&g, "caparison", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "coursers", GrandStrategy::Conquest)
        );
        assert!(
            ai.promotion_value(&g, "depredation", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "double_envelopment", GrandStrategy::Conquest)
        );
        // Melee: Urban Warfare (+10 in districts) beats Zweihander.
        assert!(
            ai.promotion_value(&g, "urban_warfare", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "zweihander", GrandStrategy::Conquest)
        );
        // Air Bomber: Close Air Support (unlocks Long Range) beats Torpedo Bomber,
        // and Tactical Maintenance (heal after attack) beats defensive tier-1 picks.
        assert!(
            ai.promotion_value(&g, "close_air_support", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "torpedo_bomber", GrandStrategy::Conquest)
        );
        assert!(
            ai.promotion_value(&g, "tactical_maintenance", GrandStrategy::Conquest)
                > ai.promotion_value(&g, "box_formation", GrandStrategy::Conquest)
        );
    }
}
