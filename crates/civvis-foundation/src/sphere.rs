//! The Planet map: a closed globe of hexagons and twelve pentagons.
//!
//! Every other CIVVIS map is a cylinder — a rectangle that wraps east to west
//! and stops at a north and a south edge. A sphere cannot be covered by
//! hexagons alone; Euler's formula insists on twelve pentagons, which is why a
//! football is built the way it is. Planet uses exactly that shape: subdivide
//! each face of an icosahedron into a triangular lattice of frequency `n`,
//! push the lattice points onto the unit sphere, and treat every point as one
//! tile. Two points are neighbours when the lattice joins them, so a tile has
//! six neighbours everywhere except at the icosahedron's twelve corners, which
//! have five. The tiles are the faces of the dual Goldberg polyhedron — the
//! hexagons and pentagons the map is drawn with.
//!
//! A frequency-`n` sphere holds `10n² + 2` tiles.
//!
//! The same construction on another solid gives another world ([`Solid`]). A
//! tetrahedron's four faces, cut the same way, make `2n² + 2` tiles: hexagons,
//! and four triangles at its corners. The rules do not know the difference.
//! They ask this module who is next to whom and how far apart, and it answers
//! from the lattice; only a viewer, which draws that world with flat faces and
//! sharp edges, is told which solid it is.
//!
//! ## Where this construction comes from
//!
//! It is the same shape Uber's H3 geospatial index uses, and for the same
//! reasons. A lattice point is placed by barycentric coordinates on the flat
//! icosahedron face and then pushed out to the sphere, which is exactly a
//! gnomonic projection of that face — H3 describes itself as "gnomonic
//! projections centered on icosahedron faces", laying its grid on the faces
//! themselves rather than on an unfolded net, and this module does the same.
//! Two differences follow from being a game rather than an index: there is one
//! resolution per map size instead of H3's sixteen nested ones, since a game
//! is played at a single scale; and where H3 orients its icosahedron so that
//! the twelve pentagons fall in the ocean, a generated world can simply be
//! told to leave them under water (see [`Sphere::pentagons`]).
//!
//! The twelve pentagons are the only irregularity, and they are handled by
//! never assuming a tile has six of anything: adjacency, distance and rings
//! all come from the tile graph, not from coordinate arithmetic. That is the
//! part of a hex grid that quietly breaks on a sphere.
//!
//! ## Laying a sphere out in the engine's rectangle
//!
//! Tiles are addressed by the same offset column/row pair the flat maps use,
//! because `world::TileGrid` stores hexes in a dense rectangle and
//! every rule in the engine speaks [`Pos`]. The sphere is cut into the ten
//! rhombi formed by pairing adjacent icosahedron faces — two per each of the
//! five longitude lunes — and each rhombus owns an `n × n` half-open block of
//! its own lattice. That is a partition: `10 · n² = 10n²` tiles, leaving the
//! two poles, which get a row of their own at each end. The rectangle is
//! therefore `5n` columns by `2n + 2` rows, with the two pole rows holding one
//! tile each.
//!
//! The rectangle is storage, not geography: a row is not a parallel of
//! latitude. Anything that wants latitude asks for it ([`Sphere::latitude`]),
//! and anything that wants adjacency or distance asks the graph. The sphere's
//! geometry is a pure function of its frequency, so it is built once per
//! frequency and shared by every map and every cloned game that uses it.

use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::fast_map::FastMap;
use crate::hex;
use crate::Pos;

/// The transcendentals world geometry is allowed to call.
///
/// IEEE-754 pins `sqrt` and the arithmetic operators to correct rounding, but
/// only *recommends* it for `sin`, `cos`, `asin`, `acos`, `atan` and `atan2`.
/// Rust's `f64` methods take whatever the platform links — Apple's libm on
/// macOS, glibc's on Linux, the UCRT's on Windows, and Rust's own `libm` on
/// `wasm32-unknown-unknown` — and those implementations differ by an ULP on
/// some inputs. One ULP of latitude moves a tile across a climate threshold,
/// which is how the same seed generated a different globe in the browser than
/// on the desktop (#1061). Flat maps never showed it because flat mapgen
/// reaches none of this: its coordinates are row-index arithmetic.
///
/// Routing every trig call in the geometry path through the `libm` crate gives
/// all targets the same bits, so a globe world is a pure function of its seed
/// again, on every platform at once. `sqrt` stays on the std method: it is
/// correctly rounded by the standard and by wasm's `f64.sqrt` instruction.
///
/// Anything that turns a seed into tiles must come through here rather than
/// call the `f64` methods; see `docs/FLOAT_DETERMINISM.md` for the full
/// contract and the evidence.
pub mod trig {
    #[inline]
    pub fn sin(x: f64) -> f64 {
        libm::sin(x)
    }

    #[inline]
    pub fn cos(x: f64) -> f64 {
        libm::cos(x)
    }

    #[inline]
    pub fn asin(x: f64) -> f64 {
        libm::asin(x)
    }

    #[inline]
    pub fn acos(x: f64) -> f64 {
        libm::acos(x)
    }

    #[inline]
    pub fn atan(x: f64) -> f64 {
        libm::atan(x)
    }

    #[inline]
    pub fn atan2(y: f64, x: f64) -> f64 {
        libm::atan2(y, x)
    }

    #[inline]
    pub fn atanh(x: f64) -> f64 {
        libm::atanh(x)
    }
}

/// Exact distances are precomputed out to this radius for every tile. It
/// covers the radii the rules actually ask about — a city's workable tiles,
/// district adjacency, unit sight — so the common query is a binary search
/// over a small shared table rather than a search of the map.
const RING_RADIUS: i32 = 6;

/// The radius of [`Sphere`]'s near rings: most disk readers ask for radius 2
/// or 3, and these let them filter the 37 tiles they can want rather than
/// the 127 of a full ring.
const NEAR_RADIUS: i32 = 3;

/// How far past [`RING_RADIUS`] a centre's rings are kept once it has been
/// walked from. Loyalty is felt nine tiles out and a settler looks for land
/// eleven and twelve away, from the same cities turn after turn.
const KEPT_RADIUS: i32 = 12;

/// The most centres whose rings are kept, about 1.4 KB each.
const KEPT_CENTRES: usize = 4096;

const SHORT_SIGHT_ARC_BYTES: usize = 16 * 1024 * 1024;

/// Distinct samples of the original great-circle walk, including endpoints.
/// Terrain is deliberately absent: the caller still reads every blocker live.
pub struct ShortSightArc {
    pub positions: [Pos; 4],
    pub len: usize,
}

impl ShortSightArc {
    #[inline]
    pub fn interior(&self) -> &[Pos] {
        &self.positions[1..self.len.saturating_sub(1).max(1)]
    }
}

struct ShortSightArcEntry {
    target: u32,
    distance: u8,
    arc: OnceLock<ShortSightArc>,
}

type ShortSightArcRows = Box<[OnceLock<Box<[ShortSightArcEntry]>>]>;

/// Full distance rows are valuable when one tile is compared with many
/// others, but one row per tile turns a frequency-76 globe into an all-pairs
/// table of more than six gigabytes. The byte budget keeps large worlds
/// bounded while allowing a stock frequency-21 globe's complete 39 MB table:
/// a fixed row-count cap used to stop that globe at 512 rows and force every
/// later game back through point-to-point A* after the shared cache filled.
const DISTANCE_ROW_CACHE_BYTES: usize = 64 * 1024 * 1024;
const DISTANCE_ROW_ADMISSION_HITS: u16 = 8;

/// What one thread may keep in [`RecentRows`] once the shared table is full.
/// A frequency-76 globe runs out of shared rows during map generation, and
/// those rows then stand for the start-placement candidates of a world that
/// has moved on. Only worlds that large ever reach this tier.
const RECENT_ROW_BYTES: usize = 48 * 1024 * 1024;
/// Endpoints whose recent misses are being counted.
const RECENT_ADMISSION_SLOTS: usize = 1 << 12;
/// Misses an endpoint must collect before it earns a row. A row costs about as
/// much as three or four point-to-point searches at frequency 76, so this is
/// the point at which the searches it replaces have paid for it.
const RECENT_ADMISSION_MISSES: u8 = 3;

/// Lattice points are matched between rhombi by rounding to this grid. The
/// closest two distinct tiles ever come is about `2/n` radians of arc, which
/// at the largest frequency this engine builds is still four orders of
/// magnitude above the rounding, so the match is exact in practice while
/// absorbing the last-bit differences between two ways of computing the same
/// corner.
const WELD: f64 = 1.0e6;

/// The solid a lattice is cut from.
///
/// The icosahedron is the globe: twenty faces are near enough to a ball that
/// it is drawn as one. A tetrahedron is not, and is drawn as itself.
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Solid {
    #[default]
    Icosahedron,
    Tetrahedron,
}

impl Solid {
    pub const fn id(self) -> &'static str {
        match self {
            Solid::Icosahedron => "icosahedron",
            Solid::Tetrahedron => "tetrahedron",
        }
    }

    /// Columns in the storage rectangle.
    pub const fn width_for(self, frequency: i32) -> i32 {
        match self {
            Solid::Icosahedron => 5 * frequency,
            Solid::Tetrahedron => 2 * frequency,
        }
    }

    /// Rows in the storage rectangle, including the two single-tile rows at
    /// its ends.
    pub const fn height_for(self, frequency: i32) -> i32 {
        match self {
            Solid::Icosahedron => 2 * frequency + 2,
            Solid::Tetrahedron => frequency + 2,
        }
    }

    /// Tiles on a lattice of this frequency.
    pub const fn tiles_for(self, frequency: i32) -> usize {
        match self {
            Solid::Icosahedron => (10 * frequency * frequency + 2) as usize,
            Solid::Tetrahedron => (2 * frequency * frequency + 2) as usize,
        }
    }

    /// The frequency whose lattice is nearest a number of tiles, the smaller
    /// of two equally near.
    ///
    /// A tetrahedron's is always even. The middle of an edge is then a tile,
    /// which is where a face world stands the pass and the city-state that
    /// two faces share (`mapgen::mirror_world::faces`).
    pub const fn frequency_for_tiles(self, wanted: i64) -> i32 {
        let (first, step) = match self {
            Solid::Icosahedron => (1, 1),
            Solid::Tetrahedron => (2, 2),
        };
        let mut best = first;
        let mut least = i64::MAX;
        let mut frequency = first;
        while frequency <= 512 {
            let off = (self.tiles_for(frequency) as i64 - wanted).abs();
            if off < least {
                least = off;
                best = frequency;
            }
            frequency += step;
        }
        best
    }

    /// The corners of the solid, as unit vectors.
    pub fn vertices(self) -> Vec<[f64; 3]> {
        match self {
            Solid::Icosahedron => icosahedron().to_vec(),
            Solid::Tetrahedron => tetrahedron().to_vec(),
        }
    }

    /// The faces a viewer draws flat, as outward unit normals: none for the
    /// icosahedron, which is drawn as the ball it nearly is.
    pub fn faces(self) -> Vec<[f64; 3]> {
        match self {
            Solid::Icosahedron => Vec::new(),
            // Each face is opposite a corner.
            Solid::Tetrahedron => tetrahedron()
                .iter()
                .map(|corner| [-corner[0], -corner[1], -corner[2]])
                .collect(),
        }
    }

    /// How far a face is from the centre when a corner is one unit away.
    pub fn inradius(self) -> f64 {
        match self {
            Solid::Icosahedron => 1.0,
            Solid::Tetrahedron => 1.0 / 3.0,
        }
    }
}

/// The shape of one tile, for anything that has to draw the globe.
#[derive(Clone, Debug)]
pub struct Cell {
    pub pos: Pos,
    /// Unit vector from the centre of the world to the middle of the tile.
    pub center: [f64; 3],
    /// The tile's outline, counter-clockwise seen from outside. Corner `k` is
    /// immediately before neighbour `k`, so the edge from corner `k` to
    /// corner `k + 1` faces neighbour `k`. This keeps a polygon side aligned
    /// with the direction index used by rivers, cliffs and other edge state.
    pub corners: Vec<[f64; 3]>,
}

/// Stock worlds fit a distance in one byte. Check each completed row so
/// larger worlds and even the search's unreachable sentinel stay exact.
enum CachedRow {
    Short(Box<[u8]>),
    Wide(Box<[u16]>),
}

impl CachedRow {
    fn new(row: Box<[u16]>) -> Self {
        if row.iter().any(|&d| d > u8::MAX as u16) {
            Self::Wide(row)
        } else {
            Self::Short(row.iter().map(|&d| d as u8).collect())
        }
    }

    #[inline]
    fn at(&self, index: u32) -> u16 {
        match self {
            Self::Short(row) => row[index as usize] as u16,
            Self::Wide(row) => row[index as usize],
        }
    }
}

/// One target's cached distance row; see [`Sphere::cached_row_to`].
pub struct RowTo<'a> {
    sphere: &'a Sphere,
    row: &'a CachedRow,
}

impl RowTo<'_> {
    /// [`Sphere::distance`] from `from` to the row's target, or `None` for a
    /// position off the globe (which `distance` measures on the flat grid).
    /// The rows are exact and distances symmetric, so this is the value
    /// `distance` returns from either endpoint's row or a search.
    #[inline]
    pub fn distance_from(&self, from: Pos) -> Option<i32> {
        self.sphere
            .index_of(from)
            .map(|index| i32::from(self.row.at(index)))
    }
}

