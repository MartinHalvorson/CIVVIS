//! `patronage-prices-named-great-people`: replace the raw
//! `person.effects.values().sum() * 12.0` Great Person patronage formula in
//! `AdvancedAi::great_person_patronage` with board-scaled, strategy-aware
//! effect valuation and rival-snipe urgency.
//!
//! Why:
//! - In `src/ai/advanced.rs`, `person.effects.values().sum::<f64>() * 12.0`
//!   scores a `gold: 100` Merchant at `1200.0` while permanent empire
//!   multipliers score pennies: James Watt (`factories_production: 2` -> 24),
//!   Hypatia (`libraries_science: 1` -> 24), Isaac Newton
//!   (`universities_science: 2` -> 48), Albert Einstein
//!   (`research_labs_science: 4` -> 60), Leonardo da Vinci
//!   (`workshops_culture: 3` -> 48), Grace Hopper (`free_technologies: 2` ->
//!   24), Adam Smith (`governor_titles: 1` -> 12), Zheng He / Marco Polo /
//!   Zhang Qian (`trade_capacity: 1` -> 12), and Mary Katherine Goddard
//!   (`diplomatic_visibility: 1` -> 12).
//! - Non-Science seats also never raise their patronage closeness limit when a
//!   met rival is closing on an S-tier Great Person.
//!
//! Uses only own cities, districts, buildings, strategic rates, public Great
//! Person roster, and met rivals' public Great People progress (`Player::gpp`).
//! Opt-in; off by default; `self.plays_planning_rules()` gated.

use super::*;
use crate::rules::GreatPersonSpec;

/// Effect score floor marking an S-tier Great Person worth actively sniping
/// ahead of a closing rival.
const S_TIER_GREAT_PERSON_FLOOR: f64 = 380.0;

