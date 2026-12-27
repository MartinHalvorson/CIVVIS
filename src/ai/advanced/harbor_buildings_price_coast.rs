//! `harbor-buildings-price-coast`: price the coastal-tile effects of Harbor
//! and Water Park buildings (`coast_tile_food` & `coastal_city_housing` on
//! Lighthouse, `unimproved_coast_production` on Shipyard, `coast_tile_gold` on
//! Seaport, `reef_science` & `coast_resource_science` on Aquarium) in
//! `production_value`, and claim high-ROI Shipyards in standing Lighthouse
//! Harbors at peace.
//!
//! **Why (Series 3 Games 1 & 2 live evidence + `advanced.rs`).**
//! - Across all 6 CIVVIS seats in Series 3 Games 1 and 2 (Small Continents),
//!   standing Harbors held **zero** completed Shipyards through t160.
//! - `production_value`'s `Item::Building` arm priced `spec.yields` (+1 Food
//!   on Shipyard) and `production_equal_harbor_adjacency`, yet never read
//!   `unimproved_coast_production` (+1 Production on every unimproved Coast
//!   tile), `coast_tile_food` (+1 Food on every Coast tile for Lighthouse),
//!   `coastal_city_housing` (+2 Housing for coastal Lighthouse), or
//!   `coast_tile_gold` (+2 Gold on every Coast tile for Seaport).
//! - On a coastal city with 6 Coast tiles and a +3 Harbor, a 290-Production
//!   Shipyard adds +7 to +12 Production/turn (more than a 330-Production
//!   Factory locally) plus +25% naval combat XP for coastal defense.
//!
//! **What the gene does.**
//! 1. In `production_value`'s `Item::Building` arm (`advanced.rs`), computes
//!    the worked Coast tile yields (`0.65 * min(coast_tiles, pop.max(3))`) for
//!    `coast_tile_food`, `unimproved_coast_production`, `coast_tile_gold`,
//!    `reef_science`, and `coast_resource_science`, plus `coastal_city_housing`
//!    for coastal cities. Zero hot-path cost on buildings without those keys.
//! 2. In `empire_turn.rs` (`claim_shipyard`), once Mass Production is known,
//!    claims a Shipyard in one quiet standing-Lighthouse city per turn when its
//!    estimated Production gain (Harbor adjacency + unimproved Coast tiles) is
//!    at least 4.0 Production/turn and it finishes within 20 turns, never
//!    interrupting Settlers, Walls, Wonders, Spaceport/Space projects, core
//!    science/culture/industry/trade buildings, or items finishing in <= 2 turns.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Minimum estimated Production/turn added by a Shipyard (Harbor adjacency +
/// unimproved Coast tiles) to claim a quiet coastal city's queue.
const SHIPYARD_CLAIM_MIN_PROD: f64 = 4.0;

/// Maximum Standard-speed turns to finish a claimed Shipyard (scales to 20
/// turns at Quick and 15 turns at Online).
const SHIPYARD_CLAIM_STANDARD_MAX_TURNS: f64 = 30.0;

/// Conservative share of owned Coast tiles within ring 3 counted as worked,
/// matching `strategic_wonders::add_mausoleum_wonder_value`.
const COAST_WORKED_SHARE: f64 = 0.65;

