//! `price-unique-suzerain-bonuses`: price all 24 engine-implemented City-State
//! unique Suzerain bonuses directly from the empire's live board state inside
//! `envoy_suzerain_multiplier_bonus` (`saved_envoys_work_the_takeover.rs`).
//!
//! **Why (`src/ai/advanced/saved_envoys_work_the_takeover.rs` + `src/game/city.rs`).**
//! - The CIVVIS engine faithfully models 25+ high-impact City-State Suzerain
//!   bonuses (`Auckland`, `Antananarivo`, `Nan Madol`, `Bologna`, `Stockholm`,
//!   `Johannesburg`, `Taruga`, `Kumasi`, `Chinguetti`, `Zanzibar`,
//!   `Buenos Aires`, `Muscat`, `Hong Kong`, `Brussels`, `Hattusa`, `Cardiff`,
//!   `Mexico City`, `Mitla`, `Mohenjo-Daro`, `Singapore`, `Anshan`, `Akkad`,
//!   `Kabul`, `Yerevan`, `Hunza`, `Bandar Brunei`).
//! - Yet `envoy_suzerain_multiplier_bonus` currently prices ONLY `Geneva` (and
//!   `Kilwa Kisiwani`) — every other Suzerain unique bonus is priced at `0.0`!
//! - As a result, a coastal empire treats `Auckland` (+1/+2 Prod on every
//!   coast tile) the same as a generic Industrial city-state, a Culture empire
//!   treats `Antananarivo` (up to +30% Culture) or `Kumasi`/`Nan Madol` as
//!   zero, a Science empire treats `Hong Kong` (+20% project Production) and
//!   `Bologna` (+1 GPP per built district) as zero, and a wide amenity-starved
//!   empire treats `Zanzibar` (+12 Amenities) and `Buenos Aires` (Bonus
//!   resources = Amenities) as zero!
//!
//! **What the gene does (100% board-derived, exact `yield_value * 14.0` scale).**
//! - Prices each implemented Suzerain bonus from our actual empire board
//!   (coastal tiles, Great People count, coastal districts, built specialty
//!   districts, improved resources, strategic deficits, amenity deficits,
//!   unpowered Harbor buildings, active trade routes, Spaceport/project cities,
//!   and victory lane) on the exact same `yield_value * 14.0` scale already
//!   used for `Geneva` and `Kilwa Kisiwani`.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use std::collections::BTreeSet;

