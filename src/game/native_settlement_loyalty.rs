//! A native settler-lens reading replaces nearby-city pressure in a forecast,
//! while the engine still prices governors, amenities and other local effects.

use super::loyalty::{citizen_pressure_at, PressureSide};
use super::player_view::{
    TerrainFlagsTable, VIEW_T_PASSABLE as LENS_T_PASSABLE, VIEW_T_UNKNOWN as LENS_T_UNKNOWN,
    VIEW_T_WATER as LENS_T_WATER,
};
use super::{City, Game};
use crate::shared_sort::SharedSort;
use crate::Pos;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

const HEX_DIST_9: [[u8; 19]; 19] = {
    let mut table = [[0u8; 19]; 19];
    let mut dr: i32 = -9;
    while dr <= 9 {
        let mut dq: i32 = -9;
        while dq <= 9 {
            let d = (dq.abs() + dr.abs() + (dq + dr).abs()) >> 1;
            table[(dr + 9) as usize][(dq + 9) as usize] = d as u8;
            dq += 1;
        }
        dr += 1;
    }
    table
};

#[derive(Default)]
struct LensScratch {
    gen: u16,
    eligible_gen: Vec<u16>,
    eligible_order: Vec<(u32, Pos)>,
    row_min_col: Vec<i32>,
    row_max_col: Vec<i32>,
    felt_domestic: Vec<f64>,
    felt_foreign: Vec<f64>,
}

type CachedLoyaltyIndexSlot = Option<(crate::world::TileGridWeak, Arc<SettlementLoyaltyIndex>)>;

struct CachedBoardSettlerLens {
    rules_ptr: usize,
    rules_weak: Weak<crate::rules::Rules>,
    pid: usize,
    stamp: u64,
    state_id: u64,
    explored: crate::explored_set::ExploredSet,
    reading: Arc<NativeSettlementPressure>,
}

const SETTLER_LENS_TLS_CAP: usize = 24;

thread_local! {
    static LENS_SCRATCH: RefCell<LensScratch> = RefCell::new(LensScratch::default());
    static LOYALTY_INDEX_CACHE: RefCell<[CachedLoyaltyIndexSlot; 2]> =
        const { RefCell::new([None, None]) };
    static SETTLER_LENS_TLS: RefCell<Vec<CachedBoardSettlerLens>> = const { RefCell::new(Vec::new()) };
}

/// Threshold below which linear scan over `NativeSettlementPressure::plots`
/// beats building a full-map lookup index.
const INDEX_MIN_PLOTS: usize = 9;

/// Flat tile-indexed lookup table mapping `TileGrid::index_of(pos)` to the
/// first matching index in [`NativeSettlementPressure::plots`] (`u32::MAX`
/// when absent). Stores indices rather than values so even an in-place value
/// edit on `plots` reads the fresh pressure.
pub(super) struct SettlementLoyaltyIndex {
    owner: Weak<NativeSettlementPressure>,
    plots_len: usize,
    slots: Vec<u32>,
    off_grid: crate::fast_map::FastMap<Pos, u32>,
}

impl SettlementLoyaltyIndex {
    fn matches(&self, reading: &Arc<NativeSettlementPressure>, tile_count: usize) -> bool {
        self.owner.strong_count() > 0
            && std::ptr::eq(self.owner.as_ptr(), Arc::as_ptr(reading))
            && self.plots_len == reading.plots.len()
            && self.slots.len() == tile_count
    }

