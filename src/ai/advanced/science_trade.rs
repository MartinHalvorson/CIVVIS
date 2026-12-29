//! Route production pays extra when it brings a real launch or key Wonder forward.
//! See docs/eval/2026-09-14-science-trade-production.md for strategy sources,
//! the bounded timing estimate, and evaluation limits.

use super::{AdvancedAi, GrandStrategy};
use crate::game::{Game, Item};
use crate::rules::Yields;

/// High-impact empire Wonders worth pulling an idle Trader into their city
/// when its Production shaves turns off completion.
const KEY_TRADER_WONDERS: [&str; 16] = [
    "kilwa_kisiwani",
    "ruhr_valley",
    "mausoleum_at_halicarnassus",
    "oxford_university",
    "forbidden_city",
    "big_ben",
    "colosseum",
    "pyramids",
    "oracle",
    "cristo_redentor",
    "eiffel_tower",
    "bolshoi_theatre",
    "broadway",
    "sydney_opera_house",
    "amundsen_scott_research_station",
    "venetian_arsenal",
];

const KEY_WONDER_HORIZON: f64 = 90.0;

impl AdvancedAi {
    pub fn enable_trade_production_to_launch(&mut self) {
        self.trade_production_to_launch = true;
    }

    pub fn disable_trade_production_to_launch(&mut self) {
        self.trade_production_to_launch = false;
    }

    /// The Spaceport district or Spaceport project currently at the head of
    /// `cid`'s queue, if it is legal to produce right now.
    pub(super) fn city_building_spaceport_or_launch(
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<Item> {
        let city = g.cities.get(&cid)?;
        let item = city.queue.first()?;
        let is_space_item = match item {
            Item::Project { project } => g.rules.projects.get(project).is_some_and(|spec| {
                spec.district
                    .is_some_and(|district| g.district_family(district) == "spaceport")
            }),
            Item::District { district, .. } => g.district_family(*district) == "spaceport",
            _ => false,
        };
        (is_space_item && g.can_produce(pid, city.id, item)).then(|| item.clone())
    }

    /// High-impact non-Diplomatic-points Wonder at the head of `cid`'s queue.
    pub(super) fn city_building_key_wonder(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !self.plays_planning_rules() || self.base.minor || self.base.barb {
            return None;
        }
        let city = g.cities.get(&cid).filter(|city| city.owner == pid)?;
        let item = city.queue.first()?;
        let Item::Wonder { wonder, .. } = item else {
            return None;
        };
        if super::diplo_wonder_claim::diplomatic_points(g, item) > 0.0 {
            return None;
        }
        (KEY_TRADER_WONDERS.contains(&wonder.as_str()) && g.can_produce(pid, cid, item))
            .then(|| item.clone())
    }

    /// An empire-wide Science weight cannot distinguish production in a
    /// launch or Wonder city from production elsewhere. Price the marginal
    /// turns saved at this route's origin: see [`Self::route_turns_saved_premium`].
    pub(super) fn trade_production_to_launch_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        yields: Yields,
    ) -> f64 {
        let Some(city) = origin else {
            return 0.0;
        };
        let modern_major = self.plays_planning_rules() && !self.base.minor && !self.base.barb;
        if g.victory_conditions.science && (self.trade_production_to_launch || modern_major) {
            if let Some(item) = Self::city_building_spaceport_or_launch(g, pid, city) {
                // Building the Spaceport itself has no space-project multiplier yet, so
                // allow a wider standard horizon than an individual launch project.
                let base_horizon = match item {
                    Item::District { .. } => 60.0,
                    _ => 30.0,
                };
                return self.route_turns_saved_premium(g, pid, city, &item, yields, base_horizon);
            }
        }
        if let Some(item) = self.city_building_key_wonder(g, pid, city) {
            return self.route_turns_saved_premium(g, pid, city, &item, yields, KEY_WONDER_HORIZON);
        }
        0.0
    }

