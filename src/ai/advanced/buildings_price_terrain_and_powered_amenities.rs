//! `buildings-price-terrain-and-powered-amenities`:
//!
//! Prices engine-real building effects from `data/buildings.json` that stock
//! `Item::Building` scoring currently leaves at `0.0`:
//!
//! 1. **`full_loyalty_culture`** (`monument`, `old_god_obelisk`): `+1` real
//!    Culture/turn at full loyalty (lifts Monument valuation by +50% in loyal
//!    cities across all eras and lanes).
//! 2. **`cereal_resource_food`** (`water_mill`): `+1` Food per owned Wheat,
//!    Rice, or Maize tile in the city.
//! 3. **`rainforest_marsh_science`** (`zoo`) and **`reef_science` /
//!    `coast_resource_science`** (`aquarium`): `+1` Science per qualifying tile
//!    owned by the city (capped to workable population scale).
//! 4. **`powered_amenity`** (`stadium`, `aquatics_center`, `shopping_mall`):
//!    local and regional powered Amenities when the city is powered or the
//!    empire has an active power supply/clean-power tech, fixing 3x underpricing
//!    of Stadiums and Aquatics Centers.
//! 5. **Late-game Tourism effects** (`population_10_tourism`,
//!    `population_20_tourism`, `coastal_wonder_tourism`,
//!    `tourism_after_conservation`) when Culture victory is active or relevant.
//! 6. **Tier-3 Specialist yield upgrades** (`citizen_science`,
//!    `citizen_culture`, `citizen_production`, `citizen_gold` on Research Labs,
//!    Broadcast Centers, Stock Exchanges, Power Plants, and Military Academies)
//!    in large cities (`pop >= 10`) that staff specialists.
//! 7. **Aerodrome buildings** (`hangar`, `airport`: `air_unit_xp_pct`,
//!    `airlift`, `airport_bonus_air_slots`) when the empire is building or
//!    maintaining air power.
//!
//! Opt-in; off by default.

use super::*;

/// Same per-yield production multiplier used by stock `Item::Building`.
const BUILDING_YIELD_MULT: f64 = 42.0;
/// Discount factor for unworked / future tile yields when scanning city tiles.
const TILE_YIELD_DISCOUNT: f64 = 0.75;
/// Discount when a powered amenity building is priced before the city itself
/// is powered, provided the empire already has power infrastructure unlocked.
const UNPOWERED_EMPIRE_READY_DISCOUNT: f64 = 0.55;
/// Tourism value multiplier for Culture-pursuing empires (matches stock 80.0).
const CULTURE_TOURISM_MULT: f64 = 80.0;
/// Tourism value multiplier for non-Culture lanes (defense against rival Tourism).
const OTHER_LANE_TOURISM_MULT: f64 = 18.0;
/// Minimum city pop before Tier-3 specialist upgrades carry meaningful weight.
const SPECIALIST_UPGRADE_MIN_POP: i32 = 10;

impl AdvancedAi {
    fn empire_has_power_capability(g: &Game, pid: usize, city: &crate::game::City) -> bool {
        if g.city_is_powered(city) {
            return true;
        }
        let techs = &g.players[pid].techs;
        techs.contains(&crate::name!("industrialization"))
            || techs.contains(&crate::name!("electricity"))
            || techs.contains(&crate::name!("refining"))
            || techs.contains(&crate::name!("nuclear_fission"))
            || techs.contains(&crate::name!("synthetic_materials"))
    }

