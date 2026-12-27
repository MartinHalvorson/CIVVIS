use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::HostUnitFacts;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// Two cities of ours, `wonder` with a points wonder at the head of its queue
/// and `other` with an idle Trader, and one foreign city both can trade with.
struct Board {
    g: Game,
    wonder: u32,
    other: u32,
    foreign: u32,
    trader: u32,
}

fn production(amount: f64) -> Yields {
    Yields {
        production: amount,
        ..Yields::default()
    }
}

fn gold(amount: f64) -> Yields {
    Yields {
        gold: amount,
        ..Yields::default()
    }
}

fn board() -> Board {
    let mut g = Game::new(3, 24, 16, 9_143_567, 250, 0);
    g.game_speed = GameSpeed::Online;
    for pid in 0..3 {
        let pos = g.units[&g.player_unit_ids(pid)[0]].pos;
        g.found_city_for(pid, pos, None);
    }
    let wonder = g.player_city_ids(0)[0];
    let foreign = g.player_city_ids(1)[0];
    let other = g.player_city_ids(2)[0];
    g.cities.get_mut(&other).unwrap().owner = 0;
    g.record_contact(0, 1);
    g.turn = 120;
    g.current = 0;
    g.players[0].gold = 500.0;
    g.players[0].gold_per_turn = 5.0;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    // The Statue needs a Harbor and a coast; the Potala Palace needs a hill
    // beside a mountain and pays the same kind of points, so the board can
    // carry it anywhere.
    let home = g.cities[&wonder].pos;
    let site = g.nbrs(home)[0];
    let peak = g.nbrs(site).into_iter().find(|pos| *pos != home).unwrap();
    {
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.hills = true;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.owner_city = Some(wonder);
    }
    g.map.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
    let land = &mut g.cities.get_mut(&wonder).unwrap().owned_tiles;
    if !land.contains(&site) {
        land.push(site);
    }
    g.players[0].techs.insert(crate::name!("astronomy"));
    let item = Item::Wonder {
        wonder: crate::name!("potala_palace"),
        pos: site,
    };
    g.apply(0, &Action::Produce { city: wonder, item })
        .expect("the board's wonder is legal");
    let trader = g.spawn_unit("trader", 0, g.cities[&other].pos);
    Arc::make_mut(&mut g.observed_route_options).extend([
        ((wonder, foreign), production(4.0)),
        ((other, foreign), gold(6.0)),
    ]);
    Board {
        g,
        wonder,
        other,
        foreign,
        trader,
    }
}

fn plain() -> AdvancedAi {
    AdvancedAi::targeting(VictoryTarget::Diplomacy)
}

fn seat() -> AdvancedAi {
    let mut ai = plain();
    ai.enable_statue_city_starts_the_routes();
    ai
}

fn native(board: &mut Board) {
    Arc::make_mut(&mut board.g.host_unit_facts).insert(
        board.trader,
        HostUnitFacts {
            civ6_id: Some(1000),
            ..Default::default()
        },
    );
}

#[cfg(any())]
fn the_gene_is_an_independent_reversible_opt_in() {
    opt_in_off_in_both_controllers("statue-city-starts-the-routes", |ai| {
        ai.statue_city_starts_the_routes
    });
}

#[cfg(any())]
fn only_a_production_route_out_of_the_wonder_city_earns_the_premium() {
    let Board {
        mut g,
        wonder,
        other,
        ..
    } = board();
    let paid = |ai: &AdvancedAi, g: &Game, origin, yields| {
        ai.points_wonder_route_premium(g, 0, origin, yields)
    };
    let ai = seat();
    assert!(paid(&ai, &g, Some(wonder), production(4.0)) > 0.0);
    assert_eq!(paid(&ai, &g, Some(wonder), gold(4.0)), 0.0);
    assert_eq!(paid(&ai, &g, Some(other), production(4.0)), 0.0);
    assert_eq!(paid(&ai, &g, None, production(4.0)), 0.0);
    assert_eq!(paid(&plain(), &g, Some(wonder), production(4.0)), 0.0);
    // A city under attack calls nobody.
    let mut attacked = g.clone();
    attacked.cities.get_mut(&wonder).unwrap().last_attacked = g.turn;
    assert_eq!(paid(&ai, &attacked, Some(wonder), production(4.0)), 0.0);
    // Points that win nothing are not worth a route.
    g.victory_conditions.diplomatic = false;
    assert_eq!(paid(&ai, &g, Some(wonder), production(4.0)), 0.0);
}

