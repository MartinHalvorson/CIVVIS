//! `encampment-seals-the-pass`: the Encampment goes on the mountain pass.
//!
//! **An Encampment is a permanent wall.** `can_enter_past` ends
//! `if let Some(cid) = self.encampment_at(pos) { if owner != u.owner { return
//! false } }`, and unlike its territory arm there is no war, alliance or Open
//! Borders exception: a foreign unit can never stand on our unpillaged
//! Encampment. Mountains are the only impassable terrain (`data/terrains.json`,
//! plus the `ice`/`volcano`/`impact_zone` features), so a pass carrying one is
//! shut for the rest of the game. [`AdvancedAi::encampment_seal_bonus`] is a
//! term on the Encampment's production value at a gate tile, so the district
//! lands on the pass instead of on the next free plot.
//!
//! ## Reading a chokepoint: arcs, then the detour it costs
//!
//! A tile is *narrow* in a domain when its neighbours in that domain fall
//! into two or more groups that do not touch each other — the classic
//! isthmus/pass test, asked here as connected components of the ≤ 6
//! neighbours under mutual adjacency, so it costs six distance checks and is
//! independent of ring order (a sphere's pentagon tiles included).
//!
//! Narrow is only a *local* fact, so each pair of groups is then priced by
//! what closing the tile actually costs: a flood of at most [`WINDOW`] tiles
//! from one group to the other with the tile removed. The answer is the
//! extra steps over the two the route through the tile would have taken,
//! capped at [`CUT_DETOUR`] — which is also what a pair that does not
//! reconnect inside the window is worth, because a bounded scan may not call
//! a detour infinite. A group whose own body inside the window is smaller
//! than [`MIN_BODY`] is a pond or a spur and is not a side at all.
//!
//! The land groups around a land tile are a **pass**; the water groups around
//! a water tile are a **strait**.
//!
//! ⚠ **Fog-honest, and passability-honest.** A tile whose own ring is not
//! fully explored is not classified at all: unknown ground reads as a wall,
//! so without that rule every fog edge is a mountain pass. And membership in
//! both domains asks `is_passable`, because `ice` is water the engine refuses
//! to a hull (`data/features.json`) — a sea membership that asked only
//! `is_water` would read the polar cap as open ocean and call every gap in it
//! a strait. The values are cached per turn in [`NarrowsAtlas`]; a controller
//! clone starts empty.

use super::AdvancedAi;
use crate::fast_map::FastMap;
use crate::game::Game;
use crate::hex::Neighbors;
use crate::{think, Pos};

/// Every question about a chokepoint is asked inside this many tiles of it.
/// Six is two Settler turns of walking and rather more than the three rings a
/// city can ever own, so a detour longer than the window is one nothing this
/// controller was going to walk around anyway.
const WINDOW: i32 = 6;
/// What a gate is worth when its two sides do not reconnect inside the
/// window: the detour is at least twice the window, and the scale tops out
/// here. ⚠ Deliberately NOT infinity — a bounded scan cannot prove a cut,
/// only that the way round is long.
const CUT_DETOUR: f64 = 14.0;
/// Closing a tile has to cost a mover at least this many extra steps before
/// the tile is a gate at all. Two tiles of detour is a bend in the road.
const MIN_DETOUR: f64 = 3.0;
/// A side smaller than this inside the window is a pond, a spur or a dead
/// end — not somewhere anything comes from, and not worth sealing off.
const MIN_BODY: usize = 8;

/// A passage nobody else can reach is scenery. Somebody else's city or camp
/// has to be within this many tiles of the tile before its closure is worth
/// Gold.
const CLAIM_RIVAL_RANGE: i32 = 12;

/// A gate worth the whole [`CUT_DETOUR`], on `production_value`'s district
/// scale (a first Government Plaza is 420, the Conquest Encampment 170).
const ENCAMPMENT_SEAL_VALUE: f64 = 180.0;

/// Wartime frontier gate value when an explored city of a major rival we are
/// actively at war with lies within [`CLAIM_RIVAL_RANGE`] of a strong pass
/// (`>= WAR_PASS_MIN_DETOUR`) and this city already carries walls. Priced on
/// `production_value`'s `(7 + turns)` scale (~1,200 raw => ~90-110 final score)
/// so a walled frontier city seals an active invasion corridor ahead of
/// routine fillers/projects while still yielding to walls, emergency
/// defenders, and core survival priorities.
const WAR_ENCAMPMENT_SEAL_VALUE: f64 = 1_200.0;

/// Minimum detour steps for a frontier pass to earn the elevated wartime seal
/// bonus (filters out shallow 3-step bends while firing on real passes).
const WAR_PASS_MIN_DETOUR: f64 = 4.0;
/// Stronger detour bar before a multi-city capital spends a scarce district
/// slot on an Encampment ahead of its core Campus/Industrial Zone.
const CAPITAL_WAR_PASS_MIN_DETOUR: f64 = 8.0;

#[derive(Clone, Copy)]
struct CachedNarrows {
    land: f64,
    sea: f64,
}

const FLAG_PASSABLE: u8 = 1 << 0;
const FLAG_WATER: u8 = 1 << 1;
const FLAG_EXPLORED: u8 = 1 << 2;

