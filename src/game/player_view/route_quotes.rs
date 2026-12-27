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
        for origin in self.player_city_ids(pid) {
            for dest in self.trade_route_destinations(pid, origin) {
                if view.cities.contains_key(&dest) {
                    quotes.insert((origin, dest), self.quoted_route_yields(pid, origin, dest));
                }
            }
        }
        if !quotes.is_empty() {
            view.observed_route_options = Arc::new(quotes);
        }
    }

    /// Whether this is `pid`'s own view and its list of routes leaves this one
    /// out. The list is read from the board, the city from the seat's memory: one
    /// that a rival took out of sight still flies its old flag there. Traders
    /// asked for a route to such a city turn after turn, 16 in one Deity game,
    /// and started none. A host's list is cut at twelve, so what it leaves out
    /// says nothing.
    pub(in crate::game) fn chooser_leaves_out(&self, pid: usize, origin: u32, dest: u32) -> bool {
        self.observed_by == Some(pid)
            && self.host_observed.is_empty()
            && !self.observed_route_options.is_empty()
            && !self.observed_route_options.contains_key(&(origin, dest))
    }

    /// The route's own yields and what an alliance adds, which the host's sum
    /// includes and `trade_route_yields_from` leaves to its callers.
    pub(crate) fn quoted_route_yields(&self, pid: usize, origin: u32, dest: u32) -> Yields {
        let mut yields = self.trade_route_yields_from(pid, origin, dest);
        if let Some(alliance) = self.alliance_with(pid, self.cities[&dest].owner) {
            yields.add(alliance.route_yields());
        }
        yields
    }
}

#[cfg(test)]
mod tests;
