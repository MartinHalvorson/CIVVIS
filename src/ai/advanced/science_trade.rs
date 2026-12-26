//! Route production pays extra when it brings a real launch forward.
//! See docs/eval/2026-09-14-science-trade-production.md for strategy sources,
//! the bounded timing estimate, and evaluation limits.

use super::AdvancedAi;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::game::{Game, Item};
use crate::rules::Yields;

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

    /// An empire-wide Science weight cannot distinguish production in a
    /// launch city from production elsewhere. Price the marginal turns saved
    /// at this route's origin: see [`Self::route_turns_saved_premium`].
    pub(super) fn trade_production_to_launch_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        yields: Yields,
    ) -> f64 {
        if !self.trade_production_to_launch || !g.victory_conditions.science {
            return 0.0;
        }
        let Some(city) = origin else {
            return 0.0;
        };
        let Some(item) = Self::city_building_spaceport_or_launch(g, pid, city) else {
            return 0.0;
        };
        // Building the Spaceport itself has no space-project multiplier yet, so
        // allow a wider standard horizon than an individual launch project.
        let base_horizon = match item {
            Item::District { .. } => 60.0,
            _ => 30.0,
        };
        self.route_turns_saved_premium(g, pid, city, &item, yields, base_horizon)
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
        // A live project's quoted duration includes modifiers the native
        // model may not reproduce. Anchor there when available, and estimate
        // the new duration from the proportional change in origin production.
        let (without_route, with_route) = if let Some(turns) = g
            .host_production_turns(city.id, item)
            .filter(|turns| turns.is_finite() && *turns > 0.0)
        {
            (
                turns.ceil(),
                (turns * production / (production + yields.production)).ceil(),
            )
        } else {
            (
                (remaining / (production * multiplier)).ceil(),
                (remaining / ((production + yields.production) * multiplier)).ceil(),
            )
        };
        if with_route > horizon {
            return 0.0;
        }
        let without_route = without_route.min(horizon);
        // The same completion turn earns nothing. The cap sits above the +45
        // alliance route bonus so a high-Production domestic route that shaves
        // 6+ turns off a Spaceport or launch project actually wins.
        ((without_route - with_route).max(0.0) / g.game_speed.scale(1.0) * 4.0).min(64.0)
    }

    /// Native origin relocation for an idle Science Trader standing outside an
    /// active Spaceport/launch city. Positive host route options from the
    /// Spaceport city are the authority; the bridge emits `TELEPORT_TO_CITY`
    /// only when a launch-accelerating route strictly beats the current city's
    /// proposed route.
    pub fn native_science_trade_origin(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        proposed_destination: u32,
    ) -> Option<u32> {
        if !self.trade_production_to_launch
            || self.lane_lost
            || !g.victory_conditions.science
            || self.active_victory_target(g) != Some(super::VictoryTarget::Science)
            || g.host_unit_facts.get(&uid)?.civ6_id.is_none()
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.kind != "trader" {
            return None;
        }
        let current = g.city_at(unit.pos)?;
        if g.cities[&current].owner != pid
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
            super::GrandStrategy::Science,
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
                    super::GrandStrategy::Science,
                );
                (value.is_finite() && value > current_value + 1e-6).then_some((value, origin))
            })
            .max_by(|a, b| a.0.chip_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, origin)| origin)
    }
}

#[cfg(test)]
mod tests;
