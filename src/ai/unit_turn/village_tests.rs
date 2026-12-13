//! Check the village shortcut against actual stops and sight on the board.

use super::*;
use crate::game::GameOptions;
use crate::setup::MapTopology;

fn open_board(shape: MapTopology) -> Game {
    let mut options = GameOptions::new(2, 40, 26, 8181, 100, 0);
    options.map_topology = shape;
    let mut g = Game::new_with(options);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.improvement = None;
        tile.road = 5;
    }
    g
}

fn collector() -> BasicAi {
    let mut ai = BasicAi::new();
    ai.village_seeking = true;
    ai.hut_collection = true;
    ai
}

#[test]
fn a_pickup_beyond_the_seek_radius_can_still_be_visible_and_reachable() {
    for (kind, cheap) in [("horseman", false), ("warrior", true)] {
        let mut g = open_board(MapTopology::Flat);
        let start = crate::hex::offset_to_axial(9, 13);
        let hut = (start.0 + 9, start.1);
        g.map.tiles.get_mut(&hut).unwrap().improvement = Some(crate::name!("goody_hut"));
        if cheap {
            std::sync::Arc::make_mut(&mut g.rules)
                .terrains
                .get_mut("grassland")
                .unwrap()
                .move_cost = 0.125;
        }
        let uid = g.spawn_test_unit(kind, 0, start);
        g.units.get_mut(&uid).unwrap().moves_left = if cheap { 2.0 } else { 4.0 };
        g.spawn_test_unit("scout", 0, (hut.0 + 1, hut.1));
        g.players[0].explored.remove(&hut);
        assert!(!g.movement_fits_disk(&g.units[&uid], METEOR_MILITARY_SEEK_RADIUS));
        assert!(g.reachable(uid).contains(&hut));
        assert!(g.player_can_see(0, hut));
        let mut ai = collector();
        assert_eq!(ai.village_collection_target(&g, 0, uid), Some(hut));
        ai.hut_collection = false;
        assert_eq!(ai.village_collection_target(&g, 0, uid), None);
    }
}

#[test]
fn every_stop_fits_the_checked_disk_even_on_rail_across_a_seam() {
    for shape in [
        MapTopology::Flat,
        MapTopology::Mobius,
        MapTopology::Planet,
        MapTopology::Tetrahedron,
    ] {
        let mut g = open_board(shape);
        let start = *g.map.tiles.keys().next().unwrap();
        for (kind, radius) in [
            ("scout", METEOR_SEEK_RADIUS),
            ("warrior", METEOR_MILITARY_SEEK_RADIUS),
        ] {
            let uid = g.spawn_test_unit(kind, 0, start);
            g.units.get_mut(&uid).unwrap().moves_left = f64::from(radius) * 0.25;
            assert!(g.movement_fits_disk(&g.units[&uid], radius));
            let mut disk = BTreeSet::new();
            g.map.for_each_disk(start, radius, |pos| {
                disk.insert(pos);
            });
            let stops = g.reachable(uid);
            assert!(!stops.is_empty());
            assert!(stops.iter().all(|pos| disk.contains(pos)));
            assert_eq!(collector().village_collection_target(&g, 0, uid), None);
            g.remove_unit(uid);
        }
    }
}

#[test]
fn remembered_and_immediate_pickups_have_different_visibility_and_priority() {
    let mut g = open_board(MapTopology::Flat);
    let start = crate::hex::offset_to_axial(15, 13);
    let uid = g.spawn_test_unit("warrior", 0, start);
    g.units.get_mut(&uid).unwrap().moves_left = 2.0;
    let hut = (start.0 + 1, start.1);
    let meteor = (start.0 + 8, start.1);
    g.map.tiles.get_mut(&hut).unwrap().improvement = Some(crate::name!("goody_hut"));
    g.map.tiles.get_mut(&meteor).unwrap().improvement = Some(crate::name!("meteor_goody"));
    g.players[0].explored.remove(&hut);
    g.players[0].explored.remove(&meteor);
    assert!(g.reachable(uid).contains(&meteor));
    assert!(!g.player_can_see(0, meteor));
    let mut ai = collector();
    assert_eq!(ai.village_collection_target(&g, 0, uid), Some(hut));
    g.players[0].explored.insert(meteor);
    assert_eq!(ai.village_collection_target(&g, 0, uid), Some(meteor));
    ai.village_seeking = false;
    assert_eq!(ai.village_collection_target(&g, 0, uid), Some(hut));
}