impl AdvancedAi {
    /// Additional per-turn yields and coastal Housing from coastal-tile
    /// building effects (`coast_tile_food`, `unimproved_coast_production`,
    /// `coast_tile_gold`, `reef_science`, `coast_resource_science`,
    /// `coastal_city_housing`) that `production_value`'s `Item::Building` arm
    /// omits when `harbor-buildings-price-coast` is off.
    pub(super) fn coastal_building_tile_value(
        &self,
        g: &Game,
        city: &crate::game::City,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
        housing_need: f64,
    ) -> f64 {
        if !self.harbor_buildings_price_coast {
            return 0.0;
        }
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let coast_food = eff("coast_tile_food");
        let coast_prod = eff("unimproved_coast_production");
        let coast_gold = eff("coast_tile_gold");
        let reef_sci = eff("reef_science");
        let coast_res_sci = eff("coast_resource_science");
        let coastal_housing = eff("coastal_city_housing");
        if coast_food == 0.0
            && coast_prod == 0.0
            && coast_gold == 0.0
            && reef_sci == 0.0
            && coast_res_sci == 0.0
            && coastal_housing == 0.0
        {
            return 0.0;
        }
        let coast_name = crate::name!("coast");
        let reef_name = crate::name!("reef");
        let mut coast_tiles = 0usize;
        let mut unimproved_coast = 0usize;
        let mut reef_tiles = 0usize;
        let mut coast_res_tiles = 0usize;
        let mut is_coastal = false;
        for &pos in &city.owned_tiles {
            if g.wdist(city.pos, pos) > 3 {
                continue;
            }
            let Some(tile) = g.map.get(pos) else {
                continue;
            };
            if tile.terrain != coast_name {
                continue;
            }
            coast_tiles += 1;
            if tile.improvement.is_none() && tile.district.is_none() && tile.wonder.is_none() {
                unimproved_coast += 1;
            }
            if tile.feature == Some(reef_name) {
                reef_tiles += 1;
            }
            if tile.resource.is_some() {
                coast_res_tiles += 1;
            }
            if g.wdist(city.pos, pos) == 1 {
                is_coastal = true;
            }
        }
        let cap = city.pop.max(3) as usize;
        let worked_coast = (coast_tiles.min(cap) as f64) * COAST_WORKED_SHARE;
        let worked_unimproved = (unimproved_coast.min(cap) as f64) * COAST_WORKED_SHARE;
        let worked_reefs = (reef_tiles.min(cap) as f64) * COAST_WORKED_SHARE;
        let worked_res = (coast_res_tiles.min(cap) as f64) * COAST_WORKED_SHARE;
        let yields = Yields {
            food: worked_coast * coast_food,
            production: worked_unimproved * coast_prod,
            gold: worked_coast * coast_gold,
            science: worked_reefs * reef_sci + worked_res * coast_res_sci,
            culture: 0.0,
            faith: 0.0,
        };
        let housing_bonus = if is_coastal && coastal_housing > 0.0 {
            coastal_housing * (22.0 + housing_need * 18.0)
        } else {
            0.0
        };
        self.yield_value(yields, strategy) * 42.0 + housing_bonus
    }

    /// Estimated Production/turn gained from building a Shipyard in `city`
    /// (Harbor Gold adjacency converted to Production + worked unimproved
    /// Coast tiles).
    fn shipyard_production_gain(g: &Game, city: &crate::game::City) -> f64 {
        let Some(spec) = g.rules.buildings.get("shipyard") else {
            return 0.0;
        };
        let adj_prod = Self::building_adjacency_yields(g, city, spec).production;
        let coast_name = crate::name!("coast");
        let unimproved_coast = city
            .owned_tiles
            .iter()
            .filter(|&&pos| {
                g.wdist(city.pos, pos) <= 3
                    && g.map.get(pos).is_some_and(|tile| {
                        tile.terrain == coast_name
                            && tile.improvement.is_none()
                            && tile.district.is_none()
                            && tile.wonder.is_none()
                    })
            })
            .count();
        let worked_unimproved =
            (unimproved_coast.min(city.pop.max(3) as usize) as f64) * COAST_WORKED_SHARE;
        adj_prod + worked_unimproved
    }

