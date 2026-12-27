//! `buildings-price-board-and-housing-multipliers`: price unmodeled board-dependent
//! building tile yields, coastal Housing, Tourism multipliers, and non-Granary
//! Housing-cap relief inside `Item::Building`.
//!
//! Why:
//! - In `src/ai/advanced.rs` (`Item::Building`), `spec.yields`,
//!   `building_adjacency_yields`, and `spec.housing` are priced, leaving several
//!   high-leverage Gathering Storm building effects at `0.0`:
//!   - `water_mill`: `cereal_resource_food` (+1 Food per owned Wheat/Rice/Maize)
//!   - `lighthouse`: `coast_tile_food` (+1 Food per Coast/Lake) and
//!     `coastal_city_housing` (+2 Housing in coastal cities, missing from `spec.housing`)
//!   - `shipyard`: `unimproved_coast_production` (+1 Production per unimproved
//!     Coast/Lake — directly targets the +20% Production = +23 wins lever)
//!   - `seaport`: `coast_tile_gold` (+2 Gold per Coast/Lake) and
//!     `fleet_armada_production_pct`
//!   - `zoo`: `rainforest_marsh_science` (+1 Science per Rainforest/Marsh)
//!   - `aquarium`: `reef_science` (+1 Science per Reef) and
//!     `coast_resource_science` (+1 Science per coastal resource)
//!   - `stadium` / `aquatics_center`: `population_10_tourism`,
//!     `population_20_tourism`, `coastal_wonder_tourism`
//! - Furthermore, only `granary` receives the Housing-cap proximity bonus, even
//!   though `+2 Housing/city` is worth `+16 wins` and `sewer` (+2), coastal
//!   `lighthouse` (+3 total), `university` (+1), and `barracks`/`stable` (+1)
//!   also relieve stalled city growth.
//!
//! Uses only own city tiles, own buildings, own units, and standard Civ VI rules.
//! Opt-in (`buildings_price_board_and_housing_multipliers = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;

const MAX_BOARD_BUILDING_BONUS: f64 = 1_400.0;

