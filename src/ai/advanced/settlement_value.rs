//! What a settle site is worth, and finding the best ones.
//!
//! The value of a site: what the city would work as it grows
//! (`settlement_growth_forecast`, `settlement_output_value`), the adjacency its
//! districts could earn (`settlement_adjacency_value_from_positions`), and what
//! the ground offers before any rival is considered
//! (`settlement_static_value_uncached`, cached per turn by
//! `settlement_atlas_values`). What counts against it: the visible threats
//! (`settlement_tile_risk`, `settlement_safety_penalty`), the rival borders near
//! it (`foreign_border_pressure`), and how well it could be held
//! (`defensibility`). The search: `settle_sites` and its cached and scanning
//! forms, ordered first by `settlement_prefilter_score`, with `settle_site_exists`
//! for a caller that only needs to know there is one.
//!
//! `settling.rs` chooses among these sites and walks the Settler there.
//!
//! Moved verbatim out of the `impl AdvancedAi` block in `advanced.rs`
//! (2026-11-06). Methods the rest of the controller calls are `pub(super)`; the
//! code is otherwise unchanged.

use super::*;
use crate::game::adjacency::PlotAdjacencies;
use crate::shared_sort::SharedSort;

/// Lady Six Sky's nearby noncapital cities gain 10% yields and a free
/// Builder, while cities seven or more tiles away lose 15% yields. In
/// the score of a roughly 100-point site, credit that 25-point swing
/// and a small part of the Builder. A good frontier site remains legal
/// and keeps its full ordinary score.
const MAYA_CAPITAL_RING: i32 = 6;
const MAYA_CAPITAL_RING_CREDIT: f64 = 28.0;

/// Hoisted map-distance mode so tight settlement loops avoid repeated sphere
/// and topology checks per pair.
#[derive(Clone, Copy)]
pub(super) enum FlatDist {
    Cylinder(i32),
    Rectangle,
    General,
}

impl FlatDist {
    #[inline]
    pub(super) fn of(map: &crate::world::WorldMap) -> Self {
        if map.sphere().is_none() {
            match map.topology {
                crate::world::Topology::Cylinder => return Self::Cylinder(map.width),
                crate::world::Topology::Rectangle => return Self::Rectangle,
                _ => {}
            }
        }
        Self::General
    }

    #[inline]
    pub(super) fn dist(self, g: &Game, a: Pos, b: Pos) -> i32 {
        match self {
            Self::Cylinder(w) => crate::hex::wdistance(a, b, w),
            Self::Rectangle => crate::hex::distance(a, b),
            Self::General => g.wdist(a, b),
        }
    }

    #[inline]
    pub(super) fn dist_capped(self, g: &Game, a: Pos, b: Pos, cap: i32) -> i32 {
        match self {
            Self::Cylinder(w) => {
                if (a.1 - b.1).abs() > cap {
                    return cap.saturating_add(1);
                }
                crate::hex::wdistance(a, b, w).min(cap.saturating_add(1))
            }
            Self::Rectangle => {
                if (a.1 - b.1).abs() > cap {
                    return cap.saturating_add(1);
                }
                crate::hex::distance(a, b).min(cap.saturating_add(1))
            }
            Self::General => g.wdist_capped(a, b, cap),
        }
    }
}

/// Stable insertion sort for tiny slices (at most 18 candidates / 12 beam
/// states) to avoid `driftsort` dispatch overhead on every settled plot.
#[inline]
fn sort_small_by<T, F>(slice: &mut [T], mut cmp: F)
where
    F: FnMut(&T, &T) -> std::cmp::Ordering,
{
    for i in 1..slice.len() {
        let mut j = i;
        while j > 0 && cmp(&slice[j - 1], &slice[j]).is_gt() {
            slice.swap(j - 1, j);
            j -= 1;
        }
    }
}

const SITE_UNIT_MILITARY: u8 = 1;
const SITE_UNIT_AIR: u8 = 2;
const SITE_UNIT_SEA: u8 = 4;
const SITE_UNIT_RECON: u8 = 8;
const SITE_UNIT_RANGED: u8 = 16;

#[derive(Clone, Copy, Default)]
struct UnitSiteThreatMeta {
    flags: u8,
    capture_reach: i16,
}

const RADIUS2_OFFSETS: [(i32, i32, i32); 18] = [
    (-2, 0, 2),
    (-2, 1, 2),
    (-2, 2, 2),
    (-1, -1, 2),
    (-1, 0, 1),
    (-1, 1, 1),
    (-1, 2, 2),
    (0, -2, 2),
    (0, -1, 1),
    (0, 1, 1),
    (0, 2, 2),
    (1, -2, 2),
    (1, -1, 1),
    (1, 0, 1),
    (1, 1, 2),
    (2, -2, 2),
    (2, -1, 2),
    (2, 0, 2),
];

/// Cached per-rules lookup tables for settlement valuation and wonder-site
/// scans, kept in a 4-slot MRU TLS ring so alternating world `Rules` and
/// `player_decision_view`'s `rules_with_unknown_terrain()` never thrash.
pub(super) struct SettlementRulesTable {
    rules_ptr: usize,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    terrain_flags: Vec<u8>,
    feature_impassable: Vec<bool>,
    feature_is_natural_wonder: Vec<bool>,
    feature_has_adjacent_yields: Vec<bool>,
    feature_adjacent_yields: Vec<Yields>,
    improvement_unworkable: Vec<bool>,
    resource_value: Vec<f64>,
    unit_site_threat: Vec<UnitSiteThreatMeta>,
}

impl SettlementRulesTable {
    fn build(rules: &Arc<crate::rules::Rules>) -> Self {
        let mut terrain_flags = Vec::new();
        for (name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            terrain_flags[id] = u8::from(spec.passable) | (u8::from(spec.unknown) << 1);
        }
        let mut feature_impassable = Vec::new();
        let mut feature_is_natural_wonder = Vec::new();
        let mut feature_has_adjacent_yields = Vec::new();
        let mut feature_adjacent_yields = Vec::new();
        let zero_yields = Yields::default();
        for (name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_impassable.len() {
                feature_impassable.resize(id + 1, false);
                feature_is_natural_wonder.resize(id + 1, false);
                feature_has_adjacent_yields.resize(id + 1, false);
                feature_adjacent_yields.resize(id + 1, zero_yields);
            }
            feature_impassable[id] = spec.impassable;
            feature_is_natural_wonder[id] = spec.natural_wonder;
            let adj = spec.adjacent_yields;
            if adj.food != 0.0
                || adj.production != 0.0
                || adj.gold != 0.0
                || adj.science != 0.0
                || adj.culture != 0.0
                || adj.faith != 0.0
            {
                feature_has_adjacent_yields[id] = true;
                feature_adjacent_yields[id] = adj;
            }
        }
        let mut improvement_unworkable = Vec::new();
        for (name, spec) in &rules.improvements {
            let id = name.id() as usize;
            if id >= improvement_unworkable.len() {
                improvement_unworkable.resize(id + 1, false);
            }
            improvement_unworkable[id] = !spec.effects.is_empty()
                && spec.effects.get("unworkable").copied().unwrap_or(0.0) > 0.0;
        }
        let mut resource_value = Vec::new();
        for (name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= resource_value.len() {
                resource_value.resize(id + 1, 1.5);
            }
            resource_value[id] = match spec.class.as_str() {
                "luxury" => 5.0,
                "strategic" => 4.0,
                _ => 1.5,
            };
        }
        let mut unit_site_threat = Vec::new();
        for (name, spec) in &rules.units {
            let id = name.id() as usize;
            if id >= unit_site_threat.len() {
                unit_site_threat.resize(id + 1, UnitSiteThreatMeta::default());
            }
            let mut flags = 0u8;
            if spec.class == "military" {
                flags |= SITE_UNIT_MILITARY;
            }
            match spec.domain.as_deref() {
                Some("air") => flags |= SITE_UNIT_AIR,
                Some("sea") => flags |= SITE_UNIT_SEA,
                _ => {}
            }
            if spec.promotion_class == "recon" {
                flags |= SITE_UNIT_RECON;
            }
            if spec.has_ranged_attack() {
                flags |= SITE_UNIT_RANGED;
            }
            unit_site_threat[id] = UnitSiteThreatMeta {
                flags,
                capture_reach: (spec.moves.ceil() as i32).clamp(i16::MIN as i32, i16::MAX as i32)
                    as i16,
            };
        }
        Self {
            rules_ptr: Arc::as_ptr(rules) as usize,
            rules_weak: Arc::downgrade(rules),
            terrain_flags,
            feature_impassable,
            feature_is_natural_wonder,
            feature_has_adjacent_yields,
            feature_adjacent_yields,
            improvement_unworkable,
            resource_value,
            unit_site_threat,
        }
    }

    pub(super) fn with_rules<R>(rules: &Arc<crate::rules::Rules>, f: impl FnOnce(&Self) -> R) -> R {
        thread_local! {
            static TABLES: std::cell::RefCell<[Option<SettlementRulesTable>; 4]> =
                const { std::cell::RefCell::new([None, None, None, None]) };
        }
        let rules_ptr = Arc::as_ptr(rules) as usize;
        TABLES.with(|cell| {
            if let Ok(slots) = cell.try_borrow() {
                for slot in slots.iter() {
                    if let Some(cached) = slot.as_ref() {
                        if cached.rules_ptr == rules_ptr && cached.rules_weak.strong_count() > 0 {
                            return f(cached);
                        }
                    }
                }
            }
            {
                let mut slots = cell.borrow_mut();
                if let Some(pos) = slots.iter().position(|slot| {
                    slot.as_ref().is_some_and(|cached| {
                        cached.rules_ptr == rules_ptr && cached.rules_weak.strong_count() > 0
                    })
                }) {
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                } else {
                    slots.rotate_right(1);
                    slots[0] = Some(Self::build(rules));
                }
            }
            let slots = cell.borrow();
            f(slots[0]
                .as_ref()
                .expect("settlement rules table initialized"))
        })
    }

    #[inline]
    pub(super) fn is_passable(&self, tile: &crate::world::Tile) -> bool {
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
        if (flags & 2) != 0 {
            tile.assumed_traversable
        } else {
            (flags & 1) != 0
        }
    }

    #[inline]
    pub(super) fn is_natural_wonder(&self, feature: Name) -> bool {
        self.feature_is_natural_wonder
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    pub(super) fn adjacent_yields(&self, feature: Name) -> Option<Yields> {
        let id = feature.id() as usize;
        if self
            .feature_has_adjacent_yields
            .get(id)
            .copied()
            .unwrap_or(false)
        {
            Some(self.feature_adjacent_yields[id])
        } else {
            None
        }
    }

    #[inline]
    pub(super) fn is_unworkable_improvement(&self, improvement: Name) -> bool {
        self.improvement_unworkable
            .get(improvement.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    pub(super) fn resource_val(&self, resource: Name) -> f64 {
        self.resource_value
            .get(resource.id() as usize)
            .copied()
            .unwrap_or(1.5)
    }
}

#[derive(Clone, Copy, Default)]
struct CachedWorkTile {
    tag: u32,
    workable: bool,
    resource_value: f64,
    yields: Yields,
}

struct SettlementWorkCache {
    tag: u32,
    rules_ptr: usize,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    grid_weak: Option<crate::world::TileGridWeak>,
    tiles_state_id: u64,
    wonder_adj_on: bool,
    russia_tundra_on: bool,
    entries: Vec<CachedWorkTile>,
}

const WORK_CACHE_POOL_CAP: usize = 8;

impl Default for SettlementWorkCache {
    fn default() -> Self {
        Self {
            tag: 0,
            rules_ptr: 0,
            rules_weak: std::sync::Weak::new(),
            grid_weak: None,
            tiles_state_id: 0,
            wonder_adj_on: false,
            russia_tundra_on: false,
            entries: Vec::new(),
        }
    }
}

impl SettlementWorkCache {
    fn bump_tag(&mut self, tile_count: usize) {
        if self.entries.len() != tile_count {
            self.entries.clear();
            self.entries.resize(tile_count, CachedWorkTile::default());
            self.tag = 1;
            return;
        }
        self.tag = self.tag.wrapping_add(1);
        if self.tag == 0 {
            for e in &mut self.entries {
                e.tag = 0;
            }
            self.tag = 1;
        }
    }

    fn prepare(&mut self, g: &Game, wonder_adj_on: bool, russia_tundra_on: bool) {
        let tile_count = g.map.tiles.len();
        let cur_rules_ptr = Arc::as_ptr(&g.rules) as usize;
        let cur_state_id = g.map.tiles.state_id();
        let same_mode = self.rules_ptr == cur_rules_ptr
            && self.rules_weak.strong_count() > 0
            && self.wonder_adj_on == wonder_adj_on
            && self.russia_tundra_on == russia_tundra_on
            && self.entries.len() == tile_count
            && cur_state_id != 0
            && self.tiles_state_id != 0;
        if same_mode {
            if self.tiles_state_id == cur_state_id
                && self
                    .grid_weak
                    .as_ref()
                    .is_some_and(|gw| gw.matches(&g.map.tiles))
            {
                return;
            }
            if self
                .grid_weak
                .as_ref()
                .is_some_and(|gw| gw.same_shape(&g.map.tiles))
            {
                if let Some(writes) = g.map.tiles.single_writes_since_state(self.tiles_state_id) {
                    if writes.len() <= 128 {
                        let adj = g.map.cached_neighbor_indices();
                        for &(_, _, pos_opt) in writes {
                            let Some(pos) = pos_opt else {
                                continue;
                            };
                            if let Some(idx) = g.map.tiles.index_of(pos) {
                                self.entries[idx].tag = 0;
                                let fallback_nbrs;
                                let nbrs = match adj {
                                    Some(a) => a[idx].as_slice(),
                                    None => {
                                        fallback_nbrs = g.map.neighbor_indices(idx);
                                        fallback_nbrs.as_slice()
                                    }
                                };
                                for &nb in nbrs {
                                    self.entries[nb as usize].tag = 0;
                                }
                            }
                        }
                        self.grid_weak = Some(g.map.tiles.weak_token());
                        self.tiles_state_id = cur_state_id;
                        return;
                    }
                }
            }
        }
        self.rules_ptr = cur_rules_ptr;
        self.rules_weak = Arc::downgrade(&g.rules);
        self.grid_weak = Some(g.map.tiles.weak_token());
        self.tiles_state_id = cur_state_id;
        self.wonder_adj_on = wonder_adj_on;
        self.russia_tundra_on = russia_tundra_on;
        self.bump_tag(tile_count);
    }

    fn with_for<R>(
        g: &Game,
        wonder_adj_on: bool,
        russia_tundra_on: bool,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let cur_rules_ptr = Arc::as_ptr(&g.rules) as usize;
        let cur_state_id = g.map.tiles.state_id();
        WORK_CACHE_POOL.with(|cell| match cell.try_borrow_mut() {
            Ok(mut pool) => {
                let pos = if cur_state_id != 0 {
                    pool.iter()
                        .position(|c| {
                            c.rules_ptr == cur_rules_ptr
                                && c.tiles_state_id == cur_state_id
                                && c.wonder_adj_on == wonder_adj_on
                                && c.russia_tundra_on == russia_tundra_on
                                && c.grid_weak
                                    .as_ref()
                                    .is_some_and(|gw| gw.matches(&g.map.tiles))
                        })
                        .or_else(|| {
                            pool.iter().position(|c| {
                                c.rules_ptr == cur_rules_ptr
                                    && c.wonder_adj_on == wonder_adj_on
                                    && c.russia_tundra_on == russia_tundra_on
                                    && c.tiles_state_id != 0
                                    && c.grid_weak
                                        .as_ref()
                                        .is_some_and(|gw| gw.same_shape(&g.map.tiles))
                                    && g.map
                                        .tiles
                                        .single_writes_since_state(c.tiles_state_id)
                                        .is_some_and(|w| w.len() <= 128)
                            })
                        })
                } else {
                    None
                };
                if let Some(idx) = pos {
                    if idx != 0 {
                        pool[..=idx].rotate_right(1);
                    }
                } else if pool.len() < WORK_CACHE_POOL_CAP {
                    pool.insert(0, Self::default());
                } else {
                    pool.rotate_right(1);
                }
                let cache = &mut pool[0];
                cache.prepare(g, wonder_adj_on, russia_tundra_on);
                f(cache)
            }
            Err(_) => {
                let mut fallback = Self::default();
                fallback.prepare(g, wonder_adj_on, russia_tundra_on);
                f(&mut fallback)
            }
        })
    }
}

struct ForecastScratch {
    candidates: Vec<SettlementWorkTile>,
    beam: Vec<(u32, SettlementForecastState)>,
    prev_beam: Vec<(u32, SettlementForecastState)>,
    next_states: Vec<(u32, SettlementForecastState)>,
    next_keys: Vec<(f64, u32, u16)>,
    fast_keys: Vec<(f64, u32, u16, u16)>,
}

type SettleValueScan<'a> = (
    &'a SiteThreats<'a>,
    Option<i32>,
    f64,
    FlatDist,
    Option<usize>,
);

impl ForecastScratch {
    const fn new() -> Self {
        Self {
            candidates: Vec::new(),
            beam: Vec::new(),
            prev_beam: Vec::new(),
            next_states: Vec::new(),
            next_keys: Vec::new(),
            fast_keys: Vec::new(),
        }
    }
}

thread_local! {
    static FORECAST_SCRATCH: std::cell::RefCell<ForecastScratch> =
        const { std::cell::RefCell::new(ForecastScratch::new()) };
    static WORK_CACHE_POOL: std::cell::RefCell<Vec<SettlementWorkCache>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Compact summary of the settlement growth forecast for the hot static-value
/// path without allocating `worked: Vec<SettlementWorkTile>`.
#[derive(Clone, Copy, Default)]
struct SettlementGrowthSummary {
    score: f64,
    turns_to_four: Option<f64>,
    reached_population: usize,
    dependable_jobs: f64,
}

/// Pre-filtered threat unit for one immutable settlement scan.
#[derive(Clone)]
struct SiteThreatUnit<'a> {
    unit: &'a crate::game::Unit,
    pos: Pos,
    at_war: bool,
    is_sea: bool,
    is_barb_recon: bool,
    capture_reach: i32,
    attack_range: i32,
    approach_range: i32,
    site_max_r: i32,
    effective_strength: std::cell::Cell<Option<f64>>,
}

/// One immutable settlement scan. Keep roster order so even the order
/// of floating point additions is the same as for a single site.
pub(super) struct SiteThreats<'a> {
    units: Vec<SiteThreatUnit<'a>>,
    posts: Vec<(Pos, f64)>,
    /// Per-row bitmask of `units` whose `site_max_r` reaches row `r` (for flat
    /// `Cylinder`/`Rectangle` maps with `height <= 128` and `units.len() <= 64`).
    unit_row_masks: Vec<u64>,
    /// Per-row bitmask of `posts` within radius 3 of row `r`.
    post_row_masks: Vec<u64>,
    support: Vec<Pos>,
    barb_posts: Vec<Pos>,
    own_land_military: Vec<(Pos, i32)>,
    has_foreign_major_cities: bool,
    is_menelik: bool,
    has_closed_camp_stalls: bool,
    contested_active: bool,
    narrows_pass_tbl: Option<Arc<super::chokepoints::RulesPassableTable>>,
    border_queries: std::cell::Cell<u32>,
    foreign_border_counts: std::cell::OnceCell<Arc<Vec<u8>>>,
    early_rival_cities: Vec<Pos>,
    napoleon_unfriendly_cities: Vec<(Pos, f64)>,
}

enum SettlementRiskRead<'a> {
    Sites {
        threats: &'a SiteThreats<'a>,
        discount_support: bool,
        flat_dist: Option<FlatDist>,
        pos_idx: Option<usize>,
    },
    Route {
        discount_support: bool,
    },
    NativeScoutRetreat,
    /// The retreat read without the soldiers of a person at peace: what is
    /// left when only units we are at war with count. See
    /// `advanced/person_units_threaten_civilians.rs`.
    RetreatFromWarOnly,
}

