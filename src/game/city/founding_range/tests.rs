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
    game.edit_rules().enable_unknown_terrain();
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

fn shores(land: &[u8]) -> Shores {
    Shores::of(land, |land| *land)
}

/// Whether two divisions of one map put the same tiles together.
fn same_areas(a: &[u32], b: &[u32]) -> bool {
    let mut pairs = std::collections::BTreeSet::new();
    pairs.extend(a.iter().zip(b));
    let firsts: std::collections::BTreeSet<_> = pairs.iter().map(|pair| pair.0).collect();
    let seconds: std::collections::BTreeSet<_> = pairs.iter().map(|pair| pair.1).collect();
    a.iter().zip(b).all(|(a, b)| (*a == 0) == (*b == 0))
        && pairs.len() == firsts.len()
        && pairs.len() == seconds.len()
}

#[test]
fn areas_kept_while_ground_is_revealed_match_a_new_flood() {
    let mut game = channel();
    let mut draw = 91_611_u64;
    let mut next = |below: usize| {
        draw = draw.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (draw >> 33) as usize % below
    };
    for map in [WorldMap::globe(6), WorldMap::new(24, 18)] {
        game.map = map;
        let truth: Vec<u8> = (0..game.map.tiles.len())
            .map(|_| if next(5) < 3 { LAND } else { WATER })
            .collect();
        let mut seen = vec![UNSEEN; truth.len()];
        let mut flood = Flood::of(&game, shores(&seen));
        let (mut kept, mut flooded) = (0, 0);
        while seen != truth {
            let before = seen.clone();
            for _ in 0..3 {
                let at = next(truth.len());
                seen[at] = truth[at];
            }
            let land = shores(&seen);
            let changes = before.iter().zip(&seen).filter(|(a, b)| a != b).count();
            assert_eq!(flood.changes_to(&land), Some(changes));
            if changes == 0 {
                continue;
            }
            let fresh = game.label_routing_zones(&seen);
            match flood.revealed(&game.map, &land) {
                Some(areas) => {
                    kept += 1;
                    assert!(same_areas(&areas, &fresh));
                }
                None => flooded += 1,
            }
            flood = Flood::of(&game, land);
            assert!(same_areas(&flood.areas, &fresh));
            for (index, &label) in flood.labels.iter().enumerate() {
                assert_eq!(flood.land.at(index), seen[index]);
                let land = seen[index] == LAND;
                assert_eq!(label, if land { flood.areas[index] } else { 0 });
            }
        }
        assert!(kept > 50 && flooded > 5, "{kept} kept, {flooded} flooded");
    }
}

#[test]
fn a_view_of_the_same_land_shares_its_areas_on_a_globe_too() {
    let mut game = channel();
    for map in [WorldMap::globe(6), WorldMap::new(24, 18)] {
        game.map = map;
        game.map.tiles.values_mut().step_by(3).for_each(|tile| {
            tile.terrain = crate::name!("grassland");
        });
        let first = LandAreas::new(&game);
        assert!(Arc::ptr_eq(&first.flood, &LandAreas::new(&game).flood));
        let mut other = game.clone();
        other.map.tiles.values_mut().for_each(|tile| tile.road = 1);
        assert!(Arc::ptr_eq(&first.flood, &LandAreas::new(&other).flood));
    }
}

#[test]
fn ground_rising_from_the_water_is_flooded_again() {
    let mut game = channel();
    game.map = WorldMap::globe(6);
    let mut land = vec![WATER; game.map.tiles.len()];
    let dry = Flood::of(&game, shores(&land));
    land[7] = LAND;
    assert!(dry.changes_to(&shores(&land)).is_none());
    assert_ne!(Flood::of(&game, shores(&land)).areas[7], 0);
}
