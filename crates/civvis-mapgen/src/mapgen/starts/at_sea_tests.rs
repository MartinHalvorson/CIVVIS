//! Kupe opens at sea.

use super::*;

/// A Duel board of open Ocean with land on it wherever `dry` says.
fn sea(dry: impl Fn(i32, i32) -> bool) -> WorldMap {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        let (column, row) = hex::axial_to_offset(tile.pos.0, tile.pos.1);
        let terrain = if dry(column, row) {
            "grassland"
        } else {
            "ocean"
        };
        tile.terrain = terrain.into();
        tile.feature = None;
        tile.resource = None;
    }
    wm
}

fn at(column: i32, row: i32) -> Pos {
    hex::offset_to_axial(column, row)
}

#[test]
fn a_start_at_sea_is_the_middle_of_the_open_water_farthest_from_everyone() {
    let rows = Rows::of(None);
    // Land but for a lagoon of 9 by 9 and one of 7 by 7.
    let lagoon = |column: i32, row: i32, west: i32, south: i32, size: i32| {
        (west..west + size).contains(&column) && (south..south + size).contains(&row)
    };
    let wm = sea(|column, row| !lagoon(column, row, 4, 8, 9) && !lagoon(column, row, 30, 8, 7));
    // In the first, three plots from the shore every way: the middle 3 by 3.
    // In the second, the middle alone.
    // The way round the edge of the map counts.
    for (start, site) in [(at(2, 20), at(33, 11)), (at(36, 4), at(9, 13))] {
        assert_eq!(at_sea::place(&wm, rows, false, &[start], 1), [site]);
    }
    // A second seat keeps from the first as well.
    let two = at_sea::place(&wm, rows, false, &[at(2, 20)], 2);
    assert_eq!(two[0], at(33, 11));
    assert!(lagoon(
        hex::axial_to_offset(two[1].0, two[1].1).0,
        hex::axial_to_offset(two[1].0, two[1].1).1,
        4,
        8,
        9
    ));
    // Ice on the water is not open water.
    let mut iced = wm.clone();
    iced.tiles.get_mut(&at(33, 11)).unwrap().feature = Some(crate::name!("ice"));
    let site = at_sea::place(&iced, rows, false, &[at(2, 20)], 1)[0];
    assert!(hex::axial_to_offset(site.0, site.1).0 < 13);
}

#[test]
fn a_map_with_too_little_open_sea_has_no_room_for_one() {
    let rows = Rows::of(None);
    let strait = |width: i32| sea(move |column, row| column >= width || !(5..12).contains(&row));
    // Seven rows of 7 give one middle each, and it takes eight.
    assert!(!at_sea::has_room(&strait(7), rows, false, 1));
    assert!(at_sea::has_room(&strait(9), rows, false, 1));
    assert!(!at_sea::has_room(&strait(9), rows, false, 3));
    // A water map asks for one stretch of five.
    assert!(at_sea::has_room(&strait(5), rows, true, 7));
    assert!(!at_sea::has_room(&strait(4), rows, true, 1));
}