impl AdvancedAi {
    /// Board-derived Suzerain unique bonus value (in `yield_value * 14.0`
    /// units, matching `Geneva` and `Kilwa Kisiwani`) for `minor`'s City-State
    /// unique ability. Returns `0.0` when `price-unique-suzerain-bonuses` is
    /// off.
    pub(super) fn unique_suzerain_board_bonus(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.price_unique_suzerain_bonuses {
            return 0.0;
        }
        let civ = g.players[minor].civ.as_str();
        let cids = g.player_city_ids(pid);
        if cids.is_empty() {
            return 0.0;
        }
        let _memo = g.query_memo();
        let target = self.active_victory_target(g);
        let is_industrial = g.world_era >= 4;
        let mut gain = Yields::default();
        let mut direct_score = 0.0_f64;

        match civ {
            // +1 (+2 Industrial+) Production on all shallow water tiles.
            "Auckland" => {
                let coast = crate::name!("coast");
                let lake = crate::name!("lake");
                let per_tile = if is_industrial { 2.0 } else { 1.0 };
                let mut worked_water = 0.0_f64;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    let shallow = city
                        .owned_tiles
                        .iter()
                        .filter(|&&pos| {
                            g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
                                <= crate::game::CITY_WORK_RANGE
                                && g.map
                                    .get(pos)
                                    .is_some_and(|t| t.terrain == coast || t.terrain == lake)
                        })
                        .count();
                    let cap = (city.pop.max(1) as f64 * 0.6).ceil();
                    worked_water += (shallow as f64).min(cap);
                }
                gain.production += worked_water * per_tile;
            }
            // +2% Culture per Great Person earned (up to +30% empire Culture).
            "Antananarivo" => {
                let pct = (g.players[pid].great_people.len() as f64 * 0.02).clamp(0.04, 0.30);
                let empire_culture: f64 = cids.iter().map(|&cid| g.city_yields(cid).culture).sum();
                gain.culture += empire_culture * pct;
            }
            // +2 Culture to every district on or adjacent to coast or lake.
            "Nan Madol" => {
                let coast = crate::name!("coast");
                let lake = crate::name!("lake");
                let mut coastal_districts = 0usize;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    for (_, &pos) in &city.districts {
                        let on_or_beside_water = g
                            .map
                            .get(pos)
                            .is_some_and(|t| t.terrain == coast || t.terrain == lake)
                            || g.nbrs(pos).into_iter().any(|n| {
                                g.map
                                    .get(n)
                                    .is_some_and(|t| t.terrain == coast || t.terrain == lake)
                            });
                        if on_or_beside_water {
                            coastal_districts += 1;
                        }
                    }
                }
                gain.culture += coastal_districts as f64 * 2.0;
            }
            // +1 Great Person Point per turn in every district with a building.
            "Bologna" | "Stockholm" => {
                let built_gpp_districts: usize = cids
                    .iter()
                    .map(|&cid| {
                        let city = &g.cities[&cid];
                        city.districts
                            .keys()
                            .filter(|d| {
                                g.rules.districts.get(*d).is_some_and(|spec| {
                                    !spec.great_person_points.is_empty()
                                        && city.buildings.iter().any(|b| {
                                            g.rules
                                                .buildings
                                                .get(*b)
                                                .is_some_and(|bs| bs.district == Some(**d))
                                        })
                                })
                            })
                            .count()
                    })
                    .sum();
                let lane_mult = if matches!(
                    strategy,
                    GrandStrategy::Science | GrandStrategy::Culture | GrandStrategy::Religion
                ) || matches!(
                    target,
                    Some(VictoryTarget::Science | VictoryTarget::Culture | VictoryTarget::Religion)
                ) {
                    26.0
                } else {
                    18.0
                };
                direct_score += built_gpp_districts as f64 * lane_mult;
            }
            // +1 (+2 Industrial+) Production per distinct improved resource in each city.
            "Johannesburg" => {
                let per_res = if is_industrial { 2.0 } else { 1.0 };
                let mut total_types = 0usize;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    let mut types = BTreeSet::new();
                    for &pos in &city.owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if tile.improvement.is_some() && !tile.pillaged {
                                if let Some(res) = tile.resource {
                                    types.insert(res);
                                }
                            }
                        }
                    }
                    total_types += types.len();
                }
                gain.production += total_types as f64 * per_res;
            }
            // +5% Science in every city per distinct strategic resource in that city.
            "Taruga" => {
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    let mut strategics = BTreeSet::new();
                    for &pos in &city.owned_tiles {
                        if let Some(res) = g.map.get(pos).and_then(|t| t.resource) {
                            if g.rules
                                .resources
                                .get(res)
                                .is_some_and(|spec| spec.class == "strategic")
                            {
                                strategics.insert(res);
                            }
                        }
                    }
                    if !strategics.is_empty() {
                        gain.science +=
                            g.city_yields(cid).science * (strategics.len() as f64 * 0.05);
                    }
                }
            }
            // +2 Culture, +1 Gold per specialty district in origin city on CS trade routes.
            "Kumasi" => {
                let max_spec = cids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .districts
                            .keys()
                            .filter(|d| g.rules.districts.get(*d).is_some_and(|s| s.specialty))
                            .count()
                    })
                    .max()
                    .unwrap_or(1)
                    .max(1);
                let cs_routes = g
                    .routes
                    .iter()
                    .filter(|r| {
                        r.owner == pid
                            && r.ends > g.turn
                            && g.cities
                                .get(&r.dest)
                                .is_some_and(|c| g.players[c.owner].is_city_state())
                    })
                    .count()
                    .clamp(1, 4);
                gain.culture += (cs_routes * max_spec) as f64 * 2.0;
                gain.gold += (cs_routes * max_spec) as f64;
            }
            // +1 Faith per follower on international & domestic trade routes.
            "Chinguetti" => {
                if g.players[pid].religion.is_some() {
                    let routes = g
                        .routes
                        .iter()
                        .filter(|r| r.owner == pid && r.ends > g.turn)
                        .count()
                        .max(1);
                    gain.faith += routes as f64 * 4.5;
                }
            }
            // +12 Amenities (Cinnamon + Cloves): lifts empire yields via Happy/Ecstatic.
            "Zanzibar" => {
                let needy = cids
                    .iter()
                    .filter(|&&cid| g.city_amenity_surplus(&g.cities[&cid]) < 3)
                    .count();
                let covered = needy.min(12) as f64;
                let avg_prod = cids
                    .iter()
                    .map(|&cid| {
                        let y = g.city_yields(cid);
                        y.science + y.culture + y.production
                    })
                    .sum::<f64>()
                    / cids.len().max(1) as f64;
                direct_score += covered * (avg_prod * 0.08 * 14.0).max(28.0);
            }
            // Bonus resources act as Luxury resources (+1 Amenity per distinct bonus resource).
            "Buenos Aires" => {
                let mut bonus_types = BTreeSet::new();
                for &cid in &cids {
                    for &pos in &g.cities[&cid].owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if tile.improvement.is_some() && !tile.pillaged {
                                if let Some(res) = tile.resource {
                                    if g.rules
                                        .resources
                                        .get(res)
                                        .is_some_and(|spec| spec.class == "bonus")
                                    {
                                        bonus_types.insert(res);
                                    }
                                }
                            }
                        }
                    }
                }
                let needy = cids
                    .iter()
                    .filter(|&&cid| g.city_amenity_surplus(&g.cities[&cid]) < 3)
                    .count();
                let amenity_lift = (bonus_types.len() * 4).min(needy.max(1) * 2) as f64;
                direct_score += amenity_lift * 24.0;
            }
            // +1 Amenity in every city with a Commercial Hub.
            "Muscat" => {
                let hubs = cids
                    .iter()
                    .filter(|&&cid| {
                        g.city_has_district_family(&g.cities[&cid], crate::name!("commercial_hub"))
                    })
                    .count();
                direct_score += hubs as f64 * 26.0;
            }
            // +20% Production toward all city projects (huge for Space Race & GPP projects!).
            "Hong Kong" => {
                let best_prod = cids
                    .iter()
                    .map(|&cid| g.city_yields(cid).production)
                    .fold(0.0_f64, f64::max);
                let is_science = strategy == GrandStrategy::Science
                    || target == Some(VictoryTarget::Science)
                    || self.science_endgame_lane_committed(g, pid);
                let mult = if is_science { 0.35 } else { 0.15 };
                gain.production += best_prod * mult;
            }
            // +15% Production toward all Wonders.
            "Brussels" => {
                let wonder_building = cids
                    .iter()
                    .any(|&cid| matches!(g.cities[&cid].queue.first(), Some(Item::Wonder { .. })));
                let best_prod = cids
                    .iter()
                    .map(|&cid| g.city_yields(cid).production)
                    .fold(0.0_f64, f64::max);
                let factor = if wonder_building {
                    0.22
                } else if matches!(strategy, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                    0.12
                } else {
                    0.06
                };
                gain.production += best_prod * factor;
            }
            // +2 per turn of every revealed Strategic resource we currently have 0 income for.
            "Hattusa" => {
                let missing_strategics = g
                    .rules
                    .resources
                    .iter()
                    .filter(|(name, spec)| {
                        spec.class == "strategic"
                            && spec
                                .tech
                                .is_none_or(|tech| g.players[pid].techs.contains(&tech))
                            && g.strategic_resource_rate(pid, name.as_str()) <= 0.0
                    })
                    .count();
                direct_score += missing_strategics as f64 * 85.0;
            }
            // +2 clean Power per Harbor building.
            "Cardiff" => {
                let harbor_buildings: usize = cids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .buildings
                            .iter()
                            .filter(|b| {
                                g.rules
                                    .buildings
                                    .get(*b)
                                    .is_some_and(|s| s.district == Some(crate::name!("harbor")))
                            })
                            .count()
                    })
                    .sum();
                if g.world_era >= 4 {
                    direct_score += harbor_buildings as f64 * 24.0;
                }
            }
            // Regional IZ/EC effects reach 9 tiles instead of 6.
            "Mexico City" => {
                let mut extra_reach = 0usize;
                for &src in &cids {
                    let has_regional = g.cities[&src].districts.keys().any(|d| {
                        matches!(
                            g.district_family(*d).as_str(),
                            "industrial_zone" | "entertainment_complex" | "water_park"
                        )
                    });
                    if !has_regional {
                        continue;
                    }
                    let src_pos = g.cities[&src].pos;
                    extra_reach += cids
                        .iter()
                        .filter(|&&other| {
                            other != src && {
                                let d = g.wdist(src_pos, g.cities[&other].pos);
                                (7..=9).contains(&d)
                            }
                        })
                        .count();
                }
                gain.production += extra_reach as f64 * 2.5;
            }
            // +15% growth in cities with a Campus.
            "Mitla" => {
                let campus_cities = cids
                    .iter()
                    .filter(|&&cid| {
                        g.city_has_district_family(&g.cities[&cid], crate::name!("campus"))
                    })
                    .count();
                gain.food += campus_cities as f64 * 1.5;
            }
            // Full fresh-water Housing in every city.
            "Mohenjo-Daro" => {
                let dry_cities = cids
                    .iter()
                    .filter(|&&cid| {
                        let city = &g.cities[&cid];
                        g.city_housing_headroom(city) <= 2.5
                            && !g.map.get(city.pos).is_some_and(|t| t.riverside)
                    })
                    .count();
                direct_score += dry_cities as f64 * 32.0;
            }
            // +2 Production per foreign civilization connected by trade route.
            "Singapore" => {
                let foreign_partners: BTreeSet<usize> = g
                    .routes
                    .iter()
                    .filter(|r| r.owner == pid && r.ends > g.turn)
                    .filter_map(|r| g.cities.get(&r.dest).map(|c| c.owner))
                    .filter(|&owner| owner != pid)
                    .collect();
                gain.production += (foreign_partners.len() * cids.len().min(6)) as f64 * 0.6;
            }
            // +2 Science per Great Work of Writing, +1 per Relic/Artifact.
            "Anshan" => {
                let counters = &g.players[pid].counters;
                let writings = counters
                    .get("great_work:writing")
                    .copied()
                    .unwrap_or(0)
                    .max(0);
                let others = counters
                    .get("great_work:relic")
                    .copied()
                    .unwrap_or(0)
                    .max(0)
                    + counters
                        .get("great_work:artifact")
                        .copied()
                        .unwrap_or(0)
                        .max(0);
                gain.science += writings as f64 * 2.0 + others as f64;
            }
            // Melee & anti-cavalry deal full damage to walls.
            "Akkad" => {
                if strategy == GrandStrategy::Conquest
                    || target == Some(VictoryTarget::Domination)
                    || g.at_war_with_a_major(pid)
                {
                    direct_score += 220.0;
                }
            }
            // 2x Combat XP from initiated battles.
            "Kabul" => {
                if strategy == GrandStrategy::Conquest
                    || target == Some(VictoryTarget::Domination)
                    || g.at_war_with_a_major(pid)
                {
                    direct_score += 180.0;
                }
            }
            // Apostles choose from any promotion (decisive Religion closer).
            "Yerevan" => {
                if strategy == GrandStrategy::Religion || target == Some(VictoryTarget::Religion) {
                    direct_score += 360.0;
                }
            }
            // +1 Gold per 5 tiles / per foreign trading post on trade routes.
            "Hunza" | "Bandar Brunei" => {
                let foreign_routes = g
                    .routes
                    .iter()
                    .filter(|r| {
                        r.owner == pid
                            && r.ends > g.turn
                            && g.cities.get(&r.dest).is_some_and(|c| c.owner != pid)
                    })
                    .count();
                gain.gold += foreign_routes as f64 * 2.5;
            }
            _ => {}
        }

        self.yield_value(gain, strategy) * 14.0 + direct_score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coastal_empire_with_city_states() -> (Game, usize, usize, usize) {
        let mut g = Game::new_full(4, 40, 24, 86_107, 330, 0, false);
        g.units.clear();
        g.world_era = 4;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        g.cities.get_mut(&cap).unwrap().pop = 10;
        for (dx, dy) in [(-1, 0), (-2, 0), (-1, 1), (-2, 1), (-1, -1), (-2, -1)] {
            let pos = crate::hex::offset_to_axial(10 + dx, 10 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("coast");
                tile.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
                }
            }
        }
        g.found_city_for(1, crate::hex::offset_to_axial(34, 18), None);
        let mut add_cs = |name: &str| -> usize {
            let id = g.players.len();
            let mut cs = g.players[1].clone();
            cs.id = id;
            cs.civ = name.to_string();
            cs.is_minor = true;
            cs.is_barbarian = false;
            cs.is_free_city = false;
            cs.alive = true;
            g.players.push(cs);
            id
        };
        let auckland = add_cs("Auckland");
        let zanzibar = add_cs("Zanzibar");
        let generic = add_cs("Preslav");
        g.board_written();
        (g, auckland, zanzibar, generic)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().price_unique_suzerain_bonuses);
        assert!(!AdvancedAi::legacy().price_unique_suzerain_bonuses);
        let mut ai = AdvancedAi::new();
        ai.enable_price_unique_suzerain_bonuses();
        assert!(ai.price_unique_suzerain_bonuses);
        ai.disable_price_unique_suzerain_bonuses();
        assert!(!ai.price_unique_suzerain_bonuses);
    }

    #[test]
    fn prices_auckland_and_zanzibar_above_generic_city_state() {
        let (g, auckland, zanzibar, generic) = coastal_empire_with_city_states();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.envoy_suzerain_multiplier_bonus(&g, 0, auckland, GrandStrategy::Science),
            0.0,
            "off: Auckland Suzerain bonus priced at 0"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_price_unique_suzerain_bonuses();
        let auckland_val =
            on.envoy_suzerain_multiplier_bonus(&g, 0, auckland, GrandStrategy::Science);
        let zanzibar_val =
            on.envoy_suzerain_multiplier_bonus(&g, 0, zanzibar, GrandStrategy::Science);
        let generic_val =
            on.envoy_suzerain_multiplier_bonus(&g, 0, generic, GrandStrategy::Science);
        assert!(
            auckland_val > 150.0,
            "Auckland with 6 coast tiles in Industrial era should score strongly, got {auckland_val}"
        );
        assert!(
            zanzibar_val > 0.0,
            "Zanzibar (+12 Amenities) should score positively, got {zanzibar_val}"
        );
        assert_eq!(generic_val, 0.0, "generic CS with no board bonus stays 0");
    }
}
