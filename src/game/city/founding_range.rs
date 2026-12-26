//! City spacing on connected land and across channels.
//!
//! GameplayDB `GlobalParameters.CITY_MIN_RANGE = 3` excludes rings 1..=3
//! on the same landmass. In stock T11 125326Z, (42,31) and (45,31) both
//! stand from t107, joined by continent name but separated by water.
//! Even across water the first rings of two cities cannot overlap.

use super::super::movement::MovementTables;
use super::{Game, Pos, Rules};
use crate::world::{Tile, Topology, WorldMap};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// The lower bit says ground, or what may be ground. The upper says unseen.
const WATER: u8 = 0b00;
const LAND: u8 = 0b01;
const UNSEEN: u8 = 0b11;

/// Reachability by a Settler would give both false positives (mountains)
/// and false negatives (embarkation). Only water divides the land. Treat
/// unseen tiles as potential bridges, never as proof of an island.
fn land(terrain: &MovementTables, tile: &Tile) -> u8 {
    if terrain.is_unknown(tile) {
        UNSEEN
    } else if terrain.is_water(tile) {
        WATER
    } else {
        LAND
    }
}

/// What each tile of a map is ([`land`]), 64 tiles to an entry: their lower
/// bits, then their upper ones. A map is compared with every one kept.
#[derive(Clone, PartialEq)]
struct Shores(Vec<[u64; 2]>);

impl Shores {
    fn of<T>(tiles: &[T], land: impl Fn(&T) -> u8) -> Self {
        let run = |tiles: &[T]| {
            tiles
                .iter()
                .enumerate()
                .fold([0, 0], |[ground, unseen], (at, tile)| {
                    let land = u64::from(land(tile));
                    [ground | (land & 1) << at, unseen | (land >> 1) << at]
                })
        };
        Self(tiles.chunks(64).map(run).collect())
    }

    fn at(&self, index: usize) -> u8 {
        let [ground, unseen] = self.0[index / 64].map(|bits| (bits >> (index % 64) & 1) as u8);
        ground | unseen << 1
    }
}

/// One division of a map into land areas. Every view of a game asks for its
/// own, so the last few are kept: a view mostly shows the same land as before,
/// or the same land with more of it revealed.
struct Flood {
    layout: Arc<Vec<u32>>,
    topology: Topology,
    land: Shores,
    /// Zero for water only: unseen ground belongs to the area it may join.
    areas: Vec<u32>,
    /// `areas`, with zero for unseen ground too.
    labels: Arc<Vec<u32>>,
    /// Names these areas in a cache key: no two floods share one. Never
    /// persisted, and never part of a game decision.
    stamp: u64,
}

/// Room for every major's view and the board itself, on each thread.
const FLOODS_KEPT: usize = 16;

thread_local! {
    /// The most recently used last.
    static FLOODS: RefCell<Vec<Arc<Flood>>> = const { RefCell::new(Vec::new()) };
}

pub(in crate::game) struct LandAreas {
    rules: Arc<Rules>,
    flood: Arc<Flood>,
}

/// The sites one controller's spacing rules out, for callers that mark whole
/// disks instead of asking about one pair. See [`Game::founding_spacing`].
pub(crate) struct FoundingSpacing {
    radius: i32,
    areas: Option<Arc<LandAreas>>,
}

impl FoundingSpacing {
    /// Changes whenever the land areas this spacing reads were drawn again.
    /// Zero for a spacing that reads none.
    pub(crate) fn stamp(&self) -> u64 {
        self.areas.as_ref().map_or(0, |areas| areas.flood.stamp)
    }
}