    fn build(game: &Game, reading: &Arc<NativeSettlementPressure>) -> Self {
        let mut slots = vec![u32::MAX; game.map.tiles.len()];
        let mut off_grid = crate::fast_map::FastMap::default();
        for (idx, &(site, _)) in reading.plots.iter().enumerate() {
            let idx_u32 = idx as u32;
            match game.map.tiles.index_of(site) {
                Some(tile_idx) => {
                    if slots[tile_idx] == u32::MAX {
                        slots[tile_idx] = idx_u32;
                    }
                }
                None => {
                    off_grid.entry(site).or_insert(idx_u32);
                }
            }
        }
        Self {
            owner: Arc::downgrade(reading),
            plots_len: reading.plots.len(),
            slots,
            off_grid,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NativeSettlementPressure {
    pub player: usize,
    pub turn: u32,
    pub plots: Vec<(Pos, f64)>,
}

impl Game {
    /// A current reading for this player's revealed plot; absence is unknown.
    pub(crate) fn native_settlement_pressure(&self, player: usize, position: Pos) -> Option<f64> {
        let reading = self
            .observed_settlement_loyalty
            .as_ref()
            .filter(|reading| reading.player == player && reading.turn == self.turn)?;
        let raw = if reading.plots.len() < INDEX_MIN_PLOTS {
            reading
                .plots
                .iter()
                .find(|(site, _)| *site == position)
                .map(|(_, pressure)| *pressure)
        } else {
            self.lookup_native_settlement_pressure(reading, position)
        };
        raw.filter(|pressure| pressure.is_finite() && (-20.0..=20.0).contains(pressure))
    }

    fn lookup_native_settlement_pressure(
        &self,
        reading: &Arc<NativeSettlementPressure>,
        position: Pos,
    ) -> Option<f64> {
        let tile_count = self.map.tiles.len();
        let mut cached = self.query_memo.settlement_loyalty_index.borrow_mut();
        if !cached
            .as_ref()
            .is_some_and(|index| index.matches(reading, tile_count))
        {
            let grid_weak = self.map.tiles.weak_token();
            let from_tls = LOYALTY_INDEX_CACHE.with(|cell| {
                let Ok(mut slots) = cell.try_borrow_mut() else {
                    return None;
                };
                if let Some((w, idx)) = slots[0].as_ref() {
                    if *w == grid_weak && idx.matches(reading, tile_count) {
                        return Some(Arc::clone(idx));
                    }
                }
                if let Some((w, idx)) = slots[1].as_ref() {
                    if *w == grid_weak && idx.matches(reading, tile_count) {
                        slots.swap(0, 1);
                        return Some(Arc::clone(&slots[0].as_ref().unwrap().1));
                    }
                }
                let built = Arc::new(SettlementLoyaltyIndex::build(self, reading));
                slots[1] = slots[0].take();
                slots[0] = Some((grid_weak, Arc::clone(&built)));
                Some(built)
            });
            *cached = Some(
                from_tls.unwrap_or_else(|| Arc::new(SettlementLoyaltyIndex::build(self, reading))),
            );
        }
        let index = cached.as_ref().unwrap();
        let plot_idx = match self.map.tiles.index_of(position) {
            Some(tile_idx) => index.slots[tile_idx],
            None => index.off_grid.get(&position).copied().unwrap_or(u32::MAX),
        };
        if plot_idx == u32::MAX {
            return None;
        }
        let (site, pressure) = reading.plots.get(plot_idx as usize).copied()?;
        if site == position {
            Some(pressure)
        } else {
            reading
                .plots
                .iter()
                .find(|(s, _)| *s == position)
                .map(|(_, p)| *p)
        }
    }

    /// The board's own settler lens for `pid`: for each revealed land plot,
    /// the nearby-city Loyalty a city of one Citizen founded there would
    /// feel, from every city on the board, seen or not, by the rule
    /// [`Game::citizen_pressures`] applies. It is the value the live bridge
    /// reads from Civilization VI's `Map.GetContinentPlotsLoyalty()` while
    /// its seat holds a Settler, and the simulated seat reads it the same way
    /// (`ai::player::take_turn`).
    ///
    /// Without it a simulated seat forecast a site from the rival cities it
    /// had seen, at the size they were when seen. In 29 Deity-proxy replays
    /// (2026-12-13) 12 of 62 of our foundings read Loyalty-positive on the
    /// view and negative on the board; 5 of the 6 revolting cities whose
    /// founding was logged were among them (view +5.7 to +17 a turn, board
    /// -1.7 to -23), the view holding one or two of the six to eight rival
    /// cities within nine tiles.
    ///
    /// Each city's pressure is spread over the plots within nine tiles of
    /// it, city by city in the order `citizen_pressures` sums them, so the
    /// cost is the cities times one disk rather than every plot times every
    /// city.
    /// Whether `pid` currently owns at least one Settler, without allocating a
    /// unit-id vector.
    #[inline]
    pub(crate) fn player_has_settler(&self, pid: usize) -> bool {
        let settler = crate::name!("settler");
        self.units.with_owner_ids(pid, |uids| {
            uids.iter()
                .any(|uid| self.units.get(uid).is_some_and(|u| u.kind == settler))
        })
    }

    #[inline]
    pub(crate) fn settler_lens_audit_enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| {
            std::env::var("CIVVIS_LENS_AUDIT")
                .ok()
                .is_some_and(|v| matches!(v.as_str(), "1" | "true" | "TRUE"))
        })
    }

    /// Cross-turn stamp covering every non-tile, non-explored input read by
    /// [`Self::board_settler_lens`] for `pid`, or `None` when live-mirror
    /// palace overrides are present. Cultural alliances are hashed by active
    /// status (`alliance.ends > self.turn`) rather than raw turn number so
    /// unchanged boards reuse the cached lens across consecutive turns.
    fn settler_lens_cross_turn_stamp(&self, pid: usize) -> Option<u64> {
        if !self.observed_city_palaces.is_empty() {
            return None;
        }
        let mut h: u64 = 0xcbf29ce484222325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x100000001b3);
        };
        let topology = match self.map.topology {
            crate::world::Topology::Cylinder => 0,
            crate::world::Topology::Rectangle => 1,
            crate::world::Topology::Mobius => 1 << 31,
            crate::world::Topology::Globe(frequency) => 2_u64.wrapping_add(frequency as i64 as u64),
            crate::world::Topology::Solid(solid, frequency) => (solid as u64 + 1)
                .wrapping_mul(1 << 32)
                .wrapping_add(frequency as i64 as u64),
        };
        mix(pid as u64);
        mix(self.map.width as u64);
        mix(self.map.height as u64);
        mix(self.map.tiles.len() as u64);
        mix(topology);
        mix(u64::from(self.map.sphere().is_some()));
        mix(self.players.len() as u64);
        for player in self.players.iter() {
            let age_code = match player.age.as_str() {
                "golden" | "heroic" => 2u64,
                "dark" => 1u64,
                _ => 0u64,
            };
            let flags = age_code
                | (u64::from(player.is_minor) << 2)
                | (u64::from(player.is_free_city) << 3)
                | (u64::from(player.is_barbarian) << 4)
                | (player.team.map_or(u64::MAX >> 8, |t| t as u64) << 8);
            mix(flags);
        }
        for (&partner, alliance) in &self.players[pid].alliances {
            if alliance.kind == "cultural" && alliance.ends > self.turn {
                mix((partner as u64) ^ 0x9e3779b97f4a7c15);
            }
        }
        for city in self.cities.values() {
            let owner = &self.players[city.owner];
            if owner.is_minor || owner.is_free_city || owner.is_barbarian {
                continue;
            }
            let is_palace = city.is_capital && city.original_owner == city.owner;
            let proj_bits = if matches!(city.queue.first(), Some(super::Item::Project { .. })) {
                self.city_active_project_effect(city, "citizen_loyalty_pressure")
                    .to_bits()
            } else {
                0
            };
            mix((u64::from(city.id) << 32) | (city.owner as u64));
            mix((u64::from(city.pos.0 as u32) << 32) | u64::from(city.pos.1 as u32));
            mix((u64::from(city.pop as u32) << 1) | u64::from(is_palace));
            if proj_bits != 0 {
                mix(proj_bits);
            }
        }
        Some(h)
    }

    /// Cached cross-turn wrapper around [`Self::board_settler_lens`].
    /// Validated by [`Self::settler_lens_cross_turn_stamp`], exact
    /// [`ExploredSet`] equality (O(1) `Arc::ptr_eq` when unchanged), and
    /// [`Self::settler_lens_tiles_unchanged`].
    pub(crate) fn board_settler_lens_cached(&self, pid: usize) -> Arc<NativeSettlementPressure> {
        let Some(stamp) = self.settler_lens_cross_turn_stamp(pid) else {
            return Arc::new(self.board_settler_lens(pid));
        };
        let rules_ptr = Arc::as_ptr(&self.rules) as usize;
        let cur_state_id = self.map.tiles.state_id();
        const MAX_INCREMENTAL_EXPLORED: usize = 64;
        let cur_explored = &self.players[pid].explored;
        let mut incremental_base: Option<(usize, Arc<NativeSettlementPressure>, Vec<Pos>)> = None;
        let cached = SETTLER_LENS_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            let hit_idx = slots.iter().position(|entry| {
                entry.pid == pid
                    && entry.stamp == stamp
                    && entry.rules_ptr == rules_ptr
                    && entry.rules_weak.strong_count() > 0
                    && entry.explored == *cur_explored
                    && self.settler_lens_tiles_unchanged_since_state(
                        pid,
                        entry.state_id,
                        &entry.reading,
                    )
            });
            if let Some(idx) = hit_idx {
                if idx != 0 {
                    slots[..=idx].rotate_right(1);
                }
                let entry = &mut slots[0];
                entry.state_id = cur_state_id;
                return if entry.reading.turn == self.turn {
                    Some(Arc::clone(&entry.reading))
                } else {
                    let updated = Arc::new(NativeSettlementPressure {
                        player: pid,
                        turn: self.turn,
                        plots: entry.reading.plots.clone(),
                    });
                    entry.reading = Arc::clone(&updated);
                    Some(updated)
                };
            }
            // Fast path when only a small batch of newly explored tiles arrived
            // (typical mid-turn scout/settler movement) while cities, ages,
            // alliances, and existing tiles did not change.
            let mut diff_buf = Vec::new();
            for (idx, entry) in slots.iter().enumerate() {
                if entry.pid == pid
                    && entry.stamp == stamp
                    && entry.rules_ptr == rules_ptr
                    && entry.rules_weak.strong_count() > 0
                    && cur_explored.len() > entry.explored.len()
                    && cur_explored.len() - entry.explored.len() <= MAX_INCREMENTAL_EXPLORED
                {
                    diff_buf.clear();
                    if cur_explored.diff_from_subset(
                        &entry.explored,
                        MAX_INCREMENTAL_EXPLORED,
                        &mut diff_buf,
                    ) && self.settler_lens_tiles_unchanged_since_state(
                        pid,
                        entry.state_id,
                        &entry.reading,
                    ) {
                        incremental_base = Some((idx, Arc::clone(&entry.reading), diff_buf));
                        break;
                    }
                }
            }
            None
        });
        let cached = match cached {
            Some(hit) => Some(hit),
            None => match incremental_base {
                Some((idx, base_reading, diff_positions)) => {
                    if let Some(updated) =
                        self.board_settler_lens_incremental(pid, &base_reading, &diff_positions)
                    {
                        SETTLER_LENS_TLS.with(|cell| {
                            let mut slots = cell.borrow_mut();
                            if idx < slots.len()
                                && slots[idx].pid == pid
                                && slots[idx].stamp == stamp
                                && slots[idx].rules_ptr == rules_ptr
                            {
                                if idx != 0 {
                                    slots[..=idx].rotate_right(1);
                                }
                                let entry = &mut slots[0];
                                entry.state_id = cur_state_id;
                                entry.explored = cur_explored.clone();
                                entry.reading = Arc::clone(&updated);
                            }
                        });
                        Some(updated)
                    } else {
                        None
                    }
                }
                None => None,
            },
        };
        if let Some(hit) = cached {
            if Self::settler_lens_audit_enabled() {
                let fresh = self.board_settler_lens(pid);
                assert_eq!(
                    hit.plots.len(),
                    fresh.plots.len(),
                    "CIVVIS_LENS_AUDIT len mismatch turn {} seat {}",
                    self.turn,
                    pid
                );
                for (&(cp, cv), &(fp, fv)) in hit.plots.iter().zip(fresh.plots.iter()) {
                    assert_eq!(
                        (cp, cv.to_bits()),
                        (fp, fv.to_bits()),
                        "CIVVIS_LENS_AUDIT plot mismatch turn {} seat {}",
                        self.turn,
                        pid
                    );
                }
            }
            return hit;
        }
        let fresh = Arc::new(self.board_settler_lens(pid));
        SETTLER_LENS_TLS.with(|cell| {
            let mut slots = cell.borrow_mut();
            if slots.len() >= SETTLER_LENS_TLS_CAP {
                slots.pop();
            }
            slots.insert(
                0,
                CachedBoardSettlerLens {
                    rules_ptr,
                    rules_weak: Arc::downgrade(&self.rules),
                    pid,
                    stamp,
                    state_id: cur_state_id,
                    explored: cur_explored.clone(),
                    reading: Arc::clone(&fresh),
                },
            );
        });
        fresh
    }

    fn settler_lens_tiles_unchanged_since_state(
        &self,
        pid: usize,
        since_state_id: u64,
        cached: &NativeSettlementPressure,
    ) -> bool {
        let Some(written) = self.map.tiles.writes_since_state(since_state_id) else {
            return false;
        };
        self.settler_lens_written_tiles_unchanged(pid, &written, cached)
    }

    fn settler_lens_written_tiles_unchanged(
        &self,
        pid: usize,
        written: &[Pos],
        cached: &NativeSettlementPressure,
    ) -> bool {
        if written.is_empty() {
            return true;
        }
        let explored = &self.players[pid].explored;
        let cached_flags = TerrainFlagsTable::get(&self.rules);
        let terrain_flags = &cached_flags.terrain_flags;
        let impassable_feature = &cached_flags.impassable_feature;
        for &pos in written {
            let now_eligible = explored.contains(&pos)
                && self.map.get(pos).is_some_and(|tile| {
                    let tf = terrain_flags
                        .get(tile.terrain.id() as usize)
                        .copied()
                        .unwrap_or(0);
                    tf & LENS_T_WATER == 0
                        && !tile.feature.is_some_and(|f| {
                            impassable_feature
                                .get(f.id() as usize)
                                .copied()
                                .unwrap_or(false)
                        })
                        && if tf & LENS_T_UNKNOWN != 0 {
                            tile.assumed_traversable
                        } else {
                            tf & LENS_T_PASSABLE != 0
                        }
                });
            let was_in_lens = cached.plots.binary_search_by_key(&pos, |&(p, _)| p).is_ok();
            if now_eligible != was_in_lens {
                return false;
            }
        }
        true
    }

    /// Incrementally extends `base` with `diff_positions` (all newly explored
    /// positions not present in `base`'s explored set) using the exact same
    /// city-iteration order and floating-point arithmetic as
    /// [`Self::board_settler_lens`]. Returns `None` if any position is off-grid
    /// so the caller falls back to a full recompute.
    fn board_settler_lens_incremental(
        &self,
        pid: usize,
        base: &Arc<NativeSettlementPressure>,
        diff_positions: &[Pos],
    ) -> Option<Arc<NativeSettlementPressure>> {
        let tiles = self.map.tiles.values().as_slice();
        let cached_flags = TerrainFlagsTable::get(&self.rules);
        let terrain_flags = &cached_flags.terrain_flags;
        let impassable_feature = &cached_flags.impassable_feature;
        let mut eligible_new: Vec<Pos> = Vec::new();
        for &pos in diff_positions {
            let idx = self.map.tiles.index_of(pos)?;
            let tile = &tiles[idx];
            if tile.pos != pos {
                return None;
            }
            let tf = terrain_flags
                .get(tile.terrain.id() as usize)
                .copied()
                .unwrap_or(0);
            if tf & LENS_T_WATER == 0
                && !tile.feature.is_some_and(|f| {
                    impassable_feature
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(false)
                })
                && if tf & LENS_T_UNKNOWN != 0 {
                    tile.assumed_traversable
                } else {
                    tf & LENS_T_PASSABLE != 0
                }
            {
                eligible_new.push(pos);
            }
        }
        if eligible_new.is_empty() {
            return Some(if base.turn == self.turn {
                Arc::clone(base)
            } else {
                Arc::new(NativeSettlementPressure {
                    player: pid,
                    turn: self.turn,
                    plots: base.plots.clone(),
                })
            });
        }
        if eligible_new.len() > 1 {
            eligible_new.sort_unstable();
            eligible_new.dedup();
        }
        let n_new = eligible_new.len();
        let mut min_row = i32::MAX;
        let mut max_row = i32::MIN;
        for &pos in &eligible_new {
            if pos.1 < min_row {
                min_row = pos.1;
            }
            if pos.1 > max_row {
                max_row = pos.1;
            }
        }
        let map_width = self.map.width;
        let is_cylinder = matches!(self.map.topology, crate::world::Topology::Cylinder);
        let flat_direct = matches!(self.map.topology, crate::world::Topology::Rectangle)
            || (is_cylinder && map_width > 18);
        let mut player_side = [0u8; 32];
        let mut player_age = [1.0f64; 32];
        let mut player_side_overflow: Vec<u8> = Vec::new();
        let mut player_age_overflow: Vec<f64> = Vec::new();
        let use_stack_players = self.players.len() <= 32;
        if !use_stack_players {
            player_side_overflow.resize(self.players.len(), 0);
            player_age_overflow.resize(self.players.len(), 1.0);
        }
        for (idx, owner) in self.players.iter().enumerate() {
            if owner.is_minor || owner.is_free_city || owner.is_barbarian {
                continue;
            }
            let side = if idx == pid {
                1u8
            } else if self.same_team(pid, idx)
                || self
                    .alliance_with(pid, idx)
                    .is_some_and(|alliance| alliance.kind == "cultural")
            {
                0u8
            } else {
                2u8
            };
            if side != 0 {
                let age = self.citizen_age_factor(idx);
                if use_stack_players {
                    player_side[idx] = side;
                    player_age[idx] = age;
                } else {
                    player_side_overflow[idx] = side;
                    player_age_overflow[idx] = age;
                }
            }
        }
        let mut dom = [0.0f64; 64];
        let mut for_ = [0.0f64; 64];
        let has_observed_palaces = !self.observed_city_palaces.is_empty();
        for source in self.cities.values() {
            let side_code = if use_stack_players {
                player_side[source.owner]
            } else {
                player_side_overflow[source.owner]
            };
            if side_code == 0 {
                continue;
            }
            if flat_direct
                && self.map.folded(source.pos) == source.pos
                && (source.pos.1 + 9 < min_row || source.pos.1 - 9 > max_row)
            {
                continue;
            }
            let mut per_citizen_opt: Option<f64> = None;
            let felt_side = if side_code == 1 {
                &mut dom[..n_new]
            } else {
                &mut for_[..n_new]
            };
            for (k, &pos) in eligible_new.iter().enumerate() {
                let dist = self.wdist_capped(source.pos, pos, 9);
                if !(0..=9).contains(&dist) {
                    continue;
                }
                let per_citizen = *per_citizen_opt.get_or_insert_with(|| {
                    let mut pc = if use_stack_players {
                        player_age[source.owner]
                    } else {
                        player_age_overflow[source.owner]
                    };
                    if matches!(source.queue.first(), Some(super::Item::Project { .. })) {
                        pc += self.city_active_project_effect(source, "citizen_loyalty_pressure");
                    }
                    let is_palace = if has_observed_palaces {
                        self.observed_city_palaces
                            .get(&source.id)
                            .copied()
                            .unwrap_or(source.is_capital && source.original_owner == source.owner)
                    } else {
                        source.is_capital && source.original_owner == source.owner
                    };
                    if is_palace {
                        pc += 1.0;
                    }
                    pc
                });
                felt_side[k] += citizen_pressure_at(source.pop, dist, per_citizen);
            }
        }
        let pid_age = if use_stack_players {
            if player_side[pid] == 1 {
                player_age[pid]
            } else {
                self.citizen_age_factor(pid)
            }
        } else if player_side_overflow[pid] == 1 {
            player_age_overflow[pid]
        } else {
            self.citizen_age_factor(pid)
        };
        let first_citizen = 10.0 * pid_age;
        let old = &base.plots;
        let mut merged = Vec::with_capacity(old.len() + n_new);
        let mut oi = 0usize;
        let mut ni = 0usize;
        while oi < old.len() && ni < n_new {
            let opos = old[oi].0;
            let npos = eligible_new[ni];
            if opos < npos {
                merged.push(old[oi]);
                oi += 1;
            } else {
                let foreign = for_[ni];
                let pressure = if foreign == 0.0 && first_citizen >= 1.0 {
                    20.0
                } else {
                    let domestic = dom[ni] + first_citizen;
                    (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5)).clamp(-20.0, 20.0)
                };
                merged.push((npos, pressure));
                if opos == npos {
                    oi += 1;
                }
                ni += 1;
            }
        }
        if oi < old.len() {
            merged.extend_from_slice(&old[oi..]);
        }
        while ni < n_new {
            let npos = eligible_new[ni];
            let foreign = for_[ni];
            let pressure = if foreign == 0.0 && first_citizen >= 1.0 {
                20.0
            } else {
                let domestic = dom[ni] + first_citizen;
                (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5)).clamp(-20.0, 20.0)
            };
            merged.push((npos, pressure));
            ni += 1;
        }
        Some(Arc::new(NativeSettlementPressure {
            player: pid,
            turn: self.turn,
            plots: merged,
        }))
    }

    pub(crate) fn board_settler_lens(&self, pid: usize) -> NativeSettlementPressure {
        let explored = &self.players[pid].explored;
        if explored.is_empty() {
            return NativeSettlementPressure {
                player: pid,
                turn: self.turn,
                plots: Vec::new(),
            };
        }
        let tiles = self.map.tiles.values().as_slice();
        let tile_count = tiles.len();
        let map_width = self.map.width;
        let map_height = self.map.height;
        let slots = self.map.tiles.slot_slice();
        let dense = self.map.tiles.is_complete_dense()
            && map_width > 0
            && map_height > 0
            && slots.len() == (map_width * map_height) as usize;
        let mut scratch = LENS_SCRATCH.with(|cell| cell.take());
        scratch.gen = scratch.gen.wrapping_add(1);
        if scratch.gen == 0 {
            scratch.eligible_gen.fill(0);
            scratch.gen = 1;
        }
        let cur_gen = scratch.gen;
        if scratch.eligible_gen.len() < tile_count {
            scratch.eligible_gen.resize(tile_count, 0);
            scratch.felt_domestic.resize(tile_count, 0.0);
            scratch.felt_foreign.resize(tile_count, 0.0);
        }
        if dense {
            let h = map_height as usize;
            if scratch.row_min_col.len() < h {
                scratch.row_min_col.resize(h, i32::MAX);
                scratch.row_max_col.resize(h, -1);
            } else {
                scratch.row_min_col[..h].fill(i32::MAX);
                scratch.row_max_col[..h].fill(-1);
            }
        }
        let eligible_gen = &mut scratch.eligible_gen;
        let eligible_order = &mut scratch.eligible_order;
        eligible_order.clear();
        let felt_domestic = &mut scratch.felt_domestic;
        let felt_foreign = &mut scratch.felt_foreign;
        let row_min_col = &mut scratch.row_min_col;
        let row_max_col = &mut scratch.row_max_col;
        let mut min_eligible_row = map_height;
        let mut max_eligible_row = -1i32;
        let mut any_eligible = false;
        let mut has_off_grid = false;
        {
            let cached = TerrainFlagsTable::get(&self.rules);
            let terrain_flags = &cached.terrain_flags;
            let impassable_feature = &cached.impassable_feature;
            let w_usize = map_width as usize;
            for &pos in explored {
                let index_opt = if dense {
                    let row = pos.1;
                    let col = pos.0 + (row >> 1);
                    if (row as u32) < (map_height as u32) && (col as u32) < (map_width as u32) {
                        let idx = slots[row as usize * w_usize + col as usize] as usize;
                        if tiles[idx].pos == pos {
                            Some(idx)
                        } else {
                            self.map.tiles.index_of(pos)
                        }
                    } else {
                        self.map.tiles.index_of(pos)
                    }
                } else {
                    self.map.tiles.index_of(pos)
                };
                if let Some(index) = index_opt {
                    let tile = &tiles[index];
                    let tf = terrain_flags
                        .get(tile.terrain.id() as usize)
                        .copied()
                        .unwrap_or(0);
                    if tf & LENS_T_WATER == 0
                        && !tile.feature.is_some_and(|f| {
                            impassable_feature
                                .get(f.id() as usize)
                                .copied()
                                .unwrap_or(false)
                        })
                        && if tf & LENS_T_UNKNOWN != 0 {
                            tile.assumed_traversable
                        } else {
                            tf & LENS_T_PASSABLE != 0
                        }
                    {
                        if eligible_gen[index] != cur_gen {
                            eligible_gen[index] = cur_gen;
                            felt_domestic[index] = 0.0;
                            felt_foreign[index] = 0.0;
                            eligible_order.push((index as u32, tile.pos));
                        }
                        any_eligible = true;
                        if dense {
                            let row = pos.1 as usize;
                            let col = pos.0 + (pos.1 >> 1);
                            if col < row_min_col[row] {
                                row_min_col[row] = col;
                            }
                            if col > row_max_col[row] {
                                row_max_col[row] = col;
                            }
                            if pos.1 < min_eligible_row {
                                min_eligible_row = pos.1;
                            }
                            if pos.1 > max_eligible_row {
                                max_eligible_row = pos.1;
                            }
                        }
                    }
                } else {
                    has_off_grid = true;
                }
            }
        }
        if !any_eligible && !has_off_grid {
            LENS_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
            return NativeSettlementPressure {
                player: pid,
                turn: self.turn,
                plots: Vec::new(),
            };
        }
        let eligible_gen = &scratch.eligible_gen;
        let row_min_col = &scratch.row_min_col;
        let row_max_col = &scratch.row_max_col;
        let mut off_grid_felt: crate::fast_map::FastMap<Pos, (f64, f64)> = Default::default();
        let is_sphere = self.map.sphere().is_some();
        // On a cylinder (or flat map) wider than 2 * 9 = 18 tiles, every cell
        // of a radius-9 hex disk folds to a distinct tile and its shortest
        // wrapped distance equals its unwrapped hex distance.
        let is_cylinder = matches!(self.map.topology, crate::world::Topology::Cylinder);
        let flat_direct = matches!(self.map.topology, crate::world::Topology::Rectangle)
            || (is_cylinder && map_width > 18);
        // Precompute each player's pressure side and age factor once rather
        // than repeating alliance/team/age checks for every city.
        let mut player_side = [0u8; 32]; // 0 = skip, 1 = domestic, 2 = foreign
        let mut player_age = [1.0f64; 32];
        let mut player_side_overflow: Vec<u8> = Vec::new();
        let mut player_age_overflow: Vec<f64> = Vec::new();
        let use_stack_players = self.players.len() <= 32;
        if !use_stack_players {
            player_side_overflow.resize(self.players.len(), 0);
            player_age_overflow.resize(self.players.len(), 1.0);
        }
        for (idx, owner) in self.players.iter().enumerate() {
            if owner.is_minor || owner.is_free_city || owner.is_barbarian {
                continue;
            }
            let side = if idx == pid {
                1u8
            } else if self.same_team(pid, idx)
                || self
                    .alliance_with(pid, idx)
                    .is_some_and(|alliance| alliance.kind == "cultural")
            {
                0u8
            } else {
                2u8
            };
            if side != 0 {
                let age = self.citizen_age_factor(idx);
                if use_stack_players {
                    player_side[idx] = side;
                    player_age[idx] = age;
                } else {
                    player_side_overflow[idx] = side;
                    player_age_overflow[idx] = age;
                }
            }
        }
        let has_observed_palaces = !self.observed_city_palaces.is_empty();
        for source in self.cities.values() {
            let side_code = if use_stack_players {
                player_side[source.owner]
            } else {
                player_side_overflow[source.owner]
            };
            if side_code == 0 {
                continue;
            }
            let dense_direct = flat_direct && dense && self.map.folded(source.pos) == source.pos;
            if dense_direct
                && (source.pos.1 + 9 < min_eligible_row || source.pos.1 - 9 > max_eligible_row)
            {
                continue;
            }
            let mut per_citizen = if use_stack_players {
                player_age[source.owner]
            } else {
                player_age_overflow[source.owner]
            };
            if matches!(source.queue.first(), Some(super::Item::Project { .. })) {
                per_citizen += self.city_active_project_effect(source, "citizen_loyalty_pressure");
            }
            let is_palace = if has_observed_palaces {
                self.observed_city_palaces
                    .get(&source.id)
                    .copied()
                    .unwrap_or(source.is_capital && source.original_owner == source.owner)
            } else {
                source.is_capital && source.original_owner == source.owner
            };
            if is_palace {
                per_citizen += 1.0;
            }
            let side = if side_code == 1 {
                PressureSide::Domestic
            } else {
                PressureSide::Foreign
            };
            let by_dist: [f64; 10] =
                std::array::from_fn(|d| citizen_pressure_at(source.pop, d as i32, per_citizen));
            let felt_side = match side {
                PressureSide::Domestic => &mut *felt_domestic,
                PressureSide::Foreign => &mut *felt_foreign,
            };
            if dense_direct {
                let center = source.pos;
                let dr_lo = (-9i32).max(-center.1).max(min_eligible_row - center.1);
                let dr_hi = 9i32
                    .min(map_height - 1 - center.1)
                    .min(max_eligible_row - center.1);
                for dr in dr_lo..=dr_hi {
                    let row = (center.1 + dr) as usize;
                    let r_min = row_min_col[row];
                    if r_min == i32::MAX {
                        continue;
                    }
                    let r_max = row_max_col[row];
                    let row_base = row * map_width as usize;
                    let col_base = center.0 + ((center.1 + dr) >> 1);
                    let dq_lo = (-9i32).max(-dr - 9);
                    let dq_hi = 9i32.min(-dr + 9);
                    let dist_row = &HEX_DIST_9[(dr + 9) as usize];
                    if col_base + dq_lo >= 0 && col_base + dq_hi < map_width {
                        let clamped_lo = dq_lo.max(r_min - col_base);
                        let clamped_hi = dq_hi.min(r_max - col_base);
                        for dq in clamped_lo..=clamped_hi {
                            let col = (col_base + dq) as usize;
                            let index = slots[row_base + col] as usize;
                            if eligible_gen[index] != cur_gen {
                                continue;
                            }
                            let distance = dist_row[(dq + 9) as usize] as usize;
                            felt_side[index] += by_dist[distance];
                        }
                    } else {
                        for dq in dq_lo..=dq_hi {
                            let mut col = col_base + dq;
                            if col < 0 {
                                if !is_cylinder {
                                    continue;
                                }
                                col += map_width;
                            } else if col >= map_width {
                                if !is_cylinder {
                                    continue;
                                }
                                col -= map_width;
                            }
                            if col < r_min || col > r_max {
                                continue;
                            }
                            let index = slots[row_base + col as usize] as usize;
                            if eligible_gen[index] != cur_gen {
                                continue;
                            }
                            let distance = dist_row[(dq + 9) as usize] as usize;
                            felt_side[index] += by_dist[distance];
                        }
                    }
                }
            } else if flat_direct && self.map.folded(source.pos) == source.pos {
                let center = source.pos;
                let (col, row) = crate::hex::axial_to_offset(center.0, center.1);
                let interior =
                    col >= 9 && row >= 9 && col < self.map.width - 9 && row < self.map.height - 9;
                for dq in -9i32..=9 {
                    let lo = (-9i32).max(-dq - 9);
                    let hi = 9i32.min(-dq + 9);
                    for dr in lo..=hi {
                        let mut pos = (center.0 + dq, center.1 + dr);
                        if !interior {
                            pos = self.map.folded(pos);
                        }
                        let Some(index) = self.map.tiles.index_of(pos) else {
                            continue;
                        };
                        if eligible_gen[index] != cur_gen {
                            continue;
                        }
                        let distance = ((dq.abs() + dr.abs() + (dq + dr).abs()) / 2) as usize;
                        felt_side[index] += by_dist[distance];
                    }
                }
            } else if is_sphere {
                self.map
                    .for_each_disk_with_distance(source.pos, 9, |pos, dist| {
                        let Some(index) = self.map.tiles.index_of(pos) else {
                            return;
                        };
                        if eligible_gen[index] != cur_gen {
                            return;
                        }
                        let distance =
                            dist.unwrap_or_else(|| self.wdist_capped(source.pos, pos, 9));
                        if !(0..=9).contains(&distance) {
                            return;
                        }
                        felt_side[index] += by_dist[distance as usize];
                    });
            } else {
                for pos in self.wdisk(source.pos, 9) {
                    if let Some(index) = self.map.tiles.index_of(pos) {
                        if eligible_gen[index] != cur_gen {
                            continue;
                        }
                        let distance = self.wdist_capped(source.pos, pos, 9);
                        if !(0..=9).contains(&distance) {
                            continue;
                        }
                        felt_side[index] += by_dist[distance as usize];
                    } else if has_off_grid && explored.contains(&pos) {
                        let distance = self.wdist_capped(source.pos, pos, 9);
                        if !(0..=9).contains(&distance) {
                            continue;
                        }
                        let pressure = by_dist[distance as usize];
                        let (domestic, foreign) = off_grid_felt.entry(pos).or_insert((0.0, 0.0));
                        match side {
                            PressureSide::Domestic => *domestic += pressure,
                            PressureSide::Foreign => *foreign += pressure,
                        }
                    }
                }
            }
        }
        // The new city's own first Citizen, at distance zero.
        let pid_age = if use_stack_players {
            if player_side[pid] == 1 {
                player_age[pid]
            } else {
                self.citizen_age_factor(pid)
            }
        } else if player_side_overflow[pid] == 1 {
            player_age_overflow[pid]
        } else {
            self.citizen_age_factor(pid)
        };
        let first_citizen = 10.0 * pid_age;
        let mut plots: Vec<(Pos, f64)> = if !has_off_grid {
            Vec::with_capacity(scratch.eligible_order.len())
        } else {
            Vec::with_capacity(explored.len().min(tile_count))
        };
        if !has_off_grid {
            for &(index_u32, pos) in &scratch.eligible_order {
                let index = index_u32 as usize;
                let foreign = felt_foreign[index];
                let pressure = if foreign == 0.0 && first_citizen >= 1.0 {
                    20.0
                } else {
                    let domestic = felt_domestic[index] + first_citizen;
                    (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5)).clamp(-20.0, 20.0)
                };
                plots.push((pos, pressure));
            }
            debug_assert!(plots.windows(2).all(|w| w[0].0 <= w[1].0));
        } else {
            for (index, tile) in tiles.iter().enumerate() {
                let (domestic, foreign) = if self.map.tiles.index_of(tile.pos) == Some(index) {
                    if eligible_gen[index] != cur_gen {
                        continue;
                    }
                    (felt_domestic[index], felt_foreign[index])
                } else {
                    if !explored.contains(&tile.pos)
                        || self.rules.is_water(tile)
                        || !self.rules.is_passable(tile)
                    {
                        continue;
                    }
                    off_grid_felt.get(&tile.pos).copied().unwrap_or((0.0, 0.0))
                };
                let domestic = domestic + first_citizen;
                let pressure = (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5))
                    .clamp(-20.0, 20.0);
                plots.push((tile.pos, pressure));
            }
            if plots.windows(2).any(|w| w[0].0 > w[1].0) {
                plots.sort_by_key_shared(|(pos, _)| *pos);
            }
        }
        LENS_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
        NativeSettlementPressure {
            player: pid,
            turn: self.turn,
            plots,
        }
    }

    /// Loyalty for a speculative new settlement. An observed warning is the
    /// nearby-city contribution, not the full rate. Actual owned-city readbacks
    /// and normal turn processing continue to use `city_loyalty_per_turn`.
    pub fn settlement_loyalty_per_turn(&self, city: &City) -> f64 {
        self.settlement_loyalty_per_turn_with_ctx(city, None)
    }

    pub(crate) fn settlement_loyalty_per_turn_with_ctx(
        &self,
        city: &City,
        ctx: Option<&super::loyalty::LoyaltyEmpireCtx>,
    ) -> f64 {
        let pressure = self.native_settlement_pressure(city.owner, city.pos);
        match pressure {
            Some(pressure) => {
                self.loyalty_change_for_city_with_ctx(
                    city.owner,
                    city.id,
                    Some(pressure),
                    false,
                    ctx,
                )
                .delta
            }
            None => self.city_loyalty_per_turn_with_ctx(city, ctx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GovernorState;
    use std::collections::BTreeSet;
    use std::sync::Arc;

    fn fixture() -> (Game, u32) {
        let mut game = Game::new_full(2, 30, 20, 918, 250, 0, false);
        game.clear_mirror_cities();
        let pos = game
            .map
            .tiles
            .values()
            .find(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
            .unwrap()
            .pos;
        let city = game.found_city_for(0, pos, None);
        game.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
            player: 0,
            turn: game.turn,
            plots: vec![(pos, -20.0)],
        }));
        (game, city)
    }

    #[test]
    fn native_pressure_replaces_only_the_population_contribution() {
        let (game, city) = fixture();
        let ordinary = game.city_loyalty_per_turn(&game.cities[&city]);
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            ordinary - 40.0
        );
        assert_eq!(game.city_loyalty_per_turn(&game.cities[&city]), ordinary);
    }

    #[test]
    fn a_governor_still_adds_its_loyalty_before_establishment() {
        let (mut game, city) = fixture();
        let before = game.settlement_loyalty_per_turn(&game.cities[&city]);
        game.players[0].governor_roster.insert(
            "victor".into(),
            GovernorState {
                city: Some(city),
                assigned_turn: game.turn,
                disabled_until: 0,
                promotions: BTreeSet::new(),
            },
        );
        game.sync_governor_cities(0);
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            before + 8.0
        );
    }

    #[test]
    fn full_loyalty_protection_still_overrides_a_native_warning() {
        let (mut game, city) = fixture();
        let pos = game.cities[&city].pos;
        game.cities
            .get_mut(&city)
            .unwrap()
            .wonders
            .insert(crate::name!("statue_of_liberty"), pos);
        assert_eq!(game.settlement_loyalty_per_turn(&game.cities[&city]), 0.0);
    }

    #[test]
    fn stale_other_player_invalid_and_missing_readings_keep_the_legacy_rate() {
        let (mut game, city) = fixture();
        let reading = game.observed_settlement_loyalty.as_deref().unwrap().clone();
        let ordinary = game.city_loyalty_per_turn(&game.cities[&city]);
        for bad in [f64::NAN, f64::INFINITY, -21.0, 21.0] {
            let mut changed = reading.clone();
            changed.plots[0].1 = bad;
            game.observed_settlement_loyalty = Some(Arc::new(changed));
            assert_eq!(
                game.settlement_loyalty_per_turn(&game.cities[&city]),
                ordinary
            );
        }
        for changed in [
            NativeSettlementPressure {
                player: 1,
                ..reading.clone()
            },
            NativeSettlementPressure {
                turn: reading.turn + 1,
                ..reading.clone()
            },
            NativeSettlementPressure {
                plots: vec![],
                ..reading
            },
        ] {
            game.observed_settlement_loyalty = Some(Arc::new(changed));
            assert_eq!(
                game.settlement_loyalty_per_turn(&game.cities[&city]),
                ordinary
            );
        }
        game.observed_settlement_loyalty = None;
        assert_eq!(
            game.settlement_loyalty_per_turn(&game.cities[&city]),
            ordinary
        );
    }

    #[test]
    fn saved_and_speculative_boards_keep_the_reading_but_other_views_do_not() {
        let (game, city) = fixture();
        let clone = game.speculative_clone();
        assert_eq!(
            clone.observed_settlement_loyalty,
            game.observed_settlement_loyalty
        );
        let saved = serde_json::to_string(&game).unwrap();
        let restored: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            restored.observed_settlement_loyalty,
            game.observed_settlement_loyalty
        );
        assert_eq!(
            restored.settlement_loyalty_per_turn(&restored.cities[&city]),
            game.settlement_loyalty_per_turn(&game.cities[&city])
        );
        assert!(game
            .player_decision_view(0)
            .observed_settlement_loyalty
            .is_some());
        assert!(game
            .player_decision_view(1)
            .observed_settlement_loyalty
            .is_none());
    }

    #[test]
    fn owned_city_native_total_is_not_replaced_by_a_settlement_forecast() {
        let (mut game, city) = fixture();
        Arc::make_mut(&mut game.observed_city_loyalty_per_turn).insert(city, -7.5);
        assert_eq!(game.city_loyalty_per_turn(&game.cities[&city]), -7.5);
    }

    /// The lens spreads each city over its nine-tile disk; reading every plot
    /// by `citizen_pressures` must give the same value. Three players, a
    /// dozen cities of mixed size and a capital, a city-state and a Dark Age,
    /// every plot revealed.
    #[test]
    fn the_spread_lens_reads_every_plot_as_citizen_pressures_does() {
        let mut game = Game::new_full(3, 40, 24, 918, 250, 0, false);
        game.clear_mirror_cities();
        let land: Vec<Pos> = game
            .map
            .tiles
            .values()
            .filter(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
            .map(|tile| tile.pos)
            .collect();
        let mut sites: Vec<Pos> = Vec::new();
        for pos in &land {
            if sites.len() == 12 {
                break;
            }
            if sites.iter().all(|site| game.wdist(*site, *pos) >= 4) {
                sites.push(*pos);
            }
        }
        assert_eq!(sites.len(), 12, "fixture: twelve city sites");
        for (index, site) in sites.iter().enumerate() {
            let city = game.found_city_for(index % 3, *site, None);
            let city = game.cities.get_mut(&city).unwrap();
            city.pop = 1 + (index as i32 * 5) % 17;
            city.is_capital = index < 3;
        }
        game.players[2].is_minor = true;
        game.players[1].age = "dark".to_string();
        for pid in 0..2 {
            game.players[pid].explored = land.iter().copied().collect();
            let lens = game.board_settler_lens(pid);
            assert_eq!(lens.plots.len(), land.len());
            let first_citizen = 10.0 * game.citizen_age_factor(pid);
            for (pos, pressure) in &lens.plots {
                let (domestic, foreign, _) = game.citizen_pressures(pid, *pos, None);
                let domestic = domestic + first_citizen;
                let expected = (10.0 * (domestic - foreign) / (domestic.min(foreign) + 0.5))
                    .clamp(-20.0, 20.0);
                assert!(
                    (pressure - expected).abs() < 1e-9,
                    "player {pid} at {pos:?}: lens {pressure}, citizen_pressures {expected}"
                );
            }
        }
    }

    #[test]
    fn indexed_native_pressure_preserves_first_match_in_place_edits_and_clones() {
        let (mut game, _) = fixture();
        let land: Vec<Pos> = game
            .map
            .tiles
            .values()
            .filter(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
            .map(|tile| tile.pos)
            .take(16)
            .collect();
        assert_eq!(land.len(), 16);
        let mut plots: Vec<(Pos, f64)> = land
            .iter()
            .enumerate()
            .map(|(i, &pos)| (pos, -15.0 + i as f64))
            .collect();
        // Duplicate of land[3] later in the list must not shadow the first entry.
        plots.push((land[3], 19.0));
        game.observed_settlement_loyalty = Some(Arc::new(NativeSettlementPressure {
            player: 0,
            turn: game.turn,
            plots,
        }));
        assert_eq!(game.native_settlement_pressure(0, land[3]), Some(-12.0));
        assert_eq!(game.native_settlement_pressure(0, land[15]), Some(0.0));
        assert_eq!(game.native_settlement_pressure(0, (-99, -99)), None);

        // Speculative clone shares the index and reads the same answers.
        let clone = game.speculative_clone();
        assert_eq!(clone.native_settlement_pressure(0, land[3]), Some(-12.0));

        // Replacing the Arc invalidates the cached index cleanly.
        let mut updated = game.observed_settlement_loyalty.as_deref().unwrap().clone();
        updated.plots[3].1 = -4.5;
        game.observed_settlement_loyalty = Some(Arc::new(updated));
        assert_eq!(game.native_settlement_pressure(0, land[3]), Some(-4.5));
        // Unrelated clone still sees the original Arc's reading.
        assert_eq!(clone.native_settlement_pressure(0, land[3]), Some(-12.0));

        // Even an in-place mutation of pressure on a uniquely owned Arc reads fresh.
        Arc::make_mut(game.observed_settlement_loyalty.as_mut().unwrap()).plots[3].1 = 7.25;
        assert_eq!(game.native_settlement_pressure(0, land[3]), Some(7.25));
    }
}
