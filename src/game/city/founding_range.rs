//! City spacing on connected land and across channels.
//!
//! GameplayDB `GlobalParameters.CITY_MIN_RANGE = 3` excludes rings 1..=3
//! on the same landmass. In stock T11 125326Z, (42,31) and (45,31) both
//! stand from t107, joined by continent name but separated by water.
//! Even across water the first rings of two cities cannot overlap.

use super::super::movement::MovementTables;
use super::{Game, Pos, Rules};
use crate::world::{Tile, TileBits, Topology, WorldMap};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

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
            let [mut ground, mut unseen] = [0; 2];
            for tile in tiles.iter().rev() {
                let land = u64::from(land(tile));
                ground = ground << 1 | land & 1;
                unseen = unseen << 1 | land >> 1;
            }
            [ground, unseen]
        };
        Self(tiles.chunks(64).map(run).collect())
    }

    fn at(&self, index: usize) -> u8 {
        let [ground, unseen] = self.0[index / 64].map(|bits| (bits >> (index % 64) & 1) as u8);
        ground | unseen << 1
    }

    fn set(&mut self, index: usize, land: u8) {
        for (bits, is) in self.0[index / 64].iter_mut().zip([land & 1, land >> 1]) {
            *bits = *bits & !(1 << (index % 64)) | u64::from(is) << (index % 64);
        }
    }
}

/// One division of a map into land areas. Every view of a game asks for its
/// own, so the last few are kept: a view mostly shows the same land as before,
/// or the same land with more of it revealed.
pub(in crate::game) struct LandAreas {
    /// Not held: areas outlive the board they were drawn for, and its rules
    /// need not. A `Weak` still keeps the address from being used again.
    rules: Weak<Rules>,
    layout: Arc<Vec<u32>>,
    topology: Topology,
    land: Shores,
    /// Zero for water only: unseen ground belongs to the area it may join.
    areas: Vec<u32>,
    /// `areas`, with zero for unseen ground too.
    labels: Arc<Vec<u32>>,
    /// Names these areas in a cache key: no two divisions share one. Never
    /// persisted, and never part of a game decision.
    stamp: u64,
    /// The ground that the cities at these places rule out at the rule's own
    /// spacing. The most recently used last.
    ruled_out: Mutex<Vec<(Vec<Pos>, Arc<TileBits>)>>,
}

/// How many sets of cities one division of the land keeps the ground of: two
/// players who know the same land need not know the same cities.
const RULED_OUT_KEPT: usize = 4;

/// Room for every major's view and the board itself, on each thread.
const AREAS_KEPT: usize = crate::game::vision_memo::BOARDS_KEPT;

thread_local! {
    /// Each with the state of the tiles it was last asked for. The most
    /// recently used last.
    static KEPT: RefCell<Vec<(u64, Arc<LandAreas>)>> = const { RefCell::new(Vec::new()) };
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
        self.areas.as_ref().map_or(0, |areas| areas.stamp)
    }
}