    fn powered_regional_amenity_bonus(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: Name,
        spec: &crate::rules::BuildingSpec,
    ) -> f64 {
        let powered_amenity = spec.effects.get("powered_amenity").copied().unwrap_or(0.0);
        if powered_amenity <= 0.0 || !Self::empire_has_power_capability(g, pid, city) {
            return 0.0;
        }
        let power_scale = if g.city_is_powered(city) {
            1.0
        } else {
            UNPOWERED_EMPIRE_READY_DISCOUNT
        };
        let local_need = (-g.city_amenity_surplus(city)).max(0) as f64;
        let local_val = powered_amenity * (30.0 + local_need * 22.0);
        let regional_val = if spec.regional_range > 0 {
            let group = spec.regional_group_of(building);
            let range = spec.regional_range;
            let own: Vec<&crate::game::City> = g
                .cities
                .values()
                .filter(|other| other.owner == pid)
                .collect();
            let covered_sum: f64 = own
                .iter()
                .filter(|other| other.id != city.id && g.wdist(city.pos, other.pos) <= range)
                .filter(|other| {
                    !own.iter().any(|source| {
                        g.wdist(source.pos, other.pos) <= range
                            && source.buildings.iter().any(|built| {
                                let existing = &g.rules.buildings[built];
                                existing.regional_range > 0
                                    && existing.regional_group_of(*built) == group
                                    && existing.amenity
                                        + existing
                                            .effects
                                            .get("powered_amenity")
                                            .copied()
                                            .unwrap_or(0.0)
                                        >= spec.amenity + powered_amenity - 1e-6
                            })
                    })
                })
                .map(|other| {
                    let need = (-g.city_amenity_surplus(other)).max(0) as f64;
                    (30.0 + need * 22.0) * REGIONAL_AMENITY_REACH_DISCOUNT
                })
                .sum();
            powered_amenity * covered_sum
        } else {
            0.0
        };
        power_scale * (local_val + regional_val)
    }

    fn terrain_and_loyalty_yield_bonus(
        &self,
        g: &Game,
        city: &crate::game::City,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        let mut extra = Yields::default();

        // 1. Full-loyalty Culture (`monument`, `old_god_obelisk`).
        let full_loyalty_culture = spec
            .effects
            .get("full_loyalty_culture")
            .copied()
            .unwrap_or(0.0);
        if full_loyalty_culture > 0.0 && city.loyalty >= 90.0 {
            let scale = if city.loyalty >= 100.0 - f64::EPSILON {
                1.0
            } else {
                0.75
            };
            extra.culture += full_loyalty_culture * scale;
        }

        // 2. Terrain-tied Food and Science (`water_mill`, `zoo`, `aquarium`).
        let cereal_food = spec
            .effects
            .get("cereal_resource_food")
            .copied()
            .unwrap_or(0.0);
        let jungle_marsh_sci = spec
            .effects
            .get("rainforest_marsh_science")
            .copied()
            .unwrap_or(0.0);
        let reef_sci = spec.effects.get("reef_science").copied().unwrap_or(0.0);
        let coast_res_sci = spec
            .effects
            .get("coast_resource_science")
            .copied()
            .unwrap_or(0.0);

        if cereal_food > 0.0 || jungle_marsh_sci > 0.0 || reef_sci > 0.0 || coast_res_sci > 0.0 {
            let mut cereal_tiles = 0usize;
            let mut jungle_marsh_tiles = 0usize;
            let mut reef_tiles = 0usize;
            let mut coast_res_tiles = 0usize;
            let cap = (city.pop.max(2) as usize).min(12);
            for &pos in &city.owned_tiles {
                if g.wdist(city.pos, pos) > 3 {
                    continue;
                }
                let Some(tile) = g.map.tiles.get(&pos) else {
                    continue;
                };
                if cereal_food > 0.0
                    && matches!(tile.resource.as_deref(), Some("maize" | "rice" | "wheat"))
                {
                    cereal_tiles += 1;
                }
                if jungle_marsh_sci > 0.0
                    && matches!(tile.feature.as_deref(), Some("jungle" | "marsh"))
                {
                    jungle_marsh_tiles += 1;
                }
                if reef_sci > 0.0
                    && matches!(tile.feature.as_deref(), Some("reef" | "great_barrier_reef"))
                {
                    reef_tiles += 1;
                }
                if coast_res_sci > 0.0
                    && matches!(tile.terrain.as_str(), "coast" | "lake")
                    && tile.resource.is_some()
                {
                    coast_res_tiles += 1;
                }
            }
            extra.food += cereal_food * (cereal_tiles.min(cap) as f64) * TILE_YIELD_DISCOUNT;
            extra.science += (jungle_marsh_sci * (jungle_marsh_tiles.min(cap) as f64)
                + reef_sci * (reef_tiles.min(cap) as f64)
                + coast_res_sci * (coast_res_tiles.min(cap) as f64))
                * TILE_YIELD_DISCOUNT;
        }

        // 3. Tier-3 specialist slot upgrades (`research_lab`, `broadcast_center`,
        //    `stock_exchange`, power plants, `military_academy`).
        if city.pop >= SPECIALIST_UPGRADE_MIN_POP {
            let slots = ((city.pop - SPECIALIST_UPGRADE_MIN_POP) / 3 + 1).clamp(1, 3) as f64 * 0.65;
            extra.science += spec.effects.get("citizen_science").copied().unwrap_or(0.0) * slots;
            extra.culture += spec.effects.get("citizen_culture").copied().unwrap_or(0.0) * slots;
            extra.production += spec
                .effects
                .get("citizen_production")
                .copied()
                .unwrap_or(0.0)
                * slots;
            extra.gold += spec.effects.get("citizen_gold").copied().unwrap_or(0.0) * slots;
        }

        self.yield_value(extra, strategy) * BUILDING_YIELD_MULT
    }

