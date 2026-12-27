//! Opt-in gene `production-first-prices-shipyards-traders-and-regions`: fix
//! four high-value missing yield calculations inside `production-first`'s
//! payback engine (`production_first/returns.rs`):
//! 1. **Open-slot Traders (`Item::Unit { unit: "trader" }`):** previously
//!    returned `None` even though `district_gain` priced `ROUTE = 4.0`
//!    Production/turn and billed `trader()` on Hubs/Harbors. Now priced at
//!    `ROUTE` whenever an empire trade route slot is open (usually 8-14 turn
//!    payback, the fastest investment in Civ VI).
//! 2. **Shipyards (`production_equal_harbor_adjacency` +
//!    `unimproved_coast_production`):** previously priced at only 1 Food
//!    (`0.5` -> 580-turn payback, never built!). Now credits the Harbor's exact
//!    Gold adjacency as Production plus `+1` Production per worked unimproved
//!    coastal tile.
//! 3. **Lighthouses & Seaports (`coast_tile_food` / `coast_tile_gold`):**
//!    credits `+1` Food per worked coastal tile for Lighthouses and `+2` Gold
//!    per worked coastal tile for Seaports, and stops double-counting `ROUTE`
//!    when a city already owns the paired Market or Lighthouse.
//! 4. **Regional Amenity & Electronics Factory buildings (`zoo`, `stadium`,
//!    `aquarium`, `aquatics_center`, `thermal_bath`, `electronics_factory`):**
//!    sums `cheer` across all unsupplied cities within `spec.regional_range`
//!    (just like `factory` sums regional Production) and credits Electronics
//!    Factory's regional Culture once Electricity is known.
//!
//! Off by default (`production_first_prices_shipyards_traders_and_regions = false`)
//! and gated on `self.plays_planning_rules()` for exact frozen/legacy parity.

use super::*;
use crate::game::City;

/// Harbor district tile of `city`, if present.
pub(super) fn city_harbor(g: &Game, city: &City) -> Option<(Name, Pos)> {
    city.districts
        .iter()
        .find(|(name, _)| g.district_family(**name) == "harbor")
        .map(|(name, pos)| (*name, *pos))
}

/// Count `(all_worked_coast, unimproved_worked_coast)` tiles in `cid`.
pub(super) fn worked_coast_counts(g: &Game, cid: u32) -> (f64, f64) {
    let mut coast = 0.0;
    let mut unimproved = 0.0;
    for pos in &g.city_citizen_plan(cid).worked_tiles {
        let Some(tile) = g.map.get(*pos) else {
            continue;
        };
        if tile.terrain == "coast" {
            coast += 1.0;
            if tile.improvement.is_none() && tile.district.is_none() && tile.wonder.is_none() {
                unimproved += 1.0;
            }
        }
    }
    (coast, unimproved)
}

/// Whether `pid` has an open trade route slot not already covered by active
/// routes, idle Traders afield, or Traders queued in other cities.
pub(super) fn has_open_trade_route_slot(g: &Game, pid: usize, exclude_city: u32) -> bool {
    let cap = g.trade_capacity(pid);
    if cap <= 0 {
        return false;
    }
    let active = g
        .routes
        .iter()
        .filter(|r| r.owner == pid && r.ends > g.turn)
        .count() as i64;
    let idle = g
        .player_unit_ids(pid)
        .into_iter()
        .filter(|uid| g.units[uid].kind == "trader")
        .count() as i64;
    let queued = g
        .player_city_ids(pid)
        .into_iter()
        .filter(|cid| *cid != exclude_city)
        .filter(|cid| {
            matches!(
                g.cities[cid].queue.first(),
                Some(Item::Unit { unit }) if *unit == "trader"
            )
        })
        .count() as i64;
    active + idle + queued < cap
}

/// Whether `city` already holds a building in the given family (`market` or
/// `lighthouse`), so the paired building does not double-count a trade slot.
pub(super) fn city_has_building_family(g: &Game, city: &City, family: &str) -> bool {
    city.buildings.iter().any(|b| {
        g.rules
            .buildings
            .get(b)
            .is_some_and(|spec| spec.replaces.unwrap_or(*b) == family)
    })
}

/// Extra yields (`Yields`) contributed by Harbor/coastal building effects
/// (`shipyard`, `lighthouse`, `seaport`) in `cid`.
pub(super) fn coastal_building_extra_yields(
    g: &Game,
    cid: u32,
    spec: &crate::rules::BuildingSpec,
) -> Yields {
    let city = &g.cities[&cid];
    let mut extra = Yields::default();
    if spec
        .effects
        .contains_key("production_equal_harbor_adjacency")
    {
        if let Some((harbor_name, harbor_pos)) = city_harbor(g, city) {
            extra.production += g.district_yields(harbor_name, harbor_pos).gold.max(0.0);
        }
    }
    let need_coast = spec.effects.contains_key("unimproved_coast_production")
        || spec.effects.contains_key("coast_tile_food")
        || spec.effects.contains_key("coast_tile_gold");
    if need_coast {
        let (coast, unimproved_coast) = worked_coast_counts(g, cid);
        if let Some(&rate) = spec.effects.get("unimproved_coast_production") {
            extra.production += rate * unimproved_coast;
        }
        if let Some(&rate) = spec.effects.get("coast_tile_food") {
            extra.food += rate * coast;
        }
        if let Some(&rate) = spec.effects.get("coast_tile_gold") {
            extra.gold += rate * coast;
        }
    }
    extra
}

/// District position for a regional amenity building (`entertainment_complex`
/// or `water_park`) in `city`.
pub(super) fn building_district_pos(
    g: &Game,
    city: &City,
    spec: &crate::rules::BuildingSpec,
) -> Pos {
    spec.district
        .and_then(|want| {
            city.districts
                .iter()
                .find(|(d, _)| g.district_family(**d) == want.as_str())
                .map(|(_, pos)| *pos)
        })
        .unwrap_or(city.pos)
}

#[cfg(test)]
mod tests;
