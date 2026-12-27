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
use crate::per_rules::PerRules;
use crate::{think, Pos};
use std::rc::Rc;
use std::sync::Arc;

/// Every question about a chokepoint is asked inside this many tiles of it.
/// Six is two Settler turns of walking and rather more than the three rings a
/// city can ever own, so a detour longer than the window is one nothing this
/// controller was going to walk around anyway.
const WINDOW: i32 = 6;
/// What a gate is worth when its two sides do not reconnect inside the
/// window: the detour is at least twice the window, and the scale tops out
/// here. ⚠ Deliberately NOT infinity — a bounded scan cannot prove a cut,
/// only that the way round is long.
#[allow(non_snake_case)]
#[inline(always)]
fn CUT_DETOUR() -> f64 { crate::ai::knobs::f(398, 14.0) }
/// Closing a tile has to cost a mover at least this many extra steps before
/// the tile is a gate at all. Two tiles of detour is a bend in the road.
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_DETOUR() -> f64 { crate::ai::knobs::f(1024, 3.0) }
/// A side smaller than this inside the window is a pond, a spur or a dead
/// end — not somewhere anything comes from, and not worth sealing off.
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_BODY() -> usize { crate::ai::knobs::z(1018, 8) }

/// A passage nobody else can reach is scenery. Somebody else's city or camp
/// has to be within this many tiles of the tile before its closure is worth
/// Gold.
#[allow(non_snake_case)]
#[inline(always)]
fn CLAIM_RIVAL_RANGE() -> i32 { crate::ai::knobs::i(304, 12) }

/// A gate worth the whole [`CUT_DETOUR`], on `production_value`'s district
/// scale (a first Government Plaza is 420, the Conquest Encampment 170).
#[allow(non_snake_case)]
#[inline(always)]
fn ENCAMPMENT_SEAL_VALUE() -> f64 { crate::ai::knobs::f(613, 180.0) }

/// Wartime frontier gate value when an explored city of a major rival we are
/// actively at war with lies within [`CLAIM_RIVAL_RANGE`] of a strong pass
/// (`>= WAR_PASS_MIN_DETOUR`) and this city already carries walls. Priced on
/// `production_value`'s `(7 + turns)` scale (~1,200 raw => ~90-110 final score)
/// so a walled frontier city seals an active invasion corridor ahead of
/// routine fillers/projects while still yielding to walls, emergency
/// defenders, and core survival priorities.
#[allow(non_snake_case)]
#[inline(always)]
fn WAR_ENCAMPMENT_SEAL_VALUE() -> f64 { crate::ai::knobs::f(1848, 1_200.0) }

/// Minimum detour steps for a frontier pass to earn the elevated wartime seal
/// bonus (filters out shallow 3-step bends while firing on real passes).
#[allow(non_snake_case)]
#[inline(always)]
fn WAR_PASS_MIN_DETOUR() -> f64 { crate::ai::knobs::f(1852, 4.0) }
/// Stronger detour bar before a multi-city capital spends a scarce district
/// slot on an Encampment ahead of its core Campus/Industrial Zone.
#[allow(non_snake_case)]
#[inline(always)]
fn CAPITAL_WAR_PASS_MIN_DETOUR() -> f64 { crate::ai::knobs::f(259, 8.0) }
/// Minimum detour steps for pre-war frontier pass sealing and ring-2/3
/// frontier chokepoint tile buyouts. Six extra steps filters out minor bends
/// and targets genuine narrow mountain corridors.
#[allow(non_snake_case)]
#[inline(always)]
fn PREWAR_PASS_MIN_DETOUR() -> f64 { crate::ai::knobs::f(1251, 6.0) }
/// Elevated Encampment seal bonus on a walled non-capital frontier pass facing
/// a pre-war hostile/denounced or overwhelming neighbor.
#[allow(non_snake_case)]
#[inline(always)]
fn PREWAR_ENCAMPMENT_SEAL_VALUE() -> f64 { crate::ai::knobs::f(1250, 700.0) }
/// Rival-to-ours military power ratio for an overwhelming pre-war neighbor.
#[allow(non_snake_case)]
#[inline(always)]
fn PREWAR_PASS_POWER_RATIO() -> f64 { crate::ai::knobs::f(1253, 2.0) }
/// Minimum absolute rival military power before [`PREWAR_PASS_POWER_RATIO`]
/// counts as overwhelming (ignores trivial early Scout power).
#[allow(non_snake_case)]
#[inline(always)]
fn PREWAR_PASS_MIN_RIVAL_POWER() -> f64 { crate::ai::knobs::f(1252, 60.0) }
/// Maximum hex distance from a pass tile to a visible non-recon military unit
/// of a threatening pre-war major when their city sits past `CLAIM_RIVAL_RANGE`
/// or still in fog.
#[allow(non_snake_case)]
#[inline(always)]
fn PREWAR_PASS_TROOP_RANGE() -> i32 { crate::ai::knobs::i(1254, 8) }
/// Maximum build turns for a pass-sealing Encampment claim.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_ENCAMPMENT_MAX_TURNS() -> f64 { crate::ai::knobs::f(1176, 12.0) }
/// Maximum estimated Encampment build turns for buying an unowned ring-2/3
/// frontier pass tile ahead of sealing it.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_BUYOUT_MAX_TURNS() -> f64 { crate::ai::knobs::f(1175, 15.0) }
/// Maximum Standard-speed Gold price for a ring-2/3 frontier pass tile buyout.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_BUYOUT_MAX_BASE_COST() -> f64 { crate::ai::knobs::f(1174, 200.0) }
/// Minimum detour steps for the targeted wartime ring-2/3 chokepoint tile
/// buyout window (major mountain corridors only).
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn WARTIME_MAJOR_PASS_MIN_DETOUR() -> f64 { crate::ai::knobs::f(1839, 10.0) }
/// Minimum friendly land military defenders near a frontier city (`<= 5` hexes)
/// before the strictly-safe wartime buyout window may fire.
#[allow(non_snake_case)]
#[inline(always)]
fn WARTIME_BUYOUT_MIN_LOCAL_DEFENDERS() -> usize { crate::ai::knobs::z(1838, 2) }
#[allow(non_snake_case)]
#[inline(always)]
fn WARTIME_BUYOUT_DEFENDER_RADIUS() -> i32 { crate::ai::knobs::i(1837, 5) }
/// Remaining build turns within which a placed pass-sealing Encampment is held
/// to completion while hostile/overwhelming troops remain visible or at war.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_PERSIST_FINISH_TURNS() -> f64 { crate::ai::knobs::f(1178, 3.0) }
/// Recent attack window (turns) within which a city yields its queue to
/// immediate defense rather than resuming a pass-sealing Encampment.
#[allow(non_snake_case)]
#[inline(always)]
fn PASS_PERSIST_ATTACK_MEMORY() -> u32 { crate::ai::knobs::u(1177, 4) }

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
    terrain_flags: Vec<u8>,
    feature_impassable: Vec<bool>,
}

impl RulesPassableTable {
    fn for_rules(rules: &Arc<crate::rules::Rules>) -> Rc<Self> {
        thread_local! {
            static TABLES: PerRules<Rc<RulesPassableTable>> = const { PerRules::new() };
        }
        TABLES.with(|kept| kept.get(rules, |rules| Rc::new(Self::build(rules))))
    }

    fn build(rules: &crate::rules::Rules) -> Self {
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
        Self {
            terrain_flags,
            feature_impassable,
        }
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
                    if scratch.queue.len() >= MIN_BODY() && found == qualified.len() {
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
                if scratch.queue.len() < MIN_BODY() {
                    continue;
                }
                // First arrivals in a breadth-first search are shortest paths.
                // The last destination reached is the farthest. An unreachable
                // destination already gives the largest possible penalty.
                if found < qualified.len() || farthest as f64 - 2.0 >= CUT_DETOUR() {
                    return CUT_DETOUR();
                }
                worst = worst.max(farthest as f64 - 2.0);
                qualified.push(side);
            }
            if worst < MIN_DETOUR() {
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
                && g.wdist(city.pos, pos) <= CLAIM_RIVAL_RANGE()
        }) || g
            .barb_camps
            .keys()
            .any(|camp| explored.contains(camp) && g.wdist(*camp, pos) <= CLAIM_RIVAL_RANGE())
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

    /// Whether a met major civilization at peace with `pid` is either
    /// explicitly hostile/denounced (at parity+ power) or carries overwhelming
    /// military power (`>= 2x` ours and `>= 60`). Returned as
    /// `Some(explicitly_hostile)` so callers require visible troops massing
    /// outside the pass when the neighbor is merely neutral.
    fn prewar_major_threat_kind(g: &Game, pid: usize, other_pid: usize) -> Option<bool> {
        let other = g.players.get(other_pid)?;
        if other_pid == pid
            || !other.alive
            || !other.is_major()
            || !g.has_met(pid, other_pid)
            || g.is_at_war(pid, other_pid)
            || g.are_friends(pid, other_pid)
            || g.are_allied(pid, other_pid)
        {
            return None;
        }
        let observed = other
            .observed_diplomatic_state
            .get(&pid)
            .map(String::as_str);
        if matches!(observed, Some("FRIENDLY" | "DECLARED_FRIEND" | "ALLIED")) {
            return None;
        }
        let rel_state = g.relationship_state(other_pid, pid);
        if rel_state == "friendly" {
            return None;
        }
        let ours = g.military_power(pid).max(1.0);
        let theirs = g.military_power(other_pid);
        let overwhelming =
            theirs >= PREWAR_PASS_POWER_RATIO() * ours && theirs >= PREWAR_PASS_MIN_RIVAL_POWER();
        let denounced = other
            .denounced_until
            .get(&pid)
            .is_some_and(|until| *until > g.turn)
            || g.players[pid]
                .denounced_until
                .get(&other_pid)
                .is_some_and(|until| *until > g.turn);
        let explicitly_hostile = denounced
            || matches!(observed, Some("DENOUNCED" | "UNFRIENDLY"))
            || matches!(rel_state, "denounced" | "unfriendly");
        if explicitly_hostile && theirs >= ours {
            Some(true)
        } else if overwhelming {
            Some(false)
        } else {
            None
        }
    }