const TERRAIN_WATER: u8 = 1 << 0;
const TERRAIN_PASSABLE: u8 = 1 << 1;
const TERRAIN_UNKNOWN: u8 = 1 << 2;

pub(super) struct RulesPassableTable {
    rules_ptr: usize,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    terrain_flags: Vec<u8>,
    feature_impassable: Vec<bool>,
}

impl RulesPassableTable {
    fn for_rules(rules: &std::sync::Arc<crate::rules::Rules>) -> std::sync::Arc<Self> {
        thread_local! {
            static TABLES: std::cell::RefCell<[Option<std::sync::Arc<RulesPassableTable>>; 4]> =
                const { std::cell::RefCell::new([None, None, None, None]) };
        }
        let rules_ptr = std::sync::Arc::as_ptr(rules) as usize;
        TABLES.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|cached| {
                    cached.rules_ptr == rules_ptr && cached.rules_weak.strong_count() > 0
                })
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return std::sync::Arc::clone(
                    slots[0].as_ref().expect("passable table slot populated"),
                );
            }
            let mut terrain_flags = Vec::new();
            for (name, spec) in &rules.terrains {
                let id = name.id() as usize;
                if id >= terrain_flags.len() {
                    terrain_flags.resize(id + 1, 0);
                }
                let mut f = 0u8;
                if spec.water {
                    f |= TERRAIN_WATER;
                }
                if spec.passable {
                    f |= TERRAIN_PASSABLE;
                }
                if spec.unknown {
                    f |= TERRAIN_UNKNOWN;
                }
                terrain_flags[id] = f;
            }
            let mut feature_impassable = Vec::new();
            for (name, spec) in &rules.features {
                let id = name.id() as usize;
                if id >= feature_impassable.len() {
                    feature_impassable.resize(id + 1, false);
                }
                feature_impassable[id] = spec.impassable;
            }
            let built = std::sync::Arc::new(Self {
                rules_ptr,
                rules_weak: std::sync::Arc::downgrade(rules),
                terrain_flags,
                feature_impassable,
            });
            slots.rotate_right(1);
            slots[0] = Some(std::sync::Arc::clone(&built));
            built
        })
    }

    #[inline]
    fn is_water(&self, tile: &crate::world::Tile) -> bool {
        (self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0)
            & TERRAIN_WATER)
            != 0
    }

    #[inline]
    fn is_passable(&self, tile: &crate::world::Tile) -> bool {
        if let Some(f) = tile.feature {
            if self
                .feature_impassable
                .get(f.id() as usize)
                .copied()
                .unwrap_or(false)
            {
                return false;
            }
        }
        let flags = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        if (flags & TERRAIN_UNKNOWN) != 0 {
            tile.assumed_traversable
        } else {
            (flags & TERRAIN_PASSABLE) != 0
        }
    }
}

/// Every chokepoint reading taken this turn.
///
/// Modelled on `SettlementAtlas` and keyed on the turn and the player — but
/// deliberately NOT on `map.tiles.epoch()`, which `SettlementAtlas` does use.
/// That counter rises on every write to any tile, so an atlas keyed on it is
/// cleared several times inside one acting turn, and a reading here is a
/// flood rather than a lookup. Nothing this controller does in a turn can
/// change what a reading depends on: [`AdvancedAi::read_narrows`] asks for
/// terrain passability, water, and what the player has explored, and an
/// improvement, a border, a district or a unit moves none of them. ⚠ The one
/// thing that does — a disaster closing a tile — is therefore seen on the
/// next turn rather than this one, and exploration inside a turn is likewise
/// only picked up next turn, which is conservative in the safe direction (an
/// uncharted ring is refused, never called a pass). Across turn boundaries,
/// entries outside `WINDOW` of any tile whose exploration or passability/water
/// changed remain valid and are kept in dense tile-index arrays.
#[derive(Default)]
pub(super) struct NarrowsAtlas {
    turn: Option<u32>,
    pid: usize,
    rules_ptr: usize,
    tile_count: usize,
    width: i32,
    height: i32,
    topology: crate::world::Topology,
    has_sphere: bool,
    last_write_chain: u64,
    ground_write_chain: u64,
    ground: Option<crate::world::TileGridWeak>,
    explored: crate::explored_set::ExploredSnapshot,
    tile_flags: Vec<u8>,
    tiles: Vec<Option<CachedNarrows>>,
    overflow_tiles: FastMap<Pos, CachedNarrows>,
}

impl Clone for NarrowsAtlas {
    /// A controller clone is a speculative branch; it rebuilds what it reads.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl NarrowsAtlas {
    #[inline]
    fn same_geometry(&self, g: &Game, pid: usize, rules_ptr: usize, tile_count: usize) -> bool {
        self.pid == pid
            && self.rules_ptr == rules_ptr
            && self.tile_count == tile_count
            && self.width == g.map.width
            && self.height == g.map.height
            && self.topology == g.map.topology
            && self.has_sphere == g.map.sphere().is_some()
            && self.tile_flags.len() == tile_count
    }