impl Flood {
    fn new(map: &WorldMap, land: Shores, areas: Vec<u32>) -> Self {
        static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);
        // Unknowns joined any land on either side in the flood, but cannot
        // themselves be the endpoint of a confirmed crossing.
        let labels = areas
            .iter()
            .enumerate()
            .map(|(at, &area)| if land.at(at) == LAND { area } else { 0 })
            .collect();
        Self {
            layout: Arc::clone(map.tiles.slot_arc()),
            topology: map.topology,
            land,
            areas,
            labels: Arc::new(labels),
            stamp: NEXT_STAMP.fetch_add(1, Ordering::Relaxed),
        }
    }

    fn of(g: &Game, land: Shores) -> Arc<Self> {
        let map = &g.map;
        FLOODS.with_borrow_mut(|kept| {
            // The oldest of those that differ least. No two are the same.
            let mut nearest: Option<(usize, usize)> = None;
            for (at, flood) in kept.iter().enumerate().rev() {
                let changes = flood.lies_on(map).then(|| flood.changes_to(&land));
                let Some(changes) = changes.flatten() else {
                    continue;
                };
                if nearest.is_none_or(|(fewest, _)| changes <= fewest) {
                    nearest = Some((changes, at));
                }
                if changes == 0 {
                    break;
                }
            }
            let flood = if let Some((0, at)) = nearest {
                kept.remove(at)
            } else {
                let revealed =
                    nearest.and_then(|(_, at)| Some((at, kept[at].revealed(map, &land)?)));
                let areas = match revealed {
                    // The view that asked has moved on from the older one.
                    Some((at, areas)) => {
                        kept.remove(at);
                        areas
                    }
                    None => {
                        let ground: Vec<u8> = (0..map.tiles.len()).map(|at| land.at(at)).collect();
                        g.label_routing_zones(&ground)
                    }
                };
                Arc::new(Self::new(map, land, areas))
            };
            if kept.len() == FLOODS_KEPT {
                kept.remove(0);
            }
            kept.push(Arc::clone(&flood));
            flood
        })
    }

    /// One layout is one set of tiles in one order, which is also what the
    /// map's own table of neighbors goes by.
    fn lies_on(&self, map: &WorldMap) -> bool {
        self.topology == map.topology && Arc::ptr_eq(&self.layout, map.tiles.slot_arc())
    }

    /// How many tiles differ from `land`. `None` when water has become
    /// ground, which can join areas this flood keeps apart.
    fn changes_to(&self, land: &Shores) -> Option<usize> {
        let mut changed = 0;
        for (old, new) in self.land.0.iter().zip(&land.0) {
            if new[0] & !old[0] != 0 {
                return None;
            }
            changed += ((old[0] ^ new[0]) | (old[1] ^ new[1])).count_ones() as usize;
        }
        Some(changed)
    }

    /// These areas after ground was revealed. Ground that stays ground keeps
    /// its area. Ground that turns out to be water leaves the rest of its area
    /// in one piece when the ground around it still touches; otherwise only a
    /// new flood can tell, and this is `None`.
    fn revealed(&self, map: &WorldMap, land: &Shores) -> Option<Vec<u32>> {
        let mut areas = self.areas.clone();
        for (run, (old, new)) in self.land.0.iter().zip(&land.0).enumerate() {
            let mut flooded = old[0] & !new[0];
            while flooded != 0 {
                let index = run * 64 + flooded.trailing_zeros() as usize;
                flooded &= flooded - 1;
                if !still_touches_around(map, &areas, index) {
                    return None;
                }
                areas[index] = 0;
            }
        }
        Some(areas)
    }
}

/// Whether the ground next to `index` hangs together without it.
fn still_touches_around(map: &WorldMap, areas: &[u32], index: usize) -> bool {
    let around = map.neighbor_indices(index);
    let around = around.as_slice();
    let ground = |at: usize| areas[around[at] as usize] != 0;
    let all = (0..around.len())
        .filter(|&at| ground(at))
        .fold(0u32, |mask, at| mask | 1 << at);
    let mut joined = all.isolate_lowest_one();
    let mut open = joined;
    while open != 0 {
        let at = open.trailing_zeros() as usize;
        open &= open - 1;
        let next = map.neighbor_indices(around[at] as usize);
        for (other, tile) in around.iter().enumerate() {
            let bit = 1 << other;
            if all & bit != 0 && joined & bit == 0 && next.as_slice().contains(tile) {
                joined |= bit;
                open |= bit;
            }
        }
    }
    joined == all
}

