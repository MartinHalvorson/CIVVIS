//! `traders-bootstrap-young-cities`: internal and allied Food/Production trade
//! route bootstrap and idle Trader relocation into safe young frontier cities
//! across all victory lanes.
//!
//! **Why (Civ VI tournament play + Series 3 opening telemetry).**
//! - In competitive Civilization VI, founding city #2..#10 is only half of
//!   expansion: a fresh pop-1 to pop-4 settlement produces only 2-6
//!   Production/t and takes 20-30 turns just to complete a Monument, Granary,
//!   and first specialty district unless fed by an internal domestic route (to
//!   the capital / Magnus Surplus Logistics hub) or a Democracy/Wisselbanken
//!   allied Food+Production route.
//! - Currently `trade_growth_to_district_premium` fires only at exact `pop`
//!   `3 | 6 | 9` when specialty districts are already at capacity, paying
//!   `0.0` for brand-new pop-1/2 or pop-4/5 cities. Even worse,
//!   `trader_transfers_to_spaceport_or_wonder` never transfers an idle Trader
//!   out of a developed capital into a young frontier city, leaving Traders
//!   looping out of mature high-Production cities where `+3 Prod` is a tiny
//!   marginal gain.
//!
//! **What the gene does (100% general Civ VI strategy, native + live host).**
//! 1. **Young-city route bootstrap premium** (`young_city_trade_bootstrap_premium`,
//!    called from `trade_production_to_launch_premium` when no Spaceport or
//!    key-Wonder launch premium applies): for a safe, loyal young city
//!    (`pop <= 5`, `< 2` specialty districts, `< 2` active outgoing routes,
//!    and either `pop <= 3` or `production <= 12.0`), prices routes delivering
//!    `food + production >= 2.0` proportionally to Production leverage
//!    (`yields.production / city_prod`) plus Food growth leverage (when
//!    housing headroom >= 1.5), capped at `32.0` (strictly below Spaceport/Key
//!    Wonder launch routes `64.0` and first Alliance XP `45.0`).
//! 2. **Idle Trader transfer into young cities**
//!    (`trader_transfers_to_young_city`, called after Spaceport/Key Wonder
//!    transfer checks on both native and live host): when an idle Trader sits
//!    in a mature city (`pop >= 6`, `production > 12.0`, not building a
//!    Spaceport/Key Wonder) and a safe young frontier city (`pop <= 4`,
//!    `production <= 10.0`, `< 2` active outgoing routes) offers a route
//!    strictly beating staying put by at least `+6.0`, transfers the Trader to
//!    bootstrap that young city.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy};
use crate::game::Game;
use crate::rules::Yields;

const YOUNG_CITY_MAX_POP_ROUTE: u32 = 5;
const YOUNG_CITY_MAX_POP_TRANSFER: u32 = 4;
const YOUNG_CITY_MAX_PROD_ROUTE: f64 = 12.0;
const YOUNG_CITY_MAX_PROD_TRANSFER: f64 = 10.0;
const MATURE_CITY_MIN_POP: u32 = 6;
const MATURE_CITY_MIN_PROD: f64 = 12.0;
const YOUNG_CITY_MAX_OUTGOING_ROUTES: usize = 1;
const YOUNG_CITY_BOOTSTRAP_CAP: f64 = 32.0;
const YOUNG_CITY_TRANSFER_MARGIN: f64 = 6.0;

impl AdvancedAi {
    fn active_outgoing_routes_from(g: &Game, pid: usize, cid: u32) -> usize {
        g.routes
            .iter()
            .filter(|r| r.owner == pid && r.ends > g.turn && r.origin == cid)
            .count()
    }

    fn is_safe_young_bootstrap_city(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        max_pop: u32,
        max_prod: f64,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.pop > max_pop
            || city.hp < 200
            || city.loyalty < 76.0
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || self
                .plan
                .as_ref()
                .is_some_and(|plan| plan.threatened_city == Some(cid))
        {
            return false;
        }
        if g.city_specialty_district_count(city) >= 2
            || Self::active_outgoing_routes_from(g, pid, cid) > YOUNG_CITY_MAX_OUTGOING_ROUTES
        {
            return false;
        }
        let prod = g.city_yields(cid).production;
        city.pop <= 3 || prod <= max_prod
    }

    /// Extra value of a Food+Production trade route originating in a safe
    /// young frontier city. Zero when the gene is off, bankrupt, or mature.
    pub(super) fn young_city_trade_bootstrap_premium(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        yields: Yields,
    ) -> f64 {
        if !self.traders_bootstrap_young_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || yields.food + yields.production < 2.0
            || (g.players[pid].gold_per_turn < 0.0 && g.players[pid].gold < 100.0)
        {
            return 0.0;
        }
        let Some(cid) = origin else {
            return 0.0;
        };
        if !self.is_safe_young_bootstrap_city(
            g,
            pid,
            cid,
            YOUNG_CITY_MAX_POP_ROUTE,
            YOUNG_CITY_MAX_PROD_ROUTE,
        ) {
            return 0.0;
        }
        let city = &g.cities[&cid];
        let prod = g.city_yields(cid).production.max(2.0);
        let prod_term = (yields.production / prod).min(1.5) * 14.0;
        let food_term = if g.city_housing_headroom(city) >= 1.5 {
            yields.food.min(5.0) * 3.5
        } else {
            0.0
        };
        (prod_term + food_term).min(YOUNG_CITY_BOOTSTRAP_CAP)
    }