    fn sync_turn(&mut self, g: &Game, pid: usize, pass_tbl: &RulesPassableTable) {
        let rules_ptr = std::sync::Arc::as_ptr(&g.rules) as usize;
        let tile_count = g.map.tiles.values().len();
        if self.turn == Some(g.turn) && self.same_geometry(g, pid, rules_ptr, tile_count) {
            return;
        }
        if self.turn.is_some() && self.same_geometry(g, pid, rules_ptr, tile_count) {
            let tiles_slice = g.map.tiles.values().as_slice();
            let cur_explored = &g.players[pid].explored;
            let same_explored = self.explored.matches(cur_explored);

            let mut changed_narrows: Vec<Pos> = Vec::new();
            let mut too_many_narrows = false;

            if let Some(written) = g.map.tiles.writes_since(self.last_write_chain) {
                for wpos in written {
                    let Some(widx) = g.map.tiles.index_of(wpos) else {
                        self.start(g, pid, pass_tbl);
                        return;
                    };
                    let t = &tiles_slice[widx];
                    let new_pw = (u8::from(pass_tbl.is_passable(t)) * FLAG_PASSABLE)
                        | (u8::from(pass_tbl.is_water(t)) * FLAG_WATER);
                    let old = self.tile_flags[widx];
                    if (old & (FLAG_PASSABLE | FLAG_WATER)) != new_pw {
                        self.tile_flags[widx] = (old & !(FLAG_PASSABLE | FLAG_WATER)) | new_pw;
                        if !too_many_narrows {
                            if changed_narrows.len() < 64 {
                                changed_narrows.push(wpos);
                            } else {
                                too_many_narrows = true;
                            }
                        }
                    }
                }
                if !same_explored {
                    for (idx, t) in tiles_slice.iter().enumerate() {
                        let now_exp = cur_explored.contains(&t.pos);
                        let was_exp = (self.tile_flags[idx] & FLAG_EXPLORED) != 0;
                        if now_exp != was_exp {
                            if now_exp {
                                self.tile_flags[idx] |= FLAG_EXPLORED;
                            } else {
                                self.tile_flags[idx] &= !FLAG_EXPLORED;
                            }
                            if !too_many_narrows {
                                if changed_narrows.len() < 64 {
                                    changed_narrows.push(t.pos);
                                } else {
                                    too_many_narrows = true;
                                }
                            }
                        }
                    }
                }
            } else {
                // Separate `player_decision_view` grid across turns: verify
                // passability/water, ownership, and exploration in one linear
                // scan so cached detour readings survive across decision views.
                for (idx, t) in tiles_slice.iter().enumerate() {
                    let old = self.tile_flags[idx];
                    let new_pw = (u8::from(pass_tbl.is_passable(t)) * FLAG_PASSABLE)
                        | (u8::from(pass_tbl.is_water(t)) * FLAG_WATER);
                    let new_exp = if same_explored {
                        old & FLAG_EXPLORED
                    } else {
                        u8::from(cur_explored.contains(&t.pos)) * FLAG_EXPLORED
                    };
                    let next = new_pw | new_exp;
                    if next != old {
                        self.tile_flags[idx] = next;
                        if ((old ^ next) & (FLAG_PASSABLE | FLAG_WATER | FLAG_EXPLORED)) != 0 {
                            if !too_many_narrows {
                                if changed_narrows.len() < 64 {
                                    changed_narrows.push(t.pos);
                                } else {
                                    too_many_narrows = true;
                                }
                            }
                        }
                    }
                }
            }

            if too_many_narrows {
                self.tiles.fill(None);
                self.overflow_tiles.clear();
            } else {
                if !changed_narrows.is_empty() {
                    for cpos in &changed_narrows {
                        g.map.for_each_disk(*cpos, WINDOW, |p| {
                            if let Some(i) = g.map.tiles.index_of(p) {
                                self.tiles[i] = None;
                            }
                        });
                    }
                    self.overflow_tiles.clear();
                }
            }
            if !same_explored {
                self.explored = cur_explored.snapshot();
            }
            let wc = g.map.tiles.write_chain();
            self.turn = Some(g.turn);
            self.last_write_chain = wc;
            self.ground_write_chain = wc;
            self.ground = Some(g.map.tiles.weak_token());
            return;
        }
        self.start(g, pid, pass_tbl);
    }

    fn start(&mut self, g: &Game, pid: usize, pass_tbl: &RulesPassableTable) {
        let tiles_slice = g.map.tiles.values().as_slice();
        let tile_count = tiles_slice.len();
        let cur_explored = &g.players[pid].explored;
        self.turn = Some(g.turn);
        self.pid = pid;
        self.rules_ptr = std::sync::Arc::as_ptr(&g.rules) as usize;
        self.tile_count = tile_count;
        self.width = g.map.width;
        self.height = g.map.height;
        self.topology = g.map.topology;
        self.has_sphere = g.map.sphere().is_some();
        let wc = g.map.tiles.write_chain();
        self.last_write_chain = wc;
        self.ground_write_chain = wc;
        self.ground = Some(g.map.tiles.weak_token());
        self.explored = cur_explored.snapshot();
        self.tile_flags.clear();
        self.tile_flags.reserve(tile_count);
        for t in tiles_slice {
            let mut f = 0u8;
            if pass_tbl.is_passable(t) {
                f |= FLAG_PASSABLE;
            }
            if pass_tbl.is_water(t) {
                f |= FLAG_WATER;
            }
            if cur_explored.contains(&t.pos) {
                f |= FLAG_EXPLORED;
            }
            self.tile_flags.push(f);
        }
        self.tiles.clear();
        self.tiles.resize(tile_count, None);
        self.overflow_tiles.clear();
    }

