//! `builders-price-clean-power-and-farm-triangles`: Builders price clean
//! renewable Power tile improvements (`geothermal_plant`, `solar_farm`,
//! `wind_farm`, `offshore_wind_farm`) AND Feudalism / Replaceable Parts Farm
//! triangle adjacency across all strategies and cities.
//!
//! **Why (general Civ VI tournament mastery + codebase audit).**
//! 1. **Clean Power improvements (`builders.rs:140-310`)**: `improvement_value_with_parts`
//!    never inspects `spec.effects["power"]`. Geothermal Plants (+4 Power),
//!    Solar Farms (+2 Power), Wind Farms (+2 Power), and Offshore Wind Farms
//!    (+2 Power) score purely on their minor base yields (and 0.0 in rings 4–5,
//!    even though Civ VI `Game::city_renewable_power` counts power improvements
//!    on *every* unpillaged tile owned by the city, worked or unworked!). As a
//!    result, Builders skip clean power tiles even while cities sit unpowered
//!    (losing +5 Science from Research Labs, +3/+5 Production from Factories,
//!    +4 Culture from Broadcast Centers, or 5 Power/Laser Station) or burn
//!    fossil fuels causing CO2 Diplomatic Favor penalties.
//! 2. **Feudalism / Replaceable Parts Farm triangles (`tile_yields.rs:580`,
//!    `worked_production.rs:191`)**: Feudalism (`farm_pair_adjacency_food`) pays
//!    +1 Food per 2 adjacent Farms (completing a 3-Farm triangle yields +3 Food/t
//!    marginal gain from one Builder charge!), and Replaceable Parts
//!    (`farm_adjacency_food`) pays +1 Food per adjacent Farm on both the new tile
//!    and every adjacent owned Farm (`2 * partners` Food/t). Stock `builders.rs`
//!    scores a Farm on its flat printed 1.0 Food everywhere except inside
//!    `worked_production.rs`'s narrow Pop 10..14 Science University/Lab window.
//!
//! **What the gene does (100% general Civ VI Builder valuation).**
//! - Hooks via `sweden_builds_open_air_museums.rs::open_air_museum_value` (zero
//!   touch to `builders.rs`).
//! - **Clean Power**: credits `spec.effects["power"]` capped by the owning
//!   city's unmet clean Power demand (including a 5-Power floor once Rocketry +
//!   a Spaceport are standing), paying `11.0/Power` while unpowered and
//!   `5.0/Power` when displacing fossil fuel (capped at `26.0`, strictly below
//!   strategic deposits at `30.0`), including unworked Ring 4–5 tiles.
//! - **Farm Triangles**: on workable tiles (`<= CITY_WORK_RANGE`), credits exact
//!   Feudalism / Replaceable Parts marginal Food (`self_gain + neighbor_gain`),
//!   scaled by city Housing headroom (`1.0` when headroom `>= 1.5`, `0.55` near
//!   cap, `0.20` over cap), while skipping cities already credited by
//!   `worked_production.rs`'s Science Pop-15 growth premium so there is zero
//!   double-counting.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::{City, Game, CITY_WORK_RANGE};
use crate::hex::Pos;
use crate::rules::Yields;

/// Value per useful Power point when the owning city is currently unpowered.
const UNPOWERED_CLEAN_POWER_RATE: f64 = 11.0;
/// Value per useful Power point when displacing fossil fuel or preparing a
/// Spaceport city for Terrestrial Laser Stations.
const DISPLACE_CLEAN_POWER_RATE: f64 = 5.0;
/// Ceiling for the clean-power Builder bonus (strictly below strategic deposit
/// `+30.0` so Oil/Aluminum/Uranium deposits always outrank Solar/Wind Farms).
const CLEAN_POWER_BUILDER_CAP: f64 = 26.0;

/// Local clean/renewable Power already generated in `city`.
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

