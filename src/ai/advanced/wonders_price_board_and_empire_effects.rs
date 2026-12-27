//! `wonders-price-board-and-empire-effects`:
//!
//! Prices 15+ high-impact board- and empire-computed Wonder effects from
//! `data/wonders.json` that `strategic_wonder_value` currently leaves at `0.0`:
//!
//! - **Empire Housing & Growth**: `angkor_wat` (`empire_housing`, `empire_population`),
//!   `hanging_gardens` (`empire_growth_pct`).
//! - **Amenities & Military Policy Slot**: `temple_artemis`
//!   (`improvement_amenity_range` counting Camps/Pastures/Plantations within 4
//!   tiles), `alhambra` (`military_policy_slots`).
//! - **Terrain & Mountain Multipliers**: `petra` (`city_desert_*`),
//!   `chichen_itza` (`city_rainforest_*`), `st_basils_cathedral`
//!   (`city_tundra_*`), `huey_teocalli` (`adjacent_lake_amenity`,
//!   `empire_lake_*`), `machu_picchu`
//!   (`mountain_commercial_industrial_theater_adjacency`).
//! - **Trade & Science/Production Multipliers**: `great_zimbabwe`
//!   (`origin_route_bonus_resource_gold`), `torre_de_belem`
//!   (`origin_international_luxury_gold`, `free_foreign_continent_city_center_building`),
//!   `university_of_sankore` (`domestic_route_city_science/faith`),
//!   `amundsen_scott_research_station` (`snow_condition_double`),
//!   `biosphere` (`renewable_power_pct`).
//! - **Military, Golden Age & Eurekas**: `terracotta_army`
//!   (`promote_all_current_units`), `venetian_arsenal` (`duplicate_naval_units`),
//!   `taj_mahal` (`historic_moment_bonus`), `great_library`
//!   (`rival_scientist_tech_boosts`).
//!
//! Opt-in; off by default.

use super::*;

fn w_effect(spec: &crate::rules::WonderSpec, key: &str) -> f64 {
    spec.effects.get(key).copied().unwrap_or(0.0)
}

