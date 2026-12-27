//! `envoys-price-suzerain-and-industrial-payoffs`: price Industrial city-state
//! Production alignment, Kilwa Kisiwani's Industrial Production multiplier,
//! Gathering Storm's board-scaled S-tier suzerainty payoffs, and Diplomatic
//! League first-envoy leverage inside `AdvancedAi::advanced_envoys`.
//!
//! Why:
//! - In `src/ai/advanced/diplomacy.rs`, `advanced_envoys` assigns `"industrial"`
//!   city-states the lowest possible alignment (`2`, behind `"trade"` at `4` and
//!   every other matched category at `10-12`), despite Production being the #1
//!   compounding economic lever across all victory lanes.
//! - `unique_alignment` still uses a 2016 vanilla shortlist (`Stockholm`,
//!   `Carthage`, etc.) and scores Gathering Storm powerhouses (`Johannesburg`,
//!   `Singapore`, `Bologna`, `Taruga`, `Hong Kong`, `Brussels`, `Buenos Aires`,
//!   `Muscat`, `Mexico City`, `Akkad`, `Ngazargamu`, `Kumasi`, `Antananarivo`,
//!   `Nan Madol`, `Ayutthaya`, `Cardiff`, `Mitla`, `Chinguetti`, `Cahokia`,
//!   `Hunza`, `Venice`, `Bandar Brunei`) at the flat fallback `2`.
//! - `envoy_suzerain_multiplier_bonus` prices only `Geneva` and non-industrial
//!   `Kilwa Kisiwani` bonuses, skipping Kilwa's +15% Industrial Production bonus
//!   and every other suzerainty's real per-turn empire yield.
//!
//! Uses only own cities, tiles, trade routes, buildings, policies, and met
//! city-states. Opt-in; off by default; `self.plays_planning_rules()` gated.

use super::*;

impl AdvancedAi {
    /// Additional alignment score for Industrial city-states (Production across
    /// Workshops, Factories, and Power Plants) and Diplomatic League 0-envoy
    /// double-placement leverage. Returns `0` when the gene is off.
    pub(super) fn envoy_industrial_and_league_alignment_bonus(
        &self,
        g: &Game,
        pid: usize,
        kind: &str,
        strategy: GrandStrategy,
        mine: i64,
    ) -> i64 {
        if !self.envoys_price_suzerain_and_industrial_payoffs || !self.plays_planning_rules() {
            return 0;
        }
        let mut delta = 0_i64;
        if kind == "industrial" {
            delta += match strategy {
                GrandStrategy::Science
                | GrandStrategy::Conquest
                | GrandStrategy::Culture
                | GrandStrategy::Expansion => 8,
                GrandStrategy::Religion | GrandStrategy::Recovery => 5,
                GrandStrategy::Diplomacy => 2,
            };
        }
        if mine == 0
            && g.players[pid]
                .policies
                .contains(&crate::name!("diplomatic_league"))
        {
            // First envoy counts as two under Diplomatic League.
            delta += 4;
        }
        delta
    }