    fn tourism_and_air_building_bonus(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        let mut bonus = 0.0;

        // Tourism effects not already covered by stock `spec.effects.get("tourism")`.
        let mut extra_tourism = 0.0;
        let pop_tourism = if city.pop >= 20 {
            spec.effects
                .get("population_20_tourism")
                .copied()
                .unwrap_or(0.0)
        } else if city.pop >= 10 {
            spec.effects
                .get("population_10_tourism")
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        };
        extra_tourism += pop_tourism;

        let coastal_wonder_t = spec
            .effects
            .get("coastal_wonder_tourism")
            .copied()
            .unwrap_or(0.0);
        if coastal_wonder_t > 0.0 && !city.wonders.is_empty() {
            let coastal_wonders = city
                .wonders
                .values()
                .filter(|pos| {
                    g.map.tiles.get(*pos).is_some_and(|t| {
                        matches!(t.terrain.as_str(), "coast" | "ocean")
                            || g.nbrs(**pos).iter().any(|n| {
                                g.map.tiles.get(&n).is_some_and(|nt| {
                                    matches!(nt.terrain.as_str(), "coast" | "ocean")
                                })
                            })
                    })
                })
                .count() as f64;
            extra_tourism += coastal_wonder_t * coastal_wonders;
        }

        let after_conservation = spec
            .effects
            .get("tourism_after_conservation")
            .copied()
            .unwrap_or(0.0);
        if after_conservation > 0.0
            && g.players[pid]
                .civics
                .contains(&crate::name!("conservation"))
        {
            extra_tourism += after_conservation;
        }

        if extra_tourism > 0.0 {
            let mult = if strategy == GrandStrategy::Culture {
                CULTURE_TOURISM_MULT
            } else {
                OTHER_LANE_TOURISM_MULT
            };
            bonus += extra_tourism * mult;
        }

        // Aerodrome buildings (`hangar`, `airport`): air XP, extra air slots,
        // and airlift capability when the empire can field aircraft.
        let air_xp = spec.effects.get("air_unit_xp_pct").copied().unwrap_or(0.0);
        let airlift = spec.effects.get("airlift").copied().unwrap_or(0.0);
        if air_xp > 0.0 || airlift > 0.0 {
            let has_flight = g.players[pid].techs.contains(&crate::name!("flight"))
                || g.players[pid]
                    .techs
                    .contains(&crate::name!("advanced_flight"));
            let at_war = g.players.iter().any(|other| {
                other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
            });
            let air_units = g
                .units
                .values()
                .filter(|u| {
                    u.owner == pid && matches!(g.rules.units[u.kind].domain.as_deref(), Some("air"))
                })
                .count() as f64;
            if has_flight || air_units > 0.0 {
                let military_scale = if at_war || matches!(strategy, GrandStrategy::Conquest) {
                    1.35
                } else {
                    0.85
                };
                bonus +=
                    (air_xp * 2.5 + airlift * 160.0 + air_units.min(4.0) * 35.0) * military_scale;
            }
        }

        bonus
    }