impl AdvancedAi {
    /// Native only: the standalone Maya economy does not model the Mutal
    /// modifiers. The current Palace, not a capital lost to conquest, is
    /// the centre of the host's `REQUIREMENT_PLOT_NEAR_CAPITAL`.
    pub(super) fn native_maya_capital(g: &Game, pid: usize) -> Option<Pos> {
        if g.players.get(pid)?.civ != "Maya" {
            return None;
        }
        g.observed_city_palaces
            .iter()
            .filter(|(_, current)| **current)
            .filter_map(|(id, _)| g.cities.get(id))
            .find(|city| city.owner == pid)
            .map(|city| city.pos)
    }

    pub(super) fn native_maya_ring_credit(g: &Game, capital: Pos, site: Pos) -> f64 {
        if (1..=MAYA_CAPITAL_RING).contains(&g.wdist_capped(capital, site, MAYA_CAPITAL_RING)) {
            MAYA_CAPITAL_RING_CREDIT
        } else {
            0.0
        }
    }

    #[cfg(test)]
    pub(super) fn settlement_base_housing(g: &Game, pid: usize, pos: Pos) -> f64 {
        let (fresh, coastal) = g.city_site_water(pid, pos);
        if fresh {
            5.0
        } else if coastal {
            3.0
        } else {
            2.0
        }
    }

    fn settlement_output_value(total: Yields, population: usize) -> f64 {
        let surplus = total.food - 2.0 * population as f64;
        total.production * 2.6
            + total.gold * 0.75
            + total.science * 1.35
            + total.culture * 1.35
            + total.faith * 0.5
            + surplus.max(0.0) * 2.8
            - (-surplus).max(0.0) * 8.0
            // Population itself supplies science/culture and district capacity.
            // Faster growth therefore has value even when the worked yields tie.
            + population as f64 * 1.1
    }

    #[inline]
    fn settlement_forecast_rank_with_output(
        elapsed: f64,
        accumulated: f64,
        reached_population: usize,
        horizon: f64,
        output: f64,
    ) -> f64 {
        let remaining = (horizon - elapsed).max(0.0);
        accumulated + remaining * output * 1.05 + reached_population as f64 * 12.0
    }

    /// Forecast which four plots a new city can actually work while growing.
    ///
    /// The old score summed all nineteen plots in two rings, then added the three
    /// best Food values. That treats a population-one settlement as if it works an
    /// entire district immediately and double-counts its center. This model follows
    /// the real bottleneck instead: the free center plus the first, second, third,
    /// and fourth citizen jobs, chosen from the first two rings. First-ring plots
    /// are available immediately; ring two enters only after a short border-growth
    /// delay. Food pays consumption and the engine's exact growth thresholds and
    /// housing bands decide when later jobs begin contributing.
    #[cfg(test)]
    pub(super) fn settlement_growth_forecast(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
    ) -> SettlementGrowthForecast {
        let positions = g.wdisk(pos, 2);
        self.settlement_growth_forecast_from_positions(g, pid, pos, &positions)
    }

    /// Only the free center changes on founding. Keep the caller's tile
    /// reader so the full forecast still sees nearby natural wonders.
    fn founding_yields(
        mut tile: crate::world::Tile,
        read: impl FnOnce(&crate::world::Tile) -> Yields,
    ) -> Yields {
        Game::prepare_city_center(&mut tile);
        let mut center = read(&tile);
        center.food = center.food.max(2.0);
        center.production = center.production.max(1.0);
        center
    }

