//! `dams-price-industry-housing-and-floods`: price Dam districts across all
//! victory lanes by their Industrial Zone `+2` major adjacency lift (scaling
//! with Coal Power Plants and Industrial Zone adjacency cards), future
//! Industrial Zone triangle setup, floodplain river-basin protection, and
//! Hydroelectric Dam clean-power unlock.
//!
//! **Why (general Civ VI tournament mastery + `production_arms.rs` audit).**
//! - In `src/ai/advanced/production_arms.rs`, `dam` carries a `0.0` strategic
//!   family value on Science, Culture, Diplomacy, Conquest, Expansion, and
//!   Religion (only `GrandStrategy::Recovery` gives `180.0`), while
//!   `iz_support_neighbor_adjacency_nudge` caps retroactive adjacency at a
//!   `24.0` tiebreak.
//! - In Civilization VI Gathering Storm, a Dam consumes **zero specialty
//!   district slots** and delivers four compounding returns across every lane:
//!   1. **`+2` Production adjacency** to every adjacent Industrial Zone (across
//!      one or multiple own cities), scaling to **`+4..+8` Production/turn**
//!      with Craftsmen / Five-Year Plan and a Coal Power Plant.
//!   2. **Permanent flood damage immunity** for every own district,
//!      improvement, and floodplain tile along the river basin.
//!   3. **Unlocks the Hydroelectric Dam** (`+6` zero-fuel Clean Power with
//!      zero CO2 emissions).
//!   4. **`+3` Housing and `+1` Amenity** (already partially counted by generic
//!      housing/amenity terms, reinforced here by the industry & flood value).
//!
//! **The rule (100% Civ VI tournament-legal, FOW-clean, all lanes).**
//! - Hooks via a zero-deletion additive term in `production_arms.rs`'s
//!   District arm (`+ self.dam_industry_and_flood_bonus(...)`).
//! - Scaled by `chain_horizon(g, ChainRung::District)` and capped at `420.0`
//!   so high-synergy Dams compete strongly with mid-game filler across every
//!   victory lane without overriding Spaceports, Wonders, or war defense.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Cap on the additive Dam industry/flood/clean-power score.
const DAM_BONUS_CAP: f64 = 420.0;

/// Cap on the floodplain river-basin protection component.
const DAM_FLOOD_PROTECTION_CAP: f64 = 110.0;

