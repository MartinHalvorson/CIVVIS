//! Pathfinding: routes for units across the map.
//!
//! `path_to` and `paths_to`, `route_step` and its cache, the first step
//! and steps toward any of several goals, route distance and access keys,
//! movement relaxation (`relax_movement`, `relax_movement_into`), the
//! traversal checks, the movement-shortfall step, and invalidating cached
//! paths. Routing around temporarily unavailable tiles is in
//! `game/route_avoidance.rs`.
//!
//! Reach and flow fields: where a unit can get to this turn
//! (`reachable`, `reach_steps`, `step_cost_for`), how close it can
//! approach a target and who can arrive (`approach_reach`,
//! `approach_arrivals`, `pass_through_destination`), the threat reach an
//! enemy projects (`threat_reach`), routing zones and their cache stamp,
//! and the reverse flow fields that answer "how far is every tile from any
//! of these goals" (`reverse_goal_distance`, `extend_reverse_flow_field`,
//! `march_reach_toward_any`, `flow`, `flow_past`). These moved verbatim out
//! of the main `impl Game` block in `game.rs` later the same day; the
//! rules a step obeys are in `game/movement.rs`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::movement::Tunnels;
use super::*;
use crate::per_rules::PerRules;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ZoneCacheKey {
    topology: crate::world::Topology,
    width: i32,
    height: i32,
    len: usize,
    hash: u64,
}

const ZONE_CACHE_SETS: usize = 16;
const ZONE_CACHE_WAYS: usize = 4;

struct CachedZoneEntry {
    key: ZoneCacheKey,
    traversable: Arc<Vec<u8>>,
    slot: Arc<Vec<u32>>,
    zones: Arc<Vec<u32>>,
    last_use: u32,
}

struct ZoneCacheSet {
    ways: [Option<CachedZoneEntry>; ZONE_CACHE_WAYS],
    clock: u32,
}

impl ZoneCacheSet {
    const EMPTY: Self = Self {
        ways: [const { None }; ZONE_CACHE_WAYS],
        clock: 0,
    };

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(e) = slot.as_mut() {
                    e.last_use = (i as u32) + 1;
                }
            }
            self.clock = (ZONE_CACHE_WAYS as u32) + 1;
        }
        self.clock += 1;
        self.clock
    }
}

const TRAV_T_UNKNOWN: u8 = 1 << 0;
const TRAV_T_PASSABLE: u8 = 1 << 1;
const TRAV_T_WATER: u8 = 1 << 2;
const TRAV_T_OCEAN: u8 = 1 << 3;

/// Compact per-ruleset lookup tables for computing all 8 `TraversalClass`
/// traversability bits of a tile in one pass (`u8` per tile, ~3.4 KB L1-resident),
/// avoiding repeated full-map scans over the 550 KB `Tile` array when a board or
/// decision view queries multiple `TraversalClass`es.
struct TravRuleFlags {
    terrain_flags: Vec<u8>,
    feature_impassable: Vec<bool>,
    district_naval_passage: Vec<bool>,
    district_defensible: Vec<bool>,
    wonder_naval_passage: Vec<bool>,
    golden_gate_bridge: Name,
}

impl TravRuleFlags {
    fn build(rules: &crate::rules::Rules) -> Self {
        let ocean = crate::name!("ocean");
        let naval_passage = crate::name!("naval_passage");
        let golden_gate_bridge = crate::name!("golden_gate_bridge");
        let city_center = crate::name!("city_center");
        let mut terrain_flags = Vec::new();
        for (&name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            let mut f = 0u8;
            if spec.unknown {
                f |= TRAV_T_UNKNOWN;
            }
            if spec.passable {
                f |= TRAV_T_PASSABLE;
            }
            if spec.water {
                f |= TRAV_T_WATER;
            }
            if name == ocean {
                f |= TRAV_T_OCEAN;
            }
            terrain_flags[id] = f;
        }
        let mut feature_impassable = Vec::new();
        for (&name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_impassable.len() {
                feature_impassable.resize(id + 1, false);
            }
            feature_impassable[id] = spec.impassable;
        }
        let mut district_naval_passage = Vec::new();
        let mut district_defensible = Vec::new();
        for (&name, spec) in &rules.districts {
            let id = name.id() as usize;
            if id >= district_naval_passage.len() {
                district_naval_passage.resize(id + 1, false);
                district_defensible.resize(id + 1, false);
            }
            if !spec.effects.is_empty()
                && spec.effects.get("naval_passage").copied().unwrap_or(0.0) > 0.0
            {
                district_naval_passage[id] = true;
            }
            if name != city_center && spec.defense > 0.0 {
                district_defensible[id] = true;
            }
        }
        let mut wonder_naval_passage = Vec::new();
        for (&name, spec) in &rules.wonders {
            let id = name.id() as usize;
            if id >= wonder_naval_passage.len() {
                wonder_naval_passage.resize(id + 1, false);
            }
            if !spec.effects.is_empty() && spec.effects.get_name(naval_passage).unwrap_or(0.0) > 0.0
            {
                wonder_naval_passage[id] = true;
            }
        }
        Self {
            terrain_flags,
            feature_impassable,
            district_naval_passage,
            district_defensible,
            wonder_naval_passage,
            golden_gate_bridge,
        }
    }

    #[inline(always)]
    fn district_is_defensible(&self, district: Name) -> bool {
        self.district_defensible
            .get(district.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    fn get(rules: &Arc<crate::rules::Rules>) -> Rc<Self> {
        thread_local! {
            static TABLES: PerRules<Rc<TravRuleFlags>> = const { PerRules::new() };
        }
        TABLES.with(|kept| kept.get(rules, |rules| Rc::new(Self::build(rules))))
    }

    /// 7-bit exact traversability bitmask for one tile across all 8
    /// `TraversalClass` combinations:
    /// - bits `0..4`: `!sea`, indexed by `(embark << 1) | ocean`
    /// - bits `4..6`: `sea` (without city center), indexed by `ocean`
    /// - bit `6`: `sea` iff `city_slots[idx]` names a city
    #[inline]
    fn tile_mask(&self, tile: &Tile) -> u8 {
        let tf = self
            .terrain_flags
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(0);
        if tile.feature.is_none() && tile.wonder.is_none() {
            let common = tf & (TRAV_T_UNKNOWN | TRAV_T_WATER | TRAV_T_PASSABLE);
            if common == TRAV_T_PASSABLE && tile.district.is_none() {
                return 0x4F;
            }
            if common == (TRAV_T_WATER | TRAV_T_PASSABLE) && !tile.still_walked {
                return if (tf & TRAV_T_OCEAN) != 0 { 0x28 } else { 0x3C };
            }
            if common == 0 {
                return 0;
            }
        }
        if (tf & TRAV_T_UNKNOWN) != 0 {
            return if tile.assumed_traversable {
                0x3F
            } else if tile.assumed_navigable {
                0x30
            } else {
                0
            };
        }
        let feature_ok = !tile.feature.is_some_and(|f| {
            self.feature_impassable
                .get(f.id() as usize)
                .copied()
                .unwrap_or(false)
        });
        if (tf & TRAV_T_PASSABLE) == 0 || !feature_ok {
            return 0;
        }
        if (tf & TRAV_T_WATER) == 0 {
            let static_naval = (!tile.pillaged
                && tile.district.is_some_and(|d| {
                    self.district_naval_passage
                        .get(d.id() as usize)
                        .copied()
                        .unwrap_or(false)
                }))
                || tile.wonder.is_some_and(|w| {
                    self.wonder_naval_passage
                        .get(w.id() as usize)
                        .copied()
                        .unwrap_or(false)
                });
            if static_naval {
                0x3F
            } else {
                0x4F
            }
        } else {
            let by_ocean = if (tf & TRAV_T_OCEAN) != 0 { 0b10 } else { 0b11 };
            let mut mask = (by_ocean << 4) | (by_ocean << 2);
            if tile.still_walked || tile.wonder == Some(self.golden_gate_bridge) {
                mask |= by_ocean;
            }
            mask
        }
    }

    fn build_tile_bits(&self, tiles: &[Tile]) -> Arc<Vec<u8>> {
        let mut bits = Vec::with_capacity(tiles.len());
        for tile in tiles {
            bits.push(self.tile_mask(tile));
        }
        Arc::new(bits)
    }

    fn patch_tile_bits(
        &self,
        prev_bits: &Arc<Vec<u8>>,
        grid: &crate::world::TileGrid,
        tiles: &[Tile],
        writes: &[(u64, u64, Option<Pos>)],
    ) -> Arc<Vec<u8>> {
        let mut owned: Option<Vec<u8>> = None;
        for &(_, _, pos_opt) in writes {
            let Some(idx) = pos_opt.and_then(|pos| grid.index_of(pos)) else {
                return self.build_tile_bits(tiles);
            };
            let fresh = self.tile_mask(&tiles[idx]);
            let cur = match owned.as_ref() {
                Some(v) => v[idx],
                None => prev_bits[idx],
            };
            if cur != fresh {
                owned.get_or_insert_with(|| prev_bits.as_ref().clone())[idx] = fresh;
            }
        }
        match owned {
            Some(v) => Arc::new(v),
            None => Arc::clone(prev_bits),
        }
    }
}

#[inline]
fn extract_traversable_from_bits(
    class: TraversalClass,
    flags: &[u8],
    city_slots: &[u32],
    out: &mut Vec<u8>,
) {
    out.clear();
    out.reserve(flags.len());
    if !class.sea {
        let bit = 1u8 << ((u8::from(class.embark) << 1) | u8::from(class.ocean));
        out.extend(flags.iter().map(|&f| u8::from((f & bit) != 0)));
    } else {
        let base_bit = 1u8 << (4 | u8::from(class.ocean));
        let city_bit = 1u8 << 6;
        let city_len = city_slots.len();
        for (idx, &f) in flags.iter().enumerate() {
            let ok = (f & base_bit) != 0
                || ((f & city_bit) != 0
                    && idx < city_len
                    && pos_map::CityIndex::names_a_city(Some(&city_slots[idx])));
            out.push(u8::from(ok));
        }
    }
}

const ROUTE_CITY_MASK_WORDS: usize = 8;
const ROUTE_CITY_MASK_LIMIT: usize = ROUTE_CITY_MASK_WORDS * 64;
const BOARD_OWNER_CITY_CACHE_CAP: usize = 16;
const OWNER_CITY_GEN_FAST_SLOTS: usize = 16;

static NEXT_OWNER_CITY_GEN: AtomicU64 = AtomicU64::new(1);

struct BoardOwnerCityEntry {
    slot_ptr: usize,
    slot_weak: std::sync::Weak<Vec<u32>>,
    tile_len: usize,
    tiles_state_id: u64,
    secondary_state_id: u64,
    owner_city_gen: u64,
    /// Per-tile `owner_city` id, or `u32::MAX` if unowned.
    tile_owner: Vec<u32>,
    /// Flat `(city_id, tile_index)` list for every tile with `owner_city`.
    owned_tiles: Vec<(u32, u32)>,
}

#[inline]
fn encode_route_tile_owner(owner_city: Option<u32>) -> u32 {
    owner_city.unwrap_or(u32::MAX)
}

#[inline]
fn resolve_board_owner_city_gen(grid: &crate::world::TileGrid) -> Option<u64> {
    let cur_state_id = grid.state_id();
    if cur_state_id == 0 {
        return None;
    }
    let slot_arc = grid.slot_arc();
    let slot_ptr = Arc::as_ptr(slot_arc) as usize;
    let tiles = grid.values().as_slice();
    let tile_len = tiles.len();
    let (last_state, last_slot, last_len, last_gen) = OWNER_CITY_GEN_LAST.get();
    if last_state == cur_state_id && last_slot == slot_ptr && last_len == tile_len {
        return Some(last_gen);
    }
    let fast_idx = (cur_state_id as usize) & (OWNER_CITY_GEN_FAST_SLOTS - 1);
    if let Some(gen) = OWNER_CITY_GEN_FAST.with(|cell| {
        let (st, sp, tl, g) = cell.borrow()[fast_idx];
        (st == cur_state_id && sp == slot_ptr && tl == tile_len).then_some(g)
    }) {
        OWNER_CITY_GEN_LAST.set((cur_state_id, slot_ptr, tile_len, gen));
        return Some(gen);
    }
    resolve_board_owner_city_gen_slow(
        grid,
        cur_state_id,
        slot_arc,
        slot_ptr,
        tiles,
        tile_len,
        fast_idx,
    )
}

#[cold]
#[inline(never)]
fn resolve_board_owner_city_gen_slow(
    grid: &crate::world::TileGrid,
    cur_state_id: u64,
    slot_arc: &Arc<Vec<u32>>,
    slot_ptr: usize,
    tiles: &[Tile],
    tile_len: usize,
    fast_idx: usize,
) -> Option<u64> {
    let resolved = BOARD_OWNER_CITY_TILES_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        // Pass 1: exact state hit (primary or secondary unchanged-owner branch).
        if let Some(pos) = cache.iter().position(|e| {
            e.slot_ptr == slot_ptr
                && e.tile_len == tile_len
                && (e.tiles_state_id == cur_state_id || e.secondary_state_id == cur_state_id)
                && e.slot_weak.strong_count() > 0
        }) {
            if pos != 0 {
                cache[..=pos].rotate_right(1);
            }
            return Some(cache[0].owner_city_gen);
        }
        // Pass 2: incremental delta from the shortest matching single-write chain.
        let mut best_chain: Option<(usize, usize)> = None;
        for (pos, e) in cache.iter().enumerate() {
            if e.slot_ptr != slot_ptr || e.tile_len != tile_len || e.slot_weak.strong_count() == 0 {
                continue;
            }
            if let Some(written) = grid.single_writes_since_state(e.tiles_state_id) {
                let len = written.len();
                if len <= 256 && best_chain.is_none_or(|(_, best_len)| len < best_len) {
                    best_chain = Some((pos, len));
                    if len <= 1 {
                        break;
                    }
                }
            }
        }
        if let Some((pos, _)) = best_chain {
            let parent_state_id = cache[pos].tiles_state_id;
            if let Some(written) = grid.single_writes_since_state(parent_state_id) {
                let mut all_positioned = true;
                let mut any_changed = false;
                for &(_, _, pos_opt) in written {
                    let Some(idx) = pos_opt.and_then(|p| grid.index_of(p)) else {
                        all_positioned = false;
                        break;
                    };
                    if tiles[idx].owner_city == Some(u32::MAX) {
                        all_positioned = false;
                        break;
                    }
                    if encode_route_tile_owner(tiles[idx].owner_city) != cache[pos].tile_owner[idx]
                    {
                        any_changed = true;
                    }
                }
                if all_positioned {
                    if !any_changed {
                        let e = &mut cache[pos];
                        e.secondary_state_id = e.tiles_state_id;
                        e.tiles_state_id = cur_state_id;
                        let gen = e.owner_city_gen;
                        if pos != 0 {
                            cache[..=pos].rotate_right(1);
                        }
                        return Some(gen);
                    }
                    let mut tile_owner = cache[pos].tile_owner.clone();
                    let mut owned_tiles = cache[pos].owned_tiles.clone();
                    for &(_, _, pos_opt) in written {
                        let idx = pos_opt
                            .and_then(|p| grid.index_of(p))
                            .expect("checked positioned write");
                        let fresh = encode_route_tile_owner(tiles[idx].owner_city);
                        let prev = tile_owner[idx];
                        if fresh == prev {
                            continue;
                        }
                        let idx_u32 = idx as u32;
                        if prev != u32::MAX {
                            if let Some(at) = owned_tiles.iter().position(|&(_, i)| i == idx_u32) {
                                if fresh != u32::MAX {
                                    owned_tiles[at].0 = fresh;
                                } else {
                                    owned_tiles.swap_remove(at);
                                }
                            } else if fresh != u32::MAX {
                                owned_tiles.push((fresh, idx_u32));
                            }
                        } else if fresh != u32::MAX {
                            owned_tiles.push((fresh, idx_u32));
                        }
                        tile_owner[idx] = fresh;
                    }
                    let owner_city_gen = NEXT_OWNER_CITY_GEN.fetch_add(1, Ordering::Relaxed);
                    if cache.len() >= BOARD_OWNER_CITY_CACHE_CAP {
                        cache.pop();
                    }
                    cache.insert(
                        0,
                        BoardOwnerCityEntry {
                            slot_ptr,
                            slot_weak: Arc::downgrade(slot_arc),
                            tile_len,
                            tiles_state_id: cur_state_id,
                            secondary_state_id: 0,
                            owner_city_gen,
                            tile_owner,
                            owned_tiles,
                        },
                    );
                    return Some(owner_city_gen);
                }
            }
        }
        // Pass 3: full scan once per new board or wholesale write.
        let mut tile_owner = Vec::with_capacity(tile_len);
        let mut owned_tiles = Vec::with_capacity(tile_len / 4);
        for (idx, tile) in tiles.iter().enumerate() {
            if tile.owner_city == Some(u32::MAX) {
                return None;
            }
            let encoded = encode_route_tile_owner(tile.owner_city);
            tile_owner.push(encoded);
            if encoded != u32::MAX {
                owned_tiles.push((encoded, idx as u32));
            }
        }
        let owner_city_gen = NEXT_OWNER_CITY_GEN.fetch_add(1, Ordering::Relaxed);
        if cache.len() >= BOARD_OWNER_CITY_CACHE_CAP {
            cache.pop();
        }
        cache.insert(
            0,
            BoardOwnerCityEntry {
                slot_ptr,
                slot_weak: Arc::downgrade(slot_arc),
                tile_len,
                tiles_state_id: cur_state_id,
                secondary_state_id: 0,
                owner_city_gen,
                tile_owner,
                owned_tiles,
            },
        );
        Some(owner_city_gen)
    });
    if let Some(gen) = resolved {
        OWNER_CITY_GEN_FAST.with(|cell| {
            cell.borrow_mut()[fast_idx] = (cur_state_id, slot_ptr, tile_len, gen);
        });
        OWNER_CITY_GEN_LAST.set((cur_state_id, slot_ptr, tile_len, gen));
    }
    resolved
}

fn fill_denied_city_tiles(
    owner_city_gen: u64,
    denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
    blocked_tile_words: &mut [u64],
) -> bool {
    BOARD_OWNER_CITY_TILES_CACHE.with(|cell| {
        let cache = cell.borrow();
        let Some(entry) = cache.iter().find(|e| e.owner_city_gen == owner_city_gen) else {
            return false;
        };
        for &(cid, idx_u32) in &entry.owned_tiles {
            let c = cid as usize;
            if c < ROUTE_CITY_MASK_LIMIT && (denied_city_bits[c >> 6] & (1u64 << (c & 63))) != 0 {
                let idx = idx_u32 as usize;
                blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
            }
        }
        true
    })
}

type RouteCityMasks = (
    bool,
    [u64; ROUTE_CITY_MASK_WORDS],
    [u64; ROUTE_CITY_MASK_WORDS],
    Option<Arc<Vec<u64>>>,
);

#[derive(Clone, Copy, PartialEq, Eq)]
struct RouteCityMaskKey {
    cities_loc_stamp: u64,
    cities_len: usize,
    tile_len: usize,
    slot_ptr: usize,
    city_slots_ptr: usize,
    owner_city_gen: u64,
    owner: usize,
    any_territory_denied: bool,
    access_bits: u64,
}

struct RouteCityMaskEntry {
    key: RouteCityMaskKey,
    slot_weak: std::sync::Weak<Vec<u32>>,
    city_slots_weak: std::sync::Weak<Vec<u32>>,
    fit: bool,
    denied: [u64; ROUTE_CITY_MASK_WORDS],
    foreign: [u64; ROUTE_CITY_MASK_WORDS],
    blocked_tile_bits: Option<Arc<Vec<u64>>>,
    last_use: u32,
}

struct RouteCityMaskSet {
    ways: [Option<RouteCityMaskEntry>; 4],
    clock: u32,
}

impl RouteCityMaskSet {
    const fn empty() -> Self {
        Self {
            ways: [const { None }; 4],
            clock: 0,
        }
    }

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(e) = slot.as_mut() {
                    e.last_use = (i as u32) + 1;
                }
            }
            self.clock = 5;
        }
        self.clock += 1;
        self.clock
    }
}

struct ZoneTravBitsEntry {
    zones_ptr: usize,
    zones_len: usize,
    zones_weak: std::sync::Weak<Vec<u32>>,
    bits: Arc<Vec<u64>>,
    last_use: u32,
}

struct ZoneTravBitsSet {
    ways: [Option<ZoneTravBitsEntry>; 4],
    clock: u32,
}

impl ZoneTravBitsSet {
    const fn empty() -> Self {
        Self {
            ways: [const { None }; 4],
            clock: 0,
        }
    }

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(e) = slot.as_mut() {
                    e.last_use = (i as u32) + 1;
                }
            }
            self.clock = 5;
        }
        self.clock += 1;
        self.clock
    }
}

#[inline]
fn zone_traversable_bits(zones: &Arc<Vec<u32>>) -> Arc<Vec<u64>> {
    let zones_ptr = Arc::as_ptr(zones) as usize;
    let zones_len = zones.len();
    let set_idx = (zones_ptr.wrapping_mul(0x9E37_79B9) >> 6) & 7;
    ZONE_TRAV_BITS_CACHE.with(|cell| {
        let mut sets = cell.borrow_mut();
        let set = &mut sets[set_idx];
        for w in 0..set.ways.len() {
            if let Some(entry) = set.ways[w].as_ref() {
                if entry.zones_ptr == zones_ptr
                    && entry.zones_len == zones_len
                    && entry.zones_weak.strong_count() > 0
                {
                    let res = Arc::clone(&entry.bits);
                    let stamp = set.tick();
                    if let Some(e) = set.ways[w].as_mut() {
                        e.last_use = stamp;
                    }
                    return res;
                }
            }
        }
        let mut bits = vec![0u64; zones_len.div_ceil(64)];
        for (idx, &z) in zones.iter().enumerate() {
            if z != 0 {
                bits[idx >> 6] |= 1u64 << (idx & 63);
            }
        }
        let built = Arc::new(bits);
        let mut victim = 0usize;
        let mut lru_use = u32::MAX;
        for (w, s) in set.ways.iter().enumerate() {
            match s {
                None => {
                    victim = w;
                    break;
                }
                Some(e) if e.zones_weak.strong_count() == 0 => {
                    victim = w;
                    break;
                }
                Some(e) if e.last_use < lru_use => {
                    lru_use = e.last_use;
                    victim = w;
                }
                _ => {}
            }
        }
        let stamp = set.tick();
        set.ways[victim] = Some(ZoneTravBitsEntry {
            zones_ptr,
            zones_len,
            zones_weak: Arc::downgrade(zones),
            bits: Arc::clone(&built),
            last_use: stamp,
        });
        built
    })
}

#[inline]
fn empty_flood_parents_arc() -> Arc<FloodParents> {
    static EMPTY: std::sync::OnceLock<Arc<FloodParents>> = std::sync::OnceLock::new();
    Arc::clone(EMPTY.get_or_init(|| Arc::new(FloodParents::default())))
}

struct FloodRegionScratch {
    gen: u16,
    seen_gen: Vec<u16>,
    touched: Vec<u32>,
}

impl FloodRegionScratch {
    const fn new() -> Self {
        Self {
            gen: 0,
            seen_gen: Vec::new(),
            touched: Vec::new(),
        }
    }
}

#[inline]
fn hash_traversable(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for chunk in chunks {
        let word = u64::from_ne_bytes(*chunk);
        h = (h.rotate_left(5) ^ word).wrapping_mul(0x517cc1b727220a95);
    }
    for &b in remainder {
        h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517cc1b727220a95);
    }
    h
}

const UNREACHABLE_COMPONENT_CACHE_CAP: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
struct UnreachableComponentKey {
    rules_ptr: usize,
    slot_ptr: usize,
    tile_len: usize,
    city_slots_ptr: usize,
    zones_ptr: usize,
    cities_loc_stamp: u64,
    owner: usize,
    class: TraversalClass,
    access_key: u64,
}

struct UnreachableComponentEntry {
    key: UnreachableComponentKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    slot_weak: std::sync::Weak<Vec<u32>>,
    city_slots_weak: std::sync::Weak<Vec<u32>>,
    zones_weak: std::sync::Weak<Vec<u32>>,
    border_blockers: Vec<(u32, Option<u32>)>,
    /// The cliffs along its edge, as (inside, outside). A city or a Golden
    /// Gate Bridge may open one without moving a zone label.
    cliff_blockers: Vec<(u32, u32)>,
    bits: TileBits,
}

type BoardZoneEntry = (TraversalClass, Arc<Vec<u8>>, Arc<Vec<u32>>);

struct BoardZonesCache {
    rules: std::sync::Weak<crate::rules::Rules>,
    grid: crate::world::TileGridWeak,
    width: i32,
    height: i32,
    topology: crate::world::Topology,
    has_sphere: bool,
    city_slots: Arc<Vec<u32>>,
    tile_trav_bits: Arc<Vec<u8>>,
    entries: Vec<BoardZoneEntry>,
}

impl BoardZonesCache {
    #[inline]
    fn matches_rules(&self, rules: &Arc<crate::rules::Rules>) -> bool {
        // `rules` is a live non-ZST `Arc` while `self.rules` pins the cached
        // allocation until eviction; pointer equality therefore implies liveness.
        std::ptr::eq(self.rules.as_ptr(), Arc::as_ptr(rules))
    }
}

const BOARD_ZONES_CACHE_CAP: usize = 16;

#[derive(Clone, Copy, Default)]
struct AStarNode {
    gen: u32,
    dist: u16,
    parent: u16,
}

#[derive(Default)]
struct TlsAStarScratch {
    astar_frontier: super::route_frontier::CompactRouteFrontier,
    path: Vec<Pos>,
    nodes: Vec<AStarNode>,
    gen: u32,
    coords_slot_ptr: usize,
    coords_slot_weak: std::sync::Weak<Vec<u32>>,
    coords_tile_len: usize,
    coords_first_pos: Pos,
    coords_last_pos: Pos,
    coords_fits_i16: bool,
    coords: Option<Arc<Vec<(i16, i16)>>>,
    passable_zones_ptr: usize,
    passable_zones_weak: std::sync::Weak<Vec<u32>>,
    passable_blocked_ptr: usize,
    passable_blocked_weak: std::sync::Weak<Vec<u64>>,
    passable_tile_count: usize,
    passable_bits: Vec<u64>,
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct MovementNode {
    score: f64,
    expanded: f64,
    gen: u32,
    zoc: u8,
}

#[cfg(not(test))]
const MAX_FIRST_ZOC_MASK: u8 = 0x3;
#[cfg(not(test))]
const MAX_FIRST_EXPANDED_BIT: u8 = 0x4;

/// Compact 16-byte movement flood node for `MAX_FIRST = true` (Dijkstra
/// max-remaining-movement order), where each node is expanded at most once so
/// `expanded` reduces to a single bit instead of an 8-byte `f64` (4 nodes per
/// 64-byte cache line with zero cache-line splits).
#[cfg(not(test))]
#[derive(Clone, Copy)]
struct MaxFirstNode {
    score: f64,
    gen: u32,
    flags: u8,
}

#[cfg(not(test))]
#[derive(Default)]
struct TlsMovementScratch {
    movement_frontier: Vec<usize>,
    movement_heap: std::collections::BinaryHeap<(u64, usize)>,
    movement_touched: Vec<usize>,
    nodes: Vec<MovementNode>,
    gen: u32,
    max_nodes: Vec<MaxFirstNode>,
    max_gen: u32,
}

/// Compact immutable 4-byte-per-tile `(2*q + r, r)` coordinate table (~13.6 KB
/// for a 3,404-tile map vs ~550 KB for `&[Tile]`), keyed only by the map's
/// stable `(slot_ptr, tile_len)` so it stays L1-cache resident and precomputes
/// `2*q + r` for planar cylinder distance while keeping exact recovery of
/// `q = (x - r) >> 1`.
struct AStarCoordsEntry {
    slot_ptr: usize,
    slot_weak: std::sync::Weak<Vec<u32>>,
    tile_len: usize,
    first_pos: Pos,
    last_pos: Pos,
    fits_i16: bool,
    coords: Arc<Vec<(i16, i16)>>,
}

#[inline]
fn astar_meta_audit_enabled() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STATE: AtomicU8 = AtomicU8::new(0);
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            #[cold]
            fn init() -> bool {
                let on = std::env::var_os("CIVVIS_ASTAR_META_AUDIT").is_some();
                STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                on
            }
            init()
        }
    }
}

