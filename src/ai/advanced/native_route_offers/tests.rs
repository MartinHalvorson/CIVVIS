//! The route menu belongs to an origin and is a snapshot of an earlier board.

use super::*;
use crate::ai::advanced::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::TradeRoute;
use crate::rules::Yields;
use std::sync::Arc;

fn board() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(3, 42, 26, 115433, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let origin = g.found_city_for(0, (12, 10), None);
    let home = g.found_city_for(0, (16, 10), None);
    let abroad = g.found_city_for(1, (12, 6), None);
    g.record_contact(0, 1);
    g.turn = 72;
    g.current = 0;
    (g, origin, home, abroad)
}

fn offer(g: &mut Game, origin: u32, dest: u32) {
    Arc::make_mut(&mut g.observed_route_options).insert(
        (origin, dest),
        Yields {
            food: 1.0,
            production: 1.0,
            ..Default::default()
        },
    );
}

fn choices(g: &Game, origin: u32) -> Vec<u32> {
    destinations(g, 0, origin).map(|city| city.id).collect()
}

fn culture(g: &mut Game) -> AdvancedAi {
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 60.0);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_culture_routes_reach_every_rival();
    ai
}

#[cfg(any())]
fn viseu_takes_the_offered_domestic_route_before_an_unquoted_market() {
    let (mut g, origin, home, abroad) = board();
    offer(&mut g, origin, home);
    assert!(g.can_establish_trade_route(0, origin, abroad));
    let ai = culture(&mut g);
    assert!(ai
        .culture_route_claim(&g, 0, origin, GrandStrategy::Expansion)
        .is_none());
    assert_eq!(
        ai.best_trade_route_destination(&g, 0, origin, GrandStrategy::Expansion)
            .unwrap()
            .1,
        home
    );
}

#[cfg(any())]
fn culture_still_opens_an_offered_market_and_uses_the_ordinary_ranking_within_it() {
    let (mut g, origin, home, abroad) = board();
    let second = g.found_city_for(1, (16, 6), None);
    for dest in [abroad, home, second] {
        offer(&mut g, origin, dest);
    }
    Arc::make_mut(&mut g.observed_route_options)
        .get_mut(&(origin, second))
        .unwrap()
        .gold = 20.0;
    let ai = culture(&mut g);
    assert_eq!(
        ai.culture_route_claim(&g, 0, origin, GrandStrategy::Expansion)
            .unwrap()
            .1,
        second
    );
}

#[cfg(any())]
fn another_origin_and_an_empty_menu_leave_both_choices_open() {
    let (mut g, origin, home, abroad) = board();
    let original = choices(&g, origin);
    assert!(original.contains(&home) && original.contains(&abroad));
    offer(&mut g, home, abroad);
    assert_eq!(choices(&g, origin), original);
}

#[cfg(any())]
fn a_refused_or_already_used_pair_does_not_block_the_fallback() {
    let (mut g, origin, home, abroad) = board();
    offer(&mut g, origin, abroad);
    assert_eq!(choices(&g, origin), vec![abroad]);
    let refused = (g.cities[&origin].pos, g.cities[&abroad].pos);
    Arc::make_mut(&mut g.blocked_trade_routes).insert(refused);
    assert_eq!(choices(&g, origin), vec![home]);
    Arc::make_mut(&mut g.blocked_trade_routes).clear();
    g.routes.push(TradeRoute {
        origin: home,
        dest: abroad,
        owner: 0,
        ends: g.turn + 10,
    });
    // A different origin can still take this offer. Once it does,
    // the same entry in the frame's menu becomes stale for that origin.
    assert_eq!(choices(&g, origin), vec![abroad]);
    let ai = culture(&mut g);
    assert_eq!(
        ai.best_trade_route_destination(&g, 0, origin, GrandStrategy::Expansion)
            .unwrap()
            .1,
        abroad
    );
    g.routes.push(TradeRoute {
        origin,
        dest: abroad,
        owner: 0,
        ends: g.turn + 10,
    });
    assert_eq!(choices(&g, origin), vec![home]);
}

#[cfg(any())]
fn a_new_war_does_not_revive_an_unquoted_route_while_an_offer_remains() {
    let (mut g, origin, home, abroad) = board();
    let other = g.found_city_for(0, (8, 10), None);
    offer(&mut g, origin, home);
    offer(&mut g, origin, abroad);
    g.at_war.insert((0, 1));
    assert!(g.can_establish_trade_route(0, origin, other));
    assert_eq!(choices(&g, origin), vec![home]);
}
