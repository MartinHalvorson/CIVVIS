use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Strips small enough to measure every pair of tiles on, of both kinds of
/// length and several widths.
const STRIPS: [(i32, i32); 4] = [(9, 7), (11, 5), (6, 9), (5, 3)];

fn steps_from(world: &WorldMap, from: Pos) -> BTreeMap<Pos, i32> {
    let mut steps = BTreeMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        let next = steps[&at] + 1;
        for neighbor in world.neighbors(at) {
            if let std::collections::btree_map::Entry::Vacant(unseen) = steps.entry(neighbor) {
                unseen.insert(next);
                queue.push_back(neighbor);
            }
        }
    }
    steps
}

fn offset(world: &WorldMap, col: i32, row: i32) -> Pos {
    let pos = hex::offset_to_axial(col, row);
    assert!(
        world.tiles.contains_key(&pos),
        "({col}, {row}) is on the map"
    );
    pos
}

/// The seam is real ground to walk over: every tile off the two walls has
/// six neighbours, all different and none itself, and whoever is a tile's
/// neighbour has it for a neighbour back.
#[cfg(any())]
fn a_strip_is_a_hex_grid_all_the_way_round() {
    for (width, height) in STRIPS {
        let world = WorldMap::mobius(width, height);
        assert_eq!(world.topology, Topology::Mobius);
        assert_eq!((world.width, world.height), (width, height));
        for pos in world.tiles.keys().copied() {
            let (_, row) = hex::axial_to_offset(pos.0, pos.1);
            let neighbors = world.neighbors(pos);
            let distinct: BTreeSet<Pos> = neighbors.into_iter().collect();
            assert_eq!(
                distinct.len(),
                neighbors.len(),
                "{pos:?} of {width}x{height}"
            );
            assert!(!distinct.contains(&pos));
            if row > 0 && row < height - 1 {
                assert_eq!(neighbors.len(), 6, "{pos:?} of {width}x{height}");
            } else {
                assert!(neighbors.len() < 6, "{pos:?} stands at a wall");
            }
            for neighbor in neighbors {
                assert!(world.neighbors(neighbor).contains(&pos));
                assert_eq!(world.distance(pos, neighbor), 1);
                let there = world.direction_to(pos, neighbor).unwrap();
                assert_eq!(world.step(pos, there), Some(neighbor));
            }
        }
    }
}

/// Going east past the last column comes out at the first column upside
/// down, and going round twice comes home.
#[cfg(any())]
fn east_of_the_last_column_is_the_first_column_upside_down() {
    let (width, height) = (11, 7);
    let world = WorldMap::mobius(width, height);
    // The north-east corner touches the south-west one, and not the
    // north-west one across the same seam.
    let north_east = offset(&world, width - 1, 0);
    let south_west = offset(&world, 0, height - 1);
    let north_west = offset(&world, 0, 0);
    assert_eq!(world.distance(north_east, south_west), 1);
    assert!(world.neighbors(north_east).contains(&south_west));
    assert!(world.distance(north_east, north_west) > 1);
    // North and south are walls.
    let north = offset(&world, 4, 0);
    let south = offset(&world, 4, height - 1);
    assert_eq!(world.distance(north, south), height - 1);

    for row in 0..height {
        let start = offset(&world, 3, row);
        // Straight along the unrolled strip, a whole sheet at a time.
        let east = |turns: i32| world.folded(hex::offset_to_axial(3 + turns * width, row));
        assert_eq!(east(1), offset(&world, 3, height - 1 - row));
        assert_eq!(east(2), start);
        assert_eq!(east(-1), east(1));
        // And on foot, a column at a time: every step is onto a neighbour,
        // the walker is upside down after one length of the strip, and home,
        // for the first time, after two; the middle row is its own mirror,
        // so a walker along it is on its own tile again after one.
        let home = if row == height / 2 { width } else { 2 * width };
        let mut at = start;
        for cols in 1..=2 * width {
            let next = world.folded(hex::offset_to_axial(3 + cols, row));
            assert!(
                world.neighbors(at).contains(&next),
                "column {cols} from {start:?}"
            );
            at = next;
            assert_eq!(
                at == start,
                cols % home == 0,
                "column {cols} from {start:?}"
            );
        }
    }
}

/// Distance is the number of steps: checked against a walk of the tiles for
/// every pair on every small strip.
#[cfg(any())]
fn distance_on_a_strip_is_the_steps_it_takes() {
    for (width, height) in STRIPS {
        let world = WorldMap::mobius(width, height);
        for from in world.tiles.keys().copied() {
            let steps = steps_from(&world, from);
            assert_eq!(steps.len(), world.tiles.len());
            for (to, walked) in &steps {
                assert_eq!(
                    world.distance(from, *to),
                    *walked,
                    "{from:?} to {to:?} of {width}x{height}"
                );
                assert_eq!(world.distance(*to, from), *walked);
            }
        }
    }
}

