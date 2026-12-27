//! `envoys-price-suzerain-board-bonuses`: price the board-grounded empire
//! payoff of Gathering Storm / Rise & Fall City-State Suzerain bonuses inside
//! `advanced_envoys`, rather than using static tiny defaults (`+20`) for
//! Johannesburg, Auckland, Zanzibar, Buenos Aires, Geneva, Bologna, Hong Kong,
//! Cardiff, Mexico City, Nan Madol, Kumasi, Antananarivo, Taruga, Singapore,
//! Akkad, Kabul, Valletta, Brussels, Hattusa, Mitla, Mohenjo-Daro, Muscat,
//! Chinguetti, Ayutthaya, Anshan, Bandar Brunei, Hunza, Venice, and others.
//!
//! Uses only own empire state, met city-state identities, and standard Civ VI
//! Suzerain mechanics (`src/game/city.rs`, `amenities.rs`, `power.rs`,
//! `yield_sources.rs`, `great_people.rs`, `combat.rs`). Opt-in
//! (`envoys_price_suzerain_board_bonuses = false`), gated on
//! `self.plays_planning_rules()`.

use super::*;
use std::collections::BTreeSet;

const MAX_SUZERAIN_BOARD_PRIZE: f64 = 420.0;

impl AdvancedAi {
    /// Additional Suzerain capture/defense prize (total, before dividing by
    /// `needed` envoys) derived from how strongly `minor_id`'s unique Suzerain
    /// bonus pays on our current board. Returns `0` when the gene is off or
    /// `!self.plays_planning_rules()`.
    pub(super) fn suzerain_board_total_prize(
        &self,
        g: &Game,
        pid: usize,
        minor_id: usize,
        strategy: GrandStrategy,
    ) -> i64 {
        if !self.envoys_price_suzerain_board_bonuses || !self.plays_planning_rules() {
            return 0;
        }
        let Some(minor) = g.players.get(minor_id) else {
            return 0;
        };
        if !minor.is_city_state() {
            return 0;
        }

        let city_ids = g.player_city_ids(pid);
        if city_ids.is_empty() {
            return 0;
        }
        let n_cities = city_ids.len() as f64;
        let at_war = g.at_war_with_a_major(pid);

        let prize: f64 = match minor.civ.as_str() {
            // +1/+2 Production in EVERY city per improved unique resource type.
            "Johannesburg" => {
                let mut resource_types: BTreeSet<Name> = BTreeSet::new();
                for &cid in &city_ids {
                    for &pos in &g.cities[&cid].owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if tile.improvement.is_some() && !tile.pillaged {
                                if let Some(res) = tile.resource {
                                    resource_types.insert(res);
                                }
                            }
                        }
                    }
                }
                let industrialized = g.players[pid]
                    .techs
                    .contains(&crate::name!("industrialization"));
                let per_res = if industrialized { 2.0 } else { 1.0 };
                let extra_prod = (resource_types.len().min(8) as f64) * per_res * n_cities;
                self.yield_value(
                    Yields {
                        production: extra_prod,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.2
            }
            // +1/+2 Production on every shallow coastal water tile.
            "Auckland" => {
                let mut coast_tiles = 0usize;
                for &cid in &city_ids {
                    let cpos = g.cities[&cid].pos;
                    for &pos in &g.cities[&cid].owned_tiles {
                        if g.wdist(cpos, pos) <= 3 {
                            if let Some(tile) = g.map.get(pos) {
                                if tile.terrain == "coast" {
                                    coast_tiles += 1;
                                }
                            }
                        }
                    }
                }
                let industrialized = g.players[pid]
                    .techs
                    .contains(&crate::name!("industrialization"));
                let per_tile = if industrialized { 2.0 } else { 1.0 };
                // Fraction realistically worked by citizens.
                let worked_est = (coast_tiles as f64 * 0.65).min(24.0);
                self.yield_value(
                    Yields {
                        production: worked_est * per_tile,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.2
            }
            // +12 Amenities (Cinnamon + Cloves): lifts empire yields +5% to +20%.
            "Zanzibar" => {
                let gap = self.empire_amenity_gap(g, &city_ids);
                140.0 + gap * 18.0 + n_cities * 12.0
            }
            // Bonus resources act as Luxuries (+1 Amenity per distinct improved bonus resource).
            "Buenos Aires" => {
                let mut bonus_types: BTreeSet<Name> = BTreeSet::new();
                for &cid in &city_ids {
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
                let gap = self.empire_amenity_gap(g, &city_ids);
                let copies = bonus_types.len().min(6) as f64;
                if copies <= 0.0 {
                    30.0
                } else {
                    copies * (26.0 + gap * 3.5)
                }
            }
            // +1 Amenity in cities with a Commercial Hub.
            "Muscat" => {
                let ch_name = crate::name!("commercial_hub");
                let hubs = city_ids
                    .iter()
                    .filter(|&&cid| {
                        g.cities[&cid]
                            .districts
                            .keys()
                            .any(|&d| g.district_family(d) == ch_name)
                    })
                    .count() as f64;
                let gap = self.empire_amenity_gap(g, &city_ids);
                hubs * (24.0 + gap * 2.5)
            }
            // +15% empire Science while at peace with major civilizations.
            "Geneva" => {
                if at_war || self.envoy_building_dividends {
                    40.0
                } else {
                    let empire_sci: f64 =
                        city_ids.iter().map(|&cid| g.city_yields(cid).science).sum();
                    let extra_sci = empire_sci * 0.15;
                    self.yield_value(
                        Yields {
                            science: extra_sci.max(3.0),
                            ..Yields::default()
                        },
                        strategy,
                    ) * 2.8
                }
            }
            // +5% Science in every city for each different Strategic Resource it has.
            "Taruga" => {
                let mut extra_sci = 0.0_f64;
                for &cid in &city_ids {
                    let mut strats: BTreeSet<Name> = BTreeSet::new();
                    for &pos in &g.cities[&cid].owned_tiles {
                        if let Some(res) = g.map.get(pos).and_then(|t| t.resource) {
                            if g.rules
                                .resources
                                .get(res)
                                .is_some_and(|spec| spec.class == "strategic")
                                && g.resource_visible_to(pid, res)
                            {
                                strats.insert(res);
                            }
                        }
                    }
                    if !strats.is_empty() {
                        extra_sci += g.city_yields(cid).science * 0.05 * strats.len().min(4) as f64;
                    }
                }
                self.yield_value(
                    Yields {
                        science: extra_sci,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.6
            }
            // +1 Great Person point per district with a building.
            "Bologna" | "Stockholm" => {
                let mut built_districts = 0usize;
                for &cid in &city_ids {
                    let city = &g.cities[&cid];
                    let active_fams: BTreeSet<Name> = city
                        .buildings
                        .iter()
                        .filter(|b| !city.pillaged_buildings.contains(*b))
                        .filter_map(|b| g.rules.buildings.get(*b).and_then(|spec| spec.district))
                        .map(|d| g.district_family(d))
                        .collect();
                    built_districts += active_fams.len();
                }
                built_districts as f64 * 26.0 + 40.0
            }
            // +20% Production toward City Projects (huge for Space Race / Research Grants).
            "Hong Kong" => {
                let spaceport_name = crate::name!("spaceport");
                let has_spaceport = city_ids
                    .iter()
                    .any(|&cid| g.cities[&cid].districts.contains_key(&spaceport_name));
                match strategy {
                    GrandStrategy::Science => {
                        if has_spaceport {
                            360.0
                        } else {
                            165.0
                        }
                    }
                    GrandStrategy::Diplomacy | GrandStrategy::Culture => 110.0,
                    _ => 55.0,
                }
            }
            // +15% Production toward Wonders.
            "Brussels" => match strategy {
                GrandStrategy::Culture | GrandStrategy::Diplomacy => 160.0,
                GrandStrategy::Science | GrandStrategy::Expansion => 105.0,
                _ => 60.0,
            },
            // +2 Clean Power in cities for every Harbor building.
            "Cardiff" => {
                let harbor = crate::name!("harbor");
                let harbor_buildings: usize = city_ids
                    .iter()
                    .map(|&cid| {
                        let city = &g.cities[&cid];
                        city.buildings
                            .iter()
                            .filter(|b| !city.pillaged_buildings.contains(*b))
                            .filter(|b| {
                                g.rules
                                    .buildings
                                    .get(*b)
                                    .and_then(|spec| spec.district)
                                    .is_some_and(|d| g.district_family(d) == harbor)
                            })
                            .count()
                    })
                    .sum();
                let late_scale = if g.players[pid].techs.contains(&crate::name!("electricity"))
                    || g.players[pid]
                        .techs
                        .contains(&crate::name!("industrialization"))
                {
                    55.0
                } else {
                    18.0
                };
                harbor_buildings as f64 * late_scale
            }
            // Regional effects from Industrial Zones & Entertainment Complexes reach +3 tiles.
            "Mexico City" => {
                let iz = crate::name!("industrial_zone");
                let ec = crate::name!("entertainment_complex");
                let regional_hubs = city_ids
                    .iter()
                    .filter(|&&cid| {
                        g.cities[&cid].districts.keys().any(|&d| {
                            let fam = g.district_family(d);
                            fam == iz || fam == ec
                        })
                    })
                    .count() as f64;
                regional_hubs * (32.0 + n_cities * 6.0)
            }
            // +2 Culture to every district adjacent to Coast or Lake.
            "Nan Madol" => {
                let mut coastal_districts = 0usize;
                for &cid in &city_ids {
                    for (_, &pos) in g.cities[&cid].districts.iter() {
                        let on_or_by_water = g
                            .map
                            .get(pos)
                            .is_some_and(|t| t.terrain == "coast" || t.terrain == "lake")
                            || g.nbrs(pos).into_iter().any(|nb| {
                                g.map
                                    .get(nb)
                                    .is_some_and(|t| t.terrain == "coast" || t.terrain == "lake")
                            });
                        if on_or_by_water {
                            coastal_districts += 1;
                        }
                    }
                }
                self.yield_value(
                    Yields {
                        culture: coastal_districts as f64 * 2.0,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.6
            }
            // +2 Culture and +1 Gold per origin specialty district on routes to City-States.
            "Kumasi" => {
                let total_spec: usize = city_ids
                    .iter()
                    .map(|&cid| g.city_specialty_district_count(&g.cities[&cid]))
                    .sum();
                let avg_spec = total_spec as f64 / n_cities.max(1.0);
                let routes = g
                    .routes
                    .iter()
                    .filter(|r| r.owner == pid && r.ends > g.turn)
                    .count()
                    .max(1)
                    .min(6) as f64;
                self.yield_value(
                    Yields {
                        culture: avg_spec * 2.0 * routes * 0.65,
                        gold: avg_spec * routes * 0.65,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.1
            }
            // +2% Culture per Great Person ever earned (up to +30%).
            "Antananarivo" => {
                let earned = g.players[pid].great_people.len().min(15) as f64;
                if earned <= 0.0 {
                    25.0
                } else {
                    let empire_cul: f64 =
                        city_ids.iter().map(|&cid| g.city_yields(cid).culture).sum();
                    self.yield_value(
                        Yields {
                            culture: empire_cul * (0.02 * earned),
                            ..Yields::default()
                        },
                        strategy,
                    ) * 2.8
                }
            }
            // +2 Production per city for each foreign civ receiving a trade route from us.
            "Singapore" => {
                let foreign_partners: BTreeSet<usize> = g
                    .routes
                    .iter()
                    .filter(|r| r.owner == pid && r.ends > g.turn)
                    .filter_map(|r| g.cities.get(&r.dest).map(|c| c.owner))
                    .filter(|&o| o != pid)
                    .collect();
                let partners = foreign_partners.len().max(1).min(5) as f64;
                self.yield_value(
                    Yields {
                        production: partners * 2.0 * n_cities,
                        ..Yields::default()
                    },
                    strategy,
                ) * 2.0
            }
            // Melee & Anti-Cavalry units deal full damage to city walls.
            "Akkad" => {
                if strategy == GrandStrategy::Conquest || at_war {
                    280.0
                } else {
                    45.0
                }
            }
            // Double XP from battles initiated by our units.
            "Kabul" => {
                if strategy == GrandStrategy::Conquest || at_war {
                    210.0
                } else {
                    40.0
                }
            }
            // +15% City Growth in cities with a Campus.
            "Mitla" => {
                let campus = crate::name!("campus");
                let campuses = city_ids
                    .iter()
                    .filter(|&&cid| {
                        g.cities[&cid]
                            .districts
                            .keys()
                            .any(|&d| g.district_family(d) == campus)
                    })
                    .count() as f64;
                campuses * 24.0
            }
            // Full fresh water Housing in every city (massive for dry empires!).
            "Mohenjo-Daro" => {
                let dry_cities = city_ids
                    .iter()
                    .filter(|&&cid| {
                        let c = &g.cities[&cid];
                        let tile = g.map.get(c.pos);
                        let river = tile.is_some_and(|t| t.river_edges.iter().any(|&r| r));
                        let water_nb = g.nbrs(c.pos).into_iter().any(|nb| {
                            g.map.get(nb).is_some_and(|t| {
                                t.terrain == "lake" || t.feature.is_some_and(|f| f == "oasis")
                            })
                        });
                        !river && !water_nb
                    })
                    .count() as f64;
                dry_cities * 45.0
            }
            // Buy City Center buildings & Flood Barriers with Faith.
            "Valletta" => {
                let faith_income: f64 = city_ids.iter().map(|&cid| g.city_yields(cid).faith).sum();
                let faith_power = (g.players[pid].faith / 150.0 + faith_income / 15.0).min(6.0);
                faith_power * 42.0
            }
            // +2/turn of every revealed Strategic Resource we do not own.
            "Hattusa" => {
                let missing = [
                    "horses", "iron", "niter", "coal", "oil", "aluminum", "uranium",
                ]
                .iter()
                .filter(|&&res| {
                    let rname = Name::new(res);
                    g.resource_visible_to(pid, rname)
                        && !city_ids.iter().any(|&cid| {
                            g.cities[&cid].owned_tiles.iter().any(|&pos| {
                                g.map.get(pos).is_some_and(|t| {
                                    t.resource == Some(rname)
                                        && t.improvement.is_some()
                                        && !t.pillaged
                                })
                            })
                        })
                })
                .count() as f64;
                missing * 75.0
            }
            // +1 Faith per religious follower in origin city on trade routes.
            "Chinguetti" => {
                if g.players[pid].religion.is_some() {
                    let routes = g
                        .routes
                        .iter()
                        .filter(|r| r.owner == pid && r.ends > g.turn)
                        .count()
                        .max(1)
                        .min(6) as f64;
                    routes * 36.0
                } else {
                    20.0
                }
            }
            // +10% Culture of building cost when completing buildings.
            "Ayutthaya" => n_cities * 18.0,
            // +2 Science per Great Work of Writing, +1 per Relic/Artifact.
            "Anshan" => {
                let works: usize = g.players[pid].great_work_pieces.len();
                works as f64 * 24.0
            }
            // Trade Gold City-States.
            "Bandar Brunei" | "Hunza" | "Venice" => {
                let routes = g
                    .routes
                    .iter()
                    .filter(|r| r.owner == pid && r.ends > g.turn)
                    .count()
                    .min(8) as f64;
                routes * 18.0
            }
            _ => 0.0,
        };

        prize.clamp(0.0, MAX_SUZERAIN_BOARD_PRIZE).round() as i64
    }

    fn empire_amenity_gap(&self, g: &Game, city_ids: &[u32]) -> f64 {
        let mut gap = 0.0_f64;
        for &cid in city_ids {
            let city = &g.cities[&cid];
            let have = g.city_amenities(city);
            let need = Game::city_amenities_required(city);
            let net = have - need;
            // Below Ecstatic (+5) gains yield multipliers from extra Amenities.
            if net < 0 {
                gap += 2.0 + (-net).min(3) as f64;
            } else if net < 5 {
                gap += 1.0;
            }
        }
        gap.min(18.0)
    }
}

#[cfg(test)]
mod tests;
