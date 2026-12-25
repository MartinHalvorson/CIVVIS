//! Distances from one tile to many.

use super::{Topology, WorldMap};
use crate::hex;
use crate::sphere::RowTo;
use crate::Pos;

/// [`WorldMap::distance`] from one tile. The shape of the map is looked at
/// once, and on a globe the tile's row of distances is found once; each
/// distance is then a sum or a few reads.
pub(crate) struct Ruler<'a> {
    map: &'a WorldMap,
    from: Pos,
    shape: Shape<'a>,
}

enum Shape<'a> {
    Wraps,
    Flat,
    Globe(RowTo<'a>),
    /// Portals, and a globe too large to keep rows of.
    Other,
}

impl WorldMap {
    #[inline]
    pub(crate) fn ruler(&self, from: Pos) -> Ruler<'_> {
        let shape = match (self.sphere(), self.topology) {
            (Some(sphere), _) => sphere
                .cached_row_to(from)
                .map_or(Shape::Other, Shape::Globe),
            (None, Topology::Cylinder | Topology::Mobius) => Shape::Wraps,
            (None, Topology::Rectangle) => Shape::Flat,
            _ => Shape::Other,
        };
        Ruler {
            map: self,
            from,
            shape,
        }
    }
}

impl Ruler<'_> {
    #[inline]
    pub(crate) fn to(&self, pos: Pos) -> i32 {
        let read = match &self.shape {
            Shape::Wraps => Some(hex::wdistance(self.from, pos, self.map.width)),
            Shape::Flat => Some(hex::distance(self.from, pos)),
            Shape::Globe(row) => row.distance_from(pos),
            Shape::Other => None,
        };
        read.unwrap_or_else(|| self.map.distance(self.from, pos))
    }

    /// Whether `pos` is at most `limit` steps away.
    #[inline]
    pub(crate) fn reaches(&self, pos: Pos, limit: i32) -> bool {
        self.to(pos) <= limit
    }
}
