//! `gold-buys-the-missing-resource-tile`: buy an unowned border plot holding a
//! missing revealed Strategic Resource or a missing first-copy Luxury Resource
//! before waiting decades for Culture border expansion.
//!
//! **Why.** `gold-buys-the-production-tile` stops at turn 150, requires at
//! least 2 Production and 1 Food, and stands down during major wars — so it
//! never buys revealed Coal/Oil/Aluminum/Uranium deposits after turn 150,
//! never buys flat/Desert/Tundra Iron, Horses, or Niter, and never buys
//! 0–1 Production first-copy Luxuries (Plantation/Camp/Fishing Boats) worth
//! +4 empire-wide Amenities across 4 cities. Meanwhile `siege_resource_purchase`
//! runs only for `Domination`. Across 300 paired `rhai-5-live-whole` games,
//! CIVVIS Amenities collapsed to `-5.13` at t150 vs RHAI's `+8.11`, and units
//! stalled on missing strategic resources.
//!
//! **The rule.** While armed on a planning seat (`self.plays_planning_rules()`),
//! with no threatened city and outside the attacked-city cooldown:
//! 1. **Missing Strategic Resource** (all turns, including major wars with an
//!    extra wartime Gold buffer): buys an unowned, non-flooded border plot with
//!    a tech-revealed Strategic Resource when the empire owns zero tiles of
//!    that resource, has zero strategic income of it, and already knows the
//!    tech/civic to improve it.
//! 2. **Missing First-Copy Luxury** (at peace with majors, when `amenity_balance <= 0`
//!    or the empire holds 2+ cities): buys an unowned, non-flooded border plot
//!    with a Luxury Resource when the empire owns zero tiles of it, has zero
//!    active access (`resource_access_count <= 0`), and already knows the
//!    tech/civic to improve it.
//!
//! Respects all Gold reserves (`purchase_upkeep_floor`, watched-capital
//! defender reserve, opening Builder reserve, plus a wartime cushion when at
//! war with a major). Fog/tech-honest (`g.resource_visible_to`). Exact no-op
//! when off, on `AdvancedAi::legacy()`, or on frozen rival chairs.

use super::*;
use std::collections::BTreeSet;

/// A city attacked within this many turns is skipped for tile buyouts.
const RESOURCE_TILE_ATTACK_MEMORY: u32 = 4;

/// Extra wartime cash floor kept when buying a missing Strategic Resource
/// plot during a major war (mirrors `siege_resource_purchase`).
const WARTIME_RESOURCE_TILE_FLOOR: f64 = 40.0;
const WARTIME_RESOURCE_TILE_DEFICIT_TURNS: f64 = 6.0;

/// Ranking key: (priority, total_yield_x100, -cost_x100, inverse_city, pos).
type ResourceCandidate = (u8, i64, i64, u32, Pos);

/// Whether `pid` already knows a Builder-buildable improvement matching
/// `tile`'s land/water layer that connects `resource`.
fn resource_tile_improvable_now(
    g: &Game,
    pid: usize,
    tile: &crate::world::Tile,
    resource: Name,
) -> bool {
    let player = &g.players[pid];
    let water = g.rules.is_water(tile);
    let primary = g.rules.resources[resource].improvement.as_str();
    g.rules.improvements.iter().any(|(&imp, spec)| {
        spec.builder_buildable
            && spec.water == water
            && (spec.resources.contains(&resource) || imp.as_str() == primary)
            && spec.tech.as_ref().is_none_or(|t| player.techs.contains(t))
            && spec
                .civic
                .as_ref()
                .is_none_or(|c| player.civics.contains(c))
    })
}

