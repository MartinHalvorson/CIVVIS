//! `amenities-price-happy-and-ecstatic-yields`: counterfactual Gathering Storm
//! Happy (+10% all yields at +3 Amenities) and Ecstatic (+20% all yields at +5
//! Amenities) valuation for Amenity buildings (`arena`, `ferris_wheel`, `zoo`,
//! `aquarium`, `stadium`, `aquatics_center`, `thermal_bath`), including
//! powered regional amenities (`powered_amenity`) and unpriced tile-science /
//! Culture Tourism bonuses.
//!
//! **Why (`src/ai/advanced.rs:regional_amenity_reach` & `data/buildings.json`).**
//! 1. In Civ VI Gathering Storm (`src/game/amenities.rs:amenity_yield_mult_for`),
//!    reaching **Happy (+3 Amenities)** multiplies ALL non-food yields
//!    (Production, Science, Culture, Gold, Faith) by **+10%**, and reaching
//!    **Ecstatic (+5 Amenities)** multiplies them by **+20%**.
//! 2. Yet stock `production_value_with_ctx` and `regional_amenity_reach` set
//!    `need = (-city_amenity_surplus).max(0)`, paying **zero** yield lift for
//!    any city at `0..+4` Amenities! Pushing 5 core cities from Content (+2) to
//!    Ecstatic (+5) via a powered Stadium (+3 regional Amenities) or Aquatics
//!    Center (+3 regional Amenities in a 9-tile radius) delivers a permanent
//!    **+20% empire-wide Production/Science/Culture/Gold/Faith boost** that
//!    stock completely ignores.
//! 3. Stock multiplies `regional_amenity_reach` by `spec.amenity` alone (`1.0`
//!    for `stadium` and `aquatics_center`), ignoring their `powered_amenity: 2`
//!    effect — undervaluing powered Stadiums and Aquatics Centers by **3x**.
//! 4. Stock also ignores `zoo`'s `+1 Science` per Rainforest/Marsh tile,
//!    `aquarium`'s `+1 Science` per Reef/Coastal Resource tile, `thermal_bath`'s
//!    Geothermal Fissure `+2 Amenity`, and `stadium` / `aquatics_center`
//!    Culture Tourism effects.
//!
//! **What the gene does (100% Civ VI Gathering Storm ruleset-legal, all lanes).**
//! - Hooks via one additive line inside `Item::Building` in
//!   `production_value_with_ctx`.
//! - For any building providing local/regional Amenities (`spec.amenity > 0`
//!   or `powered_amenity > 0`), computes:
//!   1. Effective Amenities added (base + `powered_amenity` when powered or
//!      power-capable, plus Geothermal Fissure bonus for `thermal_bath`).
//!   2. Across the local city (or every newly reached own city within
//!      `spec.regional_range`), the exact counterfactual Gathering Storm
//!      multiplier jump (`amenity_yield_mult_for(after) - amenity_yield_mult_for(before)`)
//!      for crossing into Happy (+3) / Ecstatic (+5) (or crossing upward via
//!      unpriced `powered_amenity`), valued on each reached city's actual
//!      non-food `city_yields` at `yield_value * 32.0`, plus a modest proximity
//!      step toward +3/+5.
//!   3. Unpriced building-specific tile Science (`zoo` Rainforest/Marsh,
//!      `aquarium` Reef/Coastal Resources) and Culture Tourism (`stadium`
//!      Pop 10/20, `aquatics_center` Coastal Wonders, `thermal_bath` Geothermal).
//! - Cleanly capped at `750.0` raw so high-ROI Amenity powerhouses rise
//!   decisively above filler without displacing emergency defense or Spaceports.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::rules::Yields;

/// Building horizon multiplier for permanent marginal yields gained from
/// crossing Happy (+10%) / Ecstatic (+20%) Amenity bands.
const AMENITY_YIELD_HORIZON: f64 = 32.0;

/// Cap on this gene's additive raw building score.
const AMENITY_BUILDING_BONUS_CAP: f64 = 750.0;

impl AdvancedAi {
    /// Exact Gathering Storm satisfaction yield multiplier matching
    /// `Game::amenity_yield_mult_for`.
    fn gs_amenity_yield_mult(surplus: i64) -> f64 {
        if surplus >= 5 {
            1.20
        } else if surplus >= 3 {
            1.10
        } else if surplus >= 0 {
            1.0
        } else if surplus >= -2 {
            0.90
        } else if surplus >= -4 {
            0.80
        } else if surplus >= -6 {
            0.70
        } else {
            0.60
        }
    }

