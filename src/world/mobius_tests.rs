use super::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Strips small enough to measure every pair of tiles on, of both kinds of
/// width and several lengths.
const STRIPS: [(i32, i32); 4] = [(7, 9), (6, 11), (9, 7), (4, 5)];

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
#[test]
fn a_strip_is_a_hex_grid_all_the_way_round() {
    for (width, height) in STRIPS {
        let world = WorldMap::mobius(width, height);
        assert_eq!(world.topology, Topology::Mobius);
        assert_eq!((world.width, world.height), (width, height));
        for pos in world.tiles.keys().copied() {
            let (col, _) = hex::axial_to_offset(pos.0, pos.1);
            let neighbors = world.neighbors(pos);
            let distinct: BTreeSet<Pos> = neighbors.into_iter().collect();
            assert_eq!(
                distinct.len(),
                neighbors.len(),
                "{pos:?} of {width}x{height}"
            );
            assert!(!distinct.contains(&pos));
            if col > 0 && col < width - 1 {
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

/// Going up past the top comes out at the bottom of the opposite side, and
/// going round twice comes home.
#[test]
fn north_of_the_top_row_is_the_bottom_row_of_the_other_side() {
    let (width, height) = (8, 11);
    let world = WorldMap::mobius(width, height);
    // The north-west corner touches the south-east one, and not the
    // south-west one below it.
    let north_west = offset(&world, 0, 0);
    let south_east = offset(&world, width - 1, height - 1);
    let south_west = offset(&world, 0, height - 1);
    assert_eq!(world.distance(north_west, south_east), 1);
    assert!(world.neighbors(north_west).contains(&south_east));
    assert!(world.distance(north_west, south_west) > 1);
    // East and west are walls.
    let east = offset(&world, width - 1, 4);
    let west = offset(&world, 0, 4);
    assert_eq!(world.distance(east, west), width - 1);

    for col in 0..width {
        let start = offset(&world, col, 3);
        // Straight up the unrolled strip, one row at a time.
        let up = |turns: i32| world.folded(hex::offset_to_axial(col, 3 - turns * height));
        assert_eq!(up(1), offset(&world, width - 1 - col, 3));
        assert_eq!(up(2), start);
        assert_eq!(up(-1), up(1));
        // And on foot, a row at a time: every step is onto a neighbour, the
        // walker is on the other side after one length of the strip, and
        // home, for the first time, after two.
        let mut at = start;
        for rows in 1..=2 * height {
            let next = world.folded(hex::offset_to_axial(col, 3 - rows));
            assert!(
                world.neighbors(at).contains(&next),
                "row {rows} from {start:?}"
            );
            at = next;
            assert_eq!(at == start, rows == 2 * height, "row {rows} from {start:?}");
        }
    }
}

/// Distance is the number of steps: checked against a walk of the tiles for
/// every pair on every small strip.
#[test]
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
#[test]
fn disks_and_rings_on_a_strip_are_measured_through_the_seam() {
    for (width, height) in STRIPS {
        let world = WorldMap::mobius(width, height);
        for from in world.tiles.keys().copied().step_by(3) {
            let steps = steps_from(&world, from);
            for radius in 0..(width + 2 * height) {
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
#[test]
fn an_edge_on_the_seam_belongs_to_both_its_tiles() {
    let (width, height) = (8, 11);
    let mut world = WorldMap::mobius(width, height);
    let top = offset(&world, 2, 0);
    for below in world.neighbors(top) {
        let (_, row) = hex::axial_to_offset(below.0, below.1);
        if row != height - 1 {
            continue;
        }
        assert!(world.set_river_edge(top, below, true));
        assert!(world.has_river_edge(top, below));
        assert!(world.has_river_edge(below, top));
        let there = world.direction_to(top, below).unwrap();
        let back = world.direction_to(below, top).unwrap();
        // Up and out of the top row; down and out of the bottom one, on the
        // same side of east and west turned over: north-east is met by
        // south-east.
        assert!(there == 1 || there == 2, "{there}");
        assert_eq!(back, [5, 4][there - 1]);
    }
    let crossings = world
        .neighbors(top)
        .into_iter()
        .filter(|pos| pos.1 == height - 1)
        .count();
    assert_eq!(crossings, 2);
}

/// The nearest copy of a tile is the one a straight line should be drawn to.
#[test]
fn the_short_way_to_a_tile_may_be_over_the_top() {
    let (width, height) = (8, 11);
    let world = WorldMap::mobius(width, height);
    let from = offset(&world, 1, 1);
    let to = offset(&world, 6, height - 2);
    let (copy, distance) = world.mobius_toward(from, to);
    assert_eq!(distance, world.distance(from, to));
    assert!(copy.1 < 0, "the copy above the top row, not {copy:?}");
    assert_eq!(world.folded(copy), to);
    let near = offset(&world, 2, 3);
    assert_eq!(
        world.mobius_toward(from, near),
        (near, hex::distance(from, near))
    );
}

/// A strip needs an odd number of rows to be the same grid turned over, so
/// an even one is built a row taller; and a saved strip is still a strip.
#[test]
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