impl LandAreas {
    fn new(g: &Game, land: Shores, areas: Vec<u32>) -> Self {
        static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);
        // Unknowns joined any land on either side in the flood, but cannot
        // themselves be the endpoint of a confirmed crossing.
        let mut labels = areas.clone();
        for (labels, [_, unseen]) in labels.chunks_mut(64).zip(&land.0) {
            for (at, label) in labels.iter_mut().enumerate() {
                *label *= (!unseen >> at & 1) as u32;
            }
        }
        Self {
            rules: Arc::downgrade(&g.rules),
            layout: Arc::clone(g.map.tiles.slot_arc()),
            topology: g.map.topology,
            land,
            areas,
            labels: Arc::new(labels),
            stamp: NEXT_STAMP.fetch_add(1, Ordering::Relaxed),
            ruled_out: Mutex::default(),
        }
    }

    fn of(g: &Game) -> Arc<Self> {
        let written = KEPT.with_borrow(|kept| {
            let mut kept = kept.iter().rev();
            kept.find_map(|(since, areas)| areas.land_since(g, *since))
        });
        let land = written.unwrap_or_else(|| {
            let terrain = g.movement_tables();
            Shores::of(g.map.tiles.values().as_slice(), |tile| land(terrain, tile))
        });
        Self::with_land(g, land)
    }

    fn with_land(g: &Game, land: Shores) -> Arc<Self> {
        let map = &g.map;
        KEPT.with_borrow_mut(|kept| {
            // The oldest of those that differ least. No two are the same.
            let mut nearest: Option<(usize, usize)> = None;
            for (at, (_, areas)) in kept.iter().enumerate().rev() {
                let changes = areas.lies_on(g).then(|| areas.changes_to(&land));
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
            let areas = if let Some((0, at)) = nearest {
                kept.remove(at).1
            } else {
                let revealed =
                    nearest.and_then(|(_, at)| Some((at, kept[at].1.revealed(map, &land)?)));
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
                Arc::new(Self::new(g, land, areas))
            };
            if kept.len() == AREAS_KEPT {
                kept.remove(0);
            }
            kept.push((map.tiles.state_id(), Arc::clone(&areas)));
            areas
        })
    }

    /// One layout is one set of tiles in one order, which is also what the
    /// map's own table of neighbors goes by.
    fn lies_on(&self, g: &Game) -> bool {
        self.topology == g.map.topology
            && Arc::ptr_eq(&self.layout, g.map.tiles.slot_arc())
            && std::ptr::eq(self.rules.as_ptr(), Arc::as_ptr(&g.rules))
    }

    /// The land of `g`, whose tiles were this land in the state `since`: only
    /// what was written on them after it is read. `None` for another map, or
    /// when the log of writes does not go back that far.
    fn land_since(&self, g: &Game, since: u64) -> Option<Shores> {
        let grid = &g.map.tiles;
        let writes = grid
            .single_writes_since_state(since)
            .filter(|_| self.lies_on(g))?;
        let terrain = g.movement_tables();
        let tiles = grid.values().as_slice();
        let mut now = self.land.clone();
        for &(_, _, pos) in writes {
            let index = grid.index_of(pos?)?;
            now.set(index, land(terrain, &tiles[index]));
        }
        Some(now)
    }

    /// How many tiles differ from `land`. `None` when water has become
    /// ground, which can join areas this division keeps apart.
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

impl Game {
    /// Kept across ownership changes, roads and improvements: only a changed
    /// shoreline, another map or a lost write log asks for another division.
    fn land_areas(&self) -> Arc<LandAreas> {
        let mut cache = self.routing.borrow_mut();
        let state = self.map.tiles.state_id();
        if let Some((since, areas)) = &mut cache.founding_areas {
            if *since == state && areas.lies_on(self)
                || areas.land_since(self, *since).as_ref() == Some(&areas.land)
            {
                *since = state;
                return Arc::clone(areas);
            }
        }
        let areas = LandAreas::of(self);
        cache.founding_areas = Some((state, Arc::clone(&areas)));
        areas
    }

    /// Labels in tile order. Zero denotes water or unknown ground.
    pub(crate) fn founding_land_areas(&self) -> Arc<Vec<u32>> {
        Arc::clone(&self.land_areas().labels)
    }

    /// By tile index, which piece of land a tile is on, and zero for water. Mountains and
    /// unseen ground join what they touch, so no walk over land leads from one piece to
    /// another. The walk between two tiles of one piece may still be shut.
    pub(crate) fn pieces_of_land(&self) -> impl Fn(usize) -> u32 {
        let areas = self.land_areas();
        move |index| areas.areas[index]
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
        let labels = spacing.areas.as_ref().map(|areas| areas.labels.as_slice());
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

    /// The slots of all tiles that a city at one of `cities` rules out.
    pub(crate) fn ruled_out_by(
        &self,
        spacing: &FoundingSpacing,
        cities: impl Iterator<Item = Pos>,
    ) -> TileBits {
        let mut bits = TileBits::with_capacity(self.map.tiles.len());
        for city in cities {
            self.for_each_excluded_site(spacing, city, |index| bits.insert(index));
        }
        bits
    }

    /// The slots of all tiles that the cities of this board rule out. At the
    /// rule's own spacing they are kept until a city comes or goes, or the
    /// land is divided anew.
    pub(crate) fn ruled_out_by_the_cities(&self, spacing: &FoundingSpacing) -> Arc<TileBits> {
        let cities = || self.cities.values().map(|city| city.pos);
        let Some(areas) = &spacing.areas else {
            return Arc::new(self.ruled_out_by(spacing, cities()));
        };
        let kept = || {
            areas
                .ruled_out
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        };
        let found = {
            let mut kept = kept();
            let at = kept
                .iter()
                .position(|(by, _)| by.iter().copied().eq(cities()));
            at.map(|at| {
                kept[at..].rotate_left(1);
                Arc::clone(&kept[kept.len() - 1].1)
            })
        };
        if let Some(bits) = found {
            debug_assert!(*bits == self.ruled_out_by(spacing, cities()));
            return bits;
        }
        let bits = Arc::new(self.ruled_out_by(spacing, cities()));
        let mut kept = kept();
        if kept.len() == RULED_OUT_KEPT {
            kept.remove(0);
        }
        kept.push((cities().collect(), Arc::clone(&bits)));
        bits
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

    /// DIAGNOSTIC, to be taken back: the way over land from one tile to another.
    pub fn diag_way_over_land(&self, a: Pos, b: Pos) -> String {
        let water = |pos: &Pos| self.rules.is_water(&self.map.tiles[pos]);
        let mut from: std::collections::BTreeMap<Pos, Pos> = [(a, a)].into();
        let mut open = std::collections::VecDeque::from([a]);
        while let Some(pos) = open.pop_front() {
            for next in self.map.neighbors(pos) {
                if !water(&next) && !from.contains_key(&next) {
                    from.insert(next, pos);
                    open.push_back(next);
                }
            }
        }
        let mut way = Vec::new();
        let mut at = b;
        while let Some(&before) = from.get(&at) {
            let tile = &self.map.tiles[&at];
            way.push(format!(
                "{at:?} {} {:?} polar={} thawed_by={:?}",
                tile.terrain,
                tile.feature,
                self.map.polar_land.contains(&at),
                self.map
                    .polar_thaw
                    .iter()
                    .position(|layer| layer.contains(&at))
            ));
            if before == at {
                break;
            }
            at = before;
        }
        let labels = self.founding_land_areas();
        let label = |pos: Pos| self.map.tiles.index_of(pos).map(|at| labels[at]);
        format!(
            "phase {} labels {:?} {:?} way {}",
            self.climate_phase,
            label(a),
            label(b),
            way.join(" < ")
        )
    }

    /// Whether a standing city rules out founding at `site`.
    pub fn within_city_range(&self, site: Pos) -> bool {
        self.cities
            .values()
            .any(|c| self.founding_conflict(c.pos, site))
    }
}
