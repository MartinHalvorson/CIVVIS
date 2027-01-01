//! Where a Trader is, who may stop it and what that pays
//! (`docs/FIDELITY.md`, "Plundered Trade Routes").

use super::*;

/// Open grassland at Online speed. Player 0 has two cities four tiles apart and
/// a Trader in the first; player 1 is at war with player 0.
fn road() -> (Game, [u32; 2], u32) {
    let mut game = Game::new_full(2, 32, 20, 742_407, 250, 0, false);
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
    let cities = [(6, 10), (10, 10)].map(|pos| game.place_city(0, pos, None));
    game.players[0].civics.insert(crate::name!("foreign_trade"));
    game.at_war.insert((0, 1));
    let trader = game.spawn_test_unit("trader", 0, (6, 10));
    (game, cities, trader)
}

/// Who acts now, as `Game::do_end_turn` leaves it.
fn when(game: &mut Game, turn: u32, player: usize) {
    game.turn = turn;
    game.current = player;
}

fn plunder(unit: u32) -> Action {
    Action::PlunderTradeRoute { unit }
}

#[test]
fn a_trader_walks_a_tile_a_turn_out_and_home_again() {
    let (mut game, cities, trader) = road();
    game.do_trade_route(0, trader, cities[1]).unwrap();
    assert_eq!(game.routes[0].ends, 76, "two round trips of four tiles");
    let route = game.routes[0].clone();
    let mut seen = Vec::new();
    for turn in 60..76 {
        when(&mut game, turn, 0);
        let before = game.trader_position(&route).unwrap();
        game.traders_step(0);
        when(&mut game, turn, 1);
        let after = game.trader_position(&route).unwrap();
        assert_eq!(game.wdist(before, after), 1, "one step as its owner ends");
        let trail = game.chronicle.unit_move_trails.last().unwrap();
        assert_eq!((trail.unit, trail.owner, trail.turn), (trader, 0, turn));
        assert_eq!(trail.path, [before, after]);
        seen.push(game.wdist((6, 10), after));
    }
    let trip = [1, 2, 3, 4, 3, 2, 1, 0];
    assert_eq!(seen, [trip, trip].concat());
}

#[test]
fn the_trader_keeps_its_trail_across_a_save_and_out_of_enemy_fog() {
    let (mut game, cities, trader) = road();
    game.do_trade_route(0, trader, cities[1]).unwrap();
    game.traders_step(0);
    when(&mut game, 61, 0);
    let saved = serde_json::to_string(&game).unwrap();
    let mut loaded: Game = serde_json::from_str(&saved).unwrap();
    loaded.traders_step(0);
    let own = crate::obs::observation_player_view(&loaded, 0);
    let enemy = crate::obs::observation_player_view(&loaded, 1);
    let trails = own["unit_move_trails"].as_array().unwrap();
    assert_eq!(trails.len(), 2);
    assert!(trails.iter().all(|trail| trail["unit"] == trader));
    assert_eq!(trails[0]["path"][1], trails[1]["path"][0]);
    assert_eq!(enemy["unit_move_trails"], serde_json::json!([]));
}

#[test]
fn a_route_lasts_whole_trips_of_the_road_and_not_of_the_line() {
    let (mut game, cities, trader) = road();
    // A mountain in the way: five tiles each way and not four.
    game.map.tiles.get_mut(&(8, 10)).unwrap().terrain = crate::name!("mountain");
    game.do_trade_route(0, trader, cities[1]).unwrap();
    assert_eq!(game.route_ways[0].tiles.len(), 5);
    assert_eq!(game.routes[0].ends, 80);
    let route = game.routes[0].clone();
    when(&mut game, 80, 0);
    assert_eq!(game.trader_position(&route), Some((6, 10)));
}

