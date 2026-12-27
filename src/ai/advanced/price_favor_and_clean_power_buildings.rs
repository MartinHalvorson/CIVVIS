//! `price-favor-and-clean-power-buildings`: price Diplomatic Favor buildings
//! (`foreign_ministry`, `pagoda`, Monarchy `renaissance_walls`), Diplomatic
//! Quarter Influence buildings (`consulate`, `chancery`), and clean renewable
//! Power buildings (`hydroelectric_dam`) in `production_value_with_ctx`.
//!
//! **Why (general Civ VI tournament mastery + codebase audit).**
//! - Outside a live Nobel Peace competition, `AdvancedAi::production_value_with_ctx`
//!   scores `spec.effects["diplomatic_favor"]` (`foreign_ministry` +3/t,
//!   `pagoda` +1/t), Monarchy's `walled_city_diplomatic_favor` (`renaissance_walls`
//!   +2/t), and `spec.effects["influence_points"]` (`consulate` +2/t, `chancery`
//!   +3/t) at **0.0**. Yet Diplomatic Favor drives every World Congress
//!   resolution and Diplomatic Victory race across all strategies, and
//!   Influence/t earns Envoys that convert into Suzerain yields and +1 Favor/t
//!   each.
//! - Likewise, `plant_reads_the_grid` and `power_switched_on` only inspect
//!   fuel-burning plants (`power_generated` + `coal_per_power`/`oil_per_power`/
//!   `uranium_per_power`), scoring `hydroelectric_dam` (`renewable_power_generated`
//!   +6 clean Power, 0 CO2, 0 strategic fuel) at **0.0** for its Power output —
//!   even when the city has dark Research Labs, Factories, Broadcast Centers, or
//!   a Spaceport about to launch Terrestrial Laser Stations.
//!
//! **What the gene does (100% general Civ VI building valuation).**
//! 1. **Diplomatic Favor stream**: values `diplomatic_favor` + Monarchy
//!    `renaissance_walls` Favor per turn across all racing lanes (scaled by
//!    remaining turns, highest on Diplomatic Victory / Diplomacy-enabled games,
//!    still positive for World Congress resolutions when Diplomatic Victory is
//!    off).
//! 2. **City-State Influence stream**: values `influence_points` (`consulate`,
//!    `chancery`) when contestable city-states remain on the map.
//! 3. **Clean Renewable Power**: values `renewable_power_generated`
//!    (`hydroelectric_dam`) by the `powered_*` yields and Amenities it switches
//!    on in an unpowered city, by the fossil-fuel/CO2 load it displaces in a
//!    fuel-powered city, or by future Spaceport laser Power readiness.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::{City, Game};
use crate::name::Name;
use crate::rules::{BuildingSpec, Yields};

/// Value per Diplomatic Favor/turn on a Diplomacy seat (before horizon scale).
const DIPLOMACY_FAVOR_RATE: f64 = 160.0;
/// Value per Diplomatic Favor/turn on other racing lanes when Diplomatic Victory
/// is enabled (World Congress DV points + resolution control).
const RACING_DIPLO_ON_FAVOR_RATE: f64 = 115.0;
/// Value per Diplomatic Favor/turn when Diplomatic Victory is off (ordinary
/// World Congress resolutions still matter).
const CONGRESS_ONLY_FAVOR_RATE: f64 = 55.0;
/// Value per Influence point/turn when contestable city-states exist.
const INFLUENCE_POINT_RATE: f64 = 55.0;
/// Value per unlocked powered Amenity point (mirrors `production_value_with_ctx`).
const POWERED_AMENITY_VALUE: f64 = 48.0;
/// Value per point of fossil-fuel Power displaced by clean renewable Power
/// when Diplomacy / CO2 Favor penalties are live.
const FOSSIL_DISPLACE_DIPLO_RATE: f64 = 45.0;
/// Value per point of fossil-fuel Power displaced on non-Diplomatic boards
/// (saves Coal/Oil/Uranium stockpiles for military units and upgrades).
const FOSSIL_DISPLACE_STANDARD_RATE: f64 = 28.0;
/// Value for clean Power readiness in a Spaceport city with no current Power
/// demand (ahead of 5-Power Terrestrial Laser Stations).
const SPACEPORT_CLEAN_POWER_READY_BONUS: f64 = 160.0;

