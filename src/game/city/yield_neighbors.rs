//! Most worked tiles have no adjacent yield source. The governor values
//! those tiles many times while policies, workers and ownership change.

use super::*;
use crate::world::NeighborStamp;
use std::sync::Weak;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Neighbors {
    Check,
    Bare,
    Zero,
}

#[derive(Default)]
pub(in crate::game) struct YieldNeighbors {
    map: NeighborStamp,
    rules: Weak<Rules>,
    plots: Vec<Neighbors>,
}

impl YieldNeighbors {
    fn plot(&mut self, game: &Game, index: usize) -> Option<&mut Neighbors> {
        if !self.map.matches(&game.map) || self.rules.as_ptr() != Arc::as_ptr(&game.rules) {
            self.map = game.map.neighbor_stamp()?;
            self.rules = Arc::downgrade(&game.rules);
            self.plots.clear();
            self.plots.resize(game.map.tiles.len(), Neighbors::Check);
        }
        self.plots.get_mut(index)
    }
}

impl Game {
    /// A feature contributes before the center's improvement, and a Nazca
    /// Line after it. Keep the actual additions in their original order.
    /// Any Line needs a fresh ownership check, even if its owner could
    /// not benefit on the last visit.
    pub(super) fn add_neighbor_yields(
        &self,
        pos: Pos,
        yields: &mut Yields,
        mut visit_line: impl FnMut(&Tile),
    ) {
        let mut result = Neighbors::Bare;
        let mut visit = |tile: &Tile| {
            if let Some(spec) = tile
                .feature
                .and_then(|f| self.rules.features.get_interned(f))
            {
                let bonus = spec.adjacent_yields;
                yields.add(bonus);
                // Repeating six additions of positive zero has the same
                // effect as one, including on a signed zero at the center.
                if [
                    bonus.food,
                    bonus.production,
                    bonus.gold,
                    bonus.science,
                    bonus.culture,
                    bonus.faith,
                ]
                .iter()
                .any(|v| v.to_bits() != 0)
                {
                    result = Neighbors::Check;
                } else if matches!(result, Neighbors::Bare) {
                    result = Neighbors::Zero;
                }
            }
            if tile.improvement == Some(crate::name!("nazca_line")) {
                result = Neighbors::Check;
                visit_line(tile);
            }
        };
        let Some(index) = self.map.tiles.index_of(pos) else {
            // A projection can supply a center outside the stored grid.
            for neighbor in self.nbrs(pos) {
                visit(&self.map.tiles[&neighbor]);
            }
            return;
        };
        let mut cache = self.query_memo.yield_neighbors.borrow_mut();
        let mut uncached = Neighbors::Check;
        let plot = cache.plot(self, index).unwrap_or(&mut uncached);
        match plot {
            Neighbors::Bare => return,
            Neighbors::Zero => return yields.add(Yields::default()),
            Neighbors::Check => {}
        }
        let tiles = self.map.tiles.values().as_slice();
        for &neighbor in self.map.neighbor_indices(index).as_slice() {
            visit(&tiles[neighbor as usize]);
        }
        *plot = result;
    }
}