impl AdvancedAi {
    /// Board-scaled, strategy-aware patronage value for `person`'s real
    /// `effects` map, replacing the raw `effects.values().sum() * 12.0` sum.
    pub(super) fn named_great_person_effect_value(
        &self,
        g: &Game,
        pid: usize,
        person: &GreatPersonSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        let cids = g.player_city_ids(pid);
        let cities = cids.len().max(1) as f64;
        let mut campuses = 0_usize;
        let mut izs = 0_usize;
        let mut building_wonder = false;
        let mut has_spaceport = false;
        for &cid in &cids {
            let city = &g.cities[&cid];
            if g.city_has_district_family(city, crate::name!("campus")) {
                campuses += 1;
            }
            if g.city_has_district_family(city, crate::name!("industrial_zone")) {
                izs += 1;
            }
            if g.city_has_district_family(city, crate::name!("spaceport")) {
                has_spaceport = true;
            }
            if matches!(city.queue.first(), Some(Item::Wonder { .. })) {
                building_wonder = true;
            }
        }
        let sci_scale = (campuses as f64).max(3.0).min(12.0);
        let iz_scale = (izs as f64).max(3.0).min(12.0);
        let science_lane = strategy == GrandStrategy::Science
            || self.victory_target == Some(VictoryTarget::Science)
            || has_spaceport
            || g.players[pid].techs.contains(&crate::name!("rocketry"));
        let culture_lane = strategy == GrandStrategy::Culture
            || self.victory_target == Some(VictoryTarget::Culture);
        let war_lane = strategy == GrandStrategy::Conquest
            || strategy == GrandStrategy::Recovery
            || g.at_war_with_a_major(pid);

        let mut total = 0.0_f64;
        for (key, &val) in &person.effects {
            total += match key.as_str() {
                // Permanent empire-wide building yield multipliers.
                "factories_production" => iz_scale * val * 68.0,
                "research_labs_science" => sci_scale * val * if science_lane { 55.0 } else { 38.0 },
                "universities_science" => sci_scale * val * if science_lane { 68.0 } else { 48.0 },
                "libraries_science" => sci_scale * val * if science_lane { 78.0 } else { 58.0 },
                "workshops_culture" => iz_scale * val * if culture_lane { 45.0 } else { 28.0 },
                // Instant core buildings & extra trade slots / policy / titles.
                "free_library" => 130.0 * val,
                "free_university" => 220.0 * val,
                "free_lighthouse" => 150.0 * val,
                "free_shipyard" => 230.0 * val,
                "free_technologies" => val * 280.0,
                "governor_titles" => val * 260.0,
                "trade_capacity" => val * 250.0,
                "free_trader" => val * 70.0,
                "envoys" => {
                    val * if strategy == GrandStrategy::Diplomacy {
                        105.0
                    } else {
                        75.0
                    }
                }
                "diplomatic_visibility" => val * if war_lane { 360.0 } else { 180.0 },
                // Space Race game-winners.
                "space_race_production" => {
                    if science_lane {
                        (val * 0.35).clamp(320.0, 1_100.0)
                    } else {
                        val * 0.03
                    }
                }
                "space_race_production_pct" => {
                    if science_lane {
                        val * 9.5
                    } else {
                        val * 0.6
                    }
                }
                "rocketry_boost" => (if science_lane { 200.0 } else { 55.0 }) * val,
                // Strategic fuel streams (critical for air/armor/power).
                "oil_per_turn" => {
                    let short = g.strategic_resource_rate(pid, "oil") < 3.0;
                    val * if short { 135.0 } else { 55.0 }
                }
                "coal_per_turn" => {
                    let short = g.strategic_resource_rate(pid, "coal") < 2.0;
                    val * if short { 110.0 } else { 45.0 }
                }
                // Culture & Tourism multipliers / Great Works.
                "campus_tourism" | "industrial_zone_tourism" => {
                    val * if culture_lane { 55.0 } else { 6.0 }
                }
                "trade_partner_tourism_pct" => val * if culture_lane { 22.0 } else { 2.5 },
                "great_work_writing" | "great_work_art" | "great_work_music" => {
                    val * if culture_lane { 150.0 } else { 35.0 }
                }
                "relics" => val * if culture_lane { 170.0 } else { 50.0 },
                // Wonders, boosts, and lump bursts (properly scaled!).
                "wonder_production" => {
                    val * if building_wonder {
                        1.4
                    } else if culture_lane || strategy == GrandStrategy::Diplomacy {
                        1.0
                    } else {
                        0.75
                    }
                }
                "ancient_classical_wonder_multiplier" => {
                    if building_wonder {
                        180.0
                    } else {
                        70.0
                    }
                }
                "tech_boosts" | "modern_tech_boosts" | "modern_atomic_tech_boosts" => {
                    val * if science_lane { 105.0 } else { 75.0 }
                }
                "science_per_natural_wonder"
                | "science_per_adjacent_mountain"
                | "science_per_rainforest"
                | "science_per_artifact" => (val * 0.45).clamp(80.0, 420.0),
                "science" => (val * 0.35).clamp(60.0, 450.0),
                "culture" => (val * if culture_lane { 0.40 } else { 0.25 }).clamp(50.0, 450.0),
                "gold" => val * 0.35,
                "faith" => {
                    val * if strategy == GrandStrategy::Religion {
                        0.65
                    } else {
                        0.35
                    }
                }
                // Military & naval combat boosts.
                "military_unit_production_pct" => val * if war_lane { 35.0 } else { 10.0 },
                "land_unit_formation" | "naval_unit_formation" => {
                    val * if war_lane { 190.0 } else { 65.0 }
                }
                "land_unit_promotion_level" | "naval_unit_promotion_level" => {
                    val * if war_lane { 110.0 } else { 35.0 }
                }
                "war_weariness_reduction_pct" => val * if war_lane { 5.0 } else { 1.0 },
                "destination_foreign_trade_gold" | "strategic_destination_trade_gold" => {
                    val * cities.min(8.0) * 14.0
                }
                "found_religion" => 400.0 * val,
                "great_person_points" => val * 1.5,
                _ => val * 8.0,
            };
        }
        total
    }

    /// Adjusted `(affinity, effect_value, close_limit)` for `person` inside
    /// `AdvancedAi::great_person_patronage`. Exact baseline values when the
    /// gene is off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn patronage_named_great_person_pricing(
        &self,
        g: &Game,
        pid: usize,
        kind: &str,
        person: &GreatPersonSpec,
        strategy: GrandStrategy,
        cost: f64,
        base_affinity: f64,
        base_limit: f64,
    ) -> (f64, f64, f64) {
        if !self.patronage_prices_named_great_people || !self.plays_planning_rules() {
            let effect_value = person.effects.values().sum::<f64>() * 12.0;
            return (base_affinity, effect_value, base_limit);
        }
        let effect_value = self.named_great_person_effect_value(g, pid, person, strategy);
        let mut affinity = base_affinity;
        let mut limit = base_limit;

        // Public Great People screen progress: check whether a met major rival
        // is closing in on recruiting this Great Person.
        let rival_close = cost > 0.0
            && g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && other.is_major()
                    && g.players[pid].met.contains(&other.id)
                    && other.gpp.get(kind).copied().unwrap_or(0.0) >= cost * 0.70
            });

        if effect_value >= S_TIER_GREAT_PERSON_FLOOR {
            affinity = affinity.max(500.0);
            limit = limit.max(if rival_close { 0.75 } else { 0.50 });
        } else if effect_value >= 240.0 && rival_close {
            affinity = affinity.max(360.0);
            limit = limit.max(0.50);
        }

        (affinity, effect_value, limit)
    }
}

#[cfg(test)]
#[path = "patronage_prices_named_great_people/tests.rs"]
mod tests;