/// The geometry and topology of one frequency of globe.
///
/// Adjacency is held as flat arrays rather than inside [`Cell`]: neighbour
/// lookup and distance sit under every rule in the engine, and keeping the six
/// neighbouring *positions* next to each other means answering one costs a
/// single lookup instead of a walk through six separate tiles.
pub struct Sphere {
    solid: Solid,
    frequency: i32,
    width: i32,
    height: i32,
    /// Storage position of each tile, in storage order.
    pos: Vec<Pos>,
    /// Each tile's neighbouring positions, counter-clockwise from outside.
    around: Vec<[Pos; 6]>,
    /// Each tile's neighbouring cell indices, in the same order.
    adjacent: Vec<[u32; 6]>,
    /// Five at a pentagon, three at a tetrahedron's corner, six everywhere
    /// else.
    degree: Vec<u8>,
    /// Drawing geometry, which no rule reads.
    cells: Vec<Cell>,
    /// `row * width + col` -> cell index, or `u32::MAX` where the rectangle
    /// has no tile (the empty part of the two pole rows).
    slot: Vec<u32>,
    /// Every tile within [`RING_RADIUS`] of each tile, including the tile
    /// itself, sorted by position and carrying its distance. The disk readers
    /// hand these coordinates directly to their caller, so keeping them here
    /// avoids an extra lookup for every visible or attackable tile.
    rings: Vec<Box<[(Pos, u8)]>>,
    /// The part of each ring within [`NEAR_RADIUS`], in the same order, so a
    /// filter of it to any radius up to `NEAR_RADIUS` hands out exactly what
    /// the same filter of the full ring would.
    near: Vec<Box<[(Pos, u8)]>>,
    /// The same local rings as compact `(storage index, distance)` pairs.
    /// Storage indices already follow ascending [`Pos`] order, so distance
    /// queries can binary-search integers without making disk iteration pay
    /// an index-to-position indirection.
    ring_indices: Vec<Box<[(u32, u8)]>>,
    /// How many steps each tile is from the evenly distributed tiles that are
    /// not hexagons: a tetrahedron's four corners, and of a globe's twelve
    /// pentagons one of each opposite pair, since what a tile is nearer to
    /// one it is farther from the other. By the triangle inequality no two
    /// tiles are nearer than any of these differ ([`Sphere::lower_bound`]),
    /// and on one face the largest difference is the distance.
    bearings: Vec<[u16; BEARINGS]>,
    /// Full rows retained for reused endpoints. Each row has its own lock-free
    /// read path; a single global read lock here added measurable overhead to
    /// every long-distance comparison in map generation.
    distance_rows: Vec<OnceLock<CachedRow>>,
    /// Long-distance misses observed at each endpoint. Waiting for repeated
    /// use keeps one-off candidates from consuming the bounded row cache.
    distance_hits: Vec<AtomicU16>,
    /// Number of initialized rows, capped by [`DISTANCE_ROW_CACHE_BYTES`].
    distance_row_count: AtomicUsize,
    /// The rings from past [`RING_RADIUS`] out to [`KEPT_RADIUS`] around each
    /// centre a wide walk has started from, at most [`KEPT_CENTRES`] of them.
    kept_rings: Vec<OnceLock<KeptRings>>,
    kept_ring_count: AtomicUsize,
    /// Topology-only short rays, shared by cloned games. A large globe keeps
    /// the scalar reader if its complete logical cache exceeds the budget.
    short_sight_arcs: OnceLock<Option<ShortSightArcRows>>,
}

/// Full distance rows one thread has used lately, for a globe too big for the
/// shared table to hold every row it would like.
///
/// The shared `distance_rows` table never evicts: it is read lock-free from every
/// thread, and on a stock globe it holds the whole world. On a frequency-76
/// globe it fills before the first turn, so from then on every long-distance
/// comparison ran a point-to-point search, including thousands of comparisons
/// against the same few cities and destinations. A thread-local tier can evict
/// freely because nothing else reads it.
#[derive(Default)]
struct RecentRows {
    solid: Solid,
    frequency: i32,
    capacity: usize,
    /// Endpoint to its slot in `rows`.
    index: HashMap<u32, u32>,
    /// Endpoint, its row, and whether it has been read since the clock hand
    /// last passed it.
    rows: Vec<(u32, Box<[u16]>, bool)>,
    hand: usize,
    /// Misses per endpoint, as `seen[endpoint % slots] == (endpoint + 1, misses)`.
    seen: Vec<(u32, u8)>,
}

#[derive(Default)]
struct AStarScratch {
    stamp: u32,
    seen: Vec<u32>,
    best: Vec<u16>,
    open: BinaryHeap<Reverse<(u16, Reverse<u16>, u32)>>,
}

impl AStarScratch {
    fn prepare(&mut self, len: usize) -> u32 {
        if self.seen.len() < len {
            self.seen.resize(len, 0);
            self.best.resize(len, 0);
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.fill(0);
            self.stamp = 1;
        }
        self.open.clear();
        self.stamp
    }
}

#[derive(Default)]
struct DistancesScratch {
    stamp: u32,
    wanted_stamp: Vec<u32>,
    seen_stamp: Vec<u32>,
    dist: Vec<u16>,
    frontier: Vec<u32>,
    next: Vec<u32>,
}

impl DistancesScratch {
    fn prepare(&mut self, len: usize) -> u32 {
        if self.seen_stamp.len() < len {
            self.wanted_stamp.resize(len, 0);
            self.seen_stamp.resize(len, 0);
            self.dist.resize(len, 0);
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.wanted_stamp.fill(0);
            self.seen_stamp.fill(0);
            self.stamp = 1;
        }
        self.frontier.clear();
        self.next.clear();
        self.stamp
    }
}

thread_local! {
    static RECENT_ROWS: RefCell<RecentRows> = RefCell::default();
    static WIDE_SEARCH_SCRATCH: RefCell<WideRingSearch> = RefCell::default();
    static ASTAR_SCRATCH: RefCell<AStarScratch> = RefCell::default();
    static DISTANCES_SCRATCH: RefCell<DistancesScratch> = RefCell::default();
}

impl RecentRows {
    fn distance(&mut self, sphere: &Sphere, from: u32, to: u32) -> Option<u16> {
        if self.frequency != sphere.frequency || self.solid != sphere.solid {
            let row_bytes = sphere
                .len()
                .saturating_mul(std::mem::size_of::<u16>())
                .max(1);
            *self = RecentRows {
                solid: sphere.solid,
                frequency: sphere.frequency,
                capacity: (RECENT_ROW_BYTES / row_bytes).max(1),
                seen: vec![(0, 0); RECENT_ADMISSION_SLOTS],
                ..RecentRows::default()
            };
        }
        for (key, other) in [(to, from), (from, to)] {
            if let Some(&slot) = self.index.get(&key) {
                let entry = &mut self.rows[slot as usize];
                entry.2 = true;
                return Some(entry.1[other as usize]);
            }
        }
        // Two distinct endpoints can both have earned a row; the destination
        // is the one a caller's loop usually holds still, as in `cache_source`.
        // Both are counted either way.
        let to_earned = self.miss(to);
        let from_earned = self.miss(from);
        let source = match (to_earned, from_earned) {
            (true, _) => to,
            (_, true) => from,
            _ => return None,
        };
        let row = sphere.search_all(source);
        let distance = row[if source == from { to } else { from } as usize];
        self.remember(source, row);
        Some(distance)
    }

    /// Count a miss at `endpoint`; `true` once it has earned a row. The count
    /// starts over then, so a row that is later evicted has to earn its way
    /// back rather than being rebuilt on its next miss.
    fn miss(&mut self, endpoint: u32) -> bool {
        let slot = endpoint as usize % self.seen.len();
        let mark = endpoint + 1;
        let entry = &mut self.seen[slot];
        if entry.0 != mark {
            *entry = (mark, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        let earned = entry.1 >= RECENT_ADMISSION_MISSES;
        if earned {
            entry.1 = 0;
        }
        earned
    }

    fn remember(&mut self, endpoint: u32, row: Box<[u16]>) {
        if self.rows.len() < self.capacity {
            self.index.insert(endpoint, self.rows.len() as u32);
            self.rows.push((endpoint, row, false));
            return;
        }
        // Clock: a row read since the hand last came by gets one more lap.
        while self.rows[self.hand].2 {
            self.rows[self.hand].2 = false;
            self.hand = (self.hand + 1) % self.rows.len();
        }
        let slot = self.hand;
        self.hand = (self.hand + 1) % self.rows.len();
        self.index.remove(&self.rows[slot].0);
        self.index.insert(endpoint, slot as u32);
        self.rows[slot] = (endpoint, row, false);
    }
}

/// Consecutive breadth-first rings from one globe tile.
///
/// The local table handles the common small radii. A caller that walks farther
/// outward keeps this search's frontier and visited table, instead of
/// reconstructing every inner disk for each next radius.
pub struct SphereRingSearch<'a> {
    sphere: &'a Sphere,
    from: u32,
    radius: i32,
    wide: Option<WideRingSearch>,
    done: bool,
}

#[derive(Default)]
struct WideRingSearch {
    // One bit per storage index. Reading the set bits in order walks the
    // whole visited disk in position order, even across the poles.
    seen: Vec<u64>,
    frontier: Vec<u32>,
    next: Vec<u32>,
}

impl WideRingSearch {
    fn reset(&mut self, sphere: &Sphere, from: u32) {
        let words = sphere.len().div_ceil(64);
        self.seen.clear();
        self.seen.resize(words, 0);
        self.frontier.clear();
        self.next.clear();
        for &(cell, distance) in &sphere.ring_indices[from as usize] {
            Self::mark(&mut self.seen, cell);
            if distance as i32 == RING_RADIUS {
                self.frontier.push(cell);
            }
        }
    }

    fn mark(seen: &mut [u64], index: u32) -> bool {
        let word = &mut seen[index as usize / 64];
        let bit = 1u64 << (index % 64);
        if *word & bit != 0 {
            return false;
        }
        *word |= bit;
        true
    }

    fn advance(&mut self, sphere: &Sphere) {
        self.next.clear();
        for &cell in &self.frontier {
            let at = cell as usize;
            for &neighbor in &sphere.adjacent[at][..sphere.degree[at] as usize] {
                if Self::mark(&mut self.seen, neighbor) {
                    self.next.push(neighbor);
                }
            }
        }
        std::mem::swap(&mut self.frontier, &mut self.next);
    }
}

/// Each ring past [`RING_RADIUS`] around one centre, in the order the
/// breadth-first walk reaches its tiles.
struct KeptRings {
    cells: Box<[u32]>,
    /// Where each ring ends in `cells`, the nearest ring first.
    ends: [usize; (KEPT_RADIUS - RING_RADIUS) as usize],
}

const EMPTY: u32 = u32::MAX;

impl Sphere {
    pub fn frequency(&self) -> i32 {
        self.frequency
    }

    /// The solid this lattice is cut from.
    pub fn solid(&self) -> Solid {
        self.solid
    }

    /// Columns in the storage rectangle.
    pub const fn width_for(frequency: i32) -> i32 {
        5 * frequency
    }

    /// Rows in the storage rectangle, including the two single-tile pole rows.
    pub const fn height_for(frequency: i32) -> i32 {
        2 * frequency + 2
    }

    /// Tiles on a globe of this frequency.
    pub const fn tiles_for(frequency: i32) -> usize {
        (10 * frequency * frequency + 2) as usize
    }

    #[inline]
    pub fn width(&self) -> i32 {
        self.width
    }

    #[inline]
    pub fn height(&self) -> i32 {
        self.height
    }

    #[inline]
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.pos.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    #[inline]
    pub fn index_of(&self, pos: Pos) -> Option<u32> {
        let (col, row) = hex::axial_to_offset(pos.0, pos.1);
        if col < 0 || col >= self.width || row < 0 || row >= self.height {
            return None;
        }
        let slot = *self.slot.get((row * self.width + col) as usize)?;
        (slot != EMPTY).then_some(slot)
    }

    #[inline]
    pub fn cell(&self, pos: Pos) -> Option<&Cell> {
        self.index_of(pos).map(|index| &self.cells[index as usize])
    }

    #[inline]
    pub fn contains(&self, pos: Pos) -> bool {
        self.index_of(pos).is_some()
    }

    /// Reuse exactly the original ordered geometry for the common sight and
    /// ranged-fire distances. No height, ownership, unit or visibility state
    /// is retained here. Longer rays and oversized globes remain scalar.
    pub fn short_sight_arc(
        &self,
        from: Pos,
        to: Pos,
        steps: i32,
        build: impl FnOnce() -> ShortSightArc,
    ) -> Option<&ShortSightArc> {
        if !(2..=3).contains(&steps) {
            return None;
        }
        let from_index = self.index_of(from)? as usize;
        let target = self.index_of(to)?;
        let rows = self
            .short_sight_arcs
            .get_or_init(|| self.short_sight_arc_rows(SHORT_SIGHT_ARC_BYTES))
            .as_ref()?;
        let row = rows[from_index].get_or_init(|| {
            self.ring_indices[from_index]
                .iter()
                .filter(|(_, distance)| (2..=3).contains(distance))
                .map(|&(target, distance)| ShortSightArcEntry {
                    target,
                    distance,
                    arc: OnceLock::new(),
                })
                .collect::<Vec<_>>()
                .into_boxed_slice()
        });
        let entry = &row[row
            .binary_search_by_key(&target, |entry| entry.target)
            .ok()?];
        if i32::from(entry.distance) != steps {
            return None;
        }
        Some(entry.arc.get_or_init(build))
    }

    fn short_sight_arc_rows(&self, budget: usize) -> Option<ShortSightArcRows> {
        let entries = self
            .ring_indices
            .iter()
            .flat_map(|row| row.iter())
            .filter(|(_, distance)| (2..=3).contains(distance))
            .count();
        let bytes = entries
            .saturating_mul(std::mem::size_of::<ShortSightArcEntry>())
            .saturating_add(
                self.pos
                    .len()
                    .saturating_mul(std::mem::size_of::<OnceLock<Box<[ShortSightArcEntry]>>>()),
            );
        (bytes <= budget).then(|| {
            (0..self.pos.len())
                .map(|_| OnceLock::new())
                .collect::<Vec<_>>()
                .into_boxed_slice()
        })
    }

    /// Every tile of the globe, in storage order.
    pub fn positions(&self) -> impl Iterator<Item = Pos> + '_ {
        self.pos.iter().copied()
    }

