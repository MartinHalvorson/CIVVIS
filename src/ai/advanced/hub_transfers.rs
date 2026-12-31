//! EXPERIMENT: a Trader moves to the city from which its route is worth most.
//!
//! A city sends one route to each destination and its Trader comes home to it, so of two
//! Traders in one city only one can serve the hub. The league's players transfer the other
//! to a city that sends none there yet. Ours moved for a Wonder or a launch alone: with the
//! title for incoming routes in hand at turn 80, 1.7 of 5 routes at home reached its city.
//! Dealt by the coin `exp_hub`, together with that title.

use super::*;

/// How much more the route must be worth: the move costs the Trader its turn.
const WORTH_THE_TURN: f64 = 1.15;

impl AdvancedAi {
    /// The city an idle Trader in `from` starts from instead, or `None` where it stands well.
    pub(super) fn trader_transfers_to_a_better_start(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        from: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !g.players[pid].counters.contains_key("exp_hub") || g.host_unit_facts.contains_key(&uid)
        {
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
mod tests {
    use super::*;

    #[test]
    fn the_second_trader_moves_to_a_city_that_sends_the_hub_nothing() {
        let mut g = Game::new_full(1, 24, 16, 43_252_003, 150, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let home = g.found_city_for(0, (5, 4), None);
        let second = g.found_city_for(0, (5, 9), None);
        let hub = g.found_city_for(0, (10, 6), None);
        for (district, pos) in [("campus", (11, 6)), ("industrial_zone", (9, 6))] {
            let district = crate::name::Name::new(district);
            let tile = g.map.tiles.get_mut(&pos).unwrap();
            tile.owner_city = Some(hub);
            tile.district = Some(district);
            let city = g.cities.get_mut(&hub).unwrap();
            city.districts.insert(district, pos);
        }
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.current = 0;
        let trader = g.spawn_unit("trader", 0, (5, 4));
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let moves = |g: &Game| {
            ai.trader_transfers_to_a_better_start(g, 0, trader, home, GrandStrategy::Science)
        };
        let goes = |g: &Game, from: u32| {
            (ai.best_trade_route_destination(g, 0, from, GrandStrategy::Science))
                .map(|(_, dest)| dest)
        };
        g.players[0].counters.insert("exp_hub".to_string(), 1);
        assert_eq!(goes(&g, home), Some(hub));
        assert_eq!(moves(&g), None, "its own city can serve the hub");
        g.routes.push(crate::game::TradeRoute {
            origin: home,
            dest: hub,
            owner: 0,
            ends: g.turn + 30,
        });
        assert_eq!(goes(&g, home), Some(second));
        assert_eq!(moves(&g), Some(second));
        g.players[0].counters.remove("exp_hub");
        assert_eq!(moves(&g), None, "only by the coin");
    }
}