impl AdvancedAi {
    /// See the module. True when a missing Strategic or first-copy Luxury
    /// border plot was bought. Exact no-op when off, on `AdvancedAi::legacy()`,
    /// or on frozen rival chairs.
    pub(in crate::ai::advanced) fn missing_resource_tile_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cost, city, pos, resource)) = self.missing_resource_tile_choice(g, pid, plan)
        else {
            return false;
        };
        let before = g.players[pid].gold;
        if g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_err() {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let class = g.rules.resources[resource].class.as_str();
            think!(self.journal(), Economy, Decision,
                "{} buys the missing {} {} tile at {:?}",
                g.cities[&city].name, class, plain(resource.as_str()), pos;
                "gold-buys-the-missing-resource-tile: {:.0} Gold; {:.0} Gold left",
                before - g.players[pid].gold, g.players[pid].gold);
        }
        true
    }

    /// Best affordable missing Strategic or first-copy Luxury border plot.
    pub(in crate::ai::advanced) fn missing_resource_tile_choice(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(f64, u32, Pos, Name)> {
        if !self.gold_buys_the_missing_resource_tile
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let wart_floor = if at_major_war {
            WARTIME_RESOURCE_TILE_FLOOR
                + WARTIME_RESOURCE_TILE_DEFICIT_TURNS * (-g.players[pid].gold_per_turn).max(0.0)
        } else {
            0.0
        };
        let reserve = self.purchase_upkeep_floor(g, pid, 0.0).max(wart_floor)
            + self.watched_capital_defender_reserve(g, pid).max(0.0)
            + self.opening_builder_reserve(g, pid, plan);
        let budget = g.players[pid].gold - reserve;
        if budget <= 0.0 || g.least_plot_price(pid) > budget + 1e-9 {
            return None;
        }
        let city_ids = g.player_city_ids(pid);
        if city_ids.is_empty() {
            return None;
        }
        let mut owned_resources: BTreeSet<Name> = BTreeSet::new();
        for &cid in &city_ids {
            for &pos in &g.cities[&cid].owned_tiles {
                if let Some(tile) = g.map.get(pos) {
                    if !tile.flooded {
                        if let Some(resource) = tile.resource {
                            owned_resources.insert(resource);
                        }
                    }
                }
            }
        }
        let amenity_balance = if at_major_war {
            0
        } else {
            g.amenity_balance(pid)
        };
        let wants_luxury = !at_major_war && (amenity_balance <= 0 || city_ids.len() >= 2);
        let urgent_luxury = !at_major_war && amenity_balance < 0;

        let mut best: Option<(ResourceCandidate, f64, Name)> = None;
        for &cid in &city_ids {
            let city = &g.cities[&cid];
            if city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= RESOURCE_TILE_ATTACK_MEMORY
            {
                continue;
            }
            for pos in g.wdisk(city.pos, 3) {
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if cost > budget + 1e-9 {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.flooded {
                    continue;
                }
                let Some(resource) = tile.resource else {
                    continue;
                };
                if owned_resources.contains(&resource)
                    || !g.resource_visible_to(pid, resource.as_str())
                {
                    continue;
                }
                let class = g.rules.resources[resource].class.as_str();
                let priority = match class {
                    "strategic" => {
                        if g.strategic_resource_rate(pid, resource.as_str()) > 0.0
                            || !resource_tile_improvable_now(g, pid, tile, resource)
                        {
                            continue;
                        }
                        2u8
                    }
                    "luxury" => {
                        if !wants_luxury
                            || g.resource_access_count(pid, resource.as_str()) > 0
                            || !resource_tile_improvable_now(g, pid, tile, resource)
                        {
                            continue;
                        }
                        if urgent_luxury {
                            2u8
                        } else {
                            1u8
                        }
                    }
                    _ => continue,
                };
                let yields = g.modeled_tile_yields(pos);
                let yield_sum = ((yields.production + yields.food) * 100.0).round() as i64;
                let key: ResourceCandidate = (
                    priority,
                    yield_sum,
                    -((cost * 100.0).round() as i64),
                    u32::MAX - cid,
                    pos,
                );
                if best.as_ref().is_none_or(|(old, _, _)| key > *old) {
                    best = Some((key, cost, resource));
                }
            }
        }
        best.map(|((_, _, _, inverse_city, pos), cost, resource)| {
            (cost, u32::MAX - inverse_city, pos, resource)
        })
    }
}

#[cfg(test)]
#[path = "gold_buys_the_missing_resource_tile/tests.rs"]
mod tests;
