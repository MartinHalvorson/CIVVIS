//! `pop-fifteen-housing-lifts-the-multipliers`: price Housing and Population
//! growth infrastructure (`sewer`, high-Appeal `neighborhood`/`mbanza`,
//! `food_market`, and `shopping_mall`) in core multiplier cities approaching
//! Civ VI's major population thresholds (Pop 10 for the 4th specialty district
//! slot, Pop 13 for the 5th specialty district slot, and **Pop 15** for the
//! `+50%` building multipliers of Rationalism, Grand Opera, Free Market, and
//! Simultaneous).
//!
//! **Why (general Civ VI tournament mastery + `science_funnel_census.rs:463`).**
//! - `src/ai/advanced/science_funnel_census.rs:458-466` documents that the
//!   median Campus city stalls at Pop 12 against the Pop 15 threshold, leaving
//!   Rationalism (`+50%` on Library/University/Research Lab), Grand Opera
//!   (`+50%` on Theater buildings), Free Market (`+50%` on Hub/Harbor
//!   buildings), and Simultaneous (`+50%` on Holy Site buildings) inactive.
//! - Stock `Item::Building` (`src/ai/advanced.rs:21661`) prices `sewer` at
//!   only `2 * (22 + housing_need * 18) = 44..80` (losing to filler and
//!   repeatable projects), while `production_arms.rs:661` assigns
//!   `neighborhood` `0.0` `strategic_family` value on Science, Culture,
//!   Diplomacy, Conquest, Religion, and Recovery.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via two zero-deletion additive terms:
//!   1. `pop_fifteen_housing_building_bonus` in `Item::Building` (`advanced.rs`)
//!      for `sewer`, `food_market`, `shopping_mall`, and overdue base housing
//!      buildings (`granary`/`water_mill`/`lighthouse`) in core cities below
//!      Pop 15.
//!   2. `pop_fifteen_housing_district_bonus` in `district_production_value`
//!      (`production_arms.rs`) for `neighborhood` / `mbanza` (0 specialty slots)
//!      across all lanes when a core city (`pop 7..=14`) is housing-capped,
//!      weighted by `g.tile_appeal(*pos)` so Breathtaking (`+6` Housing) and
//!      Charming (`+5` Housing) sites cleanly beat Uninviting/Disgusting tiles.
//! - Always returns `0.0` when the city is threatened (never outbids walls or
//!   defenders), when the gene is off, or when planning rules are inactive.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::City;

/// Population threshold unlocking the `+50%` Rationalism / Grand Opera /
/// Free Market / Simultaneous building yield multipliers.
const MULTIPLIER_POP_THRESHOLD: i32 = 15;

/// Minimum city population before Pop-10/13/15 housing/growth infrastructure
/// gets priority over opening districts.
const CORE_HOUSING_MIN_POP: i32 = 7;

/// Maximum Neighborhoods per city that receive the Pop-15 housing bonus so
/// cities never spam redundant Neighborhoods.
const MAX_PRICED_NEIGHBORHOODS: usize = 2;

