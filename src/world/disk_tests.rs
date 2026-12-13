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
fn clipped_disks_match_every_distance_at_seams_and_poles() {
    for (width, height) in [(17, 12), (18, 13), (9, 35), (37, 3)] {
        for map in [WorldMap::new(width, height), WorldMap::arena(width, height)] {
            for tile in map.tiles.values() {
                let center = tile.pos;
                for radius in [1, 3, 6, (width - 1) / 2, width / 2, width + height] {
                    let mut expected: Vec<_> = map
                        .tiles
                        .values()
                        .map(|other| other.pos)
                        .filter(|&p| map.distance(center, p) <= radius)
                        .collect();
                    expected.sort_unstable();
                    assert_eq!(
                        map.disk(center, radius),
                        expected,
                        "{:?} {width}x{height} {center:?} r{radius}",
                        map.topology
                    );
                }
            }
        }
    }
}

#[test]
fn global_disks_use_only_the_addressable_tiles_in_coordinate_order() {
    let mut map = WorldMap::new(13, 8);
    let mut plots: Vec<_> = map.tiles.values().copied().step_by(3).collect();
    plots.reverse();
    plots.push(Tile::new((25, 3)));
    map.tiles = TileGrid::from_tiles(13, 8, plots);
    let center = (0, 0);
    check_disk(&map, center, 6);
    check_disk(&map, center, 21);
    check_disk(&map, (0, -22), 21);
    let mut expected = map.disk(center, 21);
    let old = expected.remove(0);
    map.tiles.get_mut(&old).unwrap().pos = expected[1];
    assert_eq!(map.disk(center, 21), expected);
    assert_eq!(map.disk(center, i32::MAX), expected);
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
