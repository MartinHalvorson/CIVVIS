//! What the Trade Routes that reach a city pay it, and whether all of a city's routes
//! pay it the same on two boards.

use super::route_sender::RouteSender;
use super::*;
use crate::game::city::CityYieldNames;

/// The Trade Routes of a city, as its yields read them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::game::city) struct CityRoutes {
    /// Whether it sends any.
    pub(in crate::game::city) sends_some: bool,
    /// How many of another player's end in it.
    pub(in crate::game::city) foreign_arrivals: f64,
    /// What those that end in it pay it, if they pay anything.
    pub(in crate::game::city) arrivals_pay: Option<Yields>,
}

/// What a city makes ahead of its Trade Routes. The routes come late in the sum, and late
/// in a game they are most of what sets a city apart from the same city on another board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::game) struct BeforeRoutes {
    pub(in crate::game) paid: Yields,
    /// Whether its citizens might work other jobs if the routes brought other Food.
    pub(in crate::game) placed_by_routes: bool,
}

/// How a city's yields come by what it makes ahead of its Trade Routes.
#[derive(Clone, Copy)]
pub(in crate::game::city) enum UpToRoutes {
    /// It is in the sum.
    Paid,
    /// It is in the sum, and is kept for as long as the query lasts.
    Kept { placed_by_routes: bool },
    /// It is known, and the sum goes on from it.
    Known(Yields),
}

impl Game {
    #[inline(never)]
    pub(in crate::game::city) fn city_routes(&self, city: &City) -> CityRoutes {
        let names = CityYieldNames::get();
        let mut routes = CityRoutes::default();
        let mut arrivals = 0.0;
        let mut paid = Yields::default();
        for route in &self.routes {
            if route.origin == city.id {
                routes.sends_some = true;
            }
            if route.dest != city.id {
                continue;
            }
            arrivals += 1.0;
            if route.owner != city.owner {
                routes.foreign_arrivals += 1.0;
                paid.production += self.emergency_route_production(route.owner, city.owner);
            }
            if self.government_trade_partner(route.owner, city.owner) {
                let [food, production, gold, card_food, card_production] =
                    self.shared_with_partners(route.owner);
                paid.food += food;
                paid.production += production;
                paid.gold += gold;
                paid.food += card_food;
                paid.production += card_production;
            }
            if !self.players[city.owner].alliances.is_empty() {
                if let Some(alliance) = self.alliance_with(city.owner, route.owner) {
                    paid.add(alliance.route_yields());
                }
            }
        }
        // A mirrored host can report that a foreign route enters this city
        // while its origin city remains outside our visibility. Such a route
        // cannot be materialized in `self.routes`, so prefer the host's
        // aggregate `(foreign, domestic)` count whenever one is available.
        // Native games leave the observation empty and keep the derived path.
        if let Some((foreign, domestic)) = self.observed_incoming_route_deltas.get(&city.id) {
            let at_home = (arrivals - routes.foreign_arrivals + *domestic as f64).max(0.0);
            routes.foreign_arrivals = (routes.foreign_arrivals + *foreign as f64).max(0.0);
            arrivals = routes.foreign_arrivals + at_home;
        }
        if routes.foreign_arrivals > 0.0 {
            self.add_foreign_arrivals(city, routes.foreign_arrivals, names, &mut paid);
        }
        if arrivals > 0.0 {
            paid.gold += arrivals * self.leader_arrival_gold(city);
        }
        if paid != Yields::default() {
            routes.arrivals_pay = Some(self.with_arrival_percents(city.owner, paid));
        }
        routes
    }

    /// What a route of `pid`'s pays the city of a partner it reaches: Food, Production and
    /// Gold by the government, and Food and Production by a card.
    pub(in crate::game) fn shared_with_partners(&self, pid: usize) -> [f64; 5] {
        let names = CityYieldNames::get();
        let government = self.gov_effects(pid);
        [
            government.allied_suzerain_trade_food,
            government.allied_suzerain_trade_production,
            government.allied_suzerain_trade_gold,
            self.policy_effect(pid, names.allied_suzerain_trade_food),
            self.policy_effect(pid, names.allied_suzerain_trade_production),
        ]
    }

