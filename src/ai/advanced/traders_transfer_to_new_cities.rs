//! Opt-in gene `traders-transfer-to-new-cities`: transfer idle Traders via
//! `Action::TransferTrader` from mature hubs to freshly founded young cities
//! (`pop <= 4`, `turn <= 140`) when an internal Food+Production route out of
//! that young city beats the Trader's current origin, jumping new cities up
//! to pop 4+ and their first specialty district far faster.
//!
//! Spaceport and Wonder transfers (`statue-city-starts-the-routes` and
//! `trade-production-to-launch`) always run first and keep full priority.
//!
//! Off by default (`traders_transfer_to_new_cities = false`) and gated on
//! `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;

/// Latest turn at which transferring idle Traders to bootstrap young cities is
/// prioritized over late-game mature routes.
const YOUNG_CITY_TRANSFER_MAX_TURN: u32 = 140;

/// Maximum population of a young city eligible for a bootstrap Trader transfer.
const YOUNG_CITY_MAX_POP: i32 = 4;

/// Minimum combined Food + Production yield an internal route from the young
/// city must pay before we spend a turn transferring the Trader there.
const YOUNG_CITY_MIN_INTERNAL_FP: f64 = 3.0;

impl AdvancedAi {
    pub fn enable_traders_transfer_to_new_cities(&mut self) {
        self.traders_transfer_to_new_cities = true;
    }

    pub fn disable_traders_transfer_to_new_cities(&mut self) {
        self.traders_transfer_to_new_cities = false;
    }

    /// Whether `cid` is a safe, newly founded young city with Housing room and
    /// no active outgoing route or idle Trader already stationed there.
    pub(super) fn young_city_needs_bootstrap_trader(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        ignore_unit: Option<u32>,
    ) -> bool {
        if !self.traders_transfer_to_new_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.turn > YOUNG_CITY_TRANSFER_MAX_TURN
        {
            return false;
        }
        let player = &g.players[pid];
        if player.gold < 20.0 && player.gold_per_turn < 0.0 {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.is_capital
            || city.pop > YOUNG_CITY_MAX_POP
            || city.loyalty < 76.0
            || g.city_housing_headroom(city) < 1.5
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return false;
        }
        let has_outgoing_route = g
            .routes
            .iter()
            .any(|route| route.owner == pid && route.origin == cid && route.ends > g.turn);
        if has_outgoing_route {
            return false;
        }
        let has_idle_trader_here = g.units.values().any(|unit| {
            Some(unit.id) != ignore_unit
                && unit.owner == pid
                && unit.kind == "trader"
                && unit.pos == city.pos
        });
        !has_idle_trader_here
    }

    /// Extra route value for domestic Food+Production routes launched out of a
    /// qualifying young city, scaling down cleanly from pop 1 (`1.0x`) to
    /// pop 4 (`0.25x`).
    pub(super) fn young_city_trade_route_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        dest_owner: usize,
        yields: Yields,
    ) -> f64 {
        let Some(origin_cid) = origin else {
            return 0.0;
        };
        if dest_owner != pid || !self.young_city_needs_bootstrap_trader(g, pid, origin_cid, None) {
            return 0.0;
        }
        let pop = g.cities[&origin_cid].pop.clamp(1, YOUNG_CITY_MAX_POP);
        let scale = f64::from(YOUNG_CITY_MAX_POP + 1 - pop) / f64::from(YOUNG_CITY_MAX_POP);
        scale * (yields.food * 3.5 + yields.production * 4.5)
    }

    /// Choose a safe young city to transfer an idle Trader into via
    /// `Action::TransferTrader` when its best internal route strictly beats
    /// the best route from the Trader's current city `from`.
    pub(super) fn trader_transfers_to_new_city(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.traders_transfer_to_new_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.turn > YOUNG_CITY_TRANSFER_MAX_TURN
            || g.host_unit_facts.contains_key(&uid)
            || self.young_city_needs_bootstrap_trader(g, pid, from, Some(uid))
        {
            return None;
        }
        let here = self
            .best_trade_route_destination(g, pid, from, strategy)
            .map_or(f64::NEG_INFINITY, |(value, _)| value);
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| *cid != from)
            .filter(|cid| self.young_city_needs_bootstrap_trader(g, pid, *cid, Some(uid)))
            .filter(|cid| g.can_transfer_trader(pid, uid, *cid))
            .filter_map(|cid| {
                let (value, dest) = self.best_trade_route_destination(g, pid, cid, strategy)?;
                let dest_city = g.cities.get(&dest)?;
                if dest_city.owner != pid {
                    return None;
                }
                let yields = g
                    .observed_route_options
                    .get(&(cid, dest))
                    .copied()
                    .unwrap_or_else(|| g.trade_route_yields_from(pid, cid, dest));
                let fp = yields.food + yields.production;
                (fp >= YOUNG_CITY_MIN_INTERNAL_FP && value > here + 1e-6).then_some((value, cid))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }
}

#[cfg(test)]
mod tests;
