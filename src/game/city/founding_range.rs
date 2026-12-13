//! City spacing on connected land and across channels.
//!
//! GameplayDB `GlobalParameters.CITY_MIN_RANGE = 3` excludes rings 1..=3
//! on the same landmass. In stock T11 125326Z, (42,31) and (45,31) both
//! stand from t107, joined by continent name but separated by water.
//! Even across water the first rings of two cities cannot overlap.

use super::{Game, Pos, Rules};
use crate::world::{Tile, Topology};
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Reachability by a Settler would give both false positives (mountains)
/// and false negatives (embarkation). Only water divides the land. Treat
/// unseen tiles as potential bridges, never as proof of an island.
fn land(rules: &Rules, tile: &Tile) -> u8 {
    if rules.is_unknown(tile) {
        2
    } else {
        u8::from(!rules.is_water(tile))
    }
}

pub(in crate::game) struct LandAreas {
    rules: Arc<Rules>,
    layout: Arc<Vec<u32>>,
    topology: Topology,
    land: Vec<u8>,
    labels: Arc<Vec<u32>>,
}

impl LandAreas {
    fn new(g: &Game) -> Self {
        let grid = &g.map.tiles;
        let land: Vec<_> = grid.values().map(|t| land(&g.rules, t)).collect();
        let mut labels = g.label_routing_zones(&land);
        // Unknowns joined any land on either side in the flood, but cannot
        // themselves be the endpoint of a confirmed crossing.
        for (&kind, label) in land.iter().zip(&mut labels) {
            if kind == 2 {
                *label = 0;
            }
        }
        Self {
            rules: Arc::clone(&g.rules),
            layout: Arc::clone(grid.slot_layout()),
            topology: g.map.topology,
            land,
            labels: Arc::new(labels),
        }
    }

    /// Reuse across ownership changes, roads and improvements. A new map,
    /// a lost write log or one changed shoreline requires a fresh flood.
    fn current(&self, g: &Game, since: u64) -> bool {
        let grid = &g.map.tiles;
        if !Arc::ptr_eq(&self.rules, &g.rules)
            || self.topology != g.map.topology
            || !Arc::ptr_eq(&self.layout, grid.slot_layout())
        {
            return false;
        }
        if since == grid.write_chain() {
            return true;
        }
        let Some(writes) = grid.writes_since(since) else {
            return false;
        };
        let tiles = grid.values().as_slice();
        for pos in writes {
            if let Some(i) = grid.index_of(pos) {
                if self.land[i] != land(&g.rules, &tiles[i]) {
                    return false;
                }
            }
        }
        true
    }
}

impl Game {
    /// Labels in tile order. Zero denotes water or unknown ground.
    pub(crate) fn founding_land_areas(&self) -> Arc<Vec<u32>> {
        let mut cache = self.routing.borrow_mut();
        let chain = self.map.tiles.write_chain();
        if let Some((since, areas)) = &mut cache.founding_areas {
            if areas.current(self, *since) {
                *since = chain;
                return Arc::clone(&areas.labels);
            }
        }
        let areas = Arc::new(LandAreas::new(self));
        let labels = Arc::clone(&areas.labels);
        cache.founding_areas = Some((chain, areas));
        labels
    }

    /// Whether one city rules out the other. Only the third ring needs
    /// geography. The inner two are always excluded.
    pub(crate) fn founding_conflict(&self, a: Pos, b: Pos) -> bool {
        match self.wdist_capped(a, b, 3) {
            3 => !self.across_channel(a, b),
            d => d < 3,
        }
    }

    pub(crate) fn across_channel(&self, a: Pos, b: Pos) -> bool {
        let grid = &self.map.tiles;
        let (Some(i), Some(j)) = (grid.index_of(a), grid.index_of(b)) else {
            return false;
        };
        let areas = self.founding_land_areas();
        areas[i] != 0 && areas[j] != 0 && areas[i] != areas[j]
    }

    pub(crate) fn within_city_range(&self, site: Pos) -> bool {
        self.cities
            .values()
            .any(|c| self.founding_conflict(c.pos, site))
    }
}