    fn add_foreign_arrivals(
        &self,
        city: &City,
        arrivals: f64,
        names: &CityYieldNames,
        paid: &mut Yields,
    ) {
        let arrival = self.leader_foreign_arrival(city.owner);
        paid.gold += arrivals * (arrival.gold + city.great_person_foreign_route_gold);
        paid.culture += arrivals * arrival.culture;
        if let Some(policy) = self.congress_side_on("trade_policy", city.owner) {
            paid.gold += policy.host_route_gold * arrivals;
        }
        let wonder = |wonder: Name, effect: Name| {
            if city.wonders.is_empty() || !city.wonder_works(&wonder) {
                return 0.0;
            }
            let effects = &self.rules.wonders[wonder].effects;
            effects.get_name(effect).unwrap_or(0.0)
        };
        paid.science += arrivals
            * wonder(
                names.university_of_sankore,
                names.incoming_route_city_science,
            );
        paid.gold += arrivals
            * wonder(
                crate::name!("colossus"),
                crate::name!("incoming_route_city_gold"),
            );
    }

    /// Whether as many foreign routes enter and cross city `cid` on `other` as here, if a
    /// Governor is paid for each: Reyna, and in the league for Science and Culture too.
    pub(in crate::game) fn passing_routes_pay_as_on(&self, other: &Game, cid: u32) -> bool {
        let city = &self.cities[&cid];
        let tables = super::super::worked_yield_tables(&self.rules);
        let names = CityYieldNames::get();
        let paid = self
            .city_established_governor_yield_effects(city.owner, cid, tables, names)
            .is_some_and(|governor| governor.incoming_foreign_trade_gold != 0.0);
        let passing = |game: &Game| {
            let city = &game.cities[&cid];
            game.city_routes(city).foreign_arrivals + game.foreign_routes_through(city)
        };
        !paid || passing(self) == passing(other)
    }

    /// Whether each route city `cid` sends brings it as much Food on `other` as here, as its
    /// citizens' plan counts it.
    pub(in crate::game) fn routes_feed_as_on(&self, other: &Game, cid: u32) -> bool {
        let owner = self.cities[&cid].owner;
        let brought = |game: &Game| -> Vec<f64> {
            let sent = game.routes.iter().filter(|route| route.origin == cid);
            let known = sent.filter_map(|route| game.cities.get(&route.dest));
            known
                .map(|dest| game.route_yields_for_city(dest, dest.owner == owner).food)
                .collect()
        };
        self.observed_route_yields.is_empty() && brought(self) == brought(other)
    }

    /// Whether the Trade Routes city `cid` sends and receives pay it on `other` what they
    /// pay it here. Both boards hold the city, and its owner's Governors are the same on both.
    ///
    /// Each route it sends is asked for by itself: equal sums of other parts could still
    /// be rounded another way on top of the rest of the city's yields.
    pub(in crate::game) fn routes_pay_as_on(&self, other: &Game, cid: u32) -> bool {
        let (city, seen) = (&self.cities[&cid], &other.cities[&cid]);
        let (routes, told) = (self.city_routes(city), other.city_routes(seen));
        if (routes.sends_some, routes.arrivals_pay) != (told.sends_some, told.arrivals_pay) {
            return false;
        }
        if !routes.sends_some {
            return true;
        }
        let amani = |game: &Game, city: &City| {
            let mut paid = Yields::default();
            game.amani_route_bonus(city, &mut paid);
            paid
        };
        if amani(self, city) != amani(other, seen) {
            return false;
        }
        let (here, there) = (
            RouteSender::new(self, city, None),
            RouteSender::new(other, seen, None),
        );
        let from = |game: &Game| {
            let sent = game.routes.iter().filter(|route| route.origin == cid);
            sent.map(|route| route.dest).collect::<Vec<u32>>()
        };
        let sent = from(self);
        sent == from(other)
            && sent.iter().all(|dest| {
                let (Some(dest), Some(known)) = (self.cities.get(dest), other.cities.get(dest))
                else {
                    return false;
                };
                let at_home = dest.owner == city.owner;
                // The citizens' plan counts on the plain Food of a route (`route_yields`).
                dest.owner == known.owner
                    && self.route_yields_for_city(dest, at_home).food
                        == other.route_yields_for_city(known, at_home).food
                    && here.paid_for(dest) == there.paid_for(known)
            })
    }
}