    fn is_threatening_prewar_major(g: &Game, pid: usize, other_pid: usize) -> bool {
        Self::prewar_major_threat_kind(g, pid, other_pid).is_some()
    }

    /// Nearest threatening pre-war major (`(rival_pid, distance)`) able to
    /// march through `pos`. An explicitly hostile/denounced rival qualifies
    /// via either an explored city within [`CLAIM_RIVAL_RANGE`] or visible
    /// troops within [`PREWAR_PASS_TROOP_RANGE`]; a neutral overwhelming
    /// (`>= 2x`) neighbor qualifies only when its visible non-recon military
    /// units are actually massing within [`PREWAR_PASS_TROOP_RANGE`] of the
    /// pass (preserving zero impact on peaceful neutral boards). Fog-honest.
    fn prewar_major_threat_for_pass(g: &Game, pid: usize, pos: Pos) -> Option<(usize, i32)> {
        let explored = &g.players[pid].explored;
        let mut best: Option<(i32, usize)> = None;
        for other in &g.players {
            let Some(explicitly_hostile) = Self::prewar_major_threat_kind(g, pid, other.id) else {
                continue;
            };
            let troop_dist = g
                .units
                .values()
                .filter(|unit| {
                    let spec = &g.rules.units[unit.kind];
                    unit.owner == other.id
                        && unit.hp > 0
                        && spec.class == "military"
                        && spec.promotion_class != "recon"
                        && spec.domain.as_deref().is_none_or(|d| d == "land")
                        && g.unit_visible_to(unit.id, pid)
                        && g.wdist(unit.pos, pos) <= PREWAR_PASS_TROOP_RANGE()
                })
                .map(|unit| g.wdist(unit.pos, pos))
                .min();
            let city_dist = if explicitly_hostile {
                g.cities
                    .values()
                    .filter(|city| {
                        city.owner == other.id
                            && explored.contains(&city.pos)
                            && g.wdist(city.pos, pos) <= CLAIM_RIVAL_RANGE()
                    })
                    .map(|city| g.wdist(city.pos, pos))
                    .min()
            } else {
                None
            };
            let dist = match (city_dist, troop_dist) {
                (Some(a), Some(b)) => a.min(b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => continue,
            };
            if best.is_none_or(|(old_dist, old_id)| (dist, other.id) < (old_dist, old_id)) {
                best = Some((dist, other.id));
            }
        }
        best.map(|(dist, rival)| (rival, dist))
    }

    /// Whether an explored foreign city/camp OR a visible non-recon military
    /// unit of a threatening pre-war or at-war major sits near `city_pos`.
    /// Cheap early exit for interior cities.
    fn city_has_pass_threat_nearby(g: &Game, pid: usize, city_pos: Pos) -> bool {
        if Self::city_has_rival_near_pass(g, pid, city_pos) {
            return true;
        }
        let max_troop_dist = PREWAR_PASS_TROOP_RANGE() + 5;
        g.units.values().any(|unit| {
            let spec = &g.rules.units[unit.kind];
            unit.owner != pid
                && unit.hp > 0
                && spec.class == "military"
                && spec.promotion_class != "recon"
                && spec.domain.as_deref().is_none_or(|d| d == "land")
                && ((g.players[unit.owner].is_major() && g.is_at_war(pid, unit.owner))
                    || Self::is_threatening_prewar_major(g, pid, unit.owner))
                && g.unit_visible_to(unit.id, pid)
                && g.wdist(unit.pos, city_pos) <= max_troop_dist
        })
    }

    /// Whether an unowned ring-2/3 plot `pos` could legally host `district`
    /// (Encampment-family) once bought by `cid`, mirroring `Game::district_sites`
    /// without mutating the board.
    fn unowned_plot_can_place_encampment(
        g: &Game,
        pid: usize,
        cid: u32,
        district: crate::name::Name,
        pos: Pos,
    ) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let Some(tile) = g.map.get(pos) else {
            return false;
        };
        if !g.blocked_districts.is_empty()
            && g.blocked_districts
                .get(&cid)
                .is_some_and(|blocked| blocked.contains(&district))
        {
            return false;
        }
        if tile.flooded
            || tile.district.is_some()
            || tile.is_a_building_site()
            || tile.wonder.is_some()
            || tile.improvement == Some(crate::name!("national_park"))
            || !g.rules.is_passable(tile)
            || g.rules.is_water(tile)
        {
            return false;
        }
        // Do not buy a tile an enemy military unit is currently occupying.
        if g.unit_ids_at(pos).iter().any(|id| {
            let unit = &g.units[id];
            unit.owner != pid
                && unit.hp > 0
                && g.rules.units[unit.kind].class == "military"
                && g.unit_visible_to(*id, pid)
        }) {
            return false;
        }
        if !g.plot_fits_placement(pid, district, pos, city.pos) {
            return false;
        }
        let vietnam = g.players[pid].civ == "Vietnam";
        if let Some(feature) = tile.feature {
            if !vietnam {
                let needed = match feature.as_str() {
                    "forest" => Some(crate::name!("mining")),
                    "jungle" => Some(crate::name!("bronze_working")),
                    "marsh" => Some(crate::name!("irrigation")),
                    _ => None,
                };
                if needed.is_some_and(|tech| !g.players[pid].techs.contains(&tech)) {
                    return false;
                }
            }
        }
        !g.plot_is_never_cleared(pid, tile)
    }

