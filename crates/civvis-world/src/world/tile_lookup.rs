//! Position lookup for loops over city land, explored ground, and unit sight.
//! Only a complete cylinder accepts a neighboring copy of a longitude.
//! Partial views and maps with other geometries use their own stored positions.

use super::{TileGrid, Topology, WorldMap};
use crate::Pos;

#[derive(Clone, Copy)]
pub struct TileLookup<'a> {
    grid: &'a TileGrid,
    slots: Option<&'a [u32]>,
    bounds: (u32, u32),
    wraps: bool,
}

impl WorldMap {
    /// Decide how to locate a tile once before visiting a set of positions.
    /// Use the grid directly if the caller needs only exact positions.
    #[inline]
    pub fn tile_lookup(&self) -> TileLookup<'_> {
        let grid = &self.tiles;
        let dense = matches!(self.topology, Topology::Cylinder | Topology::Rectangle)
            && self.sphere().is_none()
            && grid.is_complete_dense()
            && grid.bounds == (self.width as u32, self.height as u32);
        TileLookup {
            grid,
            bounds: grid.bounds,
            slots: dense.then(|| grid.slot_slice()),
            wraps: self.topology == Topology::Cylinder,
        }
    }
}

impl TileLookup<'_> {
    /// Whether every cell of a flat rectangle or cylinder has a tile.
    #[inline]
    pub fn is_dense_flat(&self) -> bool {
        self.slots.is_some()
    }

    /// Index in tile-vector order. Shift the axial column before checking
    /// the edge. A negative axial coordinate can lie inside the rectangle.
    #[inline]
    pub fn index_of(&self, pos: Pos) -> Option<usize> {
        let Some(slots) = self.slots else {
            return self.grid.index_of(pos);
        };
        let (width, height) = self.bounds;
        let row = pos.1 as u32;
        if row >= height {
            return None;
        }
        // Compute the longitude in a wider type so even the seam of an
        // extreme axial position cannot overflow into a different column.
        let col = i64::from(pos.0) + i64::from(row >> 1);
        let start = row as usize * width as usize;
        if (col as u64) < u64::from(width) {
            return Some(slots[start + col as usize] as usize);
        }
        if !self.wraps {
            return None;
        }
        let wrapped = col.rem_euclid(i64::from(width));
        Some(slots[start + wrapped as usize] as usize)
    }
}
