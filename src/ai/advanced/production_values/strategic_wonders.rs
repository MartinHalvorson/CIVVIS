//! Additional strategic wonder valuations for [`AdvancedAi::strategic_wonder_value`].
//!
//! Prices the high-impact `spec.effects` and `contextual_modifiers` keys that
//! `data/wonders.json` already carries and the engine already honors, following
//! the same two rules as `strategic_wonder_value`:
//! 1. Discrete empire-wide rewards (free builders, builder charges, envoy
//!    grants, policy slots, governor titles, Great Engineer charges) in the
//!    lane's own units.
//! 2. Tile and percentage multipliers converted to equivalent per-turn yields
//!    so the caller's existing `yield_value(..) * 45.0` prices them in the
//!    chosen lane's currency.
//!
//! Every board lookup is gated behind a non-zero effect key check so wonders
//! that carry none of these keys pay zero hot-path overhead.

use super::*;

fn effect(spec: &crate::rules::WonderSpec, key: &str) -> f64 {
    spec.effects.get(key).copied().unwrap_or(0.0)
}

fn empire_yield(g: &Game, pid: usize, pick: fn(&crate::rules::Yields) -> f64) -> f64 {
    g.player_city_ids(pid)
        .into_iter()
        .map(|other| pick(&g.city_yields(other)))
        .sum()
}