impl AdvancedAi {
    fn add_terrain_and_growth_wonder_effects(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        equivalent: &mut Yields,
        direct: &mut f64,
    ) {
        let cids = g.player_city_ids(pid);
        let city = &g.cities[&cid];
        let cities_f = (cids.len() as f64).min(14.0);

        // 1. Angkor Wat: +1 Housing and +1 instant Pop in EVERY owned city.
        let emp_housing = w_effect(spec, "empire_housing");
        let emp_pop = w_effect(spec, "empire_population");
        if emp_housing > 0.0 || emp_pop > 0.0 {
            let capped_cities = cids
                .iter()
                .filter(|other| {
                    let c = &g.cities[*other];
                    g.city_housing(c) - (c.pop as f64) <= 2.0
                })
                .count() as f64;
            *direct +=
                emp_housing * (cities_f * 36.0 + capped_cities * 30.0) + emp_pop * cities_f * 75.0;
        }

        // 2. Hanging Gardens: +15% empire-wide growth rate.
        let growth_pct = w_effect(spec, "empire_growth_pct");
        if growth_pct > 0.0 {
            let total_food: f64 = cids
                .iter()
                .map(|other| {
                    let c = &g.cities[*other];
                    (g.city_yields(*other).food - 2.0 * (c.pop as f64)).max(0.0)
                })
                .sum();
            equivalent.food += (growth_pct / 100.0) * total_food.max(cities_f * 2.0);
        }

        // 3. Temple of Artemis: +1 Amenity per Camp/Pasture/Plantation within range.
        let imp_range = w_effect(spec, "improvement_amenity_range") as i32;
        if imp_range > 0 {
            let matching = g
                .wdisk(city.pos, imp_range)
                .into_iter()
                .filter(|pos| {
                    g.map.get(*pos).is_some_and(|t| {
                        matches!(
                            t.improvement.as_deref(),
                            Some("camp" | "pasture" | "plantation")
                        ) || matches!(
                            t.resource.as_deref(),
                            Some(
                                "deer"
                                    | "furs"
                                    | "ivory"
                                    | "truffles"
                                    | "cattle"
                                    | "sheep"
                                    | "horses"
                                    | "bananas"
                                    | "citrus"
                                    | "cocoa"
                                    | "coffee"
                                    | "cotton"
                                    | "dyes"
                                    | "incense"
                                    | "olives"
                                    | "silk"
                                    | "spices"
                                    | "sugar"
                                    | "tea"
                                    | "tobacco"
                                    | "wine"
                            )
                        )
                    })
                })
                .count()
                .min(8) as f64;
            *direct += matching * 75.0;
        }

        // 4. Alhambra: permanent Military policy slot.
        let mil_slots = w_effect(spec, "military_policy_slots");
        if mil_slots > 0.0 {
            *direct += mil_slots * STRATEGIC_WONDER_POLICY_SLOT * (0.75 + 0.25 * cities_f);
        }

        // 5. Petra (Desert), Chichen Itza (Rainforest), St. Basil's (Tundra).
        let desert_f = w_effect(spec, "city_desert_food");
        let desert_p = w_effect(spec, "city_desert_production");
        let desert_g = w_effect(spec, "city_desert_gold");
        if desert_f != 0.0 || desert_p != 0.0 || desert_g != 0.0 {
            let count = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map.get(pos).is_some_and(|t| {
                            t.terrain == "desert"
                                && !matches!(
                                    t.feature.as_deref(),
                                    Some("floodplains" | "desert_floodplains")
                                )
                        })
                })
                .count();
            let worked = (count.min(city.pop.max(4) as usize) as f64) * 0.70;
            equivalent.food += worked * desert_f;
            equivalent.production += worked * desert_p;
            equivalent.gold += worked * desert_g;
        }

        let rf_c = w_effect(spec, "city_rainforest_culture");
        let rf_p = w_effect(spec, "city_rainforest_production");
        if rf_c != 0.0 || rf_p != 0.0 {
            let count = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map
                            .get(pos)
                            .is_some_and(|t| t.feature.as_deref() == Some("jungle"))
                })
                .count();
            let worked = (count.min(city.pop.max(4) as usize) as f64) * 0.70;
            equivalent.culture += worked * rf_c;
            equivalent.production += worked * rf_p;
        }

        let tun_f = w_effect(spec, "city_tundra_food");
        let tun_p = w_effect(spec, "city_tundra_production");
        let tun_c = w_effect(spec, "city_tundra_culture");
        if tun_f != 0.0 || tun_p != 0.0 || tun_c != 0.0 {
            let count = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map.get(pos).is_some_and(|t| t.terrain == "tundra")
                })
                .count();
            let worked = (count.min(city.pop.max(4) as usize) as f64) * 0.70;
            equivalent.food += worked * tun_f;
            equivalent.production += worked * tun_p;
            equivalent.culture += worked * tun_c;
        }

        // 6. Huey Teocalli: empire-wide Lake Food/Prod + adjacent Lake Amenities.
        let lake_f = w_effect(spec, "empire_lake_food");
        let lake_p = w_effect(spec, "empire_lake_production");
        let lake_am = w_effect(spec, "adjacent_lake_amenity");
        if lake_f != 0.0 || lake_p != 0.0 || lake_am != 0.0 {
            let mut empire_lakes = 0usize;
            for &other_cid in &cids {
                let other = &g.cities[&other_cid];
                empire_lakes += other
                    .owned_tiles
                    .iter()
                    .filter(|&&pos| {
                        g.wdist(other.pos, pos) <= 3
                            && g.map.get(pos).is_some_and(|t| t.terrain == "lake")
                    })
                    .count();
            }
            let worked = (empire_lakes as f64) * 0.60;
            equivalent.food += worked * lake_f;
            equivalent.production += worked * lake_p;
            *direct += lake_am * (empire_lakes.min(5) as f64) * 65.0;
        }

        // 7. Machu Picchu: +1 mountain adjacency to Commercial, Industrial, Theater.
        let mountain_adj = w_effect(spec, "mountain_commercial_industrial_theater_adjacency");
        if mountain_adj > 0.0 {
            let mut adj_points = 0usize;
            for &other_cid in &cids {
                let other = &g.cities[&other_cid];
                for (&district, &pos) in &other.districts {
                    let family = g.district_family(district);
                    if matches!(
                        family.as_str(),
                        "commercial_hub" | "industrial_zone" | "theater_square"
                    ) {
                        adj_points += g
                            .nbrs(pos)
                            .into_iter()
                            .filter(|n| g.map.get(*n).is_some_and(|t| t.terrain == "mountain"))
                            .count();
                    }
                }
                // Count mountain potential near cities even before all 3 districts stand.
                let city_mountains = other
                    .owned_tiles
                    .iter()
                    .filter(|&&pos| {
                        g.wdist(other.pos, pos) <= 2
                            && g.map.get(pos).is_some_and(|t| t.terrain == "mountain")
                    })
                    .count()
                    .min(3);
                adj_points += city_mountains;
            }
            let pts = (adj_points as f64) * mountain_adj;
            equivalent.production += pts * 0.45;
            equivalent.gold += pts * 0.45;
            equivalent.culture += pts * 0.35;
        }
    }

    fn add_trade_military_and_late_wonder_effects(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut Yields,
        direct: &mut f64,
    ) {
        let cids = g.player_city_ids(pid);
        let city = &g.cities[&cid];
        let active_routes = g.routes.iter().filter(|r| r.owner == pid).count().max(2) as f64;

        // 8. Great Zimbabwe: +2 Gold per Bonus resource within 3 tiles per route.
        let zimb_gold = w_effect(spec, "origin_route_bonus_resource_gold");
        if zimb_gold > 0.0 {
            let range = (w_effect(spec, "origin_route_bonus_resource_range") as i32).max(3);
            let bonus_count = g
                .wdisk(city.pos, range)
                .into_iter()
                .filter(|pos| {
                    g.map.get(*pos).is_some_and(|t| {
                        t.owner_city == Some(cid)
                            && t.resource.is_some_and(|r| {
                                g.rules
                                    .resources
                                    .get(r)
                                    .is_some_and(|rs| rs.class == "bonus")
                            })
                    })
                })
                .count() as f64;
            equivalent.gold += zimb_gold * bonus_count * active_routes.min(10.0) * 0.70;
        }

        // 9. Torre de Belem & University of Sankore.
        let torre_gold = w_effect(spec, "origin_international_luxury_gold");
        if torre_gold > 0.0 {
            equivalent.gold += torre_gold * 2.5 * active_routes.min(8.0) * 0.65;
        }
        let foreign_bldg = w_effect(spec, "free_foreign_continent_city_center_building");
        if foreign_bldg > 0.0 {
            if let Some(home) = g.home_continent(pid) {
                let foreign_cities = cids
                    .iter()
                    .filter(|other| {
                        g.map
                            .get(g.cities[*other].pos)
                            .and_then(|t| t.continent)
                            .is_some_and(|c| c != home)
                    })
                    .count() as f64;
                *direct += foreign_bldg * foreign_cities * 110.0;
            }
        }
        let sankore_sci = w_effect(spec, "domestic_route_city_science");
        let sankore_faith = w_effect(spec, "domestic_route_city_faith");
        if sankore_sci > 0.0 || sankore_faith > 0.0 {
            let routes_scale = active_routes.min(6.0) * 0.55;
            equivalent.science += sankore_sci * routes_scale;
            equivalent.faith += sankore_faith * routes_scale;
        }

        // 10. Terracotta Army: instant promotion for every existing land military unit.
        let promote_all = w_effect(spec, "promote_all_current_units");
        if promote_all > 0.0 {
            let land_mil = g
                .units
                .values()
                .filter(|u| {
                    u.owner == pid
                        && g.rules.units[u.kind].class == "military"
                        && !matches!(g.rules.units[u.kind].domain.as_deref(), Some("sea" | "air"))
                })
                .count()
                .min(14) as f64;
            *direct += promote_all * land_mil * 65.0;
        }

        // 11. Venetian Arsenal: duplicate every naval unit trained.
        let dup_naval = w_effect(spec, "duplicate_naval_units");
        if dup_naval > 0.0 {
            let harbors = cids
                .iter()
                .filter(|other| {
                    g.cities[*other]
                        .districts
                        .keys()
                        .any(|d| g.district_family(*d) == "harbor")
                })
                .count() as f64;
            if harbors >= 2.0 {
                *direct += dup_naval * (180.0 + harbors.min(6.0) * 65.0);
            }
        }

        // 12. Taj Mahal (+1 Era Score per Historic Moment) & Great Library (free Eurekas).
        let moment_bonus = w_effect(spec, "historic_moment_bonus");
        if moment_bonus > 0.0 {
            let remaining = (g.max_turns.saturating_sub(g.turn) as f64 / g.max_turns.max(1) as f64)
                .clamp(0.0, 1.0);
            *direct += moment_bonus * 340.0 * remaining;
        }
        let rival_sci = w_effect(spec, "rival_scientist_tech_boosts");
        if rival_sci > 0.0 {
            let rivals = g
                .players
                .iter()
                .filter(|p| p.id != pid && p.alive && p.is_major())
                .count()
                .min(6) as f64;
            let remaining = (g.max_turns.saturating_sub(g.turn) as f64 / g.max_turns.max(1) as f64)
                .clamp(0.0, 1.0);
            *direct += rival_sci * (140.0 + rivals * 55.0) * remaining;
        }

        // 13. Amundsen-Scott Research Station: +20%/+40% empire Sci, +10%/+20% empire Prod.
        let snow_need = w_effect(spec, "snow_condition_double");
        if snow_need > 0.0 {
            let snow_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map.get(pos).is_some_and(|t| t.terrain == "snow")
                })
                .count() as f64;
            let mult = if snow_tiles >= snow_need { 2.0 } else { 1.0 };
            let emp_sci: f64 = cids.iter().map(|c| g.city_yields(*c).science).sum();
            let emp_prod: f64 = cids.iter().map(|c| g.city_yields(*c).production).sum();
            equivalent.science += 0.20 * mult * emp_sci;
            equivalent.production += 0.10 * mult * emp_prod;
        }

        // 14. Biosphere: +200% renewable power and clean-power Tourism.
        let renew_pct = w_effect(spec, "renewable_power_pct");
        if renew_pct > 0.0 {
            let clean_tiles: f64 = cids
                .iter()
                .map(|other| {
                    g.cities[*other]
                        .owned_tiles
                        .iter()
                        .filter(|&&pos| {
                            g.map.get(pos).is_some_and(|t| {
                                matches!(
                                    t.improvement.as_deref(),
                                    Some(
                                        "solar_farm"
                                            | "wind_farm"
                                            | "offshore_wind_farm"
                                            | "geothermal_plant"
                                    )
                                )
                            })
                        })
                        .count() as f64
                })
                .sum();
            let tourism_scale = if lane == GrandStrategy::Culture {
                120.0
            } else {
                35.0
            };
            *direct += (renew_pct / 100.0) * (120.0 + clean_tiles * tourism_scale);
        }
    }

    /// Hook in `src/ai/advanced/production_values.rs` (`strategic_wonder_value`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_board_and_empire_wonder_effects(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut Yields,
        direct: &mut f64,
    ) {
        if !self.wonders_price_board_and_empire_effects
            || !self.plays_planning_rules()
            || matches!(lane, GrandStrategy::Recovery)
        {
            return;
        }
        Self::add_terrain_and_growth_wonder_effects(g, pid, cid, spec, equivalent, direct);
        Self::add_trade_military_and_late_wonder_effects(
            g, pid, cid, spec, lane, equivalent, direct,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wonder_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_006, 240, 0, false);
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
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(12, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.board_written();
        (g, c1, c2)
    }

    #[test]
    fn off_is_silent() {
        let (g, c1, _) = wonder_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.wonders_price_board_and_empire_effects);
        assert!(!AdvancedAi::legacy().wonders_price_board_and_empire_effects);
        let spec = &g.rules.wonders["angkor_wat"];
        let mut eq = Yields::default();
        let mut direct = 0.0;
        ai.add_board_and_empire_wonder_effects(
            &g,
            0,
            c1,
            spec,
            GrandStrategy::Science,
            &mut eq,
            &mut direct,
        );
        assert_eq!(direct, 0.0);
        assert_eq!(eq, Yields::default());
    }

    #[test]
    fn prices_angkor_wat_petra_and_alhambra_on_real_board() {
        let (mut g, c1, _) = wonder_fixture();
        let center = g.cities[&c1].pos;
        for pos in g.nbrs(center) {
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.terrain = crate::name!("desert");
                t.hills = true;
                t.owner_city = Some(c1);
            }
            let city = g.cities.get_mut(&c1).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
        }
        g.cities.get_mut(&c1).unwrap().pop = 7;
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_wonders_price_board_and_empire_effects();

        // Angkor Wat prices empire-wide +1 Housing & +1 Pop.
        let mut eq = Yields::default();
        let mut direct = 0.0;
        ai.add_board_and_empire_wonder_effects(
            &g,
            0,
            c1,
            &g.rules.wonders["angkor_wat"],
            GrandStrategy::Science,
            &mut eq,
            &mut direct,
        );
        assert!(
            direct > 200.0,
            "Angkor Wat should price empire pop + housing, got {direct}"
        );

        // Petra prices desert hills.
        let mut petra_eq = Yields::default();
        let mut petra_direct = 0.0;
        ai.add_board_and_empire_wonder_effects(
            &g,
            0,
            c1,
            &g.rules.wonders["petra"],
            GrandStrategy::Science,
            &mut petra_eq,
            &mut petra_direct,
        );
        assert!(
            petra_eq.food > 5.0 && petra_eq.production > 2.0,
            "Petra on 6 desert hills should yield strong food+prod, got {petra_eq:?}"
        );

        // Alhambra prices permanent Military policy slot.
        let mut alh_eq = Yields::default();
        let mut alh_direct = 0.0;
        ai.add_board_and_empire_wonder_effects(
            &g,
            0,
            c1,
            &g.rules.wonders["alhambra"],
            GrandStrategy::Science,
            &mut alh_eq,
            &mut alh_direct,
        );
        assert!(
            alh_direct > 200.0,
            "Alhambra should price military slot, got {alh_direct}"
        );
    }
}
