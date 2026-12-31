//! What a trade route would pay, as the route chooser shows it.
//!
//! A decision view keeps a rival city without its districts, and a rival
//! without its technologies and civics (see `public_city`). The
//! model on that board therefore priced every route abroad at the city
//! center's 3 Gold: in 387 departures of 24 Deity games no foreign choice
//! showed Science, Culture or a district's Gold, so Traders stayed at home.
//! Civilization VI hides none of it from a player choosing a route.
//! `TradeRouteChooser.lua` prints `CalculateOriginYieldFromPotentialRoute`
//! for every destination it offers, and the live bridge already reads those
//! sums into [`Game::observed_route_options`]. This gives a simulated seat
//! the same table, while it has a route slot open, as the live export does.

use super::*;

impl Game {
    /// Quote on `view`, `pid`'s board, every route `pid` may start now to a
    /// city that board knows. Only the sums go across: the rival's districts
    /// and research stay hidden. A board that mirrors a host keeps the host's
    /// own quotes, or its lack of them.
    pub(super) fn quote_trade_routes(&self, pid: usize, view: &mut Game) {
        if !self.players[pid].is_major()
            || !self.host_observed.is_empty()
            || !self.observed_route_options.is_empty()
            || self.active_routes(pid) >= self.trade_capacity(pid)
        {
            return;
        }
        let mut quotes = BTreeMap::new();
        let mut blocked = BTreeSet::new();
        for origin in self.player_city_ids(pid) {
            let origin_pos = self.cities[&origin].pos;
            for dest in self.trade_route_destinations(pid, origin) {
                if view.cities.contains_key(&dest) {
                    quotes.insert((origin, dest), self.quoted_route_yields(pid, origin, dest));
                }
            }
            // Unexplored tiles on `view` carry passable unknown terrain, so a
            // destination absent from `quotes` because hidden ocean, mountains,
            // ice, or coastal embarkation rules block the route would otherwise
            // pass `view.validate_trade_route`'s fallback range search and be
            // refused by the authoritative board. Leave war and already-active
            // routes to `validate_trade_route`'s own live checks so same-frame
            // peace still reopens legal trade.
            for (&dest, dest_city) in &view.cities {
                if dest != origin
                    && !quotes.contains_key(&(origin, dest))
                    && !self.is_at_war(pid, dest_city.owner)
                    && !self
                        .routes
                        .iter()
                        .any(|r| r.owner == pid && r.origin == origin && r.dest == dest)
                {
                    blocked.insert((origin_pos, dest_city.pos));
                }
            }
        }
        if !quotes.is_empty() {
            view.observed_route_options = Arc::new(quotes);
        }
        if !blocked.is_empty() {
            Arc::make_mut(&mut view.blocked_trade_routes).extend(blocked);
        }
    }

    /// The route's own yields and what an alliance adds, which the host's sum
    /// includes and `trade_route_yields_from` leaves to its callers.
    pub(crate) fn quoted_route_yields(&self, pid: usize, origin: u32, dest: u32) -> Yields {
        let yields = self.trade_route_yields_from(pid, origin, dest);
        self.with_alliance_route_yields(pid, dest, yields)
    }

    /// `yields` with what an alliance adds to a route of `pid`'s to `dest`.
    pub(in crate::game) fn with_alliance_route_yields(
        &self,
        pid: usize,
        dest: u32,
        mut yields: Yields,
    ) -> Yields {
        if let Some(alliance) = self.alliance_with(pid, self.cities[&dest].owner) {
            yields.add(alliance.route_yields());
        }
        yields
    }
}

#[cfg(test)]
mod tests;