impl AdvancedAi {
    /// Weighted score of the standing specialty districts & buildings in `city`
    /// that benefit from crossing Pop 10/13 (district slots) and Pop 15
    /// (`+50%` Rationalism / Grand Opera / Free Market / Simultaneous).
    fn city_multiplier_investment(&self, g: &Game, city: &City, strategy: GrandStrategy) -> f64 {
        let mut score = 0.0;
        let has_family = |fam: &str| {
            city.districts
                .keys()
                .any(|d| g.district_family(*d).as_str() == fam)
        };
        if has_family("campus") {
            let w = match strategy {
                GrandStrategy::Science => 1.5,
                GrandStrategy::Conquest | GrandStrategy::Diplomacy | GrandStrategy::Expansion => {
                    1.15
                }
                _ => 1.0,
            };
            let b = city
                .buildings
                .iter()
                .filter(|b| {
                    matches!(
                        b.as_str(),
                        "library"
                            | "university"
                            | "madrasa"
                            | "alchemical_society"
                            | "research_lab"
                    )
                })
                .count() as f64;
            score += w * (1.0 + 0.55 * b);
        }
        if has_family("theater_square") {
            let w = match strategy {
                GrandStrategy::Culture => 1.5,
                GrandStrategy::Diplomacy | GrandStrategy::Science => 1.0,
                _ => 0.85,
            };
            let b = city
                .buildings
                .iter()
                .filter(|b| {
                    matches!(
                        b.as_str(),
                        "amphitheater"
                            | "marae"
                            | "art_museum"
                            | "archaeological_museum"
                            | "broadcast_center"
                            | "film_studio"
                    )
                })
                .count() as f64;
            score += w * (1.0 + 0.55 * b);
        }
        if has_family("commercial_hub") || has_family("harbor") {
            let w = match strategy {
                GrandStrategy::Diplomacy | GrandStrategy::Conquest | GrandStrategy::Expansion => {
                    1.2
                }
                _ => 0.95,
            };
            let b = city
                .buildings
                .iter()
                .filter(|b| {
                    matches!(
                        b.as_str(),
                        "market"
                            | "sukiennice"
                            | "bank"
                            | "gilded_vault"
                            | "stock_exchange"
                            | "lighthouse"
                            | "shipyard"
                            | "seaport"
                    )
                })
                .count() as f64;
            score += w * (0.9 + 0.45 * b);
        }
        if has_family("holy_site") {
            let w = match strategy {
                GrandStrategy::Religion => 1.5,
                GrandStrategy::Culture => 1.0,
                _ => 0.6,
            };
            let b = city
                .buildings
                .iter()
                .filter(|b| {
                    matches!(b.as_str(), "shrine" | "temple" | "stave_church" | "prasat")
                        || g.rules
                            .buildings
                            .get(*b)
                            .is_some_and(|spec| spec.worship_belief.is_some())
                })
                .count() as f64;
            score += w * (0.85 + 0.45 * b);
        }
        score.min(5.0)
    }

    /// How close `city.pop` is to the Pop 10 / 13 / 15 thresholds.
    fn pop_threshold_urgency(pop: i32) -> f64 {
        if pop < CORE_HOUSING_MIN_POP || pop >= MULTIPLIER_POP_THRESHOLD {
            return 0.0;
        }
        if pop >= 12 {
            // Directly on the doorstep of Pop 13 (5th district) and Pop 15 (+50% cards).
            1.25
        } else if pop >= 10 {
            1.0
        } else {
            // Pop 7..=9 approaching Pop 10 (4th district) and Pop 15 runway.
            0.65
        }
    }

    /// Additive building production value bonus for Pop-15 housing and growth
    /// buildings (`sewer`, `food_market`, `shopping_mall`, and overdue base
    /// housing buildings) in core multiplier cities. Exact `0.0` when off.
    pub(super) fn pop_fifteen_housing_building_bonus(
        &self,
        g: &Game,
        _pid: usize,
        city: &City,
        building: Name,
        strategy: GrandStrategy,
        threatened: bool,
    ) -> f64 {
        if !self.pop_fifteen_housing_lifts_the_multipliers
            || !self.plays_planning_rules()
            || threatened
        {
            return 0.0;
        }
        let invest = self.city_multiplier_investment(g, city, strategy);
        let headroom = g.city_housing(city) - city.pop as f64;
        let urgency = Self::pop_threshold_urgency(city.pop);

        match building.as_str() {
            "sewer" => {
                if invest <= 0.0 || urgency <= 0.0 || headroom > 3.0 {
                    return 0.0;
                }
                let tightness = if headroom <= 1.0 {
                    1.35
                } else if headroom <= 2.0 {
                    1.05
                } else {
                    0.70
                };
                (115.0 + invest * 58.0) * urgency * tightness
            }
            "food_market" => {
                if invest <= 0.0 || urgency <= 0.0 || city.pop < 8 {
                    return 0.0;
                }
                // Growth turns into citizens only when Housing headroom exists.
                let growth_fit = if headroom >= 2.0 {
                    1.15
                } else if headroom >= 1.0 {
                    0.85
                } else {
                    0.20
                };
                let power_mult = if g.city_is_powered(city) { 1.25 } else { 1.0 };
                (105.0 + invest * 52.0) * urgency * growth_fit * power_mult
            }
            "shopping_mall" => {
                let surplus = g.city_amenity_surplus(city);
                let wants_amenity = surplus < 5;
                let wants_tourism = strategy == GrandStrategy::Culture;
                if !wants_amenity && !wants_tourism {
                    return 0.0;
                }
                let power_mult = if g.city_is_powered(city) { 1.25 } else { 1.0 };
                let amenity_term = if wants_amenity {
                    ((5 - surplus).clamp(1, 6) as f64) * 32.0 + city.pop.min(18) as f64 * 4.0
                } else {
                    0.0
                };
                let tourism_term = if wants_tourism { 150.0 } else { 35.0 };
                (amenity_term + tourism_term) * power_mult
            }
            "granary" | "water_mill" | "lighthouse" => {
                if invest <= 0.0 || urgency <= 0.0 || headroom > 2.0 {
                    return 0.0;
                }
                (65.0 + invest * 22.0) * urgency
            }
            _ => 0.0,
        }
    }

