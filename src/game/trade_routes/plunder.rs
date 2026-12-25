//! A Trader on the road, and what an enemy gets for stopping it.
//!
//! A Trader walks a tile a turn, out to the destination and home again, for as
//! many whole trips as its route lasts. A combat unit at war with its owner that
//! stands on the same tile can plunder it (`UNITCOMMAND_PLUNDER_TRADE_ROUTE`):
//! every Trader there is lost with its route, and the raider is paid in Gold.
//! `docs/FIDELITY.md`, "Plundered Trade Routes", has the live counts.

use super::super::*;

/// What a plundered route pays at Standard speed for each point of its Gold and
/// of its other yields, and the least it pays. Online, where they were read, it
/// is half: 5, 10 and 50.
const FOR_GOLD: f64 = 10.0;
const FOR_OTHER_YIELDS: f64 = 20.0;
const AT_LEAST: f64 = 100.0;

/// `ELIZABETH_PLUNDER_BONUS`, for her naval units.
const ELIZABETH_PCT: f64 = 100.0;

/// A city-state's Traders cannot be plundered on water while its Suzerain is
/// their owner.
const SAFE_AT_SEA: &str = "Mogadishu";

impl Game {
    /// How many tiles a Trader walks from one city to the other. A pair the
    /// walk cannot join counts the tiles between them.
    pub(super) fn trader_steps(&self, from: Pos, to: Pos) -> u32 {
        let walk = self.route_walk(from, to);
        if walk.last() == Some(&to) {
            walk.len() as u32
        } else {
            self.wdist(from, to).max(1) as u32
        }
    }

    /// Where a route's Trader stands now, its two cities included. It takes its
    /// step when its owner's turn ends. `None` on a board that mirrors the host,
    /// which moves the Traders there and shows them as units.
    pub fn trader_position(&self, route: &TradeRoute) -> Option<Pos> {
        if !self.host_observed.is_empty() {
            return None;
        }
        let from = self.cities.get(&route.origin)?.pos;
        let to = self.cities.get(&route.dest)?.pos;
        let walk = self.route_walk(from, to);
        if walk.last() != Some(&to) {
            return None;
        }
        let one_way = walk.len() as u32;
        let stepped = u32::from(route.owner < self.current);
        // Counted back from its last arrival at home.
        let to_go = route.ends.saturating_sub(self.turn + stepped) % (2 * one_way);
        let from_home = to_go.min(2 * one_way - to_go);
        Some(match from_home {
            0 => from,
            steps => walk[steps as usize - 1],
        })
    }

    /// Whether nobody may plunder `owner`'s Trader on `pos`.
    fn trader_is_immune(&self, owner: usize, pos: Pos) -> bool {
        // `COMMEMORATION_ECONOMIC_GA_PLUNDER_IMMUNITY_MODIFIER`.
        if self.dedication_active(owner, "reform_the_coinage") {
            return true;
        }
        let at_sea = self
            .map
            .get(pos)
            .is_some_and(|tile| self.rules.is_water(tile));
        if at_sea && self.grants_city_state_unique_bonus(owner, SAFE_AT_SEA) {
            return true;
        }
        // `BIREME_GRANT_TRADER_IMMUNITY` at sea, `MANDEKALU_GRANT_TRADER_IMMUNITY`
        // on land.
        self.player_unit_ids(owner).into_iter().any(|id| {
            let unit = &self.units[&id];
            let spec = &self.rules.units[unit.kind];
            let guards = spec
                .effects
                .get_name(crate::name!("trader_guard_range"))
                .unwrap_or(0.0);
            guards > 0.0
                && (spec.domain.as_deref() == Some("sea")) == at_sea
                && f64::from(self.wdist(unit.pos, pos)) <= guards
        })
    }

    /// The tiles on which `pid` may plunder a Trader now, whether or not it has
    /// a unit near one.
    pub(crate) fn traders_open_to(&self, pid: usize) -> Vec<Pos> {
        let mut found: Vec<Pos> = Vec::new();
        for route in &self.routes {
            if let Some(pos) = self.open_to_plunder(pid, route) {
                if !found.contains(&pos) {
                    found.push(pos);
                }
            }
        }
        found
    }

    /// Where `pid` may plunder this route now, if anywhere.
    fn open_to_plunder(&self, pid: usize, route: &TradeRoute) -> Option<Pos> {
        if route.owner == pid || !self.is_at_war(pid, route.owner) {
            return None;
        }
        self.trader_position(route)
            .filter(|&pos| self.city_at(pos).is_none() && !self.trader_is_immune(route.owner, pos))
    }

    /// Whether this unit may plunder a Trade Route where it stands.
    pub(crate) fn can_plunder_trade_route(&self, pid: usize, unit: &Unit) -> bool {
        let spec = &self.rules.units[unit.kind];
        !self.routes.is_empty()
            && unit.owner == pid
            && spec.class == "military"
            && spec.domain.as_deref() != Some("air")
            && unit.moves_left > 0.0
            && !self.is_embarked(unit)
            && self
                .routes
                .iter()
                .any(|route| self.open_to_plunder(pid, route) == Some(unit.pos))
    }

    /// All that this one route pays its origin.
    fn whole_route_yields(&mut self, route: &TradeRoute) -> Yields {
        let mut paid = Yields::default();
        let all = std::mem::replace(&mut self.routes, vec![route.clone()]);
        if let Some(city) = self.cities.get(&route.origin) {
            self.add_trade_route_yields(route.origin, city, &mut paid, None);
        }
        self.routes = all;
        paid
    }

    /// The Gold `pid` is paid when `raider` plunders this route.
    fn plunder_gold(&mut self, pid: usize, raider: &Unit, route: &TradeRoute) -> f64 {
        let yields = self.whole_route_yields(route);
        let others =
            yields.food + yields.production + yields.science + yields.culture + yields.faith;
        let worth = (FOR_GOLD * yields.gold + FOR_OTHER_YIELDS * others).max(AT_LEAST);
        let mut pct = self.policy_effect(pid, crate::name!("trade_plunder_pct"));
        if self.rules.units[raider.kind].domain.as_deref() == Some("sea") {
            pct += self.great_person_bonus(pid, "great_person:naval_trade_plunder_pct");
            if self.leader_plunders_at_sea(pid) {
                pct += ELIZABETH_PCT;
            }
        }
        self.game_speed.scale(worth) * (1.0 + pct / 100.0)
    }

    pub(in crate::game) fn do_plunder_trade_route(
        &mut self,
        pid: usize,
        uid: u32,
    ) -> Result<(), String> {
        let raider = self.own_unit(pid, uid)?;
        if !self.can_plunder_trade_route(pid, &raider) {
            return Err("no Trade Route to plunder here".into());
        }
        let taken: Vec<TradeRoute> = self
            .routes
            .iter()
            .filter(|route| self.open_to_plunder(pid, route) == Some(raider.pos))
            .cloned()
            .collect();
        let gold: f64 = taken
            .iter()
            .map(|route| self.plunder_gold(pid, &raider, route))
            .sum();
        self.routes.retain(|route| !taken.contains(route));
        for route in &taken {
            bump(&mut self.players[route.owner], "trade_routes_lost");
            bump(&mut self.players[pid], "trade_routes_plundered");
        }
        self.players[pid].gold += gold;
        let unit = self.units.get_mut(&uid).unwrap();
        unit.moves_left = 0.0;
        unit.acted = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