/// The road comes with the Trader, a tile a turn, and a later era's over it on
/// the way home. Hills cost 2 and flat ground 1, so the way goes round them.
#[test]
fn a_trader_lays_the_road_as_it_goes_and_round_the_hills() {
    let (mut game, cities, trader) = road();
    let hills = [(7, 10), (8, 10), (9, 10)];
    for pos in hills {
        game.map.tiles.get_mut(&pos).unwrap().hills = true;
    }
    game.do_trade_route(0, trader, cities[1]).unwrap();
    let way = game.route_ways[0].tiles.clone();
    assert_eq!(
        way.len(),
        5,
        "one tile more, and one movement less: {way:?}"
    );
    assert!(way.iter().all(|pos| !hills.contains(pos)));
    assert_eq!(game.routes[0].ends, 80, "two round trips of five tiles");
    let laid = |game: &Game| {
        way.iter()
            .filter(|pos| game.map.tiles[pos].road > 0)
            .count()
    };
    assert_eq!(laid(&game), 0);
    for steps in 1..=5 {
        when(&mut game, 59 + steps, 0);
        game.traders_step(0);
        assert_eq!(laid(&game), steps as usize);
        assert_eq!(game.map.tiles[&way[steps as usize - 1]].road, 1);
    }
    game.players[0]
        .techs
        .insert(crate::name!("horseback_riding"));
    assert_eq!(game.road_level_for(0), 2);
    when(&mut game, 65, 0);
    game.traders_step(0);
    assert_eq!(game.map.tiles[&way[3]].road, 2);
    assert_eq!(game.map.tiles[&way[2]].road, 1);
    // Under a road hills cost no more than flat ground.
    for pos in hills {
        game.map.tiles.get_mut(&pos).unwrap().road = 1;
    }
    let direct = game.trade_route_way(0, (6, 10), (10, 10)).unwrap();
    assert_eq!(direct.tiles[..], [hills[0], hills[1], hills[2], (10, 10)]);
}

#[test]
fn a_raider_ends_every_route_on_its_tile_and_its_own_turn() {
    let (mut game, cities, trader) = road();
    let other = game.spawn_test_unit("trader", 0, (10, 10));
    game.players[0].counters.insert("trade_capacity".into(), 9);
    std::sync::Arc::make_mut(&mut game.observed_trade_capacity).insert(0, 9);
    game.do_trade_route(0, trader, cities[1]).unwrap();
    game.do_trade_route(0, other, cities[0]).unwrap();
    // Two turns on, the two meet half way.
    when(&mut game, 61, 1);
    let raider = game.spawn_test_unit("horseman", 1, (8, 10));
    let bystander = game.spawn_test_unit("warrior", 1, (8, 12));
    let gold = game.players[1].gold;
    assert!(game.legal_actions(1).contains(&plunder(raider)));
    assert!(!game.legal_actions(1).contains(&plunder(bystander)));
    game.apply(1, &plunder(raider)).unwrap();
    assert!(game.routes.is_empty());
    assert_eq!(game.players[1].gold, gold + 100.0, "50 for each");
    assert_eq!(game.units[&raider].moves_left, 0.0);
    assert!(
        !game.units.values().any(|unit| unit.kind == "trader"),
        "a plundered Trader does not come home"
    );
    assert!(game.apply(1, &plunder(raider)).is_err());
}

#[test]
fn only_a_combat_unit_at_war_may_plunder() {
    let (mut game, cities, trader) = road();
    game.do_trade_route(0, trader, cities[1]).unwrap();
    when(&mut game, 60, 1);
    let builder = game.spawn_test_unit("builder", 1, (7, 10));
    assert!(game.apply(1, &plunder(builder)).is_err());
    game.remove_unit(builder);
    let warrior = game.spawn_test_unit("warrior", 1, (7, 10));
    let mut peace = game.clone();
    peace.at_war.remove(&(0, 1));
    assert!(peace.apply(1, &plunder(warrior)).is_err());
    let mut later = game.clone();
    when(&mut later, 61, 1);
    assert!(later.apply(1, &plunder(warrior)).is_err(), "it walked on");
    game.apply(1, &plunder(warrior)).unwrap();
}

