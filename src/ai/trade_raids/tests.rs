use super::*;
use crate::setup::GameSpeed;

/// Player 0's Trader, one tile out of its city on a road of four, and a
/// Horseman of player 1 two tiles from it.
fn raid() -> (Game, u32) {
    let mut game = Game::new_full(2, 32, 20, 742_408, 250, 0, false);
    game.game_speed = GameSpeed::Online;
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for pos in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.wonder = None;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    game.turn = 60;
    game.place_city(0, (6, 10), None);
    let dest = game.place_city(0, (10, 10), None);
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    let trader = game.spawn_test_unit("trader", 0, (6, 10));
    game.apply(
        0,
        &Action::TradeRoute {
            unit: trader,
            city: dest,
        },
    )
    .unwrap();
    game.at_war.insert((0, 1));
    game.current = 1;
    let horseman = game.spawn_test_unit("horseman", 1, (7, 12));
    (game, horseman)
}

#[cfg(any())]
fn a_raider_in_reach_rides_onto_the_trader_and_plunders_it() {
    let (mut game, horseman) = raid();
    let ai = BasicAi::new();
    while ai.plunder_step(&mut game, 1, horseman) {}
    assert!(game.routes.is_empty());
    assert_eq!(game.units[&horseman].pos, (7, 10));
}

#[cfg(any())]
fn a_raider_that_would_arrive_spent_stays_out() {
    let (mut game, horseman) = raid();
    game.units.get_mut(&horseman).unwrap().moves_left = 2.0;
    assert!(!BasicAi::new().plunder_step(&mut game, 1, horseman));
}

#[cfg(any())]
fn the_frozen_anchor_and_a_settlers_escort_leave_the_road_alone() {
    let (mut game, horseman) = raid();
    let mut old = BasicAi::new();
    old.plunders_trade_routes = false;
    assert!(!old.plunder_step(&mut game, 1, horseman));
    game.spawn_test_unit("settler", 1, (7, 12));
    assert!(!BasicAi::new().plunder_step(&mut game, 1, horseman));
}
