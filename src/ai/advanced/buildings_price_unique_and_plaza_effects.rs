//! `buildings-price-unique-and-plaza-effects`: ruleset-driven valuation for
//! high-impact Government Plaza buildings (`audience_chamber`,
//! `warlords_throne`, `grand_masters_chapel`, `intelligence_agency`,
//! `war_department`), early City-Center food multipliers (`water_mill`,
//! `palgum`), Preserve buildings (`grove`, `sanctuary`), Military Academy
//! formation/XP value, Mosque spread charges, and unique civilization
//! buildings (`prasat`, `madrasa`, `navigation_school`, `stave_church`,
//! `marae`, `basilikoi_paides`, `sukiennice`, `grand_bazaar`,
//! `electronics_factory`, `film_studio`, `alchemical_society`, `gilded_vault`,
//! `ordu`) whose `spec.effects` are currently unpriced in
//! `production_value_with_ctx`.
//!
//! **Why (`data/buildings.json` vs `src/ai/advanced.rs:Item::Building`).**
//! - Stock `Item::Building` scores ONLY `spec.yields`, `spec.housing`,
//!   `spec.amenity`, `great_work_slots`, `gpp`, `ancestral_hall`, and
//!   `royal_society` — pricing **zero** for the defining Civ VI building
//!   effects carried in `spec.effects`:
//!   - **Water Mill** (`cereal_resource_food: +1` on Wheat/Rice/Maize) and
//!     **Palgum** (`fresh_water_tile_food: +1` on EVERY fresh-water tile).
//!   - **Audience Chamber** (`+4 Housing, +2 Amenities` in EVERY Governor city),
//!     **Warlord's Throne** (`+20%` empire Production on city capture),
//!     **Grand Master's Chapel** (Faith-buying land armies + pillage Faith),
//!     **Intelligence Agency** (`+1` offensive Spy level & Spy capacity),
//!     **War Department** (`+20 HP` heal on unit kill).
//!   - **Grove** (`+2F/+2Fa/+2C` on adjacent Breathtaking tiles) and
//!     **Sanctuary** (`+2S/+2G/+2P` on adjacent Breathtaking tiles).
//!   - **Unique Civ Buildings**: Prasat (`0.5 Culture/Pop` + Flight Tourism),
//!     Madrasa (`Faith = Campus adj`), Navigation School (`Science = Harbor adj`
//!     + `0.5 Sci` coast/lake), Stave Church (`+1 Prod` coastal resources),
//!     Marae (`+1C/+1Fa` every passable feature), Sukiennice (`+4G` dom / `+2P`
//!     intl trade), Grand Bazaar (`+1` strategic rate + Luxury Amenity),
//!     Basilikoi Paides (`25%` unit cost -> Science), Electronics Factory
//!     (`+4` regional Culture), Film Studio (`+100%` Modern Tourism), Ordu
//!     (`+1` Cavalry movement), Alchemical Society (`Gold = Campus adj`),
//!     Gilded Vault (`Culture = Hub adj` + Harbor trade slot), Mosque
//!     (`+1` religious spread charge), Military Academy (`-25%` Corps/Army cost).
//!
//! **What the gene does (100% Civ VI ruleset-legal, zero hardcoded bias).**
//! - Hooks via one additive line inside `Item::Building` in
//!   `production_value_with_ctx`.
//! - Reads `spec.effects` directly from `g.rules.buildings[building]` and
//!   prices each effect from our own public city/empire state on the exact
//!   `yield_value * 36.0` building horizon (cleanly capped at `680.0` raw so
//!   high-leverage buildings outrank filler without displacing emergency
//!   defense or victory closers).
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::rules::Yields;

/// Horizon converting recurring per-turn yields from `spec.effects` into raw
/// `production_value_with_ctx` points (matching `42.0` base building horizon
/// with a modest conservative discount).
const EFFECT_BUILDING_HORIZON: f64 = 36.0;

/// Cap on this gene's additive raw building score.
const UNIQUE_AND_PLAZA_BONUS_CAP: f64 = 680.0;