/// Exact marginal Food added to `pid`'s empire by placing a Farm at `pos` under
/// Feudalism (`farm_pair_adjacency_food`) or Replaceable Parts
/// (`farm_adjacency_food`): both the adjacency on `pos` itself and the lift on
/// adjacent owned Farms.
fn marginal_farm_adjacency_food(g: &Game, pid: usize, pos: Pos) -> f64 {
    let mechanized = g.tree_effect(pid, crate::name!("farm_adjacency_food"));
    let pair = if mechanized > 0.0 {
        0.0
    } else {
        g.tree_effect(pid, crate::name!("farm_pair_adjacency_food"))
    };
    if mechanized <= 0.0 && pair <= 0.0 {
        return 0.0;
    }
    let farm_name = crate::name!("farm");
    let is_farm = |p: Pos| {
        g.map
            .get(p)
            .is_some_and(|t| t.improvement == Some(farm_name) && !t.pillaged)
    };
    let mut adj_farms = 0usize;
    let mut neighbor_gain = 0.0;
    for nbr in g.nbrs(pos) {
        if !is_farm(nbr) {
            continue;
        }
        adj_farms += 1;
        let nbr_owned = g
            .map
            .get(nbr)
            .and_then(|t| t.owner_city)
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|c| c.owner == pid);
        if !nbr_owned {
            continue;
        }
        if mechanized > 0.0 {
            neighbor_gain += mechanized;
        } else {
            let before = g
                .nbrs(nbr)
                .into_iter()
                .filter(|&nn| nn != pos && is_farm(nn))
                .count();
            if (before + 1) % 2 == 0 {
                neighbor_gain += pair;
            }
        }
    }
    let self_gain = if mechanized > 0.0 {
        adj_farms as f64 * mechanized
    } else {
        (adj_farms / 2) as f64 * pair
    };
    self_gain + neighbor_gain
}

impl AdvancedAi {
    /// Whether `worked_production.rs::science_pop15_growth_premium_with_ctx`
    /// already prices Farm adjacency Food for `city`.
    fn already_priced_by_science_pop15(&self, g: &Game, city: &City) -> bool {
        if !self.builders_improve_the_worked_for_production
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || city.pop < 10
            || f64::from(city.pop) >= g.rules.abilities.requires_city_has_high_population
            || !g.city_has_district_family(city, crate::name!("campus"))
            || g.city_amenity_surplus(city) < 0
        {
            return false;
        }
        city.buildings.iter().any(|b| {
            !city.pillaged_buildings.contains(b)
                && (g.building_is_family(*b, crate::name!("university"))
                    || g.building_is_family(*b, crate::name!("research_lab")))
        })
    }

    /// Builder improvement valuation bonus for clean renewable Power
    /// improvements (`geothermal_plant`, `solar_farm`, `wind_farm`,
    /// `offshore_wind_farm`) and Feudalism / Replaceable Parts Farm triangles.
    /// Exact `0.0` when `builders-price-clean-power-and-farm-triangles` is off.
    pub(super) fn clean_power_and_farm_triangle_value(
        &self,
        g: &Game,
        actor: usize,
        pos: Pos,
        improvement: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.builders_price_clean_power_and_farm_triangles
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        let Some(city) = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .filter(|c| c.owner == actor)
        else {
            return 0.0;
        };
        let Some(spec) = g.rules.improvements.get(improvement) else {
            return 0.0;
        };
        let mut bonus = 0.0;

        // 1. Clean renewable Power improvements (count on every owned tile,
        //    even unworked Ring 4–5 plots!).
        let power = spec.effects.get("power").copied().unwrap_or(0.0);
        if power > 0.0 {
            let demand = g.city_power_demand(city);
            let has_spaceport = g.players[actor].techs.contains(&crate::name!("rocketry"))
                && city
                    .districts
                    .keys()
                    .any(|d| g.district_family(*d) == crate::name!("spaceport"));
            let effective_demand = demand.max(if has_spaceport { 5.0 } else { 0.0 });
            let existing_clean = city_local_renewable_power(g, actor, city);
            let unmet_clean = (effective_demand - existing_clean).max(0.0);
            if unmet_clean > 0.0 {
                let useful = power.min(unmet_clean);
                let rate = if demand > 0.0 && !g.city_is_powered(city) {
                    UNPOWERED_CLEAN_POWER_RATE
                } else {
                    DISPLACE_CLEAN_POWER_RATE
                };
                bonus += (useful * rate).min(CLEAN_POWER_BUILDER_CAP);
            }
        }

        // 2. Feudalism / Replaceable Parts Farm triangle adjacency on workable
        //    tiles (skipping Pop 10..14 Science Uni/Lab cities already credited
        //    by `worked_production.rs`).
        if improvement == "farm"
            && g.wdist_capped(city.pos, pos, CITY_WORK_RANGE) <= CITY_WORK_RANGE
            && !self.already_priced_by_science_pop15(g, city)
        {
            let marginal_food = marginal_farm_adjacency_food(g, actor, pos);
            if marginal_food > 0.0 {
                let headroom = g.city_housing(city) - f64::from(city.pop);
                let housing_scale = if headroom >= 1.5 {
                    1.0
                } else if headroom >= 0.0 {
                    0.55
                } else {
                    0.20
                };
                bonus += self.yield_value(
                    Yields {
                        food: marginal_food,
                        ..Yields::default()
                    },
                    strategy,
                ) * housing_scale;
            }
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builder_test_board() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 32, 20, 95_201, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.cities.get_mut(&cap).unwrap().pop = 4;
        g.board_written();
        (g, cap, center)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().builders_price_clean_power_and_farm_triangles);
        assert!(!AdvancedAi::legacy().builders_price_clean_power_and_farm_triangles);
        let mut ai = AdvancedAi::new();
        ai.enable_builders_price_clean_power_and_farm_triangles();
        assert!(ai.builders_price_clean_power_and_farm_triangles);
        ai.disable_builders_price_clean_power_and_farm_triangles();
        assert!(!ai.builders_price_clean_power_and_farm_triangles);
    }