    #[inline]
    fn get_or_read_land_sea(
        &mut self,
        g: &Game,
        pid: usize,
        pos: Pos,
        pass_tbl: &RulesPassableTable,
    ) -> (f64, f64) {
        if let Some(idx) = g.map.tiles.index_of(pos) {
            if let Some(entry) = self.tiles[idx] {
                return (entry.land, entry.sea);
            }
            let entry = AdvancedAi::read_narrows_land_sea(g, pid, pos, idx, pass_tbl);
            self.tiles[idx] = Some(entry);
            return (entry.land, entry.sea);
        }
        if let Some(entry) = self.overflow_tiles.get(&pos) {
            return (entry.land, entry.sea);
        }
        let entry = CachedNarrows {
            land: 0.0,
            sea: 0.0,
        };
        self.overflow_tiles.insert(pos, entry);
        (0.0, 0.0)
    }
}

impl AdvancedAi {
    // ------------------------------------------------------------------
    // reading the map
    // ------------------------------------------------------------------

    fn narrows_land_sea_at(&self, g: &Game, pid: usize, pos: Pos) -> (f64, f64) {
        let pass_tbl = RulesPassableTable::for_rules(&g.rules);
        let mut atlas = self.narrows_atlas.borrow_mut();
        atlas.sync_turn(g, pid, &pass_tbl);
        atlas.get_or_read_land_sea(g, pid, pos, &pass_tbl)
    }

    /// Land pass or sea strait detour for one tile, deferring the canal sea
    /// flood on land tiles until a caller asks for `.canal`.
    fn read_narrows_land_sea(
        g: &Game,
        pid: usize,
        pos: Pos,
        pos_idx: usize,
        pass_tbl: &RulesPassableTable,
    ) -> CachedNarrows {
        let explored = &g.players[pid].explored;
        let tiles = g.map.tiles.values().as_slice();
        let tile = &tiles[pos_idx];
        if !pass_tbl.is_passable(tile) || !explored.contains(&pos) {
            return CachedNarrows {
                land: 0.0,
                sea: 0.0,
            };
        }
        // ⚠ Fog-honest: unknown ground reads as a wall to both floods below,
        // so a tile whose own ring is not charted would be called a pass by
        // the fog alone. Every edge of the explored map is such a tile.
        if !g
            .map
            .neighbor_indices(pos_idx)
            .as_slice()
            .iter()
            .all(|&nb| explored.contains(&tiles[nb as usize].pos))
        {
            return CachedNarrows {
                land: 0.0,
                sea: 0.0,
            };
        }
        if pass_tbl.is_water(tile) {
            // ⚠ Water a ship cannot enter is not sea. `data/features.json` marks
            // `ice` impassable and it sits on ocean, so a sea membership that
            // asked only `is_water` would read the polar cap as open water and
            // call every gap in it a strait.
            let sea = |t: &crate::world::Tile| {
                pass_tbl.is_water(t) && pass_tbl.is_passable(t) && explored.contains(&t.pos)
            };
            return CachedNarrows {
                land: 0.0,
                sea: Self::gate_detour_with_tile(g, pos, sea),
            };
        }
        let land = |t: &crate::world::Tile| {
            !pass_tbl.is_water(t) && pass_tbl.is_passable(t) && explored.contains(&t.pos)
        };
        CachedNarrows {
            land: Self::gate_detour_with_tile(g, pos, land),
            sea: 0.0,
        }
    }

