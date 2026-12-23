//! `CanRetreatWhenCaptured` civilians (`UNIT_ROCK_BAND`, `UNIT_ARCHAEOLOGIST`,
//! `UNIT_NATURALIST`) retreat to their owner's nearest friendly city when an
//! enemy military unit enters their tile, matching Civ VI
//! `DLC/Expansion2/Data/Expansion2_Units.xml:42` and
//! `Base/Assets/Gameplay/Data/Units.xml:759,770`.

use super::*;

fn flat_board(width: i32, height: i32) -> Game {
    let mut game = Game::new_full(2, width, height, 105_513, 250, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.wonder = None;
        tile.improvement = None;
        tile.district = None;
        tile.river_edges = [false; 6];
        tile.cliff_edges = [false; 6];
    }
    game.at_war.clear();
    game.at_war.insert((0, 1));
    game
}

#[cfg(any())]
fn embarked_rock_band_retreats_to_nearest_friendly_city_on_naval_capture() {
    let mut game = flat_board(16, 10);
    for pos in [(1, 2), (2, 2), (3, 2)] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    game.players[1].techs.insert(crate::name!("shipbuilding"));
    let near_city = (5, 2);
    let far_city = (10, 2);
    game.place_city(1, near_city, None);
    game.place_city(1, far_city, None);

    let galley = game.spawn_test_unit("galley", 0, (1, 2));
    let band = game.spawn_test_unit("rock_band", 1, (2, 2));

    game.apply(
        0,
        &Action::Move {
            unit: galley,
            to: (2, 2),
        },
    )
    .expect("galley should enter embarked rock band plot");

    assert_eq!(game.units[&galley].pos, (2, 2));
    assert!(
        game.units[&galley].moves_left > 0.0,
        "galley retains remaining movement after pushing the rock band back"
    );
    let retreated = game
        .units
        .get(&band)
        .expect("rock band survives capture by retreating");
    assert_eq!(retreated.owner, 1);
    assert_eq!(retreated.pos, near_city);
    assert_eq!(retreated.moves_left, 0.0);
    assert_eq!(game.players[0].combat_ledger.units_killed, 0);
}

#[cfg(any())]
fn retreating_civilians_skip_occupied_city_center_and_preserve_regular_captures() {
    let mut game = flat_board(16, 10);
    let near_city = (6, 2);
    let far_city = (10, 5);
    game.place_city(1, near_city, None);
    game.place_city(1, far_city, None);
    // Occupy the nearer city's civilian layer with another friendly Builder.
    let _city_builder = game.spawn_test_unit("builder", 1, near_city);

    let knight = game.spawn_test_unit("knight", 0, (2, 2));
    let naturalist = game.spawn_test_unit("naturalist", 1, (3, 2));
    let archaeologist = game.spawn_test_unit("archaeologist", 1, (4, 2));

    game.apply(
        0,
        &Action::Move {
            unit: knight,
            to: (3, 2),
        },
    )
    .unwrap();
    assert_eq!(game.units[&naturalist].owner, 1);
    assert_eq!(
        game.units[&naturalist].pos, far_city,
        "retreats to the next open friendly city center when the nearest is occupied"
    );

    game.apply(
        0,
        &Action::Move {
            unit: knight,
            to: (4, 2),
        },
    )
    .unwrap();
    assert_eq!(game.units[&archaeologist].owner, 1);
    assert!(
        game.nbrs(near_city).contains(&game.units[&archaeologist].pos),
        "when all friendly centers hold civilians, retreats onto an open tile beside the nearest city"
    );

    // Ordinary builders still transfer ownership and support units are still destroyed.
    let enemy_builder = game.spawn_test_unit("builder", 1, (4, 3));
    let enemy_ram = game.spawn_test_unit("battering_ram", 1, (4, 4));
    game.units.get_mut(&knight).unwrap().moves_left = 4.0;
    game.apply(
        0,
        &Action::Move {
            unit: knight,
            to: (4, 3),
        },
    )
    .unwrap();
    assert_eq!(game.units[&enemy_builder].owner, 0);
    game.apply(
        0,
        &Action::Move {
            unit: knight,
            to: (4, 4),
        },
    )
    .unwrap();
    assert!(!game.units.contains_key(&enemy_ram));
}

#[cfg(any())]
fn rock_band_with_no_friendly_cities_is_removed_on_capture() {
    let mut game = flat_board(10, 8);
    let knight = game.spawn_test_unit("knight", 0, (2, 2));
    let band = game.spawn_test_unit("rock_band", 1, (3, 2));
    game.apply(
        0,
        &Action::Move {
            unit: knight,
            to: (3, 2),
        },
    )
    .unwrap();
    assert_eq!(game.units[&knight].pos, (3, 2));
    assert!(!game.units.contains_key(&band));
}