impl AdvancedAi {
    /// Additive `Item::Building` score for board-dependent tile yields,
    /// coastal Housing, non-Granary Housing-cap relief, and Tourism/naval
    /// multipliers. Returns `0.0` when the gene is off or
    /// `!self.plays_planning_rules()`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn building_board_and_housing_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: Name,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
        housing_need: f64,
    ) -> f64 {
        if !self.buildings_price_board_and_housing_multipliers || !self.plays_planning_rules() {
            return 0.0;
        }
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);

        let cereal_food = eff("cereal_resource_food");
        let coast_food = eff("coast_tile_food");
        let coast_gold = eff("coast_tile_gold");
        let unimproved_coast_prod = eff("unimproved_coast_production");
        let coast_res_sci = eff("coast_resource_science");
        let reef_sci = eff("reef_science");
        let jungle_marsh_sci = eff("rainforest_marsh_science");
        let coastal_housing_eff = eff("coastal_city_housing");
        let pop10_tourism = eff("population_10_tourism");
        let pop20_tourism = eff("population_20_tourism");
        let coastal_wonder_tourism = eff("coastal_wonder_tourism");
        let fleet_prod_pct = eff("fleet_armada_production_pct");

        let is_coastal = g
            .nbrs(city.pos)
            .into_iter()
            .any(|nbr| g.map.get(nbr).is_some_and(|t| t.terrain == "coast"));
        let coastal_housing = if is_coastal { coastal_housing_eff } else { 0.0 };

        let needs_tile_scan = cereal_food > 0.0
            || coast_food > 0.0
            || coast_gold > 0.0
            || unimproved_coast_prod > 0.0
            || coast_res_sci > 0.0
            || reef_sci > 0.0
            || jungle_marsh_sci > 0.0
            || (coastal_wonder_tourism > 0.0 && strategy == GrandStrategy::Culture);

        let mut extra_yields = Yields::default();
        let mut extra_tourism = 0.0_f64;

        if needs_tile_scan {
            let workable_cap = (city.pop as usize + 2).max(3);
            let mut cereal_tiles = 0usize;
            let mut coast_tiles = 0usize;
            let mut unimproved_coast_tiles = 0usize;
            let mut coast_resource_tiles = 0usize;
            let mut reef_tiles = 0usize;
            let mut jungle_marsh_tiles = 0usize;
            let mut coastal_wonders = 0usize;

            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if cereal_food > 0.0
                    && tile
                        .resource
                        .is_some_and(|res| matches!(res.as_str(), "wheat" | "rice" | "maize"))
                {
                    cereal_tiles += 1;
                }
                if tile.terrain == "coast" || tile.terrain == "lake" {
                    coast_tiles += 1;
                    if tile.improvement.is_none()
                        && tile.district.is_none()
                        && tile.wonder.is_none()
                    {
                        unimproved_coast_tiles += 1;
                    }
                    if tile.resource.is_some() {
                        coast_resource_tiles += 1;
                    }
                }
                if tile.feature.is_some_and(|f| f == "reef") {
                    reef_tiles += 1;
                }
                if tile
                    .feature
                    .is_some_and(|f| f == "rainforest" || f == "marsh")
                {
                    jungle_marsh_tiles += 1;
                }
                if coastal_wonder_tourism > 0.0
                    && strategy == GrandStrategy::Culture
                    && tile.wonder.is_some()
                    && g.nbrs(pos)
                        .into_iter()
                        .any(|nbr| g.map.get(nbr).is_some_and(|nt| nt.terrain == "coast"))
                {
                    coastal_wonders += 1;
                }
            }

            extra_yields.food += cereal_food * (cereal_tiles.min(5) as f64) * 0.85;
            extra_yields.food += coast_food * (coast_tiles.min(workable_cap) as f64) * 0.70;
            extra_yields.production +=
                unimproved_coast_prod * (unimproved_coast_tiles.min(workable_cap) as f64) * 0.85;
            extra_yields.gold += coast_gold * (coast_tiles.min(workable_cap) as f64) * 0.70;
            extra_yields.science +=
                coast_res_sci * (coast_resource_tiles.min(workable_cap) as f64) * 0.85;
            extra_yields.science += reef_sci * (reef_tiles.min(workable_cap) as f64) * 0.85;
            extra_yields.science +=
                jungle_marsh_sci * (jungle_marsh_tiles.min(workable_cap) as f64) * 0.75;
            extra_tourism += coastal_wonder_tourism * (coastal_wonders as f64);
        }

        if strategy == GrandStrategy::Culture {
            if pop20_tourism > 0.0 && city.pop >= 18 {
                extra_tourism += pop20_tourism * if city.pop >= 20 { 1.0 } else { 0.6 };
            } else if pop10_tourism > 0.0 && city.pop >= 8 {
                extra_tourism += pop10_tourism * if city.pop >= 10 { 1.0 } else { 0.65 };
            }
        }

        let mut bonus = self.yield_value(extra_yields, strategy) * 42.0 + extra_tourism * 80.0;

        // Price coastal_city_housing (e.g. Lighthouse +2 Housing) with the same
        // Housing formula `Item::Building` already applies to `spec.housing`.
        if coastal_housing > 0.0 {
            bonus += coastal_housing * (22.0 + housing_need * 18.0);
        }

        // Extend Housing-cap relief beyond Granary to Sewer, coastal Lighthouse,
        // University, and Encampment tier-1 buildings when a city nears its cap.
        let total_housing = spec.housing + coastal_housing;
        if building != "granary" && total_housing >= 1.0 {
            let headroom = g.city_housing(city) - city.pop as f64;
            if headroom <= 1.5 {
                let urgency = if headroom <= 0.5 { 1.0 } else { 0.65 };
                bonus += (total_housing.min(3.0) * 90.0 * urgency).min(240.0);
            }
        }

        // Modest naval production multiplier for Seaport when fielding ships.
        if fleet_prod_pct > 0.0
            && (strategy == GrandStrategy::Domination || g.at_war_with_a_major(pid))
        {
            let naval_units = g
                .units
                .values()
                .filter(|u| {
                    u.owner == pid
                        && g.rules.units[u.kind].domain.as_deref() == Some("sea")
                        && g.rules.units[u.kind].class == "military"
                })
                .count();
            if naval_units >= 2 {
                bonus += 90.0;
            }
        }

        bonus.min(MAX_BOARD_BUILDING_BONUS)
    }
}

#[cfg(test)]
mod tests;
