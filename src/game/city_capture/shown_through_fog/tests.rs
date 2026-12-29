use super::*;

/// Seat 0 has seen the cities of seats 1 and 2 and sees neither now; 2 is at
/// war with both.
fn two_cities_in_the_fog() -> (Game, u32, u32) {
    let mut game = Game::new_full(3, 44, 26, 73_115, 200, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
        game.players[0].explored.insert(pos);
    }
    let home = game.place_city(0, (6, 12), None);
    let theirs = game.place_city(1, (20, 12), None);
    game.place_city(1, (20, 20), None);
    game.place_city(2, (32, 12), None);
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        game.record_contact(a, b);
    }
    game.at_war.insert((0, 2));
    game.at_war.insert((1, 2));
    game.cities.get_mut(&theirs).unwrap().pop = 4;
    game.refresh_player_visibility(0);
    let sight = game.player_visibility(0);
    assert!(!sight.contains(&game.cities[&theirs].pos));
    assert_eq!(game.players[0].remembered_cities[&theirs].owner, 1);
    (game, home, theirs)
}

#[cfg(any())]
fn a_city_that_falls_out_of_sight_flies_its_new_flag() {
    let (mut game, _, theirs) = two_cities_in_the_fog();
    let seen = game.players[0].remembered_cities[&theirs].clone();
    game.capture_city(theirs, 2);
    game.cities.get_mut(&theirs).unwrap().hp = 17;
    game.refresh_player_visibility(0);

    let memory = &game.players[0].remembered_cities[&theirs];
    assert_eq!((memory.owner, memory.occupied_from), (2, Some(1)));
    assert_eq!(memory.pop, game.cities[&theirs].pop);
    // The rest is as it was when the seat last looked.
    assert_eq!((memory.hp, memory.seen_turn), (seen.hp, seen.seen_turn));
    let view = game.player_decision_view(0);
    assert_eq!(view.cities[&theirs].owner, 2);
    assert!(view.is_at_war(0, view.cities[&theirs].owner));
}

#[cfg(any())]
fn a_seat_still_finds_the_city_it_lost_on_its_map() {
    let (mut game, home, _) = two_cities_in_the_fog();
    game.place_city(0, (6, 20), None);
    let lost = game.cities[&home].pos;
    game.capture_city(home, 2);
    game.refresh_player_visibility(0);
    assert!(!game.player_visibility(0).contains(&lost));
    let view = game.player_decision_view(0);
    assert_eq!(view.cities.get(&home).map(|city| city.owner), Some(2));
}

#[cfg(any())]
fn a_liberated_city_is_its_founders_again() {
    let (mut game, _, theirs) = two_cities_in_the_fog();
    game.capture_city(theirs, 2);
    game.do_keep_city(2, theirs).unwrap();
    game.capture_city(theirs, 0);
    game.do_liberate_city(0, theirs).unwrap();
    for seat in [0, 1, 2] {
        if let Some(memory) = game.players[seat].remembered_cities.get(&theirs) {
            assert_eq!(memory.owner, 1, "on the map of seat {seat}");
        }
    }
}

#[cfg(any())]
fn a_city_razed_out_of_sight_leaves_the_map() {
    let (mut game, _, theirs) = two_cities_in_the_fog();
    let pos = game.cities[&theirs].pos;
    game.cities.get_mut(&theirs).unwrap().is_capital = false;
    game.capture_city(theirs, 2);
    game.do_raze_city(2, theirs).unwrap();
    game.refresh_player_visibility(0);
    assert!(!game.players[0].remembered_cities.contains_key(&theirs));
    let view = game.player_decision_view(0);
    assert!(!view.cities.contains_key(&theirs));
    assert_eq!(view.city_at(pos), None);
}

#[cfg(any())]
fn a_city_on_ground_nobody_explored_stays_unknown() {
    let (mut game, _, theirs) = two_cities_in_the_fog();
    let pos = game.cities[&theirs].pos;
    game.players[0].explored.remove(&pos);
    game.players[0].remembered_cities.remove(&theirs);
    game.capture_city(theirs, 2);
    assert!(!game.players[0].remembered_cities.contains_key(&theirs));
}
