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
    /// Around a map this wide.
    Wraps(i32),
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
            (None, Topology::Cylinder | Topology::Mobius) => Shape::Wraps(self.width),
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
        match &self.shape {
            Shape::Wraps(width) => hex::wdistance(self.from, pos, *width),
            Shape::Flat => hex::distance(self.from, pos),
            Shape::Globe(row) => match row.distance_from(pos) {
                Some(steps) => steps,
                None => self.without_a_row(pos),
            },
            Shape::Other => self.without_a_row(pos),
        }
    }

    /// Whether `pos` is at most `limit` steps away. On a flat map most tiles
    /// that are not lie in a row too far.
    #[inline]
    pub(crate) fn reaches(&self, pos: Pos, limit: i32) -> bool {
        let too_far = matches!(self.shape, Shape::Wraps(_) | Shape::Flat)
            && (self.from.1 - pos.1).abs() > limit;
        !too_far && self.to(pos) <= limit
    }

    #[cold]
    #[inline(never)]
    fn without_a_row(&self, pos: Pos) -> i32 {
        self.map.distance(self.from, pos)
    }
}
