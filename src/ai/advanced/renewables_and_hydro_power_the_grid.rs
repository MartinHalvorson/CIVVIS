//! `renewables-and-hydro-power-the-grid`: price Hydroelectric Dams and
//! renewable Power improvements (Geothermal Plants, Solar Farms, Wind Farms,
//! Offshore Wind Farms) by the powered city yields they unlock, clean
//! fuel/CO2 displacement, and Biosphere Tourism.
//!
//! **Why this matters.**
//! 1. Both `plant_reads_the_grid` and `power_switched_on` only inspect
//!    `power_generated` on fossil/nuclear power plants (`FUELLED_PLANTS`) and
//!    ignore `renewable_power_generated` (`hydroelectric_dam` = +6 clean
//!    Power). Cities without Coal/Oil/Uranium — or Diplomacy seats refusing
//!    fossil plants — leave Research Labs (+5 Science), Factories (+3 regional
//!    Production), Broadcast Centers (+4 Culture), and Stock Exchanges (+7
//!    Gold) dark even with a Dam ready.
//! 2. `builders.rs::improvement_value_with_appeal` values `geothermal_plant`
//!    (+4 Power), `solar_farm` (+2 Power), `wind_farm` (+2 Power), and
//!    `offshore_wind_farm` (+2 Power) purely by flat tile yields, giving zero
//!    credit for powering dark buildings, displacing scarce Coal/Oil burn, or
//!    generating Biosphere Tourism (`+200%` renewable Power and `+1` Tourism
//!    per Power -> +12 to +36 Tourism/turn per source).
//!
//! Off by default (`renewables_and_hydro_power_the_grid = false`) and gated on
//! `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;

fn building_powered_yields(spec: &BuildingSpec) -> Yields {
    let of = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
    Yields {
        food: of("powered_food"),
        production: of("powered_production"),
        gold: of("powered_gold"),
        science: of("powered_science"),
        culture: of("powered_culture"),
        faith: of("powered_faith"),
    }
}

/// Powered yields (`non-regional` in `city` plus `regional` buildings owned by
/// `city` whose powered half broadcasts across own cities in range) and
/// powered Amenities that switch on when `city` becomes powered.
fn city_powered_payload(g: &Game, pid: usize, city: &City) -> (Yields, f64) {
    let mut yields = Yields::default();
    let mut powered_amenities = 0.0;
    for name in &city.buildings {
        if city.pillaged_buildings.contains(name) {
            continue;
        }
        let Some(spec) = g.rules.buildings.get_interned(*name) else {
            continue;
        };
        let powered = building_powered_yields(spec);
        let amenity = spec.effects.get("powered_amenity").copied().unwrap_or(0.0);
        if spec.regional_range <= 0 {
            yields.add(powered);
            powered_amenities += amenity;
        } else if powered.total() > 0.0 || amenity > 0.0 {
            let origin = spec
                .district
                .and_then(|d| g.city_district_family_position(city, d))
                .unwrap_or(city.pos);
            let reach = g
                .player_city_ids(pid)
                .into_iter()
                .filter(|cid| g.wdist(origin, g.cities[cid].pos) <= spec.regional_range)
                .count()
                .max(1) as f64;
            yields.food += powered.food * reach;
            yields.production += powered.production * reach;
            yields.gold += powered.gold * reach;
            yields.science += powered.science * reach;
            yields.culture += powered.culture * reach;
            yields.faith += powered.faith * reach;
            powered_amenities += amenity * reach;
        }
    }
    (yields, powered_amenities)
}

/// Empire-wide `(renewable_power_multiplier, renewable_power_tourism_per_power)`
/// from standing wonders (Biosphere: `+200%` power and `+1` Tourism per Power).
fn empire_renewable_wonder_effects(g: &Game, pid: usize) -> (f64, f64) {
    let mut pct = 0.0;
    let mut tourism_per_power = 0.0;
    for cid in g.player_city_ids(pid) {
        let city = &g.cities[&cid];
        for wonder in city.wonders.keys() {
            if let Some(spec) = g.rules.wonders.get(*wonder) {
                pct += spec
                    .effects
                    .get("renewable_power_pct")
                    .copied()
                    .unwrap_or(0.0);
                tourism_per_power += spec
                    .effects
                    .get("renewable_power_tourism")
                    .copied()
                    .unwrap_or(0.0);
            }
        }
    }
    (1.0 + pct / 100.0, tourism_per_power)
}

/// Active city governor bonus to renewable power (Reyna's `renewable_subsidizer`: +2).
fn city_governor_renewable_bonus(g: &Game, pid: usize, cid: u32) -> f64 {
    g.players[pid]
        .governor_roster
        .values()
        .filter(|gov| gov.city == Some(cid) && gov.disabled_until <= g.turn)
        .filter(|gov| gov.promotions.contains("renewable_subsidizer"))
        .count() as f64
        * 2.0
}

impl AdvancedAi {
    /// Additional `production_value` score for renewable-power buildings such
    /// as `hydroelectric_dam` (`renewable_power_generated > 0`). Zero with the
    /// gene off or when `plays_planning_rules()` is false.
    pub(super) fn renewable_power_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        spec: &BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.renewables_and_hydro_power_the_grid || !self.plays_planning_rules() || spec.wonder
        {
            return 0.0;
        }
        let base_power = spec
            .effects
            .get("renewable_power_generated")
            .copied()
            .unwrap_or(0.0);
        if base_power <= 0.0 {
            return 0.0;
        }

