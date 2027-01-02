//! At a league table of ten a seat that plays for Science sends its Traders to one
//! city, Pingala's (2026-12-31).
//!
//! Better Balanced Game 7.5.1 gives Pingala a title by which every domestic route that
//! ends in his city pays 3 Science and 1 Food more. The league's best players take it
//! second and point every Trader at that city. Our seats took it last,
//! and their routes ended in many cities: a city sends one route to each destination and
//! its Trader comes home to it, so the second Trader of a city found the hub served.
//!
//! - Pingala's titles come in this order: Researcher, the one for incoming routes,
//!   Grants, the Campus buildings; from Rocketry on the Space Initiative right after the
//!   routes ([`AdvancedAi::hub_title`]).
//! - An idle Trader moves to the city of ours whose best route is worth 15% more than the
//!   best from where it stands, unless another Trader waits there
//!   ([`AdvancedAi::trader_transfers_to_a_better_start`]).
//!
//! Each Science or free seat of 1,000 league maps was dealt the rule by a coin of its own
//! and compared with the others at its table: 4.7 more wins of 100 (z 3.2), with 10% more
//! Science on turn 80 and 7% more on turn 125.
//!
//! The rule answers where it was measured: the seats of
//! [`AdvancedAi::plays_the_league_space_race`], and where `league_rules_against_a_bonus.rs`
//! opens it. The live bridge asks [`AdvancedAi::native_hub_trade_origin`] for the start.

use super::*;

/// How much more the route must be worth: the move costs the Trader its turn.
const WORTH_THE_TURN: f64 = 1.15;

/// Pingala's titles in order, and the same once the launches are near.
const TITLES: [&str; 4] = ["researcher", "domestic_trade", "grants", "campus_buildings"];
const TITLES_FOR_THE_LAUNCHES: [&str; 4] =
    ["researcher", "domestic_trade", "space_initiative", "grants"];

impl AdvancedAi {
    fn gathers_its_routes(&self, g: &Game, pid: usize) -> bool {
        self.plays_the_league_space_race(g, pid) || self.gathers_its_routes_at_any_level(g, pid)
    }

    /// Pingala's next title for a seat that gathers its routes in his city, or `None`
    /// where the ordinary order holds.
    pub(super) fn hub_title(
        &self,
        g: &Game,
        pid: usize,
        governor: &str,
        available: &[Name],
    ) -> Option<String> {
        if governor != "pingala" || !self.gathers_its_routes(g, pid) {
            return None;
        }
        let launches = g.players[pid].techs.contains(&crate::name!("rocketry"));
        let order = if launches {
            TITLES_FOR_THE_LAUNCHES
        } else {
            TITLES
        };
        (order.iter())
            .find(|title| available.iter().any(|it| it == *title))
            .map(|title| (*title).to_string())
    }

    /// The city an idle Trader in `from` starts from instead, or `None` where it stands well.
    pub(super) fn trader_transfers_to_a_better_start(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if g.host_unit_facts.contains_key(&uid) || !self.gathers_its_routes(g, pid) {
            return None;
        }
        // A city where another Trader waits has a use for its own best route.
        let waits: Vec<Pos> = (g.units.values())
            .filter(|unit| unit.owner == pid && unit.kind == "trader" && unit.id != uid)
            .map(|unit| unit.pos)
            .collect();
        self.better_start(g, pid, from, strategy, |cid, pos| {
            !waits.contains(&pos) && g.can_transfer_trader(pid, uid, cid)
        })
    }

    /// [`Self::trader_transfers_to_a_better_start`] for a Trader of a live game, whose bridge
    /// moves it to a city before its route starts. `kept` holds the cities where another idle
    /// Trader waits or is sent this turn. Journal: "hub-start:".
    pub fn native_hub_trade_origin(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        kept: &BTreeSet<u32>,
    ) -> Option<u32> {
        g.host_unit_facts.get(&uid)?.civ6_id?;
        let unit = (g.units.get(&uid)).filter(|unit| unit.owner == pid && unit.kind == "trader")?;
        let from = g.city_at(unit.pos)?;
        if g.cities[&from].owner != pid || !self.gathers_its_routes(g, pid) {
            return None;
        }
        let strategy = (self.plan.as_ref()).map_or(GrandStrategy::Science, |plan| plan.strategy);
        let to = self.better_start(g, pid, from, strategy, |cid, _| !kept.contains(&cid))?;
        think!(self.journal(), Cities, Detail,
               "A Trader moves from {} to {}", g.cities[&from].name, g.cities[&to].name;
               "hub-start: the best route from there is worth 15% more");
        Some(to)
    }

    fn better_start(
        &self,
        g: &Game,
        pid: usize,
        from: u32,
        strategy: GrandStrategy,
        free: impl Fn(u32, Pos) -> bool,
    ) -> Option<u32> {
        let _memo = g.query_memo();
        let best = |origin: u32| {
            (self.best_trade_route_destination(g, pid, origin, strategy))
                .map_or(0.0, |(value, _)| value.max(0.0))
        };
        let least = best(from) * WORTH_THE_TURN + 1e-6;
        (g.player_city_ids(pid).into_iter())
            .filter(|cid| *cid != from)
            .filter(|cid| {
                let city = &g.cities[cid];
                city.hp >= 200
                    && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    && free(*cid, city.pos)
            })
            .map(|cid| (best(cid), cid))
            .filter(|(value, _)| *value > least)
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }
}

#[cfg(test)]
mod tests;