    /// Board-scaled economic + strategic suzerainty bonus for `minor` on the
    /// same `yield_value * 14.0` scale used by `envoy_suzerain_multiplier_bonus`
    /// inside `advanced_envoys`. Returns `0.0` when the gene is off or for
    /// city-states already fully priced by `envoy_suzerain_multiplier_bonus`.
    pub(super) fn envoy_board_suzerain_payoff_bonus(
        &self,
        g: &Game,
        pid: usize,
        minor: usize,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.envoys_price_suzerain_and_industrial_payoffs || !self.plays_planning_rules() {
            return 0.0;
        }
        let _memo = g.query_memo();
        let cids = g.player_city_ids(pid);
        if cids.is_empty() {
            return 0.0;
        }
        let city_count = cids.len() as f64;
        let cs_name = g.players[minor].civ.as_str();
        let kind = g.cs_type(&g.players[minor].civ);

        let mut gain = Yields::default();
        let mut extra_points = 0.0_f64;

        // Kilwa Kisiwani + Industrial city-states (+15% Production in Kilwa city
        // for 1 suzerainty, +15% empire-wide Production for 2 suzerainties).
        // `envoy_suzerain_multiplier_bonus` handles scientific/cultural/trade/
        // religious only, leaving industrial completely unpriced.
        if kind == "industrial" && g.cities.player_has_any_wonder(pid) {
            if let Some(&kilwa_cid) = cids
                .iter()
                .find(|&&cid| g.cities[&cid].wonder_works(&crate::name!("kilwa_kisiwani")))
            {
                let other_ind = g
                    .players
                    .iter()
                    .filter(|other| {
                        other.id != minor
                            && other.alive
                            && other.is_city_state()
                            && g.suzerain_of(other.id) == Some(pid)
                            && g.cs_type(&other.civ) == "industrial"
                    })
                    .count();
                if other_ind == 0 {
                    gain.production += g.city_yields(kilwa_cid).production * 0.15;
                } else if other_ind == 1 {
                    let empire_prod: f64 =
                        cids.iter().map(|&cid| g.city_yields(cid).production).sum();
                    gain.production += empire_prod * 0.15;
                }
            }
        }

        // Summarize own-empire features needed by modeled Gathering Storm
        // suzerainties (`grants_city_state_unique_bonus` in `src/game/`).
        let at_major_war = g.at_war_with_a_major(pid);

        match cs_name {
            "Johannesburg" => {
                let mut distinct_improved: BTreeSet<Name> = BTreeSet::new();
                for &cid in &cids {
                    for &pos in &g.cities[&cid].owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if !tile.pillaged && tile.improvement.is_some() {
                                if let Some(res) = tile.resource {
                                    distinct_improved.insert(res);
                                }
                            }
                        }
                    }
                }
                let per_res = if g.players[pid]
                    .techs
                    .contains(&crate::name!("industrialization"))
                {
                    2.0
                } else {
                    1.0
                };
                // +1/+2 Production per distinct improved resource in every city.
                gain.production +=
                    (distinct_improved.len().min(6) as f64) * per_res * city_count.min(10.0) * 0.65;
            }
            "Singapore" => {
                let mut intl_partners: BTreeSet<usize> = BTreeSet::new();
                for route in &g.routes {
                    if route.owner == pid {
                        if let Some(dest) = g.cities.get(&route.dest) {
                            if dest.owner != pid {
                                intl_partners.insert(dest.owner);
                            }
                        }
                    }
                }
                // +2 Production per foreign civ traded with in every city.
                let partners = intl_partners.len().max(1).min(5) as f64;
                gain.production += partners * 2.0 * city_count.min(10.0) * 0.55;
            }
            "Auckland" => {
                let mut shallow_tiles = 0_usize;
                for &cid in &cids {
                    for &pos in &g.cities[&cid].owned_tiles {
                        if g.map
                            .get(pos)
                            .is_some_and(|t| t.terrain == "coast" || t.terrain == "lake")
                        {
                            shallow_tiles += 1;
                        }
                    }
                }
                let per_tile = if g.players[pid]
                    .techs
                    .contains(&crate::name!("industrialization"))
                {
                    2.0
                } else {
                    1.0
                };
                // Estimate roughly half of owned shallow-water tiles are worked.
                gain.production += (shallow_tiles.min(20) as f64) * 0.5 * per_tile;
            }
            "Taruga" => {
                let mut distinct_strategics: BTreeSet<Name> = BTreeSet::new();
                for &cid in &cids {
                    for &pos in &g.cities[&cid].owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if !tile.pillaged && tile.improvement.is_some() {
                                if let Some(res) = tile.resource {
                                    if g.rules
                                        .resources
                                        .get(res)
                                        .is_some_and(|spec| spec.class == "strategic")
                                    {
                                        distinct_strategics.insert(res);
                                    }
                                }
                            }
                        }
                    }
                }
                let empire_sci: f64 = cids.iter().map(|&cid| g.city_yields(cid).science).sum();
                let pct = (distinct_strategics.len().min(5) as f64) * 0.05;
                gain.science += empire_sci * pct;
            }
            "Bologna" | "Stockholm" => {
                let mut built_specialty = 0_usize;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    for &d in city.districts.keys() {
                        if g.rules.districts.get(d).is_some_and(|s| s.specialty) {
                            built_specialty += 1;
                        }
                    }
                }
                extra_points += 90.0 + (built_specialty.min(12) as f64) * 20.0;
            }
            "Hong Kong" => {
                let has_spaceport = cids.iter().any(|&cid| {
                    let city = &g.cities[&cid];
                    g.city_has_district_family(city, crate::name!("spaceport"))
                        || matches!(
                            city.queue.first(),
                            Some(Item::District { district, .. })
                                if g.district_family(*district) == crate::name!("spaceport")
                        )
                });
                extra_points += match strategy {
                    GrandStrategy::Science => {
                        if has_spaceport {
                            280.0
                        } else {
                            175.0
                        }
                    }
                    GrandStrategy::Culture | GrandStrategy::Diplomacy => 110.0,
                    _ => 65.0,
                };
            }
            "Brussels" => {
                let building_wonder = cids
                    .iter()
                    .any(|&cid| matches!(g.cities[&cid].queue.first(), Some(Item::Wonder { .. })));
                extra_points += 80.0
                    + if building_wonder { 110.0 } else { 0.0 }
                    + if matches!(strategy, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                        55.0
                    } else {
                        0.0
                    };
            }
            "Buenos Aires" => {
                let mut distinct_bonus: BTreeSet<Name> = BTreeSet::new();
                let mut short_cities = 0_usize;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    if g.city_amenity_surplus(city) <= 0 {
                        short_cities += 1;
                    }
                    for &pos in &city.owned_tiles {
                        if let Some(tile) = g.map.get(pos) {
                            if !tile.pillaged && tile.improvement.is_some() {
                                if let Some(res) = tile.resource {
                                    if g.rules
                                        .resources
                                        .get(res)
                                        .is_some_and(|spec| spec.class == "bonus")
                                    {
                                        distinct_bonus.insert(res);
                                    }
                                }
                            }
                        }
                    }
                }
                extra_points += 75.0
                    + (distinct_bonus.len().min(6) as f64) * 28.0
                    + (short_cities.min(6) as f64) * 32.0;
            }
            "Zanzibar" => {
                let short_cities = cids
                    .iter()
                    .filter(|&&cid| g.city_amenity_surplus(&g.cities[&cid]) <= 0)
                    .count();
                extra_points += 110.0 + (short_cities.min(6) as f64) * 36.0;
            }
            "Muscat" => {
                let hubs = cids
                    .iter()
                    .filter(|&&cid| {
                        g.city_has_district_family(&g.cities[&cid], crate::name!("commercial_hub"))
                    })
                    .count();
                let short_cities = cids
                    .iter()
                    .filter(|&&cid| g.city_amenity_surplus(&g.cities[&cid]) <= 0)
                    .count();
                extra_points +=
                    40.0 + (hubs.min(6) as f64) * 32.0 + (short_cities.min(4) as f64) * 20.0;
            }
            "Mexico City" => {
                let regional_districts = cids
                    .iter()
                    .filter(|&&cid| {
                        let city = &g.cities[&cid];
                        g.city_has_district_family(city, crate::name!("industrial_zone"))
                            || g.city_has_district_family(
                                city,
                                crate::name!("entertainment_complex"),
                            )
                            || g.city_has_district_family(city, crate::name!("water_park"))
                    })
                    .count();
                extra_points += 60.0 + (regional_districts.min(6) as f64) * 38.0;
            }
            "Akkad" => {
                extra_points += if strategy == GrandStrategy::Conquest || at_major_war {
                    210.0
                } else {
                    35.0
                };
            }
            "Ngazargamu" => {
                let enc_buildings: usize = cids
                    .iter()
                    .map(|&cid| {
                        let city = &g.cities[&cid];
                        city.buildings
                            .iter()
                            .filter(|b| {
                                !city.pillaged_buildings.contains(*b)
                                    && g.rules.buildings.get(**b).is_some_and(|spec| {
                                        spec.district == Some(crate::name!("encampment"))
                                    })
                            })
                            .count()
                    })
                    .sum();
                extra_points += 45.0
                    + (enc_buildings.min(6) as f64) * 36.0
                    + if strategy == GrandStrategy::Conquest || at_major_war {
                        75.0
                    } else {
                        0.0
                    };
            }
            "Kumasi" => {
                let specialty_total: usize = cids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .districts
                            .keys()
                            .filter(|d| g.rules.districts.get(**d).is_some_and(|s| s.specialty))
                            .count()
                    })
                    .sum();
                let avg_districts = (specialty_total as f64 / city_count).clamp(1.0, 5.0);
                let routes = g.trade_capacity(pid).clamp(1, 5) as f64;
                // Assume roughly half of trade routes can profitably run to city-states.
                gain.culture += routes * 0.5 * avg_districts * 2.0;
                gain.gold += routes * 0.5 * avg_districts;
            }
            "Antananarivo" => {
                let empire_culture: f64 = cids.iter().map(|&cid| g.city_yields(cid).culture).sum();
                let est_pct = (0.06 + (g.turn as f64 / 200.0) * 0.16).clamp(0.06, 0.24);
                gain.culture += empire_culture * est_pct;
            }
            "Nan Madol" => {
                let mut coastal_districts = 0_usize;
                for &cid in &cids {
                    let city = &g.cities[&cid];
                    for (&d, &dpos) in &city.districts {
                        if g.district_family(d) == "city_center" {
                            continue;
                        }
                        let on_or_next_coast = g
                            .map
                            .get(dpos)
                            .is_some_and(|t| t.terrain == "coast" || t.terrain == "lake")
                            || g.nbrs(dpos).into_iter().any(|np| {
                                g.map
                                    .get(np)
                                    .is_some_and(|t| t.terrain == "coast" || t.terrain == "lake")
                            });
                        if on_or_next_coast {
                            coastal_districts += 1;
                        }
                    }
                }
                gain.culture += (coastal_districts.min(12) as f64) * 2.0;
            }
            "Ayutthaya" => {
                extra_points += 85.0 + city_count.min(10.0) * 14.0;
            }
            "Anshan" => {
                let theater_buildings: usize = cids
                    .iter()
                    .map(|&cid| {
                        g.cities[&cid]
                            .buildings
                            .iter()
                            .filter(|b| {
                                matches!(
                                    b.as_str(),
                                    "amphitheater" | "art_museum" | "archaeological_museum"
                                )
                            })
                            .count()
                    })
                    .sum();
                gain.science += (theater_buildings.min(8) as f64) * 2.0;
            }
            "Cardiff" => {
                let harbor_buildings: usize = cids
                    .iter()
                    .map(|&cid| {
                        let city = &g.cities[&cid];
                        city.buildings
                            .iter()
                            .filter(|b| {
                                !city.pillaged_buildings.contains(*b)
                                    && g.rules.buildings.get(**b).is_some_and(|spec| {
                                        spec.district == Some(crate::name!("harbor"))
                                    })
                            })
                            .count()
                    })
                    .sum();
                extra_points += 35.0 + (harbor_buildings.min(8) as f64) * 30.0;
            }
            "Mitla" => {
                let campuses = cids
                    .iter()
                    .filter(|&&cid| {
                        g.city_has_district_family(&g.cities[&cid], crate::name!("campus"))
                    })
                    .count();
                extra_points += 55.0 + (campuses.min(8) as f64) * 24.0;
            }
            "Chinguetti" => {
                let routes = g.trade_capacity(pid).clamp(1, 6) as f64;
                if matches!(strategy, GrandStrategy::Religion | GrandStrategy::Culture) {
                    gain.faith += routes * 5.0;
                } else {
                    gain.faith += routes * 2.0;
                }
            }
            "Cahokia" => {
                extra_points += 75.0 + city_count.min(6.0) * 14.0;
            }
            "Hunza" | "Venice" | "Bandar Brunei" => {
                let routes = g.trade_capacity(pid).clamp(1, 6) as f64;
                gain.gold += routes * 3.0;
            }
            _ => {}
        }

        self.yield_value(gain, strategy) * 14.0 + extra_points
    }
}

#[cfg(test)]
#[path = "envoys_price_suzerain_and_industrial_payoffs/tests.rs"]
mod tests;