    /// Start a consecutive outward ring walk from `center`.
    pub fn outward_ring_search(&self, center: Pos) -> Option<SphereRingSearch<'_>> {
        self.index_of(center).map(|from| SphereRingSearch {
            sphere: self,
            from,
            radius: 0,
            wide: None,
            done: false,
        })
    }

    /// How many neighbours a tile has: five at the twelve pentagons, six
    /// everywhere else.
    #[inline]
    pub fn degree(&self, pos: Pos) -> usize {
        self.index_of(pos)
            .map_or(0, |index| self.degree[index as usize] as usize)
    }

    /// The twelve tiles that have five neighbours instead of six: the corners
    /// of the icosahedron the globe is subdivided from.
    ///
    /// Uber's H3 grid, which is the same construction, orients its icosahedron
    /// the way Buckminster Fuller did so that all twelve corners fall in open
    /// ocean and the pentagons never surface in the data. A generated world
    /// can do better than orient itself: the map generator is told where these
    /// twelve are and leaves them under water, so no city, district or
    /// adjacency bonus ever sits on a tile with a neighbour missing.
    ///
    /// On another solid these are its corners, whatever their shape: a
    /// tetrahedron's four, which have three neighbours each.
    pub fn pentagons(&self) -> Vec<Pos> {
        self.pos
            .iter()
            .zip(&self.degree)
            .filter(|(_, degree)| **degree != 6)
            .map(|(pos, _)| *pos)
            .collect()
    }

    /// The tile's neighbours, counter-clockwise from outside.
    #[inline]
    pub fn neighbors(&self, pos: Pos) -> hex::Neighbors {
        let mut out = hex::Neighbors::new();
        let Some(index) = self.index_of(pos) else {
            return out;
        };
        let index = index as usize;
        for neighbor in &self.around[index][..self.degree[index] as usize] {
            out.push(*neighbor);
        }
        out
    }

    /// Which of `from`'s edges faces `to`, or `None` when they do not touch.
    /// This is the index river and cliff segments are stored under, so it has
    /// to agree with [`Sphere::neighbors`].
    #[inline]
    pub fn direction_to(&self, from: Pos, to: Pos) -> Option<usize> {
        let index = self.index_of(from)? as usize;
        self.around[index][..self.degree[index] as usize]
            .iter()
            .position(|neighbor| *neighbor == to)
    }

    /// Latitude in radians, negative south of the equator.
    #[inline]
    pub fn latitude(&self, pos: Pos) -> f64 {
        self.cell(pos)
            .map_or(0.0, |cell| trig::asin(cell.center[2]))
    }

    /// Longitude in radians, zero on the prime meridian.
    #[inline]
    pub fn longitude(&self, pos: Pos) -> f64 {
        self.cell(pos)
            .map_or(0.0, |cell| trig::atan2(cell.center[1], cell.center[0]))
    }

    /// Steps along the tile graph between two tiles. Exact: within
    /// [`RING_RADIUS`] it is a table lookup, and past it the map is searched.
    #[inline]
    pub fn distance(&self, a: Pos, b: Pos) -> i32 {
        let (Some(from), Some(to)) = (self.index_of(a), self.index_of(b)) else {
            return hex::wdistance(a, b, self.width);
        };
        if from == to {
            return 0;
        }
        // Once either endpoint has a row, even a neighbor is one indexed
        // read away. Keep the short scans for cold endpoints only.
        if let Some(distance) = self.cached_distance(from, to) {
            return distance as i32;
        }
        // Adjacency is a common distance query in combat and movement gates.
        // The six-entry topology row answers it with integer comparisons and
        // avoids descending the position-sorted ring for the same result.
        if self.adjacent[from as usize][..self.degree[from as usize] as usize].contains(&to) {
            return 1;
        }
        let ring = &self.ring_indices[from as usize];
        if let Ok(at) = ring.binary_search_by_key(&to, |(index, _)| *index) {
            return ring[at].1 as i32;
        }

        self.distance_beyond_ring(from, to, u16::MAX)
    }

    fn distance_beyond_ring(&self, from: u32, to: u32, cap: u16) -> i32 {
        if let Some(source) = self.cache_source(from, to) {
            let row = self.search_all(source);
            let distance = row[if source == from { to } else { from } as usize];
            self.cache_row(source, row);
            return distance as i32;
        }
        if let Some(distance) = self.recent_distance(from, to) {
            return distance as i32;
        }

        self.search_between_capped(from, to, cap) as i32
    }

    /// Answer a long-distance miss from this thread's recent rows, building a
    /// row for an endpoint that has come back. `None` while the shared table
    /// still has room, because then the shared table is the better home.
    ///
    /// Every row is exact and a pure function of the globe, so what this keeps
    /// or drops changes how long a query takes and never what it returns.
    fn recent_distance(&self, from: u32, to: u32) -> Option<u16> {
        if self.distance_row_count.load(Ordering::Relaxed) < self.distance_row_capacity() {
            return None;
        }
        RECENT_ROWS.with(|recent| recent.borrow_mut().distance(self, from, to))
    }

    /// [`Sphere::distance`] for a caller that only needs to know how the answer
    /// compares with `cap`: the exact distance while it is at most `cap`, and
    /// `cap + 1` for anything farther, so `min` over many candidates and
    /// comparisons against `cap` read exactly as they would on the true value.
    ///
    /// Most rules ask how far something is in order to discard everything more
    /// than a few tiles away. Inside the precomputed ring that takes a binary
    /// search; past it, the landmark bound settles nearly every remaining pair
    /// without a row or a search.
    #[inline]
    pub fn distance_capped(&self, a: Pos, b: Pos, cap: i32) -> i32 {
        let beyond = cap.saturating_add(1);
        let (Some(from), Some(to)) = (self.index_of(a), self.index_of(b)) else {
            return hex::wdistance(a, b, self.width).min(beyond);
        };
        if from == to {
            return 0.min(beyond);
        }
        if let Some(distance) = self.cached_distance(from, to) {
            return (distance as i32).min(beyond);
        }
        if self.adjacent[from as usize][..self.degree[from as usize] as usize].contains(&to) {
            return 1.min(beyond);
        }
        let ring = &self.ring_indices[from as usize];
        if let Ok(at) = ring.binary_search_by_key(&to, |(index, _)| *index) {
            return (ring[at].1 as i32).min(beyond);
        }
        // Not in the ring, so farther than `RING_RADIUS`.
        if cap <= RING_RADIUS || self.lower_bound(from, to) as i32 > cap {
            return beyond;
        }
        let limit = cap.min(u16::MAX as i32) as u16;
        self.distance_beyond_ring(from, to, limit).min(beyond)
    }

    /// One exact, caller-owned distance row for algorithms that deliberately
    /// compare a known anchor with most of the world. Unlike [`Sphere::distance`]
    /// this does not consume a slot in the shared opportunistic cache; callers
    /// keep the row only for the bulk pass that asked for it.
    pub fn distance_row(&self, from: Pos) -> Box<[u16]> {
        self.index_of(from)
            .map(|index| self.search_all(index))
            .unwrap_or_default()
    }

    #[inline]
    pub fn row_distance(&self, row: &[u16], to: Pos) -> i32 {
        self.index_of(to)
            .and_then(|index| row.get(index as usize))
            .copied()
            .map_or(i32::MAX, i32::from)
    }

    /// Exact distances to a known target set. The search stops when the last
    /// target is reached, which is much cheaper than a full row when all
    /// targets occupy one small map region.
    pub fn distances_to(&self, from: Pos, targets: &[Pos]) -> Vec<i32> {
        let Some(source) = self.index_of(from) else {
            return vec![i32::MAX; targets.len()];
        };
        DISTANCES_SCRATCH.with(|cell| match cell.try_borrow_mut() {
            Ok(mut scratch) => self.distances_to_in(&mut scratch, source, targets),
            Err(_) => {
                let mut scratch = DistancesScratch::default();
                self.distances_to_in(&mut scratch, source, targets)
            }
        })
    }

    fn distances_to_in(
        &self,
        scratch: &mut DistancesScratch,
        source: u32,
        targets: &[Pos],
    ) -> Vec<i32> {
        let stamp = scratch.prepare(self.len());
        let mut remaining = 0usize;
        for target in targets {
            if let Some(index) = self.index_of(*target) {
                let idx = index as usize;
                if scratch.wanted_stamp[idx] != stamp {
                    scratch.wanted_stamp[idx] = stamp;
                    remaining += 1;
                }
            }
        }
        if remaining == 0 {
            return vec![i32::MAX; targets.len()];
        }
        let src = source as usize;
        scratch.seen_stamp[src] = stamp;
        scratch.dist[src] = 0;
        if scratch.wanted_stamp[src] == stamp {
            scratch.wanted_stamp[src] = 0;
            remaining -= 1;
        }
        if remaining > 0 {
            scratch.frontier.push(source);
            let mut step = 0u16;
            'bfs: while !scratch.frontier.is_empty() {
                step += 1;
                scratch.next.clear();
                for i in 0..scratch.frontier.len() {
                    let at = scratch.frontier[i] as usize;
                    for &neighbor in &self.adjacent[at][..self.degree[at] as usize] {
                        let n = neighbor as usize;
                        if scratch.seen_stamp[n] != stamp {
                            scratch.seen_stamp[n] = stamp;
                            scratch.dist[n] = step;
                            if scratch.wanted_stamp[n] == stamp {
                                scratch.wanted_stamp[n] = 0;
                                remaining -= 1;
                                if remaining == 0 {
                                    break 'bfs;
                                }
                            }
                            scratch.next.push(neighbor);
                        }
                    }
                }
                std::mem::swap(&mut scratch.frontier, &mut scratch.next);
            }
        }
        targets
            .iter()
            .map(|target| {
                self.index_of(*target)
                    .map(|index| {
                        let idx = index as usize;
                        if scratch.seen_stamp[idx] == stamp {
                            i32::from(scratch.dist[idx])
                        } else {
                            i32::from(u16::MAX)
                        }
                    })
                    .unwrap_or(i32::MAX)
            })
            .collect()
    }

    /// The middle of a tile, as a unit vector.
    #[inline]
    pub fn center(&self, pos: Pos) -> Option<[f64; 3]> {
        self.cell(pos).map(|cell| cell.center)
    }

    /// A tile's outline, counter-clockwise seen from outside the globe.
    #[inline]
    pub fn corners(&self, pos: Pos) -> &[[f64; 3]] {
        self.cell(pos).map_or(&[], |cell| &cell.corners)
    }

    /// The ring of `from` that holds every tile within `radius`, which must
    /// be at most [`RING_RADIUS`]: the near ring when that is enough.
    fn ring_within(&self, from: u32, radius: i32) -> &[(Pos, u8)] {
        if radius <= NEAR_RADIUS {
            &self.near[from as usize]
        } else {
            &self.rings[from as usize]
        }
    }

    /// Every tile within `radius` steps, including the centre.
    pub fn disk(&self, center: Pos, radius: i32) -> Vec<Pos> {
        let Some(from) = self.index_of(center) else {
            return Vec::new();
        };
        if radius <= 0 {
            return vec![center];
        }
        if radius <= RING_RADIUS {
            let ring = self.ring_within(from, radius);
            // At either table's outer edge every entry belongs. Keep the
            // exact iterator length so collect can allocate the result once.
            if radius == NEAR_RADIUS || radius == RING_RADIUS {
                return ring.iter().map(|&(pos, _)| pos).collect();
            }
            // A filter hides the length. Reserve the centre and the 6k
            // tiles of each flat hex ring k, capped at the table we read.
            // Corners can leave room unused. Membership and map order still
            // come entirely from the stored distances and positions.
            let r = radius as usize;
            let mut out = Vec::with_capacity(ring.len().min(1 + 3 * r * (r + 1)));
            for &(pos, distance) in ring {
                if distance as i32 <= radius {
                    out.push(pos);
                }
            }
            return out;
        }
        self.wide_disk(from, radius)
    }

    fn wide_disk(&self, from: u32, radius: i32) -> Vec<Pos> {
        // Start at the outside of the precomputed rings. The visited bits
        // already give every tile in the disk in storage order, so there
        // is no need to sort the breadth-first walk.
        self.with_wide_ring_search(from, |wide| {
            let mut count = self.ring_indices[from as usize].len();
            for _ in RING_RADIUS..radius {
                if wide.frontier.is_empty() {
                    break;
                }
                wide.advance(self);
                count += wide.frontier.len();
            }
            let mut out = Vec::with_capacity(count);
            for (word, &bits_ref) in wide.seen.iter().enumerate() {
                let mut bits = bits_ref;
                while bits != 0 {
                    out.push(self.pos[word * 64 + bits.trailing_zeros() as usize]);
                    bits &= bits - 1;
                }
            }
            debug_assert_eq!(out.len(), count);
            out
        })
    }

    /// Visit every tile within `radius` steps without allocating the result.
    ///
    /// The owned [`Sphere::disk`] form is still the right API for callers that
    /// retain or sort the answer. Hot rule queries usually consume each tile
    /// immediately, though, and allocating a short-lived vector for every
    /// firing origin was pure transport cost.
    pub fn for_each_disk(&self, center: Pos, radius: i32, mut visit: impl FnMut(Pos)) {
        self.for_each_disk_with_distance(center, radius, |pos, _| visit(pos));
    }

    /// Test the cached disk first. Beyond it, a membership test can take
    /// each additional ring in discovery order and stop at the first hit.
    /// As in [`Self::disk`], every cell belongs to at most one ring.
    pub fn disk_any(&self, center: Pos, radius: i32, mut wanted: impl FnMut(Pos) -> bool) -> bool {
        let Some(from) = self.index_of(center) else {
            return false;
        };
        if radius <= 0 {
            return wanted(center);
        }
        for &(pos, distance) in self.ring_within(from, radius.min(RING_RADIUS)) {
            if distance as i32 <= radius && wanted(pos) {
                return true;
            }
        }
        if radius <= RING_RADIUS {
            return false;
        }
        self.with_wide_ring_search(from, |wide| {
            for _ in RING_RADIUS..radius {
                if wide.frontier.is_empty() {
                    break;
                }
                wide.advance(self);
                if wide
                    .frontier
                    .iter()
                    .any(|&cell| wanted(self.pos[cell as usize]))
                {
                    return true;
                }
            }
            false
        })
    }

    /// [`Sphere::for_each_disk`], also handing each tile's exact distance from
    /// the centre — from the ring table out to `RING_RADIUS`, and from the
    /// ring-by-ring frontier expansion beyond it. The distances are the same
    /// exact distances [`Sphere::distance`] answers, so a caller can use them
    /// instead of asking again.
    pub fn for_each_disk_with_distance(
        &self,
        center: Pos,
        radius: i32,
        mut visit: impl FnMut(Pos, Option<i32>),
    ) {
        let Some(from) = self.index_of(center) else {
            return;
        };
        if radius <= 0 {
            visit(center, Some(0));
            return;
        }
        if radius <= RING_RADIUS {
            for &(pos, distance) in self.ring_within(from, radius) {
                if distance as i32 <= radius {
                    visit(pos, Some(distance as i32));
                }
            }
            return;
        }
        for &(pos, distance) in &self.rings[from as usize] {
            visit(pos, Some(distance as i32));
        }
        if radius <= KEPT_RADIUS {
            if let Some(kept) = self.kept_rings(from) {
                let mut start = 0;
                for (step, &end) in (RING_RADIUS + 1..=radius).zip(&kept.ends) {
                    for &cell in &kept.cells[start..end] {
                        visit(self.pos[cell as usize], Some(step));
                    }
                    start = end;
                }
                return;
            }
        }
        self.with_wide_ring_search(from, |wide| {
            for step in (RING_RADIUS + 1)..=radius {
                if wide.frontier.is_empty() {
                    break;
                }
                wide.advance(self);
                for &cell in &wide.frontier {
                    visit(self.pos[cell as usize], Some(step));
                }
            }
        });
    }

    /// Every tile exactly `radius` steps away.
    ///
    /// Within the cached ring radius this is a filter over a table the globe
    /// already holds. Beyond that radius, retain only the breadth-first
    /// frontier: materializing the whole disk makes an outward ring walk pay
    /// for every inner tile again at every radius.
    pub fn ring(&self, center: Pos, radius: i32) -> Vec<Pos> {
        let Some(from) = self.index_of(center) else {
            return Vec::new();
        };
        if radius <= 0 {
            return vec![center];
        }
        if radius <= RING_RADIUS {
            return self
                .ring_within(from, radius)
                .iter()
                .filter(|(_, distance)| *distance as i32 == radius)
                .map(|(pos, _)| *pos)
                .collect();
        }
        let mut out = self.with_wide_ring_search(from, |wide| {
            for _ in RING_RADIUS..radius {
                if wide.frontier.is_empty() {
                    return Vec::new();
                }
                wide.advance(self);
            }
            wide.frontier
                .iter()
                .map(|&cell| self.pos[cell as usize])
                .collect::<Vec<_>>()
        });
        out.sort_unstable();
        out
    }

    #[inline]
    /// The shared table's exact row from `to`, when it already holds one.
    /// A search toward a fixed target measures every tile it queues against
    /// that target; with the row in hand each measure is one read, where
    /// [`Self::distance`] looked the target up again every time. Reading a
    /// row changes nothing in the table: no hit is counted, no row is made.
    pub fn cached_row_to(&self, to: Pos) -> Option<RowTo<'_>> {
        let target = self.index_of(to)?;
        let row = self.distance_rows[target as usize].get()?;
        Some(RowTo { sphere: self, row })
    }

    fn cached_distance(&self, from: u32, to: u32) -> Option<u16> {
        self.distance_rows[from as usize]
            .get()
            .map(|row| row.at(to))
            .or_else(|| {
                self.distance_rows[to as usize]
                    .get()
                    .map(|row| row.at(from))
            })
    }

    fn cache_source(&self, from: u32, to: u32) -> Option<u32> {
        if self.distance_row_count.load(Ordering::Relaxed) >= self.distance_row_capacity() {
            return None;
        }
        let observe = |index: u32| {
            self.distance_hits[index as usize]
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |hits| {
                    (hits != u16::MAX).then_some(hits.saturating_add(1))
                })
                .unwrap_or(u16::MAX)
                .saturating_add(1)
        };
        let from_hits = observe(from);
        let to_hits = observe(to);
        // Prefer the more frequently reused side. Choosing `to` on a tie also
        // matches the common candidate-to-anchor loops in map generation.
        let endpoints = if to_hits >= from_hits {
            [(to, to_hits), (from, from_hits)]
        } else {
            [(from, from_hits), (to, to_hits)]
        };
        endpoints.into_iter().find_map(|(source, hits)| {
            (hits >= DISTANCE_ROW_ADMISSION_HITS
                && self.distance_rows[source as usize].get().is_none())
            .then_some(source)
        })
    }

    fn cache_row(&self, source: u32, row: Box<[u16]>) {
        if self.distance_rows[source as usize].get().is_some() {
            return;
        }
        let reserved =
            self.distance_row_count
                .try_update(Ordering::AcqRel, Ordering::Relaxed, |count| {
                    (count < self.distance_row_capacity()).then_some(count + 1)
                });
        if reserved.is_err() {
            return;
        }
        if self.distance_rows[source as usize]
            .set(CachedRow::new(row))
            .is_err()
        {
            self.distance_row_count.fetch_sub(1, Ordering::AcqRel);
        }
    }

    fn distance_row_capacity(&self) -> usize {
        // Reserve for wide rows even when most compact. Keep the same
        // admission limit and let the savings reduce the working set.
        let row_bytes = self.len().saturating_mul(std::mem::size_of::<u16>()).max(1);
        (DISTANCE_ROW_CACHE_BYTES / row_bytes).clamp(1, self.len())
    }

    /// Exact distances from one tile to the whole globe. Rows use two bytes:
    /// the public constructor accepts frequencies up to 128, whose diameter is
    /// wider than an eight-bit distance even though the stock sizes stop at 76.
    fn search_all(&self, from: u32) -> Box<[u16]> {
        let mut distance = vec![u16::MAX; self.len()];
        distance[from as usize] = 0;
        let mut frontier = vec![from];
        let mut next = Vec::new();
        let mut step = 0u16;
        while !frontier.is_empty() {
            step += 1;
            for cell in frontier.drain(..) {
                let cell = cell as usize;
                for neighbor in &self.adjacent[cell][..self.degree[cell] as usize] {
                    if distance[*neighbor as usize] == u16::MAX {
                        distance[*neighbor as usize] = step;
                        next.push(*neighbor);
                    }
                }
            }
            std::mem::swap(&mut frontier, &mut next);
        }
        distance.into_boxed_slice()
    }

    /// Exact point-to-point distance without materializing an all-world row.
    /// Landmark differences are lower bounds by the triangle inequality, so A*
    /// visits only tiles that can still lie on a shortest path, and stops as
    /// soon as every remaining estimate exceeds `cap`.
    #[cfg(test)]
    fn search_between(&self, from: u32, to: u32) -> u16 {
        self.search_between_capped(from, to, u16::MAX)
    }

    fn search_between_capped(&self, from: u32, to: u32, cap: u16) -> u16 {
        ASTAR_SCRATCH.with(|cell| match cell.try_borrow_mut() {
            Ok(mut scratch) => self.search_between_in(&mut scratch, from, to, cap),
            Err(_) => {
                let mut scratch = AStarScratch::default();
                self.search_between_in(&mut scratch, from, to, cap)
            }
        })
    }

    fn search_between_in(&self, scratch: &mut AStarScratch, from: u32, to: u32, cap: u16) -> u16 {
        let start_lb = self.lower_bound(from, to);
        if start_lb > cap {
            return cap.saturating_add(1);
        }
        let stamp = scratch.prepare(self.len());
        scratch.seen[from as usize] = stamp;
        scratch.best[from as usize] = 0;
        // Equal estimates pop the tile furthest along first. Every member of
        // a hex grid's diamond of equally short routes ties, so taking the
        // shallowest first expanded the whole diamond before reaching `to`.
        scratch.open.push(Reverse((start_lb, Reverse(0u16), from)));
        while let Some(Reverse((estimate, Reverse(distance), cell))) = scratch.open.pop() {
            if estimate > cap {
                return cap.saturating_add(1);
            }
            if cell == to {
                return distance;
            }
            let at = cell as usize;
            if scratch.best[at] != distance {
                continue;
            }
            let next_distance = distance + 1;
            for &neighbor in &self.adjacent[at][..self.degree[at] as usize] {
                let idx = neighbor as usize;
                if scratch.seen[idx] == stamp && next_distance >= scratch.best[idx] {
                    continue;
                }
                let next_estimate = next_distance.saturating_add(self.lower_bound(neighbor, to));
                if next_estimate > cap {
                    continue;
                }
                scratch.seen[idx] = stamp;
                scratch.best[idx] = next_distance;
                scratch
                    .open
                    .push(Reverse((next_estimate, Reverse(next_distance), neighbor)));
            }
        }
        cap.saturating_add(1)
    }

    fn lower_bound(&self, from: u32, to: u32) -> u16 {
        least_steps(&self.bearings[from as usize], &self.bearings[to as usize])
    }

    /// Of `among`, the tile whose distances to `sample`, each times its
    /// weight, add up to the least; the first in position order of equals.
    ///
    /// Bearings alone put a floor under every tile's sum, and nearly always
    /// it is the sum. So the tile with the lowest floor is measured with one
    /// search, and the next only while its floor is still below the best
    /// sum found. Weights must not be negative, or a floor is not a floor.
    pub fn nearest_to_all(&self, sample: &[(Pos, i64)], among: &[Pos]) -> Option<Pos> {
        debug_assert!(sample.iter().all(|(_, weight)| *weight >= 0));
        let bearings = |pos: Pos| self.index_of(pos).map(|at| &self.bearings[at as usize]);
        let seen_from: Vec<(&[u16; BEARINGS], i64)> = sample
            .iter()
            .filter_map(|(pos, weight)| Some((bearings(*pos)?, *weight)))
            .collect();
        let mut floors: Vec<(i64, Pos)> = among
            .iter()
            .filter_map(|pos| {
                let here = bearings(*pos)?;
                let floor = seen_from
                    .iter()
                    .map(|(there, weight)| i64::from(least_steps(here, there)) * weight)
                    .sum();
                Some((floor, *pos))
            })
            .collect();
        let sample_tiles: Vec<Pos> = sample.iter().map(|(pos, _)| *pos).collect();
        let mut best: Option<(i64, Pos)> = None;
        while let Some(at) = (0..floors.len()).min_by_key(|at| floors[*at]) {
            let (floor, pos) = floors.swap_remove(at);
            if best.is_some_and(|best| best <= (floor, pos)) {
                break;
            }
            let sum = self
                .distances_to(pos, &sample_tiles)
                .into_iter()
                .zip(sample)
                .map(|(steps, (_, weight))| i64::from(steps) * weight)
                .sum();
            best = Some(best.map_or((sum, pos), |best| best.min((sum, pos))));
        }
        best.map(|(_, pos)| pos)
    }

    #[cfg(test)]
    fn search_disk(&self, from: u32, radius: i32) -> Vec<Pos> {
        let radius = radius.clamp(0, u16::MAX as i32) as u16;
        let mut distance = vec![u16::MAX; self.len()];
        distance[from as usize] = 0;
        let mut queue = std::collections::VecDeque::from([from]);
        let mut out = Vec::new();
        while let Some(cell) = queue.pop_front() {
            let step = distance[cell as usize];
            out.push(self.pos[cell as usize]);
            if step >= radius {
                continue;
            }
            let at = cell as usize;
            for neighbor in &self.adjacent[at][..self.degree[at] as usize] {
                if distance[*neighbor as usize] == u16::MAX {
                    distance[*neighbor as usize] = step + 1;
                    queue.push_back(*neighbor);
                }
            }
        }
        out
    }

    fn with_wide_ring_search<R>(&self, from: u32, f: impl FnOnce(&mut WideRingSearch) -> R) -> R {
        WIDE_SEARCH_SCRATCH.with(|cell| match cell.try_borrow_mut() {
            Ok(mut wide) => {
                wide.reset(self, from);
                f(&mut wide)
            }
            Err(_) => {
                let mut wide = self.wide_ring_search(from);
                f(&mut wide)
            }
        })
    }

    /// The rings kept for `from`, walked now if this is the first time they
    /// are asked for. `None` once [`KEPT_CENTRES`] others are held.
    fn kept_rings(&self, from: u32) -> Option<&KeptRings> {
        let slot = &self.kept_rings[from as usize];
        if let Some(kept) = slot.get() {
            return Some(kept);
        }
        self.kept_ring_count
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                (count < KEPT_CENTRES).then_some(count + 1)
            })
            .ok()?;
        Some(slot.get_or_init(|| {
            self.with_wide_ring_search(from, |wide| {
                let mut cells = Vec::with_capacity(342);
                let ends = std::array::from_fn(|_| {
                    wide.advance(self);
                    cells.extend_from_slice(&wide.frontier);
                    cells.len()
                });
                KeptRings {
                    cells: cells.into_boxed_slice(),
                    ends,
                }
            })
        }))
    }

    fn wide_ring_search(&self, from: u32) -> WideRingSearch {
        let mut seen = vec![0; self.len().div_ceil(64)];
        let mut frontier = Vec::with_capacity(6 * RING_RADIUS as usize);
        for &(cell, distance) in &self.ring_indices[from as usize] {
            WideRingSearch::mark(&mut seen, cell);
            if distance as i32 == RING_RADIUS {
                frontier.push(cell);
            }
        }
        WideRingSearch {
            seen,
            frontier,
            next: Vec::with_capacity(6 * (RING_RADIUS as usize + 1)),
        }
    }
}

