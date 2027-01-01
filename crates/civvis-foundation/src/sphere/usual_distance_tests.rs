use super::*;

/// The first question about a tile measures its row and the next ones read it. Both give what a
/// search of the globe gives, whichever of the two questions, full or capped, comes first.
#[test]
fn the_first_distance_and_the_next_ones_are_the_searched_one() {
    for capped_first in [false, true] {
        let globe = build(6);
        let tiles: Vec<Pos> = globe.positions().collect();
        for (from, &a) in tiles.iter().enumerate().step_by(23) {
            let searched = globe.search_all(from as u32);
            for (to, &b) in tiles.iter().enumerate() {
                let steps = i32::from(searched[to]);
                if capped_first {
                    assert_eq!(globe.distance_capped(a, b, 4), steps.min(5));
                }
                assert_eq!(globe.distance(a, b), steps);
                assert_eq!(globe.distance_capped(a, b, 4), steps.min(5));
            }
        }
    }
}

/// A place that is not on the globe is as far as on a flat map that wraps, before and after the
/// other place has its row.
#[test]
fn a_place_off_the_globe_is_measured_on_the_flat_map() {
    let globe = build(6);
    let tiles: Vec<Pos> = globe.positions().collect();
    let empty = (0..globe.height())
        .flat_map(|r| (0..globe.width()).map(move |col| (col - (r >> 1), r)))
        .find(|pos| globe.index_of(*pos).is_none())
        .expect("a globe leaves places of its rectangle empty");
    for _ in 0..2 {
        for off in [empty, (-400, 3), (2, -1), (0, globe.height())] {
            assert_eq!(globe.index_of(off), None);
            for &on in tiles.iter().step_by(31) {
                for (a, b) in [(off, on), (on, off), (off, off)] {
                    let flat = hex::wdistance(a, b, globe.width());
                    assert_eq!(globe.distance(a, b), flat);
                    for cap in [-2, 0, 3, i32::MAX] {
                        let capped = flat.min(cap.saturating_add(1));
                        assert_eq!(globe.distance_capped(a, b, cap), capped);
                    }
                }
                globe.distance(on, tiles[0]);
            }
        }
    }
}
