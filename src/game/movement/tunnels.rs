//! Ways through the mountains: the Mountain Tunnel and the Qhapaq Ñan, which
//! the game calls portals and which are both a tunnel here. The gates of the
//! Portals map (`mapgen/portals.rs`) have nothing to do with them.
//!
//! A mountain is closed to every unit, tunnel or not. A unit beside a tunnel
//! goes in and comes out beside that one or any other tunnel of the same
//! mountain range, which is as far as mountains touch mountains, and the whole
//! trip is one step. Going in costs what a road under the unit does, or
//! `MOVEMENT_PORTAL_COST` 2 where there is none; the way inside costs nothing;
//! coming out is free onto a road and costs what the ground does elsewhere.
//! `docs/FIDELITY.md`, "Mountain Tunnels are portals", has the live counts.
//!
//! A search reads a trip as one more neighbour of the tile it starts from, so
//! borders, stacking and zones of control are asked as for any other step. A
//! board without a tunnel, which is most, pays one lookup a search.

use super::*;
use crate::world::Topology;
use std::rc::Rc;

/// `MOVEMENT_PORTAL_COST`, for a unit that goes in from ground without a road.
const PORTAL_COST: f64 = 2.0;
/// How many boards keep their tunnels: a seat plans on a few at a time.
const KEPT_BOARDS: usize = 8;

/// A mountain range that has a tunnel.
#[derive(PartialEq)]
struct Range {
    /// Its mountains, by tile index.
    peaks: Vec<u32>,
    /// Each tile beside one of its tunnels, with that tunnel, in map order.
    doors: Vec<(u32, u32)>,
}

/// The tunnels of a board and what they join. As long as a board has the same
/// `Arc` of them, every trip leads where it did.
#[derive(PartialEq)]
pub(crate) struct Tunnels {
    topology: Topology,
    /// The tunnels themselves, in map order.
    holes: Vec<u32>,
    ranges: Vec<Range>,
    /// The tiles beside those ranges, none of them a mountain.
    foot: Vec<u32>,
    /// By a tile beside a tunnel: the tunnel, and its range.
    beside: BTreeMap<u32, Vec<(u32, usize)>>,
    /// The tiles beside a tunnel that are under water: no trip begins or ends there.
    wet: Vec<u32>,
    /// For every tile, how many tiles away the nearest one beside a tunnel is.
    to_door: Vec<u8>,
    /// No trip is longer than this, in tiles.
    longest: i32,
}

struct KeptTunnels {
    grid: crate::world::TileGridWeak,
    tunnels: Option<Arc<Tunnels>>,
    // A mountain range survives a change to a shore. Its exits do not.
    exits: Option<Box<Exits>>,
}

struct Exits {
    shape: (Topology, i32),
    rules: u64,
    from: BTreeMap<usize, Rc<[usize]>>,
    room: usize,
}

// Bound both the number of lists (including empty lists) and their combined
// length. Many small mountain ranges can have more doors than one long range
// and still need less space for their exits.
const KEPT_DOORS: usize = 128;
const KEPT_DESTINATIONS: usize = 4096;