/// Local clean/renewable Power already generated in `city` (buildings, tile
/// improvements, and government per-city clean power).
fn city_local_renewable_power(g: &Game, pid: usize, city: &City) -> f64 {
    let from_buildings: f64 = city
        .buildings
        .iter()
        .filter(|b| !city.pillaged_buildings.contains(*b))
        .filter_map(|&b| g.rules.buildings.get(b))
        .map(|spec| {
            spec.effects
                .get("renewable_power_generated")
                .copied()
                .unwrap_or(0.0)
        })
        .sum();
    let from_tiles: f64 = city
        .owned_tiles
        .iter()
        .filter_map(|pos| g.map.get(*pos))
        .filter(|tile| !tile.pillaged)
        .filter_map(|tile| tile.improvement)
        .filter_map(|imp| g.rules.improvements.get(imp))
        .map(|spec| spec.effects.get("power").copied().unwrap_or(0.0))
        .sum();
    from_buildings + from_tiles + g.gov_effects(pid).power_per_city
}

/// Total `powered_*` yields and powered Amenities held by non-pillaged
/// buildings in `city`.
fn city_held_powered_benefits(g: &Game, pid: usize, city: &City) -> (Yields, f64) {
    let mut yields = Yields::default();
    let mut amenities = 0.0;
    for b in &city.buildings {
        if city.pillaged_buildings.contains(b) {
            continue;
        }
        let Some(spec) = g.rules.buildings.get_interned(*b) else {
            continue;
        };
        let get = |k: &str| spec.effects.get(k).copied().unwrap_or(0.0);
        let powered = Yields {
            food: get("powered_food"),
            production: get("powered_production"),
            gold: get("powered_gold"),
            science: get("powered_science"),
            culture: get("powered_culture"),
            faith: get("powered_faith"),
        };
        yields.add(g.with_england_power(pid, Yields::default(), powered));
        amenities += get("powered_amenity");
    }
    (yields, amenities)
}

impl AdvancedAi {
    /// Additional building production score for Diplomatic Favor streams,
    /// Diplomatic Quarter Influence points, and clean renewable Power output.
    /// Exact `0.0` when `price-favor-and-clean-power-buildings` is off.
    pub(super) fn favor_and_clean_power_building_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        building: Name,
        spec: &BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.price_favor_and_clean_power_buildings
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || strategy == GrandStrategy::Recovery
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let remaining = if g.max_turns > 0 {
            f64::from(g.max_turns.saturating_sub(g.turn))
        } else {
            150.0
        };
        let horizon = (remaining / 100.0).clamp(0.35, 1.25);
        let mut bonus = 0.0;

