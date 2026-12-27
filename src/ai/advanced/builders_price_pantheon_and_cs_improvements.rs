//! `builders-price-pantheon-and-cs-improvements`:
//!
//! Closes two real Builder valuation blind spots in `src/ai/advanced/builders.rs`:
//!
//! 1. **Pantheon improvement yields** (`improvement_tree_yields` only reads
//!    tech/civic tree effects, never the player's Pantheon!): prices
//!    `god_of_the_sea` (+1 Prod on Fishing Boats), `goddess_of_the_hunt`
//!    (+1 Food, +1 Prod on Camps), `god_of_the_open_sky` (+1 Culture on
//!    Pastures), `goddess_of_festivals` (+1 Culture on Plantations),
//!    `god_of_craftsmen` (+1 Prod, +1 Faith on strategic Mines/Pastures/etc.),
//!    `religious_idols` (+2 Faith on Luxury/Bonus Mines), `stone_circles`
//!    (+2 Faith on Quarries), and `earth_goddess` (-1 Faith penalty when an
//!    Appeal-lowering improvement drops a Breathtaking tile below Appeal 4).
//! 2. **Non-civ unique improvements** (`unique_improvement_clauses` skips
//!    every improvement with `spec.unique_to.is_none()`): prices Suzerain
//!    City-State improvements (`alcazar`, `batey`, `cahokia_mounds`,
//!    `colossal_head`, `mahavihara`, `moai`), Governor Liang improvements
//!    (`city_park`, `fishery`), and `seastead` by their real adjacent yields,
//!    Appeal/Amenity/Housing bonuses, and Mahavihara's first-build free Tech.
//!
//! Opt-in; off by default.

use super::*;

impl AdvancedAi {
    fn pantheon_effect_for_builder(g: &Game, pid: usize, key: &str) -> f64 {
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

    fn pantheon_improvement_yield_delta(
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
    ) -> Yields {
        let mut ys = Yields::default();
        if g.players[pid].pantheon.is_none() {
            return ys;
        }
        match improvement {
            "fishing_boats" => {
                ys.production +=
                    Self::pantheon_effect_for_builder(g, pid, "fishing_boats_production");
            }
            "camp" => {
                ys.food += Self::pantheon_effect_for_builder(g, pid, "camp_food");
                ys.production += Self::pantheon_effect_for_builder(g, pid, "camp_production");
            }
            "pasture" => {
                ys.culture += Self::pantheon_effect_for_builder(g, pid, "pasture_culture");
            }
            "plantation" => {
                ys.culture += Self::pantheon_effect_for_builder(g, pid, "plantation_culture");
            }
            "quarry" => {
                ys.faith += Self::pantheon_effect_for_builder(g, pid, "quarry_faith");
            }
            "mine" => {
                if let Some(res) = tile.resource {
                    let class = g
                        .rules
                        .resources
                        .get(res)
                        .map(|r| r.class.as_str())
                        .unwrap_or("");
                    if matches!(class, "luxury" | "bonus") {
                        ys.faith +=
                            Self::pantheon_effect_for_builder(g, pid, "resource_mine_faith");
                    }
                }
            }
            _ => {}
        }

        // God of Craftsmen: +1 Prod, +1 Faith on any improved Strategic deposit.
        if let Some(res) = tile.resource {
            if g.rules
                .resources
                .get(res)
                .is_some_and(|r| r.class == "strategic")
                && spec.resources.contains(&res)
            {
                ys.production +=
                    Self::pantheon_effect_for_builder(g, pid, "strategic_improved_production");
                ys.faith += Self::pantheon_effect_for_builder(g, pid, "strategic_improved_faith");
            }
        }

        // Earth Goddess: penalize Appeal-lowering improvements (-1 Appeal on
        // mines/quarries/oil wells) that knock an adjacent or local tile out of
        // Breathtaking (>= 4).
        let eg_faith = Self::pantheon_effect_for_builder(g, pid, "breathtaking_appeal_faith");
        if eg_faith > 0.0 && matches!(improvement, "mine" | "quarry" | "oil_well") {
            let lost = g
                .nbrs(pos)
                .into_iter()
                .filter(|&n| {
                    g.map.get(n).is_some_and(|t| {
                        t.owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|c| c.owner == pid)
                            && !g.rules.is_water(t)
                    }) && g.tile_appeal(n) == 4
                })
                .count() as f64;
            ys.faith -= lost * eg_faith * 0.50;
        }
        ys
    }