impl SphereRingSearch<'_> {
    /// Visit each tile at the next radius once, in unspecified order. Return
    /// the number visited, including any rejected by the caller. The ordered
    /// single-radius query remains [`Sphere::ring`].
    pub fn visit_next_ring(&mut self, mut visit: impl FnMut(Pos)) -> usize {
        if self.done {
            return 0;
        }
        self.radius += 1;
        if self.radius <= RING_RADIUS {
            let mut count = 0;
            for &(pos, distance) in self.sphere.ring_within(self.from, self.radius) {
                if i32::from(distance) == self.radius {
                    visit(pos);
                    count += 1;
                }
            }
            return count;
        }
        let wide = self
            .wide
            .get_or_insert_with(|| self.sphere.wide_ring_search(self.from));
        wide.advance(self.sphere);
        self.done = wide.frontier.is_empty();
        for &cell in &wide.frontier {
            visit(self.sphere.pos[cell as usize]);
        }
        wide.frontier.len()
    }
}

/// The icosahedron this globe is subdivided from: a pole, a ring of five
/// vertices in the northern hemisphere, a ring of five offset by 36° in the
/// southern, and the opposite pole.
fn icosahedron() -> [[f64; 3]; 12] {
    let mut out = [[0.0; 3]; 12];
    out[0] = [0.0, 0.0, 1.0];
    let ring = trig::atan(0.5);
    for k in 0..5 {
        let upper = (72.0 * k as f64).to_radians();
        out[1 + k] = [
            trig::cos(ring) * trig::cos(upper),
            trig::cos(ring) * trig::sin(upper),
            trig::sin(ring),
        ];
        let lower = (72.0 * k as f64 + 36.0).to_radians();
        out[6 + k] = [
            trig::cos(ring) * trig::cos(lower),
            trig::cos(ring) * trig::sin(lower),
            -trig::sin(ring),
        ];
    }
    out[11] = [0.0, 0.0, -1.0];
    out
}

const NORTH: usize = 0;
const SOUTH: usize = 11;

fn upper(k: usize) -> usize {
    1 + k % 5
}

fn lower(k: usize) -> usize {
    6 + k % 5
}

/// The ten rhombi, as `(A, B, C, D)` corners.
///
/// `A` sits at local `(0, 0)`, `B` at `(n, 0)`, `C` at `(0, n)` and `D` at
/// `(n, n)`; `B`–`C` is the diagonal the two icosahedron faces share. Each
/// rhombus owns the half-open block `u ∈ [1, n]`, `v ∈ [0, n)`, which is its
/// `B` corner, the two icosahedron edges that meet there, and its interior.
/// Taken together the ten claims cover every corner but the two poles, and
/// every edge exactly once.
fn rhombi() -> [[usize; 4]; 10] {
    let mut out = [[0; 4]; 10];
    for c in 0..5 {
        out[c] = [lower(c), upper(c), upper(c + 1), NORTH];
        out[5 + c] = [upper(c + 1), lower(c), lower(c + 1), SOUTH];
    }
    out
}

