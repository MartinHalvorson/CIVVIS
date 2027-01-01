//! Distances from one tile to many.

use super::{Topology, WorldMap};
use crate::hex;
use crate::sphere::RowTo;
use crate::Pos;

/// [`WorldMap::distance`] from one tile. The shape of the map is looked at
/// once, and on a globe the tile's row of distances is found once; each
/// distance is then a sum or a few reads.
pub struct Ruler<'a> {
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
    pub fn ruler(&self, from: Pos) -> Ruler<'_> {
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
    pub fn from(&self) -> Pos {
        self.from
    }

    #[inline]
    pub fn to(&self, pos: Pos) -> i32 {
        match &self.shape {
            Shape::Wraps(width) => hex::wdistance(self.from, pos, *width),
            Shape::Flat => hex::distance(self.from, pos),
            Shape::Globe(row) => match row.distance_from(pos) {
                Some(steps) => steps,
                None => without_a_row(self.map, self.from, pos),
            },
            Shape::Other => without_a_row(self.map, self.from, pos),
        }
    }

    /// [`Self::to`] for a loop so tight that the call itself tells: on a map that wraps the
    /// loop keeps what does not change between two tiles.
    #[inline(always)]
    pub fn to_in_loop(&self, pos: Pos) -> i32 {
        match self.shape {
            Shape::Wraps(width) => hex::wdistance(self.from, pos, width),
            _ => self.to(pos),
        }
    }

    /// The distance to `pos` if that is at most `limit`. On a flat map most
    /// tiles farther away than that already lie too many rows away.
    #[inline]
    pub fn within(&self, pos: Pos, limit: i32) -> Option<i32> {
        if matches!(self.shape, Shape::Wraps(_) | Shape::Flat)
            && (self.from.1 - pos.1).abs() > limit
        {
            return None;
        }
        Some(self.to(pos)).filter(|steps| *steps <= limit)
    }

    #[inline]
    pub fn reaches(&self, pos: Pos, limit: i32) -> bool {
        self.within(pos, limit).is_some()
    }
}

/// Takes values, not the ruler: a ruler whose address goes nowhere stays in
/// registers through a loop.
#[cold]
#[inline(never)]
fn without_a_row(map: &WorldMap, from: Pos, pos: Pos) -> i32 {
    map.distance(from, pos)
}
