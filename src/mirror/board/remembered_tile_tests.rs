use super::*;
use crate::hex::axial_to_offset;
use crate::world::TileGrid;

#[test]
fn memory_follows_grid_order_even_across_partial_words_and_map_edges() {
    for (width, height) in [(1, 1), (7, 9), (8, 8), (13, 5), (11, 17), (32, 21)] {
        let grid = TileGrid::new(width, height);
        let mut snapshot = Snapshot::default();
        assert!(remembered_places(&grid, &snapshot).is_empty());
        for residue in [1, 0, 2, 1] {
            let mut plots = Vec::new();
            for x in (-1..=width).rev() {
                for y in -1..=height {
                    if (x + y).rem_euclid(3) == residue {
                        plots.push(
                            serde_json::from_value(serde_json::json!({"x": x, "y": y})).unwrap(),
                        );
                    }
                }
            }
            snapshot.merge_sweep(&TilesChunk {
                turn: 4,
                width,
                height,
                chunk: 1,
                plots,
            });
            let expected: Vec<_> = grid
                .keys()
                .copied()
                .filter(|&(q, r)| snapshot.is_revealed(axial_to_offset(q, r)))
                .collect();
            assert_eq!(remembered_places(&grid, &snapshot), expected);
        }
        assert_eq!(remembered_places(&grid, &snapshot).len(), grid.len());
    }
}
