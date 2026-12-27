//! `early-route-feeds-production`: before the t80 production gate, a Trader's
//! route is priced for the Production it brings home.
//!
//! A live rule retires a seat whose Production stays under a quarter of the
//! best rival's for three turns from t80. On the 6p Immortal lane, 16 of 20
//! seats died there, at a median share of 0.23, while both Lv 7 wins held
//! 0.35-0.47. The share counts raw yield only.
//!
//! The first Trader (around t21) went foreign or to a city-state for about 4
//! Gold in kept and retired seats alike (81 Immortal seats, 10-30/31): no
//! Production. `commercial-hub-and-traders` (live) adds 1.5 per Gold to a
//! foreign route, so a 5-Gold route scored about 12 under the Expansion
//! weights. A domestic route's +1 Food +1 Production, or +3 Production into
//! the city Magnus's Surplus Logistics serves, scored 4-7.
//!
//! With the gene on, within [`EARLY_ROUTE_STANDARD_TURNS`] (about 100 Online
//! turns) the foreign-Gold premium is dropped and each point of Production
//! the host quotes for the route adds [`EARLY_ROUTE_PRODUCTION_PREMIUM`]. A
//! domestic route then wins, and one into a Surplus Logistics city wins by
//! most. Later routes are priced as before. Off, nothing changes.

use super::*;

/// Standard turns from the start in which a route is priced for Production:
/// about 100 at Online speed, past the t80 gate.
pub(crate) const EARLY_ROUTE_STANDARD_TURNS: u32 = 150;

/// Value added per point of route Production inside the window: about twice
/// the Expansion weight for Production, so +1 Production outbids the 1.5
/// Gold premium it replaces.
pub(crate) const EARLY_ROUTE_PRODUCTION_PREMIUM: f64 = 4.0;
/// `forge-routes-feed-production`: young frontier cities at or below this
/// population keep domestic Production/Food route priority past the opening.
const FORGE_ROUTE_YOUNG_POP: i32 = 4;
/// `forge-routes-feed-production`: low-output cities below this Production
/// keep domestic Production route priority past the opening.
const FORGE_ROUTE_LOW_PRODUCTION: f64 = 10.0;

fn is_forge_queue_head(g: &Game, item: &Item) -> bool {
    match item {
        Item::Wonder { .. } => true,
        Item::District { district, .. } => matches!(
            g.district_family(*district).as_str(),
            "spaceport" | "industrial_zone" | "harbor" | "aqueduct" | "dam" | "canal"
        ),
        Item::Building { building } => {
            let base = g
                .rules
                .buildings
                .get(building)
                .and_then(|spec| spec.replaces)
                .unwrap_or(*building);
            matches!(
                base.as_str(),
                "workshop"
                    | "factory"
                    | "coal_power_plant"
                    | "oil_power_plant"
                    | "nuclear_power_plant"
                    | "shipyard"
                    | "water_mill"
            )
        }
        Item::Project { project } => g
            .rules
            .projects
            .get(project)
            .and_then(|spec| spec.district)
            .is_some_and(|district| g.district_family(district) == "spaceport"),
        _ => false,
    }
}

impl AdvancedAi {
    /// Whether the early-route window is open. `false` with the gene off.
    pub(super) fn early_route_window(&self, g: &Game) -> bool {
        self.early_route_feeds_production
            && g.turn <= g.standard_duration(EARLY_ROUTE_STANDARD_TURNS)
    }

    /// Whether `origin` qualifies for domestic Production route priority under
    /// `forge-routes-feed-production`: a young/low-output frontier city or a
    /// city currently building a Spaceport, Space Project, Wonder, or
    /// Industrial/Harbor production foundation.
    fn origin_runs_forge_build(g: &Game, pid: usize, origin: Option<u32>) -> bool {
        let Some(cid) = origin else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid {
            return false;
        }
        if city.pop <= FORGE_ROUTE_YOUNG_POP
            || g.city_yields(cid).production < FORGE_ROUTE_LOW_PRODUCTION
        {
            return true;
        }
        city.queue
            .first()
            .is_some_and(|head| is_forge_queue_head(g, head))
    }

    /// Whether `origin` is inside the Production-route window: either the
    /// empire-wide opening window (`early-route-feeds-production`) or a
    /// qualifying forge/frontier origin (`forge-routes-feed-production`).
    pub(super) fn early_route_window_for(&self, g: &Game, pid: usize, origin: Option<u32>) -> bool {
        self.early_route_window(g)
            || (self.forge_routes_feed_production && Self::origin_runs_forge_build(g, pid, origin))
    }

    /// The premium for a route yielding `yields` from `origin` inside the
    /// Production-route window: zero outside it or with both genes off.
    pub(super) fn early_route_production_premium_for(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        yields: Yields,
    ) -> f64 {
        if !self.early_route_window_for(g, pid, origin) {
            return 0.0;
        }
        EARLY_ROUTE_PRODUCTION_PREMIUM * yields.production.max(0.0)
    }
}

#[cfg(test)]
mod tests;