    #[test]
    fn solar_farm_earns_clean_power_bonus_when_city_is_unpowered() {
        let (mut g, cap, center) = builder_test_board();
        crate::game::install_test_district(&mut g, cap, "campus");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("research_lab"));
        let site = g
            .nbrs(center)
            .into_iter()
            .next()
            .expect("city center has a neighbor");
        g.map.tiles.get_mut(&site).unwrap().owner_city = Some(cap);
        if !g.cities[&cap].owned_tiles.contains(&site) {
            g.cities.get_mut(&cap).unwrap().owned_tiles.push(site);
        }
        g.board_written();

        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_builders_price_clean_power_and_farm_triangles();
        let appeal = std::cell::OnceCell::new();
        let off_val = off.improvement_value_with_appeal(
            &g,
            0,
            site,
            "solar_farm",
            GrandStrategy::Culture,
            &appeal,
        );
        let on_val = on.improvement_value_with_appeal(
            &g,
            0,
            site,
            "solar_farm",
            GrandStrategy::Culture,
            &appeal,
        );
        assert!(
            on_val > off_val + 18.0,
            "Solar Farm (+2 Power) should earn clean-power Builder bonus when city is unpowered: off={off_val:.1}, on={on_val:.1}"
        );
    }

    #[test]
    fn feudalism_farm_triangle_completion_outvalues_isolated_farm() {
        let (mut g, cap, center) = builder_test_board();
        g.players[0].civics.insert(crate::name!("feudalism"));
        let ring: Vec<Pos> = g.nbrs(center).into_iter().collect();
        let farm_a = ring[0];
        let a_nbrs: Vec<Pos> = g.nbrs(farm_a).into_iter().collect();
        let farm_b = ring
            .iter()
            .copied()
            .find(|&p| p != farm_a && a_nbrs.contains(&p))
            .expect("ring contains a neighbor adjacent to farm_a");
        let b_nbrs: Vec<Pos> = g.nbrs(farm_b).into_iter().collect();
        let isolated = ring
            .iter()
            .copied()
            .find(|&p| p != farm_a && p != farm_b && !a_nbrs.contains(&p) && !b_nbrs.contains(&p))
            .expect("ring contains a tile not adjacent to either farm");
        for pos in [farm_a, farm_b, isolated] {
            g.map.tiles.get_mut(&pos).unwrap().owner_city = Some(cap);
            if !g.cities[&cap].owned_tiles.contains(&pos) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
            }
        }
        g.map.tiles.get_mut(&farm_a).unwrap().improvement = Some(crate::name!("farm"));
        g.map.tiles.get_mut(&farm_b).unwrap().improvement = Some(crate::name!("farm"));
        let common = a_nbrs
            .into_iter()
            .find(|&p| p != center && b_nbrs.contains(&p))
            .expect("adjacent hex pair shares a second common neighbor");
        g.map.tiles.get_mut(&common).unwrap().owner_city = Some(cap);
        if !g.cities[&cap].owned_tiles.contains(&common) {
            g.cities.get_mut(&cap).unwrap().owned_tiles.push(common);
        }
        g.board_written();

        let off = AdvancedAi::targeting(VictoryTarget::Domination);
        let mut on = AdvancedAi::targeting(VictoryTarget::Domination);
        on.enable_builders_price_clean_power_and_farm_triangles();
        let appeal = std::cell::OnceCell::new();
        let off_tri = off.improvement_value_with_appeal(
            &g,
            0,
            common,
            "farm",
            GrandStrategy::Conquest,
            &appeal,
        );
        let on_tri = on.improvement_value_with_appeal(
            &g,
            0,
            common,
            "farm",
            GrandStrategy::Conquest,
            &appeal,
        );
        let on_iso = on.improvement_value_with_appeal(
            &g,
            0,
            isolated,
            "farm",
            GrandStrategy::Conquest,
            &appeal,
        );
        assert!(
            on_tri > off_tri + 2.0,
            "Feudalism 3-Farm triangle (+3 marginal Food) must lift Builder score: off={off_tri:.1}, on={on_tri:.1}"
        );
        assert!(
            on_tri > on_iso + 2.0,
            "Triangle-completing Farm must outrank isolated Farm: tri={on_tri:.1}, iso={on_iso:.1}"
        );
    }
}
