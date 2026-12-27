//! `traders-bootstrap-young-cities`: transfer idle Traders from developed hubs
//! to safe young, low-Production cities so they run internal Production and
//! Food Trade Routes to the Capital / Government Plaza / Magnus hub.
//!
//! Why:
//! - In Civ VI (`src/ai/advanced/units.rs`), `Action::TransferTrader` only
//!   relocates idle Traders to cities building a Spaceport or key Wonder
//!   (`statue-city-starts-the-routes`, `science_trade.rs`). Newly founded
//!   frontier cities (2-6 Production) rarely receive an idle Trader and spend
//!   15-25 turns grinding their first Monument, Granary, or specialty district
//!   while Traders depart from an already-strong Capital.
//! - Transferring an idle Trader to a safe young city and sending a domestic
//!   route into the Capital / Government Plaza (+1 Food, +1 Production) /
//!   Magnus Surplus Logistics hub adds +2..+5 Production and +2..+5 Food
//!   directly to the bottleneck city (lifting early Production by 50-120%)
//!   while laying an internal road network across the empire.
//! - Uses only own cities, own active routes, and standard Civ VI route
//!   yields; opt-in gene `traders-bootstrap-young-cities`, off by default.

use super::*;

/// Standard turns during which young-city internal Trade Route bootstrapping
/// applies (~106 Online turns, covering the t20-t100 snowball window).
const YOUNG_CITY_WINDOW_STANDARD: u32 = 160;

/// Full-strength end of the window before linear fade-out to zero.
const YOUNG_CITY_FADE_START_STANDARD: u32 = 120;

/// Young-city population ceiling.
const YOUNG_CITY_MAX_POP: i32 = 6;

/// Young-city base Production ceiling (before the new route).
const YOUNG_CITY_MAX_PROD: f64 = 10.5;

/// Origin hub base Production floor before transferring a Trader away.
const HUB_MIN_PROD: f64 = 9.0;

/// Minimum Loyalty for a city to receive a bootstrap Trader.
const YOUNG_CITY_MIN_LOYALTY: f64 = 76.0;

/// Turns since last attack under which a city does not call a bootstrap Trader.
const YOUNG_CITY_ATTACK_MEMORY: u32 = 4;

/// Maximum route-value premium so late Spaceport / Wonder / Alliance priorities
/// remain intact.
const YOUNG_CITY_MAX_PREMIUM: f64 = 64.0;

/// Minimum score advantage required to spend a turn transferring a Trader.
const TRANSFER_MIN_MARGIN: f64 = 8.0;

impl AdvancedAi {
    /// Smooth window taper: 1.0 through `YOUNG_CITY_FADE_START_STANDARD`,
    /// fading linearly to 0.0 at `YOUNG_CITY_WINDOW_STANDARD`.
    fn young_city_bootstrap_taper(g: &Game) -> f64 {
        let end = g.standard_duration(YOUNG_CITY_WINDOW_STANDARD);
        if g.turn > end {
            return 0.0;
        }
        let fade_start = g.standard_duration(YOUNG_CITY_FADE_START_STANDARD);
        if g.turn <= fade_start || end <= fade_start {
            return 1.0;
        }
        let span = (end - fade_start) as f64;
        ((end - g.turn) as f64 / span).clamp(0.0, 1.0)
    }

