//! Compare disk visitors with the unabridged coordinate walk, including
//! their order of calls and the first matching cell.

use super::*;

fn check_disk(map: &WorldMap, center: Pos, radius: i32) {
    let walk: Vec<_> = hex::disk(center, radius)
        .into_iter()
        .map(|p| map.fold(p))
        .filter(|p| map.tiles.contains_key(p))
        .collect();
    let mut seen = Vec::new();
    map.for_each_disk(center, radius, |p| seen.push(p));
    assert_eq!(seen, walk);
    let target = walk.get(walk.len() / 2).copied();
    let mut prefix = Vec::new();
    let matched = map.disk_any(center, radius, |p| {
        prefix.push(p);
        Some(p) == target
    });
    assert_eq!(matched, target.is_some());
    let stop = walk.iter().position(|p| Some(*p) == target);
    assert_eq!(prefix, walk[..stop.map_or(walk.len(), |k| k + 1)]);

    let mut sorted = walk;
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(map.disk(center, radius), sorted);
    assert_eq!(map.disk_count(center, radius, |_| true), sorted.len());
    if map.interior_disk(center, radius) {
        let mut ring = hex::ring(center, radius);
        ring.sort_unstable();
        assert_eq!(map.ring(center, radius), ring);
    }
}

#[test]
fn disk_walk_keeps_both_row_parities_and_stops_at_the_same_cell() {
    for map in [
        WorldMap::new(12, 9),
        WorldMap::arena(12, 9),
        WorldMap::mobius(12, 9),
    ] {
        assert!(map.interior_disk(hex::offset_to_axial(4, 4), 4));
        assert!(!map.interior_disk(hex::offset_to_axial(3, 4), 4));
        for col in -1..=map.width {
            for row in -1..=map.height {
                for radius in -1..=6 {
                    check_disk(&map, hex::offset_to_axial(col, row), radius);
                }
            }
        }
    }
}

#[test]
fn tile_count_alone_cannot_certify_a_complete_disk() {
    let mut map = WorldMap::new(12, 9);
    let center = hex::offset_to_axial(6, 4);
    let mut plots = map.tiles.values().cloned().collect::<Vec<_>>();
    let slot = map.tiles.index_of(center).unwrap();
    plots[slot].pos = (99, 4);
    map.tiles = TileGrid::from_tiles(12, 9, plots);
    assert_eq!(map.tiles.len(), 108);
    assert!(!map.interior_disk(center, 2));
    check_disk(&map, center, 2);
    assert!(!map.disk(center, 2).contains(&center));

    // A replacement grid may be complete but wider than the map's seam.
    map.tiles = TileGrid::new(12, 9);
    map.width = 7;
    assert!(!map.interior_disk(center, 2));
    check_disk(&map, center, 2);
}

#[test]
fn globe_predicates_cover_each_tile_once_and_stop_at_a_match() {
    use crate::sphere::Solid;

    for solid in [Solid::Icosahedron, Solid::Tetrahedron] {
        for frequency in [1, 4, 10] {
            let map = WorldMap::solid(solid, frequency);
            let centers = map.sphere().unwrap().positions().step_by(31);
            for center in centers.chain([(-1, -1)]) {
                for radius in [-1, 0, 1, 2, 3, 4, 6, 7, 8, 9, 12, i32::MAX] {
                    let disk = map.disk(center, radius);
                    let mut seen = Vec::new();
                    assert!(!map.disk_any(center, radius, |pos| {
                        seen.push(pos);
                        false
                    }));
                    seen.sort_unstable();
                    assert_eq!(seen, disk);
                    let even = |pos: Pos| pos.0 % 2 == 0;
                    assert_eq!(
                        map.disk_count(center, radius, even),
                        disk.iter().filter(|&&pos| even(pos)).count()
                    );
                    // Test both a local hit and a hit on the outermost ring.
                    if let Some(&outer) = disk.iter().max_by_key(|&&pos| map.distance(center, pos))
                    {
                        for target in [center, outer] {
                            let mut matched = false;
                            assert!(map.disk_any(center, radius, |pos| {
                                assert!(!matched, "visited another cell after a hit");
                                matched = pos == target;
                                matched
                            }));
                            assert!(matched);
                        }
                    }
                }
            }
        }
    }
}

/// The walk by tile is the walk by position with each tile looked up: the
/// same tiles in the same order with the same distances. On a globe it takes
/// the cells' own numbers for the tiles', which holds only while none is
/// missing.
#[test]
fn the_walk_by_tile_is_the_walk_by_position() {
    let globe = WorldMap::globe(6);
    let mut tiles = globe.tiles.values().copied().collect::<Vec<_>>();
    let gone = tiles.remove(150).pos;
    let mut holed = globe.clone();
    holed.tiles = TileGrid::from_tiles(globe.width, globe.height, tiles.clone());
    let saved = WorldMap::from_parts(holed.tiles.clone(), globe.topology, globe.globe.clone());
    let flat = WorldMap::new(24, 16);
    for (map, whole) in [
        (&globe, true),
        (&holed, false),
        (&saved, false),
        (&flat, true),
    ] {
        assert_eq!(map.is_whole(), whole);
        let centers = map.tiles.keys().copied().step_by(17);
        for center in centers.chain([gone, (-90, -90)]) {
            for radius in 0..=14 {
                let mut by_position = Vec::new();
                map.for_each_disk_with_distance(center, radius, |pos, distance| {
                    if let Some(index) = map.tiles.index_of(pos) {
                        by_position.push((index, pos, distance));
                    }
                });
                let mut by_tile = Vec::new();
                map.for_each_disk_tile(center, radius, |index, pos, distance| {
                    by_tile.push((index, pos, distance));
                });
                assert_eq!(by_tile, by_position, "{center:?} at {radius}");
            }
        }
    }
}