impl AdvancedAi {
    fn city_has_fresh_water_tile(g: &Game, pos: Pos) -> bool {
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if tile.riverside {
            return true;
        }
        g.nbrs(pos).into_iter().any(|n| {
            g.map
                .get(n)
                .is_some_and(|t| t.terrain == "lake" || t.feature.is_some_and(|f| f == "oasis"))
        })
    }

    /// Ruleset-driven value for unpriced `spec.effects` on Government Plaza
    /// buildings, City-Center food buildings, Preserve buildings, Military
    /// Academy / Mosque, and Unique Civilization buildings. Exact `0.0` off.
    pub(super) fn unique_and_plaza_building_effects_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        building: &Name,
        spec: &crate::rules::BuildingSpec,
        plan: &StrategicPlan,
    ) -> f64 {
        if !self.buildings_price_unique_and_plaza_effects
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || spec.effects.is_empty()
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        let strategy = plan.strategy;
        let mut bonus = 0.0;
        let mut recurring = Yields::default();

        // 1. Water Mill (`cereal_resource_food`: +1 Food on Wheat, Rice, Maize).
        let cereal_food = eff("cereal_resource_food");
        if cereal_food > 0.0 {
            let cereals = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.resource)
                        .is_some_and(|r| matches!(r.as_str(), "wheat" | "rice" | "maize"))
                })
                .count() as f64;
            recurring.food += cereals * cereal_food;
        }

        // 2. Palgum (`fresh_water_tile_food`: +1 Food on every fresh-water tile).
        let fw_food = eff("fresh_water_tile_food");
        if fw_food > 0.0 {
            let fw_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map.get(pos).is_some_and(|t| {
                        !g.rules.terrains[t.terrain].water && t.terrain != "mountain"
                    }) && Self::city_has_fresh_water_tile(g, pos)
                })
                .count()
                .min(city.pop as usize + 3) as f64;
            recurring.food += fw_tiles * fw_food;
        }

        // 3. Government Plaza Tier 1/2/3 buildings (excluding Foreign Ministry,
        //    Ancestral Hall, and Royal Society which have dedicated handlers).
        let gov_housing = eff("governor_city_housing");
        let gov_amenity = eff("governor_city_amenity");
        if gov_housing > 0.0 || gov_amenity > 0.0 {
            // Audience Chamber: massive tall/governor-city payoff once expansion
            // is past its initial surge (or when we already hold 2+ Governors).
            let gov_cities = g.players[pid]
                .governor_roster
                .values()
                .filter(|s| s.city.is_some())
                .count();
            let own_cities = g.player_city_ids(pid).len();
            let expansion_still_early =
                own_cities + 2 < plan.desired_cities && strategy == GrandStrategy::Expansion;
            if gov_cities >= 1 && !expansion_still_early {
                let effective_govs = gov_cities.max(2).min(own_cities.max(1)) as f64;
                bonus += effective_govs * (gov_housing * 18.0 + gov_amenity * 34.0);
            }
        }
        if eff("capture_city_production_pct") > 0.0 {
            // Warlord's Throne: +20% empire Production on captures.
            if strategy == GrandStrategy::Conquest
                || self.victory_target == Some(VictoryTarget::Domination)
            {
                bonus += 260.0;
            }
        }
        if eff("faith_purchase_land_units") > 0.0 {
            // Grand Master's Chapel: convert strong Faith economy into armies.
            let faith = g.players[pid].faith;
            let faith_rate: f64 = g
                .player_city_ids(pid)
                .into_iter()
                .map(|id| g.city_yields(id).faith)
                .sum();
            let combat_lane = matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Recovery)
                || self.victory_target == Some(VictoryTarget::Domination)
                || g.players
                    .iter()
                    .any(|o| o.id != pid && o.alive && o.is_major() && g.is_at_war(pid, o.id));
            if faith >= 400.0 || faith_rate >= 25.0 {
                bonus += if combat_lane { 310.0 } else { 150.0 } + (faith_rate * 2.0).min(120.0);
            }
        }
        if eff("offensive_spy_level") > 0.0 {
            // Intelligence Agency: +1 Spy capacity + +1 offensive Spy level.
            let spy_value = match self.victory_target {
                Some(VictoryTarget::Science | VictoryTarget::Culture) => 240.0,
                Some(VictoryTarget::Domination) => 190.0,
                _ => 170.0,
            };
            bonus += spy_value;
        }
        if eff("heal_on_unit_kill") > 0.0 {
            // War Department: +20 HP heal on kill across every unit.
            let at_war = g
                .players
                .iter()
                .any(|o| o.id != pid && o.alive && o.is_major() && g.is_at_war(pid, o.id));
            if strategy == GrandStrategy::Conquest
                || self.victory_target == Some(VictoryTarget::Domination)
                || at_war
            {
                bonus += 280.0;
            }
        }

        // 4. Preserve buildings (Grove / Sanctuary): adjacent unimproved
        //    Charming (2..=3) and Breathtaking (4+) tiles.
        let has_preserve_eff = eff("breathtaking_adjacent_food") > 0.0
            || eff("breathtaking_adjacent_production") > 0.0;
        if has_preserve_eff {
            if let Some(preserve_pos) =
                g.city_district_family_position(city, crate::name!("preserve"))
            {
                for nbr in g.nbrs(preserve_pos) {
                    let Some(tile) = g.map.get(nbr) else {
                        continue;
                    };
                    if tile.owner_city != Some(cid)
                        || tile.improvement.is_some()
                        || tile.district.is_some()
                        || tile.wonder.is_some()
                    {
                        continue;
                    }
                    let appeal = g.tile_appeal(nbr);
                    if appeal >= 4 {
                        recurring.food += eff("breathtaking_adjacent_food");
                        recurring.faith += eff("breathtaking_adjacent_faith");
                        recurring.culture += eff("breathtaking_adjacent_culture");
                        recurring.science += eff("breathtaking_adjacent_science");
                        recurring.gold += eff("breathtaking_adjacent_gold");
                        recurring.production += eff("breathtaking_adjacent_production");
                    } else if appeal >= 2 {
                        recurring.food += eff("charming_adjacent_food");
                        recurring.faith += eff("charming_adjacent_faith");
                        recurring.science += eff("charming_adjacent_science");
                        recurring.gold += eff("charming_adjacent_gold");
                    }
                }
            }
        }

        // 5. Unique Civilization buildings & Military Academy / Mosque.
        let cult_per_pop = eff("culture_per_population");
        if cult_per_pop > 0.0 {
            recurring.culture += city.pop as f64 * cult_per_pop;
        }
        if eff("faith_equal_campus_adjacency") > 0.0 || eff("gold_equal_campus_adjacency") > 0.0 {
            if let Some(cpos) = g.city_district_family_position(city, crate::name!("campus")) {
                if let Some(dist) = g.map.get(cpos).and_then(|t| t.district) {
                    let adj = g.district_yields(dist, cpos).science;
                    recurring.faith += adj * eff("faith_equal_campus_adjacency");
                    recurring.gold += adj * eff("gold_equal_campus_adjacency");
                }
            }
        }
        if eff("science_equal_harbor_adjacency") > 0.0 {
            if let Some(hpos) = g.city_district_family_position(city, crate::name!("harbor")) {
                if let Some(dist) = g.map.get(hpos).and_then(|t| t.district) {
                    let adj = g.district_yields(dist, hpos).gold;
                    recurring.science += adj * eff("science_equal_harbor_adjacency");
                }
            }
        }
        let coast_lake_sci = eff("coastal_or_lake_tile_science");
        if coast_lake_sci > 0.0 {
            let water_tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .is_some_and(|t| matches!(t.terrain.as_str(), "coast" | "lake"))
                })
                .count()
                .min(city.pop as usize + 2) as f64;
            recurring.science += water_tiles * coast_lake_sci;
        }
        let coast_res_prod = eff("coastal_resource_production");
        if coast_res_prod > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .is_some_and(|t| t.terrain == "coast" && t.resource.is_some())
                })
                .count() as f64;
            recurring.production += tiles * coast_res_prod;
        }
        let feat_cult = eff("passable_feature_culture");
        let feat_faith = eff("passable_feature_faith");
        if feat_cult > 0.0 || feat_faith > 0.0 {
            let tiles = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .is_some_and(|t| t.feature.is_some() && g.rules.is_passable(t))
                })
                .count()
                .min(city.pop as usize + 2) as f64;
            recurring.culture += tiles * feat_cult;
            recurring.faith += tiles * feat_faith;
        }
        if eff("culture_equal_commercial_adjacency") > 0.0 {
            if let Some(ch_pos) =
                g.city_district_family_position(city, crate::name!("commercial_hub"))
            {
                if let Some(dist) = g.map.get(ch_pos).and_then(|t| t.district) {
                    let adj = g.district_yields(dist, ch_pos).gold;
                    recurring.culture += adj * eff("culture_equal_commercial_adjacency");
                }
            }
        }
        if eff("harbor_trade_route_capacity") > 0.0
            && g.city_has_district_family(city, crate::name!("harbor"))
        {
            bonus += 180.0;
        }
        if eff("domestic_route_gold") > 0.0 || eff("international_route_production") > 0.0 {
            // Sukiennice: value scales with outgoing routes from this city (or >= 1).
            let outgoing = g
                .routes
                .iter()
                .filter(|r| r.owner == pid && r.origin == cid && r.ends > g.turn)
                .count()
                .max(1) as f64;
            recurring.gold += outgoing * eff("domestic_route_gold") * 0.5;
            recurring.production += outgoing * eff("international_route_production") * 0.5;
        }
        if eff("electricity_culture") > 0.0
            && g.players[pid].techs.contains(&crate::name!("electricity"))
        {
            let range = spec.regional_range.max(6);
            let reached = g
                .cities
                .values()
                .filter(|o| o.owner == pid && g.wdist(city.pos, o.pos) <= range)
                .count()
                .max(1) as f64;
            recurring.culture += reached * eff("electricity_culture");
        }
        if eff("modern_civ_tourism_pct") > 0.0
            && (strategy == GrandStrategy::Culture
                || self.victory_target == Some(VictoryTarget::Culture))
        {
            // Film Studio: doubles Tourism against every Modern-era rival!
            bonus += 320.0;
        }
        if eff("corps_army_production_pct") > 0.0 {
            // Military Academy: 25% discount on Corps/Armies + 25% XP + +10 cap.
            let mil_focus = matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Recovery)
                || self.victory_target == Some(VictoryTarget::Domination)
                || g.players[pid].civics.contains(&crate::name!("nationalism"));
            if mil_focus {
                bonus += 140.0;
            }
        }
        if eff("cavalry_movement") > 0.0 || eff("science_per_unit_cost_pct") > 0.0 {
            bonus += if strategy == GrandStrategy::Conquest {
                160.0
            } else {
                80.0
            };
        }
        if eff("religious_unit_spread_charges") > 0.0
            && (strategy == GrandStrategy::Religion
                || self.victory_target == Some(VictoryTarget::Religion))
        {
            bonus += 170.0;
        }
        if eff("city_luxury_amenity") > 0.0 {
            let lux_count = city
                .owned_tiles
                .iter()
                .filter(|&&pos| {
                    g.map
                        .get(pos)
                        .and_then(|t| t.resource)
                        .and_then(|r| g.rules.resources.get_interned(r))
                        .is_some_and(|r| r.class == "luxury")
                })
                .count() as f64;
            bonus += lux_count * 55.0 + eff("strategic_resource_accumulation") * 65.0;
        }

        let _ = building;
        bonus += self.yield_value(recurring, strategy) * EFFECT_BUILDING_HORIZON;
        bonus.min(UNIQUE_AND_PLAZA_BONUS_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 36, 24, 945_101, 250, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: s0 }).unwrap();
        let cap = g.player_city_ids(0)[0];
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        g.players[0].techs.insert(crate::name!("wheel"));
        g.board_written();
        (g, cap)
    }

    #[test]
    fn off_by_default_adds_zero() {
        let (mut g, cap) = city_fixture();
        let pos = g.cities[&cap].pos;
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.riverside = true;
        }
        for nbr in g.nbrs(pos).into_iter().take(3) {
            if let Some(t) = g.map.tiles.get_mut(&nbr) {
                t.owner_city = Some(cap);
                t.resource = Some(crate::name!("wheat"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        let ai = AdvancedAi::new();
        let plan = ai.assess(&g, 0);
        let wm = crate::name!("water_mill");
        assert_eq!(
            ai.unique_and_plaza_building_effects_bonus(
                &g,
                0,
                cap,
                &wm,
                &g.rules.buildings[wm],
                &plan
            ),
            0.0
        );
    }

    #[test]
    fn water_mill_prices_cereal_resources_in_city() {
        let (mut g, cap) = city_fixture();
        let pos = g.cities[&cap].pos;
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.riverside = true;
        }
        for nbr in g.nbrs(pos).into_iter().take(3) {
            if let Some(t) = g.map.tiles.get_mut(&nbr) {
                t.owner_city = Some(cap);
                t.resource = Some(crate::name!("wheat"));
                if !g.cities[&cap].owned_tiles.contains(&nbr) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                }
            }
        }
        g.board_written();

        let mut on = AdvancedAi::new();
        on.enable_buildings_price_unique_and_plaza_effects();
        let plan = on.assess(&g, 0);
        let wm = crate::name!("water_mill");
        let bonus = on.unique_and_plaza_building_effects_bonus(
            &g,
            0,
            cap,
            &wm,
            &g.rules.buildings[wm],
            &plan,
        );
        assert!(
            bonus > 120.0,
            "Water Mill with 3 Wheat tiles (+3 Food/t) should earn strong bonus, got {bonus:.1}"
        );
    }

    #[test]
    fn plaza_buildings_price_chapel_and_intelligence_agency() {
        let (mut g, cap) = city_fixture();
        g.players[0].faith = 1_200.0;
        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_buildings_price_unique_and_plaza_effects();
        let plan = super::super::StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let chapel = crate::name!("grand_masters_chapel");
        let chapel_bonus = on.unique_and_plaza_building_effects_bonus(
            &g,
            0,
            cap,
            &chapel,
            &g.rules.buildings[chapel],
            &plan,
        );
        assert!(
            chapel_bonus > 250.0,
            "Grand Master's Chapel with 1200 Faith in Domination must score strongly, got {chapel_bonus:.1}"
        );

        let intel = crate::name!("intelligence_agency");
        let intel_bonus = on.unique_and_plaza_building_effects_bonus(
            &g,
            0,
            cap,
            &intel,
            &g.rules.buildings[intel],
            &plan,
        );
        assert!(
            intel_bonus >= 190.0,
            "Intelligence Agency (+1 Spy + offensive spy level) must score strongly, got {intel_bonus:.1}"
        );
    }

    #[test]
    fn film_studio_and_prasat_price_unique_civ_effects() {
        let (mut g, cap) = city_fixture();
        g.cities.get_mut(&cap).unwrap().pop = 12;
        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_buildings_price_unique_and_plaza_effects();
        let plan = super::super::StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let film = crate::name!("film_studio");
        let film_bonus = on.unique_and_plaza_building_effects_bonus(
            &g,
            0,
            cap,
            &film,
            &g.rules.buildings[film],
            &plan,
        );
        assert!(
            film_bonus >= 300.0,
            "Film Studio (+100% Modern Tourism) must earn large Culture bonus, got {film_bonus:.1}"
        );

        let prasat = crate::name!("prasat");
        let prasat_bonus = on.unique_and_plaza_building_effects_bonus(
            &g,
            0,
            cap,
            &prasat,
            &g.rules.buildings[prasat],
            &plan,
        );
        assert!(
            prasat_bonus > 350.0,
            "Prasat in Pop 12 city (+6 Culture/t) must earn strong Culture bonus, got {prasat_bonus:.1}"
        );
    }
}
