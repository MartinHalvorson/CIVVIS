//! Opt-in gene `wonders-price-empire-multipliers-and-policy-slots`: price
//! regional Amenity wonders (Colosseum, Estadio do Maracana, Temple of Artemis)
//! and board-dependent terrain/policy-slot wonder multipliers (Etemenanki,
//! Ruhr Valley mine/quarry bonus, Petra, Chichen Itza, St. Basil's Cathedral,
//! Huey Teocalli, Amundsen-Scott snow doubling, Great Zimbabwe, Alhambra, and
//! cross-lane Potala Palace) omitted by `strategic_wonders.rs`.
//!
//! **Why this matters.**
//! `strategic_wonders.rs` prices Kilwa, Mausoleum, Pyramids, Oracle, Forbidden
//! City, Big Ben, and Casa de Contratacion, but leaves massive board-dependent
//! wonders unpriced: Colosseum (+2 Amenity/+2 Culture within 6 tiles), Estadio
//! do Maracana (+2 Amenity/+6 Culture empire-wide), Etemenanki (+2 Sci/+1 Prod
//! per Marsh empire-wide + Floodplains), Temple of Artemis (+1 Amenity per
//! Camp/Pasture/Plantation in 4 tiles), Ruhr Valley's +1 Prod per Mine/Quarry,
//! Petra, Chichen Itza, St. Basil's, Huey Teocalli, Amundsen-Scott's 5-Snow
//! doubling, Great Zimbabwe, and Alhambra's +1 Military policy slot.
//!
//! Off by default (`wonders_price_empire_multipliers_and_policy_slots = false`)
//! and gated on `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