    /// Best safe young frontier city to receive an idle Trader from `current`
    /// when its boosted route strictly beats staying in `current` by at least
    /// `YOUNG_CITY_TRANSFER_MARGIN`.
    pub(super) fn young_city_calls_the_trader(
        &self,
        g: &Game,
        pid: usize,
        current: u32,
        here: f64,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.traders_bootstrap_young_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || (g.players[pid].gold_per_turn < 0.0 && g.players[pid].gold < 100.0)
        {
            return None;
        }
        let cur_city = g.cities.get(&current)?;
        if cur_city.owner != pid
            || cur_city.pop < MATURE_CITY_MIN_POP
            || g.city_yields(current).production <= MATURE_CITY_MIN_PROD
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|&cid| {
                cid != current
                    && self.is_safe_young_bootstrap_city(
                        g,
                        pid,
                        cid,
                        YOUNG_CITY_MAX_POP_TRANSFER,
                        YOUNG_CITY_MAX_PROD_TRANSFER,
                    )
            })
            .filter_map(|cid| {
                let (value, destination) =
                    self.best_trade_route_destination(g, pid, cid, strategy)?;
                let yields = g
                    .observed_route_options
                    .get(&(cid, destination))
                    .copied()
                    .unwrap_or_else(|| g.trade_route_yields_from(pid, cid, destination));
                let boost = self.young_city_trade_bootstrap_premium(g, pid, Some(cid), yields);
                (boost > 0.0 && value.is_finite() && value > here + YOUNG_CITY_TRANSFER_MARGIN)
                    .then_some((value, cid))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid)| cid)
    }

    /// Native-board `Action::TransferTrader` into a young frontier city when
    /// no Spaceport or key Wonder needs the Trader.
    pub(super) fn trader_transfers_to_young_city(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.traders_bootstrap_young_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.host_unit_facts.contains_key(&uid)
        {
            return None;
        }
        let here = self
            .best_trade_route_destination(g, pid, from, strategy)
            .map_or(f64::NEG_INFINITY, |(value, _)| value);
        self.young_city_calls_the_trader(g, pid, from, here, strategy)
            .filter(|&city| g.can_transfer_trader(pid, uid, city))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::VictoryTarget;
    use crate::name::Name;

    fn frontier_bootstrap_board() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 32, 20, 91_204, 250, 0, false);
        g.units.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cap_pos = crate::hex::offset_to_axial(8, 10);
        let cap = g.found_city_for(0, cap_pos, None);
        g.cities.get_mut(&cap).unwrap().pop = 10;
        for (dx, dy) in [(-1, 1), (0, 1), (1, 1), (-1, -1), (0, -1)] {
            let pos = crate::hex::offset_to_axial(8 + dx, 10 + dy);
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.terrain = crate::name!("plains");
                tile.hills = true;
                tile.improvement = Some(crate::name!("mine"));
                tile.owner_city = Some(cap);
                if !g.cities[&cap].owned_tiles.contains(&pos) {
                    g.cities.get_mut(&cap).unwrap().owned_tiles.push(pos);
                }
            }
        }
        crate::game::install_test_district(&mut g, cap, "commercial_hub");
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("market"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("workshop"));

        let frontier_pos = crate::hex::offset_to_axial(14, 10);
        let frontier = g.found_city_for(0, frontier_pos, None);
        g.cities.get_mut(&frontier).unwrap().pop = 1;
        g.cities
            .get_mut(&frontier)
            .unwrap()
            .buildings
            .push(crate::name!("granary"));

        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        for civic in ["code_of_laws", "foreign_trade"] {
            g.players[0].civics.insert(Name::new(civic));
        }
        g.players[0].gold = 300.0;
        g.players[0].gold_per_turn = 15.0;
        let trader = g.spawn_test_unit("trader", 0, cap_pos);
        g.board_written();
        (g, cap, frontier, trader)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().traders_bootstrap_young_cities);
        assert!(!AdvancedAi::legacy().traders_bootstrap_young_cities);
        let mut ai = AdvancedAi::new();
        ai.enable_traders_bootstrap_young_cities();
        assert!(ai.traders_bootstrap_young_cities);
        ai.disable_traders_bootstrap_young_cities();
        assert!(!ai.traders_bootstrap_young_cities);
    }

    #[test]
    fn young_frontier_city_earns_bootstrap_premium_and_attracts_idle_trader() {
        let (g, cap, frontier, trader) = frontier_bootstrap_board();
        let domestic = g.trade_route_yields_from(0, frontier, cap);

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.young_city_trade_bootstrap_premium(&g, 0, Some(frontier), domestic),
            0.0,
            "off: no young-city bootstrap premium"
        );
        assert_eq!(
            off.trader_transfers_to_spaceport_or_wonder(&g, 0, trader, cap, GrandStrategy::Science),
            None,
            "off: idle Trader stays in mature capital"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_traders_bootstrap_young_cities();
        let premium = on.young_city_trade_bootstrap_premium(&g, 0, Some(frontier), domestic);
        assert!(
            premium > 10.0,
            "on: pop-1 frontier city internal route earns strong bootstrap premium, got {premium}"
        );
        assert_eq!(
            on.trader_transfers_to_spaceport_or_wonder(&g, 0, trader, cap, GrandStrategy::Science),
            Some(frontier),
            "on: idle Trader transfers from mature capital to young frontier city"
        );
    }
}