thread_local! {
    static KEPT: std::cell::RefCell<Vec<KeptTunnels>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

impl MovementTables {
    /// A mountain, whatever stands on it.
    fn is_peak(&self, tile: &Tile) -> bool {
        self.terrain_flags
            .get(tile.terrain.id() as usize)
            .is_some_and(|flags| flags & (MOV_T_UNKNOWN | MOV_T_PASSABLE | MOV_T_WATER) == 0)
    }

    fn is_tunnel(&self, tile: &Tile) -> bool {
        tile.improvement.is_some_and(|improvement| {
            self.tunnel_improvement
                .get(improvement.id() as usize)
                .is_some_and(|tunnel| *tunnel)
        }) && self.is_peak(tile)
    }
}

impl Tunnels {
    /// The tunnels of this board: those of `kept`, boards of the same size,
    /// where they are still what one of them had.
    fn of<'a>(game: &Game, mut kept: impl Iterator<Item = &'a Arc<Self>>) -> Option<Arc<Self>> {
        let tables = movement_tables(&game.rules);
        let mut holes = Vec::new();
        for (at, tile) in game.map.tiles.values().as_slice().iter().enumerate() {
            if tile.improvement.is_some() && tables.is_tunnel(tile) {
                holes.push(at as u32);
            }
        }
        if holes.is_empty() {
            return None;
        }
        if let Some(same) = kept.find(|kept| kept.holds_for(game, &holes)) {
            debug_assert!(**same == Self::measured(game, holes));
            return Some(Arc::clone(same));
        }
        Some(Arc::new(Self::measured(game, holes)))
    }

    /// Whether these are the tunnels at `holes`, in the same ranges and with
    /// the same shore. The rest follows, and no other tile has a say in it.
    fn holds_for(&self, game: &Game, holes: &[u32]) -> bool {
        let tables = movement_tables(&game.rules);
        let tiles = game.map.tiles.values().as_slice();
        let is_peak = |&at: &u32| tables.is_peak(&tiles[at as usize]);
        let is_water = |at: &&u32| tables.is_water(&tiles[**at as usize]);
        let flat = matches!(self.topology, Topology::Cylinder | Topology::Rectangle)
            && game.map.sphere().is_none();
        flat && self.topology == game.map.topology
            && self.holes == holes
            && self
                .ranges
                .iter()
                .all(|range| range.peaks.iter().all(is_peak))
            && !self.foot.iter().any(is_peak)
            && self.beside.keys().filter(is_water).eq(&self.wet)
    }

    fn measured(game: &Game, holes: Vec<u32>) -> Self {
        let tables = movement_tables(&game.rules);
        let tiles = game.map.tiles.values().as_slice();
        let mut tunnels = Self {
            topology: game.map.topology,
            holes,
            ranges: Vec::new(),
            foot: Vec::new(),
            beside: BTreeMap::new(),
            wet: Vec::new(),
            to_door: vec![u8::MAX; tiles.len()],
            longest: 0,
        };
        let mut seen = vec![false; tiles.len()];
        for &hole in &tunnels.holes {
            if std::mem::replace(&mut seen[hole as usize], true) {
                continue;
            }
            let mut range = Range {
                peaks: vec![hole],
                doors: Vec::new(),
            };
            let mut asked = 0;
            while let Some(&peak) = range.peaks.get(asked) {
                asked += 1;
                let is_hole = tables.is_tunnel(&tiles[peak as usize]);
                for &near in game.map.neighbor_indices(peak as usize).as_slice() {
                    if !tables.is_peak(&tiles[near as usize]) {
                        if is_hole {
                            range.doors.push((near, peak));
                        }
                        if !std::mem::replace(&mut seen[near as usize], true) {
                            tunnels.foot.push(near);
                        }
                    } else if !std::mem::replace(&mut seen[near as usize], true) {
                        range.peaks.push(near);
                    }
                }
            }
            range.doors.sort_unstable();
            let number = tunnels.ranges.len();
            for &(door, hole) in &range.doors {
                tunnels.beside.entry(door).or_default().push((hole, number));
            }
            // Twice the way from one door to the farthest is no less than the
            // way between any two.
            let pos = |&(door, _): &(u32, u32)| tiles[door as usize].pos;
            if let Some(first) = range.doors.first().map(pos) {
                let away = range.doors.iter().map(|door| game.wdist(first, pos(door)));
                tunnels.longest = tunnels.longest.max(2 * away.max().unwrap_or(0));
            }
            tunnels.ranges.push(range);
        }
        let is_water = |at: &u32| tables.is_water(&tiles[*at as usize]);
        tunnels.wet = tunnels.beside.keys().copied().filter(is_water).collect();
        tunnels.measure_to_doors(game);
        tunnels
    }

    fn measure_to_doors(&mut self, game: &Game) {
        let mut reached: Vec<u32> = self.beside.keys().copied().collect();
        for &door in &reached {
            self.to_door[door as usize] = 0;
        }
        let mut at = 0;
        while let Some(&from) = reached.get(at) {
            at += 1;
            let further = self.to_door[from as usize].saturating_add(1);
            for &near in game.map.neighbor_indices(from as usize).as_slice() {
                let away = &mut self.to_door[near as usize];
                if *away > further {
                    *away = further;
                    reached.push(near);
                }
            }
        }
    }

    /// The fewest steps to `goal` from a tile that is `across` steps from it over the ground.
    ///
    /// A road by tunnel leads to an entrance, takes at least one trip
    /// and continues from the exit. The last part of the lower bound
    /// is the same at every tile in a search. For a goal off the board
    /// only the trip itself was counted.
    pub(in crate::game) fn fewest_steps_to(
        &self,
        goal: Option<usize>,
        range: i32,
    ) -> impl Fn(usize, i32) -> i32 + '_ {
        let distance = self.to_door.as_slice();
        let tail = goal.map(|to| 1 + (i32::from(distance[to]) - range).max(0));
        move |from, across| match tail {
            // No trip is shorter than its last part.
            Some(after) if across <= after => across,
            Some(after) => across.min(i32::from(distance[from]) + after),
            None => across.min(1),
        }
    }

    /// Whether a trip through the mountains can begin on this tile.
    #[inline]
    pub(in crate::game) fn is_door(&self, index: usize) -> bool {
        self.to_door[index] == 0
    }

    /// No trip is longer than this, in tiles.
    pub(crate) fn longest(&self) -> i32 {
        self.longest
    }

    /// Every tile that decides where the tunnels lead: the mountains of each
    /// range that has one, and the tiles beside the tunnels.
    pub(crate) fn tiles(&self) -> impl Iterator<Item = u32> + '_ {
        let doors = |range: &Range| {
            range
                .doors
                .iter()
                .map(|&(door, _)| door)
                .collect::<Vec<_>>()
        };
        self.ranges
            .iter()
            .flat_map(move |range| range.peaks.iter().copied().chain(doors(range)))
    }

    /// The zones of `zones` with every two that a tunnel joins made one, for
    /// units that walk. `zones` numbers the tiles a unit can cross without a
    /// tunnel, 0 for those it cannot.
    pub(in crate::game) fn join(&self, zones: &[u32]) -> Vec<u32> {
        let mut into: BTreeMap<u32, u32> = BTreeMap::new();
        let root = |into: &BTreeMap<u32, u32>, mut zone: u32| {
            while let Some(&next) = into.get(&zone) {
                zone = next;
            }
            zone
        };
        for range in &self.ranges {
            let mut first = None;
            for &(door, _) in &range.doors {
                let zone = zones[door as usize];
                if zone == 0 {
                    continue;
                }
                let zone = root(&into, zone);
                let first = *first.get_or_insert(zone);
                let first = root(&into, first);
                if zone != first {
                    into.insert(zone.max(first), zone.min(first));
                }
            }
        }
        zones.iter().map(|&zone| root(&into, zone)).collect()
    }
}

