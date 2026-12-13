//! City spacing across water, including fog, map writes and host refusals.

use super::*;
use crate::game::Action;
use crate::world::WorldMap;

const HOME: Pos = (2, 6);
const ISLAND: Pos = (5, 6);

fn channel() -> Game {
    let mut game = Game::new_full(2, 24, 18, 9143271, 120, 0, false);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.clear_mirror_cities();
    for tile in game.map.tiles.values_mut() {
        *tile = Tile::new(tile.pos);
    }
    for pos in [HOME, ISLAND] {
        game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
    }
    game
}

#[test]
fn a_separate_island_is_legal_at_three_but_a_host_refusal_still_applies() {
    let mut game = channel();
    game.place_city(0, HOME, None);
    let unit = game.spawn_unit("settler", 0, ISLAND);
    let found = Action::FoundCity { unit };
    assert_eq!(game.wdist(HOME, ISLAND), 3);
    assert!(game.can_found_city(unit));
    assert!(game.legal_actions(0).contains(&found));
    Arc::make_mut(&mut game.blocked_city_sites).insert(ISLAND);
    assert!(!game.can_found_city(unit));
    assert!(game.apply(0, &found).is_err());
    Arc::make_mut(&mut game.blocked_city_sites).clear();
    game.apply(0, &found).unwrap();
    assert!(game.city_at(ISLAND).is_some());
}

#[test]
fn a_nearer_city_or_a_connected_city_still_blocks_the_site() {
    let mut game = channel();
    game.place_city(0, HOME, None);
    let close = (4, 6);
    game.map.tiles.get_mut(&close).unwrap().terrain = crate::name!("grassland");
    assert!(game.within_city_range(close));
    assert!(!game.within_city_range(ISLAND));
    game.place_city(1, close, None);
    assert!(game.within_city_range(ISLAND));
}

#[test]
fn mountains_and_unobserved_land_can_connect_two_shores() {
    let mut game = channel();
    Arc::make_mut(&mut game.rules).enable_unknown_terrain();
    let bridge = (3, 6);
    game.map.tiles.get_mut(&(4, 6)).unwrap().terrain = crate::name!("mountain");
    assert!(!game.founding_conflict(HOME, ISLAND));
    let first = game.founding_land_areas();
    game.map.tiles.get_mut(&HOME).unwrap().owner_city = Some(7);
    assert!(Arc::ptr_eq(&first, &game.founding_land_areas()));
    game.map.tiles.get_mut(&bridge).unwrap().terrain = crate::name!("unknown");
    assert!(game.founding_conflict(HOME, ISLAND));
    assert!(!Arc::ptr_eq(&first, &game.founding_land_areas()));
    game.map.tiles.get_mut(&bridge).unwrap().terrain = crate::name!("mountain");
    assert!(game.founding_conflict(HOME, ISLAND));
    game.map.tiles.get_mut(&bridge).unwrap().terrain = crate::name!("coast");
    assert!(!game.founding_conflict(HOME, ISLAND));
    game.map.tiles.get_mut(&ISLAND).unwrap().terrain = crate::name!("unknown");
    assert!(game.founding_conflict(HOME, ISLAND));
}

#[test]
fn land_going_around_the_bay_counts_even_across_the_wrap() {
    let mut game = channel();
    let mut seam = WorldMap::new(12, 12);
    let a = (-2, 6);
    let b = (1, 6);
    // Offset columns 1 through 4 have water between them. The dry
    // connection runs the long way round, crossing the cylinder seam.
    for x in -3..9 {
        if ![-1, 0].contains(&x) {
            seam.tiles.get_mut(&(x, 6)).unwrap().terrain = crate::name!("grassland");
        }
    }
    game.map = seam;
    assert_eq!(game.wdist(a, b), 3);
    assert!(game.founding_conflict(a, b));
    game.map.topology = Topology::Rectangle;
    assert!(!game.founding_conflict(a, b));
    game.map.topology = Topology::Cylinder;
    assert!(game.founding_conflict(a, b));
    let mut fresh = WorldMap::new(12, 12);
    for _ in 0..5 {
        for pos in [a, b] {
            fresh.tiles.get_mut(&pos).unwrap().terrain = crate::name!("grassland");
        }
    }
    game.map = fresh;
    assert!(!game.founding_conflict(a, b));
}