    #[allow(clippy::too_many_arguments)]
    fn cs_liang_and_seastead_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        let mut extra = Yields::default();
        let mut direct = 0.0;

        match improvement {
            "alcazar" => {
                let appeal = f64::from(g.tile_appeal(pos).max(0));
                extra.science += (appeal * 0.50).floor();
            }
            "mahavihara" => {
                let has_sci_theory = g.players[pid]
                    .techs
                    .contains(&crate::name!("scientific_theory"));
                let campus_sci = if has_sci_theory { 2.0 } else { 1.0 };
                for n in g.nbrs(pos) {
                    if let Some(d) = g.map.get(n).and_then(|t| t.district) {
                        let fam = g.district_family(d);
                        if fam == crate::name!("campus") {
                            extra.science += campus_sci;
                        } else if fam == crate::name!("holy_site") {
                            extra.faith += 1.0;
                        }
                    }
                }
                // First Mahavihara grants a free random Technology.
                let already_built = g.map.tiles.values().any(|t| {
                    t.improvement == Some(crate::name!("mahavihara"))
                        && t.owner_city
                            .and_then(|cid| g.cities.get(&cid))
                            .is_some_and(|c| c.owner == pid)
                });
                if !already_built {
                    direct += 45.0;
                }
            }
            "cahokia_mounds" => {
                let city_has_mound = tile.owner_city.is_some_and(|cid| {
                    g.cities[&cid].owned_tiles.iter().any(|&p| {
                        g.map
                            .get(p)
                            .is_some_and(|t| t.improvement == Some(crate::name!("cahokia_mounds")))
                    })
                });
                if !city_has_mound {
                    direct += 14.0;
                }
            }
            "batey" => {
                let bonus_per = if g.players[pid].civics.contains(&crate::name!("exploration")) {
                    2.0
                } else {
                    1.0
                };
                for n in g.nbrs(pos) {
                    if let Some(nt) = g.map.get(n) {
                        if nt.resource.is_some_and(|r| {
                            g.rules
                                .resources
                                .get(r)
                                .is_some_and(|rs| rs.class == "bonus")
                        }) || nt.district.is_some_and(|d| {
                            g.district_family(d) == crate::name!("entertainment_complex")
                        }) {
                            extra.culture += bonus_per;
                        }
                    }
                }
            }
            "colossal_head" => {
                let adj_trees = g
                    .nbrs(pos)
                    .into_iter()
                    .filter(|&n| {
                        g.map.get(n).is_some_and(|nt| {
                            matches!(nt.feature.as_deref(), Some("forest" | "jungle"))
                        })
                    })
                    .count();
                let per_tile = if g.players[pid].civics.contains(&crate::name!("humanism")) {
                    adj_trees as f64
                } else {
                    (adj_trees / 2) as f64
                };
                extra.faith += per_tile;
            }
            "city_park" => {
                let touches_water = g
                    .nbrs(pos)
                    .into_iter()
                    .any(|n| g.map.get(n).is_some_and(|nt| g.rules.is_water(nt)));
                if touches_water {
                    direct += 12.0;
                }
                if tile.owner_city.is_some_and(|cid| {
                    g.players[pid]
                        .governor_roster
                        .get("liang")
                        .is_some_and(|s| s.city == Some(cid))
                }) {
                    extra.culture += 3.0;
                }
            }
            "fishery" => {
                for n in g.nbrs(pos) {
                    if let Some(nt) = g.map.get(n) {
                        if g.rules.is_water(nt) && nt.resource.is_some() {
                            extra.food += 1.0;
                        }
                    }
                }
                if tile.owner_city.is_some_and(|cid| {
                    g.players[pid]
                        .governor_roster
                        .get("liang")
                        .is_some_and(|s| s.city == Some(cid))
                }) {
                    extra.production += 1.0;
                }
            }
            "seastead" => {
                for n in g.nbrs(pos) {
                    if let Some(nt) = g.map.get(n) {
                        if nt.improvement == Some(crate::name!("fishing_boats")) {
                            extra.production += 1.0;
                        }
                        if matches!(nt.feature.as_deref(), Some("reef" | "great_barrier_reef")) {
                            extra.culture += 1.0;
                        }
                    }
                }
            }
            _ => {}
        }