impl AdvancedAi {
    /// Tile-driven Science wonder payloads: Ruhr Valley mines/quarries and
    /// Etemenanki marshes/floodplains.
    pub(super) fn add_science_tile_wonder_yields(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        equivalent: &mut crate::rules::Yields,
    ) {
        let mine_prod = effect(spec, "city_mine_quarry_production");
        if mine_prod != 0.0 {
            let city = &g.cities[&cid];
            let mine_name = crate::name!("mine");
            let quarry_name = crate::name!("quarry");
            let mines = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map.get(pos).is_some_and(|tile| {
                            matches!(
                                tile.improvement,
                                Some(imp) if imp == mine_name || imp == quarry_name
                            )
                        })
                })
                .count() as f64;
            equivalent.production +=
                mines * mine_prod * (1.0 + effect(spec, "city_production_pct") / 100.0);
        }

        let marsh_sci = effect(spec, "empire_marsh_science");
        let marsh_prod = effect(spec, "empire_marsh_production");
        if marsh_sci != 0.0 || marsh_prod != 0.0 {
            let marsh_name = crate::name!("marsh");
            let mut marshes = 0usize;
            for other_cid in g.player_city_ids(pid) {
                let other = &g.cities[&other_cid];
                marshes += other
                    .owned_tiles
                    .iter()
                    .filter(|&&pos| {
                        g.wdist(other.pos, pos) <= 3
                            && g.map
                                .get(pos)
                                .is_some_and(|tile| tile.feature == Some(marsh_name))
                    })
                    .count();
            }
            let worked = marshes as f64 * 0.70;
            equivalent.science += worked * marsh_sci;
            equivalent.production += worked * marsh_prod;
        }

        let fp_sci = effect(spec, "city_floodplain_science");
        let fp_prod = effect(spec, "city_floodplain_production");
        if fp_sci != 0.0 || fp_prod != 0.0 {
            let city = &g.cities[&cid];
            let floodplains = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map.get(pos).is_some_and(|tile| {
                            matches!(
                                tile.feature.as_deref(),
                                Some(
                                    "floodplains" | "grassland_floodplains" | "plains_floodplains"
                                )
                            )
                        })
                })
                .count() as f64;
            let worked = floodplains * 0.70;
            equivalent.science += worked * fp_sci;
            equivalent.production += worked * fp_prod;
        }
    }

    /// Cross-lane strategic wonder payloads for the four non-conquest victory
    /// lanes (Science, Culture, Religion, Diplomacy): Kilwa Kisiwani,
    /// Mausoleum at Halicarnassus, Pyramids, Oracle, Forbidden City, Big Ben,
    /// and Casa de Contratación.
    pub(super) fn add_cross_lane_strategic_wonder_effects(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut crate::rules::Yields,
    ) -> f64 {
        if !matches!(
            lane,
            GrandStrategy::Science
                | GrandStrategy::Culture
                | GrandStrategy::Religion
                | GrandStrategy::Diplomacy
        ) {
            return 0.0;
        }
        let mut direct = 0.0;
        Self::add_kilwa_wonder_value(g, pid, cid, spec, lane, equivalent, &mut direct);
        Self::add_mausoleum_wonder_value(g, cid, spec, lane, equivalent, &mut direct);
        Self::add_pyramids_and_oracle_value(g, pid, cid, spec, lane, &mut direct);
        Self::add_policy_slot_and_governor_wonder_value(g, pid, spec, equivalent, &mut direct);
        if self.plays_planning_rules() {
            Self::add_bbg_empire_wonder_yields(g, pid, spec, lane, equivalent);
            Self::add_league_route_and_land_wonders(g, pid, spec, equivalent, &mut direct);
        }
        direct
    }

    /// BBG-specific empire wonder payloads (`mods/better-balanced-game/wonders.json`):
    /// Hagia Sophia's `+2 Science` per Shrine (`empire_shrine_science`) and
    /// Meenakshi Temple's `+1 Faith` on Woods/Rainforest (`empire_woods_rainforest_faith`).
    fn add_bbg_empire_wonder_yields(
        g: &Game,
        pid: usize,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut crate::rules::Yields,
    ) {
        let shrine_sci = effect(spec, "empire_shrine_science");
        if shrine_sci != 0.0 {
            let shrine = crate::name!("shrine");
            let shrines = g
                .player_city_ids(pid)
                .into_iter()
                .filter(|cid| {
                    g.cities[cid]
                        .buildings
                        .iter()
                        .any(|b| g.building_is_family(*b, shrine))
                })
                .count() as f64;
            equivalent.science += shrines * shrine_sci;
        }
        let wr_faith = effect(spec, "empire_woods_rainforest_faith");
        if wr_faith != 0.0 && matches!(lane, GrandStrategy::Religion | GrandStrategy::Culture) {
            let forest = crate::name!("forest");
            let jungle = crate::name!("jungle");
            let mut tiles = 0usize;
            for other_cid in g.player_city_ids(pid) {
                let other = &g.cities[&other_cid];
                tiles += other
                    .owned_tiles
                    .iter()
                    .filter(|&&pos| {
                        g.wdist(other.pos, pos) <= 3
                            && g.map.get(pos).is_some_and(|tile| {
                                matches!(tile.feature, Some(f) if f == forest || f == jungle)
                            })
                    })
                    .count();
            }
            equivalent.faith += (tiles as f64 * 0.65) * wr_faith;
        }
    }

    /// EXPERIMENT: by the coin `exp_wonders`, what the league's Wonders pay on routes and on
    /// the land of the whole empire: Great Zimbabwe's two routes and two Traders, the
    /// University of Sankore's Science and Gold on every route, Chichen Itza's Rainforest and
    /// Mont St. Michel's Floodplains. A route more is worth what the seat's routes pay now.
    fn add_league_route_and_land_wonders(
        g: &Game,
        pid: usize,
        spec: &crate::rules::WonderSpec,
        equivalent: &mut crate::rules::Yields,
        direct: &mut f64,
    ) {
        if !g.base_ruleset.uses_bbg() || !g.players[pid].counters.contains_key("exp_wonders") {
            return;
        }
        let more = effect(spec, "trade_route_capacity");
        let science = effect(spec, "empire_route_science");
        let gold = effect(spec, "empire_route_gold");
        if more + science + gold != 0.0 {
            let mut paid = crate::rules::Yields::default();
            let mut running = 0.0;
            for route in g.routes.iter().filter(|route| route.owner == pid) {
                paid.add(g.exp_offered_route_yields(pid, route.origin, route.dest));
                running += 1.0;
            }
            if running > 0.0 {
                equivalent.add_scaled(paid, more / running);
            }
            equivalent.science += (running + more) * science;
            equivalent.gold += (running + more) * gold;
        }
        *direct += effect(spec, "free_trader") * STRATEGIC_WONDER_FREE_UNIT;
        let land = [
            ("empire_rainforest_production", "empire_rainforest_culture"),
            ("empire_floodplain_food", "empire_floodplain_culture"),
        ];
        for (row, (first, culture)) in land.into_iter().enumerate() {
            let (first, culture) = (effect(spec, first), effect(spec, culture));
            if first + culture == 0.0 {
                continue;
            }
            let names: &[Name] = if row == 0 {
                &[crate::name!("jungle")]
            } else {
                &[
                    crate::name!("floodplains"),
                    crate::name!("grassland_floodplains"),
                    crate::name!("plains_floodplains"),
                ]
            };
            let mut worked = 0.0;
            for cid in g.player_city_ids(pid) {
                for pos in &g.city_citizen_plan(cid).worked_tiles {
                    let feature = g.map.get(*pos).and_then(|tile| tile.feature);
                    if feature.is_some_and(|it| names.contains(&it)) {
                        worked += 1.0;
                    }
                }
            }
            equivalent.culture += worked * culture;
            if row == 0 {
                equivalent.production += worked * first;
            } else {
                equivalent.food += worked * first;
            }
        }
    }

    fn add_kilwa_wonder_value(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut crate::rules::Yields,
        direct: &mut f64,
    ) {
        let city_pct = effect(spec, "suzerain_type_city_bonus_pct");
        let empire_pct = effect(spec, "suzerain_type_empire_bonus_pct");
        if city_pct != 0.0 || empire_pct != 0.0 {
            let (mut sci, mut cul, mut rel, mut trade, mut ind) = (0usize, 0, 0, 0, 0);
            for minor in &g.players {
                if minor.alive && minor.is_city_state() && g.suzerain_of(minor.id) == Some(pid) {
                    match g.cs_type(&minor.civ) {
                        "scientific" => sci += 1,
                        "cultural" => cul += 1,
                        "religious" => rel += 1,
                        "trade" => trade += 1,
                        "industrial" => ind += 1,
                        _ => {}
                    }
                }
            }
            if sci + cul + rel + trade + ind > 0 {
                let local = g.city_yields(cid);
                let add_type = |count: usize,
                                local_val: f64,
                                pick: fn(&crate::rules::Yields) -> f64,
                                scale: f64,
                                out: &mut f64| {
                    if count >= 1 {
                        *out += city_pct / 100.0 * local_val * scale;
                    }
                    if count >= 2 && empire_pct != 0.0 {
                        *out += empire_pct / 100.0 * empire_yield(g, pid, pick) * scale;
                    }
                };
                add_type(
                    sci,
                    local.science,
                    |y| y.science,
                    1.0,
                    &mut equivalent.science,
                );
                add_type(
                    cul,
                    local.culture,
                    |y| y.culture,
                    1.0,
                    &mut equivalent.culture,
                );
                add_type(rel, local.faith, |y| y.faith, 1.0, &mut equivalent.faith);
                add_type(trade, local.gold, |y| y.gold, 1.0, &mut equivalent.gold);
                add_type(
                    ind,
                    local.production,
                    |y| y.production,
                    0.65,
                    &mut equivalent.production,
                );
            }
        }
        if !spec.contextual_modifiers.is_empty()
            && g.players.iter().any(|p| p.alive && p.is_city_state())
            && spec
                .contextual_modifiers
                .iter()
                .any(|m| m == "kilwa_three_influence_tokens")
        {
            let envoy_value = if lane == GrandStrategy::Diplomacy {
                DIPLOMATIC_ENVOY_PRODUCTION_VALUE
            } else {
                ENVOY_PRODUCTION_VALUE
            };
            *direct += 3.0 * envoy_value;
        }
    }

    fn add_mausoleum_wonder_value(
        g: &Game,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        equivalent: &mut crate::rules::Yields,
        direct: &mut f64,
    ) {
        let coast_sci = effect(spec, "city_coast_science");
        let coast_cul = effect(spec, "city_coast_culture");
        let coast_faith = effect(spec, "city_coast_faith");
        if coast_sci != 0.0 || coast_cul != 0.0 || coast_faith != 0.0 {
            let city = &g.cities[&cid];
            let coast_name = crate::name!("coast");
            let coast_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.wdist(city.pos, pos) <= 3
                        && g.map
                            .get(pos)
                            .is_some_and(|tile| tile.terrain == coast_name)
                })
                .count();
            let worked = (coast_tiles.min(city.pop.max(3) as usize) as f64) * 0.65;
            equivalent.science += worked * coast_sci;
            equivalent.culture += worked * coast_cul;
            equivalent.faith += worked * coast_faith;
        }
        let ge_charges = effect(spec, "great_engineer_charges");
        if ge_charges != 0.0 {
            match lane {
                GrandStrategy::Science => {
                    *direct += ge_charges * STRATEGIC_WONDER_FREE_UNIT * 2.0;
                }
                GrandStrategy::Culture => {
                    *direct += ge_charges * STRATEGIC_WONDER_FREE_UNIT * 1.5;
                }
                _ => {}
            }
        }
    }

    fn add_pyramids_and_oracle_value(
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
        direct: &mut f64,
    ) {
        let free_builder = effect(spec, "free_builder");
        let extra_charges = effect(spec, "builder_charges");
        if free_builder != 0.0 || extra_charges != 0.0 {
            let remaining_share = (g.max_turns.saturating_sub(g.turn) as f64
                / g.max_turns.max(1) as f64)
                .clamp(0.0, 1.0);
            let cities = (g.player_city_ids(pid).len() as f64).min(10.0);
            *direct += free_builder * STRATEGIC_WONDER_FREE_UNIT
                + extra_charges * STRATEGIC_WONDER_FREE_UNIT * 0.55 * cities * remaining_share;
        }
        if matches!(
            lane,
            GrandStrategy::Science | GrandStrategy::Culture | GrandStrategy::Religion
        ) {
            let district_gpp = effect(spec, "city_district_gpp");
            if district_gpp != 0.0 {
                let city = &g.cities[&cid];
                let gpp_districts = city
                    .districts
                    .iter()
                    .filter(|(district, _)| {
                        g.rules
                            .districts
                            .get(district)
                            .is_some_and(|d| !d.great_person_points.is_empty())
                    })
                    .count() as f64;
                *direct += district_gpp * gpp_districts * 220.0;
            }
            let faith_disc = effect(spec, "great_person_faith_patronage_discount_pct");
            if faith_disc != 0.0 {
                let faith_rate = empire_yield(g, pid, |y| y.faith);
                *direct += (faith_disc / 100.0) * (faith_rate * 8.0).min(600.0);
            }
        }
    }

    fn add_policy_slot_and_governor_wonder_value(
        g: &Game,
        pid: usize,
        spec: &crate::rules::WonderSpec,
        equivalent: &mut crate::rules::Yields,
        direct: &mut f64,
    ) {
        let wildcard = effect(spec, "wildcard_policy_slots");
        if wildcard != 0.0 {
            let cities = (g.player_city_ids(pid).len() as f64).min(12.0);
            *direct += wildcard * STRATEGIC_WONDER_POLICY_SLOT * (1.0 + 0.35 * cities);
        }
        let econ_slot = effect(spec, "economic_policy_slots");
        let treasury_pct = effect(spec, "treasury_gold_pct");
        if econ_slot != 0.0 || treasury_pct != 0.0 {
            let cities = (g.player_city_ids(pid).len() as f64).min(12.0);
            *direct += econ_slot * STRATEGIC_WONDER_POLICY_SLOT * (0.85 + 0.30 * cities);
            *direct += (treasury_pct / 100.0) * g.players[pid].gold.max(0.0) * 0.75;
        }
        let gov_titles = effect(spec, "governor_titles");
        let abroad_pct = effect(spec, "governor_foreign_continent_yields_pct");
        if gov_titles != 0.0 || abroad_pct != 0.0 {
            *direct += gov_titles * STRATEGIC_WONDER_POLICY_SLOT;
            if abroad_pct != 0.0 && !g.players[pid].governor_roster.is_empty() {
                if let Some(home) = g.home_continent(pid) {
                    for other_cid in g.player_city_ids(pid) {
                        let other = &g.cities[&other_cid];
                        let foreign = g
                            .map
                            .get(other.pos)
                            .and_then(|t| t.continent)
                            .is_some_and(|c| c != home);
                        if foreign
                            && g.players[pid]
                                .governor_roster
                                .values()
                                .any(|s| s.city == Some(other_cid))
                        {
                            let y = g.city_yields(other_cid);
                            equivalent.production += abroad_pct / 100.0 * y.production;
                            equivalent.gold += abroad_pct / 100.0 * y.gold;
                            equivalent.faith += abroad_pct / 100.0 * y.faith;
                        }
                    }
                }
            }
        }
    }
}
