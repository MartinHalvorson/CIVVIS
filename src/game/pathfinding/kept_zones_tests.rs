//! [`KeptZones`]: region labels kept past the routing stamp must be the
//! labels a fresh whole-map flood draws.

use super::*;

const LAND: TraversalClass = TraversalClass {
    sea: false,
    embark: false,
    ocean: false,
    mountain: false,
};

const SEA: TraversalClass = TraversalClass {
    sea: true,
    embark: false,
    ocean: false,
    mountain: false,
};

/// An all-plains map and an interior tile of it.
fn plains_game(seed: u64) -> (Game, Pos) {
    let mut game = Game::new_full(2, 20, 14, seed, 40, 0, false);
    game.map.clear_rivers();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.hills = false;
        tile.road = 0;
    }
    let center = *game
        .map
        .tiles
        .keys()
        .find(|position| game.wdisk(**position, 4).len() == 61)
        .expect("the map has an interior tile");
    (game, center)
}

fn at(game: &Game, position: Pos) -> usize {
    game.map.tiles.index_of(position).expect("an indexed tile")
}

#[test]
fn kept_region_labels_answer_what_a_fresh_flood_does() {
    let (mut game, center) = plains_game(64_100);
    let first = game.routing_zones(LAND);
    assert_eq!(*first, game.build_routing_zones(LAND));

    game.map.tiles.get_mut(&center).unwrap().road = 1;
    let after_road = game.routing_zones(LAND);
    assert!(
        Arc::ptr_eq(&first, &after_road),
        "a road moves no region, so the kept labels answer"
    );

    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("mountain");
    let blocked = game.routing_zones(LAND);
    assert_eq!(
        blocked[at(&game, center)],
        0,
        "no land mover stands on a mountain"
    );
    assert_eq!(*blocked, game.build_routing_zones(LAND));

    game.map.tiles.get_mut(&center).unwrap().terrain = crate::name!("plains");
    assert_eq!(*game.routing_zones(LAND), game.build_routing_zones(LAND));
}

#[test]
fn kept_sea_labels_follow_a_city_founded_between_two_waters() {
    let (mut game, center) = plains_game(64_200);
    let west = hex::canon((center.0 - 1, center.1), game.map.width);
    let east = hex::canon((center.0 + 1, center.1), game.map.width);
    for water in [west, east] {
        game.map.tiles.get_mut(&water).unwrap().terrain = crate::name!("coast");
    }
    let apart = game.routing_zones(SEA);
    assert_ne!(
        apart[at(&game, west)],
        apart[at(&game, east)],
        "two waters a land tile apart are two regions"
    );

    game.place_city(0, center, None);
    let joined = game.routing_zones(SEA);
    assert_eq!(
        joined[at(&game, west)],
        joined[at(&game, east)],
        "a city centre carries ships from one to the other"
    );
    assert_eq!(*joined, game.build_routing_zones(SEA));
}
