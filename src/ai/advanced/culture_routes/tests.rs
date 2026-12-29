use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::game::Action;
use std::sync::Arc;

/// Three majors with a city each; seat 0 already runs a route to rival 1.
fn three_cities(tourism: f64) -> (Game, u32, u32, u32) {
    let mut game = Game::new_full(3, 18, 10, 79_001, 200, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.current = 0;
    game.record_contact(0, 1);
    game.record_contact(0, 2);
    let origin = game.player_city_ids(0)[0];
    let connected = game.player_city_ids(1)[0];
    let unconnected = game.player_city_ids(2)[0];
    game.routes.push(crate::game::TradeRoute {
        origin,
        dest: connected,
        owner: 0,
        ends: 30,
    });
    Arc::make_mut(&mut game.observed_tourism_per_turn).insert(0, tourism);
    (game, origin, connected, unconnected)
}

fn culture_seat(enabled: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    if enabled {
        ai.enable_culture_routes_reach_every_rival();
    }
    ai
}

#[cfg(any())]
fn a_trader_goes_to_the_rival_without_our_route() {
    let (game, origin, _, unconnected) = three_cities(60.0);
    assert!(game.can_establish_trade_route(0, origin, unconnected));

    let claim = culture_seat(true).culture_route_claim(&game, 0, origin, GrandStrategy::Expansion);

    assert_eq!(claim.map(|(_, city)| city), Some(unconnected));
}

#[cfg(any())]
fn the_rival_holding_more_domestic_tourists_comes_first() {
    let (mut game, origin, connected, unconnected) = three_cities(60.0);
    game.routes.clear();
    game.players[1].culture_lifetime = 9_000.0;
    game.players[2].culture_lifetime = 1_000.0;
    assert!(game.can_establish_trade_route(0, origin, connected));
    assert!(game.can_establish_trade_route(0, origin, unconnected));

    let claim = culture_seat(true).culture_route_claim(&game, 0, origin, GrandStrategy::Expansion);

    assert_eq!(claim.map(|(_, city)| city), Some(connected));
}

#[cfg(any())]
fn off_or_below_the_floor_or_off_the_culture_lane_nothing_is_claimed() {
    let (game, origin, _, _) = three_cities(60.0);
    assert_eq!(
        culture_seat(false).culture_route_claim(&game, 0, origin, GrandStrategy::Expansion),
        None
    );
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_culture_routes_reach_every_rival();
    assert_eq!(
        science.culture_route_claim(&game, 0, origin, GrandStrategy::Expansion),
        None
    );

    let (low, origin, _, _) = three_cities(CULTURE_ROUTE_TOURISM_FLOOR - 1.0);
    assert_eq!(
        culture_seat(true).culture_route_claim(&low, 0, origin, GrandStrategy::Expansion),
        None
    );
}

#[cfg(any())]
fn every_rival_covered_leaves_the_trader_to_its_usual_route() {
    let (mut game, origin, _, unconnected) = three_cities(60.0);
    game.routes.push(crate::game::TradeRoute {
        origin,
        dest: unconnected,
        owner: 0,
        ends: 30,
    });

    assert_eq!(
        culture_seat(true).culture_route_claim(&game, 0, origin, GrandStrategy::Expansion),
        None
    );
}

#[cfg(any())]
fn large_no_barbarians_planning_keeps_culture_routes_opt_in() {
    let mut g = Game::new_full(6, 74, 46, 79_002, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    let origin = g.found_city_for(0, (10, 10), None);
    let connected = g.found_city_for(1, (16, 10), None);
    let unconnected = g.found_city_for(2, (16, 14), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.routes.push(crate::game::TradeRoute {
        origin,
        dest: connected,
        owner: 0,
        ends: 30,
    });
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 60.0);
    assert!(g.can_establish_trade_route(0, origin, unconnected));

    let ai = culture_seat(false);
    assert!(!ai.culture_routes_reach_every_rival);
    assert_eq!(
        ai.culture_route_claim(&g, 0, origin, GrandStrategy::Expansion),
        None,
        "large No-Barbarians boards keep culture-routes-reach-every-rival opt-in to protect domestic trade"
    );

    // Explicit opt-in still claims the uncovered rival.
    assert_eq!(
        culture_seat(true)
            .culture_route_claim(&g, 0, origin, GrandStrategy::Expansion)
            .map(|(_, city)| city),
        Some(unconnected)
    );
}

#[cfg(any())]
fn idle_culture_trader_transfers_to_reach_uncovered_major_while_legacy_stays_put() {
    let mut g = Game::new_full(3, 56, 20, 79_003, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    let home = g.found_city_for(0, (4, 10), None);
    let border = g.found_city_for(0, (24, 10), None);
    let covered = g.found_city_for(1, (10, 10), None);
    let uncovered = g.found_city_for(2, (32, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.routes.push(crate::game::TradeRoute {
        origin: home,
        dest: covered,
        owner: 0,
        ends: 30,
    });
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 80.0);
    assert!(
        !g.can_establish_trade_route(0, home, uncovered),
        "home must be out of land trade range of uncovered rival"
    );
    assert!(
        g.can_establish_trade_route(0, border, uncovered),
        "border city must reach uncovered rival"
    );
    let uid = g.spawn_unit("trader", 0, g.cities[&home].pos);

    let planning = culture_seat(true);
    let mut legacy = AdvancedAi::legacy();
    legacy.victory_target = Some(VictoryTarget::Culture);
    legacy.enable_culture_routes_reach_every_rival();

    assert_eq!(
        planning.trader_transfers_for_culture_market(&g, 0, uid, home, GrandStrategy::Culture),
        Some(border),
        "planning Culture Trader should transfer to border city reaching uncovered major"
    );
    assert_eq!(
        legacy.trader_transfers_for_culture_market(&g, 0, uid, home, GrandStrategy::Culture),
        None,
        "frozen legacy does not transfer Culture Trader"
    );
}
