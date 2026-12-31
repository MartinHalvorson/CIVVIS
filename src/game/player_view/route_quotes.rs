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
//!
//! How far a Trader gets from a city is a long search, and a seat asks about
//! two or three of its cities in ten. So the view keeps the game's board as it
//! was, and a city's routes are looked for on it when the seat first asks.

use super::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The routes one seat may start, for its view. Copies of the view share it.
#[derive(Clone)]
pub(in crate::game) struct RouteMenu(Arc<Mutex<Menu>>);

struct Menu {
    /// The game's board when the view was made.
    board: Game,
    pid: usize,
    /// The cities the view knew then: where they stand, and whose it takes
    /// them for.
    known: Vec<(Pos, u32, usize)>,
    /// By the city a route starts from, once somebody asked: what it pays by
    /// destination.
    offers: BTreeMap<u32, Arc<BTreeMap<u32, Yields>>>,
}

impl Menu {
    fn from(&mut self, origin: u32) -> Arc<BTreeMap<u32, Yields>> {
        let Self {
            board,
            pid,
            known,
            offers,
        } = self;
        let find = || {
            let _memo = board.query_memo();
            let on_the_view = |dest: &u32| known.iter().any(|(_, id, _)| id == dest);
            let reached = board.trade_route_destinations(*pid, origin);
            let reached = reached.filter(on_the_view);
            Arc::new(
                reached
                    .map(|dest| (dest, board.quoted_route_yields(*pid, origin, dest)))
                    .collect(),
            )
        };
        Arc::clone(offers.entry(origin).or_insert_with(find))
    }

    /// See [`RouteMenu::bars`].
    fn bars(&mut self, from: Pos, to: Pos) -> bool {
        let (board, pid) = (&self.board, self.pid);
        let Some(origin) = board.city_at(from) else {
            return false;
        };
        if board.cities.owner_of(origin) != Some(pid) {
            return false;
        }
        let open = |&&(at, dest, owner): &&(Pos, u32, usize)| {
            let started =
                |route: &TradeRoute| (route.owner, route.origin, route.dest) == (pid, origin, dest);
            at == to
                && dest != origin
                && !board.is_at_war(pid, owner)
                && !board.routes.iter().any(started)
        };
        let there: Vec<u32> = self.known.iter().filter(open).map(|city| city.1).collect();
        !there.is_empty() && {
            let offers = self.from(origin);
            there.iter().any(|dest| !offers.contains_key(dest))
        }
    }
}

impl RouteMenu {
    fn menu(&self) -> MutexGuard<'_, Menu> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the game refuses a route between those two places though the
    /// view knows both.
    ///
    /// Unexplored tiles on a view carry passable unknown terrain, so where
    /// hidden ocean, mountains, ice or embarkation rules block the way, the
    /// view's own search would offer a route that the game then refuses. War
    /// and routes already on the road are left to the checks of
    /// `validate_trade_route`, so that peace made on the same turn still
    /// opens a legal route.
    pub(in crate::game) fn bars(&self, from: Pos, to: Pos) -> bool {
        self.menu().bars(from, to)
    }
}

impl Game {
    /// Let `view`, `pid`'s board, quote every route `pid` may start now to a
    /// city that board knows. Only the sums go across: the rival's districts
    /// and research stay hidden. A board that mirrors a host keeps the host's
    /// own quotes, or its lack of them.
    pub(super) fn quote_trade_routes(&self, pid: usize, view: &mut Game) {
        if !self.players[pid].is_major()
            || !self.host_observed.is_empty()
            || !self.observed_route_options.is_empty()
            || self.route_menu.is_some()
            || (self.active_routes(pid) >= self.trade_capacity(pid)
                && !self.players[pid].counters.contains_key("exp_allied"))
        {
            return;
        }
        let known = view.cities.values();
        view.route_menu = Some(RouteMenu(Arc::new(Mutex::new(Menu {
            board: self.clone_for_route_searches(),
            pid,
            known: known.map(|city| (city.pos, city.id, city.owner)).collect(),
            offers: BTreeMap::new(),
        }))));
    }

    /// What a route from `origin` to `dest` would pay if it started now: the
    /// host's own sum, or on a seat's view the game's. `None` where neither
    /// offers one.
    pub fn route_offer(&self, origin: u32, dest: u32) -> Option<Yields> {
        if let Some(menu) = &self.route_menu {
            return menu.menu().from(origin).get(&dest).copied();
        }
        self.observed_route_options.get(&(origin, dest)).copied()
    }

    /// EXPERIMENT: the whole pay of a route of `pid`'s between these two, on the road or not,
    /// from the game's board where this is a seat's view of it.
    pub(crate) fn exp_route_pay(&self, pid: usize, origin: u32, dest: u32) -> Yields {
        if let Some(menu) = &self.route_menu {
            let menu = menu.menu();
            if menu.known.iter().any(|(_, id, _)| *id == dest) {
                return menu.board.exp_offered_route_yields(pid, origin, dest);
            }
        }
        self.exp_offered_route_yields(pid, origin, dest)
    }

    /// Every such route from `origin`, by destination.
    pub fn route_offers_from(&self, origin: u32) -> Vec<(u32, Yields)> {
        if let Some(menu) = &self.route_menu {
            let offers = menu.menu().from(origin);
            return offers.iter().map(|(&dest, &pays)| (dest, pays)).collect();
        }
        self.observed_route_options
            .range((origin, 0)..=(origin, u32::MAX))
            .map(|(&(_, dest), &pays)| (dest, pays))
            .collect()
    }

    /// The route's own yields and what an alliance adds, which the host's sum
    /// includes and `trade_route_yields_from` leaves to its callers.
    pub(crate) fn quoted_route_yields(&self, pid: usize, origin: u32, dest: u32) -> Yields {
        // EXPERIMENT: by coin with the cards and the government too, the third of the three
        // parts `TradeRouteChooser.lua` adds up (`CalculateOriginYieldFromModifiers`).
        if self.players[pid].counters.contains_key("exp_allied") {
            return self.exp_offered_route_yields(pid, origin, dest);
        }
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