    /// Additive district production value bonus for `neighborhood` / `mbanza`
    /// (zero specialty district slots!) across every victory lane when a core
    /// multiplier city (`pop 7..=14`) is housing-capped, scaled by tile Appeal
    /// so Breathtaking (`+6`) and Charming (`+5`) sites outscore poor tiles.
    /// Exact `0.0` when off.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pop_fifteen_housing_district_bonus(
        &self,
        g: &Game,
        _pid: usize,
        city: &City,
        family: &str,
        pos: Pos,
        strategy: GrandStrategy,
        threatened: bool,
    ) -> f64 {
        if !self.pop_fifteen_housing_lifts_the_multipliers
            || !self.plays_planning_rules()
            || threatened
            || family != "neighborhood"
        {
            return 0.0;
        }
        let urgency = Self::pop_threshold_urgency(city.pop);
        if urgency <= 0.0 {
            return 0.0;
        }
        let invest = self.city_multiplier_investment(g, city, strategy);
        if invest <= 0.0 {
            return 0.0;
        }
        let existing_neighborhoods = city
            .districts
            .keys()
            .filter(|d| g.district_family(**d) == "neighborhood")
            .count();
        if existing_neighborhoods >= MAX_PRICED_NEIGHBORHOODS {
            return 0.0;
        }
        let headroom = g.city_housing(city) - city.pop as f64;
        let max_headroom = if city.pop >= 11 { 3.5 } else { 2.5 };
        if headroom > max_headroom {
            return 0.0;
        }
        let tightness = if headroom <= 1.0 {
            1.30
        } else if headroom <= 2.0 {
            1.05
        } else {
            0.75
        };
        let appeal = g.tile_appeal(pos);
        let appeal_mult = if appeal >= 4 {
            1.35
        } else if appeal >= 2 {
            1.10
        } else if appeal >= -1 {
            0.80
        } else {
            0.25
        };
        let copy_decay = if existing_neighborhoods == 0 {
            1.0
        } else {
            0.60
        };
        (130.0 + invest * 55.0) * urgency * tightness * appeal_mult * copy_decay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
use crate::game::City;

    fn core_campus_city_fixture(pop: i32) -> (Game, u32, Pos, Pos) {
        let mut g = Game::new_full(2, 24, 16, 42_964, 220, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 145;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        g.cities.get_mut(&cap).unwrap().pop = pop;

        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let campus_pos = ring1[0];
        let breathtaking_site = ring1[2];
        let grim_site = ring1[4];

        for &p in &[campus_pos, breathtaking_site, grim_site] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        // Surround `breathtaking_site` with Mountains & Woods for Breathtaking Appeal (+4..+6).
        for n in g.nbrs(breathtaking_site) {
            if n != cap_pos
                && n != campus_pos
                && n != grim_site
                && let Some(tile) = g.map.tiles.get_mut(&n)
            {
                tile.terrain = crate::name!("mountain");
            }
        }
        // Surround `grim_site` with Marsh & Rainforest for Uninviting/Disgusting Appeal.
        for n in g.nbrs(grim_site) {
            if n != cap_pos
                && n != campus_pos
                && n != breathtaking_site
                && let Some(tile) = g.map.tiles.get_mut(&n)
            {
                tile.feature = Some(crate::name!("marsh"));
            }
        }

        // Standing Campus with Library + University in the core city.
        g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("campus"), campus_pos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("library"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("university"));

        g.players[0].techs.insert(crate::name!("sanitation"));
        g.players[0].civics.insert(crate::name!("urbanization"));
        g.board_written();
        (g, cap, breathtaking_site, grim_site)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().pop_fifteen_housing_lifts_the_multipliers);
        assert!(!AdvancedAi::legacy().pop_fifteen_housing_lifts_the_multipliers);
        let mut ai = AdvancedAi::new();
        ai.enable_pop_fifteen_housing_lifts_the_multipliers();
        assert!(ai.pop_fifteen_housing_lifts_the_multipliers);
        ai.disable_pop_fifteen_housing_lifts_the_multipliers();
        assert!(!ai.pop_fifteen_housing_lifts_the_multipliers);
    }

    #[test]
    fn pop_twelve_core_city_prices_sewer_and_high_appeal_neighborhood_until_pop_fifteen() {
        let (mut g, cap, breathtaking_site, grim_site) = core_campus_city_fixture(12);
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_pop_fifteen_housing_lifts_the_multipliers();

        let city = &g.cities[&cap];
        assert_eq!(
            off.pop_fifteen_housing_building_bonus(
                &g,
                0,
                city,
                crate::name!("sewer"),
                GrandStrategy::Science,
                false
            ),
            0.0,
            "off: zero Sewer Pop-15 bonus"
        );
        let sewer_on = on.pop_fifteen_housing_building_bonus(
            &g,
            0,
            city,
            crate::name!("sewer"),
            GrandStrategy::Science,
            false,
        );
        assert!(
            sewer_on >= 200.0,
            "on: pop-12 housing-tight Campus city strongly prices Sewer, got {sewer_on:.1}"
        );
        assert_eq!(
            on.pop_fifteen_housing_building_bonus(
                &g,
                0,
                city,
                crate::name!("sewer"),
                GrandStrategy::Science,
                true
            ),
            0.0,
            "on: threatened city never prioritizes Sewer over defense"
        );

        let nb_great = on.pop_fifteen_housing_district_bonus(
            &g,
            0,
            city,
            "neighborhood",
            breathtaking_site,
            GrandStrategy::Science,
            false,
        );
        let nb_grim = on.pop_fifteen_housing_district_bonus(
            &g,
            0,
            city,
            "neighborhood",
            grim_site,
            GrandStrategy::Science,
            false,
        );
        assert!(
            nb_great > nb_grim * 2.0 && nb_great >= 250.0,
            "on: Breathtaking Neighborhood ({nb_great:.1}, appeal={}) cleanly outscores low-appeal site ({nb_grim:.1}, appeal={})",
            g.tile_appeal(breathtaking_site),
            g.tile_appeal(grim_site)
        );

        // Once the city reaches Pop 15, the Pop-15 housing bonus turns off.
        g.cities.get_mut(&cap).unwrap().pop = 15;
        g.board_written();
        let city15 = &g.cities[&cap];
        assert_eq!(
            on.pop_fifteen_housing_building_bonus(
                &g,
                0,
                city15,
                crate::name!("sewer"),
                GrandStrategy::Science,
                false
            ),
            0.0,
            "on: city already at Pop 15 drops the Pop-15 Sewer bonus"
        );
        assert_eq!(
            on.pop_fifteen_housing_district_bonus(
                &g,
                0,
                city15,
                "neighborhood",
                breathtaking_site,
                GrandStrategy::Science,
                false
            ),
            0.0,
            "on: city already at Pop 15 drops the Pop-15 Neighborhood bonus"
        );
    }

    #[test]
    fn food_market_and_shopping_mall_price_growth_and_amenities() {
        let (mut g, cap, _, _) = core_campus_city_fixture(12);
        // Add housing headroom via a Neighborhood so Food Market can convert food to citizens.
        let nb_pos = crate::hex::offset_to_axial(10, 6);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .districts
            .insert(crate::name!("neighborhood"), nb_pos);
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("granary"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("sewer"));
        g.board_written();

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_pop_fifteen_housing_lifts_the_multipliers();
        let city = &g.cities[&cap];
        let fm = on.pop_fifteen_housing_building_bonus(
            &g,
            0,
            city,
            crate::name!("food_market"),
            GrandStrategy::Culture,
            false,
        );
        let mall = on.pop_fifteen_housing_building_bonus(
            &g,
            0,
            city,
            crate::name!("shopping_mall"),
            GrandStrategy::Culture,
            false,
        );
        assert!(
            fm >= 100.0 && mall >= 150.0,
            "on: core pop-12 city prices Food Market ({fm:.1}) and Shopping Mall ({mall:.1})"
        );
    }
}
