//! `research-prices-improvement-yields`: price empire-wide tile improvement
//! yield upgrades from `TechSpec::effects` (Technologies and Civics) against
//! the empire's standing unpillaged improvements.
//!
//! Shipped `AdvancedAi::tech_value` and `AdvancedAi::civic_value` read unit,
//! building, district, project, and new-improvement unlocks, but never read
//! `spec.effects` for bonuses to already-built improvements:
//! - `mine_production` (Apprenticeship +1, Industrialization +1, Smart Materials +1)
//! - `lumber_mill_production` (Steel +1, Cybernetics +1)
//! - `quarry_production` (Gunpowder +1, Rocketry +1, Predictive Systems +1)
//! - `pasture_food` / `pasture_production` (Stirrups, Replaceable Parts, Robotics)
//! - `farm_pair_adjacency_food` / `farm_adjacency_food` (Feudalism, Replaceable Parts)
//! - `plantation_food` / `plantation_gold` (Feudalism, Scientific Theory, Globalization)
//! - `camp_food` / `camp_production` / `camp_gold` (Mercantilism, Synthetic Materials)
//! - `fishing_boats_food` / `fishing_boats_gold` / `fishing_boats_production`
//!   (Cartography, Colonialism, Plastics)
//! - `oil_improvement_production` (Predictive Systems)
//!
//! This module is 100% data-driven from `spec.effects` and reads only the
//! player's own cities' tiles.

use super::*;

/// Value weight per weighted empire yield point gained immediately on research
/// completion (aligned with `tech_value`'s 10–14x building/improvement scale).
const IMPROVEMENT_UPGRADE_YIELD_SCALE: f64 = 10.0;

/// Ceiling so a huge tile count strongly prioritizes high-payoff economic
/// nodes like Apprenticeship and Industrialization without eclipsing a late
/// victory beeline (`+900`).
const IMPROVEMENT_UPGRADE_CAP: f64 = 240.0;

impl AdvancedAi {
    /// Additional `tech_value` / `civic_value` credit from standing unpillaged
    /// empire improvements upgraded by `spec.effects`. Zero when OFF or on
    /// frozen/legacy chairs.
    pub(super) fn research_improvement_yield_bonus(
        &self,
        g: &Game,
        pid: usize,
        spec: &crate::rules::TechSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.research_prices_improvement_yields
            || !self.plays_planning_rules()
            || spec.effects.is_empty()
        {
            return 0.0;
        }
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let mine_prod = eff("mine_production");
        let quarry_prod = eff("quarry_production");
        let lumber_prod = eff("lumber_mill_production");
        let pasture_food = eff("pasture_food");
        let pasture_prod = eff("pasture_production");
        let plantation_food = eff("plantation_food");
        let plantation_gold = eff("plantation_gold");
        let camp_food = eff("camp_food");
        let camp_prod = eff("camp_production");
        let camp_gold = eff("camp_gold");
        let boats_food = eff("fishing_boats_food");
        let boats_gold = eff("fishing_boats_gold");
        let boats_prod = eff("fishing_boats_production");
        let oil_prod = eff("oil_improvement_production");
        let farm_pair = eff("farm_pair_adjacency_food");
        let farm_adj = eff("farm_adjacency_food");

        if mine_prod == 0.0
            && quarry_prod == 0.0
            && lumber_prod == 0.0
            && pasture_food == 0.0
            && pasture_prod == 0.0
            && plantation_food == 0.0
            && plantation_gold == 0.0
            && camp_food == 0.0
            && camp_prod == 0.0
            && camp_gold == 0.0
            && boats_food == 0.0
            && boats_gold == 0.0
            && boats_prod == 0.0
            && oil_prod == 0.0
            && farm_pair == 0.0
            && farm_adj == 0.0
        {
            return 0.0;
        }

        let mut gain = Yields::default();
        let mut farms: Vec<Pos> = Vec::new();
        for city in g.cities.values().filter(|c| c.owner == pid) {
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.pillaged {
                    continue;
                }
                let Some(imp) = tile.improvement else {
                    continue;
                };
                match imp.as_str() {
                    "mine" => gain.production += mine_prod,
                    "quarry" => gain.production += quarry_prod,
                    "lumber_mill" => gain.production += lumber_prod,
                    "pasture" => {
                        gain.food += pasture_food;
                        gain.production += pasture_prod;
                    }
                    "plantation" => {
                        gain.food += plantation_food;
                        gain.gold += plantation_gold;
                    }
                    "camp" => {
                        gain.food += camp_food;
                        gain.production += camp_prod;
                        gain.gold += camp_gold;
                    }
                    "fishing_boats" => {
                        gain.food += boats_food;
                        gain.gold += boats_gold;
                        gain.production += boats_prod;
                    }
                    "oil_well" | "offshore_oil_rig" => {
                        gain.production += oil_prod;
                    }
                    "farm" if farm_pair > 0.0 || farm_adj > 0.0 => {
                        farms.push(pos);
                    }
                    _ => {}
                }
            }
        }
        if !farms.is_empty() && (farm_pair > 0.0 || farm_adj > 0.0) {
            let has_pair_already =
                g.tree_effect(pid, crate::name!("farm_pair_adjacency_food")) > 0.0;
            for &pos in &farms {
                let neighbors = g
                    .nbrs(pos)
                    .into_iter()
                    .filter(|nbr| {
                        g.map.get(*nbr).is_some_and(|t| {
                            !t.pillaged && t.improvement == Some(crate::name!("farm"))
                        })
                    })
                    .count();
                if farm_adj > 0.0 {
                    let prev = if has_pair_already {
                        (neighbors / 2) as f64
                    } else {
                        0.0
                    };
                    gain.food += ((neighbors as f64) * farm_adj - prev).max(0.0);
                } else if farm_pair > 0.0 {
                    gain.food += (neighbors / 2) as f64 * farm_pair;
                }
            }
        }
        (self.yield_value(gain, strategy) * IMPROVEMENT_UPGRADE_YIELD_SCALE)
            .clamp(0.0, IMPROVEMENT_UPGRADE_CAP)
    }
}

#[cfg(test)]
mod tests;
