//! A Trader on the road, and what an enemy gets for stopping it.
//!
//! A Trader walks a tile a turn, out to the destination and home again, for as
//! many whole trips as its route lasts. A combat unit at war with its owner that
//! stands on the same tile can plunder it (`UNITCOMMAND_PLUNDER_TRADE_ROUTE`):
//! every Trader there is lost with its route, and the raider is paid in Gold.
//! `docs/FIDELITY.md`, "Plundered Trade Routes", has the live counts.

use super::super::*;

/// `TRADE_ROUTE_TURN_DURATION_BASE`. Half of it, at the game's speed, is what a
/// plundered route pays for each point of its Gold: 10 on Standard and 5 Online.
const DURATION_BASE: u32 = 20;
/// `GOLD_EQUIVALENT_OTHER_YIELDS`: what a point of another yield counts for.
const GOLD_FOR_ANOTHER_YIELD: f64 = 2.0;
/// The least a plundered route pays before the raider's bonuses, at every speed.
const AT_LEAST: f64 = 50.0;

/// `ELIZABETH_PLUNDER_BONUS`, for her naval units.
const ELIZABETH_PCT: f64 = 100.0;

/// A city-state's Traders cannot be plundered on water while its Suzerain is
/// their owner.
const MOGADISHU: &str = "Mogadishu";

impl Game {
    /// Where a route's Trader stands now, its two cities included. It takes its
    /// step when its owner's turn ends. `None` on a board that mirrors the host,
    /// which moves the Traders there and shows them as units.
    pub fn trader_position(&self, route: &TradeRoute) -> Option<Pos> {
        self.trader_on_route(route).map(|(_, pos)| pos)
    }

    /// The Trader's original unit ID, when known, and its current tile.
    pub(crate) fn trader_on_route(&self, route: &TradeRoute) -> Option<(Option<u32>, Pos)> {
        let (trader, from, to) = self.trader_step(route)?;
        Some((trader, if route.owner < self.current { to } else { from }))
    }

    /// Both ends of this turn's step on the fixed way, including the turn
    /// back at either city. The road, the map and the trail agree on the tile.
    pub(super) fn trader_step(&self, route: &TradeRoute) -> Option<(Option<u32>, Pos, Pos)> {
        if !self.host_observed.is_empty() {
            return None;
        }
        let home = self.cities.get(&route.origin)?.pos;
        let way = self.kept_way(route.origin, route.dest)?;
        let round_trip = 2 * way.tiles.len() as u32;
        // Counted back from its last arrival at home.
        let position = |remaining: u32| {
            let to_go = remaining % round_trip;
            match to_go.min(round_trip - to_go) {
                0 => home,
                steps => way.tiles[steps as usize - 1],
            }
        };
        let left = route.ends.saturating_sub(self.turn);
        Some((way.trader, position(left), position(left.saturating_sub(1))))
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
        if (at_sea || self.base_ruleset.uses_bbg())
            && self.grants_city_state_unique_bonus(owner, MOGADISHU)
        {
            return true;
        }
        // `BIREME_GRANT_TRADER_IMMUNITY` at sea, `MANDEKALU_GRANT_TRADER_IMMUNITY`
        // on land.
        let guard_effect = crate::name!("trader_guard_range");
        self.units.with_owner_ids(owner, |ids| {
            ids.iter().any(|&id| {
                let unit = &self.units[&id];
                let spec = &self.rules.units[unit.kind];
                let guards = spec.effects.get_name(guard_effect).unwrap_or(0.0);
                guards > 0.0
                    && (spec.domain.as_deref() == Some("sea")) == at_sea
                    && f64::from(self.wdist(unit.pos, pos)) <= guards
            })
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
            && self.city_at(unit.pos).is_none()
            && self.routes.iter().any(|route| {
                route.owner != pid
                    && self.is_at_war(pid, route.owner)
                    && self.trader_position(route) == Some(unit.pos)
                    && !self.trader_is_immune(route.owner, unit.pos)
            })
    }

    /// The Gold `pid` is paid when `raider` plunders this route.
    fn plunder_gold(&self, pid: usize, raider: &Unit, route: &TradeRoute) -> f64 {
        let yields = self.whole_route_yields(route);
        let others =
            yields.food + yields.production + yields.science + yields.culture + yields.faith;
        let each = f64::from(self.game_speed.scale_whole(DURATION_BASE) / 2);
        let points = yields.gold + GOLD_FOR_ANOTHER_YIELD * others;
        let worth = (each * points + 1e-9).floor().max(AT_LEAST);
        let mut pct = self.policy_effect(pid, crate::name!("trade_plunder_pct"));
        if self.rules.units[raider.kind].domain.as_deref() == Some("sea") {
            pct += self.great_person_bonus(pid, "great_person:naval_trade_plunder_pct");
            if self.leader_plunders_at_sea(pid) {
                pct += ELIZABETH_PCT;
            }
        }
        (worth * (1.0 + pct / 100.0) + 1e-9).floor()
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