    /// Route value for each standard turn a route's Production takes off
    /// `item`, the long build at the head of `cid`, including work already
    /// invested and the local project multiplier. Existing routes are already
    /// in `city_yields`, so successive Traders see diminishing returns. Zero
    /// for a city of another player, one losing Loyalty or under attack, a seat
    /// going broke, or a build that would not land within `base_horizon`
    /// standard turns even with the route.
    pub(super) fn route_turns_saved_premium(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        yields: Yields,
        base_horizon: f64,
    ) -> f64 {
        if yields.production <= 0.0
            || (g.players[pid].gold_per_turn < 0.0 && g.players[pid].gold < 100.0)
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid
            || city.loyalty < 76.0
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return 0.0;
        }
        let production = g.city_yields(city.id).production;
        let multiplier = g.item_prod_mult(pid, city.id, Some(item));
        let remaining = g.item_remaining_cost_for_city(pid, city.id, item);
        if production <= 0.0 || multiplier <= 0.0 || remaining <= 0.0 {
            return 0.0;
        }
        let horizon = g.game_speed.scale(base_horizon).min(if g.max_turns > 0 {
            g.max_turns.saturating_sub(g.turn) as f64
        } else {
            f64::INFINITY
        });
        let is_space_item = matches!(
            item,
            Item::District { district, .. } if g.district_family(*district) == "spaceport"
        ) || matches!(
            item,
            Item::Project { project } if Game::is_space_race_project(project.as_str())
        );
        // A live project's quoted duration includes modifiers the native
        // model may not reproduce. Anchor there when available, and estimate
        // the new duration from the proportional change in origin production.
        let (without_exact, with_exact) = if let Some(turns) = g
            .host_production_turns(city.id, item)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
        {
            (turns, turns * production / (production + yields.production))
        } else {
            (
                remaining / (production * multiplier),
                remaining / ((production + yields.production) * multiplier),
            )
        };
        let (without_route, with_route) = (without_exact.ceil(), with_exact.ceil());
        if with_route > horizon || without_exact <= 1.0 {
            return 0.0;
        }
        let whole_saved = (without_route.min(horizon) - with_route).max(0.0);
        let speed = g.game_speed.scale(1.0);
        if self.plays_planning_rules() && is_space_item {
            let exact_saved = (without_exact.min(horizon) - with_exact).max(0.0);
            let is_repeatable_laser = matches!(
                item,
                Item::Project { project }
                    if matches!(
                        project.as_str(),
                        "lagrange_laser_station" | "terrestrial_laser_station"
                    )
            );
            if is_repeatable_laser {
                // Repeatable Laser stations run back-to-back across the full
                // ~25-turn Trade Route window (which does not halve at Online
                // speed). Scale by `yields.production / production` so the
                // marginal bonus stays monotonic in existing city Production
                // and avoids `.ceil()` dead zones on 3-5 turn projects.
                let chain_turns = 25.0 * (yields.production / production);
                return (chain_turns.max(exact_saved) / speed * 4.0).min(64.0);
            }
            if whole_saved <= 0.0 {
                // Avoid `.ceil()` quantizing a real fractional speedup (e.g.
                // 5.0 -> 4.49 turns) to zero on Spaceports and launch projects.
                return (exact_saved / speed * 4.0).min(48.0);
            }
        }
        // The same completion turn earns nothing on non-Space or frozen paths.
        // The cap sits above the +45 alliance route bonus so a high-Production
        // domestic route that shaves 6+ turns off a Spaceport or launch project
        // actually wins.
        (whole_saved / speed * 4.0).min(64.0)
    }

    /// Whether `cid` is currently building a Spaceport/Space Race launch item
    /// or a high-impact empire Wonder.
    fn city_calls_production_trader(&self, g: &Game, pid: usize, cid: u32) -> bool {
        (g.victory_conditions.science
            && Self::city_building_spaceport_or_launch(g, pid, cid).is_some())
            || self.city_building_key_wonder(g, pid, cid).is_some()
    }

    fn production_city_calls_the_trader(
        &self,
        g: &Game,
        pid: usize,
        current: u32,
        here: f64,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| *cid != current)
            .filter(|cid| {
                let city = &g.cities[cid];
                city.hp >= 200
                    && city.loyalty >= 76.0
                    && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    && self.city_calls_production_trader(g, pid, *cid)
            })
            .filter_map(|cid| {
                let (value, destination) =
                    self.best_trade_route_destination(g, pid, cid, strategy)?;
                let yields = g
                    .observed_route_options
                    .get(&(cid, destination))
                    .copied()
                    .unwrap_or_else(|| g.trade_route_yields_from(pid, cid, destination));
                (self.trade_production_to_launch_premium(g, pid, Some(cid), yields) > 0.0
                    && value.is_finite()
                    && value > here + 1e-6)
                    .then_some((value, cid))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }

    /// Native-board Trader transfer (`Action::TransferTrader`) to a safe city
    /// building a Spaceport, Space Race launch project, or key Wonder when its
    /// best route strictly beats the current origin's best route. Mirrors
    /// `trader_transfers_to_the_wonder` in `statue_city_starts_the_routes.rs`.
    pub(super) fn trader_transfers_to_spaceport_or_wonder(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.host_unit_facts.contains_key(&uid)
            || self.city_calls_production_trader(g, pid, from)
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .find(|cid| *cid != from && self.city_calls_production_trader(g, pid, *cid))?;
        let here = self
            .best_trade_route_destination(g, pid, from, strategy)
            .map_or(f64::NEG_INFINITY, |(value, _)| value);
        self.production_city_calls_the_trader(g, pid, from, here, strategy)
            .filter(|city| g.can_transfer_trader(pid, uid, *city))
    }

    /// Live-host origin relocation for an idle Trader standing outside a safe
    /// Spaceport/launch or key-Wonder city. Positive host route options from
    /// the target city are the authority; the bridge emits `TELEPORT_TO_CITY`
    /// only when an accelerating route strictly beats the current city's
    /// proposed route.
    pub fn native_science_trade_origin(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        proposed_destination: u32,
    ) -> Option<u32> {
        let modern_major = self.plays_planning_rules() && !self.base.minor && !self.base.barb;
        if (!self.trade_production_to_launch && !modern_major)
            || self.lane_lost
            || g.host_unit_facts.get(&uid)?.civ6_id.is_none()
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "trader" {
            return None;
        }
        let current = g.city_at(unit.pos)?;
        if g.cities[&current].owner != pid {
            return None;
        }
        let strategy = self.plan.as_ref().map_or_else(
            || {
                self.active_victory_target(g)
                    .map_or(GrandStrategy::Science, super::VictoryTarget::strategy)
            },
            |plan| plan.strategy,
        );
        if modern_major {
            if self.city_calls_production_trader(g, pid, current) {
                return None;
            }
            let current_target = g.cities.get(&proposed_destination)?;
            let here = self.trade_route_destination_value_from(
                g,
                pid,
                Some(current),
                current_target,
                strategy,
            );
            return self.production_city_calls_the_trader(g, pid, current, here, strategy);
        }
        if !self.trade_production_to_launch
            || !g.victory_conditions.science
            || self.active_victory_target(g) != Some(super::VictoryTarget::Science)
            || Self::city_building_spaceport_or_launch(g, pid, current).is_some()
        {
            return None;
        }
        let current_target = g.cities.get(&proposed_destination)?;
        let current_value = self.trade_route_destination_value_from(
            g,
            pid,
            Some(current),
            current_target,
            GrandStrategy::Science,
        );
        g.observed_route_options
            .iter()
            .filter_map(|(&(origin, destination), &yields)| {
                let city = g.cities.get(&origin)?;
                let target = g.cities.get(&destination)?;
                if origin == current
                    || city.owner != pid
                    || city.hp < 200
                    || city.loyalty < 76.0
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    || Self::city_building_spaceport_or_launch(g, pid, origin).is_none()
                    || !g.can_establish_trade_route(pid, origin, destination)
                {
                    return None;
                }
                if self.trade_production_to_launch_premium(g, pid, Some(origin), yields) <= 0.0 {
                    return None;
                }
                let value = self.trade_route_destination_value_from(
                    g,
                    pid,
                    Some(origin),
                    target,
                    GrandStrategy::Science,
                );
                (value.is_finite() && value > current_value + 1e-6).then_some((value, origin))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, origin)| origin)
    }
}

#[cfg(test)]
mod tests;