        // Housing on non-civ unique / coastal improvements (`seastead`, `fishery`,
        // `mahavihara`, `cahokia_mounds`) when the owning city is Housing-tight.
        if spec.housing > 0.0
            && matches!(
                improvement,
                "seastead" | "fishery" | "mahavihara" | "cahokia_mounds"
            )
        {
            if let Some(city) = tile.owner_city.and_then(|cid| g.cities.get(&cid)) {
                let headroom = g.city_housing(city) - (city.pop as f64);
                if headroom < 2.0 {
                    direct += spec.housing * 6.5;
                }
            }
        }

        self.yield_value(extra, strategy) + direct
    }

    /// Hook in `src/ai/advanced/builders.rs` (`improvement_value_with_parts`):
    /// adds Pantheon improvement yields and non-civ City-State / Liang /
    /// Seastead contextual bonuses.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pantheon_and_cs_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
        unworked_ring: bool,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.builders_price_pantheon_and_cs_improvements
            || !self.plays_planning_rules()
            || unworked_ring
        {
            return 0.0;
        }
        let pantheon_ys =
            Self::pantheon_improvement_yield_delta(g, pid, pos, tile, improvement, spec);
        self.yield_value(pantheon_ys, strategy)
            + self.cs_liang_and_seastead_bonus(g, pid, pos, tile, improvement, spec, strategy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_015, 240, 0, false);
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
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        g.board_written();
        (g, c1)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, c1) = builder_fixture();
        let pos = g.nbrs(g.cities[&c1].pos).into_iter().next().unwrap();
        g.players[0].pantheon = Some("god_of_the_sea".to_string());
        let tile = &g.map.tiles[&pos];
        let spec = &g.rules.improvements["fishing_boats"];

        let ai = AdvancedAi::new();
        assert!(!ai.builders_price_pantheon_and_cs_improvements);
        assert!(!AdvancedAi::legacy().builders_price_pantheon_and_cs_improvements);
        assert_eq!(
            ai.pantheon_and_cs_improvement_bonus(
                &g,
                0,
                pos,
                tile,
                "fishing_boats",
                spec,
                false,
                GrandStrategy::Science,
            ),
            0.0
        );
    }

    #[test]
    fn prices_god_of_the_sea_fishing_boats_and_mahavihara_next_to_campus() {
        let (mut g, c1) = builder_fixture();
        let ring: Vec<Pos> = g.nbrs(g.cities[&c1].pos).into_iter().collect();
        let sea_pos = ring[0];
        let campus_pos = ring[2];
        let maha_pos = g
            .nbrs(campus_pos)
            .into_iter()
            .find(|&p| p != g.cities[&c1].pos && g.wdist(g.cities[&c1].pos, p) <= 2)
            .unwrap();
        g.map.tiles.get_mut(&sea_pos).unwrap().terrain = crate::name!("coast");
        g.map.tiles.get_mut(&sea_pos).unwrap().resource = Some(crate::name!("fish"));
        g.map.tiles.get_mut(&sea_pos).unwrap().owner_city = Some(c1);
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        g.map.tiles.get_mut(&campus_pos).unwrap().owner_city = Some(c1);
        g.map.tiles.get_mut(&maha_pos).unwrap().owner_city = Some(c1);
        g.players[0].pantheon = Some("god_of_the_sea".to_string());
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_builders_price_pantheon_and_cs_improvements();

        let boat_bonus = ai.pantheon_and_cs_improvement_bonus(
            &g,
            0,
            sea_pos,
            &g.map.tiles[&sea_pos],
            "fishing_boats",
            &g.rules.improvements["fishing_boats"],
            false,
            GrandStrategy::Science,
        );
        assert!(
            boat_bonus > 1.0,
            "God of the Sea should price +1 Prod on Fishing Boats, got {boat_bonus}"
        );

        let maha_bonus = ai.pantheon_and_cs_improvement_bonus(
            &g,
            0,
            maha_pos,
            &g.map.tiles[&maha_pos],
            "mahavihara",
            &g.rules.improvements["mahavihara"],
            false,
            GrandStrategy::Science,
        );
        assert!(
            maha_bonus > 45.0,
            "First Mahavihara beside Campus should price adjacent Science + free tech, got {maha_bonus}"
        );
    }
}