    fn gate_detour_with_tile(
        g: &Game,
        pos: Pos,
        member: impl Fn(&crate::world::Tile) -> bool,
    ) -> f64 {
        let sides = Self::arcs_around_with_tile(g, pos, &member);
        if sides.len() < 2 {
            return 0.0;
        }
        // The old pair test read distances from each side to the later
        // sides that reached MIN_BODY. Visit those later sides first so
        // each search has just the destinations that can affect the score.
        struct GateDetourScratch {
            seen_gen: Vec<u32>,
            gen: u32,
            queue: Vec<(usize, i32)>,
        }
        thread_local! {
            static GATE_DETOUR_SCRATCH: std::cell::RefCell<GateDetourScratch> =
                const {
                    std::cell::RefCell::new(GateDetourScratch {
                        seen_gen: Vec::new(),
                        gen: 0,
                        queue: Vec::new(),
                    })
                };
        }
        let mut qualified = Neighbors::new();
        let tiles = g.map.tiles.values().as_slice();
        GATE_DETOUR_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_gen.len() < tiles.len() {
                scratch.seen_gen.resize(tiles.len(), 0);
            }
            let mut worst = 0.0f64;
            for &side in sides.iter().rev() {
                let Some(start) = g.map.tiles.index_of(side) else {
                    continue;
                };
                scratch.gen = scratch.gen.wrapping_add(1);
                if scratch.gen == 0 {
                    scratch.seen_gen.fill(0);
                    scratch.gen = 1;
                }
                let gen = scratch.gen;
                scratch.seen_gen[start] = gen;
                scratch.queue.clear();
                scratch.queue.push((start, 0));
                let mut head = 0;
                let mut found = 0;
                let mut farthest = 0;
                while head < scratch.queue.len() {
                    if scratch.queue.len() >= MIN_BODY && found == qualified.len() {
                        break;
                    }
                    let (at, steps) = scratch.queue[head];
                    head += 1;
                    for &index in g.map.neighbor_indices(at).as_slice() {
                        let index = index as usize;
                        if scratch.seen_gen[index] == gen {
                            continue;
                        }
                        // Membership and the window depend only on this tile,
                        // including for a rejected tile reached from many sides.
                        scratch.seen_gen[index] = gen;
                        let nb_tile = &tiles[index];
                        let next = nb_tile.pos;
                        if next == pos
                            || g.wdist_capped(next, pos, WINDOW) > WINDOW
                            || !member(nb_tile)
                        {
                            continue;
                        }
                        scratch.queue.push((index, steps + 1));
                        if qualified.contains(&next) {
                            found += 1;
                            farthest = steps + 1;
                        }
                    }
                }
                if scratch.queue.len() < MIN_BODY {
                    continue;
                }
                // First arrivals in a breadth-first search are shortest paths.
                // The last destination reached is the farthest. An unreachable
                // destination already gives the largest possible penalty.
                if found < qualified.len() || farthest as f64 - 2.0 >= CUT_DETOUR {
                    return CUT_DETOUR;
                }
                worst = worst.max(farthest as f64 - 2.0);
                qualified.push(side);
            }
            if worst < MIN_DETOUR {
                0.0
            } else {
                worst
            }
        })
    }

    fn arcs_around_with_tile(
        g: &Game,
        pos: Pos,
        member: &impl Fn(&crate::world::Tile) -> bool,
    ) -> Neighbors {
        let mut ring = g.nbrs(pos);
        ring.sort_unstable();
        let mut left = [false; 6];
        for (i, &at) in ring.iter().enumerate() {
            left[i] = (i == 0 || ring[i - 1] != at) && g.map.get(at).is_some_and(member);
        }
        // In position order the first remaining tile is necessarily the
        // smallest in its connected group, even across the wrap seam.
        let mut sides = Neighbors::new();
        for (i, &first) in ring.iter().enumerate() {
            if !left[i] {
                continue;
            }
            sides.push(first);
            let mut group = Neighbors::new();
            group.push(first);
            let mut head = 0;
            while head < group.len() {
                let at = group[head];
                head += 1;
                for j in i + 1..ring.len() {
                    if left[j] && g.wdist_capped(at, ring[j], 1) == 1 {
                        left[j] = false;
                        group.push(ring[j]);
                    }
                }
            }
        }
        sides
    }

    /// Whether anybody else could use a passage here: an explored foreign
    /// city or barbarian camp within [`CLAIM_RIVAL_RANGE`]. Read through our
    /// own exploration, so an unmet empire behind the fog does not make us
    /// spend Gold.
    fn a_rival_can_use(g: &Game, pid: usize, pos: Pos) -> bool {
        let explored = &g.players[pid].explored;
        g.cities.values().any(|city| {
            city.owner != pid
                && explored.contains(&city.pos)
                && g.wdist(city.pos, pos) <= CLAIM_RIVAL_RANGE
        }) || g
            .barb_camps
            .keys()
            .any(|camp| explored.contains(camp) && g.wdist(*camp, pos) <= CLAIM_RIVAL_RANGE)
    }

    // ------------------------------------------------------------------
    // chokepoint-siting
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // canal-city
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // chokepoint-claim
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // encampment-seals-the-pass
    // ------------------------------------------------------------------

    /// Whether any explored foreign city or barbarian camp lies close enough
    /// to `city_pos` that an owned plot of that city (up to ring 5) could
    /// satisfy [`Self::a_rival_can_use`]. Cheap early exit for interior cities.
    fn city_has_rival_near_pass(g: &Game, pid: usize, city_pos: Pos) -> bool {
        let max_city_dist = CLAIM_RIVAL_RANGE + 5;
        let explored = &g.players[pid].explored;
        g.cities.values().any(|city| {
            city.owner != pid
                && explored.contains(&city.pos)
                && g.wdist(city.pos, city_pos) <= max_city_dist
        }) || g
            .barb_camps
            .keys()
            .any(|camp| explored.contains(camp) && g.wdist(*camp, city_pos) <= max_city_dist)
    }

    /// `Game::producible_items` keeps only two fresh sites per district ranked
    /// by raw yield total; for zero-yield districts like Encampment that means
    /// the two lowest `(q, r)` plots, silently dropping frontier pass tiles
    /// before `district_production_value` can score them. When
    /// `encampment-seals-the-pass` is armed and an Encampment-family district
    /// is already offered, admit every legal owned frontier pass site
    /// (`narrows_land_sea_at >= MIN_DETOUR` and within rival range) so it can
    /// compete in the production menu.
    pub(super) fn encampment_pass_expand_menu(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        items: &mut Vec<crate::game::Item>,
    ) {
        if !self.encampment_seals_the_pass {
            return;
        }
        let Some(district) = items.iter().find_map(|item| match item {
            crate::game::Item::District { district, .. }
                if g.district_family(*district) == crate::name!("encampment") =>
            {
                Some(*district)
            }
            _ => None,
        }) else {
            return;
        };
        let Some(city) = g.cities.get(&cid) else {
            return;
        };
        if !Self::city_has_rival_near_pass(g, pid, city.pos) {
            return;
        }
        let sites = g.district_sites(cid, district);
        if sites.len() <= 2 {
            return;
        }
        for pos in sites {
            let item = crate::game::Item::District { district, pos };
            if items.contains(&item)
                || !Self::a_rival_can_use(g, pid, pos)
                || self.narrows_land_sea_at(g, pid, pos).0 < MIN_DETOUR
                || !g.can_produce(pid, cid, &item)
            {
                continue;
            }
            items.push(item);
        }
    }

    /// Whether an explored city belonging to a major civilization we are
    /// actively at war with lies within [`CLAIM_RIVAL_RANGE`] of `pos`.
    fn a_war_major_can_use(g: &Game, pid: usize, pos: Pos) -> bool {
        let explored = &g.players[pid].explored;
        g.cities.values().any(|city| {
            city.owner != pid
                && !g.players[city.owner].is_minor
                && !g.players[city.owner].is_barbarian
                && g.is_at_war(pid, city.owner)
                && explored.contains(&city.pos)
                && g.wdist(city.pos, pos) <= CLAIM_RIVAL_RANGE
        })
    }

    /// Idle-queue claim for `encampment-seals-the-pass`: during delegated turns
    /// (before `advanced_production` takes over after specialization), a walled
    /// frontier city at war with a major rival whose explored city lies within
    /// [`CLAIM_RIVAL_RANGE`] of an owned legal Encampment pass tile
    /// (`narrows_land_sea_at >= MIN_DETOUR`, read via `district_sites` so
    /// `producible_items`'s 2-tile `(q, r)` cap never hides it) seals the pass
    /// once core claims have run and its queue is still idle. Defensive wall
    /// and emergency-unit writers still run after and retain precedence.
    pub(super) fn claim_encampment_seals_the_pass(&mut self, g: &mut Game, pid: usize) {
        if !self.encampment_seals_the_pass || !Self::at_war_with_a_major(g, pid) {
            return;
        }
        let district = crate::ai::BasicAi::civ_district(g, pid, "encampment");
        let Some(spec) = g.rules.districts.get(district) else {
            return;
        };
        let unlocked = spec
            .tech
            .as_ref()
            .is_none_or(|t| g.players[pid].techs.contains(t))
            && spec
                .civic
                .as_ref()
                .is_none_or(|c| g.players[pid].civics.contains(c));
        if !unlocked {
            return;
        }
        let city_ids = g.player_city_ids(pid);
        let city_count = city_ids.len();
        let military = self.counts(g, pid).military;
        if military < city_count.max(2) {
            return;
        }
        let wall_upgrades = [
            crate::name!("walls"),
            crate::name!("medieval_walls"),
            crate::name!("renaissance_walls"),
        ];
        for cid in city_ids {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            if !city.queue.is_empty()
                || city.hp < super::CITY_MAX_HP
                || city.wall_hp <= 0
                || city.wall_hp < g.city_max_wall_hp(city)
                || !Self::city_has_rival_near_pass(g, pid, city.pos)
            {
                continue;
            }
            if wall_upgrades
                .iter()
                .any(|&building| g.can_produce(pid, cid, &crate::game::Item::Building { building }))
            {
                continue;
            }
            let city_pos = city.pos;
            let enemy_at_doorstep = g.units.values().any(|enemy| {
                let spec = &g.rules.units[enemy.kind];
                enemy.owner != pid
                    && enemy.hp > 0
                    && g.is_at_war(pid, enemy.owner)
                    && spec.class == "military"
                    && g.unit_visible_to(enemy.id, pid)
                    && g.wdist(enemy.pos, city_pos) <= 3
            });
            if enemy_at_doorstep {
                continue;
            }
            let capital_missing_core = city.is_capital
                && city_count >= 2
                && !city.districts.keys().any(|&d| {
                    matches!(g.district_family(d).as_str(), "campus" | "industrial_zone")
                });
            let min_pass = if capital_missing_core {
                CAPITAL_WAR_PASS_MIN_DETOUR
            } else {
                WAR_PASS_MIN_DETOUR
            };
            let sites = g.district_sites(cid, district);
            let best_pass = sites
                .into_iter()
                .filter_map(|pos| {
                    if !Self::a_war_major_can_use(g, pid, pos) {
                        return None;
                    }
                    let pass = self.narrows_land_sea_at(g, pid, pos).0;
                    if pass < min_pass {
                        return None;
                    }
                    let item = crate::game::Item::District { district, pos };
                    if !g.can_produce(pid, cid, &item) {
                        return None;
                    }
                    let rival_dist = g
                        .cities
                        .values()
                        .filter(|other| {
                            other.owner != pid
                                && !g.players[other.owner].is_minor
                                && !g.players[other.owner].is_barbarian
                                && g.is_at_war(pid, other.owner)
                                && g.players[pid].explored.contains(&other.pos)
                        })
                        .map(|other| g.wdist(other.pos, pos))
                        .min()
                        .unwrap_or(i32::MAX);
                    Some((
                        pass,
                        std::cmp::Reverse(rival_dist),
                        std::cmp::Reverse(pos),
                        pos,
                        item,
                    ))
                })
                .max_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
            let Some((pass, _, _, pos, item)) = best_pass else {
                continue;
            };
            let prod = g.city_yields(cid).production.max(1.0);
            let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
            if turns > 12.0 {
                continue;
            }
            if g.apply(
                pid,
                &crate::game::Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                let city_name = g.cities[&cid].name.clone();
                think!(self.journal(), Military, Decision,
                    "{} seals the frontier pass at {:?} with {}", city_name, pos, district;
                    "encampment-seals-the-pass: {:.1}-step chokepoint detour on an active major war front ({:.1} turns)",
                    pass, turns; pos);
            }
        }
    }

    /// What an Encampment on this plot is worth as a permanent wall. Zero
    /// with the gene off and for every other district family.
    pub(super) fn encampment_seal_bonus(
        &self,
        g: &Game,
        pid: usize,
        family: &str,
        pos: Pos,
    ) -> f64 {
        if !self.encampment_seals_the_pass || family != "encampment" {
            return 0.0;
        }
        let pass = self.narrows_land_sea_at(g, pid, pos).0;
        if pass < MIN_DETOUR || !Self::a_rival_can_use(g, pid, pos) {
            return 0.0;
        }
        let scale = (pass / CUT_DETOUR).min(1.0);
        let city_walled = g
            .map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| city.wall_hp > 0 || g.city_max_wall_hp(city) > 0);
        if pass >= WAR_PASS_MIN_DETOUR && city_walled && Self::a_war_major_can_use(g, pid, pos) {
            WAR_ENCAMPMENT_SEAL_VALUE * scale
        } else {
            ENCAMPMENT_SEAL_VALUE * scale
        }
    }

    // ------------------------------------------------------------------
    // chokepoint-garrison
    // ------------------------------------------------------------------
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::{AdvancedAi, GrandStrategy, StrategicPlan};
    use super::*;
    use crate::game::{Game, Item};
    use crate::hex;

    fn at(col: i32, row: i32) -> Pos {
        hex::offset_to_axial(col, row)
    }

    /// Flat grassland map split vertically by a mountain wall at `wall_col`,
    /// with a single one-tile pass at `(wall_col, gap_row)`.
    fn mountain_pass_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_full(2, 28, 18, 717_001, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let wall_col = 15;
        let gap_row = 10;
        let pass = at(wall_col, gap_row);
        for row in 0..g.map.height {
            let pos = at(wall_col, row);
            if pos != pass {
                if let Some(tile) = g.map.tiles.get_mut(&pos) {
                    tile.terrain = crate::name!("mountain");
                }
            }
        }
        // Found our city west of the wall so many lower-(q,r) owned tiles sit
        // behind the city while the frontier mountain pass sits east at higher
        // coordinates, ensuring `producible_items`'s top-2 (q,r) shortlist
        // drops the pass tile.
        let home = at(13, 10);
        let cid = g.found_city_for(0, home, None);
        // Rival city east of the pass within CLAIM_RIVAL_RANGE.
        let rival = at(19, 10);
        g.found_city_for(1, rival, None);

        g.players[0].techs.insert(crate::name!("bronze_working"));
        g.players[0].explored.extend(g.map.tiles.keys().copied());

        // Own the full ring-2 disk around home (including the mountain pass).
        let owned: Vec<Pos> = g
            .wdisk(home, 2)
            .into_iter()
            .filter(|pos| g.map.get(*pos).is_some())
            .collect();
        for &pos in &owned {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.owner_city = Some(cid);
            }
        }
        {
            let city = g.cities.get_mut(&cid).unwrap();
            city.pop = 4;
            city.owned_tiles = owned;
        }
        (g, cid, pass)
    }

    #[cfg(any())]
    fn encampment_seals_the_pass_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("encampment-seals-the-pass", |ai| {
            ai.encampment_seals_the_pass
        });
    }

    #[cfg(any())]
    fn owned_frontier_pass_survives_encampment_menu_pruning_and_triggers_seal_bonus() {
        let (g, cid, pass) = mountain_pass_fixture();
        let pass_item = Item::District {
            district: crate::name!("encampment"),
            pos: pass,
        };
        assert!(
            g.can_produce(0, cid, &pass_item),
            "the owned frontier mountain pass must be a legal Encampment site"
        );
        let base_menu = g.producible_items(0, cid);
        let base_encampments: Vec<Pos> = base_menu
            .iter()
            .filter_map(|item| match item {
                Item::District { district, pos } if *district == "encampment" => Some(*pos),
                _ => None,
            })
            .collect();
        assert_eq!(
            base_encampments.len(),
            2,
            "producible_items shortlists only 2 fresh Encampment tiles"
        );
        assert!(
            !base_encampments.contains(&pass),
            "fixture must reproduce producible_items dropping higher-(q,r) pass {pass:?}: offered {base_encampments:?}"
        );

        let control = AdvancedAi::new();
        let mut control_menu = base_menu.clone();
        control.encampment_pass_expand_menu(&g, 0, cid, &mut control_menu);
        assert_eq!(
            control_menu, base_menu,
            "with encampment-seals-the-pass off, menu expansion is a strict no-op"
        );

        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        assert!(
            treated.narrows_land_sea_at(&g, 0, pass).0 >= MIN_DETOUR,
            "frontier gap must read as a land pass >= MIN_DETOUR"
        );
        assert!(
            treated.encampment_seal_bonus(&g, 0, "encampment", pass) > 0.0,
            "frontier pass must earn a positive encampment_seal_bonus"
        );

        let mut treated_menu = base_menu;
        treated.encampment_pass_expand_menu(&g, 0, cid, &mut treated_menu);
        assert!(
            treated_menu.contains(&pass_item),
            "owned frontier pass tile must survive Encampment candidate pruning"
        );
        assert!(
            treated_menu.iter().all(|item| g.can_produce(0, cid, item)),
            "every expanded candidate must be strictly legal"
        );

        let plan = StrategicPlan {
            strategy: GrandStrategy::Conquest,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 2,
            assessed_turn: g.turn,
        };
        let counts = treated.counts(&g, 0);
        let pass_score = treated.production_value(&g, 0, cid, &pass_item, &plan, &counts);
        for &other_pos in &base_encampments {
            let other_item = Item::District {
                district: crate::name!("encampment"),
                pos: other_pos,
            };
            let other_score = treated.production_value(&g, 0, cid, &other_item, &plan, &counts);
            assert!(
                pass_score > other_score,
                "pass Encampment at {pass:?} ({pass_score:.1}) must outscore non-pass tile {other_pos:?} ({other_score:.1})"
            );
        }
    }

    #[cfg(any())]
    fn resite_bulldozing_districts_keeps_pass_sealing_encampment_on_the_pass() {
        let (mut g, cid, pass) = mountain_pass_fixture();
        g.map.tiles.get_mut(&pass).unwrap().improvement = Some(crate::name!("farm"));
        let mut ai = AdvancedAi::new();
        ai.enable_encampment_seals_the_pass();
        ai.enable_districts_price_the_improvement();
        ai.snapshot_bulldoze_sites(&g, 0);
        let pass_item = Item::District {
            district: crate::name!("encampment"),
            pos: pass,
        };
        g.apply(
            0,
            &crate::game::Action::Produce {
                city: cid,
                item: pass_item.clone(),
            },
        )
        .expect("place Encampment on pass");
        ai.resite_bulldozing_districts(&mut g, 0);
        assert_eq!(
            g.cities[&cid].queue.first(),
            Some(&pass_item),
            "districts-price-the-improvement must not move a pass-sealing Encampment off its frontier gate"
        );
    }

    #[cfg(any())]
    fn wartime_idle_frontier_city_claims_pass_sealing_encampment_when_walled() {
        let (mut g, cid, pass) = mountain_pass_fixture();
        g.game_speed = crate::setup::GameSpeed::Online;
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        g.cities.get_mut(&cid).unwrap().wall_hp = 100;
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("walls"));
        g.cities
            .get_mut(&cid)
            .unwrap()
            .buildings
            .push(crate::name!("water_mill"));
        // Standing army meets the readiness floor (n_cities + 2 = 3).
        let home = g.cities[&cid].pos;
        for pos in [home, at(12, 10), at(12, 9)] {
            g.spawn_unit("archer", 0, pos);
        }

        let mut control = AdvancedAi::new();
        control.claim_encampment_seals_the_pass(&mut g, 0);
        assert!(
            g.cities[&cid].queue.is_empty(),
            "control with gene off must leave the idle queue untouched"
        );

        // If an enemy military unit is already within 3 hexes (immediate
        // siege doorstep), yield the queue to emergency defenders instead of
        // starting a multi-turn district.
        let raider = g.spawn_unit("swordsman", 1, at(16, 10));
        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        treated.claim_encampment_seals_the_pass(&mut g, 0);
        assert!(
            g.cities[&cid].queue.is_empty(),
            "must not preempt emergency units when hostile soldiers are within 3 hexes"
        );
        g.remove_unit(raider);

        // If a wall upgrade (medieval_walls) is buildable, let walls upgrade first.
        g.players[0].techs.insert(crate::name!("castles"));
        treated.claim_encampment_seals_the_pass(&mut g, 0);
        assert!(
            g.cities[&cid].queue.is_empty(),
            "must not preempt an available wall-tier upgrade"
        );
        g.players[0].techs.remove(&crate::name!("castles"));

        treated.claim_encampment_seals_the_pass(&mut g, 0);
        assert_eq!(
            g.cities[&cid].queue.first(),
            Some(&Item::District {
                district: crate::name!("encampment"),
                pos: pass,
            }),
            "walled frontier city at major war with standing army and clear doorstep must seal the owned mountain pass"
        );
    }
}