impl AdvancedAi {
    /// Whether `pos` holds a standing, founded, or queued Industrial Zone
    /// owned by `pid`, returning the owning city id when found.
    fn own_iz_city_at(g: &Game, pid: usize, pos: Pos) -> Option<u32> {
        let iz_family = crate::name!("industrial_zone");
        if let Some(tile) = g.map.get(pos) {
            if let Some(owner_cid) = tile.owner_city {
                if g.cities.get(&owner_cid).is_some_and(|c| c.owner == pid) {
                    if tile
                        .district
                        .is_some_and(|d| g.district_family(d) == iz_family)
                        || tile
                            .district_foundation
                            .as_ref()
                            .is_some_and(|f| g.district_family(f.district) == iz_family)
                    {
                        return Some(owner_cid);
                    }
                }
            }
        }
        g.cities.values().find_map(|city| {
            (city.owner == pid
                && city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, pos: qpos }
                        if *qpos == pos && g.district_family(*district) == iz_family)
                }))
            .then_some(city.id)
        })
    }

    /// Whether `pos` is a clean owned land hex that could host a future
    /// Industrial Zone alongside this Dam.
    fn plausible_future_iz_beside_dam(g: &Game, pid: usize, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if g.rules.is_water(tile)
            || tile.terrain == "mountain"
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
        {
            return false;
        }
        tile.owner_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|c| c.owner == pid)
    }

    /// Additive District arm value for a Dam (`district` in family `"dam"`)
    /// capturing Industrial Zone major adjacency, future IZ triangle setup,
    /// river-basin flood protection, and Hydroelectric Dam clean-power runway.
    /// Exact `0.0` when the gene is off or for non-Dam districts.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dam_industry_and_flood_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        plan: &StrategicPlan,
        pricing_lane: GrandStrategy,
    ) -> f64 {
        if !self.dams_price_industry_housing_and_floods
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.district_family(district) != "dam"
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return 0.0;
        }

        let prod_weight = self
            .yield_value(
                Yields {
                    production: 1.0,
                    ..Yields::default()
                },
                pricing_lane,
            )
            .max(1.5);
        let coal_plant = crate::name!("coal_power_plant");
        let adj_card_pct = g
            .policy_effect(pid, crate::name!("industrial_zone_adjacency_pct"))
            .max(0.0);

        // 1. Direct +2 Production major adjacency to adjacent own Industrial Zones.
        let mut iz_bonus = 0.0_f64;
        let mut adjacent_izs = 0usize;
        let mut future_iz_bonus = 0.0_f64;
        for nbr in g.nbrs(pos) {
            if let Some(iz_cid) = Self::own_iz_city_at(g, pid, nbr) {
                adjacent_izs += 1;
                let has_coal = g.cities.get(&iz_cid).is_some_and(|c| {
                    c.buildings
                        .iter()
                        .any(|b| *b == coal_plant && !c.pillaged_buildings.contains(b))
                });
                let card_mult = 1.0 + adj_card_pct / 100.0;
                let plant_mult = if has_coal { 2.0 } else { 1.0 };
                // Even before Craftsmen/Coal Plant are active, an IZ's +2 Dam
                // adjacency is a durable mid/late-game multiplier.
                let effective_prod = 2.0 * (card_mult * plant_mult).max(1.35);
                iz_bonus += effective_prod * prod_weight * 22.0;
            } else if Self::plausible_future_iz_beside_dam(g, pid, nbr) {
                let mut setup = 55.0;
                let has_extra_synergy = g.nbrs(nbr).into_iter().any(|n2| {
                    n2 != pos
                        && g.map.get(n2).is_some_and(|t| {
                            t.hills
                                || t.improvement
                                    .is_some_and(|imp| matches!(imp.as_str(), "mine" | "quarry"))
                                || t.district.is_some_and(|d| {
                                    matches!(
                                        g.district_family(d).as_str(),
                                        "aqueduct" | "canal" | "dam"
                                    )
                                })
                        })
                });
                if has_extra_synergy {
                    setup += 25.0;
                }
                future_iz_bonus = future_iz_bonus.max(setup);
            }
        }
        let industry_value = if adjacent_izs > 0 {
            iz_bonus
        } else {
            future_iz_bonus
        };

        // 2. River-basin flood protection for own improvements, districts, and floodplains.
        let mut protected_hexes = BTreeSet::new();
        for river in g.map.floodplains_at(pos) {
            for &tile_pos in river.iter() {
                protected_hexes.insert(tile_pos);
            }
        }
        let mut flood_value = 0.0_f64;
        for tile_pos in protected_hexes {
            let Some(tile) = g.map.get(tile_pos) else {
                continue;
            };
            let owned_by_us = tile
                .owner_city
                .and_then(|owner_cid| g.cities.get(&owner_cid))
                .is_some_and(|c| c.owner == pid);
            if !owned_by_us {
                continue;
            }
            flood_value += 5.0;
            if tile.district.is_some() {
                flood_value += 30.0;
            } else if tile.improvement.is_some() && !tile.pillaged {
                flood_value += 12.0;
            }
        }
        flood_value = flood_value.min(DAM_FLOOD_PROTECTION_CAP);

        // 3. Hydroelectric Dam (+6 zero-fuel Clean Power) runway.
        let has_electricity = g.players[pid].techs.contains(&crate::name!("electricity"));
        let has_industrialization = g.players[pid]
            .techs
            .contains(&crate::name!("industrialization"));
        let has_power_consumer = city.buildings.iter().any(|b| {
            matches!(
                b.as_str(),
                "factory"
                    | "research_lab"
                    | "broadcast_center"
                    | "stock_exchange"
                    | "stadium"
                    | "aquatics_center"
                    | "seaport"
                    | "airport"
            )
        });
        let power_value = if has_electricity {
            85.0
        } else if has_industrialization || has_power_consumer {
            55.0
        } else {
            0.0
        };

        let raw = industry_value + flood_value + power_value;
        (raw * self.chain_horizon(g, ChainRung::District)).clamp(0.0, DAM_BONUS_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dam_fixture() -> (Game, u32, Pos, Pos) {
        let mut g = Game::new_full(2, 28, 18, 97_502, 250, 0, false);
        g.units.clear();
        g.turn = 110;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 9);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(22, 9), None);
        g.cities.get_mut(&cap).unwrap().pop = 8;
        g.players[0].techs.insert(crate::name!("buttress"));
        g.players[0].techs.insert(crate::name!("apprenticeship"));
        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0].gold = 400.0;
        g.players[0].gold_per_turn = 30.0;

        let ring1: Vec<Pos> = g.nbrs(center).into_iter().collect();
        let dam_pos = ring1[0];
        let iz_pos = ring1
            .iter()
            .copied()
            .find(|&p| p != dam_pos && g.wdist(p, dam_pos) == 1)
            .expect("adjacent ring-1 IZ tile");
        let farm_pos = g
            .nbrs(dam_pos)
            .into_iter()
            .find(|&p| p != center && p != iz_pos)
            .expect("adjacent floodplain farm tile");
        let isolated_dam_pos = ring1
            .iter()
            .copied()
            .find(|&p| p != dam_pos && p != iz_pos && g.wdist(p, iz_pos) == 2)
            .expect("ring-1 tile away from IZ");

        for &p in &[dam_pos, iz_pos, farm_pos, isolated_dam_pos] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        g.map.tiles.get_mut(&dam_pos).unwrap().feature =
            Some(crate::name!("grassland_floodplains"));
        g.map.tiles.get_mut(&farm_pos).unwrap().feature =
            Some(crate::name!("grassland_floodplains"));
        g.map.tiles.get_mut(&farm_pos).unwrap().improvement = Some(crate::name!("farm"));
        g.map.tiles.get_mut(&isolated_dam_pos).unwrap().feature =
            Some(crate::name!("grassland_floodplains"));
        g.map
            .set_floodplains(vec![vec![dam_pos, farm_pos], vec![isolated_dam_pos]]);

        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("factory"));
        g.board_written();
        (g, cap, dam_pos, isolated_dam_pos)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().dams_price_industry_housing_and_floods);
        assert!(!AdvancedAi::legacy().dams_price_industry_housing_and_floods);
        let mut ai = AdvancedAi::new();
        ai.enable_dams_price_industry_housing_and_floods();
        assert!(ai.dams_price_industry_housing_and_floods);
        ai.disable_dams_price_industry_housing_and_floods();
        assert!(!ai.dams_price_industry_housing_and_floods);
    }

    #[test]
    fn dam_beside_industrial_zone_and_floodplain_lifts_production_value_on_science_lane() {
        let (g, cap, dam_pos, isolated_dam_pos) = dam_fixture();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_dams_price_industry_housing_and_floods();

        let plan = on.assess(&g, 0);
        let counts = on.counts(&g, 0);
        let dam = crate::name!("dam");

        assert_eq!(
            off.dam_industry_and_flood_bonus(
                &g,
                0,
                cap,
                dam,
                dam_pos,
                &plan,
                GrandStrategy::Science
            ),
            0.0,
            "off is exact no-op"
        );
        let iz_dam_bonus = on.dam_industry_and_flood_bonus(
            &g,
            0,
            cap,
            dam,
            dam_pos,
            &plan,
            GrandStrategy::Science,
        );
        let isolated_bonus = on.dam_industry_and_flood_bonus(
            &g,
            0,
            cap,
            dam,
            isolated_dam_pos,
            &plan,
            GrandStrategy::Science,
        );
        assert!(
            iz_dam_bonus > isolated_bonus + 80.0 && iz_dam_bonus > 160.0,
            "IZ-adjacent floodplain Dam ({iz_dam_bonus:.1}) must decisively outscore isolated Dam ({isolated_bonus:.1})"
        );

        let item = Item::District {
            district: dam,
            pos: dam_pos,
        };
        let off_val = off.production_value(&g, 0, cap, &item, &plan, &counts);
        let on_val = on.production_value(&g, 0, cap, &item, &plan, &counts);
        assert!(
            on_val > off_val + 10.0,
            "production_value should jump cleanly on Science lane: off={off_val:.1}, on={on_val:.1}"
        );
    }
}
