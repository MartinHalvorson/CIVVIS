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
use crate::Pos;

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

/// Extra steps a gate must cost before a soldier is spent standing on it —
/// higher than [`MIN_DETOUR`], because a body is worth more than a tiebreak.
const GATE_MIN_DETOUR: f64 = 5.0;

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
        if pass < GATE_MIN_DETOUR || !Self::a_rival_can_use(g, pid, pos) {
            return 0.0;
        }
        ENCAMPMENT_SEAL_VALUE * (pass / CUT_DETOUR).min(1.0)
    }

    // ------------------------------------------------------------------
    // chokepoint-garrison
    // ------------------------------------------------------------------
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::game::Game;
    use crate::name;

    #[test]
    fn encampment_seals_the_pass_is_a_native_opt_in_off_in_both_controllers() {
        opt_in_off_in_both_controllers("encampment-seals-the-pass", |ai| {
            ai.encampment_seals_the_pass
        });
    }

    /// The board every fixture below paints on: two majors who have met, a
    /// flat fully-explored world of grassland, no units and no camps. The
    /// hex metric, the wrap and the map's own neighbour lists are the real
    /// ones — only the terrain is ours.
    fn flat_board(seed: u64) -> Game {
        let mut game = Game::new_full(2, 28, 18, seed, 1_000, 0, false);
        for unit in game.units.keys().copied().collect::<Vec<_>>() {
            game.remove_unit(unit);
        }
        game.barb_camps.clear();
        game.barb_naval_camps.clear();
        for tile in game.map.tiles.values_mut() {
            tile.terrain = name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.owner_city = None;
            tile.district = None;
        }
        for pid in 0..2 {
            game.players[pid]
                .explored
                .extend(game.map.tiles.keys().copied());
        }
        game.players[0].met.insert(1);
        game.players[1].met.insert(0);
        game.turn = 60;
        game.current = 0;
        game
    }

    /// The tile at an offset column and row of the fixture board.
    fn at(game: &Game, col: i32, row: i32) -> Pos {
        let pos = crate::hex::offset_to_axial(col, row);
        assert!(
            game.map.tiles.contains_key(&pos),
            "the fixture board has no tile at column {col}, row {row}"
        );
        pos
    }

    fn paint(game: &mut Game, pos: Pos, terrain: &str) {
        let tile = game.map.tiles.get_mut(&pos).expect("a painted tile exists");
        tile.terrain = crate::name::Name::new(terrain);
        tile.hills = false;
        tile.feature = None;
    }

    /// A wall of mountains down one column of every row, with a single gap:
    /// the mountain pass. Returns the board and the gap.
    fn mountain_wall(seed: u64, col: i32, gap_row: i32) -> (Game, Pos) {
        let mut game = flat_board(seed);
        for row in 0..18 {
            if row == gap_row {
                continue;
            }
            let pos = at(&game, col, row);
            paint(&mut game, pos, "mountain");
        }
        let gap = at(&game, col, gap_row);
        (game, gap)
    }

    // ------------------------------------------------------------------
    // reading the map
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // the genes
    // ------------------------------------------------------------------
}