#[cfg(any())]
fn the_host_moves_an_idle_trader_to_the_wonder_city() {
    let mut board = board();
    let (wonder, foreign, trader) = (board.wonder, board.foreign, board.trader);
    let ask = |ai: &AdvancedAi, g: &Game| ai.native_wonder_trade_origin(g, 0, trader, foreign);
    assert_eq!(ask(&seat(), &board.g), None, "not a Trader the host holds");
    native(&mut board);
    assert_eq!(ask(&seat(), &board.g), Some(wonder));
    assert_eq!(ask(&plain(), &board.g), None);
    // Standing in the wonder's city already, it starts its route there.
    board.g.units.get_mut(&trader).unwrap().pos = board.g.cities[&wonder].pos;
    assert_eq!(ask(&seat(), &board.g), None);
}

#[cfg(any())]
fn an_idle_trader_transfers_and_then_starts_its_route_there() {
    let board = board();
    let trader = board.trader;
    let origin_of_the_route = |ai: &AdvancedAi| {
        let mut g = board.g.clone();
        assert!(ai.advanced_trader_step(&mut g, 0, trader, GrandStrategy::Diplomacy));
        if let Some(unit) = g.units.get_mut(&trader) {
            assert_eq!(g.cities[&board.wonder].pos, unit.pos);
            assert_eq!(unit.moves_left, 0.0, "the transfer takes the turn");
            unit.moves_left = 2.0;
            assert!(ai.advanced_trader_step(&mut g, 0, trader, GrandStrategy::Diplomacy));
        }
        g.routes.last().map(|route| route.origin)
    };
    assert_eq!(origin_of_the_route(&plain()), Some(board.other));
    assert_eq!(origin_of_the_route(&seat()), Some(board.wonder));
}

#[cfg(any())]
fn a_richer_route_from_here_keeps_the_trader() {
    let mut board = board();
    native(&mut board);
    Arc::make_mut(&mut board.g.observed_route_options)
        .insert((board.other, board.foreign), gold(400.0));
    assert_eq!(
        seat().native_wonder_trade_origin(&board.g, 0, board.trader, board.foreign),
        None
    );
}

#[cfg(any())]
fn a_trader_in_the_wonder_city_takes_the_production_route() {
    let mut board = board();
    let (home, friend, foreign) = (board.wonder, board.other, board.foreign);
    let best = |ai: &AdvancedAi, g: &Game| {
        ai.best_trade_route_destination(g, 0, home, GrandStrategy::Diplomacy)
            .map(|(_, city)| city)
    };
    Arc::make_mut(&mut board.g.observed_route_options).insert((home, friend), production(4.0));
    // The least Gold abroad that beats four Production at home without the
    // gene loses to it with the gene on.
    let sold = (1..400).any(|amount| {
        Arc::make_mut(&mut board.g.observed_route_options)
            .insert((home, foreign), gold(f64::from(amount)));
        best(&plain(), &board.g) == Some(foreign)
    });
    assert!(sold, "some amount of Gold wins without the gene");
    assert_eq!(best(&seat(), &board.g), Some(friend));
}

#[cfg(any())]
fn the_wonder_leaving_the_queue_ends_the_call() {
    let mut board = board();
    native(&mut board);
    let wonder = board.wonder;
    board.g.cities.get_mut(&wonder).unwrap().queue.clear();
    assert_eq!(
        seat().native_wonder_trade_origin(&board.g, 0, board.trader, board.foreign),
        None
    );
}
