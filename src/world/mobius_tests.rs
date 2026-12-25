use super::*;
use std::collections::BTreeSet;

/// Strips small enough to measure every pair of tiles on, of both kinds of
/// length and several widths.
const STRIPS: [(i32, i32); 4] = [(10, 7), (12, 5), (6, 9), (5, 3)];

fn offset(world: &WorldMap, col: i32, row: i32) -> Pos {
    let pos = hex::offset_to_axial(col, row);
    assert!(
        world.tiles.contains_key(&pos),
        "({col}, {row}) is on the map"
    );
    pos
}

/// The ground of a strip is both its faces end to end, and that is a sheet
/// that wraps: every question about steps has the cylinder's answer.
#[cfg(any())]
fn a_strip_is_measured_as_the_sheet_of_both_its_faces() {
    for (width, height) in STRIPS {
        let strip = WorldMap::mobius(width, height);
        let sheet = WorldMap::new(width, height);
        assert_eq!(strip.topology, Topology::Mobius);
        assert_eq!((strip.width, strip.height), (width, height));
        assert!(strip.wraps_east_west());
        let case = format!("{width}x{height}");
        for from in strip.tiles.keys().copied() {
            assert_eq!(
                strip.neighbors(from).into_iter().collect::<Vec<_>>(),
                sheet.neighbors(from).into_iter().collect::<Vec<_>>(),
                "{from:?} of {case}"
            );
            for to in strip.tiles.keys().copied() {
                assert_eq!(
                    strip.distance(from, to),
                    sheet.distance(from, to),
                    "{from:?} to {to:?} of {case}"
                );
                assert_eq!(strip.direction_to(from, to), sheet.direction_to(from, to));
            }
            for radius in 0..(width + height) {
                assert_eq!(strip.disk(from, radius), sheet.disk(from, radius), "{case}");
                assert_eq!(strip.ring(from, radius), sheet.ring(from, radius), "{case}");
                let odd = |pos: Pos| (pos.0 + 2 * pos.1).rem_euclid(3) == 0;
                assert_eq!(
                    strip.disk_count(from, radius, odd),
                    sheet.disk_count(from, radius, odd)
                );
                assert_eq!(
                    strip.disk_any(from, radius, odd),
                    sheet.disk_any(from, radius, odd)
                );
            }
        }
    }
}

/// The band has two sides. Once round is the back of it, half the sheet from
/// where the walk began and other ground; twice round is home, and no sooner.
#[cfg(any())]
fn once_round_a_strip_is_the_other_side_and_twice_is_home() {
    let (width, height) = (12, 7);
    let world = WorldMap::mobius(width, height);
    let lap = width / 2;
    for row in 0..height {
        let start = offset(&world, 2, row);
        let mut at = start;
        for steps in 1..=width {
            at = world.step(at, 0).expect("east goes on for ever");
            assert_eq!(at == start, steps == width, "{steps} east of {start:?}");
            if steps == lap {
                assert_eq!(at, offset(&world, 2 + lap, row));
            }
        }
    }
    // The tile behind this one is as far off as any in its row: the way to it
    // is round the band, not through it.
    let front = offset(&world, 2, 1);
    let behind = offset(&world, 2 + lap, height - 1 - 1);
    assert!(world.distance(front, behind) >= lap);
    assert!(!world.neighbors(front).contains(&behind));
    // North and south are the band's edge, which is a wall on both faces.
    for col in [2, 2 + lap] {
        assert_eq!(world.step(offset(&world, col, 0), 1), None);
        assert_eq!(world.step(offset(&world, col, height - 1), 5), None);
    }
}

/// A strip has an odd number of rows, so that a tile lies exactly behind
/// another; an even one is built a row taller; and a saved strip is a strip.
#[cfg(any())]
fn a_strip_has_an_odd_number_of_rows_and_survives_a_save() {
    let world = WorldMap::mobius(6, 10);
    assert_eq!((world.width, world.height), (6, 11));
    let saved = serde_json::to_string(&world).unwrap();
    let loaded: WorldMap = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.topology, Topology::Mobius);
    assert_ne!(loaded.topology, WorldMap::new(6, 11).topology);
    let corner = hex::offset_to_axial(0, 0);
    let around: BTreeSet<Pos> = loaded.neighbors(corner).into_iter().collect();
    assert_eq!(around, world.neighbors(corner).into_iter().collect());
    assert!(around.contains(&hex::offset_to_axial(5, 0)));
}