    /// Ring-2/3 frontier chokepoint tile buyout (`chokepoint-claim` +
    /// `encampment-seals-the-pass`): an Encampment is illegal on ring 1, so a
    /// narrow mountain pass (`>= 6.0`-step detour) in ring 2–3 often sits just
    /// outside initial city borders where `district_sites` and
    /// `encampment_pass_expand_menu` cannot see it. Buy one unowned ring-2/3
    /// pass tile facing an active major war or a threatening pre-war major
    /// whenever emergency defense Gold reserves remain intact and a walled
    /// frontier city has an open district slot and `<= 12` turns build time to
    /// seal it.
    pub(super) fn chokepoint_pass_tile_buyout(
        &self,
        g: &mut Game,
        pid: usize,
        reserve: f64,
    ) -> bool {
        if !self.encampment_seals_the_pass
            || self.base.minor
            || self.base.barb
            || !g.annexes_tiles_with_own_yields(pid)
        {
            return false;
        }
        let district = crate::ai::BasicAi::civ_district(g, pid, "encampment");
        let Some(spec) = g.rules.districts.get(district) else {
            return false;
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
            return false;
        }
        let at_war = g.at_war_with_a_major(pid);
        let has_prewar = g
            .players
            .iter()
            .any(|p| Self::is_threatening_prewar_major(g, pid, p.id));
        if !at_war && !has_prewar {
            return false;
        }
        let floor = reserve.max(self.watched_capital_defender_reserve(g, pid).max(0.0));
        let bank = g.players[pid].gold;
        if bank + f64::EPSILON <= floor {
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        let city_count = city_ids.len();
        if self.counts(g, pid).military < city_count.max(2) {
            return false;
        }
        let max_price = g.game_speed.scale(PASS_BUYOUT_MAX_BASE_COST());
        struct PassBuyoutPick {
            is_war: bool,
            pass: f64,
            rival_dist: std::cmp::Reverse<i32>,
            cost_centis: std::cmp::Reverse<i64>,
            cid_key: std::cmp::Reverse<u32>,
            pos_key: std::cmp::Reverse<Pos>,
            cid: u32,
            pos: Pos,
            cost: f64,
            ring: i32,
        }
        impl PassBuyoutPick {
            fn score_cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.is_war
                    .cmp(&other.is_war)
                    .then_with(|| self.pass.total_cmp(&other.pass))
                    .then_with(|| self.rival_dist.cmp(&other.rival_dist))
                    .then_with(|| self.cost_centis.cmp(&other.cost_centis))
                    .then_with(|| self.cid_key.cmp(&other.cid_key))
                    .then_with(|| self.pos_key.cmp(&other.pos_key))
            }
        }
        let mut best: Option<PassBuyoutPick> = None;
        for cid in city_ids {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let raising_walls = matches!(
                city.queue.first(),
                Some(crate::game::Item::Building { building })
                    if *building == crate::name!("walls")
            );
            let fortified_frontier = city.wall_hp > 0 || raising_walls;
            if city.hp < super::CITY_MAX_HP()
                || !fortified_frontier
                || !g.city_accepts_new_district_site(city, district)
                || !Self::city_has_pass_threat_nearby(g, pid, city.pos)
            {
                continue;
            }
            if city.queue.iter().any(|item| {
                matches!(
                    item,
                    crate::game::Item::District { district: d, .. }
                        if g.district_family(*d) == crate::name!("encampment")
                )
            }) {
                continue;
            }
            let city_pos = city.pos;
            let enemy_at_doorstep = g.units.values().any(|enemy| {
                let espec = &g.rules.units[enemy.kind];
                enemy.owner != pid
                    && enemy.hp > 0
                    && g.is_at_war(pid, enemy.owner)
                    && espec.class == "military"
                    && g.unit_visible_to(enemy.id, pid)
                    && g.wdist(enemy.pos, city_pos) <= 3
            });
            if enemy_at_doorstep {
                continue;
            }
            let is_capital = city.is_capital;
            if is_capital && !at_war {
                continue;
            }
            let capital_missing_core = is_capital
                && city_count >= 2
                && !city.districts.keys().any(|&d| {
                    matches!(g.district_family(d).as_str(), "campus" | "industrial_zone")
                });
            let prod = g.city_yields(cid).production.max(1.0);
            let dummy_item = crate::game::Item::District {
                district,
                pos: city_pos,
            };
            let est_turns = g.item_remaining_cost_for_city(pid, cid, &dummy_item) / prod;
            if est_turns > PASS_BUYOUT_MAX_TURNS() {
                continue;
            }
            // Do not buy another pass tile if this city already owns a strong
            // legal Encampment pass tile facing the threat.
            let already_owns_pass = g.district_sites(cid, district).into_iter().any(|pos| {
                let pass = self.narrows_land_sea_at(g, pid, pos).0;
                if pass < PREWAR_PASS_MIN_DETOUR() {
                    return false;
                }
                let war_ok = at_war && Self::a_war_major_can_use(g, pid, pos);
                let prewar_ok = !is_capital
                    && has_prewar
                    && Self::prewar_major_threat_for_pass(g, pid, pos).is_some();
                war_ok || prewar_ok
            });
            if already_owns_pass {
                continue;
            }
            for pos in g.wdisk(city_pos, 3) {
                let ring = g.wdist(city_pos, pos);
                if !(2..=3).contains(&ring) {
                    continue;
                }
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if cost > max_price + f64::EPSILON || bank + f64::EPSILON < floor + cost {
                    continue;
                }
                let pass = self.narrows_land_sea_at(g, pid, pos).0;
                if pass < PREWAR_PASS_MIN_DETOUR() {
                    continue;
                }
                let war_dist = if at_war && Self::a_war_major_can_use(g, pid, pos) {
                    if capital_missing_core && pass < CAPITAL_WAR_PASS_MIN_DETOUR() {
                        None
                    } else {
                        Some(
                            g.cities
                                .values()
                                .filter(|other| {
                                    other.owner != pid
                                        && g.players[other.owner].is_major()
                                        && g.is_at_war(pid, other.owner)
                                        && g.players[pid].explored.contains(&other.pos)
                                })
                                .map(|other| g.wdist(other.pos, pos))
                                .min()
                                .unwrap_or(i32::MAX),
                        )
                    }
                } else {
                    None
                };
                let prewar_dist = if war_dist.is_none() && !is_capital && has_prewar {
                    Self::prewar_major_threat_for_pass(g, pid, pos).map(|(_, d)| d)
                } else {
                    None
                };
                let (is_war, rival_dist) = match (war_dist, prewar_dist) {
                    (Some(d), _) => (true, d),
                    (None, Some(d)) => (false, d),
                    (None, None) => continue,
                };
                if !Self::unowned_plot_can_place_encampment(g, pid, cid, district, pos) {
                    continue;
                }
                let cost_centis = (cost * 100.0).round() as i64;
                let cand = PassBuyoutPick {
                    is_war,
                    pass,
                    rival_dist: std::cmp::Reverse(rival_dist),
                    cost_centis: std::cmp::Reverse(cost_centis),
                    cid_key: std::cmp::Reverse(cid),
                    pos_key: std::cmp::Reverse(pos),
                    cid,
                    pos,
                    cost,
                    ring,
                };
                if best.as_ref().is_none_or(|old| cand.score_cmp(old).is_gt()) {
                    best = Some(cand);
                }
            }
        }
        let Some(PassBuyoutPick {
            is_war,
            pass,
            cid,
            pos,
            cost,
            ring,
            ..
        }) = best
        else {
            return false;
        };
        if g.apply(
            pid,
            &crate::game::Action::BuyPlot {
                city: cid,
                pos,
                cost,
            },
        )
        .is_err()
        {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let city_name = g
                .cities
                .get(&cid)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "the frontier".to_string());
            think!(self.journal(), Military, Decision,
                "{} buys ring-{} frontier pass tile {:?} for {:.0} Gold", city_name, ring, pos, cost;
                "chokepoint-claim / encampment-seals-the-pass: {:.1}-step mountain pass facing {} ({:.0} Gold left above {:.0} reserve)",
                pass,
                if is_war { "active major war front" } else { "threatening pre-war major" },
                g.players[pid].gold,
                floor; pos);
        }
        true
    }

    /// Peacetime wrapper for [`Self::chokepoint_pass_tile_buyout`] run inside
    /// `take_turn_inner`'s early purchase pass ahead of generic production
    /// tiles and backlog builders. Strict no-op during any active major war
    /// (where buyouts wait for wartime upgrades and the strictly-safe wartime
    /// buyout window) and preserves full emergency defender, upkeep,
    /// watched-capital, and opening Builder Gold reserves.
    pub(super) fn peacetime_chokepoint_pass_tile_buyout(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &super::StrategicPlan,
    ) -> bool {
        if !self.encampment_seals_the_pass || plan.threatened_city.is_some() {
            return false;
        }
        if g.at_war_with_a_major(pid) {
            return false;
        }
        let reserve = self
            .purchase_upkeep_floor(g, pid, 0.0)
            .max(self.threatened_city_gold_floor(g, pid, plan))
            .max(self.watched_capital_defender_reserve(g, pid).max(0.0))
            + self.opening_builder_reserve(g, pid, plan);
        self.chokepoint_pass_tile_buyout(g, pid, reserve)
    }

    /// Cheapest legal land military defender Gold price for emergency garrison
    /// readiness (non-recon, land domain) across `pid`'s cities.
    fn cheapest_emergency_garrison_price(&self, g: &Game, pid: usize) -> f64 {
        let player = &g.players[pid];
        let cities = g.player_city_ids(pid);
        let mut cheapest: Option<f64> = None;
        for (name, spec) in &g.rules.units {
            if spec.class != "military"
                || spec.promotion_class == "recon"
                || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                || spec.tech.is_some_and(|t| !player.techs.contains(&t))
                || spec.civic.is_some_and(|c| !player.civics.contains(&c))
                || spec
                    .obsolete_tech
                    .is_some_and(|t| player.techs.contains(&t))
            {
                continue;
            }
            let item = crate::game::Item::Unit { unit: *name };
            if !cities.iter().any(|&cid| g.can_produce(pid, cid, &item)) {
                continue;
            }
            let price = g.item_cost_for(pid, &item) * 4.0;
            if cheapest.is_none_or(|old| price < old) {
                cheapest = Some(price);
            }
        }
        cheapest.unwrap_or_else(|| {
            self.emergency_defender_price(g, pid).unwrap_or_else(|| {
                g.game_speed
                    .scale(super::gold_and_cards::FALLBACK_DEFENDER_PRICE())
            })
        })
    }

    /// Minimum Gold cost of any still-pending legal land military upgrade across
    /// `pid`'s standing army (0 if no land unit awaits an upgrade), so the
    /// wartime chokepoint buyout never cannibalizes a waiting unit upgrade
    /// while not letting a single expensive late-era upgrade lock out a cheap
    /// chokepoint tile.
    fn pending_land_upgrade_reserve(g: &Game, pid: usize) -> f64 {
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|uid| {
                let unit = g.units.get(&uid)?;
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military"
                    || spec.promotion_class == "recon"
                    || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                {
                    return None;
                }
                let (_target, gold_cost, _res) = g.unit_gold_upgrade_offer(pid, uid)?;
                Some(gold_cost)
            })
            .reduce(f64::min)
            .unwrap_or(0.0)
    }

    /// Emergency-garrison + unit-upgrade Gold floor preserved by
    /// [`Self::wartime_chokepoint_pass_tile_buyout`] when evaluating `cid`:
    /// preserves full `threatened_city_gold_floor` whenever another city is
    /// threatened (or any city is bleeding), watched-capital garrison reserve,
    /// upkeep floor, held upgrade bills, any pending land upgrade, deficit
    /// cover, and at least half the cheapest emergency garrison price (capped
    /// at 120 Standard-speed Gold) even when every city is healthy and defended.
    fn wartime_buyout_gold_floor(
        &self,
        g: &Game,
        pid: usize,
        plan: &super::StrategicPlan,
        cid: u32,
    ) -> f64 {
        let upgrade_floor = self
            .upgrade_treasury_floor(g, pid, super::WARTIME_UPGRADE_FLOOR())
            .max(self.purchase_upkeep_floor(g, pid, 0.0))
            .max(Self::pending_land_upgrade_reserve(g, pid));
        let quiet_garrison_buffer =
            (0.5 * self.cheapest_emergency_garrison_price(g, pid)).min(g.game_speed.scale(120.0));
        let other_city_threatened = plan.threatened_city.is_some_and(|other| other != cid);
        let threatened_floor = if other_city_threatened {
            self.threatened_city_gold_floor(g, pid, plan)
        } else {
            0.0
        };
        let garrison_floor = threatened_floor
            .max(self.watched_capital_defender_reserve(g, pid).max(0.0))
            .max(quiet_garrison_buffer);
        let deficit_cover =
            super::gold_and_cards::DEFICIT_COVER_TURNS() * (-g.players[pid].gold_per_turn).max(0.0);
        upgrade_floor.max(garrison_floor) + deficit_cover
    }

    /// Friendly land military units within `radius` of `city_pos`.
    fn local_land_defender_count(g: &Game, pid: usize, city_pos: Pos, radius: i32) -> usize {
        g.units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && unit.hp > 0
                    && spec.class == "military"
                    && spec.promotion_class != "recon"
                    && spec.domain.as_deref().is_none_or(|d| d == "land")
                    && g.wdist(unit.pos, city_pos) <= radius
            })
            .count()
    }

    /// Strictly-safe wartime ring-2/3 chokepoint tile buyout window, run inside
    /// `spend_on_the_plan` right after `modernize_before_the_purchase_pass` and
    /// before discretionary spending (`buy_culture_shrine` / `advanced_gold_spending`
    /// / `base.spend_gold`). Fires ONLY when:
    /// - we are at war with a major rival and no city is actively bleeding;
    /// - the frontier city already has **full walls**, full HP, **`>= 2` nearby
    ///   land defenders**, clear doorstep (`> 3`), an **open district slot**,
    ///   and no Encampment queued/placed/already owning a major pass;
    /// - an unowned ring-2/3 **major pass (`>= 10.0`-step detour)** faces the
    ///   war enemy (explored war city `<= 12` or visible war troops `<= 8`);
    /// - unit-upgrade reserves (upkeep floor, held upgrade bills, any pending
    ///   land upgrade) AND emergency-garrison Gold reserves (full threatened-city
    ///   floor if any city is threatened, watched-capital reserve, cheapest
    ///   emergency garrison price, plus deficit cover) remain strictly intact.
    pub(super) fn wartime_chokepoint_pass_tile_buyout(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &super::StrategicPlan,
    ) -> bool {
        if !self.encampment_seals_the_pass
            || self.base.minor
            || self.base.barb
            || !g.annexes_tiles_with_own_yields(pid)
            || !g.at_war_with_a_major(pid)
        {
            return false;
        }
        let district = crate::ai::BasicAi::civ_district(g, pid, "encampment");
        let Some(spec) = g.rules.districts.get(district) else {
            return false;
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
            return false;
        }
        let city_ids = g.player_city_ids(pid);
        let city_count = city_ids.len();
        if self.counts(g, pid).military < city_count.max(2) {
            return false;
        }
        // Never spend wartime Gold on a tile while any city is actively bleeding.
        if city_ids
            .iter()
            .any(|&cid| self.native_city_emergency_on(g, pid, cid))
        {
            return false;
        }
        let bank = g.players[pid].gold;
        let visible = g.player_vision_frame(pid);
        let max_price = g.game_speed.scale(PASS_BUYOUT_MAX_BASE_COST());
        struct WarBuyoutPick {
            pass: f64,
            rival_dist: std::cmp::Reverse<i32>,
            cost_centis: std::cmp::Reverse<i64>,
            cid_key: std::cmp::Reverse<u32>,
            pos_key: std::cmp::Reverse<Pos>,
            cid: u32,
            pos: Pos,
            cost: f64,
            floor: f64,
            ring: i32,
            local_defenders: usize,
        }
        impl WarBuyoutPick {
            fn score_cmp(&self, other: &Self) -> std::cmp::Ordering {
                self.pass
                    .total_cmp(&other.pass)
                    .then_with(|| self.rival_dist.cmp(&other.rival_dist))
                    .then_with(|| self.cost_centis.cmp(&other.cost_centis))
                    .then_with(|| self.cid_key.cmp(&other.cid_key))
                    .then_with(|| self.pos_key.cmp(&other.pos_key))
            }
        }
        let mut best: Option<WarBuyoutPick> = None;
        for cid in city_ids {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let max_wall = g.city_max_wall_hp(city);
            if city.hp < super::CITY_MAX_HP()
                || max_wall <= 0
                || city.wall_hp < max_wall
                || Self::imminent_city_attack(g, pid, cid, &visible)
                || !g.city_accepts_new_district_site(city, district)
                || !Self::city_has_pass_threat_nearby(g, pid, city.pos)
            {
                continue;
            }
            let floor = self.wartime_buyout_gold_floor(g, pid, plan, cid);
            if bank + f64::EPSILON <= floor {
                continue;
            }
            let has_encampment_in_progress = city.queue.iter().any(|item| {
                matches!(
                    item,
                    crate::game::Item::District { district: d, .. }
                        if g.district_family(*d) == crate::name!("encampment")
                )
            }) || city.owned_tiles.iter().any(|pos| {
                g.map
                    .tiles
                    .get(pos)
                    .and_then(|t| t.district_foundation.as_ref())
                    .is_some_and(|f| g.district_family(f.district) == crate::name!("encampment"))
            });
            if has_encampment_in_progress {
                continue;
            }
            let city_pos = city.pos;
            let local_defenders =
                Self::local_land_defender_count(g, pid, city_pos, WARTIME_BUYOUT_DEFENDER_RADIUS());
            if local_defenders < WARTIME_BUYOUT_MIN_LOCAL_DEFENDERS() {
                continue;
            }
            let enemy_at_doorstep = g.units.values().any(|enemy| {
                let espec = &g.rules.units[enemy.kind];
                enemy.owner != pid
                    && enemy.hp > 0
                    && g.is_at_war(pid, enemy.owner)
                    && espec.class == "military"
                    && g.unit_visible_to(enemy.id, pid)
                    && g.wdist(enemy.pos, city_pos) <= 3
            });
            if enemy_at_doorstep {
                continue;
            }
            let prod = g.city_yields(cid).production.max(1.0);
            let dummy_item = crate::game::Item::District {
                district,
                pos: city_pos,
            };
            let est_turns = g.item_remaining_cost_for_city(pid, cid, &dummy_item) / prod;
            if est_turns > PASS_BUYOUT_MAX_TURNS() {
                continue;
            }
            // Do not buy if this city already owns a legal major pass site facing the war enemy.
            let already_owns_major_pass = g.district_sites(cid, district).into_iter().any(|pos| {
                self.narrows_land_sea_at(g, pid, pos).0 >= WARTIME_MAJOR_PASS_MIN_DETOUR()
                    && Self::war_major_threat_for_pass(g, pid, pos).is_some()
            });
            if already_owns_major_pass {
                continue;
            }
            for pos in g.wdisk(city_pos, 3) {
                let ring = g.wdist(city_pos, pos);
                if !(2..=3).contains(&ring) {
                    continue;
                }
                let Some(cost) = g.plot_purchase_cost(pid, cid, pos) else {
                    continue;
                };
                if cost > max_price + f64::EPSILON || bank + f64::EPSILON < floor + cost {
                    continue;
                }
                let pass = self.narrows_land_sea_at(g, pid, pos).0;
                if pass < WARTIME_MAJOR_PASS_MIN_DETOUR() {
                    continue;
                }
                let Some(rival_dist) = Self::war_major_threat_for_pass(g, pid, pos) else {
                    continue;
                };
                if !Self::unowned_plot_can_place_encampment(g, pid, cid, district, pos) {
                    continue;
                }
                let cost_centis = (cost * 100.0).round() as i64;
                let cand = WarBuyoutPick {
                    pass,
                    rival_dist: std::cmp::Reverse(rival_dist),
                    cost_centis: std::cmp::Reverse(cost_centis),
                    cid_key: std::cmp::Reverse(cid),
                    pos_key: std::cmp::Reverse(pos),
                    cid,
                    pos,
                    cost,
                    floor,
                    ring,
                    local_defenders,
                };
                if best.as_ref().is_none_or(|old| cand.score_cmp(old).is_gt()) {
                    best = Some(cand);
                }
            }
        }
        let Some(WarBuyoutPick {
            pass,
            cid,
            pos,
            cost,
            floor,
            ring,
            local_defenders,
            ..
        }) = best
        else {
            return false;
        };
        if g.apply(
            pid,
            &crate::game::Action::BuyPlot {
                city: cid,
                pos,
                cost,
            },
        )
        .is_err()
        {
            return false;
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let city_name = g
                .cities
                .get(&cid)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "the frontier".to_string());
            think!(self.journal(), Military, Decision,
                "{} wartime-buys ring-{} major pass tile {:?} for {:.0} Gold", city_name, ring, pos, cost;
                "chokepoint-claim (wartime-safe) / encampment-seals-the-pass: {:.1}-step major pass, {} local defenders, full walls ({:.0} Gold left above {:.0} reserve)",
                pass,
                local_defenders,
                g.players[pid].gold,
                floor; pos);
        }
        true
    }

    // ------------------------------------------------------------------
    // encampment-seals-the-pass
    // ------------------------------------------------------------------

    /// Whether any explored foreign city or barbarian camp lies close enough
    /// to `city_pos` that an owned plot of that city (up to ring 5) could
    /// satisfy [`Self::a_rival_can_use`]. Cheap early exit for interior cities.
    fn city_has_rival_near_pass(g: &Game, pid: usize, city_pos: Pos) -> bool {
        let max_city_dist = CLAIM_RIVAL_RANGE() + 5;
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
        if !Self::city_has_pass_threat_nearby(g, pid, city.pos) {
            return;
        }
        let sites = g.district_sites(cid, district);
        if sites.len() <= 2 {
            return;
        }
        for pos in sites {
            let item = crate::game::Item::District { district, pos };
            if items.contains(&item)
                || !(Self::a_rival_can_use(g, pid, pos)
                    || Self::war_major_threat_for_pass(g, pid, pos).is_some()
                    || Self::prewar_major_threat_for_pass(g, pid, pos).is_some())
                || self.narrows_land_sea_at(g, pid, pos).0 < MIN_DETOUR()
                || !g.can_produce(pid, cid, &item)
            {
                continue;
            }
            items.push(item);
        }
    }

    /// Nearest active-war major threat distance (`explored city <= 12` or
    /// `visible non-recon land military <= 8`) able to march through `pos`.
    /// Fog-honest.
    fn war_major_threat_for_pass(g: &Game, pid: usize, pos: Pos) -> Option<i32> {
        let explored = &g.players[pid].explored;
        let city_dist = g
            .cities
            .values()
            .filter(|city| {
                city.owner != pid
                    && g.players[city.owner].is_major()
                    && g.is_at_war(pid, city.owner)
                    && explored.contains(&city.pos)
                    && g.wdist(city.pos, pos) <= CLAIM_RIVAL_RANGE()
            })
            .map(|city| g.wdist(city.pos, pos))
            .min();
        let troop_dist = g
            .units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner != pid
                    && unit.hp > 0
                    && g.players[unit.owner].is_major()
                    && g.is_at_war(pid, unit.owner)
                    && spec.class == "military"
                    && spec.promotion_class != "recon"
                    && spec.domain.as_deref().is_none_or(|d| d == "land")
                    && g.unit_visible_to(unit.id, pid)
                    && g.wdist(unit.pos, pos) <= PREWAR_PASS_TROOP_RANGE()
            })
            .map(|unit| g.wdist(unit.pos, pos))
            .min();
        match (city_dist, troop_dist) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    /// Whether an explored city or visible army belonging to a major
    /// civilization we are actively at war with threatens `pos`.
    fn a_war_major_can_use(g: &Game, pid: usize, pos: Pos) -> bool {
        Self::war_major_threat_for_pass(g, pid, pos).is_some()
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
        if !self.encampment_seals_the_pass || !g.at_war_with_a_major(pid) {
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
                || city.hp < super::CITY_MAX_HP()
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
                CAPITAL_WAR_PASS_MIN_DETOUR()
            } else {
                WAR_PASS_MIN_DETOUR()
            };
            let sites = g.district_sites(cid, district);
            let best_pass = sites
                .into_iter()
                .filter_map(|pos| {
                    let rival_dist = Self::war_major_threat_for_pass(g, pid, pos)?;
                    let pass = self.narrows_land_sea_at(g, pid, pos).0;
                    if pass < min_pass {
                        return None;
                    }
                    let item = crate::game::Item::District { district, pos };
                    if !g.can_produce(pid, cid, &item) {
                        return None;
                    }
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

    /// Pre-war idle-queue claim for `encampment-seals-the-pass`: seals a
    /// narrow mountain corridor (`>= 6.0`-step detour) before war breaks out
    /// when a walled non-capital frontier city faces a hostile/denounced or
    /// overwhelming (`>= 2x` power) non-friend neighbor, preserving standing
    /// army readiness, wall upgrades, and peaceful safe boards.
    pub(super) fn claim_prewar_encampment_seals_the_pass(&mut self, g: &mut Game, pid: usize) {
        if !self.encampment_seals_the_pass {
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
        if !unlocked
            || !g
                .players
                .iter()
                .any(|p| Self::is_threatening_prewar_major(g, pid, p.id))
        {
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
            if city.is_capital
                || !city.queue.is_empty()
                || city.hp < super::CITY_MAX_HP()
                || city.wall_hp <= 0
                || city.wall_hp < g.city_max_wall_hp(city)
                || !Self::city_has_pass_threat_nearby(g, pid, city.pos)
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
                let espec = &g.rules.units[enemy.kind];
                enemy.owner != pid
                    && enemy.hp > 0
                    && g.is_at_war(pid, enemy.owner)
                    && espec.class == "military"
                    && g.unit_visible_to(enemy.id, pid)
                    && g.wdist(enemy.pos, city_pos) <= 3
            });
            if enemy_at_doorstep {
                continue;
            }
            let sites = g.district_sites(cid, district);
            let best_pass = sites
                .into_iter()
                .filter_map(|pos| {
                    let (rival_id, rival_dist) = Self::prewar_major_threat_for_pass(g, pid, pos)?;
                    let pass = self.narrows_land_sea_at(g, pid, pos).0;
                    if pass < PREWAR_PASS_MIN_DETOUR() {
                        return None;
                    }
                    let item = crate::game::Item::District { district, pos };
                    if !g.can_produce(pid, cid, &item) {
                        return None;
                    }
                    Some((
                        pass,
                        std::cmp::Reverse(rival_dist),
                        std::cmp::Reverse(pos),
                        pos,
                        item,
                        rival_id,
                    ))
                })
                .max_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then_with(|| a.1.cmp(&b.1))
                        .then_with(|| a.2.cmp(&b.2))
                });
            let Some((pass, _, _, pos, item, rival_id)) = best_pass else {
                continue;
            };
            let prod = g.city_yields(cid).production.max(1.0);
            let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
            if turns > PASS_ENCAMPMENT_MAX_TURNS() {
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
                let rival_civ = g.players[rival_id].civ.clone();
                think!(self.journal(), Military, Decision,
                    "{} pre-war seals the frontier pass at {:?} with {}", city_name, pos, district;
                    "encampment-seals-the-pass (pre-war): {:.1}-step chokepoint detour facing {} ({:.1} turns)",
                    pass, rival_civ, turns; pos);
            }
        }
    }

    /// Queue persistence for `encampment-seals-the-pass`: protects an
    /// already-placed pass-sealing Encampment foundation (or one with `<= 3`
    /// turns remaining while hostile/overwhelming troops remain visible or at
    /// war) from being pushed down a slot by routine mid-game economy writers
    /// (Monuments, Granaries, Builders, Traders, routine districts/buildings,
    /// or fresh 0-invested peacetime deterrence when the army meets readiness).
    /// Runs in `finish_what_was_begun` BEFORE `keep_the_lane_builds`,
    /// `guard_the_cities`, and `hand_queues_to_the_defense`, so emergency walls,
    /// surprise mobilization, and last-gasp city defenders always retain final
    /// authority.
    pub(super) fn persist_pass_sealing_encampment(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &super::StrategicPlan,
    ) {
        if !self.encampment_seals_the_pass || self.base.minor || self.base.barb {
            return;
        }
        let at_war = g.at_war_with_a_major(pid);
        let city_ids = g.player_city_ids(pid);
        let city_count = city_ids.len();
        let military = self.counts(g, pid).military;
        let visible = g.player_vision_frame(pid);
        for cid in city_ids {
            let Some(city) = g.cities.get(&cid) else {
                continue;
            };
            let max_wall = g.city_max_wall_hp(city);
            let attacked = city.last_attacked > 0
                && g.turn.saturating_sub(city.last_attacked) <= PASS_PERSIST_ATTACK_MEMORY();
            if plan.threatened_city == Some(cid)
                || attacked
                || city.hp < super::CITY_MAX_HP()
                || max_wall <= 0
                || city.wall_hp < max_wall
                || Self::imminent_city_attack(g, pid, cid, &visible)
            {
                continue;
            }
            let city_pos = city.pos;
            let enemy_at_doorstep = g.units.values().any(|enemy| {
                let espec = &g.rules.units[enemy.kind];
                enemy.owner != pid
                    && enemy.hp > 0
                    && g.is_at_war(pid, enemy.owner)
                    && espec.class == "military"
                    && g.unit_visible_to(enemy.id, pid)
                    && g.wdist(enemy.pos, city_pos) <= 3
            });
            if enemy_at_doorstep {
                continue;
            }
            let Some((item, pos, pass, turns)) = city.owned_tiles.iter().find_map(|&pos| {
                let foundation = g.map.tiles.get(&pos)?.district_foundation.as_ref()?;
                if g.district_family(foundation.district) != crate::name!("encampment") {
                    return None;
                }
                let item = crate::game::Item::District {
                    district: foundation.district,
                    pos,
                };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let pass = self.narrows_land_sea_at(g, pid, pos).0;
                if pass < MIN_DETOUR() {
                    return None;
                }
                let turns = self.production_build_turns(g, pid, cid, &item);
                if !turns.is_finite() || turns > PASS_ENCAMPMENT_MAX_TURNS() {
                    return None;
                }
                let war_pass = at_war
                    && pass >= WAR_PASS_MIN_DETOUR()
                    && Self::war_major_threat_for_pass(g, pid, pos).is_some();
                let prewar_troops_visible = !city.is_capital
                    && pass >= PREWAR_PASS_MIN_DETOUR()
                    && g.units.values().any(|unit| {
                        let spec = &g.rules.units[unit.kind];
                        unit.owner != pid
                            && unit.hp > 0
                            && spec.class == "military"
                            && spec.promotion_class != "recon"
                            && spec.domain.as_deref().is_none_or(|d| d == "land")
                            && Self::is_threatening_prewar_major(g, pid, unit.owner)
                            && g.unit_visible_to(unit.id, pid)
                            && g.wdist(unit.pos, pos) <= PREWAR_PASS_TROOP_RANGE()
                    });
                let near_complete = turns <= PASS_PERSIST_FINISH_TURNS()
                    && ((at_war && Self::war_major_threat_for_pass(g, pid, pos).is_some())
                        || Self::prewar_major_threat_for_pass(g, pid, pos).is_some());
                (war_pass || prewar_troops_visible || near_complete)
                    .then_some((item, pos, pass, turns))
            }) else {
                continue;
            };
            let current = city.queue.first().cloned();
            if current.as_ref() == Some(&item) {
                continue;
            }
            // Never displace emergency walls, urgent deadlines, finishing banked
            // work, Government Plaza tier buildings, core victory-lane buildings
            // or districts, or needed military defenders.
            if let Some(ref head) = current {
                let head_invested = g.item_invested_production(cid, head);
                let head_turns = self.production_build_turns(g, pid, cid, head);
                if head_invested > 0.0 && head_turns.is_finite() && head_turns <= 1.0 {
                    continue;
                }
                let active_target = self.active_victory_target(g);
                let may_reclaim = match head {
                    crate::game::Item::Building { building } => {
                        !g.rules.is_wall(*building)
                            && !matches!(
                                building.as_str(),
                                "shrine"
                                    | "ancestral_hall"
                                    | "audience_chamber"
                                    | "warlords_throne"
                                    | "intelligence_agency"
                                    | "foreign_ministry"
                                    | "grand_masters_chapel"
                                    | "royal_society"
                                    | "war_department"
                                    | "national_history_museum"
                                    | "university"
                                    | "research_lab"
                                    | "factory"
                                    | "coal_power_plant"
                                    | "oil_power_plant"
                                    | "nuclear_power_plant"
                                    | "art_museum"
                                    | "archaeological_museum"
                                    | "broadcast_center"
                                    | "stock_exchange"
                                    | "seaport"
                            )
                    }
                    crate::game::Item::District { district, .. } => {
                        let fam = g.district_family(*district);
                        let lane_core = (fam == crate::name!("campus")
                            && active_target == Some(super::VictoryTarget::Science))
                            || (fam == crate::name!("theater_square")
                                && active_target == Some(super::VictoryTarget::Culture));
                        fam != crate::name!("spaceport")
                            && fam != crate::name!("holy_site")
                            && fam != crate::name!("government_plaza")
                            && !lane_core
                    }
                    crate::game::Item::Unit { unit } => {
                        if *unit == "settler" {
                            false
                        } else if g
                            .rules
                            .units
                            .get(unit)
                            .is_some_and(|spec| spec.class == "military")
                        {
                            // At peace, protect an already-placed pass-sealing
                            // Encampment from a brand-new 0-invested deterrence
                            // unit when the standing army meets the readiness
                            // floor and either another city can train or the
                            // Encampment is within 3 turns / has work banked.
                            let enc_invested = g.item_invested_production(cid, &item);
                            let safe_peacetime = !at_war
                                && military >= city_count.max(2)
                                && head_invested <= 0.0
                                && (city_count >= 2
                                    || turns <= PASS_PERSIST_FINISH_TURNS()
                                    || enc_invested > 0.0);
                            // At war, only hold a <=3-turn near-complete pass
                            // seal ahead of a brand-new 0-invested unit when
                            // the city already has >= 2 local defenders and
                            // we are not in Recovery.
                            let safe_wartime_finish = at_war
                                && plan.strategy != super::GrandStrategy::Recovery
                                && turns <= PASS_PERSIST_FINISH_TURNS()
                                && head_invested <= 0.0
                                && military >= city_count.max(2)
                                && Self::local_land_defender_count(
                                    g,
                                    pid,
                                    city_pos,
                                    WARTIME_BUYOUT_DEFENDER_RADIUS(),
                                ) >= WARTIME_BUYOUT_MIN_LOCAL_DEFENDERS();
                            safe_peacetime || safe_wartime_finish
                        } else {
                            // Routine civilian (Builder, Trader).
                            true
                        }
                    }
                    // Never displace formations, wonders, or projects.
                    _ => false,
                };
                if !may_reclaim {
                    continue;
                }
            }
            if g.apply(
                pid,
                &crate::game::Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
                && self.journal().wants(crate::reasoning::Level::Decision)
            {
                let city_name = g.cities[&cid].name.clone();
                let waits = current.map_or_else(
                    || "an empty queue".to_string(),
                    |head| Self::plain_item(&head),
                );
                think!(self.journal(), Military, Decision,
                    "{} keeps its pass-sealing {} at the head", city_name, Self::plain_item(&item);
                    "encampment-seals-the-pass (persist): {:.1}-step pass ({:.1} turns left); {} waits",
                    pass, turns, waits; pos);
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
        let war_threat =
            pass >= WAR_PASS_MIN_DETOUR() && Self::war_major_threat_for_pass(g, pid, pos).is_some();
        let prewar_threat = pass >= PREWAR_PASS_MIN_DETOUR()
            && Self::prewar_major_threat_for_pass(g, pid, pos).is_some();
        if pass < MIN_DETOUR() || !(Self::a_rival_can_use(g, pid, pos) || war_threat || prewar_threat)
        {
            return 0.0;
        }
        let scale = (pass / CUT_DETOUR()).min(1.0);
        let owner_city = g
            .map
            .get(pos)
            .and_then(|tile| tile.owner_city)
            .and_then(|cid| g.cities.get(&cid));
        let city_walled =
            owner_city.is_some_and(|city| city.wall_hp > 0 || g.city_max_wall_hp(city) > 0);
        let is_capital = owner_city.is_some_and(|city| city.is_capital);
        if war_threat && city_walled {
            WAR_ENCAMPMENT_SEAL_VALUE() * scale
        } else if prewar_threat && city_walled && !is_capital {
            PREWAR_ENCAMPMENT_SEAL_VALUE() * scale
        } else {
            ENCAMPMENT_SEAL_VALUE() * scale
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

    #[test]
    fn encampment_seals_the_pass_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("encampment-seals-the-pass", |ai| {
            ai.encampment_seals_the_pass
        });
    }

    #[test]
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
            treated.narrows_land_sea_at(&g, 0, pass).0 >= MIN_DETOUR(),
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

    #[test]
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

    #[test]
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

    /// Two-city setup for player 0 (safe interior capital + walled non-capital
    /// frontier city west of the vertical mountain wall with a single narrow
    /// pass at `pass`) and a met major rival east of the wall.
    fn prewar_frontier_fixture(own_pass_tile: bool) -> (Game, u32, u32, Pos) {
        let mut g = Game::new_full(2, 28, 18, 717_002, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.map.clear_rivers();
        g.game_speed = crate::setup::GameSpeed::Online;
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
        let capital_pos = at(6, 10);
        let frontier_pos = at(13, 10);
        let rival_pos = at(19, 10);
        let cap_id = g.found_city_for(0, capital_pos, None);
        let front_id = g.found_city_for(0, frontier_pos, None);
        g.found_city_for(1, rival_pos, None);

        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        // Pin the neighbor to a zero-wonder neutral agenda so turn-0
        // diplomatic opinion starts strictly neutral unless a test raises it.
        g.players[1].civ = "China".to_string();
        g.players[0].techs.insert(crate::name!("bronze_working"));
        g.players[0].explored.extend(g.map.tiles.keys().copied());

        let radius = if own_pass_tile { 2 } else { 1 };
        let owned: Vec<Pos> = g
            .wdisk(frontier_pos, radius)
            .into_iter()
            .filter(|pos| g.map.get(*pos).is_some())
            .collect();
        for &pos in &owned {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.owner_city = Some(front_id);
                if pos != frontier_pos && pos != pass && tile.terrain == "grassland" {
                    tile.hills = true;
                }
            }
        }
        {
            let frontier = g.cities.get_mut(&front_id).unwrap();
            frontier.pop = 4;
            frontier.wall_hp = 100;
            frontier.buildings.push(crate::name!("walls"));
            frontier.buildings.push(crate::name!("monument"));
            frontier.buildings.push(crate::name!("granary"));
            frontier.buildings.push(crate::name!("water_mill"));
            frontier.owned_tiles = owned;
        }
        {
            let capital = g.cities.get_mut(&cap_id).unwrap();
            capital.pop = 4;
            capital.wall_hp = 100;
            capital.buildings.push(crate::name!("walls"));
        }
        // Standing army meets the readiness floor (`city_count.max(2) == 2`).
        g.spawn_unit("archer", 0, capital_pos);
        g.spawn_unit("archer", 0, frontier_pos);
        (g, cap_id, front_id, pass)
    }

    #[test]
    fn prewar_walled_frontier_city_seals_narrow_pass_facing_hostile_or_overwhelming_major() {
        let (mut g, _cap_id, front_id, pass) = prewar_frontier_fixture(true);
        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        assert!(
            treated.narrows_land_sea_at(&g, 0, pass).0 >= PREWAR_PASS_MIN_DETOUR(),
            "narrow mountain corridor must exceed PREWAR_PASS_MIN_DETOUR"
        );

        // 1. Safe peaceful board (equal power, not denounced): zero impact.
        g.spawn_unit("archer", 1, at(19, 10));
        g.spawn_unit("archer", 1, at(20, 10));
        treated.claim_prewar_encampment_seals_the_pass(&mut g, 0);
        assert!(
            g.cities[&front_id].queue.is_empty(),
            "peaceful peer neighbor must not trigger pre-war Encampment claim"
        );

        // 2. Declared friend even at >= 2x military power with troops outside
        // the pass: zero impact.
        for pos in [at(16, 10), at(17, 10), at(18, 9), at(19, 9)] {
            g.spawn_unit("swordsman", 1, pos);
        }
        // Watch unit on the western approach so troops outside the mountain
        // pass are genuinely visible through fog of war.
        g.spawn_unit("scout", 0, at(15, 10));
        g.players[0].friends_until.insert(1, g.turn + 30);
        g.players[1].friends_until.insert(0, g.turn + 30);
        treated.claim_prewar_encampment_seals_the_pass(&mut g, 0);
        assert!(
            g.cities[&front_id].queue.is_empty(),
            "declared friend must not trigger pre-war pass sealing"
        );
        g.players[0].friends_until.remove(&1);
        g.players[1].friends_until.remove(&0);

        // 3. Neutral overwhelming (>= 2x power) neighbor with NO troops
        // massing near the pass (all soldiers far behind their empire): zero
        // impact on peaceful neutral boards.
        {
            let mut far = g.clone();
            for uid in far.player_unit_ids(1) {
                far.remove_unit(uid);
            }
            for col in [24, 25, 26, 27] {
                far.spawn_unit("swordsman", 1, at(col, 9));
            }
            far.spawn_unit("swordsman", 1, at(26, 10));
            assert_eq!(
                far.relationship_state(1, 0),
                "neutral",
                "fixture requires a neutral diplomatic stance"
            );
            treated.claim_prewar_encampment_seals_the_pass(&mut far, 0);
            assert!(
                far.cities[&front_id].queue.is_empty(),
                "neutral >= 2x neighbor with no troops massing near the pass must not trigger pre-war sealing"
            );
        }

        // 4. Overwhelming (>= 2x power) non-friend neighbor with visible troops
        // massing outside the pass: walled non-capital frontier city seals the
        // >= 6.0-step pass pre-war.
        treated.claim_prewar_encampment_seals_the_pass(&mut g, 0);
        assert_eq!(
            g.cities[&front_id].queue.first(),
            Some(&Item::District {
                district: crate::name!("encampment"),
                pos: pass,
            }),
            "walled non-capital frontier city must pre-war seal a >= 6.0-step pass facing a >= 2x rival"
        );

        // 4. Denounced parity rival also qualifies, whereas a capital never
        // spends its peacetime queue on pre-war pass sealing.
        let (mut g2, cap_id, front_id2, pass2) = prewar_frontier_fixture(true);
        g2.spawn_unit("archer", 1, at(19, 10));
        g2.spawn_unit("archer", 1, at(20, 10));
        g2.players[1].denounced_until.insert(0, g2.turn + 20);
        treated.claim_prewar_encampment_seals_the_pass(&mut g2, 0);
        assert_eq!(
            g2.cities[&front_id2].queue.first(),
            Some(&Item::District {
                district: crate::name!("encampment"),
                pos: pass2,
            }),
            "denounced rival at parity power must trigger pre-war pass sealing on the walled frontier city"
        );
        assert!(
            g2.cities[&cap_id].queue.is_empty(),
            "capital must stay untouched by pre-war pass sealing"
        );
    }

    #[test]
    fn ring_two_frontier_pass_buyout_preserves_reserve_and_enables_same_turn_encampment_claim() {
        let (mut g, _cap_id, front_id, pass) = prewar_frontier_fixture(false);
        assert_eq!(
            g.map.tiles[&pass].owner_city, None,
            "ring-2 mountain pass starts unowned outside initial city borders"
        );
        assert_eq!(g.wdist(g.cities[&front_id].pos, pass), 2);
        // Overwhelming (>= 2x) rival with visible troops massing outside the pass.
        for pos in [at(16, 10), at(17, 10), at(18, 9), at(19, 9), at(20, 9)] {
            g.spawn_unit("swordsman", 1, pos);
        }
        g.spawn_unit("scout", 0, at(14, 10));
        assert!(
            g.military_power(1) >= PREWAR_PASS_POWER_RATIO() * g.military_power(0),
            "fixture requires a >= 2x military power rival"
        );
        let cost = g
            .plot_purchase_cost(0, front_id, pass)
            .expect("ring-2 pass tile adjacent to ring-1 is purchasable");
        let reserve = 250.0;

        // 1. Gene off: strict no-op.
        g.players[0].gold = reserve + cost + 50.0;
        let control = AdvancedAi::new();
        assert!(!control.chokepoint_pass_tile_buyout(&mut g, 0, reserve));
        assert_eq!(g.map.tiles[&pass].owner_city, None);

        // 2. Treasury short of reserve + cost: must keep emergency defense reserve intact.
        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        g.players[0].gold = reserve + cost - 1.0;
        assert!(
            !treated.chokepoint_pass_tile_buyout(&mut g, 0, reserve),
            "must not dip below emergency Gold reserve to buy a pass tile"
        );
        assert_eq!(g.map.tiles[&pass].owner_city, None);

        // 3. No open district slot (pop 1 with a specialty district already built): skip.
        g.players[0].gold = reserve + cost + 50.0;
        {
            let mut full = g.clone();
            full.cities.get_mut(&front_id).unwrap().pop = 1;
            crate::game::install_test_district(&mut full, front_id, "campus");
            assert!(
                !treated.chokepoint_pass_tile_buyout(&mut full, 0, reserve),
                "must not buy a pass tile when the city lacks an open district slot"
            );
        }

        // 4. Visible luxury resource blocking Encampment placement on the pass: skip.
        {
            let mut blocked = g.clone();
            blocked.map.tiles.get_mut(&pass).unwrap().resource = Some(crate::name!("ivory"));
            assert!(
                !treated.chokepoint_pass_tile_buyout(&mut blocked, 0, reserve),
                "must not buy a pass tile where a luxury resource blocks Encampment placement"
            );
        }

        // 5. Peacetime wrapper is a strict no-op during active major war
        // (leaving wartime buyouts to `advanced_gold_spending` after upgrades).
        {
            let mut war_board = g.clone();
            war_board.at_war.insert((0, 1));
            war_board.at_war.insert((1, 0));
            let plan = StrategicPlan {
                strategy: GrandStrategy::Recovery,
                target_player: Some(1),
                target_city: None,
                threatened_city: None,
                desired_cities: 4,
                assessed_turn: war_board.turn,
            };
            assert!(
                !treated.peacetime_chokepoint_pass_tile_buyout(&mut war_board, 0, &plan),
                "peacetime pass buyout must never fire ahead of wartime upgrades during active major war"
            );
        }

        // 6. Surplus above reserve + open district slot + clean ring-2 pass:
        // buys the tile while preserving reserve, and same-turn pre-war claim
        // immediately queues the Encampment on the newly owned pass tile!
        assert!(
            treated.chokepoint_pass_tile_buyout(&mut g, 0, reserve),
            "must buy unowned ring-2 frontier pass tile when reserve remains intact"
        );
        assert_eq!(g.map.tiles[&pass].owner_city, Some(front_id));
        assert!(
            g.players[0].gold + f64::EPSILON >= reserve,
            "emergency defense Gold reserve must remain intact after pass buyout"
        );
        treated.claim_prewar_encampment_seals_the_pass(&mut g, 0);
        assert_eq!(
            g.cities[&front_id].queue.first(),
            Some(&Item::District {
                district: crate::name!("encampment"),
                pos: pass,
            }),
            "same-turn pre-war claim must immediately seal the newly purchased ring-2 pass tile"
        );
    }

    #[test]
    fn prewar_encampment_queue_persistence() {
        let (mut g, _cap_id, front_id, pass) = prewar_frontier_fixture(true);
        // Overwhelming (>= 2x) neighbor with visible troops massing outside the pass.
        for pos in [at(16, 10), at(17, 10), at(18, 9), at(19, 9)] {
            g.spawn_unit("swordsman", 1, pos);
        }
        g.spawn_unit("scout", 0, at(14, 10));
        let pass_enc = Item::District {
            district: crate::name!("encampment"),
            pos: pass,
        };
        let plan = StrategicPlan {
            strategy: GrandStrategy::Expansion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };

        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        treated.claim_prewar_encampment_seals_the_pass(&mut g, 0);
        assert_eq!(
            g.cities[&front_id].queue.first(),
            Some(&pass_enc),
            "pre-war claim places the pass-sealing Encampment foundation"
        );
        assert!(
            g.map.tiles[&pass].district_foundation.is_some(),
            "placed Encampment creates a district foundation on the pass tile"
        );

        // 1. Gene off / legacy: strict no-op when bumped by a routine Builder.
        {
            let mut off_board = g.clone();
            let builder = Item::Unit {
                unit: crate::name!("builder"),
            };
            off_board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: builder.clone(),
                    },
                )
                .unwrap();
            let legacy = AdvancedAi::legacy();
            legacy.persist_pass_sealing_encampment(&mut off_board, 0, &plan);
            assert_eq!(
                off_board.cities[&front_id].queue.first(),
                Some(&builder),
                "legacy controller with gene off must leave the queue untouched"
            );
        }

        // 2. Routine mid-game economy writers (Builder, Trader, Library)
        // bumping the freshly placed Encampment must be reversed by persistence.
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.players[0].techs.insert(crate::name!("writing"));
        for routine in [
            Item::Unit {
                unit: crate::name!("builder"),
            },
            Item::Unit {
                unit: crate::name!("trader"),
            },
            Item::Building {
                building: crate::name!("library"),
            },
        ] {
            let mut board = g.clone();
            if matches!(routine, Item::Building { building } if building == "library") {
                crate::game::install_test_district(&mut board, front_id, "campus");
            }
            board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: routine.clone(),
                    },
                )
                .unwrap();
            assert_eq!(board.cities[&front_id].queue.first(), Some(&routine));
            treated.persist_pass_sealing_encampment(&mut board, 0, &plan);
            assert_eq!(
                board.cities[&front_id].queue.first(),
                Some(&pass_enc),
                "routine mid-game item {routine:?} must not bump a placed pass-sealing Encampment"
            );
        }

        // 3. A brand-new 0-invested peacetime deterrence Archer on the frontier
        // city must yield back to the placed pass-sealing Encampment when the
        // standing army meets readiness and another city can train units.
        g.players[0].techs.insert(crate::name!("archery"));
        {
            let mut board = g.clone();
            let archer = Item::Unit {
                unit: crate::name!("archer"),
            };
            board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: archer,
                    },
                )
                .unwrap();
            treated.persist_pass_sealing_encampment(&mut board, 0, &plan);
            assert_eq!(
                board.cities[&front_id].queue.first(),
                Some(&pass_enc),
                "brand-new 0-invested peacetime deterrence unit must yield to placed pass-sealing Encampment"
            );
        }

        // 4. Emergency walls (medieval_walls), Settlers, threatened city, or
        // enemy at doorstep must NEVER be overridden by Encampment persistence.
        {
            let mut board = g.clone();
            board.players[0].techs.insert(crate::name!("castles"));
            let med_walls = Item::Building {
                building: crate::name!("medieval_walls"),
            };
            board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: med_walls.clone(),
                    },
                )
                .unwrap();
            treated.persist_pass_sealing_encampment(&mut board, 0, &plan);
            assert_eq!(
                board.cities[&front_id].queue.first(),
                Some(&med_walls),
                "persistence must never override emergency/upgraded walls"
            );
        }
        {
            let mut board = g.clone();
            let settler = Item::Unit {
                unit: crate::name!("settler"),
            };
            board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: settler.clone(),
                    },
                )
                .unwrap();
            treated.persist_pass_sealing_encampment(&mut board, 0, &plan);
            assert_eq!(
                board.cities[&front_id].queue.first(),
                Some(&settler),
                "persistence must never override a Settler"
            );
        }
        {
            let mut board = g.clone();
            let builder = Item::Unit {
                unit: crate::name!("builder"),
            };
            board
                .apply(
                    0,
                    &crate::game::Action::Produce {
                        city: front_id,
                        item: builder.clone(),
                    },
                )
                .unwrap();
            let threatened_plan = StrategicPlan {
                threatened_city: Some(front_id),
                ..plan.clone()
            };
            treated.persist_pass_sealing_encampment(&mut board, 0, &threatened_plan);
            assert_eq!(
                board.cities[&front_id].queue.first(),
                Some(&builder),
                "persistence must yield when the frontier city is the plan's threatened city"
            );
        }
    }

    #[test]
    fn wartime_chokepoint_buyout_safe_window() {
        let (mut g, _cap_id, front_id, pass) = prewar_frontier_fixture(false);
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        // Add a second friendly land defender within 4 hexes of the frontier city
        // (total 2 local defenders at frontier_pos and at(12, 10)).
        let local_def2 = g.spawn_unit("spearman", 0, at(12, 10));
        // War enemy troops approaching east of the mountain wall (past doorstep > 3).
        g.spawn_unit("swordsman", 1, at(18, 10));
        g.spawn_unit("scout", 0, at(14, 10));

        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: None,
            threatened_city: None,
            desired_cities: 3,
            assessed_turn: g.turn,
        };
        let mut treated = AdvancedAi::new();
        treated.enable_encampment_seals_the_pass();
        assert!(
            treated.narrows_land_sea_at(&g, 0, pass).0 >= WARTIME_MAJOR_PASS_MIN_DETOUR(),
            "vertical mountain wall pass must qualify as a >= 10.0-step major pass"
        );
        let cost = g
            .plot_purchase_cost(0, front_id, pass)
            .expect("ring-2 pass tile is purchasable");
        let base_floor = treated.wartime_buyout_gold_floor(&g, 0, &plan, front_id);

        // 1. Gene off: strict no-op.
        g.players[0].gold = base_floor + cost + 100.0;
        assert!(
            !AdvancedAi::legacy().wartime_chokepoint_pass_tile_buyout(&mut g, 0, &plan),
            "legacy controller must never wartime-buy a chokepoint tile"
        );

        // 2. Damaged walls (< full max_wall_hp): refused.
        {
            let mut board = g.clone();
            board.cities.get_mut(&front_id).unwrap().wall_hp = 80;
            assert!(
                !treated.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                "wartime buyout requires full walls"
            );
        }

        // 3. Fewer than 2 nearby defenders: refused.
        {
            let mut board = g.clone();
            board.remove_unit(local_def2);
            assert!(
                !treated.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                "wartime buyout requires >= 2 nearby land defenders"
            );
        }

        // 4. No open district slot: refused.
        {
            let mut board = g.clone();
            board.cities.get_mut(&front_id).unwrap().pop = 1;
            crate::game::install_test_district(&mut board, front_id, "campus");
            assert!(
                !treated.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                "wartime buyout requires an open district slot"
            );
        }

        // 5. Treasury below emergency-garrison floor + tile cost: refused.
        {
            let mut board = g.clone();
            board.players[0].gold = base_floor + cost - 1.0;
            assert!(
                !treated.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                "wartime buyout must preserve emergency-garrison Gold reserve"
            );
        }

        // 6. Pending unit upgrade cost higher than remaining Gold after tile buy: refused.
        {
            let mut board = g.clone();
            board.players[0].techs.insert(crate::name!("archery"));
            board.spawn_unit("slinger", 0, at(13, 9));
            let pending = AdvancedAi::pending_land_upgrade_reserve(&board, 0);
            if pending > 0.0 {
                board.players[0].gold = pending.max(base_floor) + cost - 1.0;
                assert!(
                    !treated.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                    "wartime buyout must preserve pending unit-upgrade Gold reserve"
                );
            }
        }

        // 7. Shallow pass (< 10.0 detour) by punching a second gap 2 rows away: refused.
        {
            let mut board = g.clone();
            board.map.tiles.get_mut(&at(15, 8)).unwrap().terrain = crate::name!("grassland");
            let mut shallow_ai = AdvancedAi::new();
            shallow_ai.enable_encampment_seals_the_pass();
            let detour = shallow_ai.narrows_land_sea_at(&board, 0, pass).0;
            assert!(
                detour < WARTIME_MAJOR_PASS_MIN_DETOUR(),
                "fixture needs a < 10.0-step pass, got {detour}"
            );
            assert!(
                !shallow_ai.wartime_chokepoint_pass_tile_buyout(&mut board, 0, &plan),
                "wartime buyout must require a >= 10.0-step major pass"
            );
        }

        // 8. All strict safety conditions met: buys the ring-2 major pass tile,
        // preserves unit-upgrade & emergency-garrison Gold reserves, and lets
        // same-turn `claim_encampment_seals_the_pass` seal the pass!
        g.players[0].gold = base_floor + cost + 40.0;
        assert!(
            treated.wartime_chokepoint_pass_tile_buyout(&mut g, 0, &plan),
            "safe wartime window must buy the unowned ring-2 major pass tile"
        );
        assert_eq!(g.map.tiles[&pass].owner_city, Some(front_id));
        assert!(
            g.players[0].gold + f64::EPSILON >= base_floor,
            "unit-upgrade and emergency-garrison Gold reserves must remain intact"
        );
        treated.claim_encampment_seals_the_pass(&mut g, 0);
        assert_eq!(
            g.cities[&front_id].queue.first(),
            Some(&Item::District {
                district: crate::name!("encampment"),
                pos: pass,
            }),
            "same-turn wartime claim immediately seals the newly bought ring-2 major pass"
        );
    }
}