/// The four corners of a tetrahedron: every other corner of a cube.
///
/// The first is above the equator and the last below it, which is all the
/// storage rectangle asks (they take its two end rows). The two poles are the
/// middles of the edge joining the first two corners and of the edge joining
/// the last two.
fn tetrahedron() -> [[f64; 3]; 4] {
    let s = 1.0 / 3f64.sqrt();
    [[s, s, s], [-s, -s, s], [-s, s, -s], [s, -s, -s]]
}

/// What a lattice is built from: the solid's corners, its faces paired into
/// rhombi, and the block of the storage rectangle each rhombus owns.
struct Frame {
    corners: Vec<[f64; 3]>,
    /// `(A, B, C, D)` as [`rhombi`] describes them.
    rhombi: Vec<[usize; 4]>,
    /// For each rhombus the column and row its block starts at, and the first
    /// `u` it owns: the block is `u ∈ [first, first + n)`, `v ∈ [0, n)`.
    blocks: Vec<(i32, i32, i32)>,
}

impl Frame {
    fn of(solid: Solid, n: i32) -> Frame {
        match solid {
            Solid::Icosahedron => Frame {
                corners: icosahedron().to_vec(),
                rhombi: rhombi().to_vec(),
                blocks: (0..10)
                    .map(|index| ((index % 5) * n, 1 + (index / 5) * n, 1))
                    .collect(),
            },
            // Two rhombi side by side. The first owns its `B` corner and the
            // three edges that meet there, as a globe's do. The second owns
            // what is left of the solid's edges, the three round the face
            // opposite that corner, and its own `A`; its `B` and `C` are the
            // two corners nobody owns, which take the end rows.
            Solid::Tetrahedron => Frame {
                corners: tetrahedron().to_vec(),
                rhombi: vec![[0, 1, 2, 3], [2, 0, 3, 1]],
                blocks: vec![(0, 1, 1), (n, 1, 0)],
            },
        }
    }
}

fn normalize(p: [f64; 3]) -> [f64; 3] {
    let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    [p[0] / length, p[1] / length, p[2] / length]
}

fn blend(weights: [f64; 3], points: [[f64; 3]; 3]) -> [f64; 3] {
    normalize([
        weights[0] * points[0][0] + weights[1] * points[1][0] + weights[2] * points[2][0],
        weights[0] * points[0][1] + weights[1] * points[1][1] + weights[2] * points[2][1],
        weights[0] * points[0][2] + weights[1] * points[1][2] + weights[2] * points[2][2],
    ])
}

/// Where local coordinate `(u, v)` of a rhombus lands on the globe. Below the
/// shared diagonal the point is barycentric in face `A B C`, above it in face
/// `B C D`; the two agree along the diagonal itself.
fn rhombus_point(corners: &[[f64; 3]], rhombus: [usize; 4], n: i32, u: i32, v: i32) -> [f64; 3] {
    let [a, b, c, d] = rhombus.map(|index| corners[index]);
    let (n, u, v) = (n as f64, u as f64, v as f64);
    if u + v <= n {
        blend([n - u - v, u, v], [a, b, c])
    } else {
        blend([n - v, n - u, u + v - n], [b, c, d])
    }
}

/// Where local coordinate `(u, v)` of a rhombus lands on a solid with flat
/// faces: the direction its tile is given, and the point of the face itself.
///
/// The point is the plain barycentric one, so on the solid the tiles of a
/// face are regular hexagons, and a viewer draws them from it. The direction
/// is not the direction of that point. A tetrahedron's face is three times
/// nearer the centre at its middle than at its corners, so pushing a face
/// straight out to the sphere spreads the middle tiles wide and packs the
/// corner ones together, twenty-seven to one by area, and everything that
/// measures the world by angle (climate, the fractal fields a map is rolled
/// from, lines of sight) would see a different grain in different parts of
/// one face. Weighting each corner by the sine of its share of the angle
/// between two corners instead is the three-cornered form of a great-circle
/// blend: along an edge it is exactly even, and across a face it is within
/// about two to one.
fn flat_rhombus_point(
    corners: &[[f64; 3]],
    rhombus: [usize; 4],
    n: i32,
    u: i32,
    v: i32,
) -> ([f64; 3], [f64; 3]) {
    let [a, b, c, d] = rhombus.map(|index| corners[index]);
    let (n, u, v) = (n as f64, u as f64, v as f64);
    let (weights, points) = if u + v <= n {
        ([n - u - v, u, v], [a, b, c])
    } else {
        ([n - v, n - u, u + v - n], [b, c, d])
    };
    let between = trig::acos(a[0] * b[0] + a[1] * b[1] + a[2] * b[2]);
    let mut flat = [0.0; 3];
    let mut round = [0.0; 3];
    for (weight, point) in weights.iter().zip(points) {
        let share = weight / n;
        let pull = trig::sin(share * between);
        for axis in 0..3 {
            flat[axis] += share * point[axis];
            round[axis] += pull * point[axis];
        }
    }
    (normalize(round), flat)
}

/// Matches lattice points that two rhombi both compute, so a shared edge is
/// one tile rather than two.
///
/// A point is looked for in its own bucket and the 26 around it, so a globe
/// asks this map 27 questions for each lattice point it lays down on an edge
/// (`build_solid` keeps the others away from it). It is only ever asked and
/// added to, never walked, so which hash spreads its keys cannot change which
/// tile a point is.
struct Weld {
    buckets: FastMap<(i64, i64, i64), u32>,
}

impl Weld {
    fn new() -> Weld {
        Weld {
            buckets: FastMap::default(),
        }
    }

    fn intern(&mut self, point: [f64; 3], next: u32) -> u32 {
        let key = |p: [f64; 3]| {
            (
                (p[0] * WELD).round() as i64,
                (p[1] * WELD).round() as i64,
                (p[2] * WELD).round() as i64,
            )
        };
        let (x, y, z) = key(point);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(found) = self.buckets.get(&(x + dx, y + dy, z + dz)) {
                        return *found;
                    }
                }
            }
        }
        self.buckets.insert((x, y, z), next);
        next
    }
}

/// A globe built fresh, outside the shared cache, for tests that fill and
/// measure a lattice's own caches.
#[cfg(test)]
fn build(frequency: i32) -> Sphere {
    build_solid(Solid::Icosahedron, frequency)
}

/// How many corners a tile's [`Sphere::bearings`] are taken from.
const BEARINGS: usize = 6;

/// The least two tiles with these bearings can be apart.
fn least_steps(a: &[u16; BEARINGS], b: &[u16; BEARINGS]) -> u16 {
    let mut least = 0;
    for (a, b) in a.iter().zip(b) {
        least = least.max(a.abs_diff(*b));
    }
    least
}