impl Game {
    /// This board's tunnels; `None` where there are none.
    pub(crate) fn tunnels(&self) -> Option<Arc<Tunnels>> {
        let grid = &self.map.tiles;
        KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if let Some(at) = kept.iter().position(|board| board.grid.matches(grid)) {
                kept[..=at].rotate_right(1);
                return kept[0].tunnels.clone();
            }
            let tables = movement_tables(&self.rules);
            let tiles = grid.values().as_slice();
            // What was found a few writes ago holds if none of them made or
            // unmade a tunnel or moved the shore beside one. Mountains
            // themselves do not come and go.
            let still = |board: &KeptTunnels| {
                board.grid.same_shape(grid)
                    && grid
                        .single_writes_since_state(board.grid.state_id())
                        .is_some_and(|writes| {
                            writes.iter().all(|&(_, _, pos)| {
                                pos.and_then(|pos| grid.index_of(pos)).is_some_and(|at| {
                                    let tile = &tiles[at];
                                    let Some(tunnels) = &board.tunnels else {
                                        return !tables.is_tunnel(tile);
                                    };
                                    let has = |tiles: &[u32]| tiles.contains(&(at as u32));
                                    tables.is_tunnel(tile) == has(&tunnels.holes)
                                        && (!tunnels.is_door(at)
                                            || tables.is_water(tile) == has(&tunnels.wet))
                                })
                            })
                        })
            };
            let tunnels = match kept.iter().position(still) {
                Some(at) => kept[at].tunnels.clone(),
                None => {
                    let alike = kept.iter().filter(|board| board.grid.same_shape(grid));
                    Tunnels::of(self, alike.filter_map(|board| board.tunnels.as_ref()))
                }
            };
            kept.truncate(KEPT_BOARDS - 1);
            kept.insert(
                0,
                KeptTunnels {
                    grid: grid.weak_token(),
                    tunnels: tunnels.clone(),
                    exits: None,
                },
            );
            tunnels
        })
    }

    /// Where a road of `uid` can begin: what it can enter beside it, or by a tunnel from here.
    pub(crate) fn first_steps(&self, uid: u32) -> Vec<Pos> {
        let from = &self.units[&uid];
        let mut steps = self.nbrs(from.pos).to_vec();
        if let (Some(tunnels), Some(at)) = (self.tunnels(), self.map.tiles.index_of(from.pos)) {
            let tiles = self.map.tiles.values().as_slice();
            let ways = self.ways_through(&tunnels, from, at);
            steps.extend(ways.into_iter().map(|to| tiles[to].pos));
        }
        steps.retain(|&to| self.can_enter(uid, from.pos, to));
        steps
    }

    /// The tiles one trip takes `unit` to from the tile at index `from`, in
    /// map order. It says nothing of what stands there: ask that as of a
    /// neighbour. Whose mountains the tunnels are in does not matter.
    #[inline]
    pub(in crate::game) fn ways_through(
        &self,
        tunnels: &Tunnels,
        unit: &Unit,
        from: usize,
    ) -> Vec<usize> {
        self.tunnel_exits(tunnels, unit, from)
            .as_deref()
            .unwrap_or_default()
            .to_vec()
    }

    /// A road search asks at every tile. Only set up the exit list at
    /// the few tiles which actually touch a tunnel. A road only reads it,
    /// so it can use the very slice the board keeps, even if another
    /// movement query changes the most recently used board.
    #[inline]
    pub(in crate::game) fn tunnel_exits(
        &self,
        tunnels: &Tunnels,
        unit: &Unit,
        from: usize,
    ) -> Option<Rc<[usize]>> {
        if !tunnels.is_door(from)
            || movement_tables(&self.rules).unit_flags(unit.kind) & MOV_U_SEA != 0
        {
            return None;
        }
        Some(self.ways_at_door(tunnels, from))
    }

    fn ways_at_door(&self, tunnels: &Tunnels, from: usize) -> Rc<[usize]> {
        // A rival can search thousands of roads through the same few
        // entrances. Keep their exits on the exact board that was read.
        // Bound the space even if every door leads to every other one.
        let map = &self.map;
        if !matches!(map.topology, Topology::Cylinder | Topology::Rectangle)
            || map.sphere().is_some()
        {
            return self.ways_from(tunnels, from).into();
        }
        KEPT.with_borrow_mut(|kept| {
            let Some(board) = kept.first_mut().filter(|board| {
                board.grid.matches(&map.tiles)
                    && board
                        .tunnels
                        .as_deref()
                        .is_some_and(|t| std::ptr::eq(t, tunnels))
            }) else {
                return self.ways_from(tunnels, from).into();
            };
            let shape = (map.topology, map.width);
            let rules = self.rules.id();
            let exits = board.exits.get_or_insert_with(|| {
                Box::new(Exits {
                    shape,
                    rules,
                    from: BTreeMap::new(),
                    room: KEPT_DESTINATIONS,
                })
            });
            if exits.shape != shape || exits.rules != rules {
                return self.ways_from(tunnels, from).into();
            }
            if let Some(ways) = exits.from.get(&from) {
                return ways.clone();
            }
            let ways: Rc<[usize]> = self.ways_from(tunnels, from).into();
            if exits.from.len() < KEPT_DOORS && ways.len() <= exits.room {
                exits.room -= ways.len();
                exits.from.insert(from, ways.clone());
            }
            ways
        })
    }

    /// The same for the Trader of a route, which no borders stop, from every
    /// tile that a trip leads on from.
    pub(in crate::game) fn trader_trips(&self, tunnels: &Tunnels) -> BTreeMap<usize, Vec<usize>> {
        let ways = |&door: &u32| {
            let from = door as usize;
            (from, self.ways_from(tunnels, from))
        };
        let mut trips: BTreeMap<_, _> = tunnels.beside.keys().map(ways).collect();
        trips.retain(|_, ways| !ways.is_empty());
        trips
    }

    /// Where a trip leads from the tile at index `from`. A tile right beside
    /// `from` is left to the ordinary step. Nobody goes in from the water or
    /// comes out on it: of 81 trips in 71 live games none did.
    fn ways_from(&self, tunnels: &Tunnels, from: usize) -> Vec<usize> {
        let Some(holes) = tunnels.beside.get(&(from as u32)) else {
            return Vec::new();
        };
        let tables = movement_tables(&self.rules);
        let tiles = self.map.tiles.values().as_slice();
        if tables.is_water(&tiles[from]) {
            return Vec::new();
        }
        let mut ways: Vec<usize> = Vec::new();
        // Tunnels::of records all the holes of one range together.
        let mut entered = None;
        for &(_, range) in holes {
            if entered == Some(range) {
                continue;
            }
            entered = Some(range);
            for &(door, _) in &tunnels.ranges[range].doors {
                let to = door as usize;
                if to != from
                    && !ways.contains(&to)
                    && !tables.is_water(&tiles[to])
                    && self.wdist_capped(tiles[from].pos, tiles[to].pos, 1) != 1
                {
                    ways.push(to);
                }
            }
        }
        ways.sort_unstable();
        ways
    }

    /// Whether one trip takes `unit` from `from` to `to`, whatever is there.
    pub(in crate::game) fn tunnels_join(&self, unit: &Unit, from: Pos, to: Pos) -> bool {
        let index = |pos: Pos| self.map.tiles.index_of(pos);
        self.tunnels().is_some_and(|tunnels| {
            index(from).zip(index(to)).is_some_and(|(from, to)| {
                self.ways_through(&tunnels, unit, from)
                    .binary_search(&to)
                    .is_ok()
            })
        })
    }

    /// What a trip between two tiles that tunnels join costs.
    pub(in crate::game) fn trip_price(&self, terms: &StepTerms, from: &Tile, to: &Tile) -> f64 {
        let into = if from.road > 0 {
            road_price(from.road)
        } else {
            PORTAL_COST
        };
        if to.road > 0 {
            return into;
        }
        let tables = movement_tables(&self.rules);
        let is_city = || self.city_at(to.pos).is_some();
        into + self.ground_cost(tables, to, GroundWaivers::of(terms), is_city)
    }
}

#[cfg(test)]
mod tests;