    #[cfg(test)]
    pub(super) fn settlement_growth_forecast_from_positions(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        positions: &[Pos],
    ) -> SettlementGrowthForecast {
        let housing = Self::settlement_base_housing(g, pid, pos);
        let mut worked = Vec::new();
        let flat_dist = FlatDist::of(&g.map);
        let summary = SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            self.settlement_growth_forecast_core(
                g,
                pid,
                pos,
                positions,
                housing,
                flat_dist,
                rules_tbl,
                None,
                Some(&mut worked),
            )
        });
        SettlementGrowthForecast {
            score: summary.score,
            worked,
            turns_to_four: summary.turns_to_four,
            reached_population: summary.reached_population,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn settlement_growth_forecast_summary_indexed(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        precomputed_rings: Option<&[i32]>,
        housing: f64,
        flat_dist: FlatDist,
        rules_tbl: &SettlementRulesTable,
        work_cache: Option<&mut SettlementWorkCache>,
        wonder_prox: Option<&super::settling::BoardWonderProximity>,
        scratch: &mut ForecastScratch,
    ) -> SettlementGrowthSummary {
        self.settlement_growth_forecast_core_indexed(
            g,
            pid,
            pos,
            center_idx,
            positions_indexed,
            precomputed_rings,
            housing,
            flat_dist,
            rules_tbl,
            work_cache,
            wonder_prox,
            None,
            scratch,
        )
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn settlement_growth_forecast_core(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        positions: &[Pos],
        housing: f64,
        flat_dist: FlatDist,
        rules_tbl: &SettlementRulesTable,
        work_cache: Option<&mut SettlementWorkCache>,
        worked_out: Option<&mut Vec<SettlementWorkTile>>,
    ) -> SettlementGrowthSummary {
        let mut stack_buf = [(Pos::default(), 0usize); 37];
        let mut stack_len = 0usize;
        let mut overflow_buf: Vec<(Pos, usize)> = Vec::new();
        for &work in positions {
            if work == pos {
                continue;
            }
            let Some(idx) = g.map.tiles.index_of(work) else {
                continue;
            };
            if overflow_buf.is_empty() && stack_len < stack_buf.len() {
                stack_buf[stack_len] = (work, idx);
                stack_len += 1;
            } else {
                if overflow_buf.is_empty() {
                    overflow_buf.reserve(positions.len());
                    overflow_buf.extend_from_slice(&stack_buf[..stack_len]);
                }
                overflow_buf.push((work, idx));
            }
        }
        let indexed = if overflow_buf.is_empty() {
            &stack_buf[..stack_len]
        } else {
            overflow_buf.as_slice()
        };
        FORECAST_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            self.settlement_growth_forecast_core_indexed(
                g,
                pid,
                pos,
                g.map.tiles.index_of(pos),
                indexed,
                None,
                housing,
                flat_dist,
                rules_tbl,
                work_cache,
                None,
                worked_out,
                &mut scratch,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn settlement_growth_forecast_core_indexed(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        precomputed_rings: Option<&[i32]>,
        housing: f64,
        flat_dist: FlatDist,
        rules_tbl: &SettlementRulesTable,
        mut work_cache: Option<&mut SettlementWorkCache>,
        wonder_prox: Option<&super::settling::BoardWonderProximity>,
        mut worked_out: Option<&mut Vec<SettlementWorkTile>>,
        scratch: &mut ForecastScratch,
    ) -> SettlementGrowthSummary {
        let map_tiles = g.map.tiles.values().as_slice();
        let tile = match center_idx {
            Some(idx) => &map_tiles[idx],
            None => &g.map.tiles[&pos],
        };
        let mut center = Self::founding_yields(*tile, |t| match center_idx {
            Some(idx) => {
                self.site_work_yields_indexed(g, idx, t, map_tiles, rules_tbl, wonder_prox)
            }
            None => self.site_work_yields(g, pos, t),
        });
        center.add(self.mother_russia_tile_yields(g, pid, tile));
        center.add(g.desert_center_yields(pid, pos));

        let candidates = &mut scratch.candidates;
        let beam = &mut scratch.beam;
        let prev_beam = &mut scratch.prev_beam;
        let next_states = &mut scratch.next_states;
        let next_keys = &mut scratch.next_keys;
        let fast_keys = &mut scratch.fast_keys;
        candidates.clear();
        for (slot_i, &(work, idx)) in positions_indexed.iter().enumerate() {
            if work == pos {
                continue;
            }
            if let Some(cache) = work_cache.as_deref_mut() {
                let entry = &mut cache.entries[idx];
                if entry.tag != cache.tag {
                    let tile = &map_tiles[idx];
                    let workable = tile.owner_city.is_none()
                        && rules_tbl.is_passable(tile)
                        && tile.district.is_none()
                        && tile.district_foundation.is_none()
                        && tile.wonder.is_none()
                        && !tile.improvement.is_some_and(|improvement| {
                            rules_tbl.is_unworkable_improvement(improvement)
                        });
                    if workable {
                        let resource_value = tile
                            .resource
                            .map_or(0.0, |resource| rules_tbl.resource_val(resource));
                        let mut paid = self.site_work_yields_indexed(
                            g,
                            idx,
                            tile,
                            map_tiles,
                            rules_tbl,
                            wonder_prox,
                        );
                        // `russia-settles-the-tundra`: zero with the gene off and
                        // for any other civilization.
                        paid.add(self.mother_russia_tile_yields(g, pid, tile));
                        *entry = CachedWorkTile {
                            tag: cache.tag,
                            workable: true,
                            resource_value,
                            yields: paid,
                        };
                    } else {
                        entry.tag = cache.tag;
                        entry.workable = false;
                    }
                }
                if !entry.workable {
                    continue;
                }
                let ring = match precomputed_rings {
                    Some(rings) => rings[slot_i],
                    None => flat_dist.dist(g, pos, work),
                };
                candidates.push(SettlementWorkTile {
                    pos: work,
                    ring,
                    yields: entry.yields,
                    resource_value: entry.resource_value,
                });
                continue;
            }
            let tile = &map_tiles[idx];
            if tile.owner_city.is_some()
                || !rules_tbl.is_passable(tile)
                || tile.district.is_some()
                || tile.district_foundation.is_some()
                || tile.wonder.is_some()
                || tile
                    .improvement
                    .is_some_and(|improvement| rules_tbl.is_unworkable_improvement(improvement))
            {
                continue;
            }
            let resource_value = tile
                .resource
                .map_or(0.0, |resource| rules_tbl.resource_val(resource));
            let mut paid =
                self.site_work_yields_indexed(g, idx, tile, map_tiles, rules_tbl, wonder_prox);
            // `russia-settles-the-tundra`: zero with the gene off and
            // for any other civilization.
            paid.add(self.mother_russia_tile_yields(g, pid, tile));
            let ring = match precomputed_rings {
                Some(rings) => rings[slot_i],
                None => flat_dist.dist(g, pos, work),
            };
            candidates.push(SettlementWorkTile {
                pos: work,
                ring,
                yields: paid,
                resource_value,
            });
        }
        if candidates.len() <= 24 {
            sort_small_by(candidates, |a, b| (a.ring, a.pos).cmp(&(b.ring, b.pos)));
        } else {
            candidates.sort_by_key_shared(|tile| (tile.ring, tile.pos));
        }
        if candidates.is_empty() {
            return SettlementGrowthSummary {
                score: Self::settlement_output_value(center, 1) - 20.0,
                turns_to_four: None,
                reached_population: 1,
                dependable_jobs: 0.0,
            };
        }
        debug_assert!(candidates.len() <= u16::MAX as usize);

        let horizon = g.standard_duration(SETTLEMENT_FORECAST_HORIZON) as f64;
        let ring_two_at = g.standard_duration(SETTLEMENT_SECOND_RING_DELAY) as f64;
        let ring_one_len = candidates.partition_point(|tile| tile.ring < 2);
        let use_mask = candidates.len() <= 32;
        let use_packed = candidates.len() <= 255;
        beam.clear();
        beam.push((
            0u32,
            SettlementForecastState {
                selected: [0; SETTLEMENT_FORECAST_POPULATION],
                selected_len: 0,
                total: center,
                elapsed: 0.0,
                accumulated: 0.0,
                reached_population: 0,
                reached_four_at: None,
            },
        ));
        // The best finished state so far, by the order `Iterator::max_by`
        // would pick it from every finished state in the order they finish
        // (a later equal one wins), without keeping the others.
        let mut best: Option<SettlementForecastState> = None;
        let mut best_acc = f64::NEG_INFINITY;
        #[inline]
        fn finish(
            best: &mut Option<SettlementForecastState>,
            best_acc: &mut f64,
            state: SettlementForecastState,
        ) {
            let keep = best.as_ref().is_some_and(|kept| {
                kept.accumulated
                    .total_cmp(&state.accumulated)
                    .then_with(|| {
                        state.selected[..state.selected_len]
                            .cmp(&kept.selected[..kept.selected_len])
                    })
                    .is_gt()
            });
            if !keep {
                *best_acc = state.accumulated;
                *best = Some(state);
            }
        }

        // Stop at the last job. Another expansion with no candidates would
        // drain the entire beam, losing even the free center. The final
        // integration below pays the jobs we found through the horizon.
        for population in 1..=SETTLEMENT_FORECAST_POPULATION.min(candidates.len()) {
            let growth_cost = if population < SETTLEMENT_FORECAST_POPULATION {
                g.growth_cost(population as i32)
            } else {
                0.0
            };
            let housing_mult = Game::housing_growth_mult(housing - population as f64);
            let is_last_pop = population == SETTLEMENT_FORECAST_POPULATION;
            if use_mask {
                prev_beam.clear();
                std::mem::swap(beam, prev_beam);
                fast_keys.clear();
                for (parent_i, (selected_mask, state)) in prev_beam.iter_mut().enumerate() {
                    if state.elapsed >= horizon - 1e-9 {
                        finish(&mut best, &mut best_acc, *state);
                        continue;
                    }
                    if state.elapsed + 1e-9 < ring_two_at && candidates[population - 1].ring == 2 {
                        let output = Self::settlement_output_value(state.total, population);
                        state.accumulated += (ring_two_at - state.elapsed) * output;
                        state.elapsed = ring_two_at;
                    }
                    let active_candidates = if state.elapsed + 1e-9 < ring_two_at {
                        &candidates[..ring_one_len]
                    } else {
                        candidates.as_slice()
                    };
                    let remaining = (horizon - state.elapsed).max(0.0);
                    let active_len = active_candidates.len();
                    let all_mask = if active_len == 32 {
                        u32::MAX
                    } else {
                        (1u32 << active_len) - 1
                    };
                    let mut avail = (!*selected_mask) & all_mask;
                    if is_last_pop {
                        while avail != 0 {
                            let index = avail.trailing_zeros() as usize;
                            avail &= avail - 1;
                            let tile = &active_candidates[index];
                            let mut total = state.total;
                            total.add(tile.yields);
                            let output = Self::settlement_output_value(total, population);
                            let acc = state.accumulated + remaining * output;
                            if best.is_none() || acc.total_cmp(&best_acc).is_ge() {
                                let mut branch = *state;
                                branch.selected[branch.selected_len] = index;
                                branch.selected_len += 1;
                                branch.total = total;
                                branch.reached_population = population;
                                branch.reached_four_at = Some(branch.elapsed);
                                branch.accumulated = acc;
                                branch.elapsed = horizon;
                                finish(&mut best, &mut best_acc, branch);
                            }
                        }
                        continue;
                    }
                    while avail != 0 {
                        let index = avail.trailing_zeros() as usize;
                        avail &= avail - 1;
                        let tile = &active_candidates[index];
                        let mut total = state.total;
                        total.add(tile.yields);
                        let output = Self::settlement_output_value(total, population);
                        let surplus = total.food - 2.0 * population as f64;
                        let growth_rate = surplus.max(0.0) * housing_mult;
                        let growth_turns = if growth_rate > 1e-9 {
                            growth_cost / growth_rate
                        } else {
                            f64::INFINITY
                        };
                        let duration = growth_turns.min(remaining);
                        let acc = state.accumulated + duration * output;
                        let elapsed = state.elapsed + duration;
                        if growth_turns <= remaining + 1e-9 {
                            let rank = Self::settlement_forecast_rank_with_output(
                                elapsed, acc, population, horizon, output,
                            );
                            let mut sel = state.selected;
                            sel[state.selected_len] = index;
                            let sel_pack = u32::from_be_bytes([
                                sel[0] as u8,
                                sel[1] as u8,
                                sel[2] as u8,
                                sel[3] as u8,
                            ]);
                            fast_keys.push((rank, sel_pack, parent_i as u16, index as u16));
                        } else if best.is_none() || acc.total_cmp(&best_acc).is_ge() {
                            let mut branch = *state;
                            branch.selected[branch.selected_len] = index;
                            branch.selected_len += 1;
                            branch.total = total;
                            branch.reached_population = population;
                            branch.accumulated = acc;
                            branch.elapsed = elapsed;
                            finish(&mut best, &mut best_acc, branch);
                        }
                    }
                }
                if fast_keys.is_empty() {
                    break;
                }
                let mut key_order =
                    |&(left_rank, left_pack, _, _): &(f64, u32, u16, u16),
                     &(right_rank, right_pack, _, _): &(f64, u32, u16, u16)| {
                        right_rank
                            .total_cmp(&left_rank)
                            .then_with(|| left_pack.cmp(&right_pack))
                    };
                if fast_keys.len() > SETTLEMENT_FORECAST_BEAM {
                    fast_keys.select_nth_unstable_by(SETTLEMENT_FORECAST_BEAM - 1, &mut key_order);
                    fast_keys.truncate(SETTLEMENT_FORECAST_BEAM);
                }
                sort_small_by(fast_keys, &mut key_order);
                for &(_, _, parent_i, tile_i) in fast_keys.iter() {
                    let (selected_mask, state) = prev_beam[parent_i as usize];
                    let index = tile_i as usize;
                    let remaining = (horizon - state.elapsed).max(0.0);
                    let tile = &candidates[index];
                    let mut total = state.total;
                    total.add(tile.yields);
                    let output = Self::settlement_output_value(total, population);
                    let surplus = total.food - 2.0 * population as f64;
                    let growth_rate = surplus.max(0.0) * housing_mult;
                    let growth_turns = if growth_rate > 1e-9 {
                        growth_cost / growth_rate
                    } else {
                        f64::INFINITY
                    };
                    let duration = growth_turns.min(remaining);
                    let acc = state.accumulated + duration * output;
                    let elapsed = state.elapsed + duration;
                    let mut branch = state;
                    branch.selected[branch.selected_len] = index;
                    branch.selected_len += 1;
                    branch.total = total;
                    branch.reached_population = population;
                    branch.accumulated = acc;
                    branch.elapsed = elapsed;
                    beam.push((selected_mask | (1u32 << index), branch));
                }
                continue;
            }
            next_states.clear();
            next_keys.clear();
            for (_, mut state) in beam.drain(..) {
                if state.elapsed >= horizon - 1e-9 {
                    finish(&mut best, &mut best_acc, state);
                    continue;
                }
                // In ring order the next job can only be in ring two once
                // every first-ring job is taken. Accrue the output we have
                // while the new citizen waits for the border to expand.
                if state.elapsed + 1e-9 < ring_two_at && candidates[population - 1].ring == 2 {
                    let output = Self::settlement_output_value(state.total, population);
                    state.accumulated += (ring_two_at - state.elapsed) * output;
                    state.elapsed = ring_two_at;
                }
                let active_candidates = if state.elapsed + 1e-9 < ring_two_at {
                    &candidates[..ring_one_len]
                } else {
                    candidates.as_slice()
                };
                let remaining = (horizon - state.elapsed).max(0.0);
                for (index, tile) in active_candidates.iter().enumerate() {
                    if state.selected[..state.selected_len].contains(&index) {
                        continue;
                    }
                    if is_last_pop {
                        let mut total = state.total;
                        total.add(tile.yields);
                        let output = Self::settlement_output_value(total, population);
                        let acc = state.accumulated + remaining * output;
                        if best.is_none() || acc.total_cmp(&best_acc).is_ge() {
                            let mut branch = state;
                            branch.selected[branch.selected_len] = index;
                            branch.selected_len += 1;
                            branch.total = total;
                            branch.reached_population = population;
                            branch.reached_four_at = Some(branch.elapsed);
                            branch.accumulated = acc;
                            branch.elapsed = horizon;
                            finish(&mut best, &mut best_acc, branch);
                        }
                        continue;
                    }
                    let mut total = state.total;
                    total.add(tile.yields);
                    let output = Self::settlement_output_value(total, population);
                    let surplus = total.food - 2.0 * population as f64;
                    let growth_rate = surplus.max(0.0) * housing_mult;
                    let growth_turns = if growth_rate > 1e-9 {
                        growth_cost / growth_rate
                    } else {
                        f64::INFINITY
                    };
                    let duration = growth_turns.min(remaining);
                    let acc = state.accumulated + duration * output;
                    let elapsed = state.elapsed + duration;
                    if growth_turns <= remaining + 1e-9 {
                        let mut branch = state;
                        branch.selected[branch.selected_len] = index;
                        branch.selected_len += 1;
                        branch.total = total;
                        branch.reached_population = population;
                        branch.accumulated = acc;
                        branch.elapsed = elapsed;
                        let rank = Self::settlement_forecast_rank_with_output(
                            elapsed, acc, population, horizon, output,
                        );
                        let sel_pack = if use_packed {
                            u32::from_be_bytes([
                                branch.selected[0] as u8,
                                branch.selected[1] as u8,
                                branch.selected[2] as u8,
                                branch.selected[3] as u8,
                            ])
                        } else {
                            0
                        };
                        let state_idx = next_states.len() as u16;
                        next_states.push((0, branch));
                        next_keys.push((rank, sel_pack, state_idx));
                    } else if best.is_none() || acc.total_cmp(&best_acc).is_ge() {
                        let mut branch = state;
                        branch.selected[branch.selected_len] = index;
                        branch.selected_len += 1;
                        branch.total = total;
                        branch.reached_population = population;
                        branch.accumulated = acc;
                        branch.elapsed = elapsed;
                        finish(&mut best, &mut best_acc, branch);
                    }
                }
            }
            if next_keys.is_empty() {
                break;
            }
            if use_packed {
                let mut key_order =
                    |&(left_rank, left_pack, _): &(f64, u32, u16),
                     &(right_rank, right_pack, _): &(f64, u32, u16)| {
                        right_rank
                            .total_cmp(&left_rank)
                            .then_with(|| left_pack.cmp(&right_pack))
                    };
                if next_keys.len() > SETTLEMENT_FORECAST_BEAM {
                    next_keys.select_nth_unstable_by(SETTLEMENT_FORECAST_BEAM - 1, &mut key_order);
                    next_keys.truncate(SETTLEMENT_FORECAST_BEAM);
                }
                sort_small_by(next_keys, &mut key_order);
            } else {
                let mut key_order =
                    |&(left_rank, _, li): &(f64, u32, u16),
                     &(right_rank, _, ri): &(f64, u32, u16)| {
                        let left = &next_states[li as usize].1;
                        let right = &next_states[ri as usize].1;
                        right_rank.total_cmp(&left_rank).then_with(|| {
                            left.selected[..left.selected_len]
                                .cmp(&right.selected[..right.selected_len])
                        })
                    };
                if next_keys.len() > SETTLEMENT_FORECAST_BEAM {
                    next_keys.select_nth_unstable_by(SETTLEMENT_FORECAST_BEAM - 1, &mut key_order);
                    next_keys.truncate(SETTLEMENT_FORECAST_BEAM);
                }
                sort_small_by(next_keys, &mut key_order);
            }
            for &(_, _, idx) in next_keys.iter() {
                beam.push(next_states[idx as usize]);
            }
        }
        for (_, mut state) in beam.drain(..) {
            let output =
                Self::settlement_output_value(state.total, state.reached_population.max(1));
            state.accumulated += (horizon - state.elapsed).max(0.0) * output;
            state.elapsed = horizon;
            finish(&mut best, &mut best_acc, state);
        }
        let Some(best) = best else {
            return SettlementGrowthSummary::default();
        };
        let selected = &best.selected[..best.selected_len];
        let mut resource_value = 0.0;
        let mut dependable_jobs = 0usize;
        if let Some(worked) = worked_out.as_deref_mut() {
            worked.clear();
            worked.reserve(selected.len());
        }
        for (index, &candidate_idx) in selected.iter().enumerate() {
            let tile = candidates[candidate_idx];
            resource_value += tile.resource_value * (1.0 - index as f64 * 0.14);
            if tile.yields.food >= 2.0 || tile.yields.production >= 2.0 {
                dependable_jobs += 1;
            }
            if let Some(worked) = worked_out.as_deref_mut() {
                worked.push(tile);
            }
        }
        let reached_population = best.reached_population.max(1);
        let growth_failure = SETTLEMENT_FORECAST_POPULATION.saturating_sub(reached_population);
        SettlementGrowthSummary {
            // Convert the forty-turn output integral back to the scale used by
            // `settle_sites`, then make failure to reach useful population explicit.
            score: best.accumulated / horizon.max(1.0) * 5.0
                + resource_value
                + reached_population as f64 * 3.0
                - growth_failure as f64 * 12.0,
            turns_to_four: best.reached_four_at,
            reached_population,
            dependable_jobs: dependable_jobs as f64,
        }
    }

    pub(super) fn settlement_adjacency_value_from_positions(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        positions: &[Pos],
        plots: &mut PlotAdjacencies,
    ) -> f64 {
        if !self.adjacency_site_planning {
            return 0.0;
        }
        let potential = g.settlement_adjacency_summary_from_positions(pid, pos, positions, plots);
        (Self::settlement_yield_value(potential) * 0.5).min(24.0)
    }

    fn settlement_adjacency_value_from_indexed(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        plots: &mut PlotAdjacencies,
    ) -> f64 {
        if !self.adjacency_site_planning {
            return 0.0;
        }
        let potential = g.settlement_adjacency_summary_from_indexed(
            pid,
            pos,
            center_idx,
            positions_indexed,
            plots,
        );
        (Self::settlement_yield_value(potential) * 0.5).min(24.0)
    }

    /// What a settlement scan pays for one point of each yield.
    ///
    /// One vector, four readers: the prefilter's own tile score, the adjacency
    /// projection it is compared against, the frozen legacy site value, and
    /// the wonder-site projection in `wonder_sites.rs`. They were four
    /// hand-copied literals, which is the shape where a re-weighting lands on
    /// three of four scans and the ranking quietly stops agreeing with the
    /// score it is a prefilter for.
    const SETTLEMENT_YIELD_WEIGHTS: Yields = Yields {
        food: 2.0,
        production: 2.2,
        gold: 0.7,
        science: 1.2,
        culture: 1.2,
        faith: 0.4,
    };

    /// `yields` priced at [`AdvancedAi::SETTLEMENT_YIELD_WEIGHTS`], summed in
    /// the order the four copies summed it — a settle ranking is decided on
    /// hundredths, so the association is part of the answer.
    pub(super) fn settlement_yield_value(yields: Yields) -> f64 {
        let weights = Self::SETTLEMENT_YIELD_WEIGHTS;
        yields.food * weights.food
            + yields.production * weights.production
            + yields.gold * weights.gold
            + yields.science * weights.science
            + yields.culture * weights.culture
            + yields.faith * weights.faith
    }

    pub(super) const PREFILTER_CENTER_WEIGHT: f64 = 1.5;

    /// Order a global candidate scan before invoking the full growth,
    /// adjacency, and safety model. This deliberately uses only local yields
    /// and resources, so it is cheap and cannot observe hidden state.
    #[cfg(test)]
    pub(super) fn settlement_prefilter_score(g: &Game, pid: usize, pos: Pos) -> f64 {
        let Some(index) = g.map.tiles.index_of(pos) else {
            return 0.0;
        };
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            Self::settlement_prefilter_score_with_table(g, pid, pos, index, rules_tbl)
        })
    }

    pub(super) fn settlement_prefilter_score_with_table(
        g: &Game,
        pid: usize,
        pos: Pos,
        index: usize,
        rules_tbl: &SettlementRulesTable,
    ) -> f64 {
        let value_of = |tile: &crate::world::Tile, yields: Yields| {
            let resource = tile
                .resource
                .map_or(0.0, |resource| rules_tbl.resource_val(resource));
            Self::settlement_yield_value(yields) + resource
        };
        let tiles = g.map.tiles.values().as_slice();
        let tile = &tiles[index];
        let mut center = Self::founding_yields(*tile, |t| g.rules.tile_yields(t));
        center.add(g.desert_center_yields(pid, pos));
        let mut value = Self::PREFILTER_CENTER_WEIGHT * value_of(tile, center);
        let (fresh, coastal) = g.city_site_water(pid, pos);
        for &neighbor_index in g.map.neighbor_indices(index).as_slice() {
            let tile = &tiles[neighbor_index as usize];
            value += value_of(tile, g.rules.tile_yields(tile));
        }
        value
            + if fresh {
                14.0
            } else if coastal {
                6.0
            } else {
                -5.0
            }
    }

    /// Menelik converts 15% of a hill city's Faith to Science and another
    /// 15% to Culture. Price the future dividend where the host identifies
    /// Menelik and confirms a freshwater hill, after the capital exists.
    /// This is a modest site premium, not a grant of either yield in the
    /// engine. Old summaries and non-native games do not get the bonus.
    pub(super) fn menelik_hill_site_credit(g: &Game, pid: usize, pos: Pos) -> f64 {
        const HILL_FAITH_DIVIDEND: f64 = 12.0;
        if g.players.get(pid).is_none_or(|seat| seat.civ != "Ethiopia")
            || !g
                .observed_leader_types
                .get(&pid)
                .is_some_and(|leader| leader == "LEADER_MENELIK")
            || !g
                .map
                .get(pos)
                .is_some_and(|tile| tile.hills && !g.rules.is_water(tile))
            || g.observed_fresh_water.get(&pos).copied() != Some(true)
            || !g.cities.values().any(|city| city.owner == pid)
        {
            return 0.0;
        }
        HILL_FAITH_DIVIDEND
    }

    /// Compute the portion of the live settlement score that is independent
    /// of the settler's origin and of current unit positions. The caller adds
    /// live safety/support terms after retrieving this value from the atlas.
    pub(super) fn settlement_static_value_uncached(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        PlotAdjacencies::with_scratch_for(g, pid, |plots| {
            self.settlement_static_value_sharing(g, pid, pos, plots)
        })
    }

    /// [`Self::settlement_static_value_uncached`] for one site of a batch
    /// evaluated against the same board: `plots` keeps the district
    /// adjacency the batch's earlier sites already priced (see
    /// `Game::settlement_adjacency_summary_from_positions`).
    fn settlement_static_value_sharing(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        plots: &mut PlotAdjacencies,
    ) -> f64 {
        let mut other_stack = [Pos::default(); 64];
        let mut other_len = 0usize;
        let mut other_overflow: Vec<Pos> = Vec::new();
        for c in g.cities.values() {
            if c.owner != pid && !g.players[c.owner].is_barbarian {
                if other_overflow.is_empty() && other_len < other_stack.len() {
                    other_stack[other_len] = c.pos;
                    other_len += 1;
                } else {
                    if other_overflow.is_empty() {
                        other_overflow.reserve(g.cities.len());
                        other_overflow.extend_from_slice(&other_stack[..other_len]);
                    }
                    other_overflow.push(c.pos);
                }
            }
        }
        let other_cities = if other_overflow.is_empty() {
            &other_stack[..other_len]
        } else {
            other_overflow.as_slice()
        };
        let flat_dist = FlatDist::of(&g.map);
        let wonder_prox = super::settling::board_wonder_proximity(g);
        let mohenjo_daro = g.mohenjo_daro_waters_every_city(pid);
        let wonder_adj_on = self.wonder_adjacent_sites_on();
        let russia_tundra_on = self.russia_settles_the_tundra
            && g.players.get(pid).is_some_and(|seat| seat.civ == "Russia");
        let fresh_water_bonus = if self.fresh_water_prices_the_site {
            12.0
        } else {
            4.0
        };
        let dry_site_adj = match Self::early_city_water_inputs(g, pid) {
            None => 0.0,
            Some(Some(true)) => -6.0,
            Some(_) => -20.0,
        };
        let nusantara_on = self.nusantara_settles_the_shore
            && g.players
                .get(pid)
                .is_some_and(|seat| seat.civ == "Indonesia");
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            SettlementWorkCache::with_for(g, wonder_adj_on, russia_tundra_on, |work_cache| {
                FORECAST_SCRATCH.with(|fcell| {
                    let mut forecast_scratch = fcell.borrow_mut();
                    self.settlement_static_value_sharing_with(
                        g,
                        pid,
                        pos,
                        plots,
                        other_cities,
                        flat_dist,
                        rules_tbl,
                        Some(work_cache),
                        &wonder_prox,
                        mohenjo_daro,
                        fresh_water_bonus,
                        dry_site_adj,
                        nusantara_on,
                        &mut forecast_scratch,
                    )
                })
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn settlement_static_value_sharing_with(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        plots: &mut PlotAdjacencies,
        other_cities: &[Pos],
        flat_dist: FlatDist,
        rules_tbl: &SettlementRulesTable,
        work_cache: Option<&mut SettlementWorkCache>,
        wonder_prox: &super::settling::BoardWonderProximity,
        mohenjo_daro: bool,
        fresh_water_bonus: f64,
        dry_site_adj: f64,
        nusantara_on: bool,
        forecast_scratch: &mut ForecastScratch,
    ) -> f64 {
        let mut indexed_stack = [(Pos::default(), 0usize); 19];
        let mut rings_stack = [0i32; 19];
        let mut indexed_len = 0usize;
        let mut has_rings = false;
        let mut indexed_overflow: Vec<(Pos, usize)> = Vec::new();
        let center_idx: Option<usize>;
        let map_tiles = g.map.tiles.values().as_slice();
        let flat_dense = g.map.sphere().is_none()
            && g.map.tiles.is_complete_dense()
            && g.map.width > 4
            && g.map.height > 4
            && g.map.tiles.slot_slice().len() == (g.map.width * g.map.height) as usize;
        let (ccol, crow) = if flat_dense {
            crate::hex::axial_to_offset(pos.0, pos.1)
        } else {
            (-1, -1)
        };
        if flat_dense
            && crow >= 2
            && crow < g.map.height - 2
            && (ccol >= 2 && ccol < g.map.width - 2)
        {
            let width = g.map.width;
            let slots = g.map.tiles.slot_slice();
            center_idx = Some(slots[(crow * width + ccol) as usize] as usize);
            has_rings = true;
            for &(dq, dr, ring) in &RADIUS2_OFFSETS {
                let q = pos.0 + dq;
                let r = pos.1 + dr;
                let col = q + (r >> 1);
                let idx = slots[(r * width + col) as usize] as usize;
                indexed_stack[indexed_len] = ((q, r), idx);
                rings_stack[indexed_len] = ring;
                indexed_len += 1;
            }
        } else if flat_dense
            && g.map.topology == crate::world::Topology::Cylinder
            && crow >= 2
            && crow < g.map.height - 2
            && ccol >= 0
            && ccol < g.map.width
        {
            let width = g.map.width;
            let slots = g.map.tiles.slot_slice();
            center_idx = Some(slots[(crow * width + ccol) as usize] as usize);
            has_rings = true;
            for &(dq, dr, ring) in &RADIUS2_OFFSETS {
                let q = pos.0 + dq;
                let r = pos.1 + dr;
                let mut col = q + (r >> 1);
                if col < 0 {
                    col += width;
                } else if col >= width {
                    col -= width;
                }
                let idx = slots[(r * width + col) as usize] as usize;
                indexed_stack[indexed_len] = (map_tiles[idx].pos, idx);
                rings_stack[indexed_len] = ring;
                indexed_len += 1;
            }
        } else {
            center_idx = g.map.tiles.index_of(pos);
            let fallback_disk = g.wdisk(pos, 2);
            for &p in &fallback_disk {
                if p == pos {
                    continue;
                }
                let Some(idx) = g.map.tiles.index_of(p) else {
                    continue;
                };
                if indexed_overflow.is_empty() && indexed_len < indexed_stack.len() {
                    indexed_stack[indexed_len] = (p, idx);
                    indexed_len += 1;
                } else {
                    if indexed_overflow.is_empty() {
                        indexed_overflow.reserve(fallback_disk.len());
                        indexed_overflow.extend_from_slice(&indexed_stack[..indexed_len]);
                    }
                    indexed_overflow.push((p, idx));
                }
            }
        }
        let positions_indexed = if indexed_overflow.is_empty() {
            &indexed_stack[..indexed_len]
        } else {
            indexed_overflow.as_slice()
        };
        let precomputed_rings =
            (has_rings && indexed_overflow.is_empty()).then_some(&rings_stack[..indexed_len]);
        let (fresh, coastal) = match center_idx {
            Some(idx) => g.city_site_water_indexed(pos, idx, mohenjo_daro),
            None => g.city_site_water(pid, pos),
        };
        let housing = if fresh {
            5.0
        } else if coastal {
            3.0
        } else {
            2.0
        };
        let forecast = self.settlement_growth_forecast_summary_indexed(
            g,
            pid,
            pos,
            center_idx,
            positions_indexed,
            precomputed_rings,
            housing,
            flat_dist,
            rules_tbl,
            work_cache,
            Some(wonder_prox),
            forecast_scratch,
        );
        let horizon = g.standard_duration(SETTLEMENT_FORECAST_HORIZON) as f64;
        let growth_readiness = forecast.turns_to_four.map_or_else(
            || {
                -4.0 * SETTLEMENT_FORECAST_POPULATION.saturating_sub(forecast.reached_population)
                    as f64
            },
            |turns| 8.0 * (1.0 - turns / horizon.max(1.0)).max(0.0),
        );
        let dependable_jobs = forecast.dependable_jobs;
        let mut value =
            forecast.score + (housing - 2.0) * 4.0 + growth_readiness + dependable_jobs * 0.75;
        value += self.settlement_adjacency_value_from_indexed(
            g,
            pid,
            pos,
            center_idx,
            positions_indexed,
            plots,
        );
        value +=
            self.coastal_city_site_bonus_indexed(g, pos, center_idx, positions_indexed, map_tiles);
        // Match the shortlist's fresh-water credit beyond base housing.
        if fresh {
            debug_assert_eq!(fresh_water_bonus, self.fresh_water_site_bonus(g, pid, pos));
            value += fresh_water_bonus;
        }
        // `nusantara-settles-the-shore`: zero with the gene off and for any
        // other civilization. See `advanced/nusantara_settles_the_shore.rs`.
        if nusantara_on {
            value += self.nusantara_shore_site_bonus(g, pid, pos);
        }
        value += self.wonder_footprint_value_indexed(
            center_idx,
            positions_indexed,
            map_tiles,
            rules_tbl,
            wonder_prox,
        );
        value +=
            self.water_science_wonder_site_value_with_prox(g, pid, pos, center_idx, wonder_prox);
        if !fresh && !coastal {
            debug_assert_eq!(dry_site_adj, Self::early_city_water_adjustment(g, pid, pos));
            value += dry_site_adj;
        }
        if !other_cities.is_empty() {
            let mut enemy_distance = 6;
            for &cpos in other_cities {
                let d = flat_dist.dist_capped(g, pos, cpos, enemy_distance);
                if d < enemy_distance {
                    enemy_distance = d;
                    if enemy_distance == 0 {
                        break;
                    }
                }
            }
            if enemy_distance < 6 {
                value -= (6 - enemy_distance) as f64 * 6.0;
            }
        }
        value
    }

    /// Evaluate static site values, using the persistent pool only for a
    /// sufficiently large miss batch. Every result is returned in input order
    /// and each candidate's arithmetic is independent, so worker scheduling
    /// cannot affect tie-breaking or floating-point reduction order.
    fn settlement_static_values_uncached(
        &self,
        g: &Game,
        pid: usize,
        positions: &[Pos],
    ) -> Vec<(Pos, f64)> {
        let pool = self
            .work_pool
            .as_ref()
            .filter(|pool| pool.threads() > 1 && positions.len() >= 32);
        if let Some(pool) = pool {
            let other_cities: Arc<Vec<Pos>> = Arc::new(
                g.cities
                    .values()
                    .filter(|c| c.owner != pid && !g.players[c.owner].is_barbarian)
                    .map(|c| c.pos)
                    .collect(),
            );
            let active = pool
                .threads()
                .min(positions.len())
                .min(SETTLEMENT_SCORE_MAX_WORKERS);
            let states = (0..active)
                .map(|_| (g.speculative_clone(), self.clone()))
                .collect::<Vec<_>>();
            let positions = Arc::new(positions.to_vec());
            let worker_positions = Arc::clone(&positions);
            let worker_cities = Arc::clone(&other_cities);
            let values = pool.map_stateful_limited(
                positions.len(),
                SETTLEMENT_SCORE_MAX_WORKERS,
                states,
                move |(game, ai), indices| {
                    let flat_dist = FlatDist::of(&game.map);
                    let wonder_prox = super::settling::board_wonder_proximity(&game);
                    let mohenjo_daro = game.mohenjo_daro_waters_every_city(pid);
                    let wonder_adj_on = ai.wonder_adjacent_sites_on();
                    let russia_tundra_on = ai.russia_settles_the_tundra
                        && game
                            .players
                            .get(pid)
                            .is_some_and(|seat| seat.civ == "Russia");
                    let fresh_water_bonus = if ai.fresh_water_prices_the_site {
                        12.0
                    } else {
                        4.0
                    };
                    let dry_site_adj = match Self::early_city_water_inputs(&game, pid) {
                        None => 0.0,
                        Some(Some(true)) => -6.0,
                        Some(_) => -20.0,
                    };
                    let nusantara_on = ai.nusantara_settles_the_shore
                        && game
                            .players
                            .get(pid)
                            .is_some_and(|seat| seat.civ == "Indonesia");
                    PlotAdjacencies::with_scratch_for(&game, pid, |plots| {
                        SettlementRulesTable::with_rules(&game.rules, |rules_tbl| {
                            SettlementWorkCache::with_for(
                                &game,
                                wonder_adj_on,
                                russia_tundra_on,
                                |work_cache| {
                                    FORECAST_SCRATCH.with(|fcell| {
                                        let mut forecast_scratch = fcell.borrow_mut();
                                        indices
                                            .map(|index| {
                                                let pos = worker_positions[index];
                                                let value = ai
                                                    .settlement_static_value_sharing_with(
                                                        &game,
                                                        pid,
                                                        pos,
                                                        plots,
                                                        &worker_cities,
                                                        flat_dist,
                                                        rules_tbl,
                                                        Some(work_cache),
                                                        &wonder_prox,
                                                        mohenjo_daro,
                                                        fresh_water_bonus,
                                                        dry_site_adj,
                                                        nusantara_on,
                                                        &mut forecast_scratch,
                                                    );
                                                (index, value)
                                            })
                                            .collect()
                                    })
                                },
                            )
                        })
                    })
                },
            );
            return positions.iter().copied().zip(values).collect();
        }

        let mut other_stack = [Pos::default(); 64];
        let mut other_len = 0usize;
        let mut other_overflow: Vec<Pos> = Vec::new();
        for c in g.cities.values() {
            if c.owner != pid && !g.players[c.owner].is_barbarian {
                if other_overflow.is_empty() && other_len < other_stack.len() {
                    other_stack[other_len] = c.pos;
                    other_len += 1;
                } else {
                    if other_overflow.is_empty() {
                        other_overflow.reserve(g.cities.len());
                        other_overflow.extend_from_slice(&other_stack[..other_len]);
                    }
                    other_overflow.push(c.pos);
                }
            }
        }
        let other_cities = if other_overflow.is_empty() {
            &other_stack[..other_len]
        } else {
            other_overflow.as_slice()
        };
        let flat_dist = FlatDist::of(&g.map);
        let wonder_prox = super::settling::board_wonder_proximity(g);
        let mohenjo_daro = g.mohenjo_daro_waters_every_city(pid);
        let wonder_adj_on = self.wonder_adjacent_sites_on();
        let russia_tundra_on = self.russia_settles_the_tundra
            && g.players.get(pid).is_some_and(|seat| seat.civ == "Russia");
        let fresh_water_bonus = if self.fresh_water_prices_the_site {
            12.0
        } else {
            4.0
        };
        let dry_site_adj = match Self::early_city_water_inputs(g, pid) {
            None => 0.0,
            Some(Some(true)) => -6.0,
            Some(_) => -20.0,
        };
        let nusantara_on = self.nusantara_settles_the_shore
            && g.players
                .get(pid)
                .is_some_and(|seat| seat.civ == "Indonesia");
        PlotAdjacencies::with_scratch_for(g, pid, |plots| {
            SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
                SettlementWorkCache::with_for(g, wonder_adj_on, russia_tundra_on, |work_cache| {
                    FORECAST_SCRATCH.with(|fcell| {
                        let mut forecast_scratch = fcell.borrow_mut();
                        positions
                            .iter()
                            .copied()
                            .map(|pos| {
                                (
                                    pos,
                                    self.settlement_static_value_sharing_with(
                                        g,
                                        pid,
                                        pos,
                                        plots,
                                        other_cities,
                                        flat_dist,
                                        rules_tbl,
                                        Some(work_cache),
                                        &wonder_prox,
                                        mohenjo_daro,
                                        fresh_water_bonus,
                                        dry_site_adj,
                                        nusantara_on,
                                        &mut forecast_scratch,
                                    ),
                                )
                            })
                            .collect()
                    })
                })
            })
        })
    }

    /// Fill the turn-scoped atlas for the supplied positions. The atlas is
    /// deliberately disabled outside an active controller turn: public
    /// advice/evaluator calls can mutate a game between queries without
    /// passing through this controller's lifecycle, and those callers retain
    /// the original uncached semantics.
    pub(super) fn settlement_atlas_values(&self, g: &Game, pid: usize, positions: &[Pos]) {
        if self.battlefront_frame.is_none() || positions.is_empty() {
            return;
        }
        let explored = self.settlement_explored(g, pid);
        // Spending gold or gaining a suzerainty need not write a tile.
        let inputs = self.settlement_inputs(g, pid);
        let mut single_miss: Option<Pos> = None;
        let misses = {
            let mut atlas = self.settlement_atlas.borrow_mut();
            if !atlas.matches(g, inputs, explored) {
                atlas.restart(g, inputs, explored);
                if settlement_atlas_audit() {
                    let mut kept = atlas.values.iter_entries(&g.map.tiles);
                    drop(atlas);
                    // Keep the same diagnostic order as the ordered map.
                    kept.sort_unstable_by_key_shared(|&(pos, _)| pos);
                    self.audit_settlement_atlas(g, pid, &kept);
                    atlas = self.settlement_atlas.borrow_mut();
                }
            }
            if positions.len() == 1 {
                let pos = positions[0];
                if atlas.values.get(&g.map.tiles, pos).is_none() {
                    single_miss = Some(pos);
                }
                Vec::new()
            } else {
                positions
                    .iter()
                    .copied()
                    .filter(|&pos| atlas.values.get(&g.map.tiles, pos).is_none())
                    .collect::<Vec<_>>()
            }
        };
        if let Some(pos) = single_miss {
            let value = self.settlement_static_value_uncached(g, pid, pos);
            let mut atlas = self.settlement_atlas.borrow_mut();
            if !atlas.matches(g, inputs, explored) {
                atlas.restart(g, inputs, explored);
            }
            atlas.values.insert(&g.map, pos, value);
            return;
        }
        if misses.is_empty() {
            return;
        }
        let values = self.settlement_static_values_uncached(g, pid, &misses);
        let mut atlas = self.settlement_atlas.borrow_mut();
        if !atlas.matches(g, inputs, explored) {
            atlas.restart(g, inputs, explored);
        }
        for (pos, value) in values {
            atlas.values.insert(&g.map, pos, value);
        }
    }

    /// Only the third-ring science check reads the explored set directly.
    fn settlement_explored<'a>(
        &self,
        g: &'a Game,
        pid: usize,
    ) -> Option<&'a crate::explored_set::ExploredSet> {
        self.wonder_adjacent_sites_on()
            .then_some(&g.players[pid].explored)
    }

    /// The prefilter reads all changes in the empire through water access,
    /// Granary affordability and the seat's ability to annex tiles. Its
    /// remaining terms are local to each plot.
    fn settlement_inputs(&self, g: &Game, pid: usize) -> SettlementInputs {
        SettlementInputs {
            pid,
            speed: g.game_speed,
            topology: g.map.topology,
            granary: Self::early_city_water_inputs(g, pid),
            mohenjo_daro: g.mohenjo_daro_waters_every_city(pid),
            can_annex: g.annexes_tiles_with_own_yields(pid),
            coastal: self.coastal_city_sites_on(),
            coastal_resources: self.coastal_city_sites_2,
            fresh_water: self.fresh_water_prices_the_site,
            nusantara: self.nusantara_settles_the_shore,
            tundra: self.russia_settles_the_tundra,
        }
    }

    /// ★★ A global site scan scores every candidate plot on the map before it
    /// cuts to a shortlist, and a seat runs one for every Settler step and
    /// every frame that asks. Most of those scans repeat the last one's board:
    /// a probe of one deployment-genome game counted 1,276 of 1,642 global
    /// scans repeating a scan of the same seat in the same turn, 1,192 of
    /// them over the same tiles, cities, explored ground and research.
    pub(super) fn settlement_prefilter_memo(
        &self,
        g: &Game,
        pid: usize,
    ) -> std::cell::RefMut<'_, SettlementPrefilterMemo> {
        let inputs = self.settlement_inputs(g, pid);
        let explored = self.settlement_explored(g, pid);
        let mut memo = self.settlement_prefilter.borrow_mut();
        if let Some(ground) = &memo.ground {
            if ground.unchanged(g, inputs, explored) {
                return memo;
            }
            if !memo.scores.is_empty() {
                match ground.changed_plots(g, inputs, explored) {
                    Some(plots) => {
                        for plot in plots {
                            memo.scores
                                .remove_disk(&g.map, plot, SETTLEMENT_ATLAS_GROUND_REACH);
                        }
                    }
                    None => memo.scores.clear(),
                }
            }
        }
        memo.ground = Some(SettlementGround::new(g, inputs, explored));
        memo
    }

    /// `settlement_prefilter_score_with_water_science_wonder` at `pos`, from
    /// `memo` when it holds one. `CIVVIS_SETTLE_PREFILTER_AUDIT` derives every
    /// kept score again and panics on a difference.
    #[cfg(test)]
    pub(super) fn kept_settlement_prefilter_score(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        memo: &mut SettlementPrefilterMemo,
    ) -> f64 {
        if let Some(kept) = memo.scores.get(&g.map.tiles, pos) {
            if settle_prefilter_audit() {
                let derived =
                    self.settlement_prefilter_score_with_water_science_wonder(g, pid, pos);
                assert!(
                    derived.to_bits() == kept.to_bits(),
                    "settle prefilter kept {kept} at {pos:?} for seat {pid} on turn {}, \
                     but the plot now derives {derived}",
                    g.turn
                );
            }
            return kept;
        }
        let score = self.settlement_prefilter_score_with_water_science_wonder(g, pid, pos);
        memo.scores.insert(&g.map, pos, score);
        score
    }

    /// Slot-indexed settlement prefilter score for hot scans
    /// that already hold `index` in `g.map.tiles`.
    #[inline]
    pub(super) fn kept_settlement_prefilter_score_indexed(
        &self,
        g: &Game,
        pid: usize,
        index: usize,
        pos: Pos,
        memo: &mut SettlementPrefilterMemo,
    ) -> f64 {
        if let Some(kept) = memo.scores.get_slot(&g.map.tiles, index, pos) {
            if settle_prefilter_audit() {
                self.audit_kept_prefilter_score(g, pid, pos, kept);
            }
            return kept;
        }
        self.kept_settlement_prefilter_score_miss(g, pid, index, pos, memo)
    }

    #[cold]
    #[inline(never)]
    fn audit_kept_prefilter_score(&self, g: &Game, pid: usize, pos: Pos, kept: f64) {
        let derived = self.settlement_prefilter_score_with_water_science_wonder(g, pid, pos);
        assert!(
            derived.to_bits() == kept.to_bits(),
            "settle prefilter kept {kept} at {pos:?} for seat {pid} on turn {}, \
             but the plot now derives {derived}",
            g.turn
        );
    }

    #[inline(never)]
    fn kept_settlement_prefilter_score_miss(
        &self,
        g: &Game,
        pid: usize,
        index: usize,
        pos: Pos,
        memo: &mut SettlementPrefilterMemo,
    ) -> f64 {
        let score = self.settlement_prefilter_score_with_water_science_wonder(g, pid, pos);
        memo.scores.insert_slot(&g.map, index, pos, score);
        score
    }

    /// `CIVVIS_SETTLEMENT_ATLAS_AUDIT`: every value a restart kept is derived
    /// again on the board it is now asked about, and a difference panics.
    fn audit_settlement_atlas(&self, g: &Game, pid: usize, kept: &[(Pos, f64)]) {
        let other_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|c| c.owner != pid && !g.players[c.owner].is_barbarian)
            .map(|c| c.pos)
            .collect();
        let flat_dist = FlatDist::of(&g.map);
        let wonder_prox = super::settling::board_wonder_proximity(g);
        let mohenjo_daro = g.mohenjo_daro_waters_every_city(pid);
        let fresh_water_bonus = if self.fresh_water_prices_the_site {
            12.0
        } else {
            4.0
        };
        let dry_site_adj = match Self::early_city_water_inputs(g, pid) {
            None => 0.0,
            Some(Some(true)) => -6.0,
            Some(_) => -20.0,
        };
        let nusantara_on = self.nusantara_settles_the_shore
            && g.players
                .get(pid)
                .is_some_and(|seat| seat.civ == "Indonesia");
        PlotAdjacencies::with_scratch_for(g, pid, |plots| {
            SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
                FORECAST_SCRATCH.with(|fcell| {
                    let mut forecast_scratch = fcell.borrow_mut();
                    for &(pos, value) in kept {
                        let derived = self.settlement_static_value_sharing_with(
                            g,
                            pid,
                            pos,
                            plots,
                            &other_cities,
                            flat_dist,
                            rules_tbl,
                            None,
                            &wonder_prox,
                            mohenjo_daro,
                            fresh_water_bonus,
                            dry_site_adj,
                            nusantara_on,
                            &mut forecast_scratch,
                        );
                        assert!(
                            derived.to_bits() == value.to_bits(),
                            "settlement atlas kept {value} at {pos:?} for seat {pid} on turn {}, \
                             but the site now derives {derived}",
                            g.turn
                        );
                    }
                });
            });
        });
        SETTLEMENT_ATLAS_TEST.with(|test| {
            let mut state = test.get();
            state.audited += kept.len() as u64;
            test.set(state);
        });
    }

    pub(super) fn settlement_atlas_value(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        if self.battlefront_frame.is_none() {
            return self.settlement_static_value_uncached(g, pid, pos);
        }
        self.settlement_atlas_values(g, pid, &[pos]);
        self.settlement_atlas
            .borrow()
            .values
            .get(&g.map.tiles, pos)
            .unwrap_or_else(|| self.settlement_static_value_uncached(g, pid, pos))
    }

    pub(super) fn settle_value_visible(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        visible: &TileBits,
    ) -> f64 {
        self.settle_value_with_safety(
            g,
            pid,
            pos,
            self.settlement_atlas_value(g, pid, pos),
            self.settlement_safety_penalty(g, pid, pos, visible),
        )
    }

    /// [`Self::settle_value`] with no visible hostile counted: the site's
    /// worth once the threat on it has gone. Isolation and a rival's border
    /// still count; only the tile's own risk is read as zero. The walk
    /// standard reads it, so a threat defers a site without cheapening it.
    /// See `advanced/settler_walk_standard.rs`.
    pub(super) fn settle_value_unthreatened(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        if !self.settlement_safety {
            return self.legacy_settle_value(g, pid, pos);
        }
        let support_distance = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| g.wdist(pos, city.pos))
            .min();
        self.settle_value_with_safety(
            g,
            pid,
            pos,
            self.settlement_atlas_value(g, pid, pos),
            self.site_safety_penalty(g, pid, pos, 0.0, support_distance),
        )
    }

    /// Pre-filter visible threats, posts, and own land escorts once for a batch
    /// of immutable settlement tile/route risk queries on the same board.
    pub(super) fn site_threats<'a>(
        &self,
        g: &'a Game,
        pid: usize,
        visible: &TileBits,
    ) -> SiteThreats<'a> {
        let mut units = Vec::new();
        let mut own_land_military = Vec::new();
        let mut war = crate::ai::WarMemo::new(g, pid);
        SettlementRulesTable::with_rules(&g.rules, |rules_tbl| {
            let unit_meta = rules_tbl.unit_site_threat.as_slice();
            for unit in g.units.values() {
                let meta = unit_meta.get(unit.kind.id() as usize).copied();
                if unit.owner == pid {
                    let is_land_mil = match meta {
                        Some(m) => {
                            (m.flags & SITE_UNIT_MILITARY) != 0
                                && (m.flags & (SITE_UNIT_AIR | SITE_UNIT_SEA)) == 0
                        }
                        None => {
                            let spec = &g.rules.units[unit.kind];
                            spec.class == "military"
                                && !matches!(spec.domain.as_deref(), Some("air" | "sea"))
                        }
                    };
                    if is_land_mil {
                        own_land_military.push((unit.pos, unit.hp));
                    }
                    continue;
                }
                if !g.sees(visible, unit.pos) {
                    continue;
                }
                let at_war = war.at_war_with(unit.owner);
                let threat = at_war || self.person_threatens_civilians(g, pid, unit.owner);
                if !(threat && g.unit_visible_to(unit.id, pid)) {
                    continue;
                }
                let (is_mil, is_air, is_sea, is_recon, has_ranged, capture_reach) = match meta {
                    Some(m) => (
                        (m.flags & SITE_UNIT_MILITARY) != 0,
                        (m.flags & SITE_UNIT_AIR) != 0,
                        (m.flags & SITE_UNIT_SEA) != 0,
                        (m.flags & SITE_UNIT_RECON) != 0,
                        (m.flags & SITE_UNIT_RANGED) != 0,
                        i32::from(m.capture_reach),
                    ),
                    None => {
                        let spec = &g.rules.units[unit.kind];
                        let domain = spec.domain.as_deref();
                        (
                            spec.class == "military",
                            domain == Some("air"),
                            domain == Some("sea"),
                            spec.promotion_class == "recon",
                            spec.has_ranged_attack(),
                            spec.moves.ceil() as i32,
                        )
                    }
                };
                if !is_mil || is_air {
                    continue;
                }
                let is_barb_recon = g.players[unit.owner].is_barbarian && is_recon;
                if self.barbarian_scouts_are_scouts && is_barb_recon {
                    continue;
                }
                let attack_range = if has_ranged {
                    g.unit_attack_range(unit.id)
                } else {
                    1
                };
                let approach_range = attack_range + capture_reach;
                let site_max_r = if !at_war && !is_sea {
                    capture_reach + 1
                } else if is_sea {
                    approach_range
                } else {
                    attack_range.max(approach_range)
                };
                units.push(SiteThreatUnit {
                    unit,
                    pos: unit.pos,
                    at_war,
                    is_sea,
                    is_barb_recon,
                    capture_reach,
                    attack_range,
                    approach_range,
                    site_max_r,
                    effective_strength: std::cell::Cell::new(None),
                });
            }
        });
        let mut barb_posts: Vec<Pos> = g.barb_camps.keys().copied().collect();
        let mut has_foreign_major_cities = false;
        let mut support = Vec::new();
        let mut early_rival_cities = Vec::new();
        let want_early_rivals = self.early_cities_keep_their_distance;
        let seat_explored = want_early_rivals
            .then(|| g.players.get(pid).map(|seat| &seat.explored))
            .flatten();
        for city in g.cities.values() {
            if city.owner == pid {
                support.push(city.pos);
            } else if let Some(owner) = g.players.get(city.owner) {
                if owner.is_barbarian {
                    barb_posts.push(city.pos);
                } else if owner.alive && !owner.is_minor {
                    if self.settlement_safety {
                        has_foreign_major_cities = true;
                    }
                    if let Some(explored) = seat_explored {
                        if explored.contains(&city.pos) {
                            early_rival_cities.push(city.pos);
                        }
                    }
                }
            }
        }
        if support.len() >= super::early_city_distance::EARLY_CITY_COUNT {
            early_rival_cities.clear();
        }
        let napoleon_unfriendly_cities = self.napoleon_unfriendly_cities(g, pid);
        let is_menelik = !support.is_empty()
            && g.players
                .get(pid)
                .is_some_and(|seat| seat.civ == "Ethiopia")
            && g.observed_leader_types
                .get(&pid)
                .is_some_and(|leader| leader == "LEADER_MENELIK");
        let has_closed_camp_stalls = self.camp_stall_goes_home
            && !self.camp_stalls.is_empty()
            && self.camp_stalls.iter().any(|(camp, stall)| {
                stall.closed_until.is_some_and(|until| g.turn < until)
                    && g.barb_camps.contains_key(camp)
            });
        let contested_active = self.base.contested_land_first
            && !self.base.minor
            && !self.base.barb
            && self.contested_land_frame(g, pid).posture;
        let narrows_pass_tbl = self.prepare_narrows_for_scan(g, pid);
        let posts: Vec<(Pos, f64)> = Self::settlement_posts(g, pid, visible).collect();
        let flat_row_index = g.map.sphere().is_none()
            && matches!(
                g.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            && g.map.height > 0
            && g.map.height <= 128;
        let unit_row_masks = if flat_row_index && !units.is_empty() && units.len() <= 64 {
            let h = g.map.height as usize;
            let mut masks = vec![0u64; h];
            for (i, u) in units.iter().enumerate() {
                let bit = 1u64 << i;
                let lo = (u.pos.1 - u.site_max_r).max(0) as usize;
                let hi = (u.pos.1 + u.site_max_r).min(g.map.height - 1);
                if hi >= 0 {
                    for m in &mut masks[lo..=(hi as usize)] {
                        *m |= bit;
                    }
                }
            }
            masks
        } else {
            Vec::new()
        };
        let post_row_masks = if flat_row_index && !posts.is_empty() && posts.len() <= 64 {
            let h = g.map.height as usize;
            let mut masks = vec![0u64; h];
            for (i, &(p, _)) in posts.iter().enumerate() {
                let bit = 1u64 << i;
                let lo = (p.1 - 3).max(0) as usize;
                let hi = (p.1 + 3).min(g.map.height - 1);
                if hi >= 0 {
                    for m in &mut masks[lo..=(hi as usize)] {
                        *m |= bit;
                    }
                }
            }
            masks
        } else {
            Vec::new()
        };
        SiteThreats {
            units,
            posts,
            unit_row_masks,
            post_row_masks,
            support,
            barb_posts,
            own_land_military,
            has_foreign_major_cities,
            is_menelik,
            has_closed_camp_stalls,
            contested_active,
            narrows_pass_tbl,
            border_queries: std::cell::Cell::new(0),
            foreign_border_counts: std::cell::OnceCell::new(),
            early_rival_cities,
            napoleon_unfriendly_cities,
        }
    }

    /// A site scan can ask about hundreds of plots without moving anything.
    /// Only the ranges, coastline and local support depend on the plot.
    /// This closure borrows the board and this seat's visibility together.
    pub(super) fn settlement_scan_scorer<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        visible: &'a TileBits,
    ) -> impl Fn(Pos) -> f64 + 'a {
        self.settlement_scan_scorer_with_shared(g, pid, visible, None)
    }

    pub(super) fn settlement_scan_scorer_with_shared<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        visible: &'a TileBits,
        shared_border_counts: Option<&'a std::cell::OnceCell<Arc<Vec<u8>>>>,
    ) -> impl Fn(Pos) -> f64 + 'a {
        let threats = std::cell::OnceCell::new();
        let checked = std::cell::Cell::new(None);
        let flat_dist = FlatDist::of(&g.map);
        move |pos| {
            self.score_site_for_scan(
                g,
                pid,
                pos,
                visible,
                &threats,
                &checked,
                flat_dist,
                shared_border_counts,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn score_site_for_scan<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        pos: Pos,
        visible: &'a TileBits,
        threats: &std::cell::OnceCell<SiteThreats<'a>>,
        checked: &std::cell::Cell<Option<u64>>,
        flat_dist: FlatDist,
        shared_border_counts: Option<&'a std::cell::OnceCell<Arc<Vec<u8>>>>,
    ) -> f64 {
        let threats = threats.get_or_init(|| self.site_threats(g, pid, visible));
        let pos_idx = g.map.tiles.index_of(pos);
        let risk = if threats.units.is_empty() && threats.posts.is_empty() {
            0.0
        } else {
            self.settlement_tile_risk_for(
                g,
                pid,
                None,
                pos,
                visible,
                SettlementRiskRead::Sites {
                    threats,
                    discount_support: true,
                    flat_dist: Some(flat_dist),
                    pos_idx,
                },
            )
        };
        let distance = threats
            .support
            .iter()
            .map(|&city| flat_dist.dist(g, pos, city))
            .min();
        // A different scan may have used the same controller between
        // calls. Verify the first site after each such change as well
        // as every miss. Never hold a RefCell borrow across a fill.
        let hit = checked.get().and_then(|revision| {
            let atlas = self.settlement_atlas.borrow();
            if atlas.revision == revision && atlas.turn == Some(g.turn) {
                match pos_idx {
                    Some(idx) => atlas.values.get_slot(&g.map.tiles, idx, pos),
                    None => atlas.values.get(&g.map.tiles, pos),
                }
            } else {
                None
            }
        });
        let base = hit.unwrap_or_else(|| {
            let value = self.settlement_atlas_value(g, pid, pos);
            if self.battlefront_frame.is_some() {
                checked.set(Some(self.settlement_atlas.borrow().revision));
            }
            value
        });
        let contested = if threats.contested_active {
            self.contested_land_front(g, pid, pos)
                .map(|(_, credit)| credit)
        } else {
            None
        };
        let safety = self.site_safety_penalty_for_scan(
            g,
            pid,
            pos,
            pos_idx,
            risk,
            distance,
            threats,
            contested.is_some(),
            shared_border_counts,
        );
        self.settle_value_with_safety_and_scan(
            g,
            pid,
            pos,
            base,
            safety,
            Some((
                threats,
                distance,
                contested.unwrap_or(0.0),
                flat_dist,
                pos_idx,
            )),
        )
    }

    fn settle_value_with_safety(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        value: f64,
        safety: f64,
    ) -> f64 {
        self.settle_value_with_safety_and_scan(g, pid, pos, value, safety, None)
    }

    #[inline(never)]
    fn settle_value_with_safety_and_scan(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        mut value: f64,
        safety: f64,
        scan: Option<SettleValueScan<'_>>,
    ) -> f64 {
        let flat_dist = match scan {
            Some((_, _, _, fd, _)) => fd,
            None => FlatDist::of(&g.map),
        };
        value -= safety;
        // `early-cities-keep-their-distance`: zero with the gene off and from
        // the third city on. See `advanced/early_city_distance.rs`.
        value -= match scan {
            Some((threats, _, _, _, _)) => {
                if !self.early_cities_keep_their_distance || threats.early_rival_cities.is_empty() {
                    0.0
                } else {
                    threats
                        .early_rival_cities
                        .iter()
                        .map(|&rival| {
                            flat_dist.dist_capped(
                                g,
                                rival,
                                pos,
                                super::early_city_distance::EARLY_CITY_RIVAL_BUFFER,
                            )
                        })
                        .min()
                        .map_or(0.0, |distance| {
                            f64::from(
                                (super::early_city_distance::EARLY_CITY_RIVAL_BUFFER - distance)
                                    .max(0),
                            ) * super::early_city_distance::EARLY_CITY_TILE_PENALTY
                        })
                }
            }
            None => self.early_city_rival_penalty(g, pid, pos),
        };
        // `capital-leaves-the-frost`: the first city's frozen ground. Zero
        // with the gene off and once the empire holds a city.
        value -= match scan {
            Some((threats, _, _, _, _)) if !threats.support.is_empty() => 0.0,
            _ => self.frost_capital_penalty(g, pid, pos),
        };
        // `camp-stall-goes-home`: a camp the army gave up clearing. Zero
        // with the gene off. See `advanced/camp_stall_goes_home.rs`.
        value -= match scan {
            Some((threats, _, _, _, _)) if !threats.has_closed_camp_stalls => 0.0,
            _ => self.camp_stall_site_penalty(g, pos),
        };
        // `contested_land_first`: the ground between us and a neighbour,
        // while the army can hold it. Zero with the gene off.
        value += match scan {
            Some((_, _, credit, _, _)) => credit,
            None => self.contested_land_credit(g, pid, pos),
        };
        if self.defensible_sites {
            value += match scan {
                Some((threats, distance, _, _, _)) => {
                    let camp_distance = threats
                        .barb_posts
                        .iter()
                        .map(|&camp| flat_dist.dist_capped(g, pos, camp, 6))
                        .min()
                        .unwrap_or(20);
                    let exposure = if camp_distance < 6 {
                        (6 - camp_distance) as f64 * 7.0
                    } else {
                        0.0
                    };
                    let support_distance = distance.unwrap_or(0);
                    let isolation = if support_distance > 6 {
                        (support_distance - 6).min(6) as f64 * 5.0
                    } else {
                        0.0
                    };
                    -(exposure + isolation)
                }
                None => self.defensibility(g, pid, pos),
            };
        }
        // `chokepoint-siting` / `canal-city`: the gates this city's own
        // ground would hold, and the two seas its center would join. Both
        // return 0.0 with their gene off. See `advanced/chokepoints.rs`.
        match scan {
            Some((threats, _, _, _, pos_idx)) => {
                if let Some(pass_tbl) = threats.narrows_pass_tbl.as_deref() {
                    let (choke, canal) =
                        self.chokepoint_and_canal_bonus_synced(g, pid, pos, pos_idx, pass_tbl);
                    value += choke;
                    value += canal;
                }
            }
            None => {
                value += self.chokepoint_site_bonus(g, pid, pos);
                value += self.canal_city_bonus(g, pid, pos);
            }
        }
        // `napoleon-camps-protect-each-other` and
        // `napoleon-camps-away-from-the-enemy`: zero with both off. See
        // `advanced/napoleon_campaign.rs`.
        value += match scan {
            Some((threats, distance, _, _, _)) => self.napoleon_site_credit_for_scan(
                g,
                pos,
                distance,
                &threats.napoleon_unfriendly_cities,
            ),
            None => self.napoleon_site_credit(g, pid, pos),
        };
        match scan {
            Some((threats, _, _, _, _)) if !threats.is_menelik => value,
            _ => value + Self::menelik_hill_site_credit(g, pid, pos),
        }
    }

    /// Penalize a site for threats the acting player can actually see. Hidden
    /// units do not enter this term: a full-state route would make CivVis
    /// settlers clairvoyant, while an obvious visible attack envelope is
    /// precisely the risk the player can reasonably avoid.
    pub(super) fn settlement_tile_risk(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        pos: Pos,
        visible: &TileBits,
    ) -> f64 {
        self.settlement_tile_risk_with_support(g, pid, uid, pos, visible, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn settlement_tile_risk_with_threats(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        pos: Pos,
        visible: &TileBits,
        threats: &SiteThreats<'_>,
        discount_support: bool,
    ) -> f64 {
        self.settlement_tile_risk_for(
            g,
            pid,
            uid,
            pos,
            visible,
            SettlementRiskRead::Sites {
                threats,
                discount_support,
                flat_dist: None,
                pos_idx: None,
            },
        )
    }

    pub(super) fn settlement_tile_risk_with_support(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        pos: Pos,
        visible: &TileBits,
        discount_support: bool,
    ) -> f64 {
        self.settlement_tile_risk_for(
            g,
            pid,
            uid,
            pos,
            visible,
            SettlementRiskRead::Route { discount_support },
        )
    }

    /// An unstacked live Settler must not retreat from a visible Scout that
    /// the march correctly found unable to reach this land tile. Preserve
    /// the host's conservative two-hex floor and the exact terrain-aware
    /// reach outside it, like `barbarian_reach`. Site scoring remains cheap
    /// and the other sources of urgent retreat pressure are unchanged.
    pub(super) fn settlement_retreat_risk(
        &self,
        g: &Game,
        pid: usize,
        settler: u32,
        pos: Pos,
        visible: &TileBits,
    ) -> f64 {
        self.settlement_tile_risk_for(
            g,
            pid,
            Some(settler),
            pos,
            visible,
            SettlementRiskRead::NativeScoutRetreat,
        )
    }

    /// [`Self::settlement_retreat_risk`] counting only the units we are at
    /// war with: a person's soldiers at peace are left out. The two readings
    /// are equal wherever `person-units-threaten-civilians` prices nothing.
    pub(super) fn settlement_retreat_risk_at_war(
        &self,
        g: &Game,
        pid: usize,
        settler: u32,
        pos: Pos,
        visible: &TileBits,
    ) -> f64 {
        self.settlement_tile_risk_for(
            g,
            pid,
            Some(settler),
            pos,
            visible,
            SettlementRiskRead::RetreatFromWarOnly,
        )
    }

    /// Visible rivals that may threaten a civilian, with their war state.
    /// Read through the same stealth and human-player gates on every path.
    fn settlement_threats<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        visible: &'a TileBits,
        count_people: bool,
    ) -> impl Iterator<Item = (&'a crate::game::Unit, bool)> + 'a {
        let mut war = crate::ai::WarMemo::new(g, pid);
        g.units.values().filter_map(move |unit| {
            if unit.owner == pid || !g.sees(visible, unit.pos) {
                return None;
            }
            let at_war = war.at_war_with(unit.owner);
            let threat =
                at_war || (count_people && self.person_threatens_civilians(g, pid, unit.owner));
            (threat && g.unit_visible_to(unit.id, pid)).then_some((unit, at_war))
        })
    }

    /// Visible enemy cities followed by visible camps, with their risk per step.
    fn settlement_posts<'a>(
        g: &'a Game,
        pid: usize,
        visible: &'a TileBits,
    ) -> impl Iterator<Item = (Pos, f64)> + 'a {
        g.cities
            .values()
            .filter(move |city| {
                city.owner != pid && g.is_at_war(pid, city.owner) && g.sees(visible, city.pos)
            })
            .map(|city| (city.pos, 7.0))
            .chain(
                g.barb_camps
                    .keys()
                    .copied()
                    .filter(move |&camp| g.sees(visible, camp))
                    .map(|camp| (camp, 6.0)),
            )
    }

    fn settlement_tile_risk_for(
        &self,
        g: &Game,
        pid: usize,
        uid: Option<u32>,
        pos: Pos,
        visible: &TileBits,
        read: SettlementRiskRead<'_>,
    ) -> f64 {
        let discount_support = match read {
            SettlementRiskRead::Sites {
                discount_support, ..
            } => discount_support,
            SettlementRiskRead::Route { discount_support } => discount_support,
            SettlementRiskRead::NativeScoutRetreat | SettlementRiskRead::RetreatFromWarOnly => true,
        };
        let scout_retreat = matches!(
            read,
            SettlementRiskRead::NativeScoutRetreat | SettlementRiskRead::RetreatFromWarOnly
        );
        // `person-units-threaten-civilians`: whether the mover's bound guard
        // shares its tile and outlasts the person's soldiers in reach. Asked
        // at most once, and only when such a soldier is met below.
        let mut guard_outlasts_persons: Option<bool> = None;
        let escorted = discount_support
            && uid
                .and_then(|unit| g.units.get(&unit))
                .and_then(|unit| unit.linked_to)
                .and_then(|escort| g.units.get(&escort))
                .is_some_and(|escort| {
                    escort.owner == pid
                        && g.rules.units[escort.kind].class == "military"
                        && g.rules.units[escort.kind].domain.as_deref() != Some("air")
                });
        // See `settler_stack_discipline`: a civilian mover — a Settler, or an
        // opted-in Builder rather than the military leader of a formation — is
        // captured by any hostile that can enter its tile, and is protected
        // only by a unit standing ON it.
        let civilian_mover = uid.and_then(|unit| g.units.get(&unit)).is_some_and(|unit| {
            let civilian = g.rules.units[unit.kind].class != "military";
            civilian
                && (self.live_formationless_settler_shadow
                    || (self.builder_barbarian_safety && unit.kind == "builder"))
        });
        let escort_reach = if civilian_mover { 0 } else { 1 };
        // A stacked guard mirrors the settler's step (`stacked_guard_step`
        // runs after the settler and walks onto its tile), so a settler that
        // starts the move with its bound guard on its own tile is priced as
        // if the guard will stand on the destination too — which is how a
        // pair walks through raider country at all. A guard too hurt to
        // survive an attack is no shield.
        let stacked_guard = civilian_mover
            && uid.is_some_and(|settler| {
                let settler_pos = g.units[&settler].pos;
                let target_is_water = g.map.get(pos).is_some_and(|tile| g.rules.is_water(tile));
                self.settler_guard_ids(settler)
                    .into_iter()
                    .flatten()
                    .any(|guard| {
                        g.units.get(&guard).is_some_and(|guard| {
                            let sea = g.rules.units[guard.kind].domain.as_deref() == Some("sea");
                            guard.owner == pid
                            // See `settler_guard_holds`: the guard mirrors the
                            // settler's step from its tile, or already stands
                            // on the destination and holds there.
                            && (guard.pos == settler_pos
                                || (self.settler_guard_holds_on() && guard.pos == pos))
                            && guard.hp >= STACKED_GUARD_MIN_HP
                            && g.rules.units[guard.kind].class == "military"
                            && g.rules.units[guard.kind].domain.as_deref() != Some("air")
                            // The naval layer protects the water leg only.
                            // The embarked land guard is the one that walks
                            // ashore with the Settler.
                            && (!sea || target_is_water)
                            // See `settler_guard_holds`: a guard the first
                            // hostile in reach would break is no protection.
                            && (!self.settler_guard_holds_on()
                                || !self.guard_outmatched_at(g, pid, guard, pos, visible))
                        })
                    })
            });
        // A civilian inside one of our own cities cannot be taken until the
        // city is.
        if civilian_mover
            && g.city_at(pos)
                .is_some_and(|cid| g.cities[&cid].owner == pid)
        {
            return 0.0;
        }
        // ★★★★ A WARSHIP OFF THE COAST IS A THREAT TO A SETTLER ON THE SHORE.
        // Sea units were skipped outright, so a settler's step safety, its
        // site risk and its guard-wait fallback all read the shoreline as
        // quiet. Run civvis-20260815T233405Z lost TWO Settlers to one
        // barbarian Galley: at t111 the settler stood on coastal (69,22)
        // with the Galley three hexes out and was gone on t112; the next
        // walked the same shore at t125–130 with the Galley two hexes out
        // and was gone on t131 — no land hostile in sight either time. A
        // naval melee unit reaches any coastal land tile its movement puts
        // it beside, so count sea units exactly there and nowhere inland.
        let (flat_dist, known_pos_idx) = match read {
            SettlementRiskRead::Sites {
                flat_dist, pos_idx, ..
            } => (flat_dist.unwrap_or_else(|| FlatDist::of(&g.map)), pos_idx),
            _ => (FlatDist::of(&g.map), None),
        };
        let mut coastal_cache: Option<bool> = None;
        let mut is_coastal = || -> bool {
            *coastal_cache.get_or_insert_with(|| {
                known_pos_idx
                    .or_else(|| g.map.tiles.index_of(pos))
                    .is_some_and(|index| {
                        let tiles = g.map.tiles.values().as_slice();
                        g.map
                            .neighbor_indices(index)
                            .as_slice()
                            .iter()
                            .any(|&neighbor_index| {
                                g.rules.is_water(&tiles[neighbor_index as usize])
                            })
                    })
            })
        };
        let mut risk = 0.0;
        let mut add_unit_info = |info: &SiteThreatUnit<'_>| {
            let unit = info.unit;
            let at_war = info.at_war;
            // A person at peace takes a civilian by declaring and walking in,
            // which a guard on the tile stops for as long as it stands.
            if !at_war
                && uid.is_some_and(|mover| {
                    *guard_outlasts_persons.get_or_insert_with(|| {
                        self.guard_outlasts_persons_at_peace(g, pid, mover, pos, visible)
                    })
                })
            {
                return;
            }
            if info.is_sea && !is_coastal() {
                return;
            }
            let max_r = if (civilian_mover || !at_war) && !info.is_sea {
                info.capture_reach + 1
            } else if info.is_sea {
                info.approach_range
            } else {
                info.attack_range.max(info.approach_range)
            };
            let distance = flat_dist.dist_capped(g, info.pos, pos, max_r);
            if distance > max_r {
                return;
            }
            // Combat strength contributes only inside one of the threat ranges below.
            // Compute it at most once per threat unit after a range test succeeds.
            let strength = || {
                if let Some(cached) = info.effective_strength.get() {
                    cached
                } else {
                    let computed =
                        crate::game::effective_strength(g.unit_strength(unit, false), unit.hp)
                            .max(1.0);
                    info.effective_strength.set(Some(computed));
                    computed
                }
            };
            // ★★★★ FOR A CIVILIAN, REACH IS CAPTURE. See
            // `settler_stack_discipline`: a hostile land unit that can enter
            // the tile next turn takes the civilian whatever its range, so it
            // is priced at the capture tier; one tile beyond its movement it
            // is a threat to the turn after, the approach tier.
            if (civilian_mover || !at_war) && !info.is_sea {
                let capture_reach = info.capture_reach;
                // In a native T9 archive the Settler left (6,16), then
                // immediately returned twice with the same Scout in sight.
                // At distance three the old radius counted a direct capture
                // even across a river or other movement blocker. Keep an
                // approach cost there, but let the movement flood decide
                // whether this particular Scout can actually enter the tile.
                let radius_only_scout = scout_retreat
                    && civilian_mover
                    && self.live_barbarian_scouts_capture
                    && info.is_barb_recon
                    && g.host_observed.contains(&unit.pos)
                    && g.host_observed.contains(&pos)
                    && distance > super::civilian_safety::LIVE_SCOUT_CAPTURE_RADIUS
                    && distance <= capture_reach
                    && g.map.get(pos).is_some_and(|tile| !g.rules.is_water(tile))
                    && !g.threat_reach(unit.id).contains(&pos);
                if distance <= capture_reach && !radius_only_scout {
                    risk += 34.0 + strength() * 0.45;
                } else if distance <= capture_reach + 1 {
                    risk += 12.0 + strength() * 0.15;
                }
                return;
            }
            if info.is_sea {
                // A ship moves and strikes in one turn and a civilian on the
                // shore cannot answer it: anything the ship can reach this
                // turn is as good as in range, not merely "approaching".
                if distance <= info.approach_range {
                    risk += 34.0 + strength() * 0.45;
                }
                return;
            }
            if distance <= info.attack_range {
                risk += 34.0 + strength() * 0.45;
            } else if distance <= info.approach_range {
                risk += 12.0 + strength() * 0.15;
            }
        };
        match read {
            SettlementRiskRead::Sites { threats, .. } => {
                if !civilian_mover
                    && !threats.unit_row_masks.is_empty()
                    && pos.1 >= 0
                    && (pos.1 as usize) < threats.unit_row_masks.len()
                {
                    let mut mask = threats.unit_row_masks[pos.1 as usize];
                    while mask != 0 {
                        let idx = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        add_unit_info(&threats.units[idx]);
                    }
                } else {
                    for info in &threats.units {
                        add_unit_info(info);
                    }
                }
            }
            _ => {
                for (unit, at_war) in self.settlement_threats(
                    g,
                    pid,
                    visible,
                    !matches!(read, SettlementRiskRead::RetreatFromWarOnly),
                ) {
                    let spec = &g.rules.units[unit.kind];
                    let domain = spec.domain.as_deref();
                    if spec.class != "military" || domain == Some("air") {
                        continue;
                    }
                    let is_barb_recon =
                        g.players[unit.owner].is_barbarian && spec.promotion_class == "recon";
                    if self.barbarian_scouts_are_scouts && is_barb_recon {
                        continue;
                    }
                    let is_sea = domain == Some("sea");
                    let capture_reach = spec.moves.ceil() as i32;
                    let attack_range = if spec.has_ranged_attack() {
                        g.unit_attack_range(unit.id)
                    } else {
                        1
                    };
                    let approach_range = attack_range + capture_reach;
                    let site_max_r = if !at_war && !is_sea {
                        capture_reach + 1
                    } else if is_sea {
                        approach_range
                    } else {
                        attack_range.max(approach_range)
                    };
                    add_unit_info(&SiteThreatUnit {
                        unit,
                        pos: unit.pos,
                        at_war,
                        is_sea,
                        is_barb_recon,
                        capture_reach,
                        attack_range,
                        approach_range,
                        site_max_r,
                        effective_strength: std::cell::Cell::new(None),
                    });
                }
            }
        }
        // ★★★★ A KILL THE BOARD PREDICTS IS NOT A KILL THE HOST MADE. See
        // `turn_start_hostiles`: a hostile that stood here at the start of
        // the turn and is gone from the board now was removed by our own
        // planning — the finishing volley, an earlier unit's strike — and the
        // host may well leave it standing on a few hit points. For a
        // civilian's step it is priced exactly as if it were still there.
        if civilian_mover && self.turn_start_hostiles_turn == Some(g.turn) {
            for gone in &self.turn_start_hostiles {
                if g.units.contains_key(&gone.id) || !g.sees(visible, gone.pos) {
                    continue;
                }
                let distance = flat_dist.dist(g, gone.pos, pos);
                if gone.sea {
                    if distance <= gone.capture_reach + 1 && is_coastal() {
                        risk += 34.0 + gone.strength * 0.45;
                    }
                    continue;
                }
                if distance <= gone.capture_reach {
                    risk += 34.0 + gone.strength * 0.45;
                } else if distance <= gone.capture_reach + 1 {
                    risk += 12.0 + gone.strength * 0.15;
                }
            }
        }
        let mut add_post = |(post, price)| {
            let distance = flat_dist.dist(g, post, pos);
            if distance <= 3 {
                risk += (4 - distance) as f64 * price;
            }
        };
        match read {
            SettlementRiskRead::Sites { threats, .. } => {
                if !threats.post_row_masks.is_empty()
                    && pos.1 >= 0
                    && (pos.1 as usize) < threats.post_row_masks.len()
                {
                    let mut mask = threats.post_row_masks[pos.1 as usize];
                    while mask != 0 {
                        let idx = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        add_post(threats.posts[idx]);
                    }
                } else {
                    threats.posts.iter().copied().for_each(add_post);
                }
            }
            _ => Self::settlement_posts(g, pid, visible).for_each(add_post),
        }
        // With nothing to discount, no search for an escort is needed.
        if risk == 0.0 {
            return risk;
        }
        // See `settler_guard_holds`: for a civilian only the bound guard counts —
        // any other own unit on the tile follows its own doctrine and walks
        // off, and that is how the settlers of civvis-20260819T025840Z were
        // taken one tile outside their own capital.
        let nearby_escort = discount_support
            && (stacked_guard
                || ((!civilian_mover || !self.settler_guard_holds_on())
                    && match read {
                        SettlementRiskRead::Sites { threats, .. } => {
                            threats.own_land_military.iter().any(|&(upos, hp)| {
                                (!civilian_mover || hp >= STACKED_GUARD_MIN_HP)
                                    && flat_dist.dist(g, upos, pos) <= escort_reach
                            })
                        }
                        _ => g.units.values().any(|unit| {
                            unit.owner == pid
                                && flat_dist.dist(g, unit.pos, pos) <= escort_reach
                                && g.rules.units[unit.kind].class == "military"
                                && g.rules.units[unit.kind].domain.as_deref() != Some("air")
                                && g.rules.units[unit.kind].domain.as_deref() != Some("sea")
                                && (!civilian_mover || unit.hp >= STACKED_GUARD_MIN_HP)
                        }),
                    }));
        risk * if escorted {
            0.25
        } else if nearby_escort && civilian_mover {
            // A unit on the tile: the civilian cannot be taken while it stands.
            0.15
        } else if nearby_escort {
            0.45
        } else {
            1.0
        }
    }

    pub(super) fn settlement_safety_penalty(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        visible: &TileBits,
    ) -> f64 {
        let support_distance = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| g.wdist(pos, city.pos))
            .min();
        let risk = self.settlement_tile_risk(g, pid, None, pos, visible);
        self.site_safety_penalty(g, pid, pos, risk, support_distance)
    }

    fn build_foreign_border_counts(g: &Game, pid: usize) -> Arc<Vec<u8>> {
        struct ForeignBorderCache {
            tile_count: usize,
            width: i32,
            height: i32,
            topology: crate::world::Topology,
            has_sphere: bool,
            cities_loc_stamp: u64,
            foreign_major_mask: u64,
            tiles_state_id: u64,
            write_chain: u64,
            grid: crate::world::TileGridWeak,
            owner_is_foreign: Vec<u8>,
            counts: Arc<Vec<u8>>,
        }
        thread_local! {
            static BORDER_CACHE: std::cell::RefCell<Vec<[Option<ForeignBorderCache>; 2]>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        let tiles_slice = g.map.tiles.values().as_slice();
        let tile_count = tiles_slice.len();
        let w = g.map.width;
        let h = g.map.height;
        let topology = g.map.topology;
        let has_sphere = g.map.sphere().is_some();
        let can_cache = pid < 64 && g.players.len() <= 64;
        let mut foreign_major_mask = 0u64;
        if can_cache {
            for p in g.players.iter() {
                if p.id != pid && p.alive && !p.is_minor && !p.is_barbarian {
                    foreign_major_mask |= 1u64 << p.id;
                }
            }
        }
        let cities_loc_stamp = g.cities.location_stamp();

        // Fast check #1: identical `TileGrid` allocation (authoritative or decision view).
        if can_cache {
            let hit = BORDER_CACHE.with(|cell| {
                let mut slots = cell.borrow_mut();
                let pair = slots.get_mut(pid)?;
                for way in 0..2 {
                    if let Some(entry) = pair[way].as_ref() {
                        if entry.tile_count == tile_count
                            && entry.width == w
                            && entry.height == h
                            && entry.topology == topology
                            && entry.has_sphere == has_sphere
                            && entry.cities_loc_stamp == cities_loc_stamp
                            && entry.foreign_major_mask == foreign_major_mask
                            && entry.grid.matches(&g.map.tiles)
                        {
                            let out = Arc::clone(&entry.counts);
                            if way == 1 {
                                pair.swap(0, 1);
                            }
                            return Some(out);
                        }
                    }
                }
                None
            });
            if let Some(counts) = hit {
                return counts;
            }
        }

        // Precompute O(1) foreign-major city membership table once.
        let mut max_cid = 0u32;
        let mut any_foreign = false;
        for city in g.cities.values() {
            let is_fm = city.owner != pid
                && g.players
                    .get(city.owner)
                    .is_some_and(|p| p.alive && !p.is_minor && !p.is_barbarian);
            if is_fm {
                any_foreign = true;
                if city.id > max_cid {
                    max_cid = city.id;
                }
            }
        }
        let (fm_dense, fm_set): (Vec<bool>, Option<crate::fast_map::FastSet<u32>>) = if !any_foreign
        {
            (Vec::new(), None)
        } else if (max_cid as usize) < 4096 {
            let mut dense = vec![false; max_cid as usize + 1];
            for city in g.cities.values() {
                if city.owner != pid
                    && g.players
                        .get(city.owner)
                        .is_some_and(|p| p.alive && !p.is_minor && !p.is_barbarian)
                {
                    dense[city.id as usize] = true;
                }
            }
            (dense, None)
        } else {
            let mut set = crate::fast_map::FastSet::default();
            for city in g.cities.values() {
                if city.owner != pid
                    && g.players
                        .get(city.owner)
                        .is_some_and(|p| p.alive && !p.is_minor && !p.is_barbarian)
                {
                    set.insert(city.id);
                }
            }
            (Vec::new(), Some(set))
        };
        let is_foreign_city = |cid: u32| -> bool {
            if !any_foreign {
                return false;
            }
            if let Some(set) = fm_set.as_ref() {
                set.contains(&cid)
            } else {
                fm_dense.get(cid as usize).copied().unwrap_or(false)
            }
        };

        let slots = g.map.tiles.slot_slice();
        let flat_dense = !has_sphere
            && matches!(
                topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            && w > 2 * FOREIGN_BORDER_RADIUS
            && h > 0
            && g.map.tiles.is_complete_dense()
            && slots.len() == (w as usize) * (h as usize);
        let wraps_ew = topology == crate::world::Topology::Cylinder;
        let direct_disk = has_sphere
            || (!topology.wraps_east_west() && topology != crate::world::Topology::Mobius)
            || w > 2 * FOREIGN_BORDER_RADIUS;
        // `FOREIGN_BORDER_RADIUS == 3` => at most 37 hexes per disk (never
        // saturates `u8`), so `+1`/`-1` disk updates are bit-identical to a
        // fresh full-map accumulation.
        let apply_disk = |pos: Pos, add: bool, counts: &mut [u8]| {
            if flat_dense {
                let (q, r) = pos;
                for dr in -FOREIGN_BORDER_RADIUS..=FOREIGN_BORDER_RADIUS {
                    let nr = r + dr;
                    if nr < 0 || nr >= h {
                        continue;
                    }
                    let dq_lo = (-FOREIGN_BORDER_RADIUS).max(-dr - FOREIGN_BORDER_RADIUS);
                    let dq_hi = FOREIGN_BORDER_RADIUS.min(-dr + FOREIGN_BORDER_RADIUS);
                    let q_shift = q + (nr >> 1);
                    let nc_lo = q_shift + dq_lo;
                    let nc_hi = q_shift + dq_hi;
                    let row_base = (nr * w) as usize;
                    if nc_lo >= 0 && nc_hi < w {
                        for &slot in &slots[row_base + nc_lo as usize..=row_base + nc_hi as usize] {
                            let idx = slot as usize;
                            counts[idx] = if add {
                                counts[idx].saturating_add(1)
                            } else {
                                counts[idx].saturating_sub(1)
                            };
                        }
                    } else {
                        for nc_raw in nc_lo..=nc_hi {
                            let mut nc = nc_raw;
                            if wraps_ew {
                                if nc < 0 {
                                    nc += w;
                                } else if nc >= w {
                                    nc -= w;
                                }
                            } else if nc < 0 || nc >= w {
                                continue;
                            }
                            let idx = slots[row_base + nc as usize] as usize;
                            counts[idx] = if add {
                                counts[idx].saturating_add(1)
                            } else {
                                counts[idx].saturating_sub(1)
                            };
                        }
                    }
                }
            } else if direct_disk {
                g.map.for_each_disk(pos, FOREIGN_BORDER_RADIUS, |p| {
                    if let Some(idx) = g.map.tiles.index_of(p) {
                        counts[idx] = if add {
                            counts[idx].saturating_add(1)
                        } else {
                            counts[idx].saturating_sub(1)
                        };
                    }
                });
            } else {
                for p in g.map.disk(pos, FOREIGN_BORDER_RADIUS) {
                    if let Some(idx) = g.map.tiles.index_of(p) {
                        counts[idx] = if add {
                            counts[idx].saturating_add(1)
                        } else {
                            counts[idx].saturating_sub(1)
                        };
                    }
                }
            }
        };

        // Fast check #2 & #3: check cached entries for unchanged or small-delta
        // (<= 48 flipped tiles) foreign-major ownership updates, patching
        // `counts` incrementally instead of recomputing all 3,400 disks.
        if can_cache {
            const MAX_DELTA_FLIPS: usize = 48;
            let hit = BORDER_CACHE.with(|cell| {
                let mut slots_tbl = cell.borrow_mut();
                let pair = slots_tbl.get_mut(pid)?;
                for way in 0..2 {
                    let Some(entry) = pair[way].as_mut() else {
                        continue;
                    };
                    if entry.tile_count != tile_count
                        || entry.width != w
                        || entry.height != h
                        || entry.topology != topology
                        || entry.has_sphere != has_sphere
                        || !entry.grid.same_shape(&g.map.tiles)
                        || entry.owner_is_foreign.len() != tile_count
                    {
                        continue;
                    }
                    let same_city_meta = entry.cities_loc_stamp == cities_loc_stamp
                        && entry.foreign_major_mask == foreign_major_mask;
                    let mut flips: [(usize, bool); MAX_DELTA_FLIPS] = [(0, false); MAX_DELTA_FLIPS];
                    let mut flip_len = 0usize;
                    let mut overflow = false;
                    let mut used_writes = false;
                    if same_city_meta && entry.tiles_state_id != 0 {
                        if let Some(written) =
                            g.map.tiles.single_writes_since_state(entry.tiles_state_id)
                        {
                            if written.len() <= 256 && written.iter().all(|&(_, _, p)| p.is_some())
                            {
                                used_writes = true;
                                for &(_, _, pos_opt) in written {
                                    let Some(widx) =
                                        pos_opt.and_then(|wpos| g.map.tiles.index_of(wpos))
                                    else {
                                        overflow = true;
                                        break;
                                    };
                                    let now_fm =
                                        tiles_slice[widx].owner_city.is_some_and(is_foreign_city);
                                    if entry.owner_is_foreign[widx] != u8::from(now_fm) {
                                        // Deduplicate repeated writes to the same tile index.
                                        let mut seen = false;
                                        for f in &mut flips[..flip_len] {
                                            if f.0 == widx {
                                                f.1 = now_fm;
                                                seen = true;
                                                break;
                                            }
                                        }
                                        if !seen {
                                            if flip_len < MAX_DELTA_FLIPS {
                                                flips[flip_len] = (widx, now_fm);
                                                flip_len += 1;
                                            } else {
                                                overflow = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if !used_writes {
                        for (idx, (t, &was)) in tiles_slice
                            .iter()
                            .zip(entry.owner_is_foreign.iter())
                            .enumerate()
                        {
                            let now_fm = t.owner_city.is_some_and(is_foreign_city);
                            if was != u8::from(now_fm) {
                                if flip_len < MAX_DELTA_FLIPS {
                                    flips[flip_len] = (idx, now_fm);
                                    flip_len += 1;
                                } else {
                                    overflow = true;
                                    break;
                                }
                            }
                        }
                    }
                    if overflow {
                        continue;
                    }
                    if flip_len > 0 {
                        let counts_mut = Arc::make_mut(&mut entry.counts);
                        for &(idx, now_fm) in &flips[..flip_len] {
                            let was = entry.owner_is_foreign[idx] != 0;
                            if was != now_fm {
                                entry.owner_is_foreign[idx] = u8::from(now_fm);
                                apply_disk(tiles_slice[idx].pos, now_fm, counts_mut);
                            }
                        }
                    }
                    entry.cities_loc_stamp = cities_loc_stamp;
                    entry.foreign_major_mask = foreign_major_mask;
                    entry.grid = g.map.tiles.weak_token();
                    entry.tiles_state_id = g.map.tiles.state_id();
                    entry.write_chain = g.map.tiles.write_chain();
                    let out = Arc::clone(&entry.counts);
                    if way == 1 {
                        pair.swap(0, 1);
                    }
                    return Some(out);
                }
                None
            });
            if let Some(counts) = hit {
                return counts;
            }
        }

        let mut counts = vec![0u8; tile_count];
        let mut owner_is_foreign = if can_cache {
            vec![0u8; tile_count]
        } else {
            Vec::new()
        };
        if any_foreign {
            for (tidx, tile) in tiles_slice.iter().enumerate() {
                let Some(cid) = tile.owner_city else {
                    continue;
                };
                if !is_foreign_city(cid) {
                    continue;
                }
                if can_cache {
                    owner_is_foreign[tidx] = 1;
                }
                apply_disk(tile.pos, true, &mut counts);
            }
        }
        let counts = Arc::new(counts);
        if can_cache {
            BORDER_CACHE.with(|cell| {
                let mut slots_tbl = cell.borrow_mut();
                if slots_tbl.len() <= pid {
                    slots_tbl.resize_with(pid + 1, || [None, None]);
                }
                let pair = &mut slots_tbl[pid];
                pair.swap(0, 1);
                pair[0] = Some(ForeignBorderCache {
                    tile_count,
                    width: w,
                    height: h,
                    topology,
                    has_sphere,
                    cities_loc_stamp,
                    foreign_major_mask,
                    tiles_state_id: g.map.tiles.state_id(),
                    write_chain: g.map.tiles.write_chain(),
                    grid: g.map.tiles.weak_token(),
                    owner_is_foreign,
                    counts: Arc::clone(&counts),
                });
            });
        }
        counts
    }

    #[allow(clippy::too_many_arguments)]
    fn site_safety_penalty_for_scan(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        pos_idx: Option<usize>,
        risk: f64,
        support_distance: Option<i32>,
        threats: &SiteThreats<'_>,
        provocation_waived: bool,
        shared_border_counts: Option<&std::cell::OnceCell<Arc<Vec<u8>>>>,
    ) -> f64 {
        let isolation = support_distance
            .filter(|distance| *distance > 6)
            .map(|distance| (distance - 6).min(8) as f64 * 3.5)
            .unwrap_or(0.0);
        let provocation =
            if self.settlement_safety && threats.has_foreign_major_cities && !provocation_waived {
                // Short scans (such as `settle_site_exists`, ~1.4 sites on average)
                // evaluate far fewer tiles directly than a full-map foreign border
                // sweep touches; build the map-wide table lazily only once a scan
                // actually queries many sites.
                const LAZY_BORDER_TABLE_THRESHOLD: u32 = 16;
                let border_cell = shared_border_counts.unwrap_or(&threats.foreign_border_counts);
                let queries = threats.border_queries.get();
                if let Some(counts) = border_cell.get() {
                    match pos_idx {
                        Some(idx) => (counts[idx] as f64 * FOREIGN_BORDER_TILE_PENALTY)
                            .min(FOREIGN_BORDER_PENALTY_CAP),
                        None => self.foreign_border_pressure(g, pid, pos),
                    }
                } else if queries < LAZY_BORDER_TABLE_THRESHOLD {
                    threats.border_queries.set(queries + 1);
                    self.foreign_border_pressure(g, pid, pos)
                } else {
                    let counts =
                        border_cell.get_or_init(|| Self::build_foreign_border_counts(g, pid));
                    match pos_idx {
                        Some(idx) => (counts[idx] as f64 * FOREIGN_BORDER_TILE_PENALTY)
                            .min(FOREIGN_BORDER_PENALTY_CAP),
                        None => self.foreign_border_pressure(g, pid, pos),
                    }
                }
            } else {
                0.0
            };
        risk + isolation + provocation
    }

    fn site_safety_penalty(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        risk: f64,
        support_distance: Option<i32>,
    ) -> f64 {
        let isolation = support_distance
            .filter(|distance| *distance > 6)
            .map(|distance| (distance - 6).min(8) as f64 * 3.5)
            .unwrap_or(0.0);
        // ★★★★ A SITE PRESSED AGAINST A RIVAL'S BORDER IS A PROVOCATION, and
        // on the live Settler seat it has been answered with a war three times
        // in five games, each within ten turns of the founding, each costing
        // cities: T021044Z Puteoli (t65, "worth −22.7", beside Babylon → war
        // t67, two cities lost), T040537Z Ostia (t53) and Mediolanum (t66)
        // beside an unseen Khmer → war t61, both captured and the capital with
        // them, T045316Z Lugdunum/Mediolanum (t52/56) beside Sweden → war t60.
        // Firaxis' AI holds a grievance for settling near it and reads a
        // border-hugging city as the weak one to take; nothing in the site
        // value knew a border was there — the loyalty forecast asks about
        // cities, and the cities were in fog. The border is visible ground.
        // Behind `settlement_safety`, the live seat's settler-survival gate.
        // `contested_land_first`: pressing a neighbour's border is the point
        // where the ground is contested and the army can hold it. See
        // `advanced/contested_land.rs`.
        let provocation =
            if self.settlement_safety && !self.contested_land_waives_provocation(g, pid, pos) {
                self.foreign_border_pressure(g, pid, pos)
            } else {
                0.0
            };
        risk + isolation + provocation
    }

    /// How much of the ground within `FOREIGN_BORDER_RADIUS` of `pos` a rival
    /// major already owns, priced per tile and capped. See
    /// `settlement_safety_penalty`.
    pub(super) fn foreign_border_pressure(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        let owned = g.map.disk_count(pos, FOREIGN_BORDER_RADIUS, |tile| {
            g.map
                .get(tile)
                .and_then(|t| t.owner_city)
                .and_then(|city| g.cities.get(&city))
                .map(|city| city.owner)
                .is_some_and(|owner| {
                    owner != pid
                        && g.players
                            .get(owner)
                            .is_some_and(|p| p.alive && !p.is_minor && !p.is_barbarian)
                })
        });
        (owned as f64 * FOREIGN_BORDER_TILE_PENALTY).min(FOREIGN_BORDER_PENALTY_CAP)
    }

    /// How well a site can be held, on the same scale `settle_value` uses for
    /// everything else. Never positive: this only ever discounts a site.
    ///
    /// Two terms, for the two things the shipped score is silent about. A camp
    /// or barbarian city nearby is what actually takes new cities, and it is
    /// filtered out of the rival-proximity penalty above. Distance from the
    /// empire's own nearest city decides whether help can arrive at all: the
    /// measured loss lands at city age ten, which is less time than a soldier
    /// needs to cross open ground.
    ///
    /// Six tiles is the same threshold the rival-proximity penalty uses, and
    /// the isolation term is capped so a first city — which has no other city
    /// to be near — cannot be discounted without bound.
    pub(super) fn defensibility(&self, g: &Game, pid: usize, pos: Pos) -> f64 {
        let camp_distance = g
            .barb_camps
            .keys()
            .chain(
                g.cities
                    .values()
                    .filter(|city| g.players[city.owner].is_barbarian)
                    .map(|city| &city.pos),
            )
            .map(|camp| g.wdist_capped(pos, *camp, 6))
            .min()
            .unwrap_or(20);
        let exposure = match camp_distance < 6 {
            true => (6 - camp_distance) as f64 * 7.0,
            false => 0.0,
        };
        let support_distance = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| g.wdist_capped(pos, city.pos, 12))
            .min()
            .unwrap_or(0);
        let isolation = match support_distance > 6 {
            true => (support_distance - 6).min(6) as f64 * 5.0,
            false => 0.0,
        };
        -(exposure + isolation)
    }

    /// Rank settleable ground the way this agent would, for a caller outside the
    /// engine.
    ///
    /// `civvis-advise` uses this to turn a mirrored Civilization VI board into a
    /// settle plan the control mod can prefer. It is deliberately the SAME ranking
    /// the agent settles by — a plan derived from a second, parallel notion of a good
    /// site would be measuring something no CIVVIS game has ever played.
    ///
    /// ⚠ `from` and the returned positions are AXIAL, like everything else in the
    /// engine. The Civilization VI export is OFFSET; convert at the boundary with
    /// `hex::offset_to_axial`. Getting this wrong is silent — both are pairs of small
    /// integers — and it cost this project a run that reported "no legal revealed
    /// site" on a map with 323 revealed plots.
    pub fn settle_ranking(&self, g: &Game, pid: usize, from: Pos, radius: i32) -> Vec<(Pos, f64)> {
        self.settle_sites(g, pid, from, radius)
    }

    pub(super) fn settle_sites(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        radius: i32,
    ) -> Vec<(Pos, f64)> {
        self.settle_sites_with_limit(g, pid, from, radius, None)
    }

    pub(super) fn settle_sites_with_limit(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        radius: i32,
        prefilter_limit: Option<usize>,
    ) -> Vec<(Pos, f64)> {
        self.settle_sites_with_limit_cached(g, pid, from, radius, prefilter_limit, None)
    }

    pub(super) fn settle_sites_with_limit_cached(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        radius: i32,
        prefilter_limit: Option<usize>,
        score_cache: Option<&mut SettlementScores>,
    ) -> Vec<(Pos, f64)> {
        self.settle_sites_scanning(
            g,
            pid,
            from,
            radius,
            prefilter_limit,
            score_cache,
            false,
            false,
        )
    }

    /// Whether any site this search would return exists, without ranking the
    /// ones it does not need.
    ///
    /// ★★★★★ FOUR OF THE SIX `best_settle_site` CALLERS ASK `.is_some()`. They
    /// discard a fully scored and sorted candidate list down to one bit, and
    /// the list is not cheap: each candidate runs `settle_value_visible`, whose
    /// static half is a growth forecast over the site's radius-2 disk.
    ///
    /// Measured on a 6-player 74×46 150-turn online game: 965 scans scored
    /// **148,673** candidates, and the first qualifying site appeared after
    /// **1.4** of them on average — every scan found one, none ran dry. An
    /// existence query therefore needs about 1% of the scoring the ranking
    /// query needs.
    ///
    /// This shares the ranking implementation rather than restating the
    /// candidate filter, because a second copy of that filter is a second
    /// place for "settleable" to drift.
    pub(super) fn settle_site_exists(&self, g: &Game, pid: usize, from: Pos, radius: i32) -> bool {
        !self
            .settle_sites_scanning(g, pid, from, radius, None, None, true, false)
            .is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn settle_sites_scanning(
        &self,
        g: &Game,
        pid: usize,
        from: Pos,
        radius: i32,
        prefilter_limit: Option<usize>,
        score_cache: Option<&mut SettlementScores>,
        stop_at_first: bool,
        include_emergency: bool,
    ) -> Vec<(Pos, f64)> {
        self.settle_sites_scanning_shared(
            g,
            pid,
            from,
            radius,
            prefilter_limit,
            score_cache,
            stop_at_first,
            include_emergency,
            None,
        )
    }
}

/// How far over its ground a site's static value reads: the forecast's two
/// rings, their neighbours for adjacency, water and wonder footprints, and
/// the third ring the science-wonder term reads, with one ring to spare.
const SETTLEMENT_ATLAS_GROUND_REACH: i32 = 5;

/// How far a city reaches into a site's static value: the rival-city
/// penalty inside six, and a city's owner read through its plots (three
/// rings) by the adjacency terms, with one ring to spare.
const SETTLEMENT_ATLAS_CITY_REACH: i32 = 8;

/// See `AdvancedAi::audit_settlement_atlas`.
fn settlement_atlas_audit() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_SETTLEMENT_ATLAS_AUDIT").is_some())
        || SETTLEMENT_ATLAS_TEST.with(|test| test.get().audit)
}

/// What a test on this thread asks of the atlas: `audit` derives every kept
/// value again, `forget` restarts empty as the atlas did before it kept
/// anything (the arm a same-game test compares against), and `audited`
/// counts the values the audit checked.
#[derive(Clone, Copy, Default)]
pub(super) struct SettlementAtlasTest {
    pub(super) audit: bool,
    pub(super) forget: bool,
    pub(super) audited: u64,
}

thread_local! {
    pub(super) static SETTLEMENT_ATLAS_TEST: std::cell::Cell<SettlementAtlasTest> =
        const { std::cell::Cell::new(SettlementAtlasTest { audit: false, forget: false, audited: 0 }) };
}

impl SettlementGround {
    fn new(
        g: &Game,
        inputs: SettlementInputs,
        explored: Option<&crate::explored_set::ExploredSet>,
    ) -> Self {
        Self {
            inputs,
            civ: g.players[inputs.pid].civ.clone(),
            rules: Arc::clone(&g.rules),
            tiles: g.map.tiles.clone(),
            observed_water: Arc::clone(&g.observed_fresh_water),
            explored: explored.map(|set| set.snapshot()),
        }
    }

    fn same_context(&self, g: &Game, inputs: SettlementInputs) -> bool {
        self.inputs == inputs
            && self.civ == g.players[inputs.pid].civ
            && Arc::ptr_eq(&self.rules, &g.rules)
            && (Arc::ptr_eq(&self.observed_water, &g.observed_fresh_water)
                || self.observed_water == g.observed_fresh_water)
    }

    pub(super) fn unchanged(
        &self,
        g: &Game,
        inputs: SettlementInputs,
        explored: Option<&crate::explored_set::ExploredSet>,
    ) -> bool {
        self.tiles.shares_tiles_with(&g.map.tiles)
            && self.same_context(g, inputs)
            && match (&self.explored, explored) {
                (Some(then), Some(now)) => then.matches(now),
                (None, None) => true,
                _ => false,
            }
    }

    /// An observed plot can change without a tile write. The third-ring
    /// Science check sees the plot, a second-ring bridge and its neighbours,
    /// all within the existing five-hex reach. Invalidate gains and losses.
    fn changed_plots(
        &self,
        g: &Game,
        inputs: SettlementInputs,
        explored: Option<&crate::explored_set::ExploredSet>,
    ) -> Option<Vec<Pos>> {
        if !self.same_context(g, inputs) {
            return None;
        }
        let old_state = self.tiles.state_id();
        let mut changed = if old_state != 0 && self.tiles.weak_token().same_shape(&g.map.tiles) {
            if let Some(writes) = g.map.tiles.single_writes_since_state(old_state) {
                if writes.is_empty() {
                    Vec::new()
                } else if writes.iter().all(|&(_, _, pos_opt)| pos_opt.is_some()) {
                    let old_tiles = self.tiles.values().as_slice();
                    let new_tiles = g.map.tiles.values().as_slice();
                    let mut out = Vec::with_capacity(writes.len());
                    let mut ok = true;
                    for &(_, _, pos_opt) in writes {
                        let pos = pos_opt.expect("checked positioned write");
                        match (self.tiles.index_of(pos), g.map.tiles.index_of(pos)) {
                            (Some(oi), Some(ni)) => {
                                if old_tiles[oi] != new_tiles[ni] {
                                    out.push(pos);
                                }
                            }
                            _ => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok {
                        if out.len() > 1 {
                            out.sort_unstable();
                            out.dedup();
                        }
                        out
                    } else {
                        self.tiles.differing_positions(&g.map.tiles)?
                    }
                } else {
                    self.tiles.differing_positions(&g.map.tiles)?
                }
            } else {
                self.tiles.differing_positions(&g.map.tiles)?
            }
        } else {
            self.tiles.differing_positions(&g.map.tiles)?
        };
        match (&self.explored, explored) {
            (Some(then), Some(now)) if !then.matches(now) => {
                then.symmetric_difference_into(now, &mut changed);
            }
            (Some(_), Some(_)) | (None, None) => {}
            _ => return None,
        }
        Some(changed)
    }
}

impl SettlementAtlas {
    /// Refresh the atlas after a change of turn, view or settlement inputs.
    ///
    /// It used to start empty. A static value reads only the ground within
    /// [`SETTLEMENT_ATLAS_GROUND_REACH`] of its site, the cities within
    /// [`SETTLEMENT_ATLAS_CITY_REACH`] and the seat's settlement inputs, and between
    /// two restarts of one seat almost none of that moves (2026-11-22: 97 to
    /// 98% of the values a gene-screen game derived again were the values
    /// it had derived before). So a value is kept when its inputs are
    /// the same and nothing in reach changed: the ground compared tile for
    /// tile against the ground of the last restart, and the cities as
    /// `(id, position, owner)`. Anything else is derived afresh, as before.
    fn restart(
        &mut self,
        g: &Game,
        inputs: SettlementInputs,
        explored: Option<&crate::explored_set::ExploredSet>,
    ) {
        // Cities uses IdMap, whose iteration is in ascending ID order.
        let cities: Vec<(u32, Pos, usize)> = g
            .cities
            .values()
            .map(|city| (city.id, city.pos, city.owner))
            .collect();
        let forget = SETTLEMENT_ATLAS_TEST.with(|test| test.get().forget);
        if !self.values.is_empty() {
            let changed = self
                .ground
                .as_ref()
                .filter(|_| !forget)
                .and_then(|ground| ground.changed_plots(g, inputs, explored));
            match changed {
                Some(changed) => {
                    for pos in changed {
                        self.values
                            .remove_disk(&g.map, pos, SETTLEMENT_ATLAS_GROUND_REACH);
                    }
                    let mut before = self.cities.iter().peekable();
                    let mut after = cities.iter().peekable();
                    loop {
                        let city = match (before.peek(), after.peek()) {
                            (None, None) => break,
                            (Some(old), Some(new)) if old == new => {
                                before.next();
                                after.next();
                                continue;
                            }
                            (Some(old), Some(new)) if old.0 == new.0 => {
                                self.values
                                    .remove_disk(&g.map, old.1, SETTLEMENT_ATLAS_CITY_REACH);
                                before.next();
                                after.next()
                            }
                            (Some(old), Some(new)) if old.0 < new.0 => before.next(),
                            (Some(_), Some(_)) | (None, Some(_)) => after.next(),
                            (Some(_), None) => before.next(),
                        };
                        if let Some(city) = city {
                            self.values
                                .remove_disk(&g.map, city.1, SETTLEMENT_ATLAS_CITY_REACH);
                        }
                    }
                }
                None => self.values.clear(),
            }
        }
        self.turn = Some(g.turn);
        self.map_epoch = g.map.tiles.epoch();
        self.revision += 1;
        self.ground = Some(SettlementGround::new(g, inputs, explored));
        self.cities = cities;
    }
}

#[cfg(test)]
mod atlas_keeping_tests;
#[cfg(test)]
mod founding_yields_tests;
#[cfg(test)]
mod maya_ring_tests;
#[cfg(test)]
mod native_scout_retreat_tests;

/// `CIVVIS_SETTLE_PREFILTER_AUDIT`: read once per process.
fn settle_prefilter_audit() -> bool {
    static AUDIT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AUDIT.get_or_init(|| std::env::var_os("CIVVIS_SETTLE_PREFILTER_AUDIT").is_some())
}

#[cfg(test)]
mod menelik_hill_tests;