    /// Whether `cid` is a safe young, low-Production city of `pid` that
    /// benefits from an internal Production + Food bootstrap Trade Route.
    pub(super) fn city_calls_young_bootstrap_trader(&self, g: &Game, pid: usize, cid: u32) -> bool {
        if !self.traders_bootstrap_young_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || Self::young_city_bootstrap_taper(g) <= 0.0
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.pop > YOUNG_CITY_MAX_POP
            || city.loyalty < YOUNG_CITY_MIN_LOYALTY
        {
            return false;
        }
        if city.last_attacked > 0
            && g.turn.saturating_sub(city.last_attacked) <= YOUNG_CITY_ATTACK_MEMORY
        {
            return false;
        }
        if self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.threatened_city == Some(cid))
        {
            return false;
        }
        if g.city_yields(cid).production >= YOUNG_CITY_MAX_PROD {
            return false;
        }
        // Spread bootstrap Traders across young cities (cap at 1 active
        // outgoing internal route already departing from this city).
        let outgoing_internal = g
            .routes
            .iter()
            .filter(|r| {
                r.owner == pid
                    && r.ends > g.turn
                    && r.origin == cid
                    && g.cities.get(&r.dest).is_some_and(|d| d.owner == pid)
            })
            .count();
        outgoing_internal < 1
    }

    /// Additive value inside `trade_route_destination_value_from` for a
    /// domestic route departing from a young, low-Production city. Returns
    /// `0.0` when the gene is off, for foreign destinations, or outside the
    /// young-city window.
    pub(super) fn young_city_internal_route_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        dest: &crate::game::City,
        yields: Yields,
    ) -> f64 {
        if !self.traders_bootstrap_young_cities || !self.plays_planning_rules() || dest.owner != pid
        {
            return 0.0;
        }
        let Some(from) = origin else {
            return 0.0;
        };
        if from == dest.id || !self.city_calls_young_bootstrap_trader(g, pid, from) {
            return 0.0;
        }
        let prod_yield = yields.production.max(0.0);
        let food_yield = yields.food.max(0.0);
        if prod_yield <= 0.0 && food_yield <= 0.0 {
            return 0.0;
        }
        let city = &g.cities[&from];
        let base_prod = g.city_yields(from).production.max(2.0);
        let prod_lift = prod_yield * (10.0 / base_prod).clamp(0.8, 3.2) * 4.5;
        let headroom = g.city_housing_headroom(city);
        let growth_mult = if headroom <= 0.0 {
            0.2
        } else if headroom <= 1.0 {
            0.55
        } else {
            1.0
        };
        let food_lift =
            food_yield * (6.0 / (city.pop.max(1) as f64 + 2.0)).clamp(0.6, 2.0) * 3.0 * growth_mult;
        let taper = Self::young_city_bootstrap_taper(g);
        ((prod_lift + food_lift) * taper).min(YOUNG_CITY_MAX_PREMIUM)
    }

    /// Native-board Trader relocation (`Action::TransferTrader`) from a
    /// developed hub city to a safe young, low-Production city whose best
    /// domestic route strictly beats the current city's best route by
    /// `TRANSFER_MIN_MARGIN`. Returns `None` when the gene is off or for
    /// live-host-owned Traders.
    pub(super) fn trader_transfers_to_young_city(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.traders_bootstrap_young_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.host_unit_facts.contains_key(&uid)
            || Self::young_city_bootstrap_taper(g) <= 0.0
        {
            return None;
        }
        // Keep Traders that are already in a young city or a non-hub city.
        if self.city_calls_young_bootstrap_trader(g, pid, from) {
            return None;
        }
        let from_city = g.cities.get(&from)?;
        if !from_city.is_capital && g.city_yields(from).production < HUB_MIN_PROD {
            return None;
        }
        let candidates: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                *cid != from
                    && self.city_calls_young_bootstrap_trader(g, pid, *cid)
                    && g.can_transfer_trader(pid, uid, *cid)
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let here = self
            .best_trade_route_destination(g, pid, from, strategy)
            .map_or(f64::NEG_INFINITY, |(value, _)| value);
        candidates
            .into_iter()
            .filter_map(|cid| {
                let (value, dest_id) = self.best_trade_route_destination(g, pid, cid, strategy)?;
                let dest = g.cities.get(&dest_id)?;
                if dest.owner != pid {
                    return None;
                }
                let yields = g
                    .observed_route_options
                    .get(&(cid, dest_id))
                    .copied()
                    .unwrap_or_else(|| g.trade_route_yields_from(pid, cid, dest_id));
                (yields.production >= 1.5 && value > here + TRANSFER_MIN_MARGIN)
                    .then_some((value, cid))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }
}

#[cfg(test)]
mod tests;