        let (wonder_mult, tourism_per_power) = empire_renewable_wonder_effects(g, pid);
        let effective_power =
            (base_power + city_governor_renewable_bonus(g, pid, city.id)) * wonder_mult;

        let demand = g.city_power_demand(city);
        let supply = g.city_power_supply(city);
        let deficit = (demand - supply).max(0.0);
        let diplo_clean = strategy == GrandStrategy::Diplomacy
            || self.diplomatic_lane_refuses_fossil_power("coal_power_plant");
        let burning_fuel = g.players[pid].power_fuel_consumed.values().sum::<f64>() > 0.0;
        let fuel_tight = g.strategic_resource_rate(pid, "oil") < 2.0
            || g.strategic_resource_rate(pid, "coal") < 2.0;

        let mut bonus = 0.0;
        if deficit > 1e-9 {
            let (switched, powered_amenities) = city_powered_payload(g, pid, city);
            let unlocked_value =
                self.yield_value(switched, strategy) * 42.0 + powered_amenities * 35.0;
            if supply + effective_power + 1e-9 >= demand {
                bonus += unlocked_value + effective_power * 24.0;
            } else {
                let share = (effective_power / deficit).clamp(0.0, 1.0);
                bonus += unlocked_value * share * 0.50 + effective_power * 16.0;
            }
        } else if demand > 0.0 && (burning_fuel || diplo_clean) {
            // Displacing Coal/Oil burn frees strategic fuel for military units
            // and protects Diplomatic Favor from CO2 penalties.
            let covered = effective_power.min(demand);
            let rate = if diplo_clean || fuel_tight {
                42.0
            } else {
                26.0
            };
            bonus += covered * rate;
        } else if diplo_clean {
            // Diplomacy seats refuse fossil plants: pre-powering a city with
            // major late-game districts prepares it cleanly for Labs/Broadcast
            // Centers/Factories/Stock Exchanges.
            let has_power_district = city.districts.keys().any(|d| {
                matches!(
                    g.district_family(*d).as_str(),
                    "campus" | "industrial_zone" | "theater_square" | "commercial_hub"
                )
            });
            if has_power_district {
                bonus += effective_power * 18.0;
            }
        }

        if tourism_per_power > 0.0 {
            let tourism = effective_power * tourism_per_power;
            let weight = if strategy == GrandStrategy::Culture {
                80.0
            } else {
                20.0
            };
            bonus += tourism * weight;
        }

        bonus
    }

    /// Additional `improvement_value_with_appeal` score for renewable-power
    /// Builder improvements (`geothermal_plant`, `solar_farm`, `wind_farm`,
    /// `offshore_wind_farm`). Zero with the gene off or when
    /// `plays_planning_rules()` is false.
    pub(super) fn renewable_power_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.renewables_and_hydro_power_the_grid || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(spec) = g.rules.improvements.get(improvement) else {
            return 0.0;
        };
        let base_power = spec.effects.get("power").copied().unwrap_or(0.0);
        if base_power <= 0.0 {
            return 0.0;
        }
        let Some(city) = g.map.tiles[&pos]
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|city| city.owner == pid)
        else {
            return 0.0;
        };

        let gov_bonus = if matches!(
            improvement,
            "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant"
        ) {
            city_governor_renewable_bonus(g, pid, city.id)
        } else {
            0.0
        };
        let (wonder_mult, tourism_per_power) = empire_renewable_wonder_effects(g, pid);
        let effective_power = (base_power + gov_bonus) * wonder_mult;

        let demand = g.city_power_demand(city);
        let supply = g.city_power_supply(city);
        let deficit = (demand - supply).max(0.0);
        let diplo_clean = strategy == GrandStrategy::Diplomacy
            || self.diplomatic_lane_refuses_fossil_power("coal_power_plant");
        let burning_fuel = g.players[pid].power_fuel_consumed.values().sum::<f64>() > 0.0;
        let fuel_tight = g.strategic_resource_rate(pid, "oil") < 2.0
            || g.strategic_resource_rate(pid, "coal") < 2.0;

        let mut bonus = 0.0;
        if deficit > 1e-9 {
            let (switched, powered_amenities) = city_powered_payload(g, pid, city);
            let unlocked = self.yield_value(switched, strategy) + powered_amenities * 2.5;
            if supply + effective_power + 1e-9 >= demand {
                bonus += unlocked * 1.8 + effective_power * 4.0;
            } else {
                let share = (effective_power / deficit).clamp(0.0, 1.0);
                bonus += unlocked * share * 1.1 + effective_power * 2.5;
            }
        } else if demand > 0.0 && (burning_fuel || diplo_clean) {
            let covered = effective_power.min(demand);
            let rate = if diplo_clean || fuel_tight { 4.0 } else { 2.0 };
            bonus += covered * rate;
        }

        if tourism_per_power > 0.0 {
            let tourism = effective_power * tourism_per_power;
            let weight = if strategy == GrandStrategy::Culture {
                35.0
            } else {
                6.0
            };
            bonus += tourism * weight;
        }

        bonus
    }
}

#[cfg(test)]
mod tests;