/// Five for a point of the route's Gold and ten for any other, on Online.
#[test]
fn the_pay_is_the_routes_yields_and_never_under_fifty() {
    let (mut game, cities, trader) = road();
    game.do_trade_route(0, trader, cities[1]).unwrap();
    let route = game.routes[0].clone();
    let raider = game.spawn_test_unit("warrior", 1, (7, 10));
    let raider = game.units[&raider].clone();
    let least = game.plunder_gold(1, &raider, &route);
    assert_eq!(least, 50.0);
    let mut slow = game.clone();
    slow.game_speed = GameSpeed::Standard;
    let few = slow.whole_route_yields(&route);
    let points =
        few.gold + 2.0 * (few.food + few.production + few.science + few.culture + few.faith);
    assert_eq!(
        slow.plunder_gold(1, &raider, &route),
        (10.0 * points).max(50.0),
        "the least is 50 at every speed"
    );
    for (district, pos) in [("campus", (11, 10)), ("holy_site", (10, 11))] {
        let tile = game.map.tiles.get_mut(&pos).unwrap();
        tile.district = Some(Name::new(district));
        tile.owner_city = Some(cities[1]);
        let city = game.cities.get_mut(&cities[1]).unwrap();
        city.districts.insert(Name::new(district), pos);
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }
    game.players[0]
        .policies
        .insert(crate::name!("collectivization"));
    let paid = game.whole_route_yields(&route);
    let others = paid.food + paid.production + paid.science + paid.culture + paid.faith;
    let pay = game.plunder_gold(1, &raider, &route);
    assert!(others > 5.0, "{paid:?}");
    assert_eq!(pay, 5.0 * paid.gold + 10.0 * others);
    // `b5a668` in the shipped library: half of 20 turns at the game's speed for a
    // point of Gold, in whole numbers.
    for (speed, each) in [
        (GameSpeed::Quick, 6.0),
        (GameSpeed::Standard, 10.0),
        (GameSpeed::Epic, 15.0),
        (GameSpeed::Marathon, 30.0),
    ] {
        let mut game = game.clone();
        game.game_speed = speed;
        let pay = game.plunder_gold(1, &raider, &route);
        assert_eq!(pay, each * (paid.gold + 2.0 * others), "{speed:?}");
    }
    assert_eq!(game.routes.len(), 1, "pricing leaves the routes alone");

    game.players[1].policies.insert(crate::name!("total_war"));
    assert_eq!(game.plunder_gold(1, &raider, &route), (1.5 * pay).floor());
    // Francis Drake's half as much again is for ships.
    game.players[1]
        .counters
        .insert("great_person:naval_trade_plunder_pct".into(), 50);
    assert_eq!(game.plunder_gold(1, &raider, &route), (1.5 * pay).floor());
    let galley = Unit {
        kind: crate::name!("galley"),
        ..raider.clone()
    };
    assert_eq!(game.plunder_gold(1, &galley, &route), 2.0 * pay);
}

#[test]
fn some_traders_cannot_be_plundered() {
    let (mut game, cities, trader) = road();
    game.do_trade_route(0, trader, cities[1]).unwrap();
    when(&mut game, 60, 1);
    assert_eq!(game.traders_open_to(1), [(7, 10)]);

    let mut golden = game.clone();
    golden.players[0].age = "golden".into();
    golden.players[0]
        .dedications
        .insert("reform_the_coinage".into());
    assert!(golden.traders_open_to(1).is_empty());

    // Mali's cavalry guards Traders on land and Phoenicia's Biremes at sea,
    // each out to four tiles.
    for (guard, pos, safe) in [
        ("mandekalu_cavalry", (11, 10), true),
        ("mandekalu_cavalry", (12, 10), false),
        ("bireme", (7, 12), false),
    ] {
        let mut guarded = game.clone();
        guarded.spawn_test_unit(guard, 0, pos);
        assert_eq!(guarded.traders_open_to(1).is_empty(), safe, "{guard}");
    }
    let mut at_sea = game.clone();
    at_sea.map.tiles.get_mut(&(7, 10)).unwrap().terrain = crate::name!("coast");
    assert_eq!(at_sea.traders_open_to(1).len(), 1);
    let sea_raider = at_sea.spawn_test_unit("galley", 1, (7, 10));
    assert!(at_sea.can_plunder_trade_route(1, &at_sea.units[&sea_raider]));
    at_sea.spawn_test_unit("bireme", 0, (7, 12));
    assert!(at_sea.traders_open_to(1).is_empty());
    assert!(!at_sea.can_plunder_trade_route(1, &at_sea.units[&sea_raider]));
}

/// `LETTEROFMARQUE_PLUNDER_BONUS`: twice the Gold, for a land unit too.
#[test]
fn letters_of_marque_doubles_what_a_plundered_route_pays() {
    let gold = |card: Option<&str>| {
        let (mut game, cities, trader) = road();
        if let Some(card) = card {
            game.players[1]
                .policies
                .insert(crate::name::Name::new(card));
        }
        game.do_trade_route(0, trader, cities[1]).unwrap();
        let route = game.routes[0].clone();
        when(&mut game, 62, 1);
        let at = game.trader_position(&route).unwrap();
        let raider = game.spawn_test_unit("horseman", 1, at);
        let before = game.players[1].gold;
        game.apply(1, &plunder(raider)).unwrap();
        game.players[1].gold - before
    };
    assert!(gold(None) > 0.0);
    assert_eq!(gold(Some("letters_of_marque")), 2.0 * gold(None));
}