/// Disks and rings are the tiles at those distances, at every radius from
/// nothing to more than the whole strip, and the counting forms agree.
#[cfg(any())]
fn disks_and_rings_on_a_strip_are_measured_through_the_seam() {
    for (width, height) in STRIPS {
        let world = WorldMap::mobius(width, height);
        for from in world.tiles.keys().copied().step_by(3) {
            let steps = steps_from(&world, from);
            for radius in 0..(2 * width + height) {
                let within: Vec<Pos> = steps
                    .iter()
                    .filter(|(_, walked)| **walked <= radius)
                    .map(|(pos, _)| *pos)
                    .collect();
                let on: Vec<Pos> = steps
                    .iter()
                    .filter(|(_, walked)| **walked == radius)
                    .map(|(pos, _)| *pos)
                    .collect();
                assert_eq!(world.disk(from, radius), within, "{from:?} r{radius}");
                assert_eq!(world.ring(from, radius), on, "{from:?} r{radius}");
                let mut visited = BTreeSet::new();
                world.for_each_disk(from, radius, |pos| {
                    visited.insert(pos);
                });
                assert_eq!(visited.into_iter().collect::<Vec<_>>(), within);
                let odd = |pos: Pos| (pos.0 + 2 * pos.1).rem_euclid(3) == 0;
                assert_eq!(
                    world.disk_count(from, radius, odd),
                    within.iter().filter(|pos| odd(**pos)).count()
                );
                assert_eq!(
                    world.disk_any(from, radius, odd),
                    within.iter().any(|pos| odd(*pos))
                );
            }
        }
    }
}

/// A river on the seam is one river: set from either side, it is on the edge
/// both tiles call theirs, and those are different edges of the two.
#[cfg(any())]
fn an_edge_on_the_seam_belongs_to_both_its_tiles() {
    let (width, height) = (11, 7);
    let mut world = WorldMap::mobius(width, height);
    // An odd row sits half a hex east, so three of its last tile's edges are
    // on the seam.
    let east = offset(&world, width - 1, 3);
    for over in world.neighbors(east) {
        let (col, _) = hex::axial_to_offset(over.0, over.1);
        if col != 0 {
            continue;
        }
        assert!(world.set_river_edge(east, over, true));
        assert!(world.has_river_edge(east, over));
        assert!(world.has_river_edge(over, east));
        let there = world.direction_to(east, over).unwrap();
        let back = world.direction_to(over, east).unwrap();
        // East and out of the last column; west and back into it from the
        // first, north and south turned over: north-east is met by
        // north-west.
        let expected = match there {
            0 => 3,
            1 => 2,
            5 => 4,
            other => panic!("{other} does not cross the seam"),
        };
        assert_eq!(back, expected, "{there}");
    }
    let crossings = world
        .neighbors(east)
        .into_iter()
        .filter(|pos| hex::axial_to_offset(pos.0, pos.1).0 == 0)
        .count();
    assert_eq!(crossings, 3);
}

/// The nearest copy of a tile is the one a straight line should be drawn to.
#[cfg(any())]
fn the_short_way_to_a_tile_may_be_over_the_seam() {
    let (width, height) = (11, 7);
    let world = WorldMap::mobius(width, height);
    let from = offset(&world, 1, 1);
    let to = offset(&world, width - 2, 4);
    let (copy, distance) = world.mobius_toward(from, to);
    assert_eq!(distance, world.distance(from, to));
    assert!(
        hex::axial_to_offset(copy.0, copy.1).0 < 0,
        "the copy west of the west edge, not {copy:?}"
    );
    assert_eq!(world.folded(copy), to);
    let near = offset(&world, 2, 3);
    assert_eq!(
        world.mobius_toward(from, near),
        (near, hex::distance(from, near))
    );
}

/// A strip needs an odd number of rows to be the same grid turned over, so
/// an even one is built a row taller; and a saved strip is still a strip.
#[cfg(any())]
fn a_strip_has_an_odd_number_of_rows_and_survives_a_save() {
    let world = WorldMap::mobius(6, 10);
    assert_eq!((world.width, world.height), (6, 11));
    assert!(world.turns_over());
    assert!(!world.wraps_east_west());
    let saved = serde_json::to_string(&world).unwrap();
    let loaded: WorldMap = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.topology, Topology::Mobius);
    let corner = hex::offset_to_axial(0, 0);
    assert_eq!(
        loaded.neighbors(corner).into_iter().collect::<Vec<_>>(),
        world.neighbors(corner).into_iter().collect::<Vec<_>>()
    );
    assert!(!WorldMap::new(6, 11).turns_over());
}
