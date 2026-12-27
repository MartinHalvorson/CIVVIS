//! Opt-in gene `production-first-prices-housing-and-dams`: upgrades the
//! `production-first` opening economy (`production_first.rs`, `returns.rs`,
//! `crews.rs`) to price Dams, Aqueduct Industrial-Zone adjacency and dry-city
//! Housing, coastal Lighthouse Housing, Water Mill cereal Food, housing-tight
//! Builder improvements and Mine/Quarry IZ adjacency, and adaptive
//! housing-aware citizen emphasis.
//!
//! **Why this matters.**
//! `production-first` drives every non-Diplomacy live seat from turn 1 to
//! turn 120 (Online), yet currently:
//! 1. `district_gain` returns `None` for `dam` (`+3 Housing`, `+1 Amenity`,
//!    `+2` Industrial Zone adjacency) and omits Aqueduct's `+2` IZ adjacency
//!    and dry-city `+4` Housing.
//! 2. `building_gain` ignores `lighthouse`'s extra `+2` coastal City Center
//!    Housing and `water_mill`'s `+1 Food` per Wheat/Rice/Maize tile.
//! 3. `crews::jobs` prices `+0.5 Housing` improvements at a flat `0.25` even
//!    in Housing-capped cities (`headroom < 2.0`) and omits Mine/Quarry
//!    Industrial Zone adjacency.
//! 4. `production_first_citizens` stamps a flat `0.4` Production lean on tiny
//!    pop 1–3 cities with abundant Housing (slowing early growth) and drops to
//!    `0.0` at turn 120 even in Housing-capped cities wasting 50–75% of Food.
//!
//! Off by default (`production_first_prices_housing_and_dams = false`) and
//! gated on `self.plays_planning_rules()` for exact legacy/frozen parity.

use super::*;

/// Production emphasis in housing-capped cities (`headroom <= 1.0`), where
/// extra Food suffers a 50–75% growth penalty.
pub(super) const CAPPED_CITIZENS_LEAN: f64 = 0.7;

/// Housing headroom at or below which a city shifts citizens strongly onto
/// Production rather than wasting penalized Food.
pub(super) const CAPPED_HEADROOM_THRESHOLD: f64 = 1.0;

/// Maximum population for releasing the early Production lean when Housing is
/// abundant so newly founded cities rapidly reach pop 4.
pub(super) const SMALL_GROWING_MAX_POP: i32 = 3;

/// Housing headroom required for a small city to release the early Production
/// lean and grow freely.
pub(super) const SMALL_GROWING_MIN_HEADROOM: f64 = 2.0;

impl AdvancedAi {
    /// Whether `production-first-prices-housing-and-dams` is active for this
    /// seat (opt-in gene on AND planning seat).
    pub(super) fn production_first_housing_and_dams_on(&self) -> bool {
        self.production_first_prices_housing_and_dams && self.plays_planning_rules()
    }
}

/// Effective multiplier on an Industrial Zone's adjacency Production for `pid`
/// in city `iz_cid` (`2x` with Craftsmen / Five-Year Plan, plus `2x` if a Coal
/// Power Plant stands in `iz_cid`).
pub(super) fn iz_adjacency_multiplier(g: &Game, pid: usize, iz_cid: u32) -> f64 {
    let card_mult = if g.has_policy(pid, "craftsmen") || g.has_policy(pid, "five_year_plan") {
        2.0
    } else {
        1.0
    };
    let coal_mult = if g
        .cities
        .get(&iz_cid)
        .is_some_and(|c| c.buildings.contains(&crate::name!("coal_power_plant")))
    {
        2.0
    } else {
        1.0
    };
    card_mult * coal_mult
}

/// Total permanent Production/turn gained by all adjacent own standing or
/// queued Industrial Zones when `raw_adj` adjacency is added at `pos`.
pub(super) fn adjacent_iz_production_gain(g: &Game, pid: usize, pos: Pos, raw_adj: f64) -> f64 {
    if raw_adj <= 0.0 {
        return 0.0;
    }
    let mut gain = 0.0;
    for nbr in g.nbrs(pos) {
        let Some(tile) = g.map.get(nbr) else {
            continue;
        };
        let Some(owner_cid) = tile.owner_city else {
            continue;
        };
        let Some(city) = g.cities.get(&owner_cid) else {
            continue;
        };
        if city.owner != pid {
            continue;
        }
        let has_iz_here = tile
            .district
            .is_some_and(|d| g.district_family(d) == "industrial_zone")
            || tile
                .district_foundation
                .as_ref()
                .is_some_and(|f| g.district_family(f.district) == "industrial_zone")
            || city.queue.iter().any(|item| {
                matches!(item, Item::District { district, pos: p }
                    if *p == nbr && g.district_family(*district) == "industrial_zone")
            });
        if has_iz_here {
            gain += raw_adj * iz_adjacency_multiplier(g, pid, owner_cid);
        }
    }
    gain
}

/// Whether `city` sits adjacent to a Coast tile (qualifying for Lighthouse's
/// `+2` `coastal_city_housing`).
pub(super) fn city_center_is_coastal(g: &Game, city: &crate::game::City) -> bool {
    g.nbrs(city.pos)
        .into_iter()
        .any(|nbr| g.map.get(nbr).is_some_and(|t| t.terrain == "coast"))
}

/// Whether `city`'s City Center has fresh water (river or adjacent fresh-water
/// source such as Lake/Oasis/Mountain-like fresh source).
pub(super) fn city_center_has_fresh_water(g: &Game, city: &crate::game::City) -> bool {
    let center_river = g.map.get(city.pos).is_some_and(|t| t.riverside);
    center_river
        || g.nbrs(city.pos).into_iter().any(|nbr| {
            g.map
                .get(nbr)
                .is_some_and(|t| g.rules.is_fresh_water_source(t))
        })
}

/// Count cereal bonus resources (`wheat`, `rice`, `maize`) owned by `city`
/// within workable range (`<= 3` tiles) that receive Water Mill's `+1 Food`.
pub(super) fn city_cereal_resource_count(g: &Game, city: &crate::game::City) -> usize {
    city.owned_tiles
        .iter()
        .filter(|pos| g.wdist(city.pos, **pos) <= crate::game::CITY_WORK_RANGE)
        .filter(|pos| {
            g.map
                .get(**pos)
                .and_then(|t| t.resource)
                .is_some_and(|res| matches!(res.as_str(), "wheat" | "rice" | "maize"))
        })
        .count()
}

#[cfg(test)]
mod tests;
