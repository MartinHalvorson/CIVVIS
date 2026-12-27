//! `pantheons-guide-districts-and-buildings`:
//!
//! Prices active Pantheon belief effects from `data/beliefs.json` that stock
//! `district_production_value` and `Item::Building` scoring currently ignore:
//!
//! 1. **`river_goddess`** (`river_holy_site_amenities: +2`,
//!    `river_holy_site_housing: +2`): prices the real `+2` Housing and `+2`
//!    Amenities on a Holy Site placed adjacent to a River, steering Holy Sites
//!    onto river tiles and lifting early/mid Housing and Amenities across all
//!    lanes.
//! 2. **`divine_spark`** (`district_gpp: +1`, `library_gpp: +1`): prices the
//!    extra Great Person point/turn on Holy Sites, Campuses, Theater Squares,
//!    and Libraries.
//! 3. **`city_patron_goddess`** (`first_district_production_pct: +25%`):
//!    prices the `+25%` production speed bonus on a city's first specialty
//!    district.
//! 4. **`earth_goddess`** (`breathtaking_appeal_faith: +1`): prices adjacent
//!    owned workable tiles sitting at Appeal 3 that an Appeal-lifting district
//!    (Preserve, Holy Site, Theater Square, Entertainment Complex, Water Park)
//!    pushes to Breathtaking (>= 4) for `+1` permanent Faith/turn each.
//! 5. **`god_of_healing`** / **`god_of_war`**: modest bonus on Holy Sites
//!    during active war or Conquest/Religion plans.
//!
//! Opt-in; off by default.

use super::*;

impl AdvancedAi {
    fn active_pantheon_effect(g: &Game, pid: usize, key: &str) -> f64 {
        let Some(pantheon) = g.players[pid].pantheon.as_deref() else {
            return 0.0;
        };
        g.rules
            .beliefs
            .pantheon
            .get(pantheon)
            .and_then(|spec| spec.effects.get(key).copied())
            .unwrap_or(0.0)
    }

    /// Hook in `src/ai/advanced/production_arms.rs` (`district_production_value`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pantheon_district_production_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        family: Name,
        pos: Pos,
        spec: &crate::rules::DistrictSpec,
        housing_need: f64,
        amenity_need: f64,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.pantheons_guide_districts_and_buildings || !self.plays_planning_rules() {
            return 0.0;
        }
        if g.players[pid].pantheon.is_none() {
            return 0.0;
        }
        let mut bonus = 0.0;

        // 1. River Goddess: +2 Housing and +2 Amenities on a River Holy Site.
        if family == crate::name!("holy_site")
            && g.map.get(pos).is_some_and(|tile| tile.has_river())
        {
            let rg_housing = Self::active_pantheon_effect(g, pid, "river_holy_site_housing");
            let rg_amenities = Self::active_pantheon_effect(g, pid, "river_holy_site_amenities");
            if rg_housing > 0.0 {
                bonus += rg_housing * (32.0 + housing_need * 18.0);
            }
            if rg_amenities > 0.0 {
                bonus += rg_amenities * (55.0 + amenity_need * 35.0);
            }
        }

        // 2. Divine Spark: +1 Great Person point on Holy Site, Campus, Theater Square.
        let district_gpp = Self::active_pantheon_effect(g, pid, "district_gpp");
        if district_gpp > 0.0
            && matches!(family.as_str(), "holy_site" | "campus" | "theater_square")
        {
            let lane_match = matches!(
                (strategy, family.as_str()),
                (GrandStrategy::Science, "campus")
                    | (GrandStrategy::Culture, "theater_square")
                    | (GrandStrategy::Religion, "holy_site")
            );
            bonus += district_gpp * if lane_match { 115.0 } else { 55.0 };
        }

        // 3. City Patron Goddess: +25% production on a city's first specialty district.
        let first_pct = Self::active_pantheon_effect(g, pid, "first_district_production_pct");
        if first_pct > 0.0 && spec.specialty && city.districts.is_empty() {
            bonus += (first_pct / 25.0) * 110.0;
        }

