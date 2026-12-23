//! What a trade route would pay, as the route chooser shows it.
//!
//! A decision view keeps a rival city without its districts, and a rival
//! without its technologies and civics (`public_city`, `public_player`). The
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
        if self.players[pid].is_minor
            || self.players[pid].is_barbarian
            || !self.host_observed.is_empty()
            || !self.observed_route_options.is_empty()
            || self.active_routes(pid) >= self.trade_capacity(pid)
        {
            return;
        }
        let mut quotes = BTreeMap::new();
        for origin in self.player_city_ids(pid) {
            for &dest in view.cities.keys() {
                // A remembered city may be gone, which the check refuses.
                if self.can_establish_trade_route(pid, origin, dest) {
                    quotes.insert((origin, dest), self.quoted_route_yields(pid, origin, dest));
                }
            }
        }
        if !quotes.is_empty() {
            view.observed_route_options = Arc::new(quotes);
        }
    }

    /// The route's own yields and what an alliance adds, which the host's sum
    /// includes and `trade_route_yields_from` leaves to its callers.
    fn quoted_route_yields(&self, pid: usize, origin: u32, dest: u32) -> Yields {
        let mut yields = self.trade_route_yields_from(pid, origin, dest);
        if let Some(alliance) = self.alliance_with(pid, self.cities[&dest].owner) {
            match alliance.kind.as_str() {
                "research" => yields.science += 2.0,
                "cultural" => yields.culture += 2.0,
                "economic" => yields.gold += 4.0,
                "religious" => yields.faith += 2.0,
                _ => {}
            }
        }
        yields
    }
}

#[cfg(test)]
mod tests;
