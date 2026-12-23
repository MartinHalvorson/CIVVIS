//! `statue-city-starts-the-routes`: while a city of ours builds a wonder that
//! pays Diplomatic Victory points, idle Traders start their routes from it.
//!
//! **Why.** The Statue of Liberty's four points close the Diplomatic wins, and
//! the city that can build it is seldom a strong one: it needs a Harbor beside
//! its coast tile. In 60 live Deity games (2026-12-04..23) that city made a
//! median 22 Production, fourth of nine, and was on the Statue for 21 turns.
//! A route pays its Production to the city it starts from, 2 to 5 a turn for a
//! domestic one. The seat ran 5 to 6 routes and none of them started there,
//! while about six started elsewhere during the build or the twelve turns
//! before it. `trade-production-to-launch` moves Traders to a Spaceport city
//! this way; nothing did it for the Statue.
//!
//! **Evidence.** 800 paired maps at Deity, every victory open, against the
//! field calibrated to stock Civilization VI (2026-12-23, seeds 905551000 to
//! 905551799): wins 441 to 499 of 800 (+7.2 points, z +6.3), all Diplomatic.
//! The city's Production on the Statue rose from 18 to 23 and the turns spent
//! on it fell from 27 to 22. A trial on 800 other maps with an instant move
//! read +5.8 (z +4.7).
//!
//! **What the gene does**, with the Diplomatic victory on:
//! - A route out of the wonder's city earns the launch premium: four points of
//!   route value for each standard turn it saves, up to 64
//!   ([`AdvancedAi::route_turns_saved_premium`]).
//! - An idle Trader in another city of ours goes there first when its best
//!   route from the wonder's city is worth more than its best from where it
//!   stands. The transfer takes the rest of the Trader's turn: the engine's
//!   `Action::TransferTrader`, and in the live game `TELEPORT_TO_CITY`, which
//!   `civvis_orders` sends ([`AdvancedAi::native_wonder_trade_origin`]).
//!
//! A city attacked in the last four turns, or under 76 Loyalty, calls nobody.
//! Off, nothing changes.

use super::*;

impl AdvancedAi {
    /// The wonder at the head of `cid`'s queue that pays Diplomatic Victory
    /// points, while the gene is on and that victory is open. Under
    /// `statue-routes-start-early` also the Statue of Liberty in the city that
    /// will build it.
    pub(super) fn points_wonder_at_head(&self, g: &Game, pid: usize, cid: u32) -> Option<Item> {
        if !self.statue_city_starts_the_routes || !g.victory_conditions.diplomatic {
            return None;
        }
        let city = g.cities.get(&cid).filter(|city| city.owner == pid)?;
        city.queue
            .first()
            .filter(|item| {
                super::diplo_wonder_claim::diplomatic_points(g, item) > 0.0
                    && g.can_produce(pid, cid, item)
            })
            .cloned()
            .or_else(|| {
                self.statue_city_to_be(g, pid)
                    .filter(|(city, _)| *city == cid)
                    .map(|(_, item)| item)
            })
    }

    /// What the wonder's city adds to a route that starts there. Zero for any
    /// other origin and with the gene off.
    pub(super) fn points_wonder_route_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        yields: Yields,
    ) -> f64 {
        let Some(city) = origin else {
            return 0.0;
        };
        match self.points_wonder_at_head(g, pid, city) {
            Some(item) => {
                self.route_turns_saved_premium(g, pid, city, &item, yields, WONDER_HORIZON)
            }
            None => 0.0,
        }
    }

    /// The city an idle Trader standing in `current` should start from
    /// instead: the one building the wonder, when its best route is worth more
    /// than `here`, the best from `current`.
    pub(super) fn wonder_city_calls_the_trader(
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
            .filter(|cid| self.points_wonder_at_head(g, pid, *cid).is_some())
            .filter_map(|cid| {
                let (value, destination) =
                    self.best_trade_route_destination(g, pid, cid, strategy)?;
                let yields = g
                    .observed_route_options
                    .get(&(cid, destination))
                    .copied()
                    .unwrap_or_else(|| g.trade_route_yields(pid, destination));
                (self.points_wonder_route_premium(g, pid, Some(cid), yields) > 0.0
                    && value > here + 1e-6)
                    .then_some((value, cid))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }

    /// The city an idle Trader in `from` transfers to on a board the engine
    /// runs. `None` for a Trader the host holds.
    pub(super) fn trader_transfers_to_the_wonder(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.statue_city_starts_the_routes
            || g.host_unit_facts.contains_key(&uid)
            || self.points_wonder_at_head(g, pid, from).is_some()
        {
            return None;
        }
        // Most turns no city of ours builds one: ask that before ranking the
        // routes from here.
        g.player_city_ids(pid)
            .into_iter()
            .find(|cid| *cid != from && self.points_wonder_at_head(g, pid, *cid).is_some())?;
        let here = self
            .best_trade_route_destination(g, pid, from, strategy)
            .map_or(f64::NEG_INFINITY, |(value, _)| value);
        self.wonder_city_calls_the_trader(g, pid, from, here, strategy)
            .filter(|city| g.can_transfer_trader(pid, uid, *city))
    }

    /// The origin `civvis_orders` sends this idle Trader to by
    /// `TELEPORT_TO_CITY`, in place of the route order it was given.
    pub fn native_wonder_trade_origin(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        proposed_destination: u32,
    ) -> Option<u32> {
        let strategy = self.plan.as_ref().map_or_else(
            || {
                self.active_victory_target(g)
                    .map_or(GrandStrategy::Diplomacy, VictoryTarget::strategy)
            },
            |plan| plan.strategy,
        );
        let unit = g
            .units
            .get(&uid)
            .filter(|unit| unit.owner == pid && unit.kind == "trader")?;
        g.host_unit_facts.get(&uid)?.civ6_id?;
        let current = g.city_at(unit.pos)?;
        if g.cities[&current].owner != pid || self.points_wonder_at_head(g, pid, current).is_some()
        {
            return None;
        }
        let here = self.trade_route_destination_value_from(
            g,
            pid,
            Some(current),
            g.cities.get(&proposed_destination)?,
            strategy,
        );
        self.wonder_city_calls_the_trader(g, pid, current, here, strategy)
    }
}

/// The longest build, in standard turns, a route may still bring forward.
const WONDER_HORIZON: f64 = 120.0;

#[cfg(test)]
mod tests;