impl LandAreas {
    fn new(g: &Game) -> Self {
        let terrain = g.movement_tables();
        let tiles = g.map.tiles.values().as_slice();
        Self {
            rules: Arc::clone(&g.rules),
            flood: Flood::of(g, Shores::of(tiles, |tile| land(terrain, tile))),
        }
    }

    /// Reuse across ownership changes, roads and improvements. A new map,
    /// a lost write log or one changed shoreline requires a fresh flood.
    fn current(&self, g: &Game, since: u64) -> bool {
        let grid = &g.map.tiles;
        if !Arc::ptr_eq(&self.rules, &g.rules) || !self.flood.lies_on(&g.map) {
            return false;
        }
        let Some(writes) = grid.single_writes_since_state(since) else {
            return false;
        };
        let terrain = g.movement_tables();
        let tiles = grid.values().as_slice();
        writes.iter().all(|&(_, _, pos)| {
            pos.and_then(|pos| grid.index_of(pos))
                .is_some_and(|i| self.flood.land.at(i) == land(terrain, &tiles[i]))
        })
    }
}

impl Game {
    fn land_areas(&self) -> Arc<LandAreas> {
        let mut cache = self.routing.borrow_mut();
        let state = self.map.tiles.state_id();
        if let Some((since, areas)) = &mut cache.founding_areas {
            if areas.current(self, *since) {
                *since = state;
                return Arc::clone(areas);
            }
        }
        let areas = Arc::new(LandAreas::new(self));
        cache.founding_areas = Some((state, Arc::clone(&areas)));
        areas
    }

    /// Labels in tile order. Zero denotes water or unknown ground.
    pub(crate) fn founding_land_areas(&self) -> Arc<Vec<u32>> {
        Arc::clone(&self.land_areas().flood.labels)
    }

    /// The spacing of a controller that keeps cities `min_dist` tiles apart.
    /// A deliberately wider or narrower spacing is a preference and applies
    /// everywhere. At the rule's own four the third ring opens across a
    /// channel.
    pub(crate) fn founding_spacing(&self, min_dist: f64) -> FoundingSpacing {
        let radius = if min_dist.is_finite() && min_dist > 0.0 {
            min_dist.ceil() as i32 - 1
        } else {
            -1
        };
        FoundingSpacing {
            radius,
            areas: (radius == 3).then(|| self.land_areas()),
        }
    }

    /// Calls `visit` with the slot of every tile that a city at `city` rules
    /// out. A tile can be visited more than once on a wrapped map.
    pub(crate) fn for_each_excluded_site(
        &self,
        spacing: &FoundingSpacing,
        city: Pos,
        mut visit: impl FnMut(usize),
    ) {
        if spacing.radius < 0 {
            return;
        }
        let map = &self.map;
        let labels = spacing
            .areas
            .as_ref()
            .map(|areas| areas.flood.labels.as_slice());
        let label = |index: usize| labels.map_or(0, |labels| labels[index]);
        let home = map.tiles.index_of(city).map_or(0, label);
        map.for_each_disk(city, spacing.radius, |pos| {
            if let Some(index) = map.tiles.index_of(pos) {
                // The distance is only asked for across a channel. An inner
                // ring stays blocked even on an island.
                let other = label(index);
                if home != 0 && other != 0 && other != home && map.distance_capped(city, pos, 2) > 2
                {
                    return;
                }
                visit(index);
            }
        });
    }

    /// Whether one city rules out the other. Only the third ring needs
    /// geography. The inner two are always excluded.
    pub fn founding_conflict(&self, a: Pos, b: Pos) -> bool {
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

    /// Whether a standing city rules out founding at `site`.
    pub fn within_city_range(&self, site: Pos) -> bool {
        self.cities
            .values()
            .any(|c| self.founding_conflict(c.pos, site))
    }
}