    /// Claim a high-ROI Shipyard in one quiet standing-Lighthouse coastal city
    /// per turn when `harbor-buildings-price-coast` is enabled. Exact no-op
    /// with the gene off.
    pub(super) fn claim_shipyard(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.harbor_buildings_price_coast
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
        {
            return;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let mut best: Option<(f64, u32, Item, f64, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            {
                continue;
            }
            let harbor_healthy = city.districts.iter().any(|(d, pos)| {
                g.district_family(*d) == crate::name!("harbor")
                    && g.map.get(*pos).is_none_or(|tile| !tile.pillaged)
            });
            if !harbor_healthy {
                continue;
            }
            let Some(item) = BasicAi::civ_building(g, pid, cid, "shipyard") else {
                continue;
            };
            if let Some(head) = city.queue.first() {
                let left = (g.item_cost_for_city(pid, cid, head) - city.production).max(0.0);
                let prod = g.city_yields(cid).production.max(0.5);
                let keep_head = *head == item
                    || left / prod <= 2.0
                    || matches!(head, Item::Unit { unit } if *unit == "settler" || (at_major_war && g.rules.units.get(unit).is_some_and(|u| u.class == "military")))
                    || matches!(head, Item::Wonder { .. })
                    || matches!(head, Item::District { district, .. } if matches!(
                        g.district_family(*district).as_str(),
                        "spaceport" | "campus" | "theater_square" | "industrial_zone" | "government_plaza"
                    ))
                    || matches!(head, Item::Project { project } if g.rules.projects.get(project).is_some_and(|p| p.district == Some(crate::name!("spaceport"))))
                    || matches!(head, Item::Building { building } if g.rules.is_wall(*building) || matches!(
                        building.as_str(),
                        "library" | "university" | "research_lab" | "amphitheater" | "art_museum" | "archaeological_museum" | "broadcast_center" | "workshop" | "factory" | "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant" | "market" | "lighthouse" | "granary"
                    ));
                if keep_head {
                    continue;
                }
            }
            let gain = Self::shipyard_production_gain(g, city);
            if gain < SHIPYARD_CLAIM_MIN_PROD {
                continue;
            }
            let remaining = (g.item_cost_for_city(pid, cid, &item)
                - g.item_invested_production(cid, &item))
            .max(0.0);
            let turns = remaining / g.city_yields(cid).production.max(0.5);
            if turns > g.game_speed.scale(SHIPYARD_CLAIM_STANDARD_MAX_TURNS) {
                continue;
            }
            let score = gain / turns.max(1.0);
            if best.as_ref().is_none_or(|(old_score, old_cid, ..)| {
                (score, std::cmp::Reverse(cid)) > (*old_score, std::cmp::Reverse(*old_cid))
            }) {
                best = Some((score, cid, item, gain, turns));
            }
        }
        let Some((_, cid, item, gain, turns)) = best else {
            return;
        };
        let displaced = g.cities[&cid]
            .queue
            .first()
            .map_or_else(|| "an idle queue".to_string(), Self::plain_item);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                "{} claims its Shipyard (+{gain:.1} Production/turn in {turns:.1} turns)",
                g.cities[&cid].name;
                "harbor-buildings-price-coast: ahead of {displaced}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coastal_harbor_board() -> (Game, u32, StrategicPlan) {
        let mut g = Game::new_full(2, 36, 22, 65_701, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cid = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(28, 12), None);
        // Make 6 Coast tiles within ring 2 of the city center (including ring 1
        // so the city is coastal and the Harbor has +2 City Center adjacency).
        for dx in 1..=3 {
            for dy in -1..=1 {
                let p = crate::hex::offset_to_axial(10 + dx, 10 + dy);
                if g.wdist(center, p) <= 3 {
                    if let Some(tile) = g.map.tiles.get_mut(&p) {
                        tile.terrain = crate::name!("coast");
                        tile.owner_city = Some(cid);
                    }
                    let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
                    if !owned.contains(&p) {
                        owned.push(p);
                    }
                }
            }
        }
        // Give land production on the west side so Shipyard builds within 20 turns.
        for (dx, dy) in [(-1, 0), (-1, 1), (-2, 0), (-2, 1)] {
            let p = crate::hex::offset_to_axial(10 + dx, 10 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(cid);
            }
            let owned = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
            if !owned.contains(&p) {
                owned.push(p);
            }
        }
        g.cities.get_mut(&cid).unwrap().pop = 8;
        for tech in [
            "sailing",
            "celestial_navigation",
            "shipbuilding",
            "mass_production",
            "electricity",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        // Place Harbor on a ring-1 Coast tile beside City Center (+2 Gold adjacency).
        let _harbor_pos = crate::game::install_test_district(&mut g, cid, "harbor");
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("lighthouse"));
        g.board_written();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        (g, cid, plan)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().harbor_buildings_price_coast);
        assert!(!AdvancedAi::legacy().harbor_buildings_price_coast);
        let mut ai = AdvancedAi::new();
        ai.enable_harbor_buildings_price_coast();
        assert!(ai.harbor_buildings_price_coast);
        ai.disable_harbor_buildings_price_coast();
        assert!(!ai.harbor_buildings_price_coast);
    }

    #[test]
    fn prices_unimproved_coast_production_and_claims_high_roi_shipyard() {
        let (mut g, cid, plan) = coastal_harbor_board();
        let shipyard_spec = g.rules.buildings["shipyard"].clone();
        let lighthouse_spec = g.rules.buildings["lighthouse"].clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.coastal_building_tile_value(
                &g,
                &g.cities[&cid],
                &shipyard_spec,
                GrandStrategy::Science,
                0.5
            ),
            0.0
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_harbor_buildings_price_coast();
        let ship_val = on.coastal_building_tile_value(
            &g,
            &g.cities[&cid],
            &shipyard_spec,
            GrandStrategy::Science,
            0.5,
        );
        let light_val = on.coastal_building_tile_value(
            &g,
            &g.cities[&cid],
            &lighthouse_spec,
            GrandStrategy::Science,
            0.5,
        );
        assert!(
            ship_val > 100.0,
            "Shipyard prices unimproved Coast Production: {ship_val}"
        );
        assert!(
            light_val > 100.0,
            "Lighthouse prices Coast Food + coastal Housing: {light_val}"
        );

        let mut off_g = g.clone();
        off.claim_shipyard(&mut off_g, 0, &plan);
        assert!(off_g.cities[&cid].queue.is_empty());

        on.claim_shipyard(&mut g, 0, &plan);
        assert_eq!(
            g.cities[&cid].queue.first(),
            Some(&Item::Building {
                building: crate::name!("shipyard"),
            }),
            "on: coastal Lighthouse city claims high-ROI Shipyard"
        );
    }
}