fn build_solid(solid: Solid, frequency: i32) -> Sphere {
    assert!(frequency >= 1, "a globe needs at least one subdivision");
    let n = frequency;
    let Frame {
        corners,
        rhombi,
        blocks,
    } = Frame::of(solid, n);
    let width = solid.width_for(n);
    let height = solid.height_for(n);

    // Every lattice point of every rhombus, welded so that shared edges and
    // corners are one tile. `lattice[r][u][v]` is the tile at that local
    // coordinate; the same tile appears in more than one rhombus.
    let mut weld = Weld::new();
    let mut points: Vec<[f64; 3]> = Vec::with_capacity(solid.tiles_for(n));
    // Where each tile stands on the solid itself, when the solid is drawn
    // with flat faces: empty for a globe.
    let mut flats: Vec<[f64; 3]> = Vec::new();
    let mut lattice = vec![vec![vec![0u32; (n + 1) as usize]; (n + 1) as usize]; rhombi.len()];
    for (index, rhombus) in rhombi.iter().enumerate() {
        for u in 0..=n {
            for v in 0..=n {
                let (point, flat) = match solid {
                    Solid::Icosahedron => (rhombus_point(&corners, *rhombus, n, u, v), None),
                    Solid::Tetrahedron => {
                        let (point, flat) = flat_rhombus_point(&corners, *rhombus, n, u, v);
                        (point, Some(flat))
                    }
                };
                // Two rhombi meet along their edges and nowhere else: a point
                // inside one is a tile of its own, and nobody asks for it.
                let next = points.len() as u32;
                let id = if u % n == 0 || v % n == 0 {
                    weld.intern(point, next)
                } else {
                    next
                };
                if id as usize == points.len() {
                    points.push(point);
                    flats.extend(flat);
                }
                lattice[index][u as usize][v as usize] = id;
            }
        }
    }
    debug_assert_eq!(points.len(), solid.tiles_for(n));

    // Each rhombus owns u ∈ [1, n], v ∈ [0, n): its own quarter of the globe,
    // written into the rectangle as an n-wide, n-tall block. (A tetrahedron's
    // second rhombus owns u ∈ [0, n) instead: `Frame::of`.)
    let mut position = vec![None; points.len()];
    for (block, (first_col, first_row, first)) in lattice.iter().zip(blocks) {
        for u in first..first + n {
            for v in 0..n {
                let id = block[u as usize][v as usize] as usize;
                debug_assert!(position[id].is_none(), "two rhombi claimed one tile");
                let col = first_col + (u - first);
                let row = first_row + v;
                position[id] = Some(hex::offset_to_axial(col, row));
            }
        }
    }
    // What is left over is the pair of poles, which get the spare row at each
    // end of the rectangle. (On a tetrahedron, the two corners no rhombus
    // owns.)
    for (id, slot) in position.iter_mut().enumerate() {
        if slot.is_none() {
            let row = if points[id][2] > 0.0 { 0 } else { height - 1 };
            *slot = Some(hex::offset_to_axial(0, row));
        }
    }

    // Adjacency comes from the lattice: inside a rhombus the six axial
    // directions are neighbours, and because the rhombi are welded together the
    // same walk crosses their seams.
    let mut adjacency: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    for block in &lattice {
        for u in 0..=n {
            for v in 0..=n {
                let id = block[u as usize][v as usize];
                for (du, dv) in hex::DIRS {
                    let (nu, nv) = (u + du, v + dv);
                    if nu < 0 || nu > n || nv < 0 || nv > n {
                        continue;
                    }
                    let other = block[nu as usize][nv as usize];
                    if other != id && !adjacency[id as usize].contains(&other) {
                        adjacency[id as usize].push(other);
                    }
                }
            }
        }
    }

    // Storage order follows the rectangle, so the map iterates in the same
    // order it always has.
    let mut order: Vec<u32> = (0..points.len() as u32).collect();
    order.sort_by_key_shared(|id| position[*id as usize].unwrap());
    let mut rank = vec![0u32; points.len()];
    for (index, id) in order.iter().enumerate() {
        rank[*id as usize] = index as u32;
    }

    let mut pos: Vec<Pos> = Vec::with_capacity(points.len());
    let mut around: Vec<[Pos; 6]> = Vec::with_capacity(points.len());
    let mut adjacent: Vec<[u32; 6]> = Vec::with_capacity(points.len());
    let mut degree: Vec<u8> = Vec::with_capacity(points.len());
    let mut cells: Vec<Cell> = Vec::with_capacity(points.len());
    for id in &order {
        let id = *id as usize;
        let center = points[id];
        // Counter-clockwise seen from outside, so the outline is wound
        // consistently everywhere and an edge index means the same thing on
        // both tiles that share it.
        let east = if center[2].abs() > 0.999_999 {
            [1.0, 0.0, 0.0]
        } else {
            normalize([-center[1], center[0], 0.0])
        };
        let north = [
            center[1] * east[2] - center[2] * east[1],
            center[2] * east[0] - center[0] * east[2],
            center[0] * east[1] - center[1] * east[0],
        ];
        let mut sorted: Vec<(f64, u32)> = adjacency[id]
            .iter()
            .map(|other| {
                let point = points[*other as usize];
                let delta = [
                    point[0] - center[0],
                    point[1] - center[1],
                    point[2] - center[2],
                ];
                let x = delta[0] * east[0] + delta[1] * east[1] + delta[2] * east[2];
                let y = delta[0] * north[0] + delta[1] * north[1] + delta[2] * north[2];
                (trig::atan2(y, x), rank[*other as usize])
            })
            .collect();
        sorted.sort_by_shared(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut neighbors = [0u32; 6];
        let mut positions = [(0, 0); 6];
        for (at, (_, cell)) in sorted.iter().enumerate() {
            neighbors[at] = *cell;
            positions[at] = position[order[*cell as usize] as usize].unwrap();
        }
        pos.push(position[id].unwrap());
        around.push(positions);
        adjacent.push(neighbors);
        degree.push(sorted.len() as u8);
        cells.push(Cell {
            pos: position[id].unwrap(),
            center,
            corners: Vec::new(),
        });
    }

    // A corner of the tiling is where three tiles meet, which on a geodesic
    // grid is the middle of the lattice triangle they form.
    for index in 0..cells.len() {
        let center = cells[index].center;
        let sides = degree[index] as usize;
        let mut corners = Vec::with_capacity(sides);
        for at in 0..sides {
            let before = (at + sides - 1) % sides;
            let (before, at) = (
                adjacent[index][before] as usize,
                adjacent[index][at] as usize,
            );
            // On a solid with flat faces the three tiles are a triangle of
            // one face, and the corner is the direction of its middle there,
            // which is what makes the tiles regular when they are laid back
            // on the face.
            let (center, a, b) = if flats.is_empty() {
                (center, cells[before].center, cells[at].center)
            } else {
                (
                    flats[order[index] as usize],
                    flats[order[before] as usize],
                    flats[order[at] as usize],
                )
            };
            corners.push(normalize([
                center[0] + a[0] + b[0],
                center[1] + a[1] + b[1],
                center[2] + a[2] + b[2],
            ]));
        }
        cells[index].corners = corners;
    }

    let mut slot = vec![EMPTY; (width * height) as usize];
    for (index, cell) in cells.iter().enumerate() {
        let (col, row) = hex::axial_to_offset(cell.pos.0, cell.pos.1);
        slot[(row * width + col) as usize] = index as u32;
    }

    let mut sphere = Sphere {
        solid,
        frequency: n,
        width,
        height,
        bearings: Vec::new(),
        distance_rows: (0..pos.len()).map(|_| OnceLock::new()).collect(),
        distance_hits: (0..pos.len()).map(|_| AtomicU16::new(0)).collect(),
        distance_row_count: AtomicUsize::new(0),
        kept_rings: (0..pos.len()).map(|_| OnceLock::new()).collect(),
        kept_ring_count: AtomicUsize::new(0),
        short_sight_arcs: OnceLock::new(),
        pos,
        around,
        adjacent,
        degree,
        cells,
        slot,
        rings: Vec::new(),
        near: Vec::new(),
        ring_indices: Vec::new(),
    };
    let mut corner_rows: Vec<Box<[u16]>> = Vec::new();
    for corner in (0..sphere.len()).filter(|index| sphere.degree[*index] != 6) {
        let row = sphere.search_all(corner as u32);
        let opposite = |kept: &[u16]| {
            let across = kept[0] + row[0];
            kept.iter().zip(&row).all(|(a, b)| a + b == across)
        };
        if !corner_rows.iter().any(|kept| opposite(kept)) {
            corner_rows.push(row);
        }
    }
    debug_assert!(corner_rows.len() <= BEARINGS);
    sphere.bearings = (0..sphere.len())
        .map(|cell| std::array::from_fn(|at| corner_rows.get(at).map_or(0, |row| row[cell])))
        .collect();
    // One flood per tile, each over the same scratch: `seen` is blank again
    // when a flood hands it back, so the table is cleared once for the globe
    // and not once a tile. `marks` is the same.
    let mut seen = vec![u8::MAX; sphere.len()];
    let mut marks = vec![0_u64; sphere.len().div_ceil(u64::BITS as usize)];
    let mut reached = Vec::new();
    sphere.ring_indices = (0..sphere.len())
        .map(|index| sphere.ring_of(index as u32, &mut seen, &mut marks, &mut reached))
        .collect();
    // Storage order is ascending position order, so a ring sorted by storage
    // index is the same ring sorted by position.
    sphere.rings = sphere
        .ring_indices
        .iter()
        .map(|ring| {
            ring.iter()
                .map(|(cell, distance)| (sphere.pos[*cell as usize], *distance))
                .collect()
        })
        .collect();
    sphere.near = sphere
        .rings
        .iter()
        .map(|ring| {
            ring.iter()
                .copied()
                .filter(|(_, distance)| *distance as i32 <= NEAR_RADIUS)
                .collect()
        })
        .collect();
    sphere
}

impl Sphere {
    /// Exact distances from one tile out to [`RING_RADIUS`], the tile itself
    /// included, as `(storage index, distance)` in ascending index order.
    ///
    /// `seen` holds `u8::MAX` for every tile of the globe, on the way in and
    /// again on the way out; `reached` is scratch. A globe is built by one of
    /// these floods per tile, and each reaches at most 127 tiles: keeping
    /// what it has seen in a hash map of its own cost some seven hundred
    /// SipHash rounds and a sort by position per tile, which was a quarter of
    /// the first new game an engine makes (`docs/SIMULATOR_PERFORMANCE.md`).
    /// A table indexed by tile answers the same question with an array read.
    /// Nor are the tiles reached sorted: `marks` holds a bit for each, all
    /// clear on the way in and out, and reading the bits gives them in order.
    fn ring_of(
        &self,
        from: u32,
        seen: &mut [u8],
        marks: &mut [u64],
        reached: &mut Vec<u32>,
    ) -> Box<[(u32, u8)]> {
        reached.clear();
        seen[from as usize] = 0;
        reached.push(from);
        // `reached` is the flood's queue as well as its answer: everything
        // before `at` has been stepped out of, and a step's tiles end where
        // the queue ended when the step began.
        let mut at = 0;
        for step in 1..=RING_RADIUS as u8 {
            let end = reached.len();
            while at < end {
                let cell = reached[at] as usize;
                at += 1;
                for neighbor in &self.adjacent[cell][..self.degree[cell] as usize] {
                    if seen[*neighbor as usize] == u8::MAX {
                        seen[*neighbor as usize] = step;
                        reached.push(*neighbor);
                    }
                }
            }
        }
        let (mut first, mut last) = (marks.len(), 0);
        for cell in reached.iter() {
            let word = (*cell / u64::BITS) as usize;
            marks[word] |= 1 << (*cell % u64::BITS);
            first = first.min(word);
            last = last.max(word);
        }
        let mut ring = Vec::with_capacity(reached.len());
        for (word, bits) in (first as u32..).zip(&mut marks[first..=last]) {
            let mut left = std::mem::take(bits);
            while left != 0 {
                let cell = word * u64::BITS + left.trailing_zeros();
                ring.push((cell, std::mem::replace(&mut seen[cell as usize], u8::MAX)));
                left &= left - 1;
            }
        }
        ring.into_boxed_slice()
    }
}

/// The globe of a given frequency, built once and shared.
pub fn sphere(frequency: i32) -> Arc<Sphere> {
    lattice(Solid::Icosahedron, frequency)
}

/// The lattice of a solid at a given frequency, built once and shared.
pub fn lattice(solid: Solid, frequency: i32) -> Arc<Sphere> {
    type Built = HashMap<(Solid, i32), Arc<Sphere>>;
    static BUILT: RwLock<Option<Built>> = RwLock::new(None);
    let key = (solid, frequency);
    {
        let guard = BUILT.read().unwrap();
        if let Some(found) = guard.as_ref().and_then(|built| built.get(&key)) {
            return Arc::clone(found);
        }
    }
    let made = Arc::new(build_solid(solid, frequency));
    let mut guard = BUILT.write().unwrap();
    let built = guard.get_or_insert_with(HashMap::new);
    Arc::clone(built.entry(key).or_insert(made))
}

#[cfg(test)]
mod tests {
    use std::collections::{HashSet, VecDeque};
    use std::hint::black_box;
    use std::time::Instant;

    use super::*;

    /// A tetrahedron cut the same way: `2n² + 2` tiles, four of them the
    /// three-sided corners, every tile in the rectangle once, every edge
    /// agreed on from both sides, and every corner of every outline shared by
    /// exactly three tiles (the solid is closed).
    #[test]
    fn a_tetrahedron_is_hexagons_and_exactly_four_triangles() {
        for frequency in [1, 2, 3, 6, 7, 12] {
            let solid = lattice(Solid::Tetrahedron, frequency);
            assert_eq!(solid.solid(), Solid::Tetrahedron);
            assert_eq!(solid.len(), Solid::Tetrahedron.tiles_for(frequency));
            assert_eq!(solid.width(), 2 * frequency);
            assert_eq!(solid.height(), frequency + 2);
            let places: HashSet<Pos> = solid.positions().collect();
            assert_eq!(places.len(), solid.len(), "frequency {frequency}");
            let mut triangles = 0;
            let mut met: HashMap<(i64, i64, i64), usize> = HashMap::new();
            for cell in solid.cells() {
                let around = solid.neighbors(cell.pos);
                match around.len() {
                    3 => triangles += 1,
                    6 => {}
                    degree => panic!("frequency {frequency}: {:?} has {degree}", cell.pos),
                }
                assert_eq!(cell.corners.len(), around.len());
                for (direction, other) in around.iter().enumerate() {
                    assert!(solid.contains(*other));
                    assert_ne!(*other, cell.pos);
                    let back = solid
                        .direction_to(*other, cell.pos)
                        .unwrap_or_else(|| panic!("{:?} and {other:?} are one-way", cell.pos));
                    // The side facing a neighbour is the side of the
                    // neighbour facing back, end for end.
                    let sides = around.len();
                    let (from, to) = (
                        cell.corners[direction],
                        cell.corners[(direction + 1) % sides],
                    );
                    let theirs = solid.corners(*other);
                    let (their_from, their_to) = (theirs[back], theirs[(back + 1) % theirs.len()]);
                    let near = |a: [f64; 3], b: [f64; 3]| {
                        (0..3).all(|axis| (a[axis] - b[axis]).abs() < 1.0e-9)
                    };
                    assert!(
                        near(from, their_to) && near(to, their_from),
                        "frequency {frequency}: {:?} and {other:?} disagree about their side",
                        cell.pos
                    );
                }
                for corner in &cell.corners {
                    let length =
                        (corner[0] * corner[0] + corner[1] * corner[1] + corner[2] * corner[2])
                            .sqrt();
                    assert!((length - 1.0).abs() < 1.0e-12);
                    let key = (
                        (corner[0] * 1.0e7).round() as i64,
                        (corner[1] * 1.0e7).round() as i64,
                        (corner[2] * 1.0e7).round() as i64,
                    );
                    *met.entry(key).or_default() += 1;
                }
            }
            assert_eq!(triangles, 4, "frequency {frequency}");
            assert!(
                met.values().all(|count| *count == 3),
                "frequency {frequency}: a corner is not shared by three tiles"
            );
            // Distance is the graph's, and the same both ways.
            let far = solid.positions().last().unwrap();
            let near = solid.positions().next().unwrap();
            assert_eq!(solid.distance(near, far), solid.distance(far, near));
        }
        // The same frequency of another solid is another lattice.
        assert_ne!(lattice(Solid::Tetrahedron, 7).len(), sphere(7).len());
    }

    /// Laid back on its faces, a tetrahedron's tiles are regular: every corner
    /// of an outline is on a face (a third of a unit from the centre along
    /// that face's normal), and the three corners of one tile that share a
    /// face with the next are the same distance apart everywhere.
    #[test]
    fn a_tetrahedrons_outlines_lie_on_its_faces() {
        let frequency = 9;
        let solid = lattice(Solid::Tetrahedron, frequency);
        let normals = Solid::Tetrahedron.faces();
        let inradius = Solid::Tetrahedron.inradius();
        let on_solid = |corner: [f64; 3]| -> ([f64; 3], usize) {
            let (face, most) = normals
                .iter()
                .map(|normal| normal[0] * corner[0] + normal[1] * corner[1] + normal[2] * corner[2])
                .enumerate()
                .fold((0, f64::MIN), |held, (face, toward)| {
                    if toward > held.1 {
                        (face, toward)
                    } else {
                        held
                    }
                });
            let scale = inradius / most;
            (
                [corner[0] * scale, corner[1] * scale, corner[2] * scale],
                face,
            )
        };
        let side = (8f64 / 3.0).sqrt() / frequency as f64 / 3f64.sqrt();
        for cell in solid.cells() {
            let flat: Vec<([f64; 3], usize)> = cell.corners.iter().map(|c| on_solid(*c)).collect();
            for index in 0..flat.len() {
                let (here, face) = flat[index];
                let (there, other) = flat[(index + 1) % flat.len()];
                if face != other {
                    continue;
                }
                let length = (0..3)
                    .map(|axis| (here[axis] - there[axis]).powi(2))
                    .sum::<f64>()
                    .sqrt();
                assert!(
                    (length - side).abs() < 1.0e-9,
                    "{:?}: a side of {length} against {side}",
                    cell.pos
                );
            }
        }
    }

    #[test]
    fn a_globe_is_hexagons_and_exactly_twelve_pentagons() {
        for frequency in [1, 2, 3, 7, 11] {
            let globe = sphere(frequency);
            assert_eq!(globe.len(), Sphere::tiles_for(frequency));
            let pentagons = globe
                .cells()
                .iter()
                .filter(|cell| globe.degree(cell.pos) == 5)
                .count();
            let hexagons = globe
                .cells()
                .iter()
                .filter(|cell| globe.degree(cell.pos) == 6)
                .count();
            assert_eq!(pentagons, 12, "frequency {frequency}");
            assert_eq!(hexagons, globe.len() - 12, "frequency {frequency}");
            // A tile's outline has one corner per neighbour.
            for cell in globe.cells() {
                assert_eq!(cell.corners.len(), globe.degree(cell.pos));
            }
        }
    }

    #[test]
    fn the_disk_walk_hands_out_the_distance_the_globe_answers() {
        let globe = sphere(7);
        for center in globe.positions().step_by(37) {
            for radius in [0, 1, 2, 3, 4, RING_RADIUS, RING_RADIUS + 2] {
                let mut walked = Vec::new();
                globe.for_each_disk_with_distance(center, radius, |pos, distance| {
                    if let Some(distance) = distance {
                        assert_eq!(
                            distance,
                            globe.distance(center, pos),
                            "{center:?} -> {pos:?}"
                        );
                    }
                    walked.push(pos);
                });
                let mut plain = Vec::new();
                globe.for_each_disk(center, radius, |pos| plain.push(pos));
                assert_eq!(walked, plain, "{center:?} radius {radius}");
            }
        }
    }

    /// A walk is the same tile for tile whether its rings are kept, are being
    /// kept, or found no room, and wherever it stops: at a corner of five
    /// neighbours, past what is kept, or round the far side of a small globe.
    #[test]
    fn a_kept_ring_is_walked_in_the_order_it_was_found() {
        for frequency in [2, 7] {
            let (kept, full) = (build(frequency), build(frequency));
            full.kept_ring_count.store(KEPT_CENTRES, Ordering::Relaxed);
            let walk = |globe: &Sphere, center, radius| {
                let mut tiles = Vec::new();
                globe.for_each_disk_with_distance(center, radius, |pos, distance| {
                    tiles.push((pos, distance));
                });
                tiles
            };
            for center in kept.positions().step_by(13) {
                for radius in [KEPT_RADIUS + 1, 9, RING_RADIUS + 1, KEPT_RADIUS, 9] {
                    assert_eq!(
                        walk(&kept, center, radius),
                        walk(&full, center, radius),
                        "{center:?} radius {radius} on frequency {frequency}"
                    );
                }
            }
            assert!(kept.kept_ring_count.load(Ordering::Relaxed) > 0);
            assert!(full.kept_rings.iter().all(|slot| slot.get().is_none()));
        }
    }

    #[test]
    fn adjacency_is_mutual_and_the_globe_is_one_surface() {
        let globe = sphere(7);
        for cell in globe.cells() {
            for neighbor in globe.neighbors(cell.pos) {
                assert!(
                    globe.neighbors(neighbor).contains(&cell.pos),
                    "{:?} and {neighbor:?} disagree",
                    cell.pos
                );
                assert_eq!(globe.distance(cell.pos, neighbor), 1);
            }
        }
        let start = globe.cells()[0].pos;
        let mut seen: HashSet<Pos> = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(pos) = queue.pop_front() {
            for neighbor in globe.neighbors(pos) {
                if seen.insert(neighbor) {
                    queue.push_back(neighbor);
                }
            }
        }
        assert_eq!(seen.len(), globe.len(), "the globe is not connected");
    }

    #[test]
    fn every_tile_has_its_own_place_in_the_rectangle() {
        for frequency in [3, 11] {
            let globe = sphere(frequency);
            let mut seen: HashSet<Pos> = HashSet::new();
            for cell in globe.cells() {
                assert!(seen.insert(cell.pos), "two tiles share {:?}", cell.pos);
                let (col, row) = hex::axial_to_offset(cell.pos.0, cell.pos.1);
                assert!((0..globe.width()).contains(&col));
                assert!((0..globe.height()).contains(&row));
                assert_eq!(globe.cell(cell.pos).map(|found| found.pos), Some(cell.pos));
            }
            // The poles are the only tiles in the first and last rows.
            for row in [0, globe.height() - 1] {
                let count = globe
                    .cells()
                    .iter()
                    .filter(|cell| hex::axial_to_offset(cell.pos.0, cell.pos.1).1 == row)
                    .count();
                assert_eq!(count, 1, "row {row} of a frequency-{frequency} globe");
            }
        }
    }

    #[test]
    fn walking_the_globe_never_leaves_it() {
        // Every direction out of every tile lands on another tile: there is no
        // edge of the world to fall off, which is the whole point of Planet.
        let globe = sphere(5);
        for cell in globe.cells() {
            let neighbors = globe.neighbors(cell.pos);
            assert!(neighbors.len() == 5 || neighbors.len() == 6);
            for neighbor in neighbors {
                assert!(globe.contains(neighbor));
            }
        }
    }

    /// The rings a globe is built with, flooded the way they were before the
    /// flood kept what it had seen in a table: a hash map of its own for each
    /// tile, and the tiles it reached sorted by position.
    #[test]
    fn a_ring_flooded_over_the_table_is_the_ring_flooded_into_a_map() {
        for frequency in [1, 2, 3, 7, 11] {
            let globe = sphere(frequency);
            assert!(
                globe.pos.windows(2).all(|pair| pair[0] < pair[1]),
                "storage order is position order, which the rings are sorted by"
            );
            for from in 0..globe.len() {
                let mut seen: HashMap<u32, u8> = HashMap::from([(from as u32, 0)]);
                let mut frontier = vec![from as u32];
                for step in 1..=RING_RADIUS as u8 {
                    let mut next = Vec::new();
                    for cell in frontier {
                        let cell = cell as usize;
                        for neighbor in &globe.adjacent[cell][..globe.degree[cell] as usize] {
                            seen.entry(*neighbor).or_insert_with(|| {
                                next.push(*neighbor);
                                step
                            });
                        }
                    }
                    frontier = next;
                }
                let mut ring: Vec<(Pos, u8)> = seen
                    .into_iter()
                    .map(|(cell, distance)| (globe.pos[cell as usize], distance))
                    .collect();
                ring.sort_by_key(|(pos, _)| *pos);
                assert_eq!(
                    globe.rings[from].as_ref(),
                    ring.as_slice(),
                    "frequency {frequency}, tile {from}"
                );
                let indexed: Vec<(Pos, u8)> = globe.ring_indices[from]
                    .iter()
                    .map(|(cell, distance)| (globe.pos[*cell as usize], *distance))
                    .collect();
                assert_eq!(indexed, ring, "frequency {frequency}, tile {from}");
            }
        }
    }

    #[test]
    fn distance_matches_a_search_of_the_map() {
        let globe = sphere(6);
        assert_eq!(globe.rings.len(), globe.ring_indices.len());
        for (ring, near) in globe.rings.iter().zip(&globe.near) {
            let within: Vec<(Pos, u8)> = ring
                .iter()
                .copied()
                .filter(|(_, distance)| *distance as i32 <= NEAR_RADIUS)
                .collect();
            assert_eq!(near.as_ref(), within.as_slice());
        }
        for (positions, indices) in globe.rings.iter().zip(&globe.ring_indices) {
            assert_eq!(positions.len(), indices.len());
            assert!(
                indices.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "the compact sidecar must preserve the position order binary search needs"
            );
            for ((position, distance), (index, indexed_distance)) in
                positions.iter().zip(indices.iter())
            {
                assert_eq!(*position, globe.pos[*index as usize]);
                assert_eq!(*distance, *indexed_distance);
            }
        }
        let sources = [0usize, 17, 133, globe.len() - 1];
        for source in sources {
            let from = globe.cells()[source].pos;
            let mut walked: HashMap<Pos, i32> = HashMap::from([(from, 0)]);
            let mut queue = VecDeque::from([from]);
            while let Some(pos) = queue.pop_front() {
                let step = walked[&pos] + 1;
                for neighbor in globe.neighbors(pos) {
                    walked.entry(neighbor).or_insert_with(|| {
                        queue.push_back(neighbor);
                        step
                    });
                }
            }
            assert_eq!(walked.len(), globe.len());
            for (pos, steps) in &walked {
                assert_eq!(globe.distance(from, *pos), *steps, "{from:?} -> {pos:?}");
            }
            let targets: Vec<Pos> = globe.positions().step_by(11).collect();
            let expected: Vec<i32> = targets.iter().map(|target| walked[target]).collect();
            assert_eq!(globe.distances_to(from, &targets), expected);
            for radius in [0, 1, 2, 3, 4, RING_RADIUS, RING_RADIUS + 4] {
                let disk = globe.disk(from, radius);
                let expected = walked.values().filter(|steps| **steps <= radius).count();
                assert_eq!(disk.len(), expected, "radius {radius}");
                assert!(disk.windows(2).all(|pair| pair[0] < pair[1]));
            }
        }
    }

    #[test]
    fn local_disks_match_the_sorted_walk_at_every_table_radius() {
        for solid in [Solid::Icosahedron, Solid::Tetrahedron] {
            for frequency in [1, 4, 8] {
                let world = lattice(solid, frequency);
                for (source, &from) in world.pos.iter().enumerate() {
                    for radius in 0..=RING_RADIUS {
                        let mut walked = world.search_disk(source as u32, radius);
                        walked.sort_unstable();
                        assert_eq!(
                            world.disk(from, radius),
                            walked,
                            "{solid:?}, frequency {frequency}, source {source}, radius {radius}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wide_disks_match_the_sorted_walk_across_words_and_poles() {
        for solid in [Solid::Icosahedron, Solid::Tetrahedron] {
            for frequency in [1, 5, 18] {
                let world = lattice(solid, frequency);
                let last = world.len() - 1;
                for source in [0, 1, 63.min(last), 64.min(last), last / 2, last] {
                    let from = world.pos[source];
                    for radius in [RING_RADIUS + 1, 9, 11, 20, i32::MAX] {
                        let mut walked = world.search_disk(source as u32, radius);
                        walked.sort_unstable();
                        assert_eq!(
                            world.disk(from, radius),
                            walked,
                            "{solid:?}, frequency {frequency}, source {source}, radius {radius}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn wide_rings_match_their_exact_sorted_distance_boundary() {
        let globe = sphere(7);
        for source in [0usize, 17, 133, globe.len() - 1] {
            let from = globe.cells()[source].pos;
            let distance = globe.search_all(source as u32);
            let diameter = i32::from(*distance.iter().max().unwrap());
            let mut search = globe.outward_ring_search(from).unwrap();
            for radius in [RING_RADIUS + 1, RING_RADIUS + 4, diameter, diameter + 1] {
                let mut expected: Vec<Pos> = globe
                    .positions()
                    .zip(distance.iter())
                    .filter_map(|(pos, steps)| (i32::from(*steps) == radius).then_some(pos))
                    .collect();
                expected.sort_unstable();
                let actual = globe.ring(from, radius);
                assert_eq!(actual, expected, "{from:?}, radius {radius}");
                assert!(actual.windows(2).all(|pair| pair[0] < pair[1]));
            }
            for radius in 1..=diameter + 1 {
                let mut expected: Vec<Pos> = globe
                    .positions()
                    .zip(distance.iter())
                    .filter_map(|(pos, steps)| (i32::from(*steps) == radius).then_some(pos))
                    .collect();
                expected.sort_unstable();
                let mut visited = Vec::new();
                let count = search.visit_next_ring(|pos| visited.push(pos));
                assert_eq!(count, expected.len());
                visited.sort_unstable();
                assert_eq!(visited, expected, "{from:?}, radius {radius}");
            }
            assert_eq!(search.visit_next_ring(|_| panic!("walk restarted")), 0);
        }
    }

    #[test]
    fn long_distance_rows_respect_the_byte_budget_and_reused_endpoints() {
        let globe = sphere(32);
        let positions: Vec<Pos> = globe.positions().collect();
        // Each source makes a long query against a target no other source
        // uses. An unbounded per-source cache would retain all 600 rows.
        let mut used_targets = HashSet::new();
        for source in 0..600usize {
            let expected = globe.search_all(source as u32);
            let targets: Vec<usize> = expected
                .iter()
                .enumerate()
                .filter(|(index, distance)| {
                    *index >= 600 && **distance > RING_RADIUS as u16 && used_targets.insert(*index)
                })
                .map(|(index, _)| index)
                .take(DISTANCE_ROW_ADMISSION_HITS as usize)
                .collect();
            for target in targets {
                let distance = globe.distance(positions[source], positions[target]);
                assert_eq!(distance, expected[target] as i32);
            }
        }
        let rows = globe
            .distance_rows
            .iter()
            .filter(|row| row.get().is_some())
            .count();
        assert!(
            rows <= globe.distance_row_capacity(),
            "{} full rows escaped a cache capped at {}",
            rows,
            globe.distance_row_capacity()
        );
        assert_eq!(rows, 600.min(globe.distance_row_capacity()));
    }

    /// A search toward one target measures every tile it queues against it;
    /// the target's row answers each of those exactly as `distance` does,
    /// and asking for it leaves the shared table as it was.
    #[test]
    fn a_target_row_answers_every_distance_to_its_target() {
        // Its own globe: the shared one's rows are filled by every test.
        let globe = build(21);
        let positions: Vec<Pos> = globe.positions().collect();
        let target = positions[positions.len() / 3];
        let index = globe.index_of(target).unwrap();
        assert!(
            globe.cached_row_to(target).is_none(),
            "no row is made by asking"
        );
        assert!(globe.distance_rows[index as usize].get().is_none());
        globe.cache_row(index, globe.search_all(index));
        let row = globe.cached_row_to(target).expect("the row was cached");
        for from in &positions {
            assert_eq!(
                row.distance_from(*from),
                Some(globe.distance(*from, target))
            );
        }
        assert_eq!(row.distance_from(target), Some(0));
        assert_eq!(row.distance_from((-1_000, -1_000)), None);
        // `distance` counted its own misses above; the row read counts none.
        let before = globe.distance_hits[index as usize].load(Ordering::Relaxed);
        for from in &positions {
            let _ = row.distance_from(*from);
        }
        assert_eq!(
            globe.distance_hits[index as usize].load(Ordering::Relaxed),
            before
        );
    }

    #[test]
    fn stock_planet_can_cache_every_exact_distance_row() {
        let globe = sphere(21);
        assert_eq!(globe.len(), 4_412);
        assert_eq!(globe.distance_row_capacity(), globe.len());
    }

    /// Frozen microbenchmark for `docs/closed/SPHERE_PERFORMANCE.md`.
    ///
    /// Run in a fresh process so frequency 21 starts without admitted rows:
    /// `cargo test --release sphere_distance_cache_order_benchmark -- \
    ///  --ignored --nocapture --test-threads=1`.
    #[test]
    #[ignore = "preregistered microbenchmark; run explicitly with --nocapture"]
    fn sphere_distance_cache_order_benchmark() {
        const BATCHES: usize = 7;
        const CALLS: usize = 2_000_000;

        let globe = sphere(21);
        let positions: Vec<Pos> = globe.positions().collect();
        let source_index = globe.len() / 3;
        let source = positions[source_index];
        let exact = globe.search_all(source_index as u32);
        let local: Vec<Pos> = exact
            .iter()
            .enumerate()
            .filter(|(_, distance)| (1..=RING_RADIUS as u16).contains(distance))
            .map(|(index, _)| positions[index])
            .collect();
        let long: Vec<Pos> = exact
            .iter()
            .enumerate()
            .filter(|(_, distance)| **distance > RING_RADIUS as u16)
            .map(|(index, _)| positions[index])
            .collect();
        assert!(!local.is_empty());
        assert!(long.len() >= DISTANCE_ROW_ADMISSION_HITS as usize);
        assert!(globe.distance_rows[source_index].get().is_none());

        let measure = |targets: &[Pos]| -> u128 {
            let started = Instant::now();
            let mut checksum = 0i64;
            for call in 0..CALLS {
                let target = black_box(targets[call % targets.len()]);
                checksum += i64::from(black_box(globe.distance(black_box(source), target)));
            }
            black_box(checksum);
            started.elapsed().as_nanos()
        };
        let median = |mut timings: Vec<u128>| {
            timings.sort_unstable();
            timings[timings.len() / 2]
        };
        let run_phase = |label: &str, targets: &[Pos]| {
            let elapsed = median((0..BATCHES).map(|_| measure(targets)).collect());
            println!(
                "{label}: median_elapsed_ns={elapsed} calls={CALLS} ns_per_call={:.6}",
                elapsed as f64 / CALLS as f64
            );
        };

        run_phase("cold_local", &local);
        for target in long.iter().take(DISTANCE_ROW_ADMISSION_HITS as usize) {
            black_box(globe.distance(source, *target));
        }
        assert!(
            globe.distance_rows[source_index].get().is_some(),
            "eight distinct long queries must admit the reused source row"
        );
        run_phase("admitted_local", &local);
        run_phase("admitted_long", &long);
    }

    #[test]
    fn the_point_to_point_search_agrees_with_the_exact_row() {
        let globe = sphere(18);
        let tiles = globe.len() as u64;
        let mut bits = 0x9E37_79B9_7F4A_7C15_u64;
        let mut draw = move || {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            bits
        };
        for _ in 0..400 {
            let (from, to) = ((draw() % tiles) as u32, (draw() % tiles) as u32);
            let exact = globe.search_all(from)[to as usize];
            assert_eq!(globe.search_between(from, to), exact, "{from} to {to}");
        }
    }

    #[test]
    fn cached_rows_preserve_the_full_distance_range() {
        let short = CachedRow::new(Box::new([0, 1, 255]));
        assert!(matches!(short, CachedRow::Short(_)));
        assert_eq!(short.at(2), 255);
        for distance in [256, u16::MAX] {
            let wide = CachedRow::new(Box::new([0, distance, 1]));
            assert!(matches!(wide, CachedRow::Wide(_)));
            assert_eq!(wide.at(1), distance);
        }
    }

    #[test]
    fn a_warm_endpoint_answers_exact_and_capped_queries_in_either_direction() {
        let globe = build(5);
        let positions: Vec<_> = globe.positions().collect();
        let source = positions.len() / 2;
        let exact = globe.search_all(source as u32);
        globe.cache_row(source as u32, exact.clone());
        assert!(matches!(
            globe.distance_rows[source].get(),
            Some(CachedRow::Short(_))
        ));
        for (i, &target) in positions.iter().enumerate() {
            let origin = positions[source];
            let distance = exact[i] as i32;
            for (a, b) in [(origin, target), (target, origin)] {
                assert_eq!(globe.distance(a, b), distance);
                for cap in [-2, 0, 1, 3, RING_RADIUS, distance, i32::MAX] {
                    assert_eq!(
                        globe.distance_capped(a, b, cap),
                        distance.min(cap.saturating_add(1))
                    );
                }
            }
        }
        assert_eq!(globe.distance_row_count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_capped_distance_is_the_true_distance_up_to_the_cap() {
        let globe = sphere(16);
        let positions: Vec<Pos> = globe.positions().collect();
        let tiles = positions.len() as u64;
        let mut bits = 0x1234_5678_9ABC_DEF1_u64;
        let mut draw = move || {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            bits
        };
        for _ in 0..1_500 {
            let (from, to) = ((draw() % tiles) as usize, (draw() % tiles) as usize);
            let true_distance = globe.search_all(from as u32)[to] as i32;
            for cap in [0, 1, 2, 5, 6, 7, 9, 12, 40, 200] {
                assert_eq!(
                    globe.distance_capped(positions[from], positions[to], cap),
                    true_distance.min(cap + 1),
                    "{from} to {to} at cap {cap}"
                );
            }
        }
    }

    /// The recent-row tier decides only how long an answer takes. It must be
    /// exact whatever it has evicted, and hold no more than its budget.
    #[test]
    fn recent_rows_are_exact_through_eviction_and_stay_within_budget() {
        let globe = sphere(14);
        let tiles = globe.len() as u64;
        let mut recent = RecentRows {
            solid: globe.solid,
            frequency: globe.frequency,
            capacity: 3,
            seen: vec![(0, 0); RECENT_ADMISSION_SLOTS],
            ..RecentRows::default()
        };
        let mut bits = 0x2545_F491_4F6C_DD1D_u64;
        let mut draw = move || {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            bits
        };
        let (mut answered, mut evicting) = (0, false);
        for _ in 0..4_000 {
            // A handful of destinations held still against scattered sources,
            // which is the shape that earns rows and then evicts them.
            let to = (draw() % 8) as u32;
            let from = (draw() % tiles) as u32;
            if from == to {
                continue;
            }
            evicting |= recent.rows.len() == 3;
            if let Some(distance) = recent.distance(&globe, from, to) {
                assert_eq!(distance, globe.search_all(from)[to as usize]);
                answered += 1;
            }
            assert!(recent.rows.len() <= 3);
            assert_eq!(recent.index.len(), recent.rows.len());
        }
        assert!(evicting && answered > 1_000, "{answered} answered");
    }

    /// A file either obeys the determinism rule or does not — never half.
    ///
    /// [`trig`] exists because IEEE-754 does not pin the transcendentals and
    /// the platform math libraries disagree by an ULP, so a globe generated a
    /// different world on wasm32 than on native (#1061,
    /// `docs/FLOAT_DETERMINISM.md`). The conversion is only worth anything if
    /// it is complete: one surviving `f64` call puts the platform's rounding
    /// back into the same pipeline every other call was routed away from.
    ///
    /// That is not hypothetical. `tennis_ball_seam_point` was converted and
    /// `tennis_ball_seam_proximity`, the function directly below it, kept its
    /// `atan2` — a partial conversion inside one feature, in the default map
    /// script, which no digest could catch because the digests are computed on
    /// the same native build that would have to disagree with itself to fail.
    ///
    /// So the rule this checks is structural rather than a list: **a file that
    /// calls `trig::` anywhere must not call a platform transcendental
    /// anywhere.** Opting in is all-or-nothing. Files that never opt in are
    /// untouched — `fractal.rs`, the sight-line slerp in `game.rs` and the AI's
    /// `exp`/`ln` are recorded exclusions in `docs/FLOAT_DETERMINISM.md`, and
    /// this deliberately leaves them alone; the day one of them is converted it
    /// inherits the guarantee automatically.
    #[test]
    fn a_file_that_uses_trig_uses_nothing_else() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("src/ is readable") {
                let path = entry.expect("a readable directory entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|end| end == "rs") {
                    out.push(path);
                }
            }
        }
        // Discovered, never listed: a new module joins this check by existing.
        // Walk the workspace root's `src/` as well as every workspace member
        // crate under `crates/*/src/`.
        let workspace = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(std::path::Path::parent)
            .expect("civvis-foundation lives under crates/<name>");
        let mut files = Vec::new();
        walk(&workspace.join("src"), &mut files);
        let crates_dir = workspace.join("crates");
        if crates_dir.is_dir() {
            for entry in std::fs::read_dir(&crates_dir).expect("crates/ is readable") {
                let crate_src = entry.expect("a readable crate entry").path().join("src");
                if crate_src.is_dir() {
                    walk(&crate_src, &mut files);
                }
            }
        }
        files.sort();
        assert!(files.len() > 20, "the source walk found almost nothing");

        // Assembled rather than written out: spelling the call patterns
        // literally would make this very file an offender against itself.
        let platform: Vec<String> = ["sin", "cos", "asin", "acos", "atan", "atan2"]
            .iter()
            .map(|name| format!(".{name}("))
            .collect();
        let mut offences = Vec::new();
        for file in &files {
            let source = std::fs::read_to_string(file).expect("a readable source file");
            if !source.contains("trig::") {
                continue;
            }
            for (number, line) in source.lines().enumerate() {
                // Comments name these functions constantly, including just
                // above; only real calls count.
                let code = line.split_once("//").map_or(line, |(before, _)| before);
                for call in &platform {
                    if code.contains(call.as_str()) {
                        let name = file.strip_prefix(workspace).unwrap_or(file).display();
                        offences.push(format!("{}:{} {}", name, number + 1, code.trim()));
                    }
                }
            }
        }
        assert!(
            offences.is_empty(),
            "these files route world geometry through `sphere::trig` and then \
             call the platform's own transcendentals as well, which puts the \
             rounding difference `trig` exists to remove back into the same \
             path: {offences:#?}"
        );
    }

    #[test]
    fn latitude_runs_from_pole_to_pole_and_edges_are_two_sided() {
        let globe = sphere(8);
        let north = globe
            .cells()
            .iter()
            .max_by(|a, b| a.center[2].partial_cmp(&b.center[2]).unwrap())
            .unwrap();
        assert!(globe.latitude(north.pos) > 1.5, "a pole is near ±π/2");
        assert_eq!(globe.degree(north.pos), 5, "the poles are pentagons");
        for cell in globe.cells().iter().take(200) {
            for (direction, neighbor) in globe.neighbors(cell.pos).into_iter().enumerate() {
                assert_eq!(globe.direction_to(cell.pos, neighbor), Some(direction));
                assert!(globe.direction_to(neighbor, cell.pos).is_some());
            }
        }
    }

    #[test]
    fn outline_edges_follow_neighbor_indices() {
        // The observation protocol sends a cell as its cyclic corner list.
        // A client reconstructs each shared edge from consecutive corners, so
        // edge `direction` must face the neighbor at that same direction.
        // Rivers and cliffs use those direction indices in their tile masks.
        for frequency in [1, 2, 5, 11] {
            let globe = sphere(frequency);
            let mut unmatched = HashMap::new();
            for cell in globe.cells() {
                for direction in 0..cell.corners.len() {
                    let mut first = cell.corners[direction]
                        .map(|coordinate| (coordinate * WELD).round() as i64);
                    let mut second = cell.corners[(direction + 1) % cell.corners.len()]
                        .map(|coordinate| (coordinate * WELD).round() as i64);
                    if second < first {
                        std::mem::swap(&mut first, &mut second);
                    }
                    let edge = (first, second);
                    if let Some((other, other_direction)) = unmatched.remove(&edge) {
                        assert_eq!(
                            globe.neighbors(cell.pos)[direction],
                            other,
                            "frequency {frequency}: edge {direction} of {:?} faces the wrong tile",
                            cell.pos,
                        );
                        assert_eq!(
                            globe.neighbors(other)[other_direction],
                            cell.pos,
                            "frequency {frequency}: edge {other_direction} of {other:?} faces the wrong tile",
                        );
                    } else {
                        unmatched.insert(edge, (cell.pos, direction));
                    }
                }
            }
            assert!(
                unmatched.is_empty(),
                "frequency {frequency}: an outline edge did not pair with a neighbor"
            );
        }
    }

    #[test]
    fn tiles_are_within_a_few_percent_of_the_stock_map_sizes() {
        // Planet keeps the shipped sizes recognizable: the globe a size builds
        // holds about as many tiles as that size's rectangle.
        for (frequency, rectangle) in [
            (11, 44 * 26),
            (15, 60 * 38),
            (18, 74 * 46),
            (21, 84 * 54),
            (24, 96 * 60),
            (26, 106 * 66),
        ] {
            let tiles = Sphere::tiles_for(frequency) as f64;
            let ratio = tiles / rectangle as f64;
            assert!(
                (0.93..=1.07).contains(&ratio),
                "frequency {frequency}: {tiles} tiles against {rectangle}"
            );
        }
    }

    #[test]
    fn wide_disk_walk_supplies_exact_distances_and_handles_reentrancy() {
        let globe = sphere(8);
        let center = globe.pos[globe.len() / 2];
        let mut visited = Vec::new();
        globe.for_each_disk_with_distance(center, RING_RADIUS + 3, |pos, dist| {
            let dist = dist.expect("wide disk walk should hand out every tile's exact distance");
            assert_eq!(dist, globe.distance(center, pos));
            visited.push(pos);
            if dist == RING_RADIUS + 1 && visited.len() <= 200 {
                // Re-entrant wide searches inside a disk walk must fall back cleanly.
                let nested_ring = globe.ring(pos, RING_RADIUS + 1);
                assert!(!nested_ring.is_empty());
                assert!(globe.disk_any(pos, RING_RADIUS + 1, |q| q == center));
            }
        });
        visited.sort_unstable();
        assert_eq!(visited, globe.disk(center, RING_RADIUS + 3));
    }

    #[test]
    fn capped_point_to_point_search_and_distances_to_scratch_match_exact_rows() {
        for frequency in [6, 12] {
            let globe = sphere(frequency);
            let positions: Vec<Pos> = globe.positions().collect();
            let source = (globe.len() / 3) as u32;
            let exact = globe.search_all(source);
            for target in (0..globe.len()).step_by(19) {
                let true_dist = exact[target];
                for cap in [0u16, 1, 5, 6, 7, 9, 14, u16::MAX] {
                    assert_eq!(
                        globe.search_between_capped(source, target as u32, cap),
                        true_dist.min(cap.saturating_add(1)),
                        "freq {frequency}, {source} -> {target}, cap {cap}"
                    );
                }
            }
            let from = positions[source as usize];
            let targets = vec![
                from,
                positions[0],
                positions[0],
                (-999, -999),
                positions[globe.len() - 1],
            ];
            let got = globe.distances_to(from, &targets);
            assert_eq!(
                got,
                vec![
                    0,
                    i32::from(exact[0]),
                    i32::from(exact[0]),
                    i32::MAX,
                    i32::from(exact[globe.len() - 1]),
                ]
            );
        }
    }

    #[test]
    fn bearings_are_never_farther_than_the_tiles_are() {
        for (solid, corners) in [(Solid::Icosahedron, 6), (Solid::Tetrahedron, 4)] {
            for frequency in [1, 2, 7, 18] {
                let globe = lattice(solid, frequency);
                assert!(
                    globe
                        .bearings
                        .iter()
                        .all(|of| of[corners..].iter().all(|steps| *steps == 0)),
                    "{solid:?} {frequency}: one corner of each opposite pair is enough"
                );
                let rows: Vec<Box<[u16]>> = (0..globe.len())
                    .filter(|index| globe.degree[*index] != 6)
                    .map(|index| globe.search_all(index as u32))
                    .collect();
                for from in (0..globe.len()).step_by((globe.len() / 12).max(1)) {
                    let exact = globe.search_all(from as u32);
                    for to in 0..globe.len() {
                        let bound = globe.lower_bound(from as u32, to as u32);
                        assert!(bound <= exact[to]);
                        let every_corner = rows.iter().map(|row| row[from].abs_diff(row[to])).max();
                        assert_eq!(Some(bound), every_corner);
                    }
                }
            }
        }
    }

    #[test]
    fn the_tile_nearest_to_a_sample_is_the_one_the_whole_table_gives() {
        for solid in [Solid::Icosahedron, Solid::Tetrahedron] {
            let globe = lattice(solid, 11);
            let tiles: Vec<Pos> = globe.positions().collect();
            // One patch, one patch across a corner of the solid, two patches
            // on two sides of the globe, one tile, and nothing.
            let corner = (0..globe.len())
                .find(|index| globe.degree[*index] != 6)
                .unwrap();
            let mut apart = globe.disk(tiles[globe.len() / 5], 4);
            apart.extend(globe.disk(tiles[globe.len() * 3 / 4], 3));
            let patches = [
                globe.disk(tiles[globe.len() / 3], 6),
                globe.disk(tiles[corner], 5),
                apart,
                vec![tiles[7]],
                Vec::new(),
            ];
            for patch in patches {
                for weight in [|_: usize| 1, |at: usize| (at * 7 % 13) as i64, |_: usize| 0] {
                    let sample: Vec<(Pos, i64)> = patch
                        .iter()
                        .enumerate()
                        .step_by(3)
                        .map(|(at, pos)| (*pos, weight(at)))
                        .collect();
                    let sum = |to: Pos| -> i64 {
                        let row = globe.search_all(globe.index_of(to).unwrap());
                        let steps =
                            |pos: Pos| i64::from(row[globe.index_of(pos).unwrap() as usize]);
                        sample
                            .iter()
                            .map(|(pos, weight)| steps(*pos) * weight)
                            .sum()
                    };
                    assert_eq!(
                        globe.nearest_to_all(&sample, &patch),
                        patch.iter().copied().min_by_key(|pos| (sum(*pos), *pos)),
                        "{solid:?}, a patch of {}",
                        patch.len()
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod sight_arc_cache_tests;
