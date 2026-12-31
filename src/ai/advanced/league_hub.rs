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
//! [`AdvancedAi::plays_the_league_space_race`]. The live bridge moves its Traders itself.

use super::*;

/// How much more the route must be worth: the move costs the Trader its turn.
const WORTH_THE_TURN: f64 = 1.15;

/// Pingala's titles in order, and the same once the launches are near.
const TITLES: [&str; 4] = ["researcher", "domestic_trade", "grants", "campus_buildings"];
const TITLES_FOR_THE_LAUNCHES: [&str; 4] =
    ["researcher", "domestic_trade", "space_initiative", "grants"];

impl AdvancedAi {
    fn gathers_its_routes(&self, g: &Game, pid: usize) -> bool {
        self.plays_the_league_space_race(g, pid) || self.holds_the_coin(g, pid, "exp_hub")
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
        let _memo = g.query_memo();
        let best = |origin: u32| {
            (self.best_trade_route_destination(g, pid, origin, strategy))
                .map_or(0.0, |(value, _)| value.max(0.0))
        };
        // A city where another Trader waits has a use for its own best route.
        let waits: Vec<Pos> = (g.units.values())
            .filter(|unit| unit.owner == pid && unit.kind == "trader" && unit.id != uid)
            .map(|unit| unit.pos)
            .collect();
        let least = best(from) * WORTH_THE_TURN + 1e-6;
        (g.player_city_ids(pid).into_iter())
            .filter(|cid| *cid != from)
            .filter(|cid| {
                let city = &g.cities[cid];
                city.hp >= 200
                    && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    && !waits.contains(&city.pos)
                    && g.can_transfer_trader(pid, uid, *cid)
            })
            .map(|cid| (best(cid), cid))
            .filter(|(value, _)| *value > least)
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }
}

#[cfg(test)]
mod tests;