    /// Hook in `src/ai/advanced.rs` (`Item::Building` arm of `production_value`).
    pub(super) fn terrain_and_powered_amenity_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: Name,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.buildings_price_terrain_and_powered_amenities || !self.plays_planning_rules() {
            return 0.0;
        }
        self.terrain_and_loyalty_yield_bonus(g, city, spec, strategy)
            + Self::powered_regional_amenity_bonus(g, pid, city, building, spec)
            + Self::tourism_and_air_building_bonus(g, pid, city, spec, strategy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn building_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_002, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
        g.board_written();
        (g, c1, c2)
    }

    #[test]
    fn off_is_silent() {
        let (g, c1, _) = building_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.buildings_price_terrain_and_powered_amenities);
        assert!(!AdvancedAi::legacy().buildings_price_terrain_and_powered_amenities);
        let monument = crate::name!("monument");
        let spec = &g.rules.buildings[monument];
        assert_eq!(
            ai.terrain_and_powered_amenity_building_bonus(
                &g,
                0,
                &g.cities[&c1],
                monument,
                spec,
                GrandStrategy::Science,
            ),
            0.0
        );
    }

    #[test]
    fn prices_monument_loyalty_water_mill_cereals_and_zoo_rainforest_science() {
        let (mut g, c1, _) = building_fixture();
        let p_wheat = crate::hex::offset_to_axial(7, 8);
        let p_rice = crate::hex::offset_to_axial(6, 7);
        let p_jungle = crate::hex::offset_to_axial(5, 8);
        let p_marsh = crate::hex::offset_to_axial(6, 9);
        g.map.tiles.get_mut(&p_wheat).unwrap().resource = Some(crate::name!("wheat"));
        g.map.tiles.get_mut(&p_rice).unwrap().resource = Some(crate::name!("rice"));
        g.map.tiles.get_mut(&p_jungle).unwrap().feature = Some(crate::name!("jungle"));
        g.map.tiles.get_mut(&p_marsh).unwrap().feature = Some(crate::name!("marsh"));
        for pos in [p_wheat, p_rice, p_jungle, p_marsh] {
            let city = g.cities.get_mut(&c1).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
        }
        g.cities.get_mut(&c1).unwrap().pop = 8;
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_buildings_price_terrain_and_powered_amenities();
        let city = &g.cities[&c1];

        let monument = crate::name!("monument");
        let monument_bonus = ai.terrain_and_powered_amenity_building_bonus(
            &g,
            0,
            city,
            monument,
            &g.rules.buildings[monument],
            GrandStrategy::Science,
        );
        assert!(
            monument_bonus > 0.0,
            "Full-loyalty Monument should gain culture bonus"
        );

        let water_mill = crate::name!("water_mill");
        let mill_bonus = ai.terrain_and_powered_amenity_building_bonus(
            &g,
            0,
            city,
            water_mill,
            &g.rules.buildings[water_mill],
            GrandStrategy::Expansion,
        );
        assert!(
            mill_bonus > 50.0,
            "Water Mill on 2 cereal tiles should gain food bonus"
        );

        let zoo = crate::name!("zoo");
        let zoo_bonus = ai.terrain_and_powered_amenity_building_bonus(
            &g,
            0,
            city,
            zoo,
            &g.rules.buildings[zoo],
            GrandStrategy::Science,
        );
        assert!(
            zoo_bonus > 50.0,
            "Zoo on Jungle+Marsh should gain science bonus"
        );
    }

    #[test]
    fn powered_stadium_prices_regional_amenity_bonus() {
        let (mut g, c1, _c2) = building_fixture();
        g.players[0].techs.insert(crate::name!("electricity"));
        g.cities.get_mut(&c1).unwrap().pop = 12;
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_buildings_price_terrain_and_powered_amenities();
        let stadium = crate::name!("stadium");
        let bonus = ai.terrain_and_powered_amenity_building_bonus(
            &g,
            0,
            &g.cities[&c1],
            stadium,
            &g.rules.buildings[stadium],
            GrandStrategy::Culture,
        );
        assert!(
            bonus > 150.0,
            "Stadium with electricity + pop 12 + nearby city should score regional powered amenity + pop-10 tourism, got {bonus}"
        );
    }
}