        // 1. Diplomatic Favor per turn (`foreign_ministry`, `pagoda`, and
        //    Monarchy's `renaissance_walls` / `tsikhe`).
        let alive_majors = g
            .players
            .iter()
            .filter(|player| player.is_major() && player.alive)
            .count();
        let monarchy_wall_favor =
            if g.building_is_family(building, crate::name!("renaissance_walls")) {
                g.gov_effects(pid).walled_city_diplomatic_favor
            } else {
                0.0
            };
        let favor_per_turn =
            spec.effects.get("diplomatic_favor").copied().unwrap_or(0.0) + monarchy_wall_favor;
        if favor_per_turn > 0.0 && alive_majors >= 2 && remaining >= 20.0 {
            let rate = if strategy == GrandStrategy::Diplomacy
                || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy)
            {
                DIPLOMACY_FAVOR_RATE
            } else if g.victory_conditions.diplomatic {
                RACING_DIPLO_ON_FAVOR_RATE
            } else {
                CONGRESS_ONLY_FAVOR_RATE
            };
            bonus += favor_per_turn * rate * horizon;
        }

        // 2. Diplomatic Quarter Influence points (`consulate`, `chancery`).
        let influence = spec.effects.get("influence_points").copied().unwrap_or(0.0);
        if influence > 0.0 && remaining >= 25.0 && self.contestable_city_states(g, pid) > 0 {
            bonus += influence * INFLUENCE_POINT_RATE * horizon;
        }

        // 3. Clean renewable Power buildings (`hydroelectric_dam`).
        let clean_power = spec
            .effects
            .get("renewable_power_generated")
            .copied()
            .unwrap_or(0.0);
        if clean_power > 0.0 {
            let demand = g.city_power_demand(city);
            let existing_clean = city_local_renewable_power(g, pid, city);
            let has_spaceport = city
                .districts
                .keys()
                .any(|d| g.district_family(*d) == crate::name!("spaceport"));
            if demand > 0.0 && !g.city_is_powered(city) {
                let shortfall = (demand - g.city_power_supply(city)).max(0.0);
                if shortfall > 0.0 {
                    let (unlocked_yields, unlocked_amenities) =
                        city_held_powered_benefits(g, pid, city);
                    let unlocked_value = self.yield_value(unlocked_yields, strategy) * 42.0
                        + unlocked_amenities * POWERED_AMENITY_VALUE;
                    let fraction = if clean_power + 1e-9 >= shortfall {
                        1.0
                    } else {
                        (clean_power / shortfall).clamp(0.0, 1.0) * 0.65
                    };
                    bonus += unlocked_value * fraction;
                }
            } else if demand > existing_clean + 1e-9 {
                let displaced = clean_power.min(demand - existing_clean);
                let rate =
                    if g.victory_conditions.diplomatic || strategy == GrandStrategy::Diplomacy {
                        FOSSIL_DISPLACE_DIPLO_RATE
                    } else {
                        FOSSIL_DISPLACE_STANDARD_RATE
                    };
                bonus += displaced * rate;
            } else if has_spaceport && existing_clean < 5.0 {
                bonus += SPACEPORT_CLEAN_POWER_READY_BONUS;
            }
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Item;

    fn building_test_board() -> (Game, u32) {
        let mut g = Game::new_full(4, 36, 24, 95_101, 250, 0, false);
        g.units.clear();
        g.turn = 120;
        let cap = g.found_city_for(0, crate::hex::offset_to_axial(8, 10), None);
        g.found_city_for(1, crate::hex::offset_to_axial(22, 10), None);
        g.found_city_for(2, crate::hex::offset_to_axial(26, 16), None);
        g.found_city_for(3, crate::hex::offset_to_axial(10, 18), None);
        g.cities.get_mut(&cap).unwrap().pop = 4;
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().price_favor_and_clean_power_buildings);
        assert!(!AdvancedAi::legacy().price_favor_and_clean_power_buildings);
        let mut ai = AdvancedAi::new();
        ai.enable_price_favor_and_clean_power_buildings();
        assert!(ai.price_favor_and_clean_power_buildings);
        ai.disable_price_favor_and_clean_power_buildings();
        assert!(!ai.price_favor_and_clean_power_buildings);
    }

    #[test]
    fn foreign_ministry_and_monarchy_walls_earn_favor_bonus() {
        let (mut g, cap) = building_test_board();
        g.players[0].government = Some("monarchy".to_string());
        g.board_written();

        let fm = crate::name!("foreign_ministry");
        let rw = crate::name!("renaissance_walls");
        let fm_spec = g.rules.buildings.get(fm).unwrap();
        let rw_spec = g.rules.buildings.get(rw).unwrap();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.favor_and_clean_power_building_bonus(
                &g,
                0,
                cap,
                fm,
                fm_spec,
                GrandStrategy::Science
            ),
            0.0
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_price_favor_and_clean_power_buildings();
        let fm_bonus = on.favor_and_clean_power_building_bonus(
            &g,
            0,
            cap,
            fm,
            fm_spec,
            GrandStrategy::Science,
        );
        let rw_bonus = on.favor_and_clean_power_building_bonus(
            &g,
            0,
            cap,
            rw,
            rw_spec,
            GrandStrategy::Science,
        );
        assert!(
            fm_bonus > 300.0,
            "Foreign Ministry (+3 Favor/t) should earn substantial Favor bonus, got {fm_bonus:.1}"
        );
        assert!(
            rw_bonus > 200.0,
            "Monarchy Renaissance Walls (+2 Favor/t) should earn Favor bonus, got {rw_bonus:.1}"
        );
    }

    #[test]
    fn hydroelectric_dam_prices_unlocked_research_lab_power() {
        let (mut g, cap) = building_test_board();
        crate::game::install_test_district(&mut g, cap, "campus");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("research_lab"));
        g.board_written();
        assert!(
            !g.city_is_powered(&g.cities[&cap]),
            "Research Lab needs 3 Power and city starts unpowered"
        );

        let dam = crate::name!("hydroelectric_dam");
        let item = Item::Building { building: dam };
        let plan = super::super::StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_price_favor_and_clean_power_buildings();
        let counts = off.counts(&g, 0);

        let raw_bonus = on.favor_and_clean_power_building_bonus(
            &g,
            0,
            cap,
            dam,
            &g.rules.buildings[dam],
            GrandStrategy::Science,
        );
        assert!(
            raw_bonus > 250.0,
            "Hydroelectric Dam raw bonus should price unlocked Research Lab Science (+5), got {raw_bonus:.1}"
        );
        let off_val = off.production_value(&g, 0, cap, &item, &plan, &counts);
        let on_val = on.production_value(&g, 0, cap, &item, &plan, &counts);
        assert!(
            on_val > off_val + 1.5,
            "Hydroelectric Dam should unlock powered Research Lab Science (+5), off={off_val:.1} on={on_val:.1}"
        );
    }
}