impl AdvancedAi {
    /// Additional strategic wonder score for regional Amenity wonders,
    /// terrain-multiplier wonders, and policy-slot wonders omitted by
    /// `strategic_wonders.rs`. Returns `0.0` when off or `!self.plays_planning_rules()`.
    pub(super) fn regional_and_terrain_wonder_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &crate::rules::WonderSpec,
        lane: GrandStrategy,
    ) -> f64 {
        if !self.wonders_price_empire_multipliers_and_policy_slots
            || !self.plays_planning_rules()
            || matches!(lane, GrandStrategy::Conquest | GrandStrategy::Recovery)
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid).filter(|c| c.owner == pid) else {
            return 0.0;
        };
        let eff = |k: &str| spec.effects.get(k).copied().unwrap_or(0.0);
        let mut equivalent = Yields::default();
        let mut direct = 0.0;

        // 1. Regional / Empire Amenity & Culture wonders (Colosseum, Estadio do Maracana).
        if spec.regional_range > 0 && (spec.amenity > 0.0 || spec.yields.culture > 0.0) {
            let mut extra_cities = 0usize;
            for other_cid in g.player_city_ids(pid) {
                if other_cid == cid {
                    continue;
                }
                let other = &g.cities[&other_cid];
                if g.wdist(city.pos, other.pos) <= spec.regional_range {
                    extra_cities += 1;
                    equivalent.culture += spec.yields.culture;
                    let net = g.city_amenities(other) - Game::city_amenities_required(other);
                    let per_amenity = if net < 0 {
                        85.0
                    } else if net < 3 {
                        60.0
                    } else if net < 5 {
                        35.0
                    } else {
                        10.0
                    };
                    direct += spec.amenity * per_amenity;
                }
            }
            // Local city also benefits from Happy/Ecstatic lift when below Ecstatic.
            if extra_cities > 0 || spec.regional_range >= 6 {
                let net = g.city_amenities(city) - Game::city_amenities_required(city);
                if net < 5 {
                    direct += spec.amenity * if net < 0 { 85.0 } else { 55.0 };
                }
            }
        }

        // 2. Temple of Artemis: +1 Amenity per Camp/Pasture/Plantation within range.
        let artemis_range = eff("improvement_amenity_range") as i32;
        if artemis_range > 0 {
            let matching = g
                .wdisk(city.pos, artemis_range)
                .into_iter()
                .filter(|p| {
                    g.map.get(*p).is_some_and(|t| {
                        matches!(
                            t.improvement.as_deref(),
                            Some("camp" | "pasture" | "plantation")
                        ) || t.resource.as_ref().is_some_and(|r| {
                            g.rules.improvements.iter().any(|(imp, ispec)| {
                                matches!(imp.as_str(), "camp" | "pasture" | "plantation")
                                    && ispec.resources.iter().any(|rr| rr == r)
                            })
                        })
                    })
                })
                .count()
                .min(7) as f64;
            direct += matching * 65.0;
        }

        // 3. Ruhr Valley: +1 Production per Mine and Quarry in this city.
        let mine_quarry_p = eff("city_mine_quarry_production");
        if mine_quarry_p > 0.0 {
            let count = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map.get(p).is_some_and(|t| {
                            matches!(t.improvement.as_deref(), Some("mine" | "quarry")) || t.hills
                        })
                })
                .count()
                .min(city.pop.max(4) as usize) as f64;
            equivalent.production += count * 0.75 * mine_quarry_p;
        }

        // 4. Etemenanki: empire Marshes (+2 Sci/+1 Prod) & city Floodplains (+1 Sci/+1 Prod).
        let marsh_sci = eff("empire_marsh_science");
        let marsh_prod = eff("empire_marsh_production");
        let fp_sci = eff("city_floodplain_science");
        let fp_prod = eff("city_floodplain_production");
        if marsh_sci > 0.0 || marsh_prod > 0.0 || fp_sci > 0.0 || fp_prod > 0.0 {
            let empire_marshes = g
                .player_city_ids(pid)
                .into_iter()
                .flat_map(|c| g.cities[&c].owned_tiles.iter().copied())
                .filter(|p| {
                    g.map
                        .get(*p)
                        .is_some_and(|t| t.feature.as_deref() == Some("marsh"))
                })
                .count() as f64;
            let city_fp = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map.get(p).is_some_and(|t| {
                            t.feature
                                .as_deref()
                                .is_some_and(|f| f.contains("floodplain"))
                        })
                })
                .count() as f64;
            equivalent.science += empire_marshes * 0.75 * marsh_sci + city_fp * 0.75 * fp_sci;
            equivalent.production += empire_marshes * 0.75 * marsh_prod + city_fp * 0.75 * fp_prod;
        }

        // 5. Petra (Desert), Chichen Itza (Jungle), St. Basil's (Tundra).
        let desert_f = eff("city_desert_food");
        let desert_p = eff("city_desert_production");
        let desert_g = eff("city_desert_gold");
        if desert_f > 0.0 || desert_p > 0.0 || desert_g > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map.get(p).is_some_and(|t| {
                            t.terrain == "desert"
                                && !t
                                    .feature
                                    .as_deref()
                                    .is_some_and(|f| f.contains("floodplain"))
                        })
                })
                .count()
                .min(city.pop.max(4) as usize) as f64
                * 0.70;
            equivalent.food += tiles * desert_f;
            equivalent.production += tiles * desert_p;
            equivalent.gold += tiles * desert_g;
        }
        let jungle_c = eff("city_rainforest_culture");
        let jungle_p = eff("city_rainforest_production");
        if jungle_c > 0.0 || jungle_p > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map
                            .get(p)
                            .is_some_and(|t| t.feature.as_deref() == Some("jungle"))
                })
                .count()
                .min(city.pop.max(4) as usize) as f64
                * 0.70;
            equivalent.culture += tiles * jungle_c;
            equivalent.production += tiles * jungle_p;
        }
        let tundra_f = eff("city_tundra_food");
        let tundra_p = eff("city_tundra_production");
        let tundra_c = eff("city_tundra_culture");
        if tundra_f > 0.0 || tundra_p > 0.0 || tundra_c > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3 && g.map.get(p).is_some_and(|t| t.terrain == "tundra")
                })
                .count()
                .min(city.pop.max(4) as usize) as f64
                * 0.70;
            equivalent.food += tiles * tundra_f;
            equivalent.production += tiles * tundra_p;
            equivalent.culture += tiles * tundra_c;
        }

        // 6. Huey Teocalli: empire Lake tiles + adjacent Lake Amenity.
        let lake_f = eff("empire_lake_food");
        let lake_p = eff("empire_lake_production");
        if lake_f > 0.0 || lake_p > 0.0 {
            let lakes = g
                .player_city_ids(pid)
                .into_iter()
                .flat_map(|c| g.cities[&c].owned_tiles.iter().copied())
                .filter(|p| g.map.get(*p).is_some_and(|t| t.terrain == "lake"))
                .count() as f64
                * 0.65;
            equivalent.food += lakes * lake_f;
            equivalent.production += lakes * lake_p;
        }

        // 7. Amundsen-Scott snow doubling (>= 5 owned Snow tiles doubles empire Sci/Prod bonus!).
        let snow_req = eff("snow_condition_double") as usize;
        if snow_req > 0 {
            let snow_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3 && g.map.get(p).is_some_and(|t| t.terrain == "snow")
                })
                .count();
            if snow_tiles >= snow_req {
                let emp_sci: f64 = g
                    .player_city_ids(pid)
                    .into_iter()
                    .map(|c| g.city_yields(c).science)
                    .sum();
                let emp_prod: f64 = g
                    .player_city_ids(pid)
                    .into_iter()
                    .map(|c| g.city_yields(c).production)
                    .sum();
                equivalent.science += eff("empire_science_pct") / 100.0 * emp_sci;
                equivalent.production += eff("empire_production_pct") / 100.0 * emp_prod;
            }
        }

        // 8. Great Zimbabwe bonus-resource route gold multiplier & extra trade route.
        let zimb_gold = eff("origin_route_bonus_resource_gold");
        if zimb_gold > 0.0 {
            let bonus_res = city
                .owned_tiles
                .iter()
                .filter(|&&p| {
                    g.wdist(city.pos, p) <= 3
                        && g.map
                            .get(p)
                            .and_then(|t| t.resource.as_ref())
                            .and_then(|r| g.rules.resources.get(r))
                            .is_some_and(|rs| rs.class == "bonus")
                })
                .count() as f64;
            let routes = (g.trade_capacity(pid) + 1).max(2) as f64;
            equivalent.gold += bonus_res * zimb_gold * routes * 0.55;
        }

        // 9. Alhambra (+1 Military slot) & non-Diplomacy Potala Palace (+1 Diplomatic slot).
        let mil_slot = eff("military_policy_slots");
        if mil_slot > 0.0 {
            let cities = (g.player_city_ids(pid).len() as f64).min(10.0);
            direct += mil_slot * STRATEGIC_WONDER_POLICY_SLOT * (0.65 + 0.18 * cities);
        }
        if lane != GrandStrategy::Diplomacy {
            let dip_slot = eff("diplomatic_policy_slots");
            if dip_slot > 0.0 {
                let cities = (g.player_city_ids(pid).len() as f64).min(10.0);
                direct += dip_slot * STRATEGIC_WONDER_POLICY_SLOT * (0.60 + 0.16 * cities);
            }
        }

        self.yield_value(equivalent, lane) * 45.0 + direct
    }
}

#[cfg(test)]
mod tests;