    fn city_can_power_building(g: &Game, pid: usize, city: &crate::game::City) -> bool {
        if g.city_is_powered(city) || g.city_power_supply(city) > 0.0 {
            return true;
        }
        let techs = &g.players[pid].techs;
        techs.contains(&crate::name!("industrialization"))
            || techs.contains(&crate::name!("electricity"))
            || techs.contains(&crate::name!("refining"))
            || techs.contains(&crate::name!("synthetic_materials"))
    }

    /// Counterfactual Happy/Ecstatic yield lift + `powered_amenity` + Zoo /
    /// Aquarium Science + Stadium / Aquatics Center Tourism for `building` in
    /// `cid`. Exact `0.0` when off.
    pub(super) fn amenity_happy_ecstatic_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        building: &Name,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.amenities_price_happy_and_ecstatic_yields
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        let powered_amenity = spec.effects.get("powered_amenity").copied().unwrap_or(0.0);
        if spec.amenity <= 0.0 && powered_amenity <= 0.0 {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };

        // Effective Amenities added by this building, including powered_amenity
        // (discounted slightly if the city is not yet powered) and Thermal Bath
        // Geothermal Fissure Amenities.
        let power_factor = if powered_amenity > 0.0 {
            if g.city_is_powered(city)
                || g.city_power_supply(city) >= g.city_power_demand(city) + 2.0
            {
                1.0
            } else if Self::city_can_power_building(g, pid, city) {
                0.80
            } else {
                0.0
            }
        } else {
            0.0
        };
        let geo_fissures = if spec.effects.contains_key("geothermal_fissure_amenity")
            || spec.effects.contains_key("geothermal_fissure_tourism")
        {
            city.owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.feature)
                        .is_some_and(|f| f == "geothermal_fissure")
                })
                .count()
        } else {
            0
        };
        let extra_powered = (powered_amenity * power_factor).round() as i64;
        let extra_geo = if geo_fissures > 0 {
            spec.effects
                .get("geothermal_fissure_amenity")
                .copied()
                .unwrap_or(0.0)
                .round() as i64
        } else {
            0
        };
        let base_amenity = spec.amenity.round() as i64;
        let total_amenity = (base_amenity + extra_powered + extra_geo).max(0);
        if total_amenity == 0 {
            return 0.0;
        }

        // Collect every own city newly served by this building (local only when
        // regional_range == 0, else all uncovered own cities within range).
        let own: Vec<&crate::game::City> = g
            .cities
            .values()
            .filter(|other| other.owner == pid)
            .collect();
        let reached: Vec<&crate::game::City> = if spec.regional_range > 0 {
            let range = spec.regional_range;
            own.iter()
                .copied()
                .filter(|other| {
                    other.id == city.id
                        || (g.wdist(city.pos, other.pos) <= range
                            && !own.iter().any(|src| {
                                src.buildings.contains(building)
                                    && g.wdist(src.pos, other.pos) <= range
                            }))
                })
                .collect()
        } else {
            vec![city]
        };

        let mut yield_bonus = 0.0;
        for other in &reached {
            let surplus = g.city_amenity_surplus(other);
            let after_total = surplus + total_amenity;
            let after_base = surplus + base_amenity;

            let before_mult = Self::gs_amenity_yield_mult(surplus);
            let after_total_mult = Self::gs_amenity_yield_mult(after_total);
            let after_base_mult = Self::gs_amenity_yield_mult(after_base);

            // Credit:
            // (a) Any upward band crossing into Happy (+3 -> 1.10) or Ecstatic
            //     (+5 -> 1.20), which stock completely ignores (`need = 0`).
            // (b) Any additional negative-band recovery specifically unlocked by
            //     unpriced `powered_amenity` / Geothermal bonus beyond base.
            let happy_ecstatic_lift = (after_total_mult.max(1.0) - before_mult.max(1.0)).max(0.0);
            let extra_recovery_lift =
                (after_total_mult.min(1.0) - after_base_mult.min(1.0)).max(0.0);
            let credited_mult_lift = happy_ecstatic_lift + extra_recovery_lift;

            let cy = g.city_yields(other.id);
            let inv = 1.0 / before_mult.max(0.5);
            let non_food_base = Yields {
                food: 0.0,
                production: cy.production * inv,
                science: cy.science * inv,
                culture: cy.culture * inv,
                gold: cy.gold * inv,
                faith: cy.faith * inv,
            };
            let base_city_val = self.yield_value(non_food_base, strategy);

            if credited_mult_lift > 0.0 {
                yield_bonus += base_city_val * credited_mult_lift * AMENITY_YIELD_HORIZON;
            } else if surplus >= 0 && surplus < 5 && after_total > surplus {
                // Modest step value for moving a Content/Happy city closer to
                // the +3 Happy or +5 Ecstatic threshold.
                let next_band = if surplus < 3 { 3 } else { 5 };
                let step = (after_total.min(next_band) - surplus).max(0) as f64;
                yield_bonus += (base_city_val * 0.025 * step * AMENITY_YIELD_HORIZON).min(45.0);
            }

            // Unpriced flat value for `powered_amenity` on cities still below
            // Content so Stadiums/Aquatics Centers price their +2 powered reach.
            if extra_powered > 0 && surplus < 0 {
                yield_bonus += (extra_powered as f64) * 28.0;
            }
        }

        // Unpriced tile-science effects: Zoo (+1 Science per Rainforest/Marsh),
        // Aquarium (+1 Science per Reef / Coastal Resource).
        let mut special_science = 0.0;
        let rm_sci = spec
            .effects
            .get("rainforest_marsh_science")
            .copied()
            .unwrap_or(0.0);
        if rm_sci > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.feature)
                        .is_some_and(|f| matches!(f.as_str(), "rainforest" | "marsh"))
                })
                .count() as f64;
            special_science += tiles * rm_sci;
        }
        let reef_sci = spec.effects.get("reef_science").copied().unwrap_or(0.0);
        let coast_res_sci = spec
            .effects
            .get("coast_resource_science")
            .copied()
            .unwrap_or(0.0);
        if reef_sci > 0.0 || coast_res_sci > 0.0 {
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if reef_sci > 0.0 && tile.feature.is_some_and(|f| f == "reef") {
                    special_science += reef_sci;
                }
                if coast_res_sci > 0.0 && tile.terrain == "coast" && tile.resource.is_some() {
                    special_science += coast_res_sci;
                }
            }
        }
        if special_science > 0.0 {
            yield_bonus += self.yield_value(
                Yields {
                    science: special_science,
                    ..Yields::default()
                },
                strategy,
            ) * 36.0;
        }

        // Unpriced Culture Tourism effects on Stadium, Aquatics Center, and
        // Thermal Bath when chasing Culture Victory.
        if strategy == GrandStrategy::Culture || self.victory_target == Some(VictoryTarget::Culture)
        {
            let mut tourism = 0.0;
            if city.pop >= 20 {
                tourism += spec
                    .effects
                    .get("population_20_tourism")
                    .copied()
                    .unwrap_or(0.0);
            } else if city.pop >= 10 {
                tourism += spec
                    .effects
                    .get("population_10_tourism")
                    .copied()
                    .unwrap_or(0.0);
            }
            if let Some(&per_wonder) = spec.effects.get("coastal_wonder_tourism") {
                let coastal_wonders = city
                    .wonders
                    .values()
                    .filter(|&&pos| {
                        g.map.get(pos).is_some_and(|t| t.terrain == "coast")
                            || g.nbrs(pos)
                                .into_iter()
                                .any(|n| g.map.get(n).is_some_and(|t| t.terrain == "coast"))
                    })
                    .count() as f64;
                tourism += coastal_wonders * per_wonder;
            }
            if geo_fissures > 0 {
                tourism += spec
                    .effects
                    .get("geothermal_fissure_tourism")
                    .copied()
                    .unwrap_or(0.0);
            }
            yield_bonus += tourism * 24.0;
        }

        yield_bonus.min(AMENITY_BUILDING_BONUS_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amenity_empire_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 36, 24, 944_101, 250, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: s0 }).unwrap();
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        // Found a second core city within 4 tiles so regional buildings reach both.
        let c2_pos = (cap_pos.0 + 4, cap_pos.1);
        let c2 = g.found_city_for(0, c2_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(28, 14), None);

        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0].techs.insert(crate::name!("electricity"));
        g.players[0]
            .civics
            .insert(crate::name!("professional_sports"));
        g.players[0].civics.insert(crate::name!("natural_history"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 40.0);

        // Give both cities strong productive districts + mines + Entertainment
        // Complex with Arena + Zoo so Stadium is ready to build, and put both
        // cities at Content (+2 Amenities) so a powered Stadium (+3) jumps BOTH
        // directly to Ecstatic (+5, +20% all yields!).
        crate::game::install_test_district(&mut g, cap, "entertainment_complex");
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        crate::game::install_test_district(&mut g, cap, "campus");
        crate::game::install_test_district(&mut g, c2, "campus");
        for cid in [cap, c2] {
            let pos = g.cities[&cid].pos;
            for nbr in g.nbrs(pos) {
                if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                    if tile.district.is_none() && !g.rules.terrains[tile.terrain].water {
                        tile.owner_city = Some(cid);
                        tile.hills = true;
                        tile.improvement = Some(crate::name!("mine"));
                        if !g.cities[&cid].owned_tiles.contains(&nbr) {
                            g.cities.get_mut(&cid).unwrap().owned_tiles.push(nbr);
                        }
                    }
                }
            }
        }
        {
            let city = g.cities.get_mut(&cap).unwrap();
            city.pop = 8;
            city.buildings.push(crate::name!("arena"));
            city.buildings.push(crate::name!("zoo"));
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("factory"));
            city.buildings.push(crate::name!("coal_power_plant"));
            city.buildings.push(crate::name!("library"));
            city.buildings.push(crate::name!("university"));
        }
        {
            let city2 = g.cities.get_mut(&c2).unwrap();
            city2.pop = 6;
            city2.buildings.push(crate::name!("library"));
            city2.buildings.push(crate::name!("university"));
        }
        // Adjust local amenities so both cities sit at +2 (Content) before Stadium.
        for cid in [cap, c2] {
            let cur = g.city_amenity_surplus(&g.cities[&cid]);
            let target_delta = 2 - cur;
            std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
                .insert(cid, target_delta);
        }
        g.board_written();
        (g, cap, c2)
    }

    #[test]
    fn off_by_default_adds_zero() {
        let (g, cap, _) = amenity_empire_fixture();
        let ai = AdvancedAi::new();
        let stadium = crate::name!("stadium");
        let spec = &g.rules.buildings[stadium];
        assert_eq!(
            ai.amenity_happy_ecstatic_building_bonus(
                &g,
                0,
                cap,
                &stadium,
                spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }

    #[test]
    fn powered_stadium_prices_ecstatic_yield_lift_across_reached_cities() {
        let (g, cap, c2) = amenity_empire_fixture();
        assert_eq!(g.city_amenity_surplus(&g.cities[&cap]), 2);
        assert_eq!(g.city_amenity_surplus(&g.cities[&c2]), 2);

        let stadium = crate::name!("stadium");
        let spec = &g.rules.buildings[stadium];
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_amenities_price_happy_and_ecstatic_yields();
        let off = AdvancedAi::targeting(VictoryTarget::Science);

        let raw_bonus = on.amenity_happy_ecstatic_building_bonus(
            &g,
            0,
            cap,
            &stadium,
            spec,
            GrandStrategy::Science,
        );
        assert!(
            raw_bonus > 400.0,
            "Powered Stadium lifting 2 core cities from +2 Content to +5 Ecstatic (+20% yields) must earn big bonus, got {raw_bonus:.1}"
        );

        let plan = on.assess(&g, 0);
        let counts = on.counts(&g, 0);
        let item = Item::Building { building: stadium };
        let off_score = off.production_value(&g, 0, cap, &item, &plan, &counts);
        let on_score = on.production_value(&g, 0, cap, &item, &plan, &counts);
        assert!(
            on_score > off_score + 15.0,
            "Stadium production_value should jump sharply: off={off_score:.1}, on={on_score:.1}"
        );
    }

    #[test]
    fn zoo_prices_rainforest_and_marsh_science() {
        let (mut g, cap, _) = amenity_empire_fixture();
        // Remove existing zoo and turn 4 owned tiles into Rainforest.
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .retain(|b| b != "zoo");
        let owned = g.cities[&cap].owned_tiles.clone();
        for pos in owned.into_iter().take(4) {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.feature = Some(crate::name!("rainforest"));
            }
        }
        g.board_written();

        let zoo = crate::name!("zoo");
        let spec = &g.rules.buildings[zoo];
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_amenities_price_happy_and_ecstatic_yields();
        let bonus = on.amenity_happy_ecstatic_building_bonus(
            &g,
            0,
            cap,
            &zoo,
            spec,
            GrandStrategy::Science,
        );
        assert!(
            bonus > 350.0,
            "Zoo with 4 Rainforest tiles (+4 Science/t) + regional Happy lift must score strongly, got {bonus:.1}"
        );
    }
}