thread_local! {
    static ZONE_CACHE: RefCell<Box<[ZoneCacheSet]>> = RefCell::new(
        (0..ZONE_CACHE_SETS)
            .map(|_| ZoneCacheSet::EMPTY)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    static BOARD_ZONES_CACHE: RefCell<Vec<BoardZonesCache>> = const { RefCell::new(Vec::new()) };
    static ROUTING_TRAV_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static UNREACHABLE_COMPONENT_CACHE: RefCell<Vec<UnreachableComponentEntry>> =
        const { RefCell::new(Vec::new()) };
    static FLOOD_REGION_SCRATCH: RefCell<FloodRegionScratch> =
        const { RefCell::new(FloodRegionScratch::new()) };
    static REACHED_SCRATCH: RefCell<Vec<(usize, Pos)>> = const { RefCell::new(Vec::new()) };
    static RING1_SCRATCH: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static BOARD_ASTAR_COORDS_CACHE: RefCell<Vec<AStarCoordsEntry>> = const { RefCell::new(Vec::new()) };
    static TLS_ASTAR_SCRATCH: RefCell<TlsAStarScratch> =
        RefCell::new(TlsAStarScratch::default());
    static ROUTE_CITY_MASK_CACHE: RefCell<Box<[RouteCityMaskSet]>> = RefCell::new(
        (0..32)
            .map(|_| RouteCityMaskSet::empty())
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    static OWNER_CITY_GEN_LAST: std::cell::Cell<(u64, usize, usize, u64)> =
        const { std::cell::Cell::new((0, 0, 0, 0)) };
    static OWNER_CITY_GEN_FAST: RefCell<[(u64, usize, usize, u64); OWNER_CITY_GEN_FAST_SLOTS]> =
        const { RefCell::new([(0, 0, 0, 0); OWNER_CITY_GEN_FAST_SLOTS]) };
    static BOARD_OWNER_CITY_TILES_CACHE: RefCell<Vec<BoardOwnerCityEntry>> =
        const { RefCell::new(Vec::new()) };
    static ZONE_TRAV_BITS_CACHE: RefCell<Box<[ZoneTravBitsSet]>> = RefCell::new(
        (0..8)
            .map(|_| ZoneTravBitsSet::empty())
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    #[cfg(not(test))]
    static TLS_MOVEMENT_SCRATCH: RefCell<TlsMovementScratch> =
        RefCell::new(TlsMovementScratch::default());
}

type AstarCoords = Arc<Vec<(i16, i16)>>;

#[cold]
#[inline(never)]
fn resolve_board_astar_coords(
    slot_arc: &Arc<Vec<u32>>,
    slot_ptr: usize,
    tile_count: usize,
    first_pos: Pos,
    last_pos: Pos,
    map_tiles: &[Tile],
) -> (bool, Option<AstarCoords>) {
    BOARD_ASTAR_COORDS_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache.iter().position(|e| {
            e.slot_ptr == slot_ptr
                && e.tile_len == tile_count
                && e.first_pos == first_pos
                && e.last_pos == last_pos
        }) {
            if pos != 0 {
                cache[..=pos].rotate_right(1);
            }
            let e = &cache[0];
            return (e.fits_i16, e.fits_i16.then(|| Arc::clone(&e.coords)));
        }
        let mut fits_i16 = true;
        let mut coords = Vec::with_capacity(tile_count);
        for t in map_tiles {
            let x2 = t.pos.0.checked_mul(2).and_then(|v| v.checked_add(t.pos.1));
            if let (Some(x), Ok(r)) = (
                x2.and_then(|v| i16::try_from(v).ok()),
                i16::try_from(t.pos.1),
            ) {
                coords.push((x, r));
            } else {
                fits_i16 = false;
                coords.clear();
                break;
            }
        }
        let shared = Arc::new(coords);
        const MAX_COORDS_SLOTS: usize = 16;
        if cache.len() >= MAX_COORDS_SLOTS {
            if let Some(dead) = cache.iter().position(|e| e.slot_weak.strong_count() == 0) {
                cache.remove(dead);
            } else {
                cache.pop();
            }
        }
        cache.insert(
            0,
            AStarCoordsEntry {
                slot_ptr,
                slot_weak: Arc::downgrade(slot_arc),
                tile_len: tile_count,
                first_pos,
                last_pos,
                fits_i16,
                coords: Arc::clone(&shared),
            },
        );
        (fits_i16, fits_i16.then_some(shared))
    })
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn astar_cyl_search(
    g: &Game,
    uid: u32,
    map_tiles: &[Tile],
    passable: &[u64],
    coords: &[(i16, i16)],
    table: &[crate::world::NeighborIndices],
    nodes: &mut [AStarNode],
    astar_frontier: &mut super::route_frontier::CompactRouteFrontier,
    cur_gen: u32,
    goal_idx: usize,
    w2: i32,
    to_x: i32,
    to_r: i32,
    range: i32,
) -> Option<usize> {
    if range == 0 {
        while let Some((estimate, traveled, cur_index)) = astar_frontier.pop() {
            let cur_node = nodes[cur_index];
            if cur_node.gen != cur_gen || i32::from(cur_node.dist) != traveled {
                continue;
            }
            if estimate == traveled {
                return Some(cur_index);
            }
            let next_distance = traveled + 1;
            let next_distance_u16 = next_distance as u16;
            let cur_tile = &map_tiles[cur_index];
            for &neighbor_index in table[cur_index].as_slice() {
                let index = neighbor_index as usize;
                if (passable[index >> 6] & (1u64 << (index & 63))) == 0 {
                    continue;
                }
                let slot = &mut nodes[index];
                if (slot.gen == cur_gen && next_distance_u16 >= slot.dist)
                    || g.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                {
                    continue;
                }
                *slot = AStarNode {
                    gen: cur_gen,
                    dist: next_distance_u16,
                    parent: cur_index as u16,
                };
                if index == goal_idx {
                    return Some(index);
                }
                let (x, r) = coords[index];
                let dr_abs = (i32::from(r) - to_r).abs();
                let at = (i32::from(x) - to_x).abs();
                let min_t = at.min((at - w2).abs());
                let to_go = (dr_abs + dr_abs.max(min_t)) >> 1;
                let next_est = next_distance + to_go;
                astar_frontier.push_after_pop(estimate, next_est, next_distance, index);
            }
        }
        return None;
    }
    while let Some((estimate, traveled, cur_index)) = astar_frontier.pop() {
        let cur_node = nodes[cur_index];
        if cur_node.gen != cur_gen || i32::from(cur_node.dist) != traveled {
            continue;
        }
        if estimate == traveled {
            return Some(cur_index);
        }
        let next_distance = traveled + 1;
        let next_distance_u16 = next_distance as u16;
        let cur_tile = &map_tiles[cur_index];
        for &neighbor_index in table[cur_index].as_slice() {
            let index = neighbor_index as usize;
            if (passable[index >> 6] & (1u64 << (index & 63))) == 0 {
                continue;
            }
            let slot = &mut nodes[index];
            if (slot.gen == cur_gen && next_distance_u16 >= slot.dist)
                || g.cliff_ends_road(uid, cur_tile, &map_tiles[index])
            {
                continue;
            }
            *slot = AStarNode {
                gen: cur_gen,
                dist: next_distance_u16,
                parent: cur_index as u16,
            };
            if index == goal_idx {
                return Some(index);
            }
            let (x, r) = coords[index];
            let dr_abs = (i32::from(r) - to_r).abs();
            let at = (i32::from(x) - to_x).abs();
            let min_t = at.min((at - w2).abs());
            let to_go = (dr_abs + dr_abs.max(min_t)) >> 1;
            let next_est = next_distance + (to_go - range).max(0);
            astar_frontier.push_after_pop(estimate, next_est, next_distance, index);
        }
    }
    None
}

/// Flood output that preserves dense tile indices directly for `keep_stops_indexed`,
/// eliminating per-tile `tiles.index_of` lookups and 16-byte tuple sorts.
struct IndexedReach(Vec<(usize, Pos)>);

impl MovementFloodOutput<f64> for IndexedReach {
    #[inline]
    fn reserve_reached(&mut self, count: usize) {
        self.0.reserve(count);
    }

    #[inline]
    fn push_reached(&mut self, _pos: Pos, _value: f64) {}

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, _value: f64) {
        self.0.push((index, pos));
    }
}

mod hidden_routes;
pub mod quick_roads;
pub(crate) mod route_lengths;

/// Each tile a movement flood improved, with the tile it was improved from.
pub(super) type FloodParents = crate::fast_map::FastMap<Pos, Pos>;

impl Game {
    pub fn can_move(&self, uid: u32, pos: Pos) -> bool {
        self.can_move_step(uid, pos, true)
    }

    /// The movement `uid` has left and the cost of one step onto `to`, when
    /// it cannot pay that step (see [`Self::can_pay_step`]). `None` when the
    /// step is affordable or the unit is unknown. Civilization VI charges the
    /// whole terrain cost before entering, so a unit with 1 point left stops
    /// in front of a 2-point hill and walks on next turn: the end of a move,
    /// not a hold.
    pub(crate) fn step_movement_shortfall(&self, uid: u32, to: Pos) -> Option<(f64, f64)> {
        let unit = self.units.get(&uid)?;
        (!self.can_pay_step(uid, unit.pos, to))
            .then(|| (unit.moves_left, self.unit_step_cost(uid, unit.pos, to)))
    }

    /// Every destination [`Self::path_to`] can answer this turn, with its
    /// exact path.
    ///
    /// A caller that compares several destinations from one unchanged board
    /// must not rebuild the same movement flood for each one.  Keep the
    /// `f64` arrival mode from `path_to` here: a tile inside enemy zone of
    /// control records zero movement, so the strict-improvement rule retains
    /// the same parent and tie-breaking path as an individual query.
    pub(crate) fn paths_to(&self, uid: u32) -> BTreeMap<Pos, Vec<Pos>> {
        let mut paths = BTreeMap::new();
        let Some(unit) = self.units.get(&uid) else {
            return paths;
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        // `path_to` treats the current tile as an empty legal path before it
        // checks movement, formation locks, or whether the tile can stop a
        // different unit.  Preserve that observable answer in the bulk form.
        paths.insert(start, Vec::new());
        if !self.formation_movement_locked_by_zoc(uid) {
            let _memo = self.movement_query_memo();
            let mut parent: crate::fast_map::FastMap<Pos, Pos> =
                crate::fast_map::FastMap::default();
            let mut reach: BTreeMap<Pos, f64> = BTreeMap::new();
            self.relax_movement_indexed_passer_into(
                uid,
                start,
                moves,
                self.neighbor_passer_indexed_for(unit, false),
                |next, cur| {
                    parent.insert(next, cur);
                },
                &mut reach,
            );
            for (to, _) in reach {
                if to == start || !self.can_stop(uid, to) {
                    continue;
                }
                let mut path = vec![to];
                let mut cur = to;
                while let Some(previous) = parent.get(&cur) {
                    if *previous == start {
                        break;
                    }
                    path.push(*previous);
                    cur = *previous;
                }
                path.reverse();
                paths.insert(to, path);
            }
        }
        // `path_to` deliberately handles adjacent destinations through
        // `can_move`: that carries immediate movement/attack and linked-unit
        // gates which a longer-path flood has historically not asked.  Replace
        // the flood's answer for precisely those six destinations so this
        // bulk reader stays byte-for-byte equivalent to individual queries.
        for to in self.nbrs(start) {
            if self.can_move(uid, to) {
                paths.insert(to, vec![to]);
            } else {
                paths.remove(&to);
            }
        }
        paths
    }

    /// First step of a deterministic long-range route to `to`, stopping once
    /// the unit is within `stop_range`. Unlike `reachable`, this plans across
    /// future turns so AI units can detour around mountains, coastlines, and
    /// occupied choke points instead of getting stuck in a greedy local
    /// minimum. The returned step is still validated against the current
    /// turn by the caller's normal Move action.
    pub fn route_step(&self, uid: u32, to: Pos, stop_range: i32) -> Option<Pos> {
        self.route_step_and_len_with_unreachable(uid, to, stop_range, None)
            .map(|(step, _)| step)
    }

    /// Like [`Self::route_step`], and when `stop_range == 0` caches the exact
    /// reachable tile component if an A* search exhausts the open set without
    /// reaching `to`. Callers probing many targets for the same unmoved unit
    /// (patrol posts, exploration sweeps, naval approaches) then reject any
    /// further target outside that component in O(1) without re-flooding.
    pub(crate) fn route_step_with_unreachable(
        &self,
        uid: u32,
        to: Pos,
        stop_range: i32,
        reachable_component: &mut Option<TileBits>,
    ) -> Option<Pos> {
        if stop_range <= 0 {
            if let Some(component) = reachable_component.as_ref() {
                if !self
                    .map
                    .tiles
                    .index_of(to)
                    .is_some_and(|index| component.contains(index))
                {
                    return None;
                }
            }
        }
        self.route_step_and_len_with_unreachable(uid, to, stop_range, Some(reachable_component))
            .map(|(step, _)| step)
    }

    fn route_step_and_len(&self, uid: u32, to: Pos, stop_range: i32) -> Option<(Pos, usize)> {
        self.route_step_and_len_with_unreachable(uid, to, stop_range, None)
    }

    fn route_step_and_len_with_unreachable(
        &self,
        uid: u32,
        to: Pos,
        stop_range: i32,
        reachable_component: Option<&mut Option<TileBits>>,
    ) -> Option<(Pos, usize)> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let range = stop_range.max(0);
        if self.formation_movement_locked_by_zoc_for(unit)
            || self.wdist_capped(start, to, range) <= range
        {
            return None;
        }
        let tables = movement::movement_tables(&self.rules);
        let traversal = self.unit_traversal_for(unit, tables);
        let map_tiles = self.map.tiles.values().as_slice();
        let city_slots = self.city_by_pos.slots().as_slice();
        let adj = self.map.cached_neighbor_indices();
        let mut start_index_opt: Option<usize> = None;
        let mut to_index: Option<usize> = None;
        if range == 0 {
            let ti = self.map.tiles.index_of(to)?;
            to_index = Some(ti);
            let class = traversal?;
            let to_tile = &map_tiles[ti];
            if !tables.can_traverse_indexed(class, ti, to_tile, city_slots) {
                return None;
            }
            // Adjacent 1-step fast path: when `to` is a direct neighbor of
            // `start` and legally enterable, the shortest route is guaranteed
            // `(to, 1)` without computing routing zones or A* scratch.
            start_index_opt = self.map.tiles.index_of(start);
            if let Some(si) = start_index_opt {
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(table) => table[si].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(si);
                        fallback_nbrs.as_slice()
                    }
                };
                if nbrs.contains(&(ti as u32))
                    && self.entry_at_neighbor_resolved(
                        unit,
                        Some(class),
                        tables,
                        start,
                        ti,
                        to_tile,
                        false,
                    ) == Entry::Stop
                {
                    return Some((to, 1));
                }
            }
        } else if self.wdist_capped(start, to, range + 1) == range + 1 {
            // Range > 0 1-step fast path: pick the smallest tile index among
            // enterable neighbors of `start` within `range` of `to`, matching
            // `RouteFrontier`'s `(estimate=1, traveled=1, min index)` tie-break.
            start_index_opt = self.map.tiles.index_of(start);
            if let Some(si) = start_index_opt {
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(table) => table[si].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(si);
                        fallback_nbrs.as_slice()
                    }
                };
                let mut best: Option<(usize, Pos)> = None;
                for &ni in nbrs {
                    let idx = ni as usize;
                    if best.is_some_and(|(best_idx, _)| idx >= best_idx) {
                        continue;
                    }
                    let tile = &map_tiles[idx];
                    let pos = tile.pos;
                    if self.wdist_capped(pos, to, range) <= range
                        && self.entry_at_neighbor_resolved(
                            unit, traversal, tables, start, idx, tile, false,
                        ) == Entry::Stop
                    {
                        best = Some((idx, pos));
                    }
                }
                if let Some((_, step)) = best {
                    return Some((step, 1));
                }
            }
        }
        // Refresh the cheap epoch guard before consulting a retained path.
        // This lets a cache hit bypass the full connected-region proof while
        // still dropping paths after a map write, turn change, or city-count
        // change.
        self.refresh_routing_cache_stamp();
        let cached_candidate = {
            let routing = self.routing.borrow();
            routing
                .paths
                .iter()
                .find(|route| route.unit == uid && route.target == to && route.range == range)
                .and_then(|route| {
                    route
                        .path
                        .iter()
                        .position(|position| *position == start)
                        .and_then(|index| {
                            route.path.get(index + 1).copied().map(|step| {
                                (
                                    route.access_key,
                                    step,
                                    route.path.len().saturating_sub(index + 1),
                                )
                            })
                        })
                })
        };
        let mut cached_access = None;
        if let Some((route_access_key, step, remaining)) = cached_candidate {
            let territory_access = self.unit_territory_access(unit);
            if let Some(ti) = to_index {
                if map_tiles[ti]
                    .owner_city
                    .and_then(|cid| self.cities.owner_of(cid))
                    .is_some_and(|owner| !territory_access[owner])
                {
                    return None;
                }
            }
            let access_key = self.route_access_key(unit, territory_access.as_slice());
            if route_access_key == access_key && self.can_enter(unit.id, start, step) {
                return Some((step, remaining));
            }
            cached_access = Some((territory_access, access_key));
        }
        let class = traversal.unwrap_or_else(|| self.traversal_class_for(unit, false));
        let traversal_zones = self.routing_zones(class);
        if !self.zone_connected_in(start, &traversal_zones, to, range) {
            return None; // proven: no chain of traversable tiles links them
        }
        let (territory_access, access_key) = match cached_access {
            Some(pair) => pair,
            None => {
                let territory_access = self.unit_territory_access(unit);
                if let Some(ti) = to_index {
                    if map_tiles[ti]
                        .owner_city
                        .and_then(|cid| self.cities.owner_of(cid))
                        .is_some_and(|owner| !territory_access[owner])
                    {
                        return None;
                    }
                }
                let access_key = self.route_access_key(unit, territory_access.as_slice());
                (territory_access, access_key)
            }
        };
        let start_index = start_index_opt.or_else(|| self.map.tiles.index_of(start))?;
        let neg_key = self
            .closed_borders
            .is_empty()
            .then(|| UnreachableComponentKey {
                rules_ptr: Arc::as_ptr(&self.rules) as usize,
                slot_ptr: Arc::as_ptr(self.map.tiles.slot_arc()) as usize,
                tile_len: map_tiles.len(),
                city_slots_ptr: Arc::as_ptr(self.city_by_pos.slots()) as usize,
                zones_ptr: Arc::as_ptr(&traversal_zones) as usize,
                cities_loc_stamp: self.cities.location_stamp(),
                owner: unit.owner,
                class,
                access_key,
            });
        if let Some(neg_key) = neg_key {
            let fallback_nbrs;
            let start_neighbors = match adj {
                Some(table) => table[start_index].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(start_index);
                    fallback_nbrs.as_slice()
                }
            };
            let disproved = UNREACHABLE_COMPONENT_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                // All four backing `Arc`s are live in this frame while each
                // cache entry's `Weak` pins its allocation address until
                // eviction; matching `e.key` guarantees live identity without
                // four atomic `strong_count()` loads per probed entry.
                let pos = cache.iter().position(|e| {
                    e.key == neg_key
                        && e.bits.contains(start_index)
                        && e.border_blockers
                            .iter()
                            .all(|&(idx, expected)| map_tiles[idx as usize].owner_city == expected)
                        && e.cliff_blockers.iter().all(|&(inside, outside)| {
                            let inside = &map_tiles[inside as usize];
                            self.cliff_ends_road(uid, inside, &map_tiles[outside as usize])
                        })
                })?;
                if pos > 0 {
                    cache[..=pos].rotate_right(1);
                }
                let entry = &cache[0];
                let target_in_component = if range == 0 {
                    to_index.is_some_and(|idx| entry.bits.contains(idx))
                } else {
                    let mut hit = false;
                    self.map.for_each_disk(to, range, |p| {
                        if !hit
                            && self
                                .map
                                .tiles
                                .index_of(p)
                                .is_some_and(|i| entry.bits.contains(i))
                        {
                            hit = true;
                        }
                    });
                    hit
                };
                if !target_in_component {
                    let mut outside = [0u32; 6];
                    let mut outside_len = 0usize;
                    for &ni in start_neighbors {
                        if !entry.bits.contains(ni as usize) {
                            outside[outside_len] = ni;
                            outside_len += 1;
                        }
                    }
                    let bits =
                        (range == 0 && reachable_component.is_some()).then(|| entry.bits.clone());
                    Some((outside, outside_len, bits))
                } else {
                    None
                }
            });
            if let Some((outside, outside_len, bits_opt)) = disproved {
                let can_step_outside = outside[..outside_len].iter().any(|&ni| {
                    let idx = ni as usize;
                    self.entry_at_neighbor_resolved(
                        unit,
                        traversal,
                        tables,
                        start,
                        idx,
                        &map_tiles[idx],
                        false,
                    ) == Entry::Stop
                });
                if !can_step_outside {
                    if let (Some(slot), Some(bits)) = (reachable_component, bits_opt) {
                        *slot = Some(bits);
                    }
                    return None;
                }
            }
        }

        // A* keeps known-target routing cheap enough for high-throughput
        // self-play: the zone check above has already rejected disconnected
        // targets, so the consistent hex-distance heuristic bounds the search
        // to roughly the corridor of the route itself, however long the
        // detour. Tuple ordering gives deterministic tie-breaking.
        // Same A*, same tie-breaking, using a single packed 8-byte generation-stamped
        // node array per tile so reachable searches never push or reset touched lists.
        const NO_PARENT_16: u16 = u16::MAX;
        let _memo = self.movement_query_memo();
        let tile_count = self.map.tiles.len();
        let tunnels = self.tunnels();
        if tunnels.is_none() && self.plans_by_turns(unit.owner) {
            if let Some(path) = self.quickest_road(
                unit,
                start_index,
                to,
                range,
                territory_access.as_slice(),
                traversal_zones.as_slice(),
            ) {
                let step = *path.get(1)?;
                let remaining = path.len() - 1;
                let mut routing = self.routing.borrow_mut();
                routing.paths.retain(|route| route.unit != uid);
                routing.paths.push(PlannedRoute { unit: uid, target: to, range, access_key, path });
                return Some((step, remaining));
            }
        }
        if tile_count >= usize::from(u16::MAX) || tunnels.is_some() {
            return self.route_step_and_len_fallback(
                uid,
                unit,
                start,
                start_index,
                to,
                to_index,
                range,
                access_key,
                territory_access.as_slice(),
                &traversal_zones,
                neg_key,
                tunnels.as_deref(),
                reachable_component,
            );
        }
        TLS_ASTAR_SCRATCH.with(|cell| {
            let Ok(mut s) = cell.try_borrow_mut() else {
                return self.route_step_and_len_fallback(
                    uid,
                    unit,
                    start,
                    start_index,
                    to,
                    to_index,
                    range,
                    access_key,
                    territory_access.as_slice(),
                    &traversal_zones,
                    neg_key,
                    tunnels.as_deref(),
                    reachable_component,
                );
            };
            let TlsAStarScratch {
                astar_frontier,
                path,
                nodes,
                gen,
                coords_slot_ptr,
                coords_slot_weak,
                coords_tile_len,
                coords_first_pos,
                coords_last_pos,
                coords_fits_i16,
                coords: coords_cache,
                passable_zones_ptr,
                passable_zones_weak,
                passable_blocked_ptr,
                passable_blocked_weak,
                passable_tile_count,
                passable_bits,
            } = &mut *s;
            if nodes.len() < tile_count {
                nodes.resize(tile_count, AStarNode::default());
            }
            *gen = gen.wrapping_add(1);
            if *gen == 0 {
                nodes.fill(AStarNode::default());
                *gen = 1;
            }
            let cur_gen = *gen;
            astar_frontier.reset();
            path.clear();
            nodes[start_index] = AStarNode {
                gen: cur_gen,
                dist: 0,
                parent: NO_PARENT_16,
            };

            let mut goal = None;
            let city_slots = self.city_by_pos.slots().as_slice();
            let any_territory_denied = territory_access.iter().any(|&ok| !ok);
            let (city_bits_fit, denied_city_bits, foreign_city_bits, blocked_tile_bits) = self
                .build_route_city_masks(
                    unit.owner,
                    territory_access.as_slice(),
                    any_territory_denied,
                );
            // Every tile queued is measured against `to`. On a globe whose shared
            // table already holds the target's row, that is one read a tile; on a
            // planar cylinder map, hoist the width so the inner loop skips
            // topology dispatch on every edge.
            let toward = self
                .map
                .sphere()
                .and_then(|sphere| sphere.cached_row_to(to));
            let flat_cylinder_width = (toward.is_none()
                && self.map.sphere().is_none()
                && self.map.topology == crate::world::Topology::Cylinder)
                .then_some(self.map.width);
            let flat_rectangle = toward.is_none()
                && self.map.sphere().is_none()
                && self.map.topology == crate::world::Topology::Rectangle;
            let zones = traversal_zones.as_slice();
            let adj = self.map.cached_neighbor_indices();
            let blocked_tile_slice: Option<&[u64]> = blocked_tile_bits
                .as_deref()
                .filter(|bits| bits.len() * 64 >= tile_count)
                .map(Vec::as_slice);
            // Expand `start_index`'s 6 neighbors out-of-line once before the
            // A* loop so `neighbor_passer_indexed_with` and `can_stop_indexed`
            // never bloat the hot search loop's instruction cache or register set.
            let (start_blocked_dynamic, start_entered_outside, pushed_any) = self
                .expand_astar_start(
                    uid,
                    unit,
                    traversal,
                    start,
                    start_index,
                    to,
                    to_index,
                    range,
                    cur_gen,
                    territory_access.as_slice(),
                    any_territory_denied,
                    city_bits_fit,
                    &denied_city_bits,
                    &foreign_city_bits,
                    blocked_tile_slice,
                    map_tiles,
                    city_slots,
                    zones,
                    adj,
                    flat_cylinder_width,
                    flat_rectangle,
                    nodes,
                    astar_frontier,
                );
            let meta_audit = astar_meta_audit_enabled();
            let word_count = tile_count.div_ceil(64);
            let run_search = pushed_any || meta_audit;
            let passable_slice: Option<&[u64]> = if run_search {
                if let Some(blocked_arc) = blocked_tile_bits
                    .as_ref()
                    .filter(|bits| bits.len() * 64 >= tile_count)
                {
                    let z_ptr = Arc::as_ptr(&traversal_zones) as usize;
                    let b_ptr = Arc::as_ptr(blocked_arc) as usize;
                    let reuse = *passable_tile_count == tile_count
                        && *passable_zones_ptr == z_ptr
                        && *passable_blocked_ptr == b_ptr
                        && passable_bits.len() >= word_count;
                    if !reuse {
                        let trav_bits_arc = zone_traversable_bits(&traversal_zones);
                        let trav_bits = trav_bits_arc.as_slice();
                        let blocked = blocked_arc.as_slice();
                        if passable_bits.len() < word_count {
                            passable_bits.resize(word_count, 0);
                        }
                        for w in 0..word_count {
                            passable_bits[w] = trav_bits[w] & !blocked[w];
                        }
                        *passable_zones_ptr = z_ptr;
                        *passable_zones_weak = Arc::downgrade(&traversal_zones);
                        *passable_blocked_ptr = b_ptr;
                        *passable_blocked_weak = Arc::downgrade(blocked_arc);
                        *passable_tile_count = tile_count;
                    }
                    Some(&passable_bits[..word_count])
                } else {
                    None
                }
            } else {
                None
            };
            if meta_audit {
                self.audit_astar_passable(
                    unit.owner,
                    tile_count,
                    &traversal_zones,
                    passable_slice,
                    territory_access.as_slice(),
                    any_territory_denied,
                    city_bits_fit,
                    &denied_city_bits,
                    &foreign_city_bits,
                    map_tiles,
                    city_slots,
                );
            }
            let coords_slice: Option<&[(i16, i16)]> = if tile_count > 0 && passable_slice.is_some()
            {
                let slot_arc = self.map.tiles.slot_arc();
                let slot_ptr = Arc::as_ptr(slot_arc) as usize;
                let first_pos = map_tiles[0].pos;
                let last_pos = map_tiles[tile_count - 1].pos;
                let reuse = *coords_slot_ptr == slot_ptr
                    && *coords_tile_len == tile_count
                    && *coords_first_pos == first_pos
                    && *coords_last_pos == last_pos;
                if !reuse {
                    let (fits, arc_opt) = resolve_board_astar_coords(
                        slot_arc, slot_ptr, tile_count, first_pos, last_pos, map_tiles,
                    );
                    *coords_slot_ptr = slot_ptr;
                    *coords_slot_weak = Arc::downgrade(slot_arc);
                    *coords_tile_len = tile_count;
                    *coords_first_pos = first_pos;
                    *coords_last_pos = last_pos;
                    *coords_fits_i16 = fits;
                    *coords_cache = arc_opt;
                }
                coords_cache
                    .as_deref()
                    .filter(|c| *coords_fits_i16 && c.len() == tile_count)
                    .map(Vec::as_slice)
            } else {
                None
            };
            if meta_audit {
                self.audit_astar_coords(coords_slice, map_tiles);
            }
            let cyl_dist = flat_cylinder_width.and_then(|width| {
                (width > 0
                    && i32::from(i16::MAX)
                        .saturating_mul(3)
                        .saturating_add(to.0.abs().saturating_mul(2))
                        .saturating_add(to.1.abs())
                        .saturating_add(width.saturating_mul(2))
                        < i32::MAX / 2)
                    .then_some((width << 1, (to.0 << 1) + to.1, to.1))
            });
            if pushed_any {
                goal = if let (Some(passable), Some(coords), Some((w2, to_x, to_r)), Some(table)) =
                    (passable_slice, coords_slice, cyl_dist, adj)
                {
                    astar_cyl_search(
                        self,
                        uid,
                        map_tiles,
                        passable,
                        coords,
                        table,
                        nodes,
                        astar_frontier,
                        cur_gen,
                        to_index.unwrap_or(usize::MAX),
                        w2,
                        to_x,
                        to_r,
                        range,
                    )
                } else {
                    self.astar_generic_search(
                        uid,
                        unit.owner,
                        start,
                        start_index,
                        to,
                        to_index,
                        range,
                        cur_gen,
                        territory_access.as_slice(),
                        any_territory_denied,
                        city_bits_fit,
                        &denied_city_bits,
                        &foreign_city_bits,
                        map_tiles,
                        city_slots,
                        zones,
                        adj,
                        passable_slice,
                        coords_slice,
                        cyl_dist,
                        flat_cylinder_width,
                        flat_rectangle,
                        toward.as_ref(),
                        nodes,
                        astar_frontier,
                    )
                };
            }
            let Some(mut cursor) = goal else {
                self.record_unreachable_component(
                    uid,
                    unit.owner,
                    start_index,
                    tile_count,
                    range,
                    cur_gen,
                    start_blocked_dynamic,
                    start_entered_outside,
                    territory_access.as_slice(),
                    any_territory_denied,
                    city_bits_fit,
                    &denied_city_bits,
                    &foreign_city_bits,
                    map_tiles,
                    city_slots,
                    &traversal_zones,
                    adj,
                    nodes,
                    neg_key,
                    reachable_component,
                );
                return None;
            };
            path.push(map_tiles[cursor].pos);
            while cursor != start_index {
                let previous = nodes[cursor].parent;
                if previous == NO_PARENT_16 {
                    return None;
                }
                cursor = previous as usize;
                path.push(map_tiles[cursor].pos);
            }
            path.reverse();
            let step = *path.get(1)?;
            let remaining = path.len().saturating_sub(1);
            let mut routing = self.routing.borrow_mut();
            if let Some(existing) = routing.paths.iter_mut().find(|route| route.unit == uid) {
                existing.target = to;
                existing.range = range;
                existing.access_key = access_key;
                std::mem::swap(&mut existing.path, path);
                path.clear();
            } else {
                routing.paths.push(PlannedRoute {
                    unit: uid,
                    target: to,
                    range,
                    access_key,
                    path: std::mem::take(path),
                });
            }
            Some((step, remaining))
        })
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn audit_astar_passable(
        &self,
        unit_owner: usize,
        tile_count: usize,
        traversal_zones: &Arc<Vec<u32>>,
        passable_slice: Option<&[u64]>,
        territory_access: &[bool],
        any_territory_denied: bool,
        city_bits_fit: bool,
        denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        foreign_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        map_tiles: &[Tile],
        city_slots: &[u32],
    ) {
        let zones = traversal_zones.as_slice();
        let trav_bits_arc = zone_traversable_bits(traversal_zones);
        let trav_bits = trav_bits_arc.as_slice();
        for (idx, &z) in zones.iter().enumerate() {
            let bit = (trav_bits[idx >> 6] & (1u64 << (idx & 63))) != 0;
            assert_eq!(
                bit,
                z != 0,
                "CIVVIS_ASTAR_META_AUDIT: stale zone_traversable_bits at index {idx} on turn {}",
                self.turn
            );
        }
        if let Some(passable) = passable_slice {
            for idx in 0..tile_count {
                let bit = (passable[idx >> 6] & (1u64 << (idx & 63))) != 0;
                let expected = zones[idx] != 0
                    && self.can_path_through_index_fast(
                        unit_owner,
                        idx,
                        territory_access,
                        any_territory_denied,
                        city_bits_fit,
                        denied_city_bits,
                        foreign_city_bits,
                        map_tiles,
                        city_slots,
                    );
                assert_eq!(
                    bit, expected,
                    "CIVVIS_ASTAR_META_AUDIT: stale passable_bits at index {idx} on turn {}",
                    self.turn
                );
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn audit_astar_coords(&self, coords_slice: Option<&[(i16, i16)]>, map_tiles: &[Tile]) {
        if let Some(cs) = coords_slice {
            for (idx, (&(x, r), t)) in cs.iter().zip(map_tiles.iter()).enumerate() {
                let q = (i32::from(x) - i32::from(r)) >> 1;
                assert_eq!(
                    (q, i32::from(r)),
                    t.pos,
                    "CIVVIS_ASTAR_META_AUDIT: stale AStarCoords at index {idx} on turn {}",
                    self.turn
                );
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn astar_generic_search(
        &self,
        uid: u32,
        unit_owner: usize,
        start: Pos,
        start_index: usize,
        to: Pos,
        to_index: Option<usize>,
        range: i32,
        cur_gen: u32,
        territory_access: &[bool],
        any_territory_denied: bool,
        city_bits_fit: bool,
        denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        foreign_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        map_tiles: &[Tile],
        city_slots: &[u32],
        zones: &[u32],
        adj: Option<&[crate::world::NeighborIndices]>,
        passable_slice: Option<&[u64]>,
        coords_slice: Option<&[(i16, i16)]>,
        cyl_dist: Option<(i32, i32, i32)>,
        flat_cylinder_width: Option<i32>,
        flat_rectangle: bool,
        toward: Option<&crate::sphere::RowTo<'_>>,
        nodes: &mut [AStarNode],
        astar_frontier: &mut super::route_frontier::CompactRouteFrontier,
    ) -> Option<usize> {
        let _ = (start, start_index);
        while let Some((estimate, traveled, cur_index)) = astar_frontier.pop() {
            let cur_node = nodes[cur_index];
            if cur_node.gen != cur_gen || i32::from(cur_node.dist) != traveled {
                continue;
            }
            #[cfg(debug_assertions)]
            {
                let cur = if cur_index == start_index {
                    start
                } else {
                    map_tiles[cur_index].pos
                };
                debug_assert_eq!(estimate == traveled, self.wdist(cur, to) <= range);
            }
            if estimate == traveled {
                return Some(cur_index);
            }
            let next_distance = traveled + 1;
            let next_distance_u16 = next_distance as u16;
            let cur_tile = &map_tiles[cur_index];
            let neighbors = match adj {
                Some(table) => table[cur_index],
                None => self.map.neighbor_indices(cur_index),
            };
            if let Some(passable) = passable_slice {
                if let Some(coords) = coords_slice {
                    for &neighbor_index in neighbors.as_slice() {
                        let index = neighbor_index as usize;
                        if (passable[index >> 6] & (1u64 << (index & 63))) == 0 {
                            continue;
                        }
                        let slot = &mut nodes[index];
                        if (slot.gen == cur_gen && next_distance_u16 >= slot.dist)
                            || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                        {
                            continue;
                        }
                        *slot = AStarNode {
                            gen: cur_gen,
                            dist: next_distance_u16,
                            parent: cur_index as u16,
                        };
                        if to_index == Some(index) {
                            return Some(index);
                        }
                        let (x, r) = coords[index];
                        let to_go = if let Some((w2, to_x, to_r)) = cyl_dist {
                            let dr_abs = (i32::from(r) - to_r).abs();
                            let at = (i32::from(x) - to_x).abs();
                            let min_t = at.min((at - w2).abs());
                            (dr_abs + dr_abs.max(min_t)) >> 1
                        } else {
                            let n = ((i32::from(x) - i32::from(r)) >> 1, i32::from(r));
                            if let Some(width) = flat_cylinder_width {
                                crate::hex::wdistance(n, to, width)
                            } else if flat_rectangle {
                                crate::hex::distance(n, to)
                            } else {
                                toward
                                    .and_then(|row| row.distance_from(n))
                                    .unwrap_or_else(|| self.wdist(n, to))
                            }
                        };
                        let next_est = next_distance + (to_go - range).max(0);
                        astar_frontier.push_after_pop(estimate, next_est, next_distance, index);
                    }
                } else {
                    for &neighbor_index in neighbors.as_slice() {
                        let index = neighbor_index as usize;
                        if (passable[index >> 6] & (1u64 << (index & 63))) == 0 {
                            continue;
                        }
                        let slot = &mut nodes[index];
                        if (slot.gen == cur_gen && next_distance_u16 >= slot.dist)
                            || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                        {
                            continue;
                        }
                        *slot = AStarNode {
                            gen: cur_gen,
                            dist: next_distance_u16,
                            parent: cur_index as u16,
                        };
                        if to_index == Some(index) {
                            return Some(index);
                        }
                        let n = map_tiles[index].pos;
                        let to_go = if let Some(width) = flat_cylinder_width {
                            crate::hex::wdistance(n, to, width)
                        } else if flat_rectangle {
                            crate::hex::distance(n, to)
                        } else {
                            toward
                                .and_then(|row| row.distance_from(n))
                                .unwrap_or_else(|| self.wdist(n, to))
                        };
                        let estimate = next_distance + (to_go - range).max(0);
                        astar_frontier.push(estimate, next_distance, index);
                    }
                }
            } else {
                for &neighbor_index in neighbors.as_slice() {
                    let index = neighbor_index as usize;
                    if zones[index] == 0 {
                        continue;
                    }
                    let slot = nodes[index];
                    if (slot.gen == cur_gen && next_distance_u16 >= slot.dist)
                        || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                    {
                        continue;
                    }
                    let enterable = self.can_path_through_index_fast(
                        unit_owner,
                        index,
                        territory_access,
                        any_territory_denied,
                        city_bits_fit,
                        denied_city_bits,
                        foreign_city_bits,
                        map_tiles,
                        city_slots,
                    );
                    #[cfg(debug_assertions)]
                    debug_assert_eq!(
                        enterable,
                        self.can_path_through_known_traversable(
                            uid,
                            map_tiles[index].pos,
                            territory_access
                        )
                    );
                    if !enterable {
                        continue;
                    }
                    nodes[index] = AStarNode {
                        gen: cur_gen,
                        dist: next_distance_u16,
                        parent: cur_index as u16,
                    };
                    if to_index == Some(index) {
                        return Some(index);
                    }
                    let n = map_tiles[index].pos;
                    let to_go = if let Some(width) = flat_cylinder_width {
                        crate::hex::wdistance(n, to, width)
                    } else if flat_rectangle {
                        crate::hex::distance(n, to)
                    } else {
                        toward
                            .and_then(|row| row.distance_from(n))
                            .unwrap_or_else(|| self.wdist(n, to))
                    };
                    let estimate = next_distance + (to_go - range).max(0);
                    astar_frontier.push(estimate, next_distance, index);
                }
            }
        }
        None
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn record_unreachable_component(
        &self,
        uid: u32,
        unit_owner: usize,
        start_index: usize,
        tile_count: usize,
        range: i32,
        cur_gen: u32,
        start_blocked_dynamic: bool,
        start_entered_outside: bool,
        territory_access: &[bool],
        any_territory_denied: bool,
        city_bits_fit: bool,
        denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        foreign_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        map_tiles: &[Tile],
        city_slots: &[u32],
        traversal_zones: &Arc<Vec<u32>>,
        adj: Option<&[crate::world::NeighborIndices]>,
        nodes: &[AStarNode],
        neg_key: Option<UnreachableComponentKey>,
        reachable_component: Option<&mut Option<TileBits>>,
    ) {
        let zones = traversal_zones.as_slice();
        let can_cache_component = neg_key.is_some()
            && !start_blocked_dynamic
            && !start_entered_outside
            && zones[start_index] != 0
            && self.can_path_through_index_fast(
                unit_owner,
                start_index,
                territory_access,
                any_territory_denied,
                city_bits_fit,
                denied_city_bits,
                foreign_city_bits,
                map_tiles,
                city_slots,
            );
        let want_caller_bits = range == 0 && reachable_component.is_some();
        if !can_cache_component && !want_caller_bits {
            return;
        }
        let mut bits = TileBits::with_capacity(tile_count);
        for (index, node) in nodes.iter().take(tile_count).enumerate() {
            if node.gen == cur_gen && (node.dist != 0 || index == start_index) {
                bits.insert(index);
            }
        }
        if let (true, Some(neg_key)) = (can_cache_component, neg_key) {
            if want_caller_bits {
                if let Some(slot) = reachable_component {
                    *slot = Some(bits.clone());
                }
            }
            let mut border_blockers = Vec::new();
            let mut cliff_blockers = Vec::new();
            for index in bits.iter() {
                let fallback_nbrs;
                let nbrs = match adj {
                    Some(table) => table[index].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                };
                for &ni in nbrs {
                    let n_idx = ni as usize;
                    if bits.contains(n_idx) || zones[n_idx] == 0 {
                        continue;
                    }
                    if map_tiles[n_idx].owner_city.is_some() {
                        border_blockers.push((ni, map_tiles[n_idx].owner_city));
                    }
                    if self.cliff_ends_road(uid, &map_tiles[index], &map_tiles[n_idx]) {
                        cliff_blockers.push((index as u32, ni));
                    }
                }
            }
            border_blockers.sort_unstable();
            border_blockers.dedup();
            let entry = UnreachableComponentEntry {
                key: neg_key,
                rules_weak: Arc::downgrade(&self.rules),
                slot_weak: Arc::downgrade(self.map.tiles.slot_arc()),
                city_slots_weak: Arc::downgrade(self.city_by_pos.slots()),
                zones_weak: Arc::downgrade(traversal_zones),
                border_blockers,
                cliff_blockers,
                bits,
            };
            UNREACHABLE_COMPONENT_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache.len() >= UNREACHABLE_COMPONENT_CACHE_CAP {
                    if let Some(dead) = cache.iter().position(|e| {
                        e.rules_weak.strong_count() == 0
                            || e.slot_weak.strong_count() == 0
                            || e.city_slots_weak.strong_count() == 0
                            || e.zones_weak.strong_count() == 0
                    }) {
                        cache.remove(dead);
                    } else {
                        cache.pop();
                    }
                }
                cache.insert(0, entry);
            });
        } else if want_caller_bits {
            if let Some(slot) = reachable_component {
                *slot = Some(bits);
            }
        }
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn expand_astar_start(
        &self,
        uid: u32,
        unit: &Unit,
        traversal: Option<TraversalClass>,
        start: Pos,
        start_index: usize,
        to: Pos,
        to_index: Option<usize>,
        range: i32,
        cur_gen: u32,
        territory_access: &[bool],
        any_territory_denied: bool,
        city_bits_fit: bool,
        denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        foreign_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        blocked_tile_slice: Option<&[u64]>,
        map_tiles: &[Tile],
        city_slots: &[u32],
        zones: &[u32],
        adj: Option<&[crate::world::NeighborIndices]>,
        flat_cylinder_width: Option<i32>,
        flat_rectangle: bool,
        nodes: &mut [AStarNode],
        astar_frontier: &mut super::route_frontier::CompactRouteFrontier,
    ) -> (bool, bool, bool) {
        let mut start_blocked_dynamic = false;
        let mut start_entered_outside = false;
        let mut pushed_any = false;
        let start_tile = &map_tiles[start_index];
        let start_passer =
            self.neighbor_passer_indexed_with(unit, traversal, Some(territory_access), false);
        let tables = movement::movement_tables(&self.rules);
        let uflags = tables.unit_flags(unit.kind);
        let war_mask = self.war_mask_cached(unit.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        let neighbors = match adj {
            Some(table) => table[start_index],
            None => self.map.neighbor_indices(start_index),
        };
        let can_path_through = |index: usize| -> bool {
            if let Some(blocked) = blocked_tile_slice {
                let allowed = (blocked[index >> 6] & (1u64 << (index & 63))) == 0;
                #[cfg(debug_assertions)]
                debug_assert_eq!(
                    allowed,
                    self.can_path_through_index_fast(
                        unit.owner,
                        index,
                        territory_access,
                        any_territory_denied,
                        city_bits_fit,
                        denied_city_bits,
                        foreign_city_bits,
                        map_tiles,
                        city_slots,
                    )
                );
                allowed
            } else {
                self.can_path_through_index_fast(
                    unit.owner,
                    index,
                    territory_access,
                    any_territory_denied,
                    city_bits_fit,
                    denied_city_bits,
                    foreign_city_bits,
                    map_tiles,
                    city_slots,
                )
            }
        };
        for &neighbor_index in neighbors.as_slice() {
            let index = neighbor_index as usize;
            let dest_tile = &map_tiles[index];
            let n = dest_tile.pos;
            let occ = self.occ.get_index(index);
            let can_enter = if !has_gp_plots && occ.is_empty() {
                start_passer(start_index, index, start_tile, dest_tile)
            } else if occ.contains(&uid) {
                self.can_enter_neighbor(uid, start, n)
            } else {
                start_passer(start_index, index, start_tile, dest_tile)
                    && self.can_stop_indexed_with_tables(
                        unit,
                        tables,
                        uflags,
                        war_mask,
                        has_gp_plots,
                        index,
                        n,
                    )
            };
            #[cfg(debug_assertions)]
            debug_assert_eq!(can_enter, self.can_enter_neighbor(uid, start, n));
            if !can_enter {
                if !start_blocked_dynamic && zones[index] != 0 && can_path_through(index) {
                    start_blocked_dynamic = true;
                }
                continue;
            }
            if !start_entered_outside && (zones[index] == 0 || !can_path_through(index)) {
                start_entered_outside = true;
            }
            nodes[index] = AStarNode {
                gen: cur_gen,
                dist: 1,
                parent: start_index as u16,
            };
            let to_go = if to_index == Some(index) {
                0
            } else if let Some(width) = flat_cylinder_width {
                crate::hex::wdistance(n, to, width)
            } else if flat_rectangle {
                crate::hex::distance(n, to)
            } else {
                self.wdist(n, to)
            };
            let estimate = 1 + (to_go - range).max(0);
            astar_frontier.push(estimate, 1, index);
            pushed_any = true;
        }
        (start_blocked_dynamic, start_entered_outside, pushed_any)
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn route_step_and_len_fallback(
        &self,
        uid: u32,
        unit: &Unit,
        start: Pos,
        start_index: usize,
        to: Pos,
        to_index: Option<usize>,
        range: i32,
        access_key: u64,
        territory_access: &[bool],
        traversal_zones: &Arc<Vec<u32>>,
        neg_key: Option<UnreachableComponentKey>,
        tunnels: Option<&Tunnels>,
        reachable_component: Option<&mut Option<TileBits>>,
    ) -> Option<(Pos, usize)> {
        const UNREACHED: i32 = i32::MAX;
        const NO_PARENT: u32 = u32::MAX;
        // A trip through the mountains is one step however long it is, so
        // where there are tunnels no distance says how many steps are left.
        // What a search did not reach is kept by what lies beside what it did.
        let farthest = if tunnels.is_some() { 1 } else { i32::MAX };
        let neg_key = neg_key.filter(|_| tunnels.is_none());
        let map_tiles = self.map.tiles.values().as_slice();
        let tile_count = map_tiles.len();
        let mut game_guard = self.route_scratch.borrow_mut();
        let s = &mut *game_guard;
        let astar_frontier = &mut s.astar_frontier;
        let path = &mut s.path;
        let parent = &mut s.parent;
        let distance = &mut s.distance;
        let astar_touched = &mut s.astar_touched;
        if parent.len() < tile_count {
            parent.resize(tile_count, NO_PARENT);
        }
        if distance.len() < tile_count {
            distance.resize(tile_count, UNREACHED);
        }
        for &slot in astar_touched.iter() {
            parent[slot] = NO_PARENT;
            distance[slot] = UNREACHED;
        }
        astar_touched.clear();
        astar_frontier.reset(tile_count);
        path.clear();
        parent[start_index] = NO_PARENT;
        distance[start_index] = 0;
        astar_touched.push(start_index);
        astar_frontier.push(self.wdist(start, to), 0, start_index);

        let mut goal = None;
        let mut start_blocked_dynamic = false;
        let mut start_entered_outside = false;
        let city_slots = self.city_by_pos.slots().as_slice();
        let any_territory_denied = territory_access.iter().any(|&ok| !ok);
        let (city_bits_fit, denied_city_bits, foreign_city_bits, _) =
            self.build_route_city_masks(unit.owner, territory_access, any_territory_denied);
        let toward = self
            .map
            .sphere()
            .and_then(|sphere| sphere.cached_row_to(to));
        let flat_cylinder_width = (toward.is_none()
            && self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let flat_rectangle = toward.is_none()
            && self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Rectangle;
        let zones = traversal_zones.as_slice();
        while let Some((estimate, traveled, cur_index)) = astar_frontier.pop() {
            if traveled != distance[cur_index] {
                continue;
            }
            if estimate == traveled {
                goal = Some(cur_index);
                break;
            }
            let next_distance = traveled + 1;
            let neighbors = self.map.neighbor_indices(cur_index);
            let ways = tunnels.map_or_else(Vec::new, |tunnels| {
                self.ways_through(tunnels, unit, cur_index)
            });
            let next = neighbors.as_slice().iter().map(|&index| index as usize);
            let next = next.chain(ways);
            if cur_index == start_index {
                for index in next {
                    if next_distance >= distance[index] {
                        continue;
                    }
                    let n = map_tiles[index].pos;
                    if !self.can_enter_neighbor(uid, start, n) {
                        if !start_blocked_dynamic
                            && zones[index] != 0
                            && self.can_path_through_index_fast(
                                unit.owner,
                                index,
                                territory_access,
                                any_territory_denied,
                                city_bits_fit,
                                &denied_city_bits,
                                &foreign_city_bits,
                                map_tiles,
                                city_slots,
                            )
                        {
                            start_blocked_dynamic = true;
                        }
                        continue;
                    }
                    if !start_entered_outside
                        && (zones[index] == 0
                            || !self.can_path_through_index_fast(
                                unit.owner,
                                index,
                                territory_access,
                                any_territory_denied,
                                city_bits_fit,
                                &denied_city_bits,
                                &foreign_city_bits,
                                map_tiles,
                                city_slots,
                            ))
                    {
                        start_entered_outside = true;
                    }
                    if distance[index] == UNREACHED {
                        astar_touched.push(index);
                    }
                    distance[index] = next_distance;
                    parent[index] = cur_index as u32;
                    let to_go = if to_index == Some(index) {
                        0
                    } else if let Some(width) = flat_cylinder_width {
                        crate::hex::wdistance(n, to, width)
                    } else if flat_rectangle {
                        crate::hex::distance(n, to)
                    } else {
                        toward
                            .as_ref()
                            .and_then(|row| row.distance_from(n))
                            .unwrap_or_else(|| self.wdist(n, to))
                    };
                    let estimate = next_distance + (to_go - range).clamp(0, farthest);
                    astar_frontier.push(estimate, next_distance, index);
                }
            } else {
                let cur_tile = &map_tiles[cur_index];
                for index in next {
                    if next_distance >= distance[index]
                        || zones[index] == 0
                        || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                    {
                        continue;
                    }
                    if !self.can_path_through_index_fast(
                        unit.owner,
                        index,
                        territory_access,
                        any_territory_denied,
                        city_bits_fit,
                        &denied_city_bits,
                        &foreign_city_bits,
                        map_tiles,
                        city_slots,
                    ) {
                        continue;
                    }
                    if distance[index] == UNREACHED {
                        astar_touched.push(index);
                    }
                    distance[index] = next_distance;
                    parent[index] = cur_index as u32;
                    let to_go = if to_index == Some(index) {
                        0
                    } else {
                        let n = map_tiles[index].pos;
                        if let Some(width) = flat_cylinder_width {
                            crate::hex::wdistance(n, to, width)
                        } else if flat_rectangle {
                            crate::hex::distance(n, to)
                        } else {
                            toward
                                .as_ref()
                                .and_then(|row| row.distance_from(n))
                                .unwrap_or_else(|| self.wdist(n, to))
                        }
                    };
                    let estimate = next_distance + (to_go - range).clamp(0, farthest);
                    astar_frontier.push(estimate, next_distance, index);
                }
            }
        }
        let Some(mut cursor) = goal else {
            let can_cache_component = neg_key.is_some()
                && !start_blocked_dynamic
                && !start_entered_outside
                && zones[start_index] != 0
                && self.can_path_through_index_fast(
                    unit.owner,
                    start_index,
                    territory_access,
                    any_territory_denied,
                    city_bits_fit,
                    &denied_city_bits,
                    &foreign_city_bits,
                    map_tiles,
                    city_slots,
                );
            let want_caller_bits = range == 0 && reachable_component.is_some();
            if can_cache_component || want_caller_bits {
                let mut bits = TileBits::with_capacity(tile_count);
                for &index in astar_touched.iter() {
                    bits.insert(index);
                }
                if let (true, Some(neg_key)) = (can_cache_component, neg_key) {
                    if want_caller_bits {
                        if let Some(slot) = reachable_component {
                            *slot = Some(bits.clone());
                        }
                    }
                    let mut border_blockers = Vec::new();
                    let mut cliff_blockers = Vec::new();
                    for &index in astar_touched.iter() {
                        for &ni in self.map.neighbor_indices(index).as_slice() {
                            let n_idx = ni as usize;
                            if bits.contains(n_idx) || zones[n_idx] == 0 {
                                continue;
                            }
                            if map_tiles[n_idx].owner_city.is_some() {
                                border_blockers.push((ni, map_tiles[n_idx].owner_city));
                            }
                            if self.cliff_ends_road(uid, &map_tiles[index], &map_tiles[n_idx]) {
                                cliff_blockers.push((index as u32, ni));
                            }
                        }
                    }
                    border_blockers.sort_unstable();
                    border_blockers.dedup();
                    let entry = UnreachableComponentEntry {
                        key: neg_key,
                        rules_weak: Arc::downgrade(&self.rules),
                        slot_weak: Arc::downgrade(self.map.tiles.slot_arc()),
                        city_slots_weak: Arc::downgrade(self.city_by_pos.slots()),
                        zones_weak: Arc::downgrade(traversal_zones),
                        border_blockers,
                        cliff_blockers,
                        bits,
                    };
                    UNREACHABLE_COMPONENT_CACHE.with(|cell| {
                        let mut cache = cell.borrow_mut();
                        if cache.len() >= UNREACHABLE_COMPONENT_CACHE_CAP {
                            if let Some(dead) = cache.iter().position(|e| {
                                e.rules_weak.strong_count() == 0
                                    || e.slot_weak.strong_count() == 0
                                    || e.city_slots_weak.strong_count() == 0
                                    || e.zones_weak.strong_count() == 0
                            }) {
                                cache.remove(dead);
                            } else {
                                cache.pop();
                            }
                        }
                        cache.insert(0, entry);
                    });
                } else if want_caller_bits {
                    if let Some(slot) = reachable_component {
                        *slot = Some(bits);
                    }
                }
            }
            return None;
        };
        path.push(map_tiles[cursor].pos);
        while cursor != start_index {
            let previous = parent[cursor];
            if previous == NO_PARENT {
                return None;
            }
            cursor = previous as usize;
            path.push(map_tiles[cursor].pos);
        }
        path.reverse();
        let step = *path.get(1)?;
        let remaining = path.len().saturating_sub(1);
        let mut routing = self.routing.borrow_mut();
        routing.paths.retain(|route| route.unit != uid);
        routing.paths.push(PlannedRoute {
            unit: uid,
            target: to,
            range,
            access_key,
            path: std::mem::take(path),
        });
        Some((step, remaining))
    }

    /// Exact number of hex steps in the deterministic long-range route used by
    /// [`Self::route_step`], stopping within `stop_range` of `to`.
    ///
    /// Strategic planning needs the whole march length, not merely proof that
    /// a first step exists. Reuse the router and its cached path so campaign
    /// feasibility, staging movement, and launch estimates cannot disagree.
    pub fn route_distance(&self, uid: u32, to: Pos, stop_range: i32) -> Option<usize> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let range = stop_range.max(0);
        if self.wdist_capped(start, to, range) <= range {
            return Some(0);
        }
        self.route_step_and_len(uid, to, range).map(|(_, len)| len)
    }

    /// The whole walk behind [`Game::route_step`], with the turn each tile is
    /// reached on (0 is this turn), for a client to draw before the order is
    /// given. It spends movement by the rule a real step is held to
    /// ([`Game::can_pay_step`]): a step needs its whole cost in hand, and a
    /// unit with its full allowance may always take one.
    ///
    /// A reading, never a permission. Every step is still validated by the
    /// ordinary move when it is taken, and whatever stands in the way by then
    /// may make the walk longer than it was drawn.
    pub fn route_preview(&self, uid: u32, to: Pos) -> Option<Vec<(Pos, u32)>> {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let step = self.route_step(uid, to, 0)?;
        let path: Vec<Pos> = if step == to {
            vec![to]
        } else {
            let territory_access = self.unit_territory_access(unit);
            let access_key = self.route_access_key(unit, territory_access.as_slice());
            self.routing
                .borrow()
                .paths
                .iter()
                .find(|route| {
                    route.unit == uid
                        && route.target == to
                        && route.range == 0
                        && route.access_key == access_key
                })
                .and_then(|route| {
                    route
                        .path
                        .iter()
                        .position(|position| *position == start)
                        .map(|index| route.path[index + 1..].to_vec())
                })?
        };
        let full = self.unit_max_moves(uid);
        let mut left = unit.moves_left;
        let mut turn = 0u32;
        let mut from = start;
        let mut walk = Vec::with_capacity(path.len());
        for pos in path {
            let cost = self.step_cost_for(uid, from, pos);
            if left <= 0.0 || (left < cost && left < full) {
                turn += 1;
                left = full;
            }
            left = (left - cost).max(0.0);
            walk.push((pos, turn));
            from = pos;
        }
        Some(walk)
    }

    /// Whether a cliff ends a planned road between two neighbouring tiles.
    ///
    /// The step itself is refused there ([`Self::unit_can_cross_cliff_between`]),
    /// and a road that ignored it led a unit to a shore it could not climb, to
    /// search again next turn and be led to the same one. Every search asks
    /// this past its first edge, which is a real step and asks it already.
    /// Most tiles have no cliff, and those two reads are all they pay.
    #[inline(always)]
    pub(super) fn cliff_ends_road(&self, uid: u32, from: &Tile, to: &Tile) -> bool {
        from.cliff_edges != [false; 6]
            && to.cliff_edges != [false; 6]
            && !self.unit_can_cross_cliff_between(uid, from, to)
    }

    /// Everything which can change whether this unit may cross a border
    /// without changing the map itself, and whether it climbs cliffs. Player
    /// access is already the complete shared predicate; city owners
    /// distinguish a same-turn city transfer whose tiles retain their existing
    /// owner-city ids.
    pub(super) fn route_access_key(&self, unit: &Unit, territory_access: &[bool]) -> u64 {
        let cached_city_owner_key = self.routing.borrow().city_owner_key;
        let city_owner_key = match cached_city_owner_key {
            Some(key) => key,
            None => {
                let mut key = vision_key(&[self.cities.len() as u64]);
                for city in self.cities.values() {
                    key = vision_key(&[key, city.id as u64, city.owner as u64]);
                }
                let mut routing = self.routing.borrow_mut();
                *routing.city_owner_key.get_or_insert(key)
            }
        };
        let mut key = vision_key(&[
            unit.owner as u64,
            self.players.len() as u64,
            city_owner_key,
            u64::from(self.climbs_cliffs(unit)),
        ]);
        if territory_access.len() <= 64 {
            let mut bits = 0u64;
            for (owner, &access) in territory_access.iter().enumerate() {
                if access {
                    bits |= 1u64 << owner;
                }
            }
            key = vision_key(&[key, territory_access.len() as u64, bits]);
        } else {
            for (owner, &access) in territory_access.iter().enumerate() {
                key = vision_key(&[key, owner as u64, access as u64]);
            }
        }
        key
    }

    pub(super) fn invalidate_routing_paths(&self) {
        let mut routing = self.routing.borrow_mut();
        routing.paths.clear();
        routing.reverse_fields.clear();
        routing.city_owner_key = None;
    }

    /// Terrain/domain legality for a future route segment whose destination
    /// came directly from [`Self::nbrs`] for the current route tile. Dynamic
    /// unit occupancy is enforced on the returned first step; ignoring it
    /// deeper in the plan avoids expensive scans and lets moving units clear
    /// before the traveler arrives. Routes are recalculated whenever the
    /// immediate step remains blocked.
    pub(super) fn can_path_through_neighbor(
        &self,
        uid: u32,
        pos: Pos,
        territory_access: &[bool],
    ) -> bool {
        if !self.unit_can_traverse(uid, pos) {
            return false;
        }
        self.can_path_through_known_traversable(uid, pos, territory_access)
    }

    /// The dynamic half of [`Self::can_path_through_neighbor`]. The route A* already
    /// has a routing-zone label for every neighbor, so it can skip the static
    /// terrain/domain predicate on future segments and retain only these
    /// diplomacy and city gates.
    pub(super) fn can_path_through_known_traversable(
        &self,
        uid: u32,
        pos: Pos,
        territory_access: &[bool],
    ) -> bool {
        let unit = &self.units[&uid];
        if self
            .territory_owner_at(pos)
            .is_some_and(|owner| !territory_access[owner])
        {
            return false;
        }
        self.city_at(pos)
            .map(|cid| self.cities[&cid].owner == unit.owner)
            .unwrap_or(true)
    }

    /// [`Self::can_path_through_known_traversable`] for the tile at grid
    /// index `index`, for a unit of `owner`, read through the index the
    /// caller already holds. The same two reads, in the same order: the
    /// tile's owning city (`territory_owner_at`) and the city standing on it
    /// (`city_at`, which is `city_slots[index]` for every tile on the grid).
    ///
    /// ★ A* and the reverse-distance flood ask this of every neighbour they
    /// expand, and the position form found the unit, the tile and the city
    /// slot again by hash and by cell each time.
    #[inline]
    fn build_route_city_masks(
        &self,
        owner: usize,
        territory_access: &[bool],
        any_territory_denied: bool,
    ) -> RouteCityMasks {
        let grid = &self.map.tiles;
        let tile_len = grid.len();
        let slot_arc = grid.slot_arc();
        let city_slots_arc = self.city_by_pos.slots();
        let owner_city_gen = if any_territory_denied {
            resolve_board_owner_city_gen(grid)
        } else {
            Some(0u64)
        };
        let can_cache = territory_access.len() <= 64 && owner_city_gen.is_some();
        let cache_key = can_cache.then(|| {
            let mut access_bits = 0u64;
            for (i, &ok) in territory_access.iter().enumerate() {
                if ok {
                    access_bits |= 1u64 << i;
                }
            }
            RouteCityMaskKey {
                cities_loc_stamp: self.cities.location_stamp(),
                cities_len: self.cities.len(),
                tile_len,
                slot_ptr: Arc::as_ptr(slot_arc) as usize,
                city_slots_ptr: Arc::as_ptr(city_slots_arc) as usize,
                owner_city_gen: owner_city_gen.unwrap_or(0),
                owner,
                any_territory_denied,
                access_bits,
            }
        });
        if let Some(key) = cache_key {
            let set_idx = (key.owner.wrapping_mul(0x9E37_79B9)
                ^ (key.cities_loc_stamp as usize)
                ^ (key.access_bits as usize)
                ^ (key.owner_city_gen as usize))
                & 31;
            let hit = ROUTE_CITY_MASK_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                for w in 0..set.ways.len() {
                    if let Some(e) = set.ways[w].as_ref() {
                        if e.key == key {
                            let res = (
                                e.fit,
                                e.denied,
                                e.foreign,
                                e.blocked_tile_bits.as_ref().map(Arc::clone),
                            );
                            let stamp = set.tick();
                            if let Some(entry) = set.ways[w].as_mut() {
                                entry.last_use = stamp;
                            }
                            if w != 0 {
                                set.ways.swap(0, w);
                            }
                            return Some(res);
                        }
                    }
                }
                None
            });
            if let Some(cached) = hit {
                return cached;
            }
        }
        self.build_route_city_masks_miss(
            owner,
            territory_access,
            any_territory_denied,
            tile_len,
            slot_arc,
            city_slots_arc,
            owner_city_gen,
            cache_key,
        )
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn build_route_city_masks_miss(
        &self,
        owner: usize,
        territory_access: &[bool],
        any_territory_denied: bool,
        tile_len: usize,
        slot_arc: &Arc<Vec<u32>>,
        city_slots_arc: &Arc<Vec<u32>>,
        owner_city_gen: Option<u64>,
        cache_key: Option<RouteCityMaskKey>,
    ) -> RouteCityMasks {
        let grid = &self.map.tiles;
        let mut denied_city_bits = [0u64; ROUTE_CITY_MASK_WORDS];
        let mut foreign_city_bits = [0u64; ROUTE_CITY_MASK_WORDS];
        let mut fit = true;
        let mut any_denied_city = false;
        let build_tile_bits = tile_len <= usize::from(u16::MAX) + 1;
        let mut blocked_tile_words = if build_tile_bits {
            vec![0u64; tile_len.div_ceil(64)]
        } else {
            Vec::new()
        };
        for city in self.cities.values() {
            let cid = city.id as usize;
            if cid >= ROUTE_CITY_MASK_LIMIT {
                if fit {
                    fit = false;
                    denied_city_bits = [0u64; ROUTE_CITY_MASK_WORDS];
                    foreign_city_bits = [0u64; ROUTE_CITY_MASK_WORDS];
                }
                if any_territory_denied && !territory_access[city.owner] {
                    any_denied_city = true;
                }
                if city.owner != owner && build_tile_bits {
                    if let Some(idx) = grid.index_of(city.pos) {
                        blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                    }
                }
                continue;
            }
            if any_territory_denied && !territory_access[city.owner] {
                if fit {
                    denied_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
                any_denied_city = true;
            }
            if city.owner != owner {
                if fit {
                    foreign_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                }
                if build_tile_bits {
                    if let Some(idx) = grid.index_of(city.pos) {
                        blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                    }
                }
            }
        }
        if build_tile_bits && any_denied_city {
            let filled = if fit {
                owner_city_gen.is_some_and(|gen| {
                    gen != 0
                        && fill_denied_city_tiles(gen, &denied_city_bits, &mut blocked_tile_words)
                })
            } else {
                let denied_owner_mask = (territory_access.len() <= 64).then(|| {
                    let mut mask = 0u64;
                    for (o, &ok) in territory_access.iter().enumerate() {
                        if !ok {
                            mask |= 1u64 << o;
                        }
                    }
                    mask
                });
                owner_city_gen.is_some_and(|gen| {
                    gen != 0
                        && self.fill_denied_city_tiles_unbounded(
                            gen,
                            territory_access,
                            denied_owner_mask,
                            &mut blocked_tile_words,
                        )
                })
            };
            if !filled {
                let map_tiles = grid.values().as_slice();
                if fit {
                    for (idx, tile) in map_tiles.iter().enumerate() {
                        if let Some(cid) = tile.owner_city {
                            let c = cid as usize;
                            if c < ROUTE_CITY_MASK_LIMIT
                                && (denied_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                            {
                                blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                            }
                        }
                    }
                } else {
                    let city_owners = self.cities.dense_owners();
                    for (idx, tile) in map_tiles.iter().enumerate() {
                        if let Some(cid) = tile.owner_city {
                            let city_owner = match city_owners.as_deref() {
                                Some(owners) => owners
                                    .get(cid as usize)
                                    .copied()
                                    .filter(|&o| o != u16::MAX)
                                    .map(usize::from),
                                None => self.cities.get(&cid).map(|city| city.owner),
                            };
                            if city_owner.is_some_and(|o| !territory_access[o]) {
                                blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                            }
                        }
                    }
                }
            }
        }
        let blocked_tile_bits = build_tile_bits.then(|| Arc::new(blocked_tile_words));
        if let Some(key) = cache_key {
            let set_idx = (key.owner.wrapping_mul(0x9E37_79B9)
                ^ (key.cities_loc_stamp as usize)
                ^ (key.access_bits as usize)
                ^ (key.owner_city_gen as usize))
                & 31;
            ROUTE_CITY_MASK_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut victim = 0usize;
                let mut lru_use = u32::MAX;
                for (w, s) in set.ways.iter().enumerate() {
                    match s {
                        None => {
                            victim = w;
                            break;
                        }
                        Some(e)
                            if e.slot_weak.strong_count() == 0
                                || e.city_slots_weak.strong_count() == 0 =>
                        {
                            victim = w;
                            break;
                        }
                        Some(e) if e.last_use < lru_use => {
                            lru_use = e.last_use;
                            victim = w;
                        }
                        _ => {}
                    }
                }
                let stamp = set.tick();
                set.ways[victim] = Some(RouteCityMaskEntry {
                    key,
                    slot_weak: Arc::downgrade(slot_arc),
                    city_slots_weak: Arc::downgrade(city_slots_arc),
                    fit,
                    denied: denied_city_bits,
                    foreign: foreign_city_bits,
                    blocked_tile_bits: blocked_tile_bits.as_ref().map(Arc::clone),
                    last_use: stamp,
                });
                if victim != 0 {
                    set.ways.swap(0, victim);
                }
            });
        }
        (fit, denied_city_bits, foreign_city_bits, blocked_tile_bits)
    }

    fn fill_denied_city_tiles_unbounded(
        &self,
        owner_city_gen: u64,
        territory_access: &[bool],
        denied_owner_mask: Option<u64>,
        blocked_tile_words: &mut [u64],
    ) -> bool {
        let city_owners = self.cities.dense_owners();
        BOARD_OWNER_CITY_TILES_CACHE.with(|cell| {
            let cache = cell.borrow();
            let Some(entry) = cache.iter().find(|e| e.owner_city_gen == owner_city_gen) else {
                return false;
            };
            match (city_owners.as_deref(), denied_owner_mask) {
                (Some(owners), Some(mask)) => {
                    let owners_len = owners.len();
                    for &(cid, idx_u32) in &entry.owned_tiles {
                        let c = cid as usize;
                        if c < owners_len {
                            let o = owners[c];
                            if o != u16::MAX && (mask & (1u64 << o)) != 0 {
                                let idx = idx_u32 as usize;
                                blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                            }
                        }
                    }
                }
                _ => {
                    for &(cid, idx_u32) in &entry.owned_tiles {
                        let city_owner = match city_owners.as_deref() {
                            Some(owners) => owners
                                .get(cid as usize)
                                .copied()
                                .filter(|&o| o != u16::MAX)
                                .map(usize::from),
                            None => self.cities.get(&cid).map(|city| city.owner),
                        };
                        if let Some(o) = city_owner {
                            let denied = match denied_owner_mask {
                                Some(mask) => (mask & (1u64 << o)) != 0,
                                None => !territory_access[o],
                            };
                            if denied {
                                let idx = idx_u32 as usize;
                                blocked_tile_words[idx >> 6] |= 1u64 << (idx & 63);
                            }
                        }
                    }
                }
            }
            true
        })
    }

    #[inline]
    fn can_path_through_index(
        &self,
        owner: usize,
        index: usize,
        territory_access: &[bool],
        city_slots: &[u32],
    ) -> bool {
        let empty = [0u64; ROUTE_CITY_MASK_WORDS];
        self.can_path_through_index_fast(
            owner,
            index,
            territory_access,
            true,
            false,
            &empty,
            &empty,
            self.map.tiles.values().as_slice(),
            city_slots,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn can_path_through_index_fast(
        &self,
        owner: usize,
        index: usize,
        territory_access: &[bool],
        any_territory_denied: bool,
        city_bits_fit: bool,
        denied_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        foreign_city_bits: &[u64; ROUTE_CITY_MASK_WORDS],
        map_tiles: &[Tile],
        city_slots: &[u32],
    ) -> bool {
        if any_territory_denied {
            if let Some(cid) = map_tiles[index].owner_city {
                let denied = if city_bits_fit {
                    let c = cid as usize;
                    c < ROUTE_CITY_MASK_LIMIT
                        && (denied_city_bits[c >> 6] & (1u64 << (c & 63))) != 0
                } else {
                    self.cities
                        .get(&cid)
                        .is_some_and(|city| !territory_access[city.owner])
                };
                if denied {
                    return false;
                }
            }
        }
        let slot = city_slots.get(index);
        if pos_map::CityIndex::names_a_city(slot) {
            let cid = *slot.unwrap();
            if city_bits_fit {
                let c = cid as usize;
                c < ROUTE_CITY_MASK_LIMIT && (foreign_city_bits[c >> 6] & (1u64 << (c & 63))) == 0
            } else {
                self.cities[&cid].owner == owner
            }
        } else {
            true
        }
    }

    /// Whether some chain of statically-traversable tiles links the unit to
    /// a tile within `range` of `to`. `false` is proof that no route exists;
    /// `true` still leaves per-step rules for the search to verify. The
    /// answer is a lookup in a cached region labeling, which is what lets
    /// the router refuse a target across an unreachable strait without
    /// flooding the map to find that out, every call, for every unit.
    fn zone_connected_in(&self, start: Pos, zones: &[u32], to: Pos, range: i32) -> bool {
        let start_zone = self.map.tiles.index_of(start).map_or(0, |i| zones[i]);
        if start_zone == 0 {
            // A unit somewhere its class says it cannot stand (a mod or a
            // scenario teleport): trust the search over the labeling.
            return true;
        }
        let in_start_zone =
            |p: Pos| self.map.tiles.index_of(p).map_or(0, |i| zones[i]) == start_zone;
        if range == 0 {
            in_start_zone(to)
        } else {
            // The route may stop on any traversable tile within range.
            let mut connected = false;
            self.map.for_each_disk(to, range, |p| {
                if !connected && in_start_zone(p) {
                    connected = true;
                }
            });
            connected
        }
    }

    /// First step toward the nearest reachable member of `goals`. This is
    /// useful for exploration, where the geometrically nearest hidden tile
    /// may be on the far side of an impassable ridge or pre-embarkation sea.
    pub fn route_step_to_any<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
    ) -> Option<Pos> {
        if goals.is_empty() {
            return None;
        }
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        // Keep the historical short-circuit before scanning `goals` against
        // `zones`: callers use a set that may contain `start` to mean "already
        // at a valid goal", and a ZOC-locked formation cannot step anywhere.
        if goals.contains(&start) || self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        let zones = self.routing_zones(self.traversal_class(uid));
        let start_index = self.map.tiles.index_of(start)?;
        let start_zone = zones[start_index];
        // Goals the labeling can disprove would each cost the breadth-first
        // search below a full flood of the unit's region to disprove again.
        if start_zone != 0
            && !goals
                .iter()
                .any(|p| self.map.tiles.index_of(*p).map_or(0, |i| zones[i]) == start_zone)
        {
            return None;
        }

        // The plain search is the one that takes the ways through mountains.
        if self.tunnels().is_some() {
            return self.first_route_step(uid, |position| goals.contains(&position));
        }

        // A singleton target is usually a one-off city/ring query. Flooding
        // its whole region would cost more than the forward search that stops
        // as soon as that one target is found; reserve fields for the
        // multi-source queries that can amortize their construction across
        // units and turns within this routing epoch.
        if goals.len() < 2 {
            return self.first_route_step(uid, |position| goals.contains(&position));
        }

        // A malformed scenario can place a unit on a tile outside its static
        // traversal labeling. The reverse field deliberately labels only
        // ordinary interior tiles, so retain the old proof-producing search
        // for that exceptional starting state.
        if start_zone == 0 {
            return self.first_route_step(uid, |position| goals.contains(&position));
        }

        let _memo = self.query_memo();
        // Test the current board's first edges even when the field is
        // warm. Only these legal neighbours can stop the reverse search.
        let map_tiles = self.map.tiles.values().as_slice();
        let mut legal = [0usize; crate::hex::DIRS.len()];
        let mut count = 0;
        for &neighbor in self.map.neighbor_indices(start_index).as_slice() {
            let index = neighbor as usize;
            if self.can_enter_neighbor(uid, start, map_tiles[index].pos) {
                legal[count] = index;
                count += 1;
            }
        }
        let legal = &legal[..count];
        if legal.is_empty() {
            return None;
        }
        let distance = self.reverse_goal_distance(uid, goals, &zones, |steps| {
            legal.iter().any(|&index| steps[index] != i32::MAX)
        })?;
        // min_by_key takes the first equal minimum, just like forward BFS.
        let &best = legal.iter().min_by_key(|&&index| distance[index])?;
        (distance[best] != i32::MAX).then_some(map_tiles[best].pos)
    }

    pub(super) fn first_route_step<F>(&self, uid: u32, is_goal: F) -> Option<Pos>
    where
        F: Fn(Pos) -> bool,
    {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        if self.formation_movement_locked_by_zoc(uid) || is_goal(start) {
            return None;
        }
        let _memo = self.query_memo();
        let territory_access = self.unit_territory_access(unit);
        let tunnels = self.tunnels();

        // Same breadth-first walk in the same neighbour order, but the map
        // already numbers its tiles, so the frontier's bookkeeping is two
        // dense vectors indexed by that number rather than hash maps keyed by
        // a hex coordinate. Every tile a unit may enter is on the map —
        // `can_enter_neighbor` and `can_path_through_neighbor` both go through
        // `unit_can_traverse`, which rejects a position the grid does not
        // hold — so an index always exists for a reachable neighbour.
        const NO_PARENT: u32 = u32::MAX;
        let tile_count = self.map.tiles.len();
        let mut scratch = self.route_scratch.borrow_mut();
        if scratch.parent.len() < tile_count {
            scratch.parent.resize(tile_count, NO_PARENT);
        }
        if scratch.seen.len() < tile_count {
            scratch.seen.resize(tile_count, false);
        }
        let touched = scratch.bfs_touched.len();
        for index in 0..touched {
            let slot = scratch.bfs_touched[index];
            scratch.parent[slot] = NO_PARENT;
            scratch.seen[slot] = false;
        }
        scratch.bfs_touched.clear();
        scratch.bfs_frontier.clear();
        let start_index = self.map.tiles.index_of(start)?;
        scratch.parent[start_index] = NO_PARENT;
        scratch.seen[start_index] = true;
        scratch.bfs_touched.push(start_index);
        scratch.bfs_frontier.push_back((start, start_index));
        let map_tiles = self.map.tiles.values().as_slice();

        let mut goal = None;
        'search: while let Some((cur, cur_index)) = scratch.bfs_frontier.pop_front() {
            let neighbors = self.map.neighbor_indices(cur_index);
            let ways = tunnels.as_deref().map_or_else(Vec::new, |tunnels| {
                self.ways_through(tunnels, unit, cur_index)
            });
            let next = neighbors.as_slice().iter().map(|&index| index as usize);
            for index in next.chain(ways) {
                let n = map_tiles[index].pos;
                // Settle the cheap disqualifiers before asking whether the
                // unit may enter. Every interior tile is reached as a
                // neighbour of all six of its own neighbours, so five of
                // those six arrivals find it already seen — and asking
                // `can_path_through_neighbor` first meant paying for a traversal
                // class, a passability sweep over the ruleset, a territory
                // owner and a city lookup, only to discard the answer.
                // Skipping earlier cannot change the walk: both orders
                // `continue` without touching any state.
                if scratch.seen[index] {
                    continue;
                }
                let enterable = if cur == start {
                    self.can_enter_neighbor(uid, cur, n)
                } else {
                    self.can_path_through_neighbor(uid, n, territory_access.as_slice())
                        && !self.cliff_ends_road(uid, &map_tiles[cur_index], &map_tiles[index])
                };
                if !enterable {
                    continue;
                }
                scratch.seen[index] = true;
                scratch.bfs_touched.push(index);
                scratch.parent[index] = cur_index as u32;
                if is_goal(n) {
                    goal = Some(index);
                    break 'search;
                }
                scratch.bfs_frontier.push_back((n, index));
            }
        }

        let mut step = goal?;
        while scratch.parent[step] != start_index as u32 {
            let previous = scratch.parent[step];
            if previous == NO_PARENT {
                return None;
            }
            step = previous as usize;
        }
        Some(self.map.tiles.values().as_slice()[step].pos)
    }

    /// Bounded forward BFS matching [`Self::route_step_to_any`]'s reverse-field
    /// semantics up to `max_depth` steps from `uid`.
    ///
    /// Returns:
    /// - `Some(Some(step))` when a goal is found within `max_depth` steps;
    /// - `Some(None)` when `start` is already a goal, the unit cannot move, or
    ///   the search exhausts all reachable tiles before reaching `max_depth`;
    /// - `None` when the frontier hits `max_depth` (or `start_zone == 0`), so
    ///   the caller should fall back to [`Self::route_step_to_any`].
    pub(crate) fn first_route_step_bounded<F>(
        &self,
        uid: u32,
        max_depth: u32,
        mut is_goal: F,
    ) -> Option<Option<Pos>>
    where
        F: FnMut(usize, Pos, &Tile) -> bool,
    {
        let unit = self.units.get(&uid)?;
        let start = unit.pos;
        let start_index = self.map.tiles.index_of(start)?;
        let map_tiles = self.map.tiles.values().as_slice();
        if is_goal(start_index, start, &map_tiles[start_index])
            || self.formation_movement_locked_by_zoc(uid)
        {
            return Some(None);
        }
        let _memo = self.query_memo();
        let zones = self.routing_zones(self.traversal_class(uid));
        let start_zone = zones[start_index];
        if start_zone == 0 || max_depth == 0 || self.tunnels().is_some() {
            return None;
        }
        let territory_access = self.unit_territory_access(unit);
        let owner = unit.owner;
        let city_slots = self.city_by_pos.slots().as_slice();
        let any_territory_denied = territory_access.iter().any(|&ok| !ok);
        let (city_bits_fit, denied_city_bits, foreign_city_bits, blocked_tile_bits) =
            self.build_route_city_masks(owner, territory_access.as_slice(), any_territory_denied);
        let blocked_tile_slice: Option<&[u64]> = blocked_tile_bits
            .as_deref()
            .filter(|bits| bits.len() * 64 >= map_tiles.len())
            .map(Vec::as_slice);

        let mut legal = [0usize; crate::hex::DIRS.len()];
        let mut legal_len = 0usize;
        for &neighbor in self.map.neighbor_indices(start_index).as_slice() {
            let index = neighbor as usize;
            let tile = &map_tiles[index];
            if !self.can_enter_neighbor(uid, start, tile.pos) {
                continue;
            }
            if zones[index] == 0 {
                // Fall back to full `route_step_to_any` if an off-zone neighbor
                // is entered so singleton/reverse semantics stay exact.
                if is_goal(index, tile.pos, tile) {
                    return None;
                }
                continue;
            }
            let allowed = if let Some(blocked) = blocked_tile_slice {
                (blocked[index >> 6] & (1u64 << (index & 63))) == 0
            } else {
                self.can_path_through_index_fast(
                    owner,
                    index,
                    territory_access.as_slice(),
                    any_territory_denied,
                    city_bits_fit,
                    &denied_city_bits,
                    &foreign_city_bits,
                    map_tiles,
                    city_slots,
                )
            };
            if !allowed {
                continue;
            }
            if is_goal(index, tile.pos, tile) {
                return Some(Some(tile.pos));
            }
            legal[legal_len] = index;
            legal_len += 1;
        }
        if legal_len == 0 {
            return Some(None);
        }
        if max_depth == 1 {
            return None;
        }

        const NO_PARENT: u32 = u32::MAX;
        let tile_count = map_tiles.len();
        let mut scratch = self.route_scratch.borrow_mut();
        if scratch.parent.len() < tile_count {
            scratch.parent.resize(tile_count, NO_PARENT);
        }
        if scratch.seen.len() < tile_count {
            scratch.seen.resize(tile_count, false);
        }
        let touched = scratch.bfs_touched.len();
        for i in 0..touched {
            let slot = scratch.bfs_touched[i];
            scratch.parent[slot] = NO_PARENT;
            scratch.seen[slot] = false;
        }
        scratch.bfs_touched.clear();
        scratch.bfs_frontier.clear();

        // Do not pre-mark `start_index` as seen: `extend_reverse_flow_field`
        // may route back through `start_index` when another neighbor of `start`
        // is temporarily blocked on step 1 by unit occupancy.
        for &index in &legal[..legal_len] {
            scratch.seen[index] = true;
            scratch.parent[index] = index as u32;
            scratch.bfs_touched.push(index);
            scratch
                .bfs_frontier
                .push_back((map_tiles[index].pos, index));
        }

        let mut depth = 1u32;
        while !scratch.bfs_frontier.is_empty() {
            if depth >= max_depth {
                return None;
            }
            depth += 1;
            let layer_len = scratch.bfs_frontier.len();
            for _ in 0..layer_len {
                let (_, cur_index) = scratch.bfs_frontier.pop_front().unwrap();
                let first_step = scratch.parent[cur_index];
                let cur_tile = &map_tiles[cur_index];
                for &neighbor in self.map.neighbor_indices(cur_index).as_slice() {
                    let index = neighbor as usize;
                    if scratch.seen[index]
                        || zones[index] == 0
                        || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                    {
                        continue;
                    }
                    if index == start_index {
                        // Returning through `start_index` behaves differently
                        // between singleton `first_route_step` and multi-goal
                        // reverse fields; fall back to `route_step_to_any`.
                        return None;
                    }
                    let allowed = if let Some(blocked) = blocked_tile_slice {
                        (blocked[index >> 6] & (1u64 << (index & 63))) == 0
                    } else {
                        self.can_path_through_index_fast(
                            owner,
                            index,
                            territory_access.as_slice(),
                            any_territory_denied,
                            city_bits_fit,
                            &denied_city_bits,
                            &foreign_city_bits,
                            map_tiles,
                            city_slots,
                        )
                    };
                    if !allowed {
                        continue;
                    }
                    let tile = &map_tiles[index];
                    if is_goal(index, tile.pos, tile) {
                        return Some(Some(map_tiles[first_step as usize].pos));
                    }
                    scratch.seen[index] = true;
                    scratch.parent[index] = first_step;
                    scratch.bfs_touched.push(index);
                    scratch.bfs_frontier.push_back((tile.pos, index));
                }
            }
        }
        Some(None)
    }

    /// The one movement relaxation in the engine: every tile this unit's
    /// remaining movement can occupy or cross, with what it keeps there.
    ///
    /// `passable` is the whole difference between a flood that reads the board
    /// as it stands and one that reads through what is parked on it; `V`
    /// carries the zone-of-control rule (see [`FloodArrival`]);
    /// `record_parent(tile, from)` is called on exactly the relaxations that
    /// improve a tile, so a caller that wants the walk gets the flood's own
    /// parents and a caller that does not pays nothing for them.
    ///
    /// ⚠ THE VISITATION ORDER IS PART OF THE ANSWER, not an implementation
    /// detail. The stack is LIFO and re-pushes a tile every time it improves,
    /// the neighbour order is `nbrs`, and the improvement test is a strict
    /// `>`; between them they decide which parent wins a tie, and therefore
    /// which of several equally long walks `path_to` returns. Two floods can
    /// agree on every distance and still hand back different paths. Change any
    /// of the three and the engine plays a different game.
    ///
    /// The caller opens the [`Game::query_memo`] scope and applies its own
    /// guards (`formation_movement_locked_by_zoc`) before calling: the three
    /// callers return different empty answers, and two of them read the flood's
    /// parents after it, still inside their scope.
    #[cfg(test)]
    pub(super) fn relax_movement_into<V, P, R, O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        record_parent: R,
        output: &mut O,
    ) where
        V: FloodArrival,
        P: Fn(Pos, Pos) -> bool,
        R: FnMut(Pos, Pos),
        O: MovementFloodOutput<V>,
    {
        self.relax_movement_indexed_into(
            uid,
            start,
            moves,
            |_from_index, _to_index, from_tile, to_tile| passable(from_tile.pos, to_tile.pos),
            record_parent,
            output,
        );
    }

    #[cfg(test)]
    pub(super) fn relax_movement_indexed_into<V, P, R, O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        mut record_parent: R,
        output: &mut O,
    ) where
        V: FloodArrival,
        P: Fn(usize, usize, &Tile, &Tile) -> bool,
        R: FnMut(Pos, Pos),
        O: MovementFloodOutput<V>,
    {
        let map_tiles = self.map.tiles.values().as_slice();
        self.relax_movement_indexed_core::<V, P, _, O, false>(
            uid,
            start,
            moves,
            None,
            None,
            passable,
            false,
            |n_idx, cur_idx| record_parent(map_tiles[n_idx].pos, map_tiles[cur_idx].pos),
            output,
            None,
        );
    }

    fn relax_movement_indexed_passer_into<V, P, R, O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        mut record_parent: R,
        output: &mut O,
    ) where
        V: FloodArrival,
        P: Fn(usize, usize, &Tile, &Tile) -> bool,
        R: FnMut(Pos, Pos),
        O: MovementFloodOutput<V>,
    {
        let map_tiles = self.map.tiles.values().as_slice();
        self.relax_movement_indexed_core::<V, P, _, O, false>(
            uid,
            start,
            moves,
            None,
            None,
            passable,
            true,
            |n_idx, cur_idx| record_parent(map_tiles[n_idx].pos, map_tiles[cur_idx].pos),
            output,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn relax_movement_indexed_core<V, P, R, O, const MAX_FIRST: bool>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        known_max_moves: Option<f64>,
        known_terms: Option<&StepTerms>,
        passable: P,
        dest_only_without_cliff: bool,
        mut record_parent_index: R,
        output: &mut O,
        mut ring1_out: Option<&mut Vec<u32>>,
    ) where
        V: FloodArrival,
        P: Fn(usize, usize, &Tile, &Tile) -> bool,
        R: FnMut(usize, usize),
        O: MovementFloodOutput<V>,
    {
        // One formation on an immutable board. Only the endpoints change
        // between steps, and the source is shared by all its neighbours.
        let unit = &self.units[&uid];
        let max_moves = known_max_moves.unwrap_or_else(|| self.unit_max_moves_for(unit));
        let owned_terms;
        let terms = match known_terms {
            Some(t) => t,
            None => {
                owned_terms = self.step_terms(unit);
                &owned_terms
            }
        };
        let tables = movement::movement_tables(&self.rules);
        let position = self.step_on_tile(unit);
        let mut allowance = None;
        let zoc = self.formation_zoc_flood_context_for(unit);
        let zoc_active = zoc.test.mover.is_some() || zoc.test.peer.is_some();
        let min_non_road = tables.min_non_road_step_cost;
        let min_road = tables.min_road_step_cost;
        let min_road_exit = min_road.min(min_non_road);
        let city_slots = self.city_by_pos.slots().as_slice();
        const UNSEEN: f64 = f64::NEG_INFINITY;
        let tile_count = self.map.tiles.len();
        let start_index =
            self.map.tiles.index_of(start).unwrap_or_else(|| {
                panic!("movement flood started outside the world map at {start:?}")
            });
        let map_tiles = self.map.tiles.values().as_slice();
        let start_embarked = position(&map_tiles[start_index]).embarked;
        let fast_ordinary = self.flood_ordinary_allowance_for(unit, max_moves, start_embarked);
        if let Some(tunnels) = self.tunnels() {
            return self.relax_movement_indexed_reentrant::<V, P, R, O, MAX_FIRST>(
                unit,
                start_index,
                moves,
                max_moves,
                terms,
                tables,
                &zoc,
                zoc_active,
                min_non_road,
                min_road,
                min_road_exit,
                city_slots,
                tile_count,
                map_tiles,
                fast_ordinary,
                &passable,
                &mut record_parent_index,
                output,
                ring1_out,
                Some(&tunnels),
            );
        }
        #[cfg(not(test))]
        {
            TLS_MOVEMENT_SCRATCH.with(|cell| {
                if let Ok(mut tls) = cell.try_borrow_mut() {
                    let s = &mut *tls;
                    let adj = self.map.cached_neighbor_indices();
                    if MAX_FIRST {
                        if s.max_nodes.len() < tile_count {
                            s.max_nodes.resize(
                                tile_count,
                                MaxFirstNode {
                                    score: UNSEEN,
                                    gen: 0,
                                    flags: 0,
                                },
                            );
                        }
                        s.max_gen = s.max_gen.wrapping_add(1);
                        if s.max_gen == 0 {
                            for node in &mut s.max_nodes {
                                node.gen = 0;
                            }
                            s.max_gen = 1;
                        }
                        let cur_gen = s.max_gen;
                        s.movement_touched.clear();
                        s.movement_heap.clear();
                        s.max_nodes[start_index] = MaxFirstNode {
                            score: moves,
                            gen: cur_gen,
                            flags: 0,
                        };
                        s.movement_touched.push(start_index);
                        let mut top: Option<(u64, usize)> =
                            (moves > 0.0).then_some((moves.to_bits(), start_index));
                        let max_nodes = s.max_nodes.as_mut_slice();
                        while let Some((rem_bits, cur_index)) =
                            top.take().or_else(|| s.movement_heap.pop())
                        {
                            let rem = f64::from_bits(rem_bits);
                            let cur_node = &mut max_nodes[cur_index];
                            if rem < cur_node.score
                                || (cur_node.flags & MAX_FIRST_EXPANDED_BIT) != 0
                            {
                                continue;
                            }
                            cur_node.flags |= MAX_FIRST_EXPANDED_BIT;
                            let cur_tile = &map_tiles[cur_index];
                            debug_assert!(
                                rem > 0.0 && (max_nodes[cur_index].flags & MAX_FIRST_ZOC_MASK) != 2
                            );
                            let cur_road = cur_tile.road;
                            let fresh = cur_index == start_index && rem >= max_moves;
                            let cur_min_exit = if cur_road > 0 {
                                min_road_exit
                            } else {
                                min_non_road
                            };
                            if cur_min_exit > 0.0
                                && ((!fresh && rem < cur_min_exit)
                                    || (O::NEEDS_MOVEMENT_LEFT && rem <= cur_min_exit))
                            {
                                continue;
                            }
                            let cur_min_rem = (rem - cur_min_exit).max(0.0);
                            let source = position(cur_tile);
                            let source_is_water = tables.is_water(cur_tile);
                            let cur_river_check = cur_tile.river_edges != [false; 6]
                                && !source_is_water
                                && terms.amphibious <= 0.0
                                && !terms.ignores_river_movement_cost;
                            let cur_is_ggb = cur_tile.wonder == Some(tables.golden_gate_bridge);
                            let cur_dest_only =
                                dest_only_without_cliff && cur_tile.cliff_edges == [false; 6];
                            let mut cur_embark_fac: Option<bool> = None;
                            let neighbors_fallback;
                            let neighbors = match adj {
                                Some(table) => table[cur_index].as_slice(),
                                None => {
                                    neighbors_fallback = self.map.neighbor_indices(cur_index);
                                    neighbors_fallback.as_slice()
                                }
                            };
                            for &neighbor_index in neighbors {
                                let index = neighbor_index as usize;
                                let node = max_nodes[index];
                                let seen = node.gen == cur_gen;
                                let previous = if seen { node.score } else { UNSEEN };
                                if previous >= rem {
                                    continue;
                                }
                                if seen {
                                    if cur_min_exit > 0.0 && previous >= cur_min_rem {
                                        continue;
                                    }
                                    if V::ZOC_EXHAUSTS_MOVEMENT
                                        && (node.flags & MAX_FIRST_ZOC_MASK) == 2
                                        && previous >= 0.0
                                    {
                                        continue;
                                    }
                                }
                                let dest_tile = &map_tiles[index];
                                if cur_road > 0
                                    && dest_tile.road == 0
                                    && min_non_road > cur_min_exit
                                {
                                    if (!fresh && rem < min_non_road)
                                        || (O::NEEDS_MOVEMENT_LEFT && rem <= min_non_road)
                                    {
                                        continue;
                                    }
                                    if seen && previous >= (rem - min_non_road).max(0.0) {
                                        continue;
                                    }
                                }
                                if !seen && !passable(cur_index, index, cur_tile, dest_tile) {
                                    if cur_dest_only {
                                        max_nodes[index] = MaxFirstNode {
                                            score: f64::INFINITY,
                                            gen: cur_gen,
                                            flags: 3,
                                        };
                                    }
                                    continue;
                                }
                                let destination = position(dest_tile);
                                let cost = self.price_step_for_flood(
                                    terms,
                                    tables,
                                    source,
                                    cur_index,
                                    cur_road,
                                    cur_river_check,
                                    cur_is_ggb,
                                    &mut cur_embark_fac,
                                    destination,
                                    index,
                                    city_slots,
                                );
                                debug_assert!(
                                    cost >= if cur_road > 0 && dest_tile.road > 0 {
                                        min_road
                                    } else {
                                        min_non_road
                                    }
                                );
                                if (rem < cost && !fresh) || (O::NEEDS_MOVEMENT_LEFT && rem <= cost)
                                {
                                    continue;
                                }
                                let paid = (rem - cost).max(0.0);
                                if previous >= paid
                                    || (seen
                                        && !cur_dest_only
                                        && !passable(cur_index, index, cur_tile, dest_tile))
                                {
                                    continue;
                                }
                                let dest_max = match (fast_ordinary, destination.embarked) {
                                    (Some(ord_max), false) => ord_max,
                                    _ => {
                                        let f = allowance
                                            .get_or_insert_with(|| self.flood_allowance_for(unit));
                                        f(destination)
                                    }
                                };
                                let preclamp_embark = source.embarked != destination.embarked
                                    && terms.amphibious <= 0.0
                                    && !terms.ignores_shores;
                                let new_rem = if preclamp_embark {
                                    (rem.min(dest_max) - cost).max(0.0)
                                } else {
                                    paid.min(dest_max)
                                };
                                if O::NEEDS_MOVEMENT_LEFT && new_rem <= 0.0 {
                                    continue;
                                }
                                let mut new_zoc = if seen {
                                    node.flags & MAX_FIRST_ZOC_MASK
                                } else {
                                    0
                                };
                                let enters_zoc = if !zoc_active
                                    || (V::ZOC_EXHAUSTS_MOVEMENT && new_rem == 0.0)
                                {
                                    false
                                } else if new_zoc != 0 {
                                    debug_assert_eq!(
                                        new_zoc == 2,
                                        self.enters_enemy_zoc(&zoc.test, dest_tile.pos)
                                    );
                                    new_zoc == 2
                                } else {
                                    let value = self.enters_enemy_zoc_index_ctx(&zoc, index);
                                    new_zoc = if value { 2 } else { 1 };
                                    if seen {
                                        max_nodes[index].flags = (max_nodes[index].flags
                                            & !MAX_FIRST_ZOC_MASK)
                                            | new_zoc;
                                    }
                                    value
                                };
                                let arrival = V::arrival(new_rem, enters_zoc);
                                let score = arrival.remaining();
                                debug_assert!(
                                    score <= paid && paid <= rem,
                                    "movement arrival at {:?} kept {score} with {paid} left \
                                 from {rem}: a step granted movement, which makes the \
                                 unimprovable-arrival skip above unsound",
                                    dest_tile.pos
                                );
                                if score > previous {
                                    if !seen {
                                        if !(O::NEEDS_MOVEMENT_LEFT
                                            && ring1_out.is_none()
                                            && score <= 0.0)
                                        {
                                            s.movement_touched.push(index);
                                        }
                                        max_nodes[index] = MaxFirstNode {
                                            score,
                                            gen: cur_gen,
                                            flags: new_zoc,
                                        };
                                    } else {
                                        max_nodes[index].score = score;
                                    }
                                    record_parent_index(index, cur_index);
                                    let exit_min = if dest_tile.road > 0 {
                                        min_road_exit
                                    } else {
                                        min_non_road
                                    };
                                    let can_expand = if O::NEEDS_MOVEMENT_LEFT {
                                        score > exit_min
                                    } else {
                                        score >= exit_min
                                    };
                                    if score > 0.0 && !arrival.stopped() && can_expand {
                                        let item = (score.to_bits(), index);
                                        match top {
                                            Some(t) if item >= t => {
                                                top = Some(item);
                                                s.movement_heap.push(t);
                                            }
                                            None if s
                                                .movement_heap
                                                .peek()
                                                .is_none_or(|&h| item >= h) =>
                                            {
                                                top = Some(item);
                                            }
                                            _ => s.movement_heap.push(item),
                                        }
                                    }
                                }
                            }
                        }
                        output.reserve_reached(s.movement_touched.len());
                        for &index in s.movement_touched.iter() {
                            let node = max_nodes[index];
                            let zoc_val = node.flags & MAX_FIRST_ZOC_MASK;
                            let value = if index == start_index {
                                V::start(moves)
                            } else {
                                V::arrival(node.score, zoc_val == 2)
                            };
                            if let Some(ring1) = ring1_out.as_deref_mut() {
                                if index == start_index
                                    || (node.flags & MAX_FIRST_EXPANDED_BIT) != 0
                                    || zoc_val != 0
                                {
                                    ring1.push(index as u32);
                                }
                            }
                            output.push_reached_indexed(index, map_tiles[index].pos, value);
                        }
                        return;
                    }
                    if s.nodes.len() < tile_count {
                        s.nodes.resize(
                            tile_count,
                            MovementNode {
                                score: UNSEEN,
                                expanded: UNSEEN,
                                gen: 0,
                                zoc: 0,
                            },
                        );
                    }
                    s.gen = s.gen.wrapping_add(1);
                    if s.gen == 0 {
                        for node in &mut s.nodes {
                            node.gen = 0;
                        }
                        s.gen = 1;
                    }
                    let cur_gen = s.gen;
                    s.movement_touched.clear();
                    s.movement_frontier.clear();
                    s.nodes[start_index] = MovementNode {
                        score: moves,
                        expanded: UNSEEN,
                        gen: cur_gen,
                        zoc: 0,
                    };
                    s.movement_touched.push(start_index);
                    if moves > 0.0 {
                        s.movement_frontier.push(start_index);
                    }
                    let nodes = s.nodes.as_mut_slice();
                    while let Some(cur_index) = s.movement_frontier.pop() {
                        let cur_node = &mut nodes[cur_index];
                        let rem = cur_node.score;
                        if cur_node.expanded >= rem {
                            continue;
                        }
                        cur_node.expanded = rem;
                        let cur_tile = &map_tiles[cur_index];
                        debug_assert!(rem > 0.0 && nodes[cur_index].zoc != 2);
                        let cur_road = cur_tile.road;
                        let fresh = cur_index == start_index && rem >= max_moves;
                        let cur_min_exit = if cur_road > 0 {
                            min_road_exit
                        } else {
                            min_non_road
                        };
                        if cur_min_exit > 0.0
                            && ((!fresh && rem < cur_min_exit)
                                || (O::NEEDS_MOVEMENT_LEFT && rem <= cur_min_exit))
                        {
                            continue;
                        }
                        let cur_min_rem = (rem - cur_min_exit).max(0.0);
                        let source = position(cur_tile);
                        let source_is_water = tables.is_water(cur_tile);
                        let cur_river_check = cur_tile.river_edges != [false; 6]
                            && !source_is_water
                            && terms.amphibious <= 0.0
                            && !terms.ignores_river_movement_cost;
                        let cur_is_ggb = cur_tile.wonder == Some(tables.golden_gate_bridge);
                        let cur_dest_only =
                            dest_only_without_cliff && cur_tile.cliff_edges == [false; 6];
                        let mut cur_embark_fac: Option<bool> = None;
                        let neighbors = match adj {
                            Some(table) => table[cur_index],
                            None => self.map.neighbor_indices(cur_index),
                        };
                        for &neighbor_index in neighbors.as_slice() {
                            let index = neighbor_index as usize;
                            let node = nodes[index];
                            let seen = node.gen == cur_gen;
                            let previous = if seen { node.score } else { UNSEEN };
                            if previous >= rem {
                                continue;
                            }
                            if seen && cur_min_exit > 0.0 && previous >= cur_min_rem {
                                continue;
                            }
                            let dest_tile = &map_tiles[index];
                            let min_cost = if cur_road > 0 && dest_tile.road > 0 {
                                min_road
                            } else {
                                min_non_road
                            };
                            if min_cost > 0.0 {
                                if (!fresh && rem < min_cost)
                                    || (O::NEEDS_MOVEMENT_LEFT && rem <= min_cost)
                                {
                                    continue;
                                }
                                if seen && previous >= (rem - min_cost).max(0.0) {
                                    continue;
                                }
                            }
                            if !seen && !passable(cur_index, index, cur_tile, dest_tile) {
                                if cur_dest_only {
                                    nodes[index] = MovementNode {
                                        score: f64::INFINITY,
                                        expanded: UNSEEN,
                                        gen: cur_gen,
                                        zoc: 3,
                                    };
                                }
                                continue;
                            }
                            let destination = position(dest_tile);
                            let cost = self.price_step_for_flood(
                                terms,
                                tables,
                                source,
                                cur_index,
                                cur_road,
                                cur_river_check,
                                cur_is_ggb,
                                &mut cur_embark_fac,
                                destination,
                                index,
                                city_slots,
                            );
                            debug_assert!(cost >= min_cost);
                            if (rem < cost && !fresh) || (O::NEEDS_MOVEMENT_LEFT && rem <= cost) {
                                continue;
                            }
                            let paid = (rem - cost).max(0.0);
                            if previous >= paid
                                || (seen
                                    && !cur_dest_only
                                    && !passable(cur_index, index, cur_tile, dest_tile))
                            {
                                continue;
                            }
                            let dest_max = match (fast_ordinary, destination.embarked) {
                                (Some(ord_max), false) => ord_max,
                                _ => {
                                    let f = allowance
                                        .get_or_insert_with(|| self.flood_allowance_for(unit));
                                    f(destination)
                                }
                            };
                            let preclamp_embark = source.embarked != destination.embarked
                                && terms.amphibious <= 0.0
                                && !terms.ignores_shores;
                            let new_rem = if preclamp_embark {
                                (rem.min(dest_max) - cost).max(0.0)
                            } else {
                                paid.min(dest_max)
                            };
                            if O::NEEDS_MOVEMENT_LEFT && new_rem <= 0.0 {
                                continue;
                            }
                            let mut new_zoc = if seen { node.zoc } else { 0 };
                            let enters_zoc =
                                if !zoc_active || (V::ZOC_EXHAUSTS_MOVEMENT && new_rem == 0.0) {
                                    false
                                } else if new_zoc != 0 {
                                    debug_assert_eq!(
                                        new_zoc == 2,
                                        self.enters_enemy_zoc(&zoc.test, dest_tile.pos)
                                    );
                                    new_zoc == 2
                                } else {
                                    let value = self.enters_enemy_zoc_index_ctx(&zoc, index);
                                    new_zoc = if value { 2 } else { 1 };
                                    if seen {
                                        nodes[index].zoc = new_zoc;
                                    }
                                    value
                                };
                            let arrival = V::arrival(new_rem, enters_zoc);
                            let score = arrival.remaining();
                            debug_assert!(
                                score <= paid && paid <= rem,
                                "movement arrival at {:?} kept {score} with {paid} left \
                             from {rem}: a step granted movement, which makes the \
                             unimprovable-arrival skip above unsound",
                                dest_tile.pos
                            );
                            if score > previous {
                                if !seen {
                                    s.movement_touched.push(index);
                                    nodes[index] = MovementNode {
                                        score,
                                        expanded: UNSEEN,
                                        gen: cur_gen,
                                        zoc: new_zoc,
                                    };
                                } else {
                                    nodes[index].score = score;
                                }
                                record_parent_index(index, cur_index);
                                let exit_min = if dest_tile.road > 0 {
                                    min_road_exit
                                } else {
                                    min_non_road
                                };
                                let can_expand = if O::NEEDS_MOVEMENT_LEFT {
                                    score > exit_min
                                } else {
                                    score >= exit_min
                                };
                                if score > 0.0 && !arrival.stopped() && can_expand {
                                    s.movement_frontier.push(index);
                                }
                            }
                        }
                    }
                    output.reserve_reached(s.movement_touched.len());
                    for &index in s.movement_touched.iter() {
                        let node = nodes[index];
                        let value = if index == start_index {
                            V::start(moves)
                        } else {
                            V::arrival(node.score, node.zoc == 2)
                        };
                        if let Some(ring1) = ring1_out.as_deref_mut() {
                            if index == start_index || node.expanded != UNSEEN || node.zoc != 0 {
                                ring1.push(index as u32);
                            }
                        }
                        output.push_reached_indexed(index, map_tiles[index].pos, value);
                    }
                    return;
                }
                self.relax_movement_indexed_reentrant::<V, P, R, O, MAX_FIRST>(
                    unit,
                    start_index,
                    moves,
                    max_moves,
                    terms,
                    tables,
                    &zoc,
                    zoc_active,
                    min_non_road,
                    min_road,
                    min_road_exit,
                    city_slots,
                    tile_count,
                    map_tiles,
                    fast_ordinary,
                    &passable,
                    &mut record_parent_index,
                    output,
                    ring1_out,
                    None,
                );
            });
        }
        #[cfg(test)]
        {
            let mut scratch = self.route_scratch.borrow_mut();
            if scratch.movement_score.len() < tile_count {
                scratch.movement_score.resize(tile_count, UNSEEN);
                scratch.movement_expanded.resize(tile_count, UNSEEN);
                scratch.movement_zoc.resize(tile_count, None);
            }
            if !scratch.movement_touched.is_empty() {
                let touched = scratch.movement_touched.len();
                for index in 0..touched {
                    let slot = scratch.movement_touched[index];
                    scratch.movement_score[slot] = UNSEEN;
                    scratch.movement_expanded[slot] = UNSEEN;
                    scratch.movement_zoc[slot] = None;
                }
                scratch.movement_touched.clear();
            }
            if MAX_FIRST {
                scratch.movement_heap.clear();
            } else {
                scratch.movement_frontier.clear();
            }
            scratch.movement_score[start_index] = moves;
            scratch.movement_touched.push(start_index);
            if moves > 0.0 {
                if MAX_FIRST {
                    scratch.movement_heap.push((moves.to_bits(), start_index));
                } else {
                    scratch.movement_frontier.push(start_index);
                }
            }
            let mut impassable_touched: Vec<usize> = Vec::new();
            loop {
                let (cur_index, rem) = if MAX_FIRST {
                    let Some((rem_bits, cur_index)) = scratch.movement_heap.pop() else {
                        break;
                    };
                    let rem = f64::from_bits(rem_bits);
                    if rem < scratch.movement_score[cur_index]
                        || scratch.movement_expanded[cur_index] >= rem
                    {
                        continue;
                    }
                    (cur_index, rem)
                } else {
                    let Some(cur_index) = scratch.movement_frontier.pop() else {
                        break;
                    };
                    let rem = scratch.movement_score[cur_index];
                    // A tile improved twice can sit on the LIFO stack twice; once it
                    // has been expanded at `rem`, any older duplicate entry pops with
                    // the same score and cannot improve any neighbor.
                    if scratch.movement_expanded[cur_index] >= rem {
                        continue;
                    }
                    (cur_index, rem)
                };
                scratch.movement_expanded[cur_index] = rem;
                let cur_tile = &map_tiles[cur_index];
                debug_assert!(rem > 0.0 && scratch.movement_zoc[cur_index] != Some(true));
                let source = position(cur_tile);
                let source_is_water = tables.is_water(cur_tile);
                let cur_road = cur_tile.road;
                let cur_river_check = cur_tile.river_edges != [false; 6]
                    && !source_is_water
                    && terms.amphibious <= 0.0
                    && !terms.ignores_river_movement_cost;
                let cur_is_ggb = cur_tile.wonder == Some(tables.golden_gate_bridge);
                let cur_dest_only = dest_only_without_cliff && cur_tile.cliff_edges == [false; 6];
                let mut cur_embark_fac: Option<bool> = None;
                let fresh = cur_index == start_index && rem >= max_moves;
                let neighbors = self.map.neighbor_indices(cur_index);
                for &neighbor_index in neighbors.as_slice() {
                    let index = neighbor_index as usize;
                    // ⭐ SKIP THE ARRIVALS THAT CANNOT WIN, BEFORE PAYING FOR THEM.
                    let previous = scratch.movement_score[index];
                    if previous >= rem {
                        debug_assert!(
                            previous != f64::INFINITY
                                || !passable(cur_index, index, cur_tile, &map_tiles[index])
                        );
                        continue;
                    }
                    let dest_tile = &map_tiles[index];
                    let min_cost = if cur_road > 0 && dest_tile.road > 0 {
                        min_road
                    } else {
                        min_non_road
                    };
                    if min_cost > 0.0 {
                        if (!fresh && rem < min_cost) || (O::NEEDS_MOVEMENT_LEFT && rem <= min_cost)
                        {
                            continue;
                        }
                        if previous != UNSEEN && previous >= (rem - min_cost).max(0.0) {
                            continue;
                        }
                    }
                    if previous == UNSEEN && !passable(cur_index, index, cur_tile, dest_tile) {
                        if cur_dest_only {
                            scratch.movement_score[index] = f64::INFINITY;
                            impassable_touched.push(index);
                        }
                        continue;
                    }
                    let destination = position(dest_tile);
                    let cost = self.price_step_for_flood(
                        terms,
                        tables,
                        source,
                        cur_index,
                        cur_road,
                        cur_river_check,
                        cur_is_ggb,
                        &mut cur_embark_fac,
                        destination,
                        index,
                        city_slots,
                    );
                    debug_assert!(
                        cost >= min_cost,
                        "step {:?} -> {:?} cost {cost} fell below lower bound {min_cost}",
                        cur_tile.pos,
                        dest_tile.pos
                    );
                    if (rem < cost && !fresh) || (O::NEEDS_MOVEMENT_LEFT && rem <= cost) {
                        continue;
                    }
                    let paid = (rem - cost).max(0.0);
                    if previous >= paid {
                        continue;
                    }
                    if previous != UNSEEN {
                        if cur_dest_only {
                            debug_assert!(passable(cur_index, index, cur_tile, dest_tile));
                        } else if !passable(cur_index, index, cur_tile, dest_tile) {
                            continue;
                        }
                    }
                    let n = dest_tile.pos;
                    let dest_max = match (fast_ordinary, destination.embarked) {
                        (Some(ord_max), false) => {
                            let f = allowance.get_or_insert_with(|| self.flood_allowance_for(unit));
                            debug_assert_eq!(ord_max, f(destination));
                            ord_max
                        }
                        _ => {
                            let f = allowance.get_or_insert_with(|| self.flood_allowance_for(unit));
                            f(destination)
                        }
                    };
                    let preclamp_embark = source.embarked != destination.embarked
                        && terms.amphibious <= 0.0
                        && !terms.ignores_shores;
                    let new_rem = if preclamp_embark {
                        (rem.min(dest_max) - cost).max(0.0)
                    } else {
                        paid.min(dest_max)
                    };
                    if O::NEEDS_MOVEMENT_LEFT && new_rem <= 0.0 {
                        continue;
                    }
                    // Entry may be reconsidered from several neighbors, especially
                    // when ZOC zeroes an earlier arrival. Only the remaining
                    // movement depends on the route: this predicate reads the
                    // fixed formation, destination and board. Its result expires
                    // with this flood, using the same touched list as its scores.
                    // A path with zero left already has the same score with
                    // or without ZOC. Leave the answer unknown in case a
                    // faster route reaches this tile later. An approach must
                    // still report the stop separately.
                    let enters_zoc = if !zoc_active || (V::ZOC_EXHAUSTS_MOVEMENT && new_rem == 0.0)
                    {
                        false
                    } else if let Some(cached) = scratch.movement_zoc[index] {
                        debug_assert_eq!(cached, self.enters_enemy_zoc(&zoc.test, n));
                        cached
                    } else {
                        let value = self.enters_enemy_zoc_index_ctx(&zoc, index);
                        scratch.movement_zoc[index] = Some(value);
                        value
                    };
                    let arrival = V::arrival(new_rem, enters_zoc);
                    // ⚠ The zone-of-control rule is applied BEFORE the improvement
                    // test, not after it: `flow_past` and `path_to` compare the
                    // zeroed value, so a second arrival at a tile inside a zone of
                    // control never improves on the first and never re-parents it.
                    // Comparing the pre-ZOC movement instead leaves every distance
                    // identical and hands `path_to` a different walk to a
                    // destination under a zone of control.
                    let score = arrival.remaining();
                    // ⭐ THE SKIP ABOVE IS AN ARITHMETIC ARGUMENT, SO CHECK IT.
                    // The guard at the top of this body drops an arrival whose tile
                    // already holds `rem` or better, on the grounds that no arrival
                    // can carry more movement than the tile it came from:
                    // `unit_step_cost` ends `cost.max(0.0)`, `rem > 0` is guaranteed
                    // above, `(rem - cost).max(0.0) <= rem`, `.min(capped_moves_at)`
                    // only lowers it, and both `FloodArrival::arrival` impls keep
                    // that value or zero it for a zone of control. Nothing in the
                    // suite tested that chain -- it held by reading, and a later
                    // change to any link would silently turn the skip into a
                    // wrong answer that only a paired A/B would notice.
                    //
                    // `[profile.ci]` sets `debug-assertions = true` precisely so
                    // guards like this run in the build that gates a merge, so this
                    // is a real check on every one of the ~3,200 tests and costs
                    // nothing in `release`.
                    debug_assert!(
                        score <= paid && paid <= rem,
                        "movement arrival at {n:?} kept {score} with {paid} left \
                     from {rem}: a step granted movement, which makes the \
                     unimprovable-arrival skip above unsound"
                    );
                    if score > previous {
                        if previous == UNSEEN {
                            scratch.movement_touched.push(index);
                        }
                        scratch.movement_score[index] = score;
                        record_parent_index(index, cur_index);
                        if score > 0.0 && !arrival.stopped() {
                            if MAX_FIRST {
                                scratch.movement_heap.push((score.to_bits(), index));
                            } else {
                                scratch.movement_frontier.push(index);
                            }
                        }
                    }
                }
            }
            for idx in impassable_touched {
                scratch.movement_score[idx] = UNSEEN;
            }
            output.reserve_reached(scratch.movement_touched.len());
            for &index in &scratch.movement_touched {
                let value = if index == start_index {
                    V::start(moves)
                } else {
                    // Reapplying ZOC leaves a zeroed score at zero. Approach
                    // scores keep their movement and carry the stop separately.
                    V::arrival(
                        scratch.movement_score[index],
                        scratch.movement_zoc[index] == Some(true),
                    )
                };
                if let Some(ring1) = ring1_out.as_deref_mut() {
                    if index == start_index
                        || scratch.movement_expanded[index] != UNSEEN
                        || scratch.movement_zoc[index].is_some()
                    {
                        ring1.push(index as u32);
                    }
                }
                output.push_reached_indexed(index, map_tiles[index].pos, value);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn relax_movement<V, P, R>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        passable: P,
        record_parent: R,
    ) -> BTreeMap<Pos, V>
    where
        V: FloodArrival,
        P: Fn(Pos, Pos) -> bool,
        R: FnMut(Pos, Pos),
    {
        let mut best = BTreeMap::new();
        self.relax_movement_into(uid, start, moves, passable, record_parent, &mut best);
        best
    }

    /// This turn's cheapest legal path to `to`, or `None` when the unit cannot
    /// finish there this turn.
    ///
    /// Intermediate hexes may hold the unit's own units — Civilization VI lets
    /// a unit walk through its own column and forbids only ending stacked, see
    /// [`Game::entry_at`] — so the returned path is a sequence of steps to
    /// execute together, not a list of places the unit may be left standing.
    /// `Action::MoveTo` is the only thing that may execute it.
    pub(crate) fn path_to(&self, uid: u32, to: Pos) -> Option<Vec<Pos>> {
        let unit = self.units.get(&uid)?;
        let (start, moves) = (unit.pos, unit.moves_left);
        if start == to {
            return Some(vec![]);
        }
        if !self.can_stop(uid, to) {
            return None;
        }
        if self.wdist_capped(start, to, 1) == 1 {
            return self.can_move(uid, to).then_some(vec![to]);
        }
        if self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        if let Some(cached) = self
            .kept_flood_read(uid, KeptFloodKind::Stops, |entry| {
                if entry.reach.binary_search(&to).is_err() {
                    return Some(None);
                }
                entry.parents.as_ref().map(|parents| {
                    parents.get(&to)?;
                    let mut path = vec![to];
                    let mut cur = to;
                    while let Some(p) = parents.get(&cur) {
                        if *p == start {
                            break;
                        }
                        path.push(*p);
                        cur = *p;
                    }
                    path.reverse();
                    Some(path)
                })
            })
            .flatten()
        {
            return cached;
        }
        let start_idx = self.map.tiles.index_of(start)?;
        let to_idx = self.map.tiles.index_of(to)?;
        struct FlatParentScratch {
            gen: u32,
            seen_gen: Vec<u32>,
            parent: Vec<u32>,
        }
        thread_local! {
            static PATH_TO_PARENTS: std::cell::RefCell<FlatParentScratch> =
                const {
                    std::cell::RefCell::new(FlatParentScratch {
                        gen: 0,
                        seen_gen: Vec::new(),
                        parent: Vec::new(),
                    })
                };
        }
        let mut flat = PATH_TO_PARENTS.with(|cell| {
            std::mem::replace(
                &mut *cell.borrow_mut(),
                FlatParentScratch {
                    gen: 0,
                    seen_gen: Vec::new(),
                    parent: Vec::new(),
                },
            )
        });
        let tile_count = self.map.tiles.len();
        if flat.seen_gen.len() < tile_count {
            flat.seen_gen.resize(tile_count, 0);
            flat.parent.resize(tile_count, 0);
        }
        flat.gen = flat.gen.wrapping_add(1);
        if flat.gen == 0 {
            flat.seen_gen.fill(0);
            flat.gen = 1;
        }
        let cur_gen = flat.gen;
        let _memo = self.movement_query_memo();
        self.relax_movement_indexed_core::<f64, _, _, _, false>(
            uid,
            start,
            moves,
            None,
            None,
            self.flow_past_neighbor_passer_indexed(unit, false),
            true,
            |n_idx, cur_idx| {
                flat.seen_gen[n_idx] = cur_gen;
                flat.parent[n_idx] = cur_idx as u32;
            },
            &mut DiscardReached,
            None,
        );
        let result = if flat.seen_gen[to_idx] == cur_gen {
            let map_tiles = self.map.tiles.values().as_slice();
            let mut path = vec![to];
            let mut cur = to_idx;
            while flat.seen_gen[cur] == cur_gen {
                let p = flat.parent[cur] as usize;
                if p == start_idx {
                    break;
                }
                path.push(map_tiles[p].pos);
                cur = p;
            }
            path.reverse();
            Some(path)
        } else {
            None
        };
        PATH_TO_PARENTS.with(|cell| {
            let mut slot = cell.borrow_mut();
            if flat.seen_gen.capacity() >= slot.seen_gen.capacity() {
                *slot = flat;
            }
        });
        result
    }

    /// [`Game::path_to`], keeping the unit's flood in `flood` for the next
    /// target. The flood covers the unit's whole remaining movement and
    /// does not depend on the target, so a caller asking one unit on one
    /// board for paths to many targets floods once instead of once a target.
    /// Every per-target check runs as before, in the same order.
    fn path_to_in(
        &self,
        uid: u32,
        to: Pos,
        flood: &mut Option<Arc<FloodParents>>,
    ) -> Option<Vec<Pos>> {
        let unit = self.units.get(&uid)?;
        let (start, moves) = (unit.pos, unit.moves_left);
        if start == to {
            return Some(vec![]);
        }
        if !self.can_stop(uid, to) {
            return None;
        }
        // MoveTo is also the protocol used for an AI route's already chosen
        // adjacent step. Do not flood the unit's whole remaining movement
        // area merely to rediscover that one-edge path.
        if self.wdist_capped(start, to, 1) == 1 {
            return self.can_move(uid, to).then_some(vec![to]);
        }
        if self.formation_movement_locked_by_zoc(uid) {
            return None;
        }
        let parent = flood.get_or_insert_with(|| {
            let _memo = self.movement_query_memo();
            let mut parent = FloodParents::default();
            // Run for its parents: `f64` is the zone-of-control rule `flow`
            // uses, which is what this path has always been read against.
            // What the flood reached is not read, so it is not kept; the
            // parents are only ever asked one tile at a time, so they are
            // hashed.
            self.relax_movement_indexed_passer_into::<f64, _, _, _>(
                uid,
                start,
                moves,
                self.neighbor_passer_indexed_for(unit, false),
                |n, cur| {
                    parent.insert(n, cur);
                },
                &mut DiscardReached,
            );
            Arc::new(parent)
        });
        parent.get(&to)?;
        let mut path = vec![to];
        let mut cur = to;
        while let Some(p) = parent.get(&cur) {
            if *p == start {
                break;
            }
            path.push(*p);
            cur = *p;
        }
        path.reverse();
        Some(path)
    }

    /// Every tile this unit can end a move on this turn, with the movement it
    /// keeps THERE for a blow, and the path that gets it there.
    ///
    /// The same flood as [`Game::reachable`] with one difference that matters
    /// to a planner: entering enemy zone of control still stops further
    /// movement (the flood does not expand past such a tile), but the
    /// movement the unit keeps on arrival is reported rather than zeroed —
    /// `flow` writes 0 there, which is right for "can it move on" and wrong
    /// for "can it still strike", since a unit that stops in a zone of
    /// control keeps its unused movement for the attack (`do_attack`,
    /// `do_ranged`, `can_pay_melee_entry`). Paths are the flood's own
    /// parents, so every step is one the engine will accept in sequence.
    ///
    /// A reading for candidate generation, never a permission: the engine
    /// re-decides every step when the line is played.
    ///
    /// ⚠ A path may cross tiles held by this unit's own units — Civilization
    /// VI forbids ending stacked, not passing through, see [`Game::entry_at`]
    /// — so a path is a single order and not a list of places to leave the
    /// unit. Replay one with `Action::MoveTo`; walking it with one `Move` per
    /// step stops dead at the first friendly tile.
    ///
    /// Test-only: the reference the path-free readers below are checked against.
    #[cfg(test)]
    pub(crate) fn approach_reach(&self, uid: u32) -> BTreeMap<Pos, (f64, Vec<Pos>)> {
        let mut out = BTreeMap::new();
        let Some(unit) = self.units.get(&uid) else {
            return out;
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        if moves <= 0.0 || self.formation_movement_locked_by_zoc(uid) {
            return out;
        }
        let _memo = self.movement_query_memo();
        // Per tile: movement kept on arrival, and whether the arrival stopped
        // the unit (zone of control) so nothing expands from it.
        let mut parent: crate::fast_map::FastMap<Pos, Pos> = crate::fast_map::FastMap::default();
        let mut best: BTreeMap<Pos, (f64, bool)> = BTreeMap::new();
        self.relax_movement_indexed_passer_into(
            uid,
            start,
            moves,
            self.neighbor_passer_indexed_for(unit, false),
            |n, cur| {
                parent.insert(n, cur);
            },
            &mut best,
        );
        for (pos, (rem, _)) in best {
            // The flood crosses our own column and never ends on it, so a
            // stand behind a friendly unit is a step on the way and not a
            // candidate. See `Game::entry_at`.
            if pos == start || !self.can_stop(uid, pos) {
                continue;
            }
            let mut path = vec![pos];
            let mut cur = pos;
            while let Some(p) = parent.get(&cur) {
                if *p == start {
                    break;
                }
                path.push(*p);
                cur = *p;
            }
            path.reverse();
            out.insert(pos, (rem, path));
        }
        out
    }

    /// Attack arrival movement without materializing a path for each stand.
    /// Uses the same flood and stopping gates as `approach_reach`. Discovery
    /// order is private to readers that sort their resulting target set.
    pub(crate) fn approach_arrivals(&self, uid: u32) -> Vec<(Pos, f64)> {
        let Some(unit) = self.units.get(&uid) else {
            return Vec::new();
        };
        let (start, moves) = (unit.pos, unit.moves_left);
        if moves <= 0.0 || self.formation_movement_locked_by_zoc(uid) {
            return Vec::new();
        }
        self.approach_arrivals_with(uid, start, moves)
    }

    /// Append the fresh turn's [`Self::approach_arrivals`] with movement
    /// left to strike. The caller supplies the unit's own stand first.
    ///
    /// ★★★ THE BOARD IS READ, NOT REWRITTEN. The one caller that wants this
    /// (`strike_reach_of`, an enemy's reach on its next turn) used to get it
    /// by taking a copy of the whole game, writing `moves_left`, `moved`,
    /// `acted`, `zoc_stopped` and `started_turn_in_zoc` on the unit, asking
    /// `approach_arrivals`, and writing them back — a copy of the game for
    /// every table of reaches it rebuilt, and no query scope could span two
    /// enemies because the board was being written between them.
    ///
    /// Exact because those five fields have exactly two readers on this
    /// path. `moves_left` is read by the line above that seeds the flood, and
    /// here the seed is `unit_max_moves`, the value that was written. The
    /// other four are read only by `formation_movement_locked_by_zoc`
    /// (`zone_of_control.rs`), and `formation_movement_locked_on_a_fresh_turn`
    /// is that function with them cleared. The flood itself is given its
    /// start and its movement and asks the unit for nothing a turn changes:
    /// `relax_movement_into`, `can_pass_neighbor`, `unit_step_cost`,
    /// `capped_moves_at`, `enters_enemy_zoc` and `can_stop` read its kind,
    /// owner, place, formation and link. `strike_reach_tests` holds the two
    /// routes equal over every military unit of a played game, with the
    /// flags set every way round.
    pub(crate) fn approach_arrivals_on_a_fresh_turn(&self, uid: u32, stands: &mut Vec<(Pos, f64)>) {
        let Some((unit, start, moves)) = self.fresh_turn_approach(uid) else {
            return;
        };
        let _memo = self.movement_query_memo();
        let tables = movement::movement_tables(&self.rules);
        let uflags = tables.unit_flags(unit.kind);
        let war_mask = self.war_mask_cached(unit.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        self.relax_movement_indexed_core::<(f64, bool), _, _, _, true>(
            uid,
            start,
            moves,
            Some(moves),
            None,
            self.flow_past_neighbor_passer_indexed(unit, false),
            true,
            |_, _| {},
            &mut StrikeStands {
                game: self,
                unit,
                tables,
                uflags,
                war_mask,
                has_gp_plots,
                start,
                stands,
            },
            None,
        );
    }

    /// All fresh-turn arrivals, including exhausted ones, and every tile
    /// the flood relaxed, even those it only crossed: the reference
    /// `arrival_budget_tests` holds the pruned flood to.
    #[cfg(test)]
    pub(crate) fn approach_arrivals_on_a_fresh_turn_with_flood(
        &self,
        uid: u32,
    ) -> (Vec<(Pos, f64)>, Vec<Pos>) {
        let Some(unit) = self.units.get(&uid) else {
            return (Vec::new(), Vec::new());
        };
        let Some((_, start, moves)) = self.fresh_turn_approach_for(unit) else {
            return (Vec::new(), vec![unit.pos]);
        };
        let _memo = self.movement_query_memo();
        let tables = movement::movement_tables(&self.rules);
        let uflags = tables.unit_flags(unit.kind);
        let war_mask = self.war_mask_cached(unit.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        let mut sink = ApproachWithFloodSink {
            game: self,
            unit,
            tables,
            uflags,
            war_mask,
            has_gp_plots,
            start,
            stops: Vec::new(),
            relaxed: Vec::new(),
        };
        self.relax_movement_indexed_core::<(f64, bool), _, _, _, true>(
            uid,
            start,
            moves,
            Some(moves),
            None,
            self.neighbor_passer_indexed_for(unit, false),
            true,
            |_, _| {},
            &mut sink,
            None,
        );
        sink.relaxed.push(start);
        (sink.stops, sink.relaxed)
    }

    /// Where a fresh turn's approach starts and with how much movement, or
    /// `None` when it cannot move at all (no movement, or locked in place).
    fn fresh_turn_approach(&self, uid: u32) -> Option<(&Unit, Pos, f64)> {
        let unit = self.units.get(&uid)?;
        self.fresh_turn_approach_for(unit)
    }

    fn fresh_turn_approach_for<'a>(&self, unit: &'a Unit) -> Option<(&'a Unit, Pos, f64)> {
        let (start, moves) = (unit.pos, self.unit_max_moves_for(unit));
        (moves > 0.0 && !self.formation_movement_locked_on_a_fresh_turn(unit.id))
            .then_some((unit, start, moves))
    }

    /// The flood both of the above run, once each has settled where the unit
    /// starts and with how much movement.
    fn approach_arrivals_with(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, f64)> {
        let unit = &self.units[&uid];
        let _memo = self.movement_query_memo();
        let tables = movement::movement_tables(&self.rules);
        let uflags = tables.unit_flags(unit.kind);
        let war_mask = self.war_mask_cached(unit.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        let mut sink = ApproachStopsSink {
            game: self,
            unit,
            tables,
            uflags,
            war_mask,
            has_gp_plots,
            start,
            stops: Vec::new(),
        };
        self.relax_movement_indexed_passer_into(
            uid,
            start,
            moves,
            self.neighbor_passer_indexed_for(unit, false),
            |_, _| {},
            &mut sink,
        );
        sink.stops
    }

    /// Every tile the approach relaxes, with the movement it keeps there.
    #[cfg(test)]
    fn approach_flood(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, (f64, bool))> {
        let unit = &self.units[&uid];
        let _memo = self.movement_query_memo();
        let mut arrivals: Vec<(Pos, (f64, bool))> = Vec::new();
        self.relax_movement_indexed_passer_into(
            uid,
            start,
            moves,
            self.neighbor_passer_indexed_for(unit, false),
            |_, _| {},
            &mut arrivals,
        );
        arrivals
    }

    /// Where to walk toward `target` when the way forward is blocked by
    /// nothing but this unit's own units.
    ///
    /// The cheap gate first: unless some neighbour is a tile this unit may
    /// cross and may not stand on, there is no crossing to look for — and that
    /// is exactly one of ours on our own stacking layer, because every other
    /// refusal ([`Game::entry_at`]) blocks the crossing too. Past that gate the
    /// answer is the reachable tile that most improves the distance to
    /// `target` and whose walk actually crosses one of ours, which is what
    /// keeps this from quietly becoming a second mover competing with an
    /// ordinary march. Execute it with `Action::MoveTo`, the only action that
    /// may cross.
    ///
    /// Both a controller and the browser's travel order need this, and for the
    /// same reason: a router that only ever offers a tile the unit may stand
    /// on has nothing to say about a column in a defile.
    ///
    /// Deliberately unbounded: a caller reaches this only when every ordinary
    /// step has already been refused, so the unit is boxed in and its
    /// reachable set is small. A cap here would silently drop the far end of a
    /// long column.
    pub fn pass_through_destination(&self, uid: u32, target: Pos, stop_range: i32) -> Option<Pos> {
        let cur = self.units.get(&uid)?.pos;
        let here = self.wdist(cur, target);
        if here <= stop_range {
            return None;
        }
        if !self
            .nbrs(cur)
            .into_iter()
            .any(|n| self.can_pass_neighbor(uid, cur, n) && !self.can_stop(uid, n))
        {
            return None;
        }
        let (reachable, mut flood) = self.reachable_with_parents(uid);
        let kept_without_parents = flood.is_none();
        let mut candidates: Vec<(i32, Pos)> = reachable
            .into_iter()
            .map(|pos| (self.wdist(pos, target), pos))
            .filter(|(distance, _)| *distance < here && *distance >= stop_range)
            .collect();
        candidates.sort_unstable();
        // One flood for every candidate: the unit and the board are the same
        // for each, and only the walk back from the candidate differs. It is
        // the flood `reachable` just ran, when it ran one, or the parents kept
        // with its answer.
        let destination = candidates
            .into_iter()
            .find(|(_, pos)| {
                self.path_to_in(uid, *pos, &mut flood)
                    .is_some_and(|path| path.iter().any(|step| !self.can_stop(uid, *step)))
            })
            .map(|(_, pos)| pos);
        // ★ A unit boxed in by its own column is asked again, for its next
        // goal, on a board nothing has moved on: the walk this found is
        // refused when it would retrace the unit's steps, and the unit is
        // left where it stood. On site-bench seed 11 (200 turns) 69,422 of
        // 69,483 floods here were such a second ask, each flooding again
        // because only the stops were kept. The parents are kept beside them
        // now: the answer `reachable` gave was found holding just above, and
        // nothing has been written since.
        if kept_without_parents {
            if let Some(parents) = &flood {
                self.keep_flood_parents(uid, Arc::clone(parents));
            }
        }
        destination
    }

    /// The movement a unit would pay to enter `to` from `from` — the exact
    /// preflight a melee blow needs after a move (`can_pay_melee_entry`).
    pub(crate) fn step_cost_for(&self, uid: u32, from: Pos, to: Pos) -> f64 {
        self.unit_step_cost(uid, from, to)
    }

    /// All tiles the unit can reach this turn with its remaining movement
    /// (Dijkstra maximizing leftover MP; every intermediate tile must be
    /// legally crossable, and the destination legally stoppable).
    ///
    /// A tile occupied by one of this unit's own units on the same stacking
    /// layer is crossed, never offered: the flood expands through it and
    /// [`Game::can_stop`] then drops it. That is the Civilization VI rule, and
    /// it is why this is not simply the flood's key set — see
    /// [`Game::entry_at`].
    ///
    /// Kept, like [`Self::threat_reach`], while nothing the flood read has
    /// moved: see `ThreatReaches`.
    pub fn reachable(&self, uid: u32) -> Vec<Pos> {
        let (start, moves) = match self.units.get(&uid) {
            Some(u) => (u.pos, u.moves_left),
            None => return vec![],
        };
        if moves <= 0.0 {
            return vec![];
        }
        if let Some(stops) = self.kept_stops(uid, start, moves) {
            return stops;
        }
        let _memo = self.movement_query_memo();
        let mut buf = REACHED_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        let mut ring1 = RING1_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        buf.clear();
        ring1.clear();
        let mut reached = IndexedReach(buf);
        self.flow_past_with_ring1_into(uid, start, moves, false, &mut reached, &mut ring1);
        let stops = self.keep_stops_indexed_slice(uid, start, &reached.0, &ring1);
        let mut buf = reached.0;
        buf.clear();
        REACHED_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if buf.capacity() > slot.capacity() {
                *slot = buf;
            }
        });
        ring1.clear();
        RING1_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if ring1.capacity() > slot.capacity() {
                *slot = ring1;
            }
        });
        stops
    }

    /// [`Self::reachable`], and the parents of the flood it ran to answer, for
    /// a caller about to walk back from the tiles it offers. When the answer
    /// was kept, the parents kept with it; `None` when the answer was kept
    /// without them (see [`Self::keep_flood_parents`]) and nothing was flooded.
    ///
    /// The flood is `flow`'s, with each improved arrival's parent recorded as
    /// [`Self::path_to_in`] records them: the same relaxation from the same
    /// unit, movement and passer, and the relaxation does not read what it
    /// records. So the parents are the ones `path_to_in` would flood again
    /// for, and seeding its `flood` with them answers every path the same.
    fn reachable_with_parents(&self, uid: u32) -> (Vec<Pos>, Option<Arc<FloodParents>>) {
        let Some((start, moves)) = self.units.get(&uid).map(|u| (u.pos, u.moves_left)) else {
            return (vec![], None);
        };
        if moves <= 0.0 {
            return (vec![], Some(empty_flood_parents_arc()));
        }
        if let Some((stops, parents)) = self.kept_stops_and_parents(uid, start, moves) {
            return (stops, parents);
        }
        let _memo = self.movement_query_memo();
        let (parent, reached, ring1) = self.flood_with_parents_indexed(uid, start, moves);
        let stops = self.keep_stops_indexed_slice(uid, start, &reached, &ring1);
        let parent = Arc::new(parent);
        self.keep_flood_parents(uid, Arc::clone(&parent));
        (stops, Some(parent))
    }

    /// The flood [`Self::reachable_with_parents`] runs, with its parents,
    /// returning dense tile indices directly for `keep_stops_indexed_slice`.
    fn flood_with_parents_indexed(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
    ) -> (FloodParents, Vec<(usize, Pos)>, Vec<u32>) {
        let mut parent = FloodParents::default();
        let mut reached = IndexedReach(Vec::new());
        let mut ring1 = Vec::new();
        // `flow_past_into`'s guard and scope; a locked formation floods
        // nothing, and `path_to_in` refuses it before reading any parent.
        if !self.formation_movement_locked_by_zoc(uid) {
            let unit = &self.units[&uid];
            let _memo = self.movement_query_memo();
            let map_tiles = self.map.tiles.values().as_slice();
            self.relax_movement_indexed_core::<f64, _, _, _, false>(
                uid,
                start,
                moves,
                None,
                None,
                self.neighbor_passer_indexed_for(unit, false),
                true,
                |n_idx, cur_idx| {
                    parent.insert(map_tiles[n_idx].pos, map_tiles[cur_idx].pos);
                },
                &mut reached,
                Some(&mut ring1),
            );
        }
        (parent, reached.0, ring1)
    }

    /// The flood [`Self::reachable_with_parents`] runs, with its parents, in
    /// `flow_past`'s order.
    fn flood_with_parents(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
    ) -> (FloodParents, Vec<(Pos, f64)>) {
        let mut parent = FloodParents::default();
        let mut best = Vec::new();
        // `flow_past_into`'s guard and scope; a locked formation floods
        // nothing, and `path_to_in` refuses it before reading any parent.
        if !self.formation_movement_locked_by_zoc(uid) {
            let unit = &self.units[&uid];
            let _memo = self.movement_query_memo();
            self.relax_movement_indexed_passer_into::<f64, _, _, _>(
                uid,
                start,
                moves,
                self.neighbor_passer_indexed_for(unit, false),
                |n, cur| {
                    parent.insert(n, cur);
                },
                &mut best,
            );
        }
        // `flow_past`'s order.
        best.sort_unstable_by_key_shared(|(pos, _)| *pos);
        (parent, best)
    }

    /// The kept answer [`Self::reachable`] gives for a unit at `start` with
    /// `moves` left, checked against a fresh flood under the audit.
    fn kept_stops(&self, uid: u32, start: Pos, moves: f64) -> Option<Vec<Pos>> {
        self.kept_stops_and_parents(uid, start, moves)
            .map(|(stops, _)| stops)
    }

    /// [`Self::kept_stops`], and the parents kept with them if any, the
    /// parents too checked against a fresh flood under the audit.
    fn kept_stops_and_parents(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
    ) -> Option<(Vec<Pos>, Option<Arc<FloodParents>>)> {
        let (stops, parents) = self.kept_flood_read(uid, KeptFloodKind::Stops, |entry| {
            (entry.reach.to_vec(), entry.parents.clone())
        })?;
        if Self::threat_reach_audit_enabled() {
            let best = self.flow(uid, start, moves);
            let fresh = self.stops_in(uid, start, best.into_iter().map(|(pos, _)| pos));
            assert_eq!(
                stops, fresh,
                "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept reachable tiles \
                 differ from a fresh flood on turn {}",
                self.turn
            );
            if let Some(parents) = &parents {
                let (fresh, _) = self.flood_with_parents(uid, start, moves);
                assert!(
                    **parents == fresh,
                    "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept flood parents \
                     differ from a fresh flood on turn {}",
                    self.turn
                );
            }
        }
        Some((stops, parents))
    }

    /// [`Self::reachable`]'s answer from an indexed flood `reached`, kept.
    /// Exact dependency region for a completed movement flood: every tile in
    /// `{start} ∪ reached` plus Ring 1 of `ring1_sources` (tiles that were
    /// expanded or ZOC-tested, plus `start`). Every occupancy read in
    /// `relax_movement_indexed_core` (`passable`, `enters_enemy_zoc`, `can_stop`,
    /// `adjacent_movement`, `guru_adjacent`) falls strictly inside this set,
    /// avoiding the redundant Ring-2 expansion and Ring-1 of unexpanded
    /// zero-movement fringe tiles.
    fn flood_region_ring1_and_occupants(
        &self,
        start: Pos,
        reached: &[(usize, Pos)],
        ring1_sources: &[u32],
    ) -> (Box<[u32]>, Vec<Arc<Unit>>) {
        let tiles = &self.map.tiles;
        let len = tiles.len();
        FLOOD_REGION_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_gen.len() < len {
                scratch.seen_gen.resize(len, 0);
            }
            scratch.gen = scratch.gen.wrapping_add(1);
            if scratch.gen == 0 {
                scratch.seen_gen.fill(0);
                scratch.gen = 1;
            }
            let cur_gen = scratch.gen;
            scratch.touched.clear();
            let FloodRegionScratch {
                seen_gen, touched, ..
            } = &mut *scratch;
            let start_idx = tiles.index_of(start);
            if let Some(index) = start_idx {
                seen_gen[index] = cur_gen;
                touched.push(index as u32);
            }
            for &(index, _) in reached {
                if seen_gen[index] != cur_gen {
                    seen_gen[index] = cur_gen;
                    touched.push(index as u32);
                }
            }
            let adj = self.map.cached_neighbor_indices();
            if ring1_sources.is_empty() {
                if let Some(si) = start_idx {
                    let nbrs = match adj {
                        Some(adj) => adj[si],
                        None => self.map.neighbor_indices(si),
                    };
                    for &neighbor in nbrs.as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            } else if let Some(adj) = adj {
                for &src in ring1_sources {
                    for &neighbor in adj[src as usize].as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            } else {
                for &src in ring1_sources {
                    for &neighbor in self.map.neighbor_indices(src as usize).as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            }
            if start_idx.is_none() {
                for neighbor in self.nbrs(start) {
                    if let Some(nb) = tiles.index_of(neighbor) {
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(nb as u32);
                        }
                    }
                }
            }
            let region: Box<[u32]> = touched.as_slice().into();
            let mut occupants = Vec::new();
            for &idx_u32 in touched.iter() {
                let occ = self.occ.get_index(idx_u32 as usize);
                if !occ.is_empty() {
                    for id in occ {
                        if let Some(unit) = self.units.get_shared(id) {
                            occupants.push(Arc::clone(unit));
                        }
                    }
                }
            }
            (region, occupants)
        })
    }

    fn keep_stops_indexed_slice(
        &self,
        uid: u32,
        start: Pos,
        reached: &[(usize, Pos)],
        ring1_sources: &[u32],
    ) -> Vec<Pos> {
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        let tables = movement::movement_tables(&self.rules);
        let uflags = tables.unit_flags(u.kind);
        let war_mask = self.war_mask_cached(u.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        let mut stops = Vec::with_capacity(reached.len());
        for &(index, position) in reached {
            if position != start
                && self.can_stop_indexed_with_tables(
                    u,
                    tables,
                    uflags,
                    war_mask,
                    has_gp_plots,
                    index,
                    position,
                )
            {
                stops.push(position);
            }
        }
        let (region, occupants) =
            self.flood_region_ring1_and_occupants(start, reached, ring1_sources);
        if stops.len() <= 16 {
            for i in 1..stops.len() {
                let mut j = i;
                while j > 0 && stops[j] < stops[j - 1] {
                    stops.swap(j, j - 1);
                    j -= 1;
                }
            }
        } else {
            stops.sort_unstable();
        }
        let entry = self.kept_flood_with_occupants(uid, &stops, region, occupants);
        self.keep_flood(uid, KeptFloodKind::Stops, entry);
        stops
    }

    fn stops_in(&self, uid: u32, start: Pos, tiles: impl Iterator<Item = Pos>) -> Vec<Pos> {
        let Some(u) = self.units.get(&uid) else {
            return Vec::new();
        };
        let war_mask = self.war_mask_cached(u.owner);
        let has_gp_plots = !self.great_person_plots.is_empty();
        let grid = &self.map.tiles;
        tiles
            .filter(|&p| {
                p != start
                    && match grid.index_of(p) {
                        Some(index) => {
                            self.can_stop_indexed_for(u, war_mask, has_gp_plots, index, p)
                        }
                        None => self.can_stop(uid, p),
                    }
            })
            .collect()
    }

    /// How far a unit reaches: everywhere it could stand at the end of a whole
    /// turn's movement, read as though nothing were parked in the way.
    ///
    /// Two deliberate differences from [`Game::reachable`], which answers what
    /// a unit's owner may legally do right now.
    ///
    /// It spends a *full* allowance rather than what is left. Outside its own
    /// turn a unit has no movement points at all, so the honest answer to
    /// "what can it do this instant" is almost always nothing — which is not
    /// the question anyone points at an enemy to ask. The threat a Knight
    /// poses does not switch off between its turns, and a reading that went
    /// blank for every unit except the one currently acting would be empty
    /// nearly all the time in the only mode that has no acting seat at all.
    ///
    /// And it reads through units. Whatever is standing on a tile can walk off
    /// it or die on it well before the threat expires, so for this question it
    /// is noise — while zone of control, terrain, cliffs, rivers, borders and
    /// hostile cities all stay exactly as binding as they are for a real move,
    /// because none of those move out of the way.
    ///
    /// This is a reading and never a permission. Nothing in the simulation may
    /// move a unit by it: a step onto an occupied tile is illegal and asking
    /// this does not make it legal.
    pub fn threat_reach(&self, uid: u32) -> Vec<Pos> {
        self.threat_reach_arc(uid).to_vec()
    }

    /// Shared sorted slice counterpart to [`Self::threat_reach`] so callers
    /// that only test membership avoid cloning and re-sorting the kept flood.
    pub(crate) fn threat_reach_arc(&self, uid: u32) -> Arc<[Pos]> {
        let Some(start) = self.units.get(&uid).map(|u| u.pos) else {
            return Arc::from([]);
        };
        if let Some(reach) =
            self.kept_flood_read(uid, KeptFloodKind::Threat, |entry| Arc::clone(&entry.reach))
        {
            if Self::threat_reach_audit_enabled() {
                let fresh = self.threat_reach_flood(uid, start);
                assert_eq!(
                    &*reach,
                    fresh.as_slice(),
                    "CIVVIS_THREAT_REACH_AUDIT: unit {uid}'s kept threat reach \
                     differs from a fresh flood on turn {}",
                    self.turn
                );
            }
            return reach;
        }
        let _memo = self.movement_query_memo();
        let mut buf = REACHED_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        let mut ring1 = RING1_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        buf.clear();
        ring1.clear();
        let mut reached = IndexedReach(buf);
        let max_moves = self.unit_max_moves(uid);
        self.flow_past_core_into(
            uid,
            start,
            max_moves,
            Some(max_moves),
            None,
            true,
            &mut reached,
            Some(&mut ring1),
        );
        let mut reach_vec: Vec<Pos> = Vec::with_capacity(reached.0.len());
        for &(_, pos) in &reached.0 {
            if pos != start {
                reach_vec.push(pos);
            }
        }
        if reach_vec.len() <= 16 {
            for i in 1..reach_vec.len() {
                let mut j = i;
                while j > 0 && reach_vec[j] < reach_vec[j - 1] {
                    reach_vec.swap(j, j - 1);
                    j -= 1;
                }
            }
        } else {
            reach_vec.sort_unstable();
        }
        let reach: Arc<[Pos]> = Arc::from(reach_vec);
        let (region, occupants) = self.flood_region_ring1_and_occupants(start, &reached.0, &ring1);
        let mut buf = reached.0;
        buf.clear();
        REACHED_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if buf.capacity() > slot.capacity() {
                *slot = buf;
            }
        });
        ring1.clear();
        RING1_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if ring1.capacity() > slot.capacity() {
                *slot = ring1;
            }
        });
        let entry = self.kept_flood_with_occupants_arc(uid, Arc::clone(&reach), region, occupants);
        self.keep_flood(uid, KeptFloodKind::Threat, entry);
        reach
    }

    /// Read what `read` takes from the kept flood entry of `kind` for `uid`, if
    /// the board still answers it the same; otherwise `None`, and whatever no
    /// longer holds is let go.
    fn kept_flood_read<R>(
        &self,
        uid: u32,
        kind: KeptFloodKind,
        read: impl FnOnce(&KeptThreatReach) -> R,
    ) -> Option<R> {
        // Which units a flood read is worked out from the ground around it,
        // and a trip ends far from there.
        if self.tunnels().is_some() {
            return None;
        }
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if !kept
            .stamp
            .as_ref()
            .is_some_and(|stamp| stamp.holds_for(self))
        {
            kept.stamp = None;
            kept.reaches.clear();
            kept.stops.clear();
            return None;
        }
        let units_epoch = self.units.vision_epoch();
        let floods = kept.floods(kind);
        let held = floods.get_mut(&uid).and_then(|entry| {
            let holds = entry.units_epoch == units_epoch || entry.units_hold_for(self, uid);
            holds.then(|| {
                entry.units_epoch = units_epoch;
                read(entry)
            })
        });
        if held.is_none() {
            floods.remove(&uid);
        }
        held
    }

    /// Keep `parents` beside the [`Self::reachable`] answer kept for `uid`,
    /// which must be the answer of the flood they are the parents of: one
    /// kept by this ask, or one just found holding with nothing written since.
    fn keep_flood_parents(&self, uid: u32, parents: Arc<FloodParents>) {
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if let Some(entry) = kept.floods(KeptFloodKind::Stops).get_mut(&uid) {
            entry.parents = Some(parents);
        }
    }

    /// Keep a flood just taken under the board's stamp, taking the stamp
    /// first if nothing is kept.
    fn keep_flood(&self, uid: u32, kind: KeptFloodKind, entry: Option<KeptThreatReach>) {
        if self.tunnels().is_some() {
            return; // see `kept_flood_read`
        }
        let mut kept = self.query_memo.threat_reaches.borrow_mut();
        if kept.stamp.is_none() {
            kept.stamp = Some(ThreatReachStamp::of(self));
        }
        if let Some(entry) = entry {
            kept.floods(kind).insert(uid, entry);
        }
    }

    /// The flood reads two rings around every tile it relaxed, including
    /// tiles the mover cannot stop on. Only the first ring needs a worklist.
    #[cfg(test)]
    fn flood_region(&self, start: Pos, flooded: impl Iterator<Item = Pos>) -> Box<[Pos]> {
        let tiles_slice = self.map.tiles.values().as_slice();
        let indices = self.flood_region_and_occupants(start, flooded).0;
        let mut region: Vec<Pos> = indices
            .iter()
            .map(|&idx| tiles_slice[idx as usize].pos)
            .collect();
        region.sort_unstable();
        region.into_boxed_slice()
    }

    /// The flood reads two rings around every tile it relaxed, including
    /// tiles the mover cannot stop on. Only the first ring needs a worklist.
    /// Uses generation-stamped TLS buffers to avoid per-call bitset and edge
    /// allocations, and collects region occupants in lockstep with `region`.
    #[cfg(test)]
    fn flood_region_and_occupants(
        &self,
        start: Pos,
        flooded: impl Iterator<Item = Pos>,
    ) -> (Box<[u32]>, Vec<Arc<Unit>>) {
        let tiles = &self.map.tiles;
        let len = tiles.len();
        FLOOD_REGION_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            if scratch.seen_gen.len() < len {
                scratch.seen_gen.resize(len, 0);
            }
            scratch.gen = scratch.gen.wrapping_add(1);
            if scratch.gen == 0 {
                scratch.seen_gen.fill(0);
                scratch.gen = 1;
            }
            let cur_gen = scratch.gen;
            scratch.touched.clear();
            let FloodRegionScratch {
                seen_gen, touched, ..
            } = &mut *scratch;
            let mut off_grid = Vec::new();
            for position in std::iter::once(start).chain(flooded) {
                if let Some(index) = tiles.index_of(position) {
                    if seen_gen[index] != cur_gen {
                        seen_gen[index] = cur_gen;
                        touched.push(index as u32);
                    }
                } else {
                    off_grid.push(position);
                }
            }
            let base_len = touched.len();
            let adj = self.map.cached_neighbor_indices();
            if let Some(adj) = adj {
                for i in 0..base_len {
                    let index = touched[i] as usize;
                    for &neighbor in adj[index].as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            } else {
                for i in 0..base_len {
                    let index = touched[i] as usize;
                    for &neighbor in self.map.neighbor_indices(index).as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            }
            for position in off_grid {
                // A position outside a hand-built grid can still border it.
                for neighbor in self.nbrs(position) {
                    if let Some(nb) = tiles.index_of(neighbor) {
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(nb as u32);
                        }
                    }
                }
            }
            let ring1_end = touched.len();
            if let Some(adj) = adj {
                for i in base_len..ring1_end {
                    let index = touched[i] as usize;
                    for &neighbor in adj[index].as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            } else {
                for i in base_len..ring1_end {
                    let index = touched[i] as usize;
                    for &neighbor in self.map.neighbor_indices(index).as_slice() {
                        let nb = neighbor as usize;
                        if seen_gen[nb] != cur_gen {
                            seen_gen[nb] = cur_gen;
                            touched.push(neighbor);
                        }
                    }
                }
            }
            let region: Box<[u32]> = touched.as_slice().into();
            let mut occupants = Vec::new();
            for &idx_u32 in touched.iter() {
                for id in self.occ.get_index(idx_u32 as usize) {
                    if let Some(u) = self.units.get_shared(id) {
                        occupants.push(Arc::clone(u));
                    }
                }
            }
            (region, occupants)
        })
    }

    /// Keep the answer and every unit the flood read (see `KeptThreatReach`).
    fn kept_flood_with_occupants(
        &self,
        uid: u32,
        answer: &[Pos],
        region: Box<[u32]>,
        occupants: Vec<Arc<Unit>>,
    ) -> Option<KeptThreatReach> {
        self.kept_flood_with_occupants_arc(uid, Arc::from(answer), region, occupants)
    }

    fn kept_flood_with_occupants_arc(
        &self,
        uid: u32,
        reach: Arc<[Pos]>,
        region: Box<[u32]>,
        occupants: Vec<Arc<Unit>>,
    ) -> Option<KeptThreatReach> {
        let mover = self.units.get_shared(&uid)?;
        let mut movers = vec![Arc::clone(mover)];
        if let Some(peer) = mover
            .linked_to
            .and_then(|peer| self.units.get_shared(&peer))
        {
            movers.push(Arc::clone(peer));
        }
        Some(KeptThreatReach {
            reach,
            units_epoch: self.units.vision_epoch(),
            movers,
            region,
            occupants,
            patrols: self.air_patrols(),
            parents: None,
        })
    }

    /// [`Self::threat_reach`] without what was kept: the flood itself.
    fn threat_reach_flood(&self, uid: u32, start: Pos) -> Vec<Pos> {
        let best = self.flow_past(uid, start, self.unit_max_moves(uid), true);
        best.into_iter()
            .map(|(pos, _)| pos)
            .filter(|p| *p != start)
            .collect()
    }

    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_THREAT_REACH_AUDIT` set, every kept
    /// threat reach and kept [`Self::reachable`] answer is flooded again and
    /// compared, and a difference panics naming the unit: the way to find an
    /// input [`ThreatReachStamp`] or `KeptThreatReach` does not hold.
    fn threat_reach_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_THREAT_REACH_AUDIT").is_some())
    }

    /// Every legal single step inside this turn's remaining movement, as
    /// ordered `(from, to)` pairs: a step is listed when some legal move
    /// sequence this turn arrives at `from` with enough movement left to
    /// enter `to`. The per-edge companion to [`Game::reachable`] — it shows
    /// *how* the range is entered, not only where it ends. Direction matters:
    /// stepping into enemy ZOC ends movement, so the reverse step can be
    /// absent while the forward one is offered.
    ///
    /// Every pair here is a legal `Action::Move` on its own, which is the
    /// contract a client draws from. A tile held by one of this unit's own
    /// units is therefore neither an endpoint nor an origin: the flood crosses
    /// it, and the unit is never standing on it to take a step from. The whole
    /// crossing is one `Action::MoveTo` and appears in [`Game::path_to`]
    /// instead — see [`Game::entry_at`].
    pub fn reach_steps(&self, uid: u32) -> Vec<(Pos, Pos)> {
        let (start, moves) = match self.units.get(&uid) {
            Some(u) => (u.pos, u.moves_left),
            None => return vec![],
        };
        let max_moves = self.unit_max_moves(uid);
        if self.formation_movement_locked_by_zoc(uid) {
            return vec![];
        }
        let _memo = self.query_memo();
        let best = self.flow(uid, start, moves);
        let mut steps = Vec::new();
        let tunnels = self.tunnels();
        for &(from, rem) in &best {
            if rem <= 0.0 {
                continue;
            }
            // The flood crosses tiles held by our own units and never stands
            // on one, so a step *out of* one is not a single move anybody can
            // make. Every pair advertised here is a legal `Move` on its own.
            if from != start && !self.can_stop(uid, from) {
                continue;
            }
            let Some(from_index) = self.map.tiles.index_of(from) else {
                continue;
            };
            let neighbors = self.map.neighbor_indices(from_index);
            let map_tiles = self.map.tiles.values().as_slice();
            let ways = tunnels.as_deref().map_or_else(Vec::new, |tunnels| {
                self.ways_through(tunnels, &self.units[&uid], from_index)
            });
            let next = neighbors.as_slice().iter().map(|&index| index as usize);
            for index in next.chain(ways) {
                let to = map_tiles[index].pos;
                if !self.can_enter_neighbor(uid, from, to) {
                    continue;
                }
                let cost = self.unit_step_cost(uid, from, to);
                let fresh = from == start && rem >= max_moves;
                if rem < cost && !fresh {
                    continue; // MP paid up front (Civ 6), same rule as `flow`
                }
                steps.push((from, to));
            }
        }
        steps
    }

    /// Refresh the shared routing epoch and discard derived paths when a
    /// world write has made their static assumptions stale.
    pub(super) fn refresh_routing_cache_stamp(&self) -> u64 {
        // A masked player view can replace its cloned grid with another at
        // the same epoch. Invalidate paths and fields on a branch change,
        // even when both branches opened the very same tiles for writing.
        // City locations grant passage independently of the terrain.
        let stamp = vision_key(&[
            self.map.tiles.state_id(),
            self.turn as u64,
            self.cities.location_stamp(),
        ]);
        let mut cache = self.routing.borrow_mut();
        if cache.stamp != stamp {
            cache.stamp = stamp;
            cache.zones.clear();
            cache.paths.clear();
            cache.reverse_fields.clear();
            cache.city_owner_key = None;
        }
        stamp
    }

    /// The region labeling for `class`, rebuilt lazily whenever the world
    /// stamp moves and shared by every unit of the class until then.
    pub(super) fn routing_zones(&self, class: TraversalClass) -> std::sync::Arc<Vec<u32>> {
        let stamp = self.refresh_routing_cache_stamp();
        {
            let cache = self.routing.borrow();
            if let Some((_, zones)) = cache.zones.iter().find(|(c, _)| *c == class) {
                return zones.clone();
            }
        }
        // Built outside the borrow: the flood only reads map and rules.
        let mut zones = self.kept_routing_zones(class);
        if let Some(tunnels) = self.tunnels().filter(|_| !class.sea) {
            zones = Arc::new(tunnels.join(&zones));
        }
        let mut cache = self.routing.borrow_mut();
        if cache.stamp == stamp && !cache.zones.iter().any(|(c, _)| *c == class) {
            cache.zones.push((class, zones.clone()));
        }
        zones
    }

    /// [`Self::routing_zones`] past a stamp change: the class's kept labels
    /// when nothing they were drawn from has moved, else what changed re-read,
    /// else the whole map. See [`KeptZones`].
    fn kept_routing_zones(&self, class: TraversalClass) -> std::sync::Arc<Vec<u32>> {
        let prior = self
            .routing
            .borrow()
            .kept
            .iter()
            .find(|kept| kept.class == class)
            .cloned();
        let kept = prior
            .and_then(|prior| self.refresh_kept_zones(prior))
            .unwrap_or_else(|| {
                let has_sphere = self.map.sphere().is_some();
                let cur_city_slots = self.city_by_pos.slots();
                enum BoardZonesLookup {
                    Exact(Arc<Vec<u8>>, Arc<Vec<u32>>),
                    HaveFlags(Arc<Vec<u8>>),
                    DeltaUnchanged(
                        Arc<Vec<u8>>,
                        Arc<Vec<u32>>,
                        Arc<Vec<u8>>,
                        u64,
                        Vec<BoardZoneEntry>,
                    ),
                    DeltaFlipped(Arc<Vec<u8>>, Arc<Vec<u8>>, u64, Option<Arc<Vec<u32>>>),
                    DeltaFlags(Arc<Vec<u8>>, u64),
                    Miss,
                }
                let tls_lookup = {
                    let city_slots = cur_city_slots.as_slice();
                    let tiles = self.map.tiles.values().as_slice();
                    let tile_len = tiles.len();
                    let tables = movement::movement_tables(&self.rules);
                    BOARD_ZONES_CACHE.with(|cell| {
                        let mut cache = cell.borrow_mut();
                        let mut same_board_flags: Option<Arc<Vec<u8>>> = None;
                        for pos in 0..cache.len() {
                            let b = &cache[pos];
                            if b.width != self.map.width
                                || b.height != self.map.height
                                || b.topology != self.map.topology
                                || b.has_sphere != has_sphere
                                || !b.grid.matches(&self.map.tiles)
                                || !b.matches_rules(&self.rules)
                            {
                                continue;
                            }
                            if same_board_flags.is_none() && b.tile_trav_bits.len() == tile_len {
                                same_board_flags = Some(Arc::clone(&b.tile_trav_bits));
                            }
                            if (!class.sea
                                || Arc::ptr_eq(&b.city_slots, cur_city_slots)
                                || b.city_slots.as_slice() == city_slots)
                                && b.entries.iter().any(|(c, _, _)| *c == class)
                            {
                                if pos > 0 {
                                    cache[..=pos].rotate_right(1);
                                }
                                if let Some((trav, zones)) =
                                    cache[0].entries.iter().find_map(|(c, trav, zones)| {
                                        (*c == class).then(|| (Arc::clone(trav), Arc::clone(zones)))
                                    })
                                {
                                    return BoardZonesLookup::Exact(trav, zones);
                                }
                            }
                        }
                        if let Some(flags) = same_board_flags {
                            return BoardZonesLookup::HaveFlags(flags);
                        }
                        // When a fresh decision view delta-patched a handful of
                        // tiles (or a city was founded/razed for a sea class),
                        // reconcile against the cached ancestor board via
                        // `TileGrid`'s write log instead of rescanning all 3,400
                        // tiles and relabeling every connected component.
                        let mut best_delta_flags: Option<(Arc<Vec<u8>>, u64)> = None;
                        for b in cache.iter() {
                            if b.tile_trav_bits.len() != tile_len
                                || b.width != self.map.width
                                || b.height != self.map.height
                                || b.topology != self.map.topology
                                || b.has_sphere != has_sphere
                                || !b.grid.same_shape(&self.map.tiles)
                                || !b.matches_rules(&self.rules)
                            {
                                continue;
                            }
                            let Some(writes) =
                                self.map.tiles.single_writes_since_state(b.grid.state_id())
                            else {
                                continue;
                            };
                            if writes.len() > 256 {
                                continue;
                            }
                            if best_delta_flags.is_none() {
                                best_delta_flags =
                                    Some((Arc::clone(&b.tile_trav_bits), b.grid.state_id()));
                            }
                            let Some((prev_trav, prev_zones)) =
                                b.entries.iter().find_map(|(c, trav, zones)| {
                                    (*c == class && trav.len() == tile_len).then_some((trav, zones))
                                })
                            else {
                                continue;
                            };
                            let sea_city_diff = class.sea
                                && !Arc::ptr_eq(&b.city_slots, cur_city_slots)
                                && b.city_slots.as_slice() != city_slots;
                            if sea_city_diff && b.city_slots.len().max(city_slots.len()) > tile_len
                            {
                                continue;
                            }
                            let mut any_flipped = false;
                            let mut all_valid = true;
                            for &(_, _, pos_opt) in writes {
                                let Some(idx) =
                                    pos_opt.and_then(|pos| self.map.tiles.index_of(pos))
                                else {
                                    all_valid = false;
                                    break;
                                };
                                let fresh = tables.can_traverse_indexed(
                                    class,
                                    idx,
                                    &tiles[idx],
                                    city_slots,
                                ) as u8;
                                if prev_trav[idx] != fresh {
                                    any_flipped = true;
                                    break;
                                }
                            }
                            if !all_valid {
                                continue;
                            }
                            if !any_flipped && sea_city_diff {
                                let span = b.city_slots.len().max(city_slots.len());
                                for idx in 0..span {
                                    if pos_map::CityIndex::names_a_city(b.city_slots.get(idx))
                                        != pos_map::CityIndex::names_a_city(city_slots.get(idx))
                                    {
                                        let fresh = tables.can_traverse_indexed(
                                            class,
                                            idx,
                                            &tiles[idx],
                                            city_slots,
                                        ) as u8;
                                        if prev_trav[idx] != fresh {
                                            any_flipped = true;
                                            break;
                                        }
                                    }
                                }
                            }
                            if !any_flipped {
                                let same_cities = Arc::ptr_eq(&b.city_slots, cur_city_slots)
                                    || b.city_slots.as_slice() == city_slots;
                                let inherited: Vec<BoardZoneEntry> = b
                                    .entries
                                    .iter()
                                    .filter(|(c, _, _)| *c != class && (!c.sea || same_cities))
                                    .map(|(c, t, z)| (*c, Arc::clone(t), Arc::clone(z)))
                                    .collect();
                                return BoardZonesLookup::DeltaUnchanged(
                                    Arc::clone(prev_trav),
                                    Arc::clone(prev_zones),
                                    Arc::clone(&b.tile_trav_bits),
                                    b.grid.state_id(),
                                    inherited,
                                );
                            }
                            return BoardZonesLookup::DeltaFlipped(
                                Arc::clone(prev_trav),
                                Arc::clone(&b.tile_trav_bits),
                                b.grid.state_id(),
                                sea_city_diff.then(|| Arc::clone(&b.city_slots)),
                            );
                        }
                        if let Some((prev_flags, base_state_id)) = best_delta_flags {
                            return BoardZonesLookup::DeltaFlags(prev_flags, base_state_id);
                        }
                        BoardZonesLookup::Miss
                    })
                };
                let (traversable, zones) = match tls_lookup {
                    BoardZonesLookup::Exact(trav, zones) => (trav, zones),
                    other => {
                        let city_slots = cur_city_slots.as_slice();
                        let tiles = self.map.tiles.values().as_slice();
                        let (traversable, zones, tile_trav_bits, extra_entries) = match other {
                            BoardZonesLookup::HaveFlags(flags) => {
                                let (trav, zones) = ROUTING_TRAV_SCRATCH.with(|cell| {
                                    let mut buf = cell.borrow_mut();
                                    extract_traversable_from_bits(
                                        class, &flags, city_slots, &mut buf,
                                    );
                                    self.label_routing_zones_pair(&buf)
                                });
                                (trav, zones, flags, Vec::new())
                            }
                            BoardZonesLookup::DeltaUnchanged(
                                trav,
                                zones,
                                prev_flags,
                                base_state_id,
                                inherited,
                            ) => {
                                let flags = if let Some(writes) =
                                    self.map.tiles.single_writes_since_state(base_state_id)
                                {
                                    if writes.is_empty() {
                                        Arc::clone(&prev_flags)
                                    } else {
                                        TravRuleFlags::get(&self.rules).patch_tile_bits(
                                            &prev_flags,
                                            &self.map.tiles,
                                            tiles,
                                            writes,
                                        )
                                    }
                                } else {
                                    TravRuleFlags::get(&self.rules).build_tile_bits(tiles)
                                };
                                let extra = if Arc::ptr_eq(&flags, &prev_flags) {
                                    inherited
                                } else {
                                    Vec::new()
                                };
                                (trav, zones, flags, extra)
                            }
                            BoardZonesLookup::DeltaFlipped(
                                prev_trav,
                                prev_flags,
                                base_state_id,
                                prev_cities,
                            ) => {
                                let rule_flags = TravRuleFlags::get(&self.rules);
                                let writes_opt =
                                    self.map.tiles.single_writes_since_state(base_state_id);
                                let flags = match writes_opt {
                                    Some(writes) => rule_flags.patch_tile_bits(
                                        &prev_flags,
                                        &self.map.tiles,
                                        tiles,
                                        writes,
                                    ),
                                    None => rule_flags.build_tile_bits(tiles),
                                };
                                let (trav, zones) = ROUTING_TRAV_SCRATCH.with(|cell| {
                                    let mut buf = cell.borrow_mut();
                                    let tables = movement::movement_tables(&self.rules);
                                    if let Some(writes) = writes_opt {
                                        buf.clear();
                                        buf.extend_from_slice(&prev_trav);
                                        for &(_, _, pos_opt) in writes {
                                            if let Some(idx) =
                                                pos_opt.and_then(|pos| self.map.tiles.index_of(pos))
                                            {
                                                buf[idx] = tables.can_traverse_indexed(
                                                    class,
                                                    idx,
                                                    &tiles[idx],
                                                    city_slots,
                                                )
                                                    as u8;
                                            }
                                        }
                                        if let Some(prev_city_slots) = prev_cities.as_deref() {
                                            let span = prev_city_slots
                                                .len()
                                                .max(city_slots.len())
                                                .min(tiles.len());
                                            for idx in 0..span {
                                                if pos_map::CityIndex::names_a_city(
                                                    prev_city_slots.get(idx),
                                                ) != pos_map::CityIndex::names_a_city(
                                                    city_slots.get(idx),
                                                ) {
                                                    buf[idx] = tables.can_traverse_indexed(
                                                        class,
                                                        idx,
                                                        &tiles[idx],
                                                        city_slots,
                                                    )
                                                        as u8;
                                                }
                                            }
                                        }
                                    } else {
                                        extract_traversable_from_bits(
                                            class, &flags, city_slots, &mut buf,
                                        );
                                    }
                                    self.label_routing_zones_pair(&buf)
                                });
                                (trav, zones, flags, Vec::new())
                            }
                            BoardZonesLookup::DeltaFlags(prev_flags, base_state_id) => {
                                let rule_flags = TravRuleFlags::get(&self.rules);
                                let flags =
                                    match self.map.tiles.single_writes_since_state(base_state_id) {
                                        Some(writes) => rule_flags.patch_tile_bits(
                                            &prev_flags,
                                            &self.map.tiles,
                                            tiles,
                                            writes,
                                        ),
                                        None => rule_flags.build_tile_bits(tiles),
                                    };
                                let (trav, zones) = ROUTING_TRAV_SCRATCH.with(|cell| {
                                    let mut buf = cell.borrow_mut();
                                    extract_traversable_from_bits(
                                        class, &flags, city_slots, &mut buf,
                                    );
                                    self.label_routing_zones_pair(&buf)
                                });
                                (trav, zones, flags, Vec::new())
                            }
                            BoardZonesLookup::Miss | BoardZonesLookup::Exact(_, _) => {
                                let flags = TravRuleFlags::get(&self.rules).build_tile_bits(tiles);
                                let (trav, zones) = ROUTING_TRAV_SCRATCH.with(|cell| {
                                    let mut buf = cell.borrow_mut();
                                    extract_traversable_from_bits(
                                        class, &flags, city_slots, &mut buf,
                                    );
                                    self.label_routing_zones_pair(&buf)
                                });
                                (trav, zones, flags, Vec::new())
                            }
                        };
                        BOARD_ZONES_CACHE.with(|cell| {
                            let mut cache = cell.borrow_mut();
                            let pos = cache.iter().position(|b| {
                                b.matches_rules(&self.rules)
                                    && b.grid.matches(&self.map.tiles)
                                    && b.width == self.map.width
                                    && b.height == self.map.height
                                    && b.topology == self.map.topology
                                    && b.has_sphere == has_sphere
                                    && Arc::ptr_eq(&b.city_slots, cur_city_slots)
                            });
                            let board = if let Some(idx) = pos {
                                if idx > 0 {
                                    cache[..=idx].rotate_right(1);
                                }
                                &mut cache[0]
                            } else {
                                if cache.len() >= BOARD_ZONES_CACHE_CAP {
                                    cache.pop();
                                }
                                cache.insert(
                                    0,
                                    BoardZonesCache {
                                        rules: Arc::downgrade(&self.rules),
                                        grid: self.map.tiles.weak_token(),
                                        width: self.map.width,
                                        height: self.map.height,
                                        topology: self.map.topology,
                                        has_sphere,
                                        city_slots: Arc::clone(cur_city_slots),
                                        tile_trav_bits,
                                        entries: Vec::new(),
                                    },
                                );
                                &mut cache[0]
                            };
                            if !board.entries.iter().any(|(c, _, _)| *c == class) {
                                board.entries.push((
                                    class,
                                    Arc::clone(&traversable),
                                    Arc::clone(&zones),
                                ));
                            }
                            for (ec, et, ez) in extra_entries {
                                if !board.entries.iter().any(|(c, _, _)| *c == ec) {
                                    board.entries.push((ec, et, ez));
                                }
                            }
                        });
                        (traversable, zones)
                    }
                };
                KeptZones {
                    class,
                    rules: Arc::clone(&self.rules),
                    state_id: self.map.tiles.state_id(),
                    cities: Arc::clone(self.city_by_pos.slots()),
                    traversable,
                    zones,
                }
            });
        if Self::routing_zones_audit_enabled() {
            assert_eq!(
                *kept.zones,
                self.build_routing_zones(class),
                "CIVVIS_ROUTING_ZONES_AUDIT: kept {class:?} region labels differ from a fresh \
                 flood on turn {}",
                self.turn
            );
        }
        let zones = Arc::clone(&kept.zones);
        let mut cache = self.routing.borrow_mut();
        match cache.kept.iter_mut().find(|slot| slot.class == class) {
            Some(slot) => *slot = kept,
            None => cache.kept.push(kept),
        }
        zones
    }

    /// Take the region labels `probe` drew and this game can use as they
    /// stand: a planner that forks several probes from one game (each with a
    /// unit spawned for it) otherwise draws the same labels in every probe and
    /// drops them with it.
    ///
    /// Exact by construction. A labeling is taken only when it was drawn under
    /// this game's rules and at this grid's exact state, and
    /// [`Self::kept_routing_zones`] still checks the rules, the state and the
    /// city slots before it answers from one, re-reading what moved; a
    /// labeling it cannot vouch for is drawn afresh, as it would have been.
    pub(crate) fn adopt_routing_zones_of(&self, probe: &Game) {
        let state_id = self.map.tiles.state_id();
        let drawn: Vec<KeptZones> = probe
            .routing
            .borrow()
            .kept
            .iter()
            .filter(|kept| kept.state_id == state_id && Arc::ptr_eq(&kept.rules, &self.rules))
            .cloned()
            .collect();
        let mut cache = self.routing.borrow_mut();
        for kept in drawn {
            match cache.kept.iter_mut().find(|slot| slot.class == kept.class) {
                Some(slot) => *slot = kept,
                None => cache.kept.push(kept),
            }
        }
    }

    /// `kept` brought up to the board, re-reading only the tiles written
    /// since and the tiles whose city changed. `None` when that cannot be
    /// told: another ruleset, another grid, or a write log that no longer
    /// reaches back to the kept state.
    fn refresh_kept_zones(&self, mut kept: KeptZones) -> Option<KeptZones> {
        let grid = &self.map.tiles;
        let cities = self.city_by_pos.slots();
        if !Arc::ptr_eq(&kept.rules, &self.rules) || kept.traversable.len() != grid.len() {
            return None;
        }
        let state_id = grid.state_id();
        let written = if kept.state_id != state_id {
            grid.single_writes_since_state(kept.state_id)?
        } else {
            &[]
        };
        let check_cities = kept.class.sea && !Arc::ptr_eq(&kept.cities, cities);
        let city_span = if check_cities {
            let span = kept.cities.len().max(cities.len());
            if span > grid.len() {
                return None;
            }
            span
        } else {
            0
        };
        let mut moved = false;
        if !written.is_empty() || check_cities {
            let tiles = grid.values().as_slice();
            let city_slots = cities.as_slice();
            let tables = movement::movement_tables(&self.rules);
            for &(_, _, pos_opt) in written {
                if let Some(index) = pos_opt.and_then(|pos| grid.index_of(pos)) {
                    let fresh =
                        tables.can_traverse_indexed(kept.class, index, &tiles[index], city_slots)
                            as u8;
                    if kept.traversable[index] != fresh {
                        Arc::make_mut(&mut kept.traversable)[index] = fresh;
                        moved = true;
                    }
                }
            }
            if check_cities {
                for (index, tile) in tiles.iter().enumerate().take(city_span) {
                    if pos_map::CityIndex::names_a_city(kept.cities.get(index))
                        != pos_map::CityIndex::names_a_city(cities.get(index))
                    {
                        let fresh =
                            tables.can_traverse_indexed(kept.class, index, tile, city_slots) as u8;
                        if kept.traversable[index] != fresh {
                            Arc::make_mut(&mut kept.traversable)[index] = fresh;
                            moved = true;
                        }
                    }
                }
            }
        }
        if moved {
            kept.zones = self.label_routing_zones_arc(&kept.traversable);
        }
        kept.state_id = state_id;
        kept.cities = Arc::clone(cities);
        Some(kept)
    }

    /// ⚠ DIAGNOSTIC ONLY. With `CIVVIS_ROUTING_ZONES_AUDIT` set, every region
    /// labeling [`KeptZones`] answers is flooded again from the whole map and
    /// compared, and a difference panics: the way to find an input
    /// `class_can_traverse` reads that the kept bits do not follow.
    fn routing_zones_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_ROUTING_ZONES_AUDIT").is_some())
    }

    /// Label every tile with its connected region under `class`, 0 for
    /// impassable, from the whole map: what [`KeptZones`] keeps.
    pub(super) fn build_routing_zones(&self, class: TraversalClass) -> Vec<u32> {
        self.label_routing_zones(&self.routing_traversable(class))
    }

    /// `class_can_traverse` of every tile, in map order.
    fn routing_traversable(&self, class: TraversalClass) -> Vec<u8> {
        let city_slots = self.city_by_pos.slots().as_slice();
        let tiles = self.map.tiles.values().as_slice();
        movement::movement_tables(&self.rules).fill_traversable_slice(class, tiles, city_slots)
    }

    /// Cached region labeling with exact byte-for-byte verification of both
    /// `traversable` and tile slot layout, returning both shared `traversable`
    /// and `zones` arcs so `ZONE_CACHE` hits allocate zero `Vec<u8>` buffers.
    /// A globe leaves cells empty, and equal layouts with empty cells need not
    /// hold the same tiles, so there only the very same layout will do.
    fn label_routing_zones_pair(&self, traversable: &[u8]) -> (Arc<Vec<u8>>, Arc<Vec<u32>>) {
        let len = self.map.tiles.len();
        let traversable = &traversable[..len];
        let complete = self.map.tiles.is_complete_dense();
        let slot_arc = self.map.tiles.slot_arc();
        let slot = slot_arc.as_slice();
        let key = ZoneCacheKey {
            topology: self.map.topology,
            width: self.map.width,
            height: self.map.height,
            len,
            hash: hash_traversable(traversable),
        };
        let set_idx = ((key.hash ^ (key.hash >> 32)) as usize) & (ZONE_CACHE_SETS - 1);
        if let Some(hit) = ZONE_CACHE.with(|cell| {
            let mut sets = cell.borrow_mut();
            let set = &mut sets[set_idx];
            for w in 0..ZONE_CACHE_WAYS {
                if let Some(e) = set.ways[w].as_ref() {
                    if e.key.hash == key.hash
                        && e.key == key
                        && (Arc::ptr_eq(&e.slot, slot_arc)
                            || (complete && e.slot.as_slice() == slot))
                        && e.traversable.as_slice() == traversable
                    {
                        let hit = (Arc::clone(&e.traversable), Arc::clone(&e.zones));
                        let stamp = set.tick();
                        if let Some(em) = set.ways[w].as_mut() {
                            em.last_use = stamp;
                        }
                        return Some(hit);
                    }
                }
            }
            None
        }) {
            return hit;
        }
        let zones = Arc::new(self.label_routing_zones(traversable));
        let trav_arc = Arc::new(traversable.to_vec());
        ZONE_CACHE.with(|cell| {
            let mut sets = cell.borrow_mut();
            let set = &mut sets[set_idx];
            let mut victim = 0usize;
            let mut lru_use = u32::MAX;
            for (w, s) in set.ways.iter().enumerate() {
                match s {
                    None => {
                        victim = w;
                        break;
                    }
                    Some(e) if e.last_use < lru_use => {
                        lru_use = e.last_use;
                        victim = w;
                    }
                    _ => {}
                }
            }
            let stamp = set.tick();
            set.ways[victim] = Some(CachedZoneEntry {
                key,
                traversable: Arc::clone(&trav_arc),
                slot: Arc::clone(slot_arc),
                zones: Arc::clone(&zones),
                last_use: stamp,
            });
        });
        (trav_arc, zones)
    }

    fn label_routing_zones_arc(&self, traversable: &[u8]) -> Arc<Vec<u32>> {
        self.label_routing_zones_pair(traversable).1
    }

    /// Connected regions over `traversable`: deterministic connected-component
    /// labels (0 for impassable, nonzero equal iff connected). Uses a two-pass
    /// scanline Hoshen-Kopelman union-find on dense flat cylinder/rectangle
    /// maps to avoid random reads over the 95 KB neighbor table and BFS queue
    /// traffic, falling back to map-order flood on sparse/sphere/Möbius maps.
    pub(super) fn label_routing_zones(&self, traversable: &[u8]) -> Vec<u32> {
        let len = self.map.tiles.len();
        let traversable = &traversable[..len];
        if len == 0 {
            return Vec::new();
        }
        if self.map.tiles.is_complete_dense()
            && self.map.sphere().is_none()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            && self.map.width > 0
            && self.map.height > 0
        {
            let w = self.map.width as usize;
            let h = self.map.height as usize;
            let slot = self.map.tiles.slot_slice();
            let tiles = self.map.tiles.values().as_slice();
            let p0 = tiles[slot[0] as usize].pos;
            let p_last = tiles[slot[len - 1] as usize].pos;
            if w.checked_mul(h) == Some(len)
                && slot.len() == len
                && hex::axial_to_offset(p0.0, p0.1) == (0, 0)
                && hex::axial_to_offset(p_last.0, p_last.1)
                    == (self.map.width - 1, self.map.height - 1)
            {
                return label_routing_zones_scanline(
                    traversable,
                    slot,
                    w,
                    h,
                    self.map.topology == crate::world::Topology::Cylinder,
                );
            }
        }
        self.label_routing_zones_bfs(traversable)
    }

    fn label_routing_zones_bfs(&self, traversable: &[u8]) -> Vec<u32> {
        thread_local! {
            static ZONE_QUEUE: std::cell::RefCell<Vec<u32>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        let len = self.map.tiles.len();
        let traversable = &traversable[..len];
        let mut zones = vec![0u32; len];
        let mut label = 0u32;
        let adj = self.map.cached_neighbor_indices();
        ZONE_QUEUE.with(|cell| {
            let mut queue = cell.borrow_mut();
            queue.clear();
            if queue.capacity() < len {
                queue.reserve(len);
            }
            if let Some(adj) = adj {
                for index in 0..len {
                    if zones[index] != 0 || traversable[index] == 0 {
                        continue;
                    }
                    label += 1;
                    zones[index] = label;
                    queue.clear();
                    queue.push(index as u32);
                    while let Some(cur_u32) = queue.pop() {
                        for &neighbor_index in adj[cur_u32 as usize].as_slice() {
                            let slot = neighbor_index as usize;
                            if traversable[slot] != 0 && zones[slot] == 0 {
                                zones[slot] = label;
                                queue.push(neighbor_index);
                            }
                        }
                    }
                }
            } else {
                for index in 0..len {
                    if zones[index] != 0 || traversable[index] == 0 {
                        continue;
                    }
                    label += 1;
                    zones[index] = label;
                    queue.clear();
                    queue.push(index as u32);
                    while let Some(cur_u32) = queue.pop() {
                        let neighbors = self.map.neighbor_indices(cur_u32 as usize);
                        for &neighbor_index in neighbors.as_slice() {
                            let slot = neighbor_index as usize;
                            if zones[slot] == 0 && traversable[slot] != 0 {
                                zones[slot] = label;
                                queue.push(neighbor_index);
                            }
                        }
                    }
                }
            }
        });
        zones
    }

    /// Reverse breadth-first distances to the nearest goal, shared across
    /// units with the same access. All finite distances are final. Stop at
    /// a layer boundary once the caller can answer its question: a move
    /// needs the nearest legal neighbour (including all ties), a march the
    /// distances of every stop it will compare. Only exhaustion proves
    /// that an unlabelled tile cannot reach the goals.
    fn reverse_goal_distance<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
        zones: &[u32],
        enough: impl Fn(&[i32]) -> bool,
    ) -> Option<Arc<Vec<i32>>> {
        let _memo = self.movement_query_memo();
        let unit = self.units.get(&uid)?;
        let territory_access = self.unit_territory_access(unit);
        let access_key = self.route_access_key(unit, territory_access.as_slice());
        let class = self.traversal_class(uid);
        self.refresh_routing_cache_stamp();
        let mut routing = self.routing.borrow_mut();
        let fields = &mut routing.reverse_fields;
        // Compare goal sets directly without allocating or quicksorting every
        // tile of `goals` on every cache lookup (which sorted ~3,000 neutral
        // tiles per healing probe). Both `field.goals` and `goals` hold
        // distinct positions, and BFS hop distances from distance-0 seeds are
        // invariant to seed order.
        let cached = fields.iter().position(|field| {
            field.class == class
                && field.access_key == access_key
                && field.goals.len() == goals.len()
                && field.goals.iter().all(|p| goals.contains(p))
        });
        let field = match cached {
            Some(index) => &mut fields[index],
            None => {
                let stored_goals: Vec<Pos> = goals.iter().copied().collect();
                let mut distance = vec![i32::MAX; self.map.tiles.len()];
                let mut frontier = VecDeque::new();
                for &goal in &stored_goals {
                    let Some(index) = self.map.tiles.index_of(goal) else {
                        continue;
                    };
                    if zones[index] != 0
                        && self.can_path_through_known_traversable(uid, goal, &territory_access)
                    {
                        distance[index] = 0;
                        frontier.push_back(index);
                    }
                }
                if fields.len() >= MAX_REVERSE_FLOW_FIELDS {
                    fields.remove(0);
                }
                fields.push(ReverseFlowField {
                    class,
                    access_key,
                    goals: stored_goals,
                    distance: Arc::new(distance),
                    frontier,
                });
                fields.last_mut().unwrap()
            }
        };
        if !field.frontier.is_empty() && !enough(&field.distance) {
            self.extend_reverse_flow_field(uid, &territory_access, zones, field, &enough);
        }
        Some(Arc::clone(&field.distance))
    }

    /// `march-uses-its-moves`: every tile `uid` can stop on this turn that
    /// has a route to `goals`, with the route steps from it to the nearest
    /// goal (read on the reverse field [`Game::route_step_to_any`] walks) and
    /// the movement left on arriving, nearest first, then most movement left,
    /// then position. The first value is the start tile's own step count.
    ///
    /// `None` wherever `route_step_to_any` declines before reading its field,
    /// for a unit that moves as a formation, and for one without movement.
    #[allow(clippy::type_complexity)]
    pub(crate) fn march_reach_toward_any<S: std::hash::BuildHasher>(
        &self,
        uid: u32,
        goals: &HashSet<Pos, S>,
    ) -> Option<(i32, Vec<(Pos, i32, f64)>)> {
        if goals.is_empty() {
            return None;
        }
        let unit = self.units.get(&uid)?;
        if unit.linked_to.is_some() || unit.moves_left <= 0.0 {
            return None;
        }
        let zones = self.routing_zones(self.traversal_class(uid));
        let start = unit.pos;
        let start_index = self.map.tiles.index_of(start)?;
        let start_zone = zones[start_index];
        if start_zone == 0
            || goals.contains(&start)
            || self.formation_movement_locked_by_zoc(uid)
            || !goals
                .iter()
                .any(|p| self.map.tiles.index_of(*p).map_or(0, |i| zones[i]) == start_zone)
        {
            return None;
        }
        let _memo = self.query_memo();
        let stops: Vec<_> = self
            .flow(uid, start, unit.moves_left)
            .into_iter()
            .filter(|(pos, _)| *pos != start && self.can_stop(uid, *pos))
            .filter_map(|(pos, left)| Some((pos, self.map.tiles.index_of(pos)?, left)))
            .collect();
        let distance = self.reverse_goal_distance(uid, goals, &zones, |steps| {
            steps[start_index] != i32::MAX
                && stops.iter().all(|&(_, index, _)| steps[index] != i32::MAX)
        })?;
        let start_steps = distance[start_index];
        if start_steps == i32::MAX {
            return None;
        }
        let mut reach: Vec<_> = stops
            .into_iter()
            .filter_map(|(pos, index, left)| {
                let steps = distance[index];
                (steps != i32::MAX).then_some((pos, steps, left))
            })
            .collect();
        reach.sort_by_shared(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        Some((start_steps, reach))
    }

    /// Interior edges are symmetric after traversal and border checks. A
    /// field never reads unit occupancy: each caller supplies its own legal
    /// first steps. Every node in the frontier is at the same distance.
    fn extend_reverse_flow_field(
        &self,
        uid: u32,
        territory_access: &[bool],
        zones: &[u32],
        field: &mut ReverseFlowField,
        enough: &dyn Fn(&[i32]) -> bool,
    ) {
        let map_tiles = self.map.tiles.values().as_slice();
        let unit = &self.units[&uid];
        let owner = unit.owner;
        let tunnels = self.tunnels();
        let city_slots = self.city_by_pos.slots().as_slice();
        let any_territory_denied = territory_access.iter().any(|&ok| !ok);
        let (city_bits_fit, denied_city_bits, foreign_city_bits, blocked_tile_bits) =
            self.build_route_city_masks(owner, territory_access, any_territory_denied);
        let distance = Arc::make_mut(&mut field.distance);
        let frontier = &mut field.frontier;
        let blocked_tile_slice: Option<&[u64]> = blocked_tile_bits
            .as_deref()
            .filter(|bits| bits.len() * 64 >= map_tiles.len())
            .map(Vec::as_slice);
        let adj = self.map.cached_neighbor_indices();
        while !frontier.is_empty() {
            let next_distance = distance[frontier[0]].saturating_add(1);
            // A way through the mountains leads back as it leads there.
            let ways: Vec<usize> = tunnels.as_deref().map_or_else(Vec::new, |tunnels| {
                let from = frontier.iter();
                from.flat_map(|&at| self.ways_through(tunnels, unit, at))
                    .collect()
            });
            // Finish the layer even after discovering a legal first step.
            // A tied step earlier in map order may be discovered last.
            if let Some(blocked) = blocked_tile_slice {
                for _ in 0..frontier.len() {
                    let current = frontier.pop_front().unwrap();
                    let cur_tile = &map_tiles[current];
                    let neighbors = match adj {
                        Some(table) => table[current],
                        None => self.map.neighbor_indices(current),
                    };
                    for &neighbor in neighbors.as_slice() {
                        let index = neighbor as usize;
                        if distance[index] != i32::MAX
                            || zones[index] == 0
                            || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                        {
                            continue;
                        }
                        let allowed = (blocked[index >> 6] & (1u64 << (index & 63))) == 0;
                        debug_assert!(self.class_can_traverse(field.class, &map_tiles[index]));
                        debug_assert_eq!(
                            allowed,
                            self.can_path_through_known_traversable(
                                uid,
                                map_tiles[index].pos,
                                territory_access
                            )
                        );
                        if allowed {
                            distance[index] = next_distance;
                            frontier.push_back(index);
                        }
                    }
                }
            } else {
                for _ in 0..frontier.len() {
                    let current = frontier.pop_front().unwrap();
                    let cur_tile = &map_tiles[current];
                    let neighbors = match adj {
                        Some(table) => table[current],
                        None => self.map.neighbor_indices(current),
                    };
                    for &neighbor in neighbors.as_slice() {
                        let index = neighbor as usize;
                        if distance[index] != i32::MAX
                            || zones[index] == 0
                            || self.cliff_ends_road(uid, cur_tile, &map_tiles[index])
                        {
                            continue;
                        }
                        let allowed = self.can_path_through_index_fast(
                            owner,
                            index,
                            territory_access,
                            any_territory_denied,
                            city_bits_fit,
                            &denied_city_bits,
                            &foreign_city_bits,
                            map_tiles,
                            city_slots,
                        );
                        debug_assert!(self.class_can_traverse(field.class, &map_tiles[index]));
                        debug_assert_eq!(
                            allowed,
                            self.can_path_through_known_traversable(
                                uid,
                                map_tiles[index].pos,
                                territory_access
                            )
                        );
                        if allowed {
                            distance[index] = next_distance;
                            frontier.push_back(index);
                        }
                    }
                }
            }
            for index in ways {
                let there = map_tiles[index].pos;
                if distance[index] == i32::MAX
                    && zones[index] != 0
                    && self.can_path_through_known_traversable(uid, there, territory_access)
                {
                    distance[index] = next_distance;
                    frontier.push_back(index);
                }
            }
            if enough(distance) {
                break;
            }
        }
    }

    pub(super) fn flow(&self, uid: u32, start: Pos, moves: f64) -> Vec<(Pos, f64)> {
        self.flow_past(uid, start, moves, false)
    }

    /// `flow`, optionally reading the board as if the tiles in the way were
    /// empty. See [`Game::entry_at`]: nothing the rules decide uses that,
    /// only the range a watcher is shown for somebody else's unit.
    ///
    /// ⚠ The result is every tile this movement can **occupy or cross**, not
    /// every tile it may finish on: a tile held by one of the unit's own units
    /// on the same stacking layer is walked through and never landed on. Ask
    /// [`Game::can_stop`] before offering one of these as a destination —
    /// [`Game::reachable`] is the filtered form.
    pub(super) fn flow_past_into<O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
        output: &mut O,
    ) where
        O: MovementFloodOutput<f64>,
    {
        self.flow_past_core_into(uid, start, moves, None, None, through_units, output, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn flow_past_with_max_moves_and_terms_into<O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        max_moves: f64,
        terms: &StepTerms,
        through_units: bool,
        output: &mut O,
    ) where
        O: MovementFloodOutput<f64>,
    {
        self.flow_past_core_into(
            uid,
            start,
            moves,
            Some(max_moves),
            Some(terms),
            through_units,
            output,
            None,
        );
    }

    fn flow_past_with_ring1_into<O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
        output: &mut O,
        ring1_out: &mut Vec<u32>,
    ) where
        O: MovementFloodOutput<f64>,
    {
        self.flow_past_core_into(
            uid,
            start,
            moves,
            None,
            None,
            through_units,
            output,
            Some(ring1_out),
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn flow_past_core_into<O>(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        known_max_moves: Option<f64>,
        known_terms: Option<&StepTerms>,
        through_units: bool,
        output: &mut O,
        ring1_out: Option<&mut Vec<u32>>,
    ) where
        O: MovementFloodOutput<f64>,
    {
        let unit = &self.units[&uid];
        if self.formation_movement_locked_by_zoc_for(unit) {
            return;
        }
        #[cfg(not(test))]
        if moves <= 0.0 {
            if let Some(start_index) = self.map.tiles.index_of(start) {
                if let Some(ring1) = ring1_out {
                    ring1.push(start_index as u32);
                }
                output.reserve_reached(1);
                output.push_reached_indexed(start_index, start, moves);
                return;
            }
        }
        let _memo = self.movement_query_memo();
        // `flow_past_into` never records parents and every consumer sorts or
        // unions the reached set, so Dijkstra max-remaining-movement order
        // produces identical scores while expanding each reached tile at most
        // once.
        self.relax_movement_indexed_core::<f64, _, _, _, true>(
            uid,
            start,
            moves,
            known_max_moves,
            known_terms,
            self.flow_past_neighbor_passer_indexed(unit, through_units),
            true,
            |_, _| {}, // nobody asks this flood for the walk
            output,
            ring1_out,
        );
    }

    /// The same relaxation in its plain form: for a flood asked inside a
    /// flood, and for a board with tunnels, whose trips are more neighbours.
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn relax_movement_indexed_reentrant<V, P, R, O, const MAX_FIRST: bool>(
        &self,
        unit: &Unit,
        start_index: usize,
        moves: f64,
        max_moves: f64,
        terms: &StepTerms,
        tables: &movement::MovementTables,
        zoc: &zone_of_control::ZocFloodContext<'_>,
        zoc_active: bool,
        min_non_road: f64,
        min_road: f64,
        min_road_exit: f64,
        city_slots: &[u32],
        tile_count: usize,
        map_tiles: &[Tile],
        fast_ordinary: Option<f64>,
        passable: &P,
        record_parent_index: &mut R,
        output: &mut O,
        mut ring1_out: Option<&mut Vec<u32>>,
        tunnels: Option<&Tunnels>,
    ) where
        V: FloodArrival,
        P: Fn(usize, usize, &Tile, &Tile) -> bool,
        R: FnMut(usize, usize),
        O: MovementFloodOutput<V>,
    {
        const UNSEEN: f64 = f64::NEG_INFINITY;
        let position = self.step_on_tile(unit);
        let mut guard = self.route_scratch.borrow_mut();
        let s = &mut *guard;
        if s.movement_score.len() < tile_count {
            s.movement_score.resize(tile_count, UNSEEN);
            s.movement_expanded.resize(tile_count, UNSEEN);
            s.movement_zoc.resize(tile_count, None);
        }
        if !s.movement_touched.is_empty() {
            for &slot in s.movement_touched.iter() {
                s.movement_score[slot] = UNSEEN;
                s.movement_expanded[slot] = UNSEEN;
                s.movement_zoc[slot] = None;
            }
            s.movement_touched.clear();
        }
        if MAX_FIRST {
            s.movement_heap.clear();
        } else {
            s.movement_frontier.clear();
        }
        s.movement_score[start_index] = moves;
        s.movement_touched.push(start_index);
        if moves > 0.0 {
            if MAX_FIRST {
                s.movement_heap.push((moves.to_bits(), start_index));
            } else {
                s.movement_frontier.push(start_index);
            }
        }
        let mut local_allowance = None;
        loop {
            let (cur_index, rem) = if MAX_FIRST {
                let Some((rem_bits, cur_index)) = s.movement_heap.pop() else {
                    break;
                };
                let rem = f64::from_bits(rem_bits);
                if rem < s.movement_score[cur_index] || s.movement_expanded[cur_index] >= rem {
                    continue;
                }
                (cur_index, rem)
            } else {
                let Some(cur_index) = s.movement_frontier.pop() else {
                    break;
                };
                let rem = s.movement_score[cur_index];
                if s.movement_expanded[cur_index] >= rem {
                    continue;
                }
                (cur_index, rem)
            };
            s.movement_expanded[cur_index] = rem;
            let cur_tile = &map_tiles[cur_index];
            let source = position(cur_tile);
            let source_is_water = tables.is_water(cur_tile);
            let cur_road = cur_tile.road;
            let cur_river_check = cur_tile.river_edges != [false; 6]
                && !source_is_water
                && terms.amphibious <= 0.0
                && !terms.ignores_river_movement_cost;
            let cur_is_ggb = cur_tile.wonder == Some(tables.golden_gate_bridge);
            let mut cur_embark_fac: Option<bool> = None;
            let fresh = cur_index == start_index && rem >= max_moves;
            let neighbors = self.map.neighbor_indices(cur_index);
            let ways = tunnels.map_or_else(Vec::new, |tunnels| {
                self.ways_through(tunnels, unit, cur_index)
            });
            let beside = neighbors.as_slice().iter();
            let beside = beside.map(|&index| (index as usize, false));
            let through = ways.into_iter().map(|index| (index, true));
            for (index, is_trip) in beside.chain(through) {
                let previous = s.movement_score[index];
                if previous >= rem {
                    continue;
                }
                let dest_tile = &map_tiles[index];
                let min_cost = if cur_road > 0 && dest_tile.road > 0 {
                    min_road
                } else {
                    min_non_road
                };
                if min_cost > 0.0 {
                    if (!fresh && rem < min_cost) || (O::NEEDS_MOVEMENT_LEFT && rem <= min_cost) {
                        continue;
                    }
                    if previous != UNSEEN && previous >= (rem - min_cost).max(0.0) {
                        continue;
                    }
                }
                if previous == UNSEEN && !passable(cur_index, index, cur_tile, dest_tile) {
                    continue;
                }
                let destination = position(dest_tile);
                let cost = if is_trip {
                    self.trip_price(terms, cur_tile, dest_tile)
                } else {
                    self.price_step_for_flood(
                        terms,
                        tables,
                        source,
                        cur_index,
                        cur_road,
                        cur_river_check,
                        cur_is_ggb,
                        &mut cur_embark_fac,
                        destination,
                        index,
                        city_slots,
                    )
                };
                if (rem < cost && !fresh) || (O::NEEDS_MOVEMENT_LEFT && rem <= cost) {
                    continue;
                }
                let paid = (rem - cost).max(0.0);
                if previous >= paid
                    || (previous != UNSEEN && !passable(cur_index, index, cur_tile, dest_tile))
                {
                    continue;
                }
                let dest_max = match (fast_ordinary, destination.embarked) {
                    (Some(ord_max), false) => ord_max,
                    _ => {
                        let f =
                            local_allowance.get_or_insert_with(|| self.flood_allowance_for(unit));
                        f(destination)
                    }
                };
                let preclamp_embark = source.embarked != destination.embarked
                    && terms.amphibious <= 0.0
                    && !terms.ignores_shores;
                let new_rem = if preclamp_embark {
                    (rem.min(dest_max) - cost).max(0.0)
                } else {
                    paid.min(dest_max)
                };
                if O::NEEDS_MOVEMENT_LEFT && new_rem <= 0.0 {
                    continue;
                }
                let enters_zoc = if !zoc_active || (V::ZOC_EXHAUSTS_MOVEMENT && new_rem == 0.0) {
                    false
                } else if let Some(cached) = s.movement_zoc[index] {
                    cached
                } else {
                    let value = self.enters_enemy_zoc_index_ctx(zoc, index);
                    s.movement_zoc[index] = Some(value);
                    value
                };
                let arrival = V::arrival(new_rem, enters_zoc);
                let score = arrival.remaining();
                if score > previous {
                    if previous == UNSEEN {
                        s.movement_touched.push(index);
                    }
                    s.movement_score[index] = score;
                    record_parent_index(index, cur_index);
                    let exit_min = if dest_tile.road > 0 {
                        min_road_exit
                    } else {
                        min_non_road
                    };
                    let can_expand = if O::NEEDS_MOVEMENT_LEFT {
                        score > exit_min
                    } else {
                        score >= exit_min
                    };
                    if score > 0.0 && !arrival.stopped() && can_expand {
                        if MAX_FIRST {
                            s.movement_heap.push((score.to_bits(), index));
                        } else {
                            s.movement_frontier.push(index);
                        }
                    }
                }
            }
        }
        output.reserve_reached(s.movement_touched.len());
        for &index in s.movement_touched.iter() {
            let value = if index == start_index {
                V::start(moves)
            } else {
                V::arrival(s.movement_score[index], s.movement_zoc[index] == Some(true))
            };
            if let Some(ring1) = ring1_out.as_deref_mut() {
                if index == start_index
                    || s.movement_expanded[index] != UNSEEN
                    || s.movement_zoc[index].is_some()
                {
                    ring1.push(index as u32);
                }
            }
            output.push_reached_indexed(index, map_tiles[index].pos, value);
        }
    }

    #[cold]
    #[inline(never)]
    fn flow_passer_enemy_patrol_blocks(
        &self,
        patrols: &[(usize, Pos)],
        owner: usize,
        war_mask: Option<u64>,
        pos: Pos,
    ) -> bool {
        patrols.iter().any(|&(patrol_owner, at)| {
            at == pos
                && patrol_owner != owner
                && match war_mask {
                    Some(mask) => (mask & (1u64 << patrol_owner)) != 0,
                    None => self.is_at_war(owner, patrol_owner),
                }
        })
    }

    #[cold]
    #[inline(never)]
    fn flow_passer_enemy_occ_blocks_slow(
        &self,
        tables: &movement::MovementTables,
        owner: usize,
        unit_is_religious: bool,
        can_capture_here: bool,
        occ: &[u32],
    ) -> bool {
        const PF_U_AIR: u8 = 1;
        const PF_U_RELIGIOUS: u8 = 4;
        const PF_U_MILITARY: u8 = 8;
        for oid in occ {
            let o = &self.units[oid];
            if o.owner == owner || !self.is_at_war(owner, o.owner) {
                continue;
            }
            let oflags = tables.unit_flags(o.kind);
            if (oflags & PF_U_AIR) != 0 || unit_is_religious != ((oflags & PF_U_RELIGIOUS) != 0) {
                continue;
            }
            if (oflags & PF_U_MILITARY) != 0 || !can_capture_here {
                return true;
            }
        }
        false
    }

    /// Movement-flood neighbor passer identical to `neighbor_passer_indexed_for`
    /// except `closed_borders` probes resolve in O(1) against a `HostMirror`-
    /// pinned `Arc<Vec<u64>>` tile bitset instead of walking `BTreeSet<Pos>`
    /// on every unowned tile in `player_decision_view`.
    fn flow_past_neighbor_passer_indexed<'a>(
        &'a self,
        u: &'a Unit,
        through_units: bool,
    ) -> impl Fn(usize, usize, &Tile, &Tile) -> bool + 'a {
        const PF_U_AIR: u8 = 1;
        const PF_U_RELIGIOUS: u8 = 4;
        const PF_U_MILITARY: u8 = 8;
        let tables = movement::movement_tables(&self.rules);
        let trav_flags = TravRuleFlags::get(&self.rules);
        let traversal = self.unit_traversal_for(u, tables);
        let (trav_base_bit, trav_city_bit) = match traversal {
            Some(class) if !class.sea => (
                1u8 << ((u8::from(class.embark) << 1) | u8::from(class.ocean)),
                0u8,
            ),
            Some(class) => (1u8 << (4 | u8::from(class.ocean)), 1u8 << 6),
            None => (0u8, 0u8),
        };
        let patrols = {
            let roster = self.units.patrol_epoch();
            let stable = self.query_memo.air_patrols_stable.borrow();
            if let Some((_, p)) = stable.as_ref().filter(|(epoch, _)| *epoch == roster) {
                (!p.is_empty()).then(|| Arc::clone(p))
            } else {
                drop(stable);
                let p = self.air_patrols();
                (!p.is_empty()).then_some(p)
            }
        };
        let war_mask = if through_units && patrols.is_none() {
            None
        } else {
            self.war_mask_cached(u.owner)
        };
        let has_enemy_patrols = patrols.as_ref().is_some_and(|patrols| {
            patrols.iter().any(|&(owner, _)| {
                owner != u.owner
                    && match war_mask {
                        Some(mask) => (mask & (1u64 << owner)) != 0,
                        None => self.is_at_war(u.owner, owner),
                    }
            })
        });
        let enemy_patrols = if has_enemy_patrols { patrols } else { None };
        let access_class = self.unit_territory_access_class(u);
        let has_cities = !self.cities.is_empty();
        let players_fit_u64 = self.players.len() <= 64;
        let has_foreign_cities = if !has_cities {
            false
        } else {
            let owners = self.cities.owners_mask();
            if u.owner < 63 {
                (owners & !(1u64 << u.owner)) != 0
            } else {
                owners != 0
            }
        };
        let pack_denied = |slice: &[bool]| -> u64 {
            let mut denied = 0u64;
            for (owner, &ok) in slice.iter().enumerate() {
                if !ok {
                    denied |= 1u64 << owner;
                }
            }
            denied
        };
        let (denied_mask, territory_access_fallback) = if !has_foreign_cities {
            (0u64, None)
        } else if players_fit_u64 {
            let denied = if access_class == 1 {
                0u64
            } else {
                let key = (u.owner, access_class);
                let cached = self
                    .query_memo
                    .unit_territory_access
                    .borrow()
                    .as_ref()
                    .and_then(|memo| memo.get(&key))
                    .map(|access| pack_denied(access.as_slice()));
                cached.unwrap_or_else(|| {
                    let access = self.unit_territory_access(u);
                    pack_denied(access.as_slice())
                })
            };
            (denied, None)
        } else {
            (0u64, Some(self.unit_territory_access(u).as_ref().clone()))
        };
        let any_territory_denied = denied_mask != 0
            || territory_access_fallback
                .as_ref()
                .is_some_and(|access| access.iter().any(|&ok| !ok));
        let closed_bounds = if access_class == 0 && self.closed_borders_bind(u.owner) {
            self.closed_borders
                .first()
                .copied()
                .zip(self.closed_borders.last().copied())
        } else {
            None
        };
        let check_territory = any_territory_denied || closed_bounds.is_some();
        let city_slots = self.city_by_pos.slots().as_slice();
        let city_owners = if has_foreign_cities {
            self.cities.dense_owners()
        } else {
            None
        };
        let has_great_person_plots = !through_units && !self.great_person_plots.is_empty();
        let uflags = if through_units {
            0
        } else {
            tables.unit_flags(u.kind)
        };
        let unit_is_religious = (uflags & PF_U_RELIGIOUS) != 0;
        let uid = u.id;
        move |_from_index, to_index, from_tile, to_tile| {
            if trav_base_bit == 0 {
                return false;
            }
            let tmask = trav_flags.tile_mask(to_tile);
            let trav_ok = (tmask & trav_base_bit) != 0
                || (trav_city_bit != 0
                    && (tmask & trav_city_bit) != 0
                    && pos_map::CityIndex::names_a_city(city_slots.get(to_index)));
            #[cfg(debug_assertions)]
            debug_assert_eq!(
                trav_ok,
                tables.can_traverse_indexed(
                    traversal.expect("non-zero trav_base_bit implies traversal"),
                    to_index,
                    to_tile,
                    city_slots,
                )
            );
            if !trav_ok {
                return false;
            }
            let pos = to_tile.pos;
            if let Some(patrols) = enemy_patrols.as_deref() {
                if self.flow_passer_enemy_patrol_blocks(patrols, u.owner, war_mask, pos) {
                    return false;
                }
            }
            if from_tile.cliff_edges != [false; 6]
                && to_tile.cliff_edges != [false; 6]
                && !self.unit_can_cross_cliff_between(uid, from_tile, to_tile)
            {
                return false;
            }
            let owner_of = |cid: u32| -> Option<usize> {
                match city_owners.as_deref() {
                    Some(table) => table
                        .get(cid as usize)
                        .copied()
                        .filter(|&o| o != u16::MAX)
                        .map(usize::from),
                    None => self.cities.get(&cid).map(|c| c.owner),
                }
            };
            let mut resolved_tile_owner: Option<Option<usize>> = None;
            if check_territory {
                let to_owner = to_tile.owner_city.and_then(owner_of);
                resolved_tile_owner = Some(to_owner);
                match to_owner {
                    Some(owner) => {
                        if let Some(access) = territory_access_fallback.as_ref() {
                            if !access[owner] {
                                return false;
                            }
                        } else if (denied_mask & (1u64 << owner)) != 0 {
                            return false;
                        }
                    }
                    None => {
                        if let Some((min_pos, max_pos)) = closed_bounds {
                            if pos >= min_pos
                                && pos <= max_pos
                                && self.closed_borders.contains(&pos)
                            {
                                return false;
                            }
                        }
                    }
                }
            }
            if has_foreign_cities {
                let city_slot = city_slots.get(to_index);
                if pos_map::CityIndex::names_a_city(city_slot)
                    && owner_of(*city_slot.unwrap()).is_some_and(|owner| owner != u.owner)
                {
                    return false;
                }
                if let Some(district) = to_tile.district {
                    if !to_tile.pillaged && trav_flags.district_is_defensible(district) {
                        let dist_owner = match resolved_tile_owner {
                            Some(owner) => owner,
                            None => to_tile.owner_city.and_then(owner_of),
                        };
                        if dist_owner.is_some_and(|owner| owner != u.owner)
                            && self.defending_district_at(pos).is_some()
                        {
                            return false;
                        }
                    }
                }
            }
            if through_units {
                return true;
            }
            if has_great_person_plots
                && !unit_is_religious
                && self
                    .great_person_plots
                    .get(&pos)
                    .is_some_and(|&gp_owner| gp_owner != u.owner)
            {
                return false;
            }
            if let Some(mask) = war_mask {
                if mask != 0 {
                    let occ = self.occ.get_index(to_index);
                    if !occ.is_empty() {
                        let can_capture_here = self.takes_civilians_on(tables, u, uflags, to_tile);
                        for oid in occ {
                            let o = &self.units[oid];
                            if (mask & (1u64 << o.owner)) == 0 {
                                continue;
                            }
                            let oflags = tables.unit_flags(o.kind);
                            if (oflags & PF_U_AIR) != 0
                                || unit_is_religious != ((oflags & PF_U_RELIGIOUS) != 0)
                            {
                                continue;
                            }
                            if (oflags & PF_U_MILITARY) != 0 || !can_capture_here {
                                return false;
                            }
                        }
                    }
                }
            } else {
                let occ = self.occ.get_index(to_index);
                if !occ.is_empty()
                    && self.flow_passer_enemy_occ_blocks_slow(
                        tables,
                        u.owner,
                        unit_is_religious,
                        self.takes_civilians_on(tables, u, uflags, to_tile),
                        occ,
                    )
                {
                    return false;
                }
            }
            true
        }
    }

    pub(super) fn flow_past(
        &self,
        uid: u32,
        start: Pos,
        moves: f64,
        through_units: bool,
    ) -> Vec<(Pos, f64)> {
        // Every caller walks the flood in map order and none asks it for one
        // tile, so it is a list sorted by position: the same pairs in the same
        // order the ordered map it used to be iterated, without a tree node
        // allocated for every tile reached. The flood reaches each tile once.
        let mut best = Vec::new();
        self.flow_past_into(uid, start, moves, through_units, &mut best);
        if best.len() <= 16 {
            for i in 1..best.len() {
                let mut j = i;
                while j > 0 && best[j].0 < best[j - 1].0 {
                    best.swap(j, j - 1);
                    j -= 1;
                }
            }
        } else {
            best.sort_unstable_by_key_shared(|(pos, _)| *pos);
        }
        best
    }
}

/// Only strike forecasts can discard exhausted arrivals. Their caller uses
/// the union of all targets, so an arrival discovered later with movement
/// left can be appended in that later position. An approach stopped by a
/// zone of control still keeps its remaining movement for a blow.
struct StrikeStands<'a> {
    game: &'a Game,
    unit: &'a Unit,
    tables: &'a movement::MovementTables,
    uflags: u8,
    war_mask: Option<u64>,
    has_gp_plots: bool,
    start: Pos,
    stands: &'a mut Vec<(Pos, f64)>,
}

impl MovementFloodOutput<(f64, bool)> for StrikeStands<'_> {
    const NEEDS_MOVEMENT_LEFT: bool = true;

    fn reserve_reached(&mut self, count: usize) {
        self.stands.reserve(count.saturating_sub(1));
    }

    fn push_reached(&mut self, pos: Pos, (kept, _): (f64, bool)) {
        if pos != self.start && kept > 0.0 && self.game.can_stop(self.unit.id, pos) {
            self.stands.push((pos, kept));
        }
    }

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, (kept, _): (f64, bool)) {
        if pos != self.start
            && kept > 0.0
            && self.game.can_stop_indexed_with_tables(
                self.unit,
                self.tables,
                self.uflags,
                self.war_mask,
                self.has_gp_plots,
                index,
                pos,
            )
        {
            self.stands.push((pos, kept));
        }
    }
}

#[cfg(test)]
struct ApproachWithFloodSink<'a> {
    game: &'a Game,
    unit: &'a Unit,
    tables: &'a movement::MovementTables,
    uflags: u8,
    war_mask: Option<u64>,
    has_gp_plots: bool,
    start: Pos,
    stops: Vec<(Pos, f64)>,
    relaxed: Vec<Pos>,
}

#[cfg(test)]
impl MovementFloodOutput<(f64, bool)> for ApproachWithFloodSink<'_> {
    fn reserve_reached(&mut self, count: usize) {
        self.relaxed.reserve(count + 1);
        self.stops.reserve(count.saturating_sub(1));
    }

    fn push_reached(&mut self, pos: Pos, (kept, _): (f64, bool)) {
        self.relaxed.push(pos);
        if pos != self.start && self.game.can_stop(self.unit.id, pos) {
            self.stops.push((pos, kept));
        }
    }

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, (kept, _): (f64, bool)) {
        self.relaxed.push(pos);
        if pos != self.start
            && self.game.can_stop_indexed_with_tables(
                self.unit,
                self.tables,
                self.uflags,
                self.war_mask,
                self.has_gp_plots,
                index,
                pos,
            )
        {
            self.stops.push((pos, kept));
        }
    }
}

struct ApproachStopsSink<'a> {
    game: &'a Game,
    unit: &'a Unit,
    tables: &'a movement::MovementTables,
    uflags: u8,
    war_mask: Option<u64>,
    has_gp_plots: bool,
    start: Pos,
    stops: Vec<(Pos, f64)>,
}

impl MovementFloodOutput<(f64, bool)> for ApproachStopsSink<'_> {
    fn reserve_reached(&mut self, count: usize) {
        self.stops.reserve(count.saturating_sub(1));
    }

    fn push_reached(&mut self, pos: Pos, (kept, _): (f64, bool)) {
        if pos != self.start && self.game.can_stop(self.unit.id, pos) {
            self.stops.push((pos, kept));
        }
    }

    #[inline]
    fn push_reached_indexed(&mut self, index: usize, pos: Pos, (kept, _): (f64, bool)) {
        if pos != self.start
            && self.game.can_stop_indexed_with_tables(
                self.unit,
                self.tables,
                self.uflags,
                self.war_mask,
                self.has_gp_plots,
                index,
                pos,
            )
        {
            self.stops.push((pos, kept));
        }
    }
}

#[inline(always)]
fn uf_find(parent: &mut [u32], mut x: u32) -> u32 {
    loop {
        let p = parent[x as usize];
        if p == x {
            return x;
        }
        let gp = parent[p as usize];
        parent[x as usize] = gp;
        x = gp;
    }
}

#[inline(always)]
fn uf_union(parent: &mut [u32], a: u32, b: u32) -> u32 {
    let ra = uf_find(parent, a);
    let rb = uf_find(parent, b);
    if ra == rb {
        ra
    } else if ra < rb {
        parent[rb as usize] = ra;
        ra
    } else {
        parent[ra as usize] = rb;
        rb
    }
}

#[inline(always)]
fn merge_prev(parent: &mut [u32], cur_root: u32, prev_parent: u32) -> u32 {
    if prev_parent == u32::MAX || prev_parent == cur_root {
        cur_root
    } else if cur_root == u32::MAX {
        uf_find(parent, prev_parent)
    } else {
        uf_union(parent, cur_root, prev_parent)
    }
}

fn label_routing_zones_scanline(
    traversable: &[u8],
    slot: &[u32],
    w: usize,
    h: usize,
    wraps: bool,
) -> Vec<u32> {
    thread_local! {
        static ZONE_PARENT: std::cell::RefCell<Vec<u32>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }
    let len = w * h;
    let mut zones = vec![0u32; len];
    ZONE_PARENT.with(|cell| {
        let mut parent = cell.borrow_mut();
        if parent.len() < len {
            parent.resize(len, u32::MAX);
        }
        let parent = &mut parent[..len];

        let mut cur_root = u32::MAX;
        for col in 0..w {
            if traversable[slot[col] as usize] == 0 {
                parent[col] = u32::MAX;
                cur_root = u32::MAX;
            } else {
                if cur_root == u32::MAX {
                    cur_root = col as u32;
                }
                parent[col] = cur_root;
            }
        }
        if wraps && w > 1 && cur_root != u32::MAX && parent[0] != u32::MAX {
            uf_union(parent, cur_root, parent[0]);
        }

        for row in 1..h {
            let row_start = row * w;
            let prev_start = row_start - w;
            let mut cur_root = u32::MAX;
            let mut prev_p_ne = u32::MAX;
            if (row & 1) == 0 {
                if traversable[slot[row_start] as usize] == 0 {
                    parent[row_start] = u32::MAX;
                } else {
                    let p_nw = if wraps {
                        parent[prev_start + w - 1]
                    } else {
                        u32::MAX
                    };
                    let p_ne = parent[prev_start];
                    let mut r = merge_prev(parent, u32::MAX, p_nw);
                    if p_ne != p_nw {
                        r = merge_prev(parent, r, p_ne);
                    }
                    if r == u32::MAX {
                        r = row_start as u32;
                    }
                    parent[row_start] = r;
                    cur_root = r;
                    prev_p_ne = p_ne;
                }
                for col in 1..w {
                    let c = row_start + col;
                    if traversable[slot[c] as usize] == 0 {
                        parent[c] = u32::MAX;
                        cur_root = u32::MAX;
                    } else if cur_root != u32::MAX {
                        // `(col - 1, row)` already merged `parent[prev_start + col - 1]`
                        // (`p_nw` here) into `cur_root`; only `p_ne` is new.
                        let p_ne = parent[prev_start + col];
                        if p_ne != u32::MAX && p_ne != cur_root && p_ne != prev_p_ne {
                            cur_root = uf_union(parent, cur_root, p_ne);
                        }
                        prev_p_ne = p_ne;
                        parent[c] = cur_root;
                    } else {
                        let p_nw = parent[prev_start + col - 1];
                        let p_ne = parent[prev_start + col];
                        let mut r = merge_prev(parent, u32::MAX, p_nw);
                        if p_ne != p_nw {
                            r = merge_prev(parent, r, p_ne);
                        }
                        if r == u32::MAX {
                            r = c as u32;
                        }
                        cur_root = r;
                        prev_p_ne = p_ne;
                        parent[c] = r;
                    }
                }
            } else {
                for col in 0..w - 1 {
                    let c = row_start + col;
                    if traversable[slot[c] as usize] == 0 {
                        parent[c] = u32::MAX;
                        cur_root = u32::MAX;
                    } else if cur_root != u32::MAX {
                        let p_ne = parent[prev_start + col + 1];
                        if p_ne != u32::MAX && p_ne != cur_root && p_ne != prev_p_ne {
                            cur_root = uf_union(parent, cur_root, p_ne);
                        }
                        prev_p_ne = p_ne;
                        parent[c] = cur_root;
                    } else {
                        let p_nw = parent[prev_start + col];
                        let p_ne = parent[prev_start + col + 1];
                        let mut r = merge_prev(parent, u32::MAX, p_nw);
                        if p_ne != p_nw {
                            r = merge_prev(parent, r, p_ne);
                        }
                        if r == u32::MAX {
                            r = c as u32;
                        }
                        cur_root = r;
                        prev_p_ne = p_ne;
                        parent[c] = r;
                    }
                }
                let c = row_start + w - 1;
                if traversable[slot[c] as usize] == 0 {
                    parent[c] = u32::MAX;
                    cur_root = u32::MAX;
                } else if cur_root != u32::MAX {
                    let p_ne = if wraps { parent[prev_start] } else { u32::MAX };
                    if p_ne != u32::MAX && p_ne != cur_root && p_ne != prev_p_ne {
                        cur_root = uf_union(parent, cur_root, p_ne);
                    }
                    parent[c] = cur_root;
                } else {
                    let p_nw = parent[prev_start + w - 1];
                    let p_ne = if wraps { parent[prev_start] } else { u32::MAX };
                    let mut r = merge_prev(parent, u32::MAX, p_nw);
                    if p_ne != p_nw {
                        r = merge_prev(parent, r, p_ne);
                    }
                    if r == u32::MAX {
                        r = c as u32;
                    }
                    cur_root = r;
                    parent[c] = r;
                }
            }
            if wraps && w > 1 && cur_root != u32::MAX && parent[row_start] != u32::MAX {
                uf_union(parent, cur_root, parent[row_start]);
            }
        }

        for c in 0..len {
            let p = parent[c];
            if p != u32::MAX {
                let root = parent[p as usize];
                parent[c] = root;
                zones[slot[c] as usize] = root + 1;
            }
        }
    });
    zones
}

#[cfg(test)]
mod arrival_budget_tests;

#[cfg(test)]
mod cliff_road_tests;

#[cfg(test)]
mod turns_wasted_probe;

#[cfg(test)]
mod kept_zones_tests;

#[cfg(test)]
mod reverse_field_tests;

#[cfg(test)]
mod tile_mask_tests;

#[cfg(test)]
mod threat_reach_tests;

#[cfg(test)]
mod scanline_zones_tests {
    use super::*;
    use crate::world::{Topology, WorldMap};

    #[test]
    fn scanline_zones_match_bfs_components_across_topologies_and_dimensions() {
        let mut g = Game::new_full(2, 10, 8, 1, 40, 0, false);
        for topology in [Topology::Cylinder, Topology::Rectangle] {
            for (w, h) in [(1, 1), (1, 5), (2, 4), (7, 6), (8, 7), (13, 9)] {
                g.map = match topology {
                    Topology::Cylinder => WorldMap::new(w, h),
                    Topology::Rectangle => WorldMap::arena(w, h),
                    _ => unreachable!(),
                };
                let n = g.map.tiles.len();
                let mut seed = ((w as u64) << 16)
                    ^ ((h as u64) << 8)
                    ^ (u64::from(matches!(topology, Topology::Cylinder)) + 1);
                for trial in 0..6 {
                    let mut trav = vec![0u8; n];
                    for t in &mut trav {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        let threshold = match trial {
                            0 => 0u64,
                            1 => u64::MAX,
                            2 => u64::MAX / 3,
                            3 => u64::MAX / 2,
                            4 => (u64::MAX / 3) * 2,
                            _ => u64::MAX / 4,
                        };
                        *t = u8::from(seed >= threshold);
                    }
                    let fast = g.label_routing_zones(&trav);
                    let bfs = g.label_routing_zones_bfs(&trav);
                    assert_eq!(fast.len(), bfs.len());
                    for i in 0..n {
                        assert_eq!(
                            fast[i] == 0,
                            bfs[i] == 0,
                            "zero mismatch at {i} for {topology:?} {w}x{h}"
                        );
                        for j in (i + 1)..n {
                            assert_eq!(
                                fast[i] == fast[j],
                                bfs[i] == bfs[j],
                                "component mismatch ({i},{j}) for {topology:?} {w}x{h} trial {trial}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// A globe leaves cells of its grid empty, which once shut it out of this
    /// cache altogether.
    #[test]
    fn a_globe_reuses_its_routing_zones() {
        let mut g = Game::new_full(2, 20, 14, 91_611, 40, 0, false);
        g.map = WorldMap::globe(6);
        let mut open = vec![1u8; g.map.tiles.len()];
        open[5] = 0;
        let (_, first) = g.label_routing_zones_pair(&open);
        assert!(Arc::ptr_eq(&first, &g.label_routing_zones_pair(&open).1));
        // The same layout numbers belong to another globe's own tiles.
        g.map = WorldMap::globe(6);
        assert!(!Arc::ptr_eq(&first, &g.label_routing_zones_pair(&open).1));
    }
}
