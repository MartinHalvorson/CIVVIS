use crate::game::Game;
use crate::hex;
use crate::Pos;

fn board() -> Game {
    let mut game = Game::new_full(2, 44, 26, 7, 200, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = "grassland".into();
        (tile.hills, tile.feature, tile.resource) = (false, None, None);
        tile.continent = Some(usize::from(
            hex::axial_to_offset(tile.pos.0, tile.pos.1).0 > 21,
        ));
    }
    game
}

/// A city of `pid`'s with `pop` Citizens.
fn city(game: &mut Game, pid: usize, col: i32, row: i32, pop: i32) -> u32 {
    let id = game.found_city_for(pid, hex::offset_to_axial(col, row), None);
    game.cities.get_mut(&id).unwrap().pop = pop;
    id
}

fn capital(game: &Game, pid: usize) -> Option<u32> {
    let with: Vec<u32> = game
        .player_city_ids(pid)
        .into_iter()
        .filter(|id| game.city_has_palace(&game.cities[id]))
        .collect();
    assert!(with.len() < 2, "{with:?}");
    assert_eq!(
        game.home_capital(pid).map(|city| city.id),
        with.first().copied()
    );
    with.first().copied()
}

#[test]
fn the_palace_goes_to_the_most_populous_city_and_stays_there() {
    let mut game = board();
    let first = city(&mut game, 0, 5, 5, 9);
    let small = city(&mut game, 0, 11, 5, 3);
    let large = city(&mut game, 0, 17, 5, 6);
    let as_large = city(&mut game, 0, 5, 12, 6);
    city(&mut game, 1, 30, 5, 4);
    assert_eq!(capital(&game, 0), Some(first));

    game.transfer_city(first, 1, true);
    assert_eq!(capital(&game, 0), Some(large));
    // The rival keeps the Capital it had.
    assert_ne!(capital(&game, 1), Some(first));

    // Neither growth nor another founding moves it, nor the first Capital taken
    // back, by force or as a gift.
    game.cities.get_mut(&small).unwrap().pop = 20;
    city(&mut game, 0, 11, 12, 30);
    assert_eq!(capital(&game, 0), Some(large));
    let mut given = game.clone();
    given.transfer_city(first, 0, false);
    assert_eq!(capital(&given, 0), Some(large));
    game.transfer_city(first, 0, true);
    assert_eq!(capital(&game, 0), Some(large));

    // A city lost that is not the Capital changes nothing.
    game.transfer_city(as_large, 1, true);
    assert_eq!(capital(&game, 0), Some(large));

    let saved = serde_json::to_string(&crate::protocol::save_value(&game).unwrap()).unwrap();
    let loaded: Game = serde_json::from_str(&saved).unwrap();
    assert_eq!(capital(&loaded, 0), Some(large));
}

#[test]
fn an_occupied_city_does_not_get_the_palace() {
    let mut game = board();
    let first = city(&mut game, 0, 5, 5, 9);
    let small = city(&mut game, 0, 11, 5, 2);
    let theirs = city(&mut game, 1, 30, 5, 9);
    let taken = city(&mut game, 1, 36, 5, 9);
    game.transfer_city(taken, 0, true);
    assert!(game.cities[&taken].occupied_from.is_some());

    let mut one_left = game.clone();
    one_left.transfer_city(first, 1, true);
    assert_eq!(capital(&one_left, 0), Some(small));

    // With nothing but an occupied city there is no Palace, and a new city does
    // not bring one.
    game.transfer_city(small, 1, true);
    game.transfer_city(first, 1, true);
    assert_eq!(game.player_city_ids(0), [taken]);
    assert_eq!(capital(&game, 0), None);
    let new = city(&mut game, 0, 17, 12, 1);
    assert_eq!(capital(&game, 0), None);
    assert!(!game.city_has_palace(&game.cities[&new]));
    assert_eq!(capital(&game, 1), Some(theirs));
}

#[test]
fn a_civilization_without_a_city_gets_its_palace_with_the_next() {
    let mut game = board();
    let first = city(&mut game, 0, 5, 5, 3);
    city(&mut game, 1, 30, 5, 4);
    game.transfer_city(first, 1, true);
    game.transfer_city(first, 0, false);
    assert_eq!(capital(&game, 0), Some(first));
}

/// What a leader's rule measures from is the Capital there is now, and never a
/// city in other hands. The home continent is the first city's for good.
#[test]
fn the_home_continent_stays_when_the_palace_moves() {
    let mut game = board();
    let first = city(&mut game, 0, 5, 5, 9);
    let abroad = city(&mut game, 0, 30, 12, 6);
    city(&mut game, 1, 30, 5, 4);
    assert_eq!(game.home_continent(0), Some(0));
    game.transfer_city(first, 1, true);
    assert_eq!(capital(&game, 0), Some(abroad));
    assert_eq!(game.home_continent(0), Some(0));
    let abroad: Pos = game.cities[&abroad].pos;
    assert!(game.on_foreign_continent(0, abroad));
    assert!(!game.on_home_continent(0, abroad));
}

#[test]
fn the_free_cities_have_no_palace() {
    let mut game = board();
    city(&mut game, 0, 5, 5, 9);
    let rebels = city(&mut game, 0, 11, 5, 3);
    game.players[1].is_free_city = true;
    game.transfer_city(rebels, 1, false);
    assert_eq!(capital(&game, 1), None);
}
