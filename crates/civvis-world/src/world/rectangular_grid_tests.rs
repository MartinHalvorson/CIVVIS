use super::*;

fn compare_rectangle(width: i32, height: i32) {
    // Take the same path as a save, with the tiles supplied in row order.
    let mut rows = Vec::new();
    for r in 0..height {
        for col in 0..width {
            rows.push(Tile::new(hex::offset_to_axial(col, r)));
        }
    }
    let expected = TileGrid::from_tiles(width, height, rows);
    let actual = TileGrid::new(width, height);
    assert_eq!(actual.is_complete_dense(), expected.is_complete_dense());
    assert_eq!(
        actual.slot_slice(),
        expected.slot_slice(),
        "{width} x {height}"
    );
    assert_eq!(actual.epoch(), expected.epoch());
    assert!(actual.values().eq(expected.values()), "{width} x {height}");
    for (index, tile) in actual.values().enumerate() {
        assert_eq!(actual.index_of(tile.pos), Some(index));
    }
}

#[test]
fn a_new_rectangle_has_the_same_tiles_in_the_same_order_as_a_loaded_one() {
    for width in -1..=15 {
        for height in -1..=17 {
            compare_rectangle(width, height);
        }
    }
    for (width, height) in [(1, 251), (256, 1), (74, 46), (106, 66), (127, 83)] {
        compare_rectangle(width, height);
    }
}

#[test]
fn a_column_is_checked_after_the_axial_shift_and_never_wraps_to_another_row() {
    for (width, height) in [(1, 5), (9, 6), (-1, 3), (4, -2), (0, 0)] {
        let grid = TileGrid::new(width, height);
        for row in -2..=8 {
            for q in -6..=11 {
                let (col, r) = hex::axial_to_offset(q, row);
                let expected = ((0..width).contains(&col) && (0..height).contains(&r))
                    .then(|| (r * width + col) as usize);
                assert_eq!(grid.cell((q, row)), expected);
                assert_eq!(
                    grid.get(&(q, row)).map(|t| t.pos),
                    expected.map(|_| (q, row))
                );
            }
        }
        for p in [(i32::MIN, 2), (i32::MAX, 4), (0, i32::MIN), (-1, i32::MAX)] {
            assert_eq!(grid.index_of(p), None);
        }
    }
}

#[test]
fn a_sparse_save_can_still_repeat_tiles_or_give_them_in_any_order() {
    let a = Tile::new((1, 0));
    let b = Tile::new((-1, 2));
    let grid = TileGrid::from_tiles(4, 3, vec![a, b, a, b]);
    assert!(!grid.is_complete_dense());
    assert!(grid.values().copied().eq([b, a]));
    assert_eq!(grid.index_of(b.pos), Some(0));
    assert_eq!(grid.index_of(a.pos), Some(1));
    assert_eq!(grid.index_of((0, 0)), None);
}
