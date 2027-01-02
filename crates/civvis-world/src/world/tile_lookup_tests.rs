use super::*;
use crate::sphere::Solid;

#[test]
fn flat_slots_use_tile_order_and_only_the_cylinder_wraps() {
    for (width, height) in [(1, 7), (8, 1), (9, 10), (74, 46)] {
        for map in [WorldMap::new(width, height), WorldMap::arena(width, height)] {
            let lookup = map.tile_lookup();
            assert!(lookup.is_dense_flat());
            for row in -2..height + 2 {
                for column in -3 * width..4 * width {
                    let pos = hex::offset_to_axial(column, row);
                    let target = if map.topology == Topology::Cylinder {
                        hex::offset_to_axial(column.rem_euclid(width), row)
                    } else {
                        pos
                    };
                    assert_eq!(lookup.index_of(pos), map.tiles.index_of(target), "{pos:?}");
                }
            }
            for (i, tile) in map.tiles.values().enumerate() {
                assert_eq!(lookup.index_of(tile.pos), Some(i));
            }
        }
    }
}

#[test]
fn an_extreme_axial_column_cannot_overflow_into_another_row() {
    let map = WorldMap::new(11, 7);
    let wall = map.walled();
    for q in [i32::MIN, i32::MAX] {
        let pos = (q, 6);
        let col = (i64::from(q) + 3).rem_euclid(11) as i32;
        assert_eq!(
            map.tile_lookup().index_of(pos),
            map.tiles.index_of(hex::offset_to_axial(col, 6))
        );
        assert_eq!(wall.tile_lookup().index_of(pos), None);
    }
}

#[test]
fn other_shapes_missing_tiles_and_replaced_grids_require_exact_positions() {
    let mut sparse = WorldMap::new(7, 3);
    sparse.tiles = TileGrid::from_tiles(7, 3, vec![Tile::new((0, 0)), Tile::new((1, 0))]);
    let mut different = WorldMap::new(8, 6);
    different.tiles = TileGrid::new(6, 8);
    for map in [
        sparse,
        different,
        WorldMap::mobius(12, 7),
        WorldMap::solid(Solid::Icosahedron, 3),
        WorldMap::solid(Solid::Tetrahedron, 4),
        WorldMap::portal_template(3, 3).0,
    ] {
        let lookup = map.tile_lookup();
        assert!(!lookup.is_dense_flat());
        for pos in map
            .tiles
            .keys()
            .copied()
            .chain([(7, 0), (4, 1), (-27, 4), (0, -2)])
        {
            assert_eq!(lookup.index_of(pos), map.tiles.index_of(pos));
        }
    }
}