        // 4. Earth Goddess: +1 Faith on Breathtaking (>= 4) tiles crossed by
        //    Appeal-lifting districts.
        let eg_faith = Self::active_pantheon_effect(g, pid, "breathtaking_appeal_faith");
        if eg_faith > 0.0 && spec.appeal > 0.0 {
            let delta = spec.appeal.round() as i32;
            let crossed = g
                .nbrs(pos)
                .into_iter()
                .filter(|&n| {
                    g.wdist(city.pos, n) <= 3
                        && city.owned_tiles.contains(&n)
                        && g.map.get(n).is_some_and(|t| !g.rules.is_water(t))
                        && {
                            let cur = g.tile_appeal(n);
                            cur < 4 && cur + delta >= 4
                        }
                })
                .count() as f64;
            if crossed > 0.0 {
                bonus += self.yield_value(
                    Yields {
                        faith: crossed * eg_faith * 0.70,
                        ..Yields::default()
                    },
                    strategy,
                ) * 60.0;
            }
        }

        // 5. God of Healing / God of War on Holy Sites during conflict.
        if family == crate::name!("holy_site") {
            let heal = Self::active_pantheon_effect(g, pid, "holy_site_heal");
            let war_faith =
                Self::active_pantheon_effect(g, pid, "faith_on_kill_near_holy_site_pct");
            if (heal > 0.0 || war_faith > 0.0)
                && (matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Religion)
                    || g.at_war_with_a_major(pid))
            {
                bonus += 65.0;
            }
        }

        bonus
    }

    /// Hook in `src/ai/advanced.rs` (`Item::Building` arm of `production_value`):
    /// prices Divine Spark's `+1` Great Scientist point on Libraries.
    pub(super) fn pantheon_building_production_bonus(
        &self,
        g: &Game,
        pid: usize,
        building: Name,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.pantheons_guide_districts_and_buildings || !self.plays_planning_rules() {
            return 0.0;
        }
        let lib_gpp = Self::active_pantheon_effect(g, pid, "library_gpp");
        if lib_gpp > 0.0 && g.building_is_family(building, crate::name!("library")) {
            let mult = if strategy == GrandStrategy::Science {
                120.0
            } else {
                65.0
            };
            lib_gpp * mult
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pantheon_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_011, 240, 0, false);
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
            tile.river_edges = [false; 6];
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.board_written();
        (g, c1)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, c1) = pantheon_fixture();
        g.players[0].pantheon = Some("river_goddess".to_string());
        let pos = g.nbrs(g.cities[&c1].pos).into_iter().next().unwrap();
        g.map.tiles.get_mut(&pos).unwrap().river_edges[0] = true;
        g.board_written();

        let ai = AdvancedAi::new();
        assert!(!ai.pantheons_guide_districts_and_buildings);
        assert!(!AdvancedAi::legacy().pantheons_guide_districts_and_buildings);
        let hs = crate::name!("holy_site");
        assert_eq!(
            ai.pantheon_district_production_bonus(
                &g,
                0,
                &g.cities[&c1],
                hs,
                pos,
                &g.rules.districts[hs],
                2.0,
                1.0,
                GrandStrategy::Science,
            ),
            0.0
        );
    }

    #[test]
    fn river_goddess_prefers_river_holy_site_and_divine_spark_lifts_library() {
        let (mut g, c1) = pantheon_fixture();
        let ring: Vec<Pos> = g.nbrs(g.cities[&c1].pos).into_iter().collect();
        let river_pos = ring[0];
        let dry_pos = ring[2];
        g.map.tiles.get_mut(&river_pos).unwrap().river_edges[0] = true;
        g.players[0].pantheon = Some("river_goddess".to_string());
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_pantheons_guide_districts_and_buildings();
        let hs = crate::name!("holy_site");
        let on_river = ai.pantheon_district_production_bonus(
            &g,
            0,
            &g.cities[&c1],
            hs,
            river_pos,
            &g.rules.districts[hs],
            2.0,
            1.0,
            GrandStrategy::Science,
        );
        let off_river = ai.pantheon_district_production_bonus(
            &g,
            0,
            &g.cities[&c1],
            hs,
            dry_pos,
            &g.rules.districts[hs],
            2.0,
            1.0,
            GrandStrategy::Science,
        );
        assert!(
            on_river > 250.0 && off_river == 0.0,
            "River Goddess should strongly favor river Holy Site ({on_river}) over dry ({off_river})"
        );

        g.players[0].pantheon = Some("divine_spark".to_string());
        let lib_bonus = ai.pantheon_building_production_bonus(
            &g,
            0,
            crate::name!("library"),
            GrandStrategy::Science,
        );
        assert!(
            lib_bonus >= 100.0,
            "Divine Spark should lift Library GPP value, got {lib_bonus}"
        );
    }
}
