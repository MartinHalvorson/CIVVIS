//! District adjacency calculator: what every district would earn at every
//! candidate plot, before anything is built.
//!
//! [`Game::district_adjacency`] answers what a district *does* earn where it
//! stands.  Planning needs the other direction — every plot a district *could*
//! stand on, ranked, with the ledger that explains each figure — and it needs
//! two assumptions live yields must never make: a city center that does not
//! exist yet (settlement planning) and foundations counted as the districts
//! they will become (build-order planning).  Those assumptions are a
//! [`PlanAssumption`] threaded through the one adjacency implementation in
//! `game.rs`, so the calculator can never drift from what the engine pays.
//!
//! Consumers: `AdvancedAi::settle_value` (a site's district potential),
//! production site ranking (via `district_yields`, unchanged), and the
//! server's `GET /adjacency` for anyone planning against a live game.

use super::city::{with_district_adj_cache, CachedDistrictAdj};
use super::{AdjacencySource, Game};
use crate::name::Name;
use crate::rules::{AdjacencyCount, Yields};
use crate::shared_sort::SharedSort;
use crate::Pos;
use std::sync::{Arc, OnceLock, Weak};

/// Interned names used on the district-adjacency hot path, resolved once per
/// process instead of via a dozen `OnceLock` checks per adjacency call.
pub(in crate::game) struct AdjacencyNames {
    pub(in crate::game) mountain: Name,
    pub(in crate::game) forest: Name,
    pub(in crate::game) jungle: Name,
    pub(in crate::game) marsh: Name,
    pub(in crate::game) floodplains: Name,
    pub(in crate::game) ice: Name,
    pub(in crate::game) oasis: Name,
    pub(in crate::game) coast: Name,
    pub(in crate::game) lake: Name,
    pub(in crate::game) reef: Name,
    pub(in crate::game) great_barrier_reef: Name,
    pub(in crate::game) geothermal_fissure: Name,
    pub(in crate::game) pamukkale: Name,
    pub(in crate::game) national_park: Name,
    pub(in crate::game) mine: Name,
    pub(in crate::game) campus: Name,
    pub(in crate::game) holy_site: Name,
    pub(in crate::game) commercial_hub: Name,
    pub(in crate::game) harbor: Name,
    pub(in crate::game) theater_square: Name,
    pub(in crate::game) industrial_zone: Name,
    pub(in crate::game) mountain_wonder_adj: Name,
    pub(in crate::game) holy_site_woods_adj: Name,
    pub(in crate::game) campus_adj_pct: Name,
    pub(in crate::game) holy_site_adj_pct: Name,
    pub(in crate::game) commercial_hub_adj_pct: Name,
    pub(in crate::game) harbor_adj_pct: Name,
    pub(in crate::game) theater_square_adj_pct: Name,
    pub(in crate::game) industrial_zone_adj_pct: Name,
    pub(in crate::game) commercial_harbor_adj_pct: Name,
}

impl AdjacencyNames {
    #[inline]
    pub(in crate::game) fn get() -> &'static Self {
        static NAMES: OnceLock<AdjacencyNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            mountain: Name::new("mountain"),
            forest: Name::new("forest"),
            jungle: Name::new("jungle"),
            marsh: Name::new("marsh"),
            floodplains: Name::new("floodplains"),
            ice: Name::new("ice"),
            oasis: Name::new("oasis"),
            coast: Name::new("coast"),
            lake: Name::new("lake"),
            reef: Name::new("reef"),
            great_barrier_reef: Name::new("great_barrier_reef"),
            geothermal_fissure: Name::new("geothermal_fissure"),
            pamukkale: Name::new("pamukkale"),
            national_park: Name::new("national_park"),
            mine: Name::new("mine"),
            campus: Name::new("campus"),
            holy_site: Name::new("holy_site"),
            commercial_hub: Name::new("commercial_hub"),
            harbor: Name::new("harbor"),
            theater_square: Name::new("theater_square"),
            industrial_zone: Name::new("industrial_zone"),
            mountain_wonder_adj: Name::new("mountain_commercial_industrial_theater_adjacency"),
            holy_site_woods_adj: Name::new("holy_site_woods_adjacency"),
            campus_adj_pct: Name::new("campus_adjacency_pct"),
            holy_site_adj_pct: Name::new("holy_site_adjacency_pct"),
            commercial_hub_adj_pct: Name::new("commercial_hub_adjacency_pct"),
            harbor_adj_pct: Name::new("harbor_adjacency_pct"),
            theater_square_adj_pct: Name::new("theater_square_adjacency_pct"),
            industrial_zone_adj_pct: Name::new("industrial_zone_adjacency_pct"),
            commercial_harbor_adj_pct: Name::new("commercial_harbor_adjacency_pct"),
        })
    }
}

/// Precomputed six-neighbor counts shared across every district priced at one
/// plot during settlement scanning and single-district adjacency queries.
#[derive(Clone, Copy, Default)]
pub(in crate::game) struct NeighborAdjacencySummary {
    pub(in crate::game) mountains: u8,
    pub(in crate::game) forests: u8,
    pub(in crate::game) jungles: u8,
    pub(in crate::game) reefs: u8,
    pub(in crate::game) gbrs: u8,
    pub(in crate::game) geothermals: u8,
    pub(in crate::game) pamukkales: u8,
    pub(in crate::game) wonders: u8,
    pub(in crate::game) resources: u8,
    pub(in crate::game) natural_wonders: u8,
    pub(in crate::game) sea_resources: u8,
    pub(in crate::game) strategic_resources: u8,
    pub(in crate::game) luxury_resources: u8,
    pub(in crate::game) has_cached_counts: bool,
    pub(in crate::game) has_possible_natural_wonder: bool,
    pub(in crate::game) has_district_or_foundation: bool,
    pub(in crate::game) has_owner_city: bool,
    pub(in crate::game) improvement_mask: u64,
    pub(in crate::game) family_mask: u64,
}

impl NeighborAdjacencySummary {
    #[inline]
    pub(in crate::game) fn from_neighbors_cached(
        neighbors: &[Option<&crate::world::Tile>; 6],
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
        include_foundations: bool,
    ) -> Self {
        let mut s = Self {
            has_cached_counts: cache.is_some(),
            ..Self::default()
        };
        for t in neighbors.iter().flatten() {
            if t.terrain == names.mountain {
                s.mountains += 1;
            }
            if let Some(feature) = t.feature {
                if let Some(c) = cache {
                    let tag = c.feature_tag(feature);
                    if tag != 0 {
                        match tag & 0x7F {
                            CachedDistrictAdj::FEAT_FOREST => s.forests += 1,
                            CachedDistrictAdj::FEAT_JUNGLE => s.jungles += 1,
                            CachedDistrictAdj::FEAT_REEF => s.reefs += 1,
                            CachedDistrictAdj::FEAT_GEOTHERMAL => s.geothermals += 1,
                            CachedDistrictAdj::FEAT_GBR => {
                                s.reefs += 1;
                                s.gbrs += 1;
                            }
                            CachedDistrictAdj::FEAT_PAMUKKALE => {
                                s.pamukkales += 1;
                            }
                            _ => {}
                        }
                        if (tag & CachedDistrictAdj::FEAT_NW_BIT) != 0 {
                            s.natural_wonders += 1;
                        }
                    }
                } else if feature == names.forest {
                    s.forests += 1;
                } else if feature == names.jungle {
                    s.jungles += 1;
                } else if feature == names.reef {
                    s.reefs += 1;
                } else if feature == names.great_barrier_reef {
                    s.reefs += 1;
                    s.gbrs += 1;
                    s.has_possible_natural_wonder = true;
                } else if feature == names.geothermal_fissure {
                    s.geothermals += 1;
                } else if feature == names.pamukkale {
                    s.pamukkales += 1;
                    s.has_possible_natural_wonder = true;
                } else if feature != names.marsh
                    && feature != names.floodplains
                    && feature != names.ice
                    && feature != names.oasis
                {
                    s.has_possible_natural_wonder = true;
                }
            }
            if t.wonder.is_some() {
                s.wonders += 1;
            }
            if let Some(resource) = t.resource {
                s.resources += 1;
                if let Some(c) = cache {
                    if c.is_water_terrain(t.terrain) {
                        s.sea_resources += 1;
                    }
                    match c.resource_tag(resource) {
                        CachedDistrictAdj::RES_STRATEGIC => s.strategic_resources += 1,
                        CachedDistrictAdj::RES_LUXURY => s.luxury_resources += 1,
                        _ => {}
                    }
                }
            }
            if let Some(imp) = t.improvement {
                s.improvement_mask |= 1u64 << (imp.id() & 63);
            }
            if t.district.is_some() || t.district_foundation.is_some() {
                s.has_district_or_foundation = true;
                if let Some(c) = cache {
                    if !t.pillaged {
                        if let Some(district) = t.district {
                            let fam = c.family(district);
                            s.family_mask |= 1u64 << (fam.id() & 63);
                        }
                    }
                    if include_foundations {
                        if let Some(foundation) = t.district_foundation.as_ref() {
                            let fam = c.family(foundation.district);
                            s.family_mask |= 1u64 << (fam.id() & 63);
                        }
                    }
                }
            }
            if t.owner_city.is_some() {
                s.has_owner_city = true;
            }
        }
        s
    }
}

/// Flattened adjacency rule entry for fast settlement-scan evaluation without
/// walking `spec.adjacency`'s `BTreeMap` or querying `SpecMap` per plot.
#[derive(Clone, Copy)]
pub(in crate::game) struct CompactAdjacencyRule {
    pub(in crate::game) kind: AdjacencyCount,
    /// `0..=5` for single-yield (food, production, gold, science, culture,
    /// faith), `6` for multi-yield stored at `multi_index`.
    pub(in crate::game) yield_slot: u8,
    pub(in crate::game) multi_index: u16,
    pub(in crate::game) amount: f64,
}

impl CompactAdjacencyRule {
    pub(in crate::game) fn from_bonus(
        kind: AdjacencyCount,
        bonus: Yields,
        multi: &mut Vec<Yields>,
    ) -> Self {
        let fields = [
            bonus.food,
            bonus.production,
            bonus.gold,
            bonus.science,
            bonus.culture,
            bonus.faith,
        ];
        let mut single: Option<(u8, f64)> = None;
        for (idx, &val) in fields.iter().enumerate() {
            if val != 0.0 {
                if single.is_some() {
                    let multi_index = multi.len() as u16;
                    multi.push(bonus);
                    return Self {
                        kind,
                        yield_slot: 6,
                        multi_index,
                        amount: 0.0,
                    };
                }
                single = Some((idx as u8, val));
            }
        }
        match single {
            Some((yield_slot, amount)) => Self {
                kind,
                yield_slot,
                multi_index: 0,
                amount,
            },
            None => Self {
                kind,
                yield_slot: 0,
                multi_index: 0,
                amount: 0.0,
            },
        }
    }
}

/// Pre-decoded placement rule for one adjacency-bearing district in a
/// settlement scan, avoiding per-plot `rules.districts` lookups and string
/// matching inside [`Game::settlement_plot_adjacencies_indexed`].
#[derive(Clone, Copy)]
enum SettlementPlacement {
    CoastOrWaterPark,
    FlatLand,
    Hills,
    HillsAdjacentCity,
    NotAdjacentCity,
    Forest,
    VietnamFeature,
    Never,
    Land,
    WaterMatch(bool),
}

impl SettlementPlacement {
    fn of(spec: &crate::rules::DistrictSpec) -> Self {
        match spec.placement.as_str() {
            "coast" | "water_park" => Self::CoastOrWaterPark,
            "flat_land" => Self::FlatLand,
            "hills" => Self::Hills,
            "hills_adjacent_city" => Self::HillsAdjacentCity,
            "not_adjacent_city" => Self::NotAdjacentCity,
            "forest" => Self::Forest,
            "vietnam_feature" => Self::VietnamFeature,
            "aqueduct" | "dam" | "canal" => Self::Never,
            "land" | "" => {
                if spec.water {
                    Self::Never
                } else {
                    Self::Land
                }
            }
            _ => Self::WaterMatch(spec.water),
        }
    }
}

#[derive(Clone, Copy)]
struct PlannableDistrict {
    placement: SettlementPlacement,
    specialty: bool,
    depends_on_center: bool,
    adj_start: u16,
    adj_len: u16,
}

/// Immutable per-civilization flattened adjacency table built once per `Rules`
/// instance so settlement scans never repeat O(D^2) `plannable_districts` or
/// `CompactAdjacencyRule` vector construction.
struct CivPlannableTable {
    vietnam: bool,
    gaul: bool,
    districts: Box<[PlannableDistrict]>,
    adj_rules: Box<[CompactAdjacencyRule]>,
    multi_yields: Box<[Yields]>,
    /// When `districts.len() <= 8` and every adjacency rule of each district
    /// writes only to a single yield field `0..=5`, stores that yield slot per
    /// district so `PlotAdjacencies` can scan flat `[f64; 8]` rows directly.
    dense_yield_slots: Option<[u8; 8]>,
}

impl CivPlannableTable {
    fn build(rules: &crate::rules::Rules, civ: Option<&str>) -> Self {
        let mut districts = Vec::new();
        let mut adj_rules = Vec::new();
        let mut multi_yields = Vec::new();
        for (name, spec) in &rules.districts {
            if !spec.buildable || spec.adjacency.is_empty() {
                continue;
            }
            let allowed = match civ {
                Some(civ_name) => {
                    spec.unique_to.as_deref().is_none_or(|u| u == civ_name)
                        && !rules.districts.values().any(|candidate| {
                            candidate.replaces == Some(*name)
                                && candidate.unique_to.as_deref() == Some(civ_name)
                        })
                }
                None => spec.unique_to.is_none(),
            };
            if !allowed {
                continue;
            }
            let kinds = rules.district_adjacency_counts.get_interned(*name);
            let adj_start = adj_rules.len() as u16;
            for (index, (key, bonus)) in spec.adjacency.iter().enumerate() {
                let kind = kinds
                    .and_then(|kinds| kinds.get(index).copied())
                    .unwrap_or_else(|| rules.adjacency_count_of(key));
                adj_rules.push(CompactAdjacencyRule::from_bonus(
                    kind,
                    *bonus,
                    &mut multi_yields,
                ));
            }
            let adj_len = adj_rules.len() as u16 - adj_start;
            let depends_on_center =
                adj_rules[adj_start as usize..adj_rules.len()]
                    .iter()
                    .any(|rule| {
                        matches!(
                            rule.kind,
                            AdjacencyCount::District | AdjacencyCount::CityCenter
                        )
                    });
            districts.push(PlannableDistrict {
                placement: SettlementPlacement::of(spec),
                specialty: spec.specialty,
                depends_on_center,
                adj_start,
                adj_len,
            });
        }
        let dense_yield_slots = if districts.len() <= 8 {
            let mut slots = [0u8; 8];
            let mut ok = true;
            for (idx, d) in districts.iter().enumerate() {
                let mut single: Option<u8> = None;
                for rule in &adj_rules[d.adj_start as usize..(d.adj_start + d.adj_len) as usize] {
                    if rule.yield_slot >= 6 {
                        ok = false;
                        break;
                    }
                    if rule.amount != 0.0 {
                        if let Some(prev) = single {
                            if prev != rule.yield_slot {
                                ok = false;
                                break;
                            }
                        } else {
                            single = Some(rule.yield_slot);
                        }
                    }
                }
                if !ok {
                    break;
                }
                slots[idx] = single.unwrap_or(0);
            }
            ok.then_some(slots)
        } else {
            None
        };
        Self {
            vietnam: civ == Some("Vietnam"),
            gaul: civ == Some("Gaul"),
            districts: districts.into_boxed_slice(),
            adj_rules: adj_rules.into_boxed_slice(),
            multi_yields: multi_yields.into_boxed_slice(),
            dense_yield_slots,
        }
    }
}

/// Per-`Rules` lookup tables for settlement adjacency scanning, stored in a
/// 4-slot MRU TLS ring so alternating live world `Rules` and redacted-view
/// `Rules` never thrash.
struct AdjRulesCache {
    rules_ptr: usize,
    rules_weak: Weak<crate::rules::Rules>,
    /// `bit 0 = passable`, `bit 1 = unknown`.
    terrain_flags: Vec<u8>,
    /// `bit 0 = impassable`, `bit 1 = natural_wonder`.
    feature_flags: Vec<u8>,
    /// True when the resource's class is neither `"bonus"` nor `"artifact"`.
    resource_blocks_district: Vec<bool>,
    default_plannable: Arc<CivPlannableTable>,
    unique_civs: crate::fast_map::FastMap<Box<str>, Arc<CivPlannableTable>>,
}

impl AdjRulesCache {
    fn build(rules: &Arc<crate::rules::Rules>) -> Self {
        let mut terrain_flags = Vec::new();
        for (name, spec) in &rules.terrains {
            let id = name.id() as usize;
            if id >= terrain_flags.len() {
                terrain_flags.resize(id + 1, 0);
            }
            terrain_flags[id] = u8::from(spec.passable) | (u8::from(spec.unknown) << 1);
        }
        let mut feature_flags = Vec::new();
        for (name, spec) in &rules.features {
            let id = name.id() as usize;
            if id >= feature_flags.len() {
                feature_flags.resize(id + 1, 0);
            }
            feature_flags[id] = u8::from(spec.impassable) | (u8::from(spec.natural_wonder) << 1);
        }
        let mut resource_blocks_district = Vec::new();
        for (name, spec) in &rules.resources {
            let id = name.id() as usize;
            if id >= resource_blocks_district.len() {
                resource_blocks_district.resize(id + 1, false);
            }
            resource_blocks_district[id] = !matches!(spec.class.as_str(), "bonus" | "artifact");
        }
        let default_plannable = Arc::new(CivPlannableTable::build(rules, None));
        let mut unique_civs: crate::fast_map::FastMap<Box<str>, Arc<CivPlannableTable>> =
            crate::fast_map::FastMap::default();
        for civ in ["Vietnam", "Gaul"] {
            unique_civs
                .entry(civ.into())
                .or_insert_with(|| Arc::new(CivPlannableTable::build(rules, Some(civ))));
        }
        for spec in rules.districts.values() {
            if let Some(civ) = spec.unique_to.as_deref() {
                if !unique_civs.contains_key(civ) {
                    unique_civs.insert(
                        civ.into(),
                        Arc::new(CivPlannableTable::build(rules, Some(civ))),
                    );
                }
            }
        }
        Self {
            rules_ptr: Arc::as_ptr(rules) as usize,
            rules_weak: Arc::downgrade(rules),
            terrain_flags,
            feature_flags,
            resource_blocks_district,
            default_plannable,
            unique_civs,
        }
    }

    fn with_rules<R>(rules: &Arc<crate::rules::Rules>, f: impl FnOnce(&Self) -> R) -> R {
        thread_local! {
            static TABLES: std::cell::RefCell<[Option<AdjRulesCache>; 4]> =
                const { std::cell::RefCell::new([None, None, None, None]) };
        }
        let rules_ptr = Arc::as_ptr(rules) as usize;
        TABLES.with(|cell| {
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
                .expect("adjacency rules cache initialized"))
        })
    }

    #[inline]
    fn table_for(&self, civ: &str) -> Arc<CivPlannableTable> {
        self.unique_civs
            .get(civ)
            .map_or_else(|| Arc::clone(&self.default_plannable), Arc::clone)
    }

    #[inline]
    fn is_passable(&self, tile: &crate::world::Tile) -> bool {
        if let Some(f) = tile.feature {
            if (self
                .feature_flags
                .get(f.id() as usize)
                .copied()
                .unwrap_or(0)
                & 1)
                != 0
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
    fn is_natural_wonder(&self, feature: Name) -> bool {
        (self
            .feature_flags
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(0)
            & 2)
            != 0
    }

    #[inline]
    fn resource_blocks(&self, resource: Name) -> bool {
        self.resource_blocks_district
            .get(resource.id() as usize)
            .copied()
            .unwrap_or(false)
    }
}

/// District adjacency one settlement scan has already priced, by plot and
/// district. See [`Game::settlement_adjacency_summary_from_positions`].
/// What one plot of a settlement scan pays: each placeable district's index
/// in the scan's `plannable_districts` list, with its adjacency.  Only plots
/// that do not neighbour the scanned center are kept (see
/// [`Game::settlement_adjacency_summary_from_positions`]).
///
/// Caches the player's `plannable_districts(pid, true)` list, pre-flattened
/// adjacency rules, and per-center `bests` scratch buffer, and switches to a
/// generation-stamped flat grid-indexed table on multi-center scans so
/// one-shot callers do not pay a map-sized allocation while TLS scratch scans
/// reuse existing allocations across batches with O(1) resets.
#[derive(Default)]
pub(crate) struct PlotAdjacencies {
    pid: Option<usize>,
    civ: String,
    rules_ptr: usize,
    rules_weak: Weak<crate::rules::Rules>,
    tiles_state_id: u64,
    cities_gen: u64,
    cities_sig: u64,
    batch_verified: bool,
    persistent: bool,
    /// True when the active persistent scan stores per-tile `[f64; 8]` totals
    /// directly in `dense_gen` / `dense_non_adj` / `dense_adj` instead of
    /// indirect `slots` / `entries` / `entry_yields`.
    dense_active: bool,
    table: Option<Arc<CivPlannableTable>>,
    /// Per-district winning `(total, entry_idx)` for the current candidate center
    /// stored interleaved in one cache line (entry_idx indexes `entry_yields`, or
    /// `NON_PLAIN_ENTRY_BIT | k` into `temp_yields` when `total > 0.0`).
    best: Vec<(f64, u32)>,
    /// Rare non-plain-center yields collected for the current candidate center.
    temp_yields: Vec<Yields>,
    centers_seen: u32,
    gen: u32,
    /// Shared generation stamp per tile in dense mode (covers both non-adjacent
    /// and plain-center-adjacent rows, which are always populated together).
    dense_gen: Vec<u32>,
    /// Flat per-tile positive adjacency totals by district index (non-adjacent).
    dense_non_adj: Vec<[f64; 8]>,
    /// Flat per-tile positive adjacency totals by district index (adjacent to
    /// a plain candidate center).
    dense_adj: Vec<[f64; 8]>,
    /// Generation-stamped `(gen, start, len)` into `entries` indexed by
    /// `TileGrid::index_of`. Allocated lazily on the second center of a scan
    /// (or upfront for the persistent TLS scratch table).
    slots: Vec<(u32, u32, u32)>,
    /// Generation-stamped `(gen, start, len)` into `entries` for plots
    /// adjacent to a plain candidate center. Allocated lazily alongside `slots`.
    slots_adj: Vec<(u32, u32, u32)>,
    /// Non-adjacent plots cached during the first center before `slots` exists,
    /// keyed directly by tile index.
    first_center: Vec<(usize, u32, u32)>,
    /// Plain-center-adjacent plots cached during the first center before
    /// `slots_adj` exists, keyed directly by tile index.
    first_center_adj: Vec<(usize, u32, u32)>,
    /// Hot 16-byte `(district_index, total_yield)` entries scanned across the
    /// candidate disk without touching cold `Yields` payloads.
    entries: Vec<(u16, f64)>,
    /// Cold `Yields` payloads parallel to `entries`, read only once per winning
    /// district at the end of `settlement_adjacency_summary_from_indexed`.
    entry_yields: Vec<Yields>,
    /// Reusable miss scratch so `settlement_adjacency_summary_from_indexed`
    /// never zero-initializes a 592-byte stack buffer on warm-cache hits.
    missed: Vec<(usize, bool)>,
    #[cfg(test)]
    cached_plots: usize,
}

const NON_PLAIN_ENTRY_BIT: u32 = 1u32 << 31;

const PLOT_ADJACENCIES_POOL_CAP: usize = 8;

#[inline]
fn adj_dense_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CIVVIS_ADJ_DENSE_AUDIT")
            .ok()
            .is_some_and(|v| !v.is_empty() && v != "0")
    })
}

impl PlotAdjacencies {
    /// Run `f` with a thread-local persistent `PlotAdjacencies` table. Entries
    /// stay hot across consecutive scans on the same board state and across
    /// turns via incremental `TileGrid::single_writes_since_state` invalidation
    /// of mutated tiles and their six neighbors.
    pub(crate) fn with_scratch<R>(f: impl FnOnce(&mut Self) -> R) -> R {
        Self::with_scratch_slot(None, f)
    }

    /// Seat-aware variant of [`Self::with_scratch`] backed by an 8-slot MRU TLS
    /// pool so multi-seat turns keep each seat's cached plot adjacencies warm
    /// across turns instead of evicting one another on every seat switch.
    pub(crate) fn with_scratch_for<R>(
        game: &Game,
        pid: usize,
        f: impl FnOnce(&mut Self) -> R,
    ) -> R {
        Self::with_scratch_slot(Some((game, pid)), f)
    }

    fn with_scratch_slot<R>(target: Option<(&Game, usize)>, f: impl FnOnce(&mut Self) -> R) -> R {
        thread_local! {
            static SCRATCH_POOL: std::cell::RefCell<Vec<PlotAdjacencies>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        SCRATCH_POOL.with(|cell| match cell.try_borrow_mut() {
            Ok(mut pool) => {
                if let Some((game, pid)) = target {
                    let civ = game.players[pid].civ.as_str();
                    let cur_rules_ptr = Arc::as_ptr(&game.rules) as usize;
                    let cur_state_id = game.map.tiles.state_id();
                    let cur_cities_sig = Self::settlement_cities_sig(game);
                    let pos = if cur_state_id != 0 {
                        pool.iter()
                            .position(|p| {
                                p.pid == Some(pid)
                                    && p.rules_ptr == cur_rules_ptr
                                    && p.tiles_state_id == cur_state_id
                                    && p.cities_sig == cur_cities_sig
                                    && p.civ == civ
                            })
                            .or_else(|| {
                                pool.iter().position(|p| {
                                    p.pid == Some(pid)
                                        && p.rules_ptr == cur_rules_ptr
                                        && p.cities_sig == cur_cities_sig
                                        && p.civ == civ
                                })
                            })
                            .or_else(|| {
                                pool.iter().position(|p| {
                                    p.pid == Some(pid)
                                        && p.rules_ptr == cur_rules_ptr
                                        && p.civ == civ
                                })
                            })
                    } else {
                        pool.iter().position(|p| {
                            p.pid == Some(pid) && p.rules_ptr == cur_rules_ptr && p.civ == civ
                        })
                    };
                    if let Some(idx) = pos {
                        if idx != 0 {
                            pool[..=idx].rotate_right(1);
                        }
                    } else if pool.len() < PLOT_ADJACENCIES_POOL_CAP {
                        pool.insert(
                            0,
                            PlotAdjacencies {
                                persistent: true,
                                ..PlotAdjacencies::default()
                            },
                        );
                    } else {
                        pool.rotate_right(1);
                    }
                } else if pool.is_empty() {
                    pool.push(PlotAdjacencies {
                        persistent: true,
                        ..PlotAdjacencies::default()
                    });
                }
                let plots = &mut pool[0];
                plots.batch_verified = false;
                f(plots)
            }
            Err(_) => {
                let mut fallback = PlotAdjacencies::default();
                f(&mut fallback)
            }
        })
    }

    #[inline]
    fn settlement_cities_sig(game: &Game) -> u64 {
        game.cities.location_stamp() ^ (game.cities.len() as u64).rotate_left(17)
    }

    fn bump_gen(&mut self) {
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            if self.dense_active {
                self.dense_gen.fill(0);
            } else {
                self.slots.fill((0, 0, 0));
                self.slots_adj.fill((0, 0, 0));
            }
            self.gen = 1;
        }
    }

    fn promote_first_center(&mut self, tile_count: usize) {
        if self.gen == 0 {
            self.gen = 1;
        }
        let gen = self.gen;
        self.slots.resize(tile_count, (0, 0, 0));
        for (index, start, len) in self.first_center.drain(..) {
            self.slots[index] = (gen, start, len);
        }
        self.slots_adj.resize(tile_count, (0, 0, 0));
        for (index, start, len) in self.first_center_adj.drain(..) {
            self.slots_adj[index] = (gen, start, len);
        }
    }

    fn prepare_fast(&mut self, game: &Game, pid: usize) {
        let tile_count = game.map.tiles.len();
        let cur_rules_ptr = Arc::as_ptr(&game.rules) as usize;
        let cur_state_id = game.map.tiles.state_id();
        let cur_cities_gen = game.cities.generation();

        // Fast path inside an already-verified scan on an unchanged board:
        // avoids recomputing `cities_sig` or touching any rules TLS cache.
        if self.batch_verified
            && self.pid == Some(pid)
            && self.rules_ptr == cur_rules_ptr
            && self.tiles_state_id == cur_state_id
            && self.cities_gen == cur_cities_gen
            && if self.dense_active {
                self.dense_gen.len() == tile_count
            } else {
                self.slots.is_empty() || self.slots.len() == tile_count
            }
        {
            if !self.dense_active
                && self.centers_seen == 1
                && self.slots.is_empty()
                && tile_count > 0
            {
                self.promote_first_center(tile_count);
            }
            self.centers_seen = self.centers_seen.saturating_add(1);
            if !self.dense_active {
                self.best.fill((0.0, 0));
                if !self.temp_yields.is_empty() {
                    self.temp_yields.clear();
                }
            }
            return;
        }

        let civ = game.players[pid].civ.as_str();
        let cur_cities_sig = Self::settlement_cities_sig(game);
        let grid_len_ok = if self.dense_active {
            self.dense_gen.len() == tile_count
        } else {
            self.slots.len() == tile_count
        };
        let same_context = self.pid == Some(pid)
            && self.civ == civ
            && self.rules_ptr == cur_rules_ptr
            && self.rules_weak.strong_count() > 0
            && self.cities_sig == cur_cities_sig
            && self.tiles_state_id != 0
            && cur_state_id != 0
            && grid_len_ok
            && tile_count > 0;

        if same_context {
            if self.tiles_state_id == cur_state_id {
                self.cities_gen = cur_cities_gen;
                self.batch_verified = true;
                self.centers_seen = self.centers_seen.saturating_add(1);
                if !self.dense_active {
                    self.best.fill((0.0, 0));
                    if !self.temp_yields.is_empty() {
                        self.temp_yields.clear();
                    }
                }
                return;
            }
            if let Some(written) = game
                .map
                .tiles
                .single_writes_since_state(self.tiles_state_id)
            {
                let entries_ok =
                    self.dense_active || self.entries.len() <= tile_count.saturating_mul(16);
                if written.len() <= 128 && entries_ok {
                    let adj = game.map.cached_neighbor_indices();
                    for &(_, _, pos_opt) in written {
                        let Some(pos) = pos_opt else {
                            continue;
                        };
                        if let Some(idx) = game.map.tiles.index_of(pos) {
                            if self.dense_active {
                                self.dense_gen[idx] = 0;
                            } else {
                                self.slots[idx].0 = 0;
                                self.slots_adj[idx].0 = 0;
                            }
                            let fallback_nbrs;
                            let nbrs = match adj {
                                Some(a) => a[idx].as_slice(),
                                None => {
                                    fallback_nbrs = game.map.neighbor_indices(idx);
                                    fallback_nbrs.as_slice()
                                }
                            };
                            for &nb in nbrs {
                                let ni = nb as usize;
                                if self.dense_active {
                                    self.dense_gen[ni] = 0;
                                } else {
                                    self.slots[ni].0 = 0;
                                    self.slots_adj[ni].0 = 0;
                                }
                            }
                        }
                    }
                    self.tiles_state_id = cur_state_id;
                    self.cities_gen = cur_cities_gen;
                    self.batch_verified = true;
                    self.centers_seen = self.centers_seen.saturating_add(1);
                    if !self.dense_active {
                        self.best.fill((0.0, 0));
                        if !self.temp_yields.is_empty() {
                            self.temp_yields.clear();
                        }
                    }
                    return;
                }
            }
        }

        let need_table = self.table.is_none()
            || self.rules_ptr != cur_rules_ptr
            || self.rules_weak.strong_count() == 0
            || self.civ != civ;
        if need_table {
            let table = AdjRulesCache::with_rules(&game.rules, |rc| rc.table_for(civ));
            self.best.resize(table.districts.len(), (0.0, 0));
            self.table = Some(table);
            self.civ.clear();
            self.civ.push_str(civ);
            self.rules_ptr = cur_rules_ptr;
            self.rules_weak = Arc::downgrade(&game.rules);
        }
        self.pid = Some(pid);
        self.tiles_state_id = cur_state_id;
        self.cities_gen = cur_cities_gen;
        self.cities_sig = cur_cities_sig;
        self.batch_verified = true;
        self.centers_seen = 1;
        self.first_center.clear();
        self.first_center_adj.clear();
        self.entries.clear();
        self.entry_yields.clear();
        let use_dense = self.persistent
            && tile_count > 0
            && self
                .table
                .as_ref()
                .is_some_and(|t| t.dense_yield_slots.is_some());
        self.dense_active = use_dense;
        if use_dense {
            if self.dense_gen.len() == tile_count {
                self.bump_gen();
            } else {
                self.dense_gen.clear();
                self.dense_gen.resize(tile_count, 0);
                self.dense_non_adj.resize(tile_count, [0.0; 8]);
                self.dense_adj.resize(tile_count, [0.0; 8]);
                self.gen = 1;
            }
        } else if self.persistent && tile_count > 0 {
            if self.slots.len() == tile_count {
                self.bump_gen();
            } else {
                self.slots.clear();
                self.slots.resize(tile_count, (0, 0, 0));
                self.slots_adj.clear();
                self.slots_adj.resize(tile_count, (0, 0, 0));
                self.gen = 1;
            }
        } else if self.slots.len() == tile_count && tile_count > 0 {
            self.bump_gen();
        } else {
            self.slots.clear();
            self.slots_adj.clear();
        }
        #[cfg(test)]
        {
            self.cached_plots = 0;
        }
        if !self.dense_active {
            self.best.fill((0.0, 0));
            if !self.temp_yields.is_empty() {
                self.temp_yields.clear();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.cached_plots == 0
    }
}

/// Planning assumptions layered onto the live adjacency rules.  `None`
/// everywhere reproduces live yields exactly.
#[derive(Clone, Copy, Default)]
pub struct PlanAssumption {
    /// Treat this tile as a city center — the city a settler is about to
    /// found.  Pays the `city_center` and `district` adjacency keys.
    pub city_center: Option<Pos>,
    /// Count district foundations under construction as the districts they
    /// will become, so a queued Aqueduct already attracts the Industrial
    /// Zone beside it.
    pub foundations: bool,
}

impl PlanAssumption {
    pub(crate) fn treats_as_city_center(&self, pos: Pos) -> bool {
        self.city_center == Some(pos)
    }
}

/// The generic `OtherDistrictAdjacent` count is owner-specific. A named
/// bonus (for example, a Government Plaza) can still pay across a border.
#[derive(Clone, Copy, Default)]
pub(crate) struct NeighborDistricts {
    pub(super) general: usize,
    pub(super) has_named: bool,
}

/// One candidate plot in a district's forecast.
#[derive(Clone, serde::Serialize)]
pub struct SiteForecast {
    pub pos: Pos,
    /// Adjacency yields alone — base district yields are site-independent.
    pub yields: Yields,
    /// The ledger: every source line that pays at this plot.
    pub sources: Vec<AdjacencySource>,
}

/// Everything one district could earn in one city: every legal (or, for
/// settlement, plausible) plot, best first.
#[derive(Clone, serde::Serialize)]
pub struct DistrictForecast {
    /// The concrete district this civilization builds — `seowon` for Korea
    /// where everyone else forecasts `campus`.
    pub district: Name,
    /// The base family, so callers can group uniques with their stand-ins.
    pub family: Name,
    pub sites: Vec<SiteForecast>,
}

impl Game {
    /// The district `pid`'s civilization actually builds for `family`: the
    /// civ's unique replacement where one exists, otherwise the family
    /// itself.  (The AI keeps its own copy in `ai.rs`; this is the
    /// game-side canonical form so the calculator cannot depend on an AI.)
    pub fn civ_district_variant(&self, pid: usize, family: &str) -> Name {
        let civ = self.players[pid].civ.as_str();
        self.rules
            .districts
            .iter()
            .find(|(_, spec)| {
                spec.replaces == Some(Name::new(family)) && spec.unique_to.as_deref() == Some(civ)
            })
            .map(|(name, _)| *name)
            .unwrap_or_else(|| Name::new(family))
    }

    /// Every district `pid`'s civilization can ever build, uniques standing
    /// in for the families they replace, in ruleset order.  Tech and civic
    /// gates are deliberately ignored: planning is about the future.
    /// `adjacency_only` limits the list to districts with adjacency rules —
    /// the settlement path wants only those, the city calculator wants all.
    pub fn plannable_districts(&self, pid: usize, adjacency_only: bool) -> Vec<Name> {
        let civ = self.players[pid].civ.as_str();
        self.rules
            .districts
            .iter()
            .filter(|(name, spec)| {
                spec.buildable
                    && (!adjacency_only || !spec.adjacency.is_empty())
                    && spec.unique_to.as_ref().is_none_or(|unique| unique == civ)
                    && !self.rules.districts.values().any(|candidate| {
                        candidate.replaces == Some(**name)
                            && candidate.unique_to.as_deref() == Some(civ)
                    })
            })
            .map(|(name, _)| *name)
            .collect()
    }

    /// The full calculator for a standing city: every buildable district ×
    /// every legal site, adjacency yields and ledger, best site first.
    /// Foundations count as districts, so a build queue's own plan is part
    /// of the forecast.  Sites the city has already founded a district on
    /// are included (they come back from `district_sites`) — their forecast
    /// is what the queued district will earn.
    pub fn district_adjacency_calculator(&self, cid: u32) -> Vec<DistrictForecast> {
        let city = &self.cities[&cid];
        let owner = city.owner;
        let assume = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        self.plannable_districts(owner, false)
            .into_iter()
            .map(|district| {
                let sites = self
                    .district_sites(cid, district)
                    .into_iter()
                    .map(|pos| self.site_forecast(owner, district, pos, &assume))
                    .collect();
                DistrictForecast {
                    district,
                    family: self.district_family(district),
                    sites: rank(sites),
                }
            })
            .collect()
    }

    /// The calculator for a city that does not exist: what would each
    /// adjacency-bearing district earn near a city founded at `center`?
    /// Candidate plots are the unclaimed, physically legal tiles within
    /// `radius` (keep it ≤ 2 on hot paths; every check here is
    /// neighbour-local, so the sphere never pays a distance search).
    /// Ownership and tech gates are ignored — the future city will own the
    /// ground and research the unlocks; permanent terrain is what a settler
    /// can still choose between.
    pub fn settlement_adjacency_potential(
        &self,
        pid: usize,
        center: Pos,
        radius: i32,
    ) -> Vec<DistrictForecast> {
        let assume = PlanAssumption {
            city_center: Some(center),
            foundations: true,
        };
        let candidates = self.settlement_candidates(center, radius);
        self.plannable_districts(pid, true)
            .into_iter()
            .map(|district| {
                let sites = candidates
                    .iter()
                    .copied()
                    .filter(|pos| self.plot_fits_placement(pid, district, *pos, center))
                    .map(|pos| self.site_forecast(pid, district, pos, &assume))
                    .collect();
                DistrictForecast {
                    district,
                    family: self.district_family(district),
                    sites: rank(sites),
                }
            })
            .collect()
    }

    /// The settle-scoring digest: for each adjacency-bearing district family,
    /// the adjacency its best plot among `positions` would pay, summed into
    /// one figure.  No ledgers are allocated — this is the hot path under
    /// `AdvancedAi::settle_value`, which may sweep every land tile on the
    /// map.  A family whose best plot is negative (a hemmed-in Seowon)
    /// contributes nothing rather than a penalty: the planner simply would
    /// not build it there.
    ///
    /// `plots` carries what earlier centers of the same scan already priced.
    /// The center reaches a plot's adjacency only through a neighbour that is
    /// the center itself (the `city_center` key, and the `district` key's
    /// count); a plot with no such neighbour pays the same for every center,
    /// so it is priced once per scan. Pass an empty table for a single site.
    pub(crate) fn settlement_adjacency_summary_from_positions(
        &self,
        pid: usize,
        center: Pos,
        positions: &[Pos],
        plots: &mut PlotAdjacencies,
    ) -> Yields {
        let mut stack_buf = [(Pos::default(), 0usize); 37];
        let mut stack_len = 0usize;
        let mut overflow_buf: Vec<(Pos, usize)> = Vec::new();
        for &pos in positions {
            if pos == center {
                continue;
            }
            let Some(tile_idx) = self.map.tiles.index_of(pos) else {
                continue;
            };
            if overflow_buf.is_empty() && stack_len < stack_buf.len() {
                stack_buf[stack_len] = (pos, tile_idx);
                stack_len += 1;
            } else {
                if overflow_buf.is_empty() {
                    overflow_buf.reserve(positions.len());
                    overflow_buf.extend_from_slice(&stack_buf[..stack_len]);
                }
                overflow_buf.push((pos, tile_idx));
            }
        }
        let indexed = if overflow_buf.is_empty() {
            &stack_buf[..stack_len]
        } else {
            overflow_buf.as_slice()
        };
        let center_idx = self.map.tiles.index_of(center);
        self.settlement_adjacency_summary_from_indexed(pid, center, center_idx, indexed, plots)
    }

    pub(crate) fn settlement_adjacency_summary_from_indexed(
        &self,
        pid: usize,
        center: Pos,
        center_idx: Option<usize>,
        positions_indexed: &[(Pos, usize)],
        plots: &mut PlotAdjacencies,
    ) -> Yields {
        let tiles = self.map.tiles.values().as_slice();
        let cn_fixed: Option<[u32; 6]> = center_idx.map(|ci| {
            let fallback_nbrs;
            let nbrs = match self.map.cached_neighbor_indices() {
                Some(adj) => adj[ci].as_slice(),
                None => {
                    fallback_nbrs = self.map.neighbor_indices(ci);
                    fallback_nbrs.as_slice()
                }
            };
            let mut arr = [u32::MAX; 6];
            for (dst, &src) in arr.iter_mut().zip(nbrs.iter()) {
                *dst = src;
            }
            arr
        });
        let plain_center = center_idx.is_some_and(|ci| {
            let ct = &tiles[ci];
            ct.district.is_none()
                && ct.district_foundation.is_none()
                && self.city_by_pos.get_index(ci).is_none()
        });
        plots.prepare_fast(self, pid);
        let gen = plots.gen;

        plots.missed.clear();
        let mut non_plain_buf = [0usize; 6];
        let mut non_plain_len = 0usize;

        if plots.dense_active {
            let mut best_dense = [0.0f64; 8];
            let (yield_slots, n_dist) = {
                let tbl = plots.table.as_ref().expect("plannable table prepared");
                (
                    tbl.dense_yield_slots.expect("dense slots active"),
                    tbl.districts.len(),
                )
            };
            {
                let dense_gen = plots.dense_gen.as_slice();
                let dense_non_adj = plots.dense_non_adj.as_slice();
                let dense_adj = plots.dense_adj.as_slice();
                let missed = &mut plots.missed;
                if plain_center {
                    if let (Some(ci), Some(c)) = (center_idx, cn_fixed) {
                        for &(_pos, tile_idx) in positions_indexed {
                            if tile_idx == ci {
                                continue;
                            }
                            let t = tile_idx as u32;
                            let adjacent_center = t == c[0]
                                || t == c[1]
                                || t == c[2]
                                || t == c[3]
                                || t == c[4]
                                || t == c[5];
                            if dense_gen[tile_idx] == gen {
                                let row = if adjacent_center {
                                    &dense_adj[tile_idx]
                                } else {
                                    &dense_non_adj[tile_idx]
                                };
                                for d in 0..8 {
                                    if row[d] > best_dense[d] {
                                        best_dense[d] = row[d];
                                    }
                                }
                            } else {
                                missed.push((tile_idx, adjacent_center));
                            }
                        }
                    } else {
                        for &(pos, tile_idx) in positions_indexed {
                            if pos == center {
                                continue;
                            }
                            let adjacent_center = self.nbrs(pos).contains(&center);
                            if dense_gen[tile_idx] == gen {
                                let row = if adjacent_center {
                                    &dense_adj[tile_idx]
                                } else {
                                    &dense_non_adj[tile_idx]
                                };
                                for d in 0..8 {
                                    if row[d] > best_dense[d] {
                                        best_dense[d] = row[d];
                                    }
                                }
                            } else {
                                missed.push((tile_idx, adjacent_center));
                            }
                        }
                    }
                } else {
                    for &(pos, tile_idx) in positions_indexed {
                        if pos == center {
                            continue;
                        }
                        let adjacent_center = match cn_fixed {
                            Some(c) => {
                                let t = tile_idx as u32;
                                t == c[0]
                                    || t == c[1]
                                    || t == c[2]
                                    || t == c[3]
                                    || t == c[4]
                                    || t == c[5]
                            }
                            None => self.nbrs(pos).contains(&center),
                        };
                        if adjacent_center {
                            if non_plain_len < non_plain_buf.len() {
                                non_plain_buf[non_plain_len] = tile_idx;
                                non_plain_len += 1;
                            }
                            continue;
                        }
                        if dense_gen[tile_idx] == gen {
                            let row = &dense_non_adj[tile_idx];
                            for d in 0..8 {
                                if row[d] > best_dense[d] {
                                    best_dense[d] = row[d];
                                }
                            }
                        } else {
                            missed.push((tile_idx, false));
                        }
                    }
                }
            }
            if !plots.missed.is_empty() || non_plain_len > 0 {
                let assume = PlanAssumption {
                    city_center: Some(center),
                    foundations: true,
                };
                let missed = std::mem::take(&mut plots.missed);
                self.fill_settlement_adjacency_misses_dense(
                    pid,
                    tiles,
                    &assume,
                    gen,
                    &non_plain_buf[..non_plain_len],
                    &missed,
                    &mut best_dense,
                    plots,
                );
                plots.missed = missed;
            }
            let mut summary = Yields::default();
            for d in 0..n_dist {
                let v = best_dense[d];
                if v > 0.0 {
                    match yield_slots[d] {
                        0 => summary.food += v,
                        1 => summary.production += v,
                        2 => summary.gold += v,
                        3 => summary.science += v,
                        4 => summary.culture += v,
                        5 => summary.faith += v,
                        _ => {}
                    }
                }
            }
            if adj_dense_audit_enabled() {
                let mut fresh_plots = PlotAdjacencies::default();
                let fresh = self.settlement_adjacency_summary_from_indexed(
                    pid,
                    center,
                    center_idx,
                    positions_indexed,
                    &mut fresh_plots,
                );
                assert_eq!(
                    (
                        summary.food.to_bits(),
                        summary.production.to_bits(),
                        summary.gold.to_bits(),
                        summary.science.to_bits(),
                        summary.culture.to_bits(),
                        summary.faith.to_bits(),
                    ),
                    (
                        fresh.food.to_bits(),
                        fresh.production.to_bits(),
                        fresh.gold.to_bits(),
                        fresh.science.to_bits(),
                        fresh.culture.to_bits(),
                        fresh.faith.to_bits(),
                    ),
                    "CIVVIS_ADJ_DENSE_AUDIT mismatch pid={pid} center={center:?} turn={}",
                    self.turn
                );
            }
            return summary;
        }

        let use_slots = !plots.slots.is_empty();

        {
            let best = plots.best.as_mut_slice();
            let slots = plots.slots.as_slice();
            let slots_adj = plots.slots_adj.as_slice();
            let entries = plots.entries.as_slice();
            let missed = &mut plots.missed;
            if use_slots && plain_center {
                if let Some(c) = cn_fixed {
                    for &(pos, tile_idx) in positions_indexed {
                        if pos == center {
                            continue;
                        }
                        let t = tile_idx as u32;
                        let adjacent_center = t == c[0]
                            || t == c[1]
                            || t == c[2]
                            || t == c[3]
                            || t == c[4]
                            || t == c[5];
                        let entry = if adjacent_center {
                            slots_adj[tile_idx]
                        } else {
                            slots[tile_idx]
                        };
                        if entry.0 == gen {
                            if entry.2 > 0 {
                                let start = entry.1 as usize;
                                let end = start + entry.2 as usize;
                                for (eidx, &(index, total)) in (entry.1..).zip(&entries[start..end])
                                {
                                    let slot = &mut best[index as usize];
                                    if total > slot.0 {
                                        *slot = (total, eidx);
                                    }
                                }
                            }
                        } else {
                            missed.push((tile_idx, adjacent_center));
                        }
                    }
                } else {
                    for &(pos, tile_idx) in positions_indexed {
                        if pos == center {
                            continue;
                        }
                        let adjacent_center = self.nbrs(pos).contains(&center);
                        let entry = if adjacent_center {
                            slots_adj[tile_idx]
                        } else {
                            slots[tile_idx]
                        };
                        if entry.0 == gen {
                            if entry.2 > 0 {
                                let start = entry.1 as usize;
                                let end = start + entry.2 as usize;
                                for (eidx, &(index, total)) in (entry.1..).zip(&entries[start..end])
                                {
                                    let slot = &mut best[index as usize];
                                    if total > slot.0 {
                                        *slot = (total, eidx);
                                    }
                                }
                            }
                        } else {
                            missed.push((tile_idx, adjacent_center));
                        }
                    }
                }
            } else {
                for &(pos, tile_idx) in positions_indexed {
                    if pos == center {
                        continue;
                    }
                    let adjacent_center = match cn_fixed {
                        Some(c) => {
                            let t = tile_idx as u32;
                            t == c[0]
                                || t == c[1]
                                || t == c[2]
                                || t == c[3]
                                || t == c[4]
                                || t == c[5]
                        }
                        None => self.nbrs(pos).contains(&center),
                    };
                    if adjacent_center && !plain_center {
                        if non_plain_len < non_plain_buf.len() {
                            non_plain_buf[non_plain_len] = tile_idx;
                            non_plain_len += 1;
                        }
                        continue;
                    }
                    if use_slots {
                        let entry = if adjacent_center {
                            slots_adj[tile_idx]
                        } else {
                            slots[tile_idx]
                        };
                        if entry.0 == gen {
                            if entry.2 > 0 {
                                let start = entry.1 as usize;
                                let end = start + entry.2 as usize;
                                for (eidx, &(index, total)) in (entry.1..).zip(&entries[start..end])
                                {
                                    let slot = &mut best[index as usize];
                                    if total > slot.0 {
                                        *slot = (total, eidx);
                                    }
                                }
                            }
                            continue;
                        }
                    } else {
                        let first_tbl = if adjacent_center {
                            &plots.first_center_adj
                        } else {
                            &plots.first_center
                        };
                        if let Some(&(_, start, len)) =
                            first_tbl.iter().find(|(idx, _, _)| *idx == tile_idx)
                        {
                            if len > 0 {
                                let start_u = start as usize;
                                let end_u = start_u + len as usize;
                                for (eidx, &(index, total)) in
                                    (start..).zip(&entries[start_u..end_u])
                                {
                                    let slot = &mut best[index as usize];
                                    if total > slot.0 {
                                        *slot = (total, eidx);
                                    }
                                }
                            }
                            continue;
                        }
                    }
                    missed.push((tile_idx, adjacent_center));
                }
            }
        }

        if !plots.missed.is_empty() || non_plain_len > 0 {
            let assume = PlanAssumption {
                city_center: Some(center),
                foundations: true,
            };
            let missed = std::mem::take(&mut plots.missed);
            self.fill_settlement_adjacency_misses(
                pid,
                tiles,
                &assume,
                use_slots,
                gen,
                &non_plain_buf[..non_plain_len],
                &missed,
                plots,
            );
            plots.missed = missed;
        }

        let mut summary = Yields::default();
        for &(best_total, best_entry) in &plots.best {
            if best_total > 0.0 {
                let yields = if (best_entry & NON_PLAIN_ENTRY_BIT) != 0 {
                    plots.temp_yields[(best_entry & !NON_PLAIN_ENTRY_BIT) as usize]
                } else {
                    plots.entry_yields[best_entry as usize]
                };
                summary.add(yields);
            }
        }
        summary
    }

    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn fill_settlement_adjacency_misses(
        &self,
        pid: usize,
        tiles: &[crate::world::Tile],
        assume: &PlanAssumption,
        use_slots: bool,
        gen: u32,
        non_plain_indices: &[usize],
        missed: &[(usize, bool)],
        plots: &mut PlotAdjacencies,
    ) {
        let table = plots
            .table
            .as_ref()
            .expect("plannable table prepared")
            .clone();
        let vietnam = table.vietnam;
        let gaul = table.gaul;
        let districts = &table.districts;
        let adj_rules = &table.adj_rules;
        let multi_yields = &table.multi_yields;
        AdjRulesCache::with_rules(&self.rules, |rules_cache| {
            with_district_adj_cache(&self.rules, |adj_cache| {
                for &tile_idx in non_plain_indices {
                    let neighbor_indices = self.map.neighbor_indices(tile_idx);
                    self.settlement_plot_adjacencies_indexed(
                        pid,
                        vietnam,
                        gaul,
                        &tiles[tile_idx],
                        &neighbor_indices,
                        tiles,
                        true,
                        districts,
                        adj_rules,
                        multi_yields,
                        assume,
                        adj_cache,
                        Some(rules_cache),
                        &mut |index, yields| {
                            let total = yields.total();
                            if total > plots.best[index].0 {
                                let tidx = plots.temp_yields.len() as u32;
                                plots.temp_yields.push(yields);
                                plots.best[index] = (total, NON_PLAIN_ENTRY_BIT | tidx);
                            }
                        },
                    );
                }
                for &(tile_idx, adjacent_center) in missed {
                    if use_slots {
                        if plots.slots[tile_idx].0 != gen || plots.slots_adj[tile_idx].0 != gen {
                            self.populate_plot_both_slots_indexed(
                                pid,
                                vietnam,
                                gaul,
                                tile_idx,
                                tiles,
                                gen,
                                districts,
                                adj_rules,
                                multi_yields,
                                adj_cache,
                                rules_cache,
                                plots,
                            );
                        }
                        let entry = if adjacent_center {
                            plots.slots_adj[tile_idx]
                        } else {
                            plots.slots[tile_idx]
                        };
                        let start = entry.1 as usize;
                        let end = start + entry.2 as usize;
                        for (eidx, &(index, total)) in
                            (entry.1..).zip(plots.entries[start..end].iter())
                        {
                            let slot = &mut plots.best[index as usize];
                            if total > slot.0 {
                                *slot = (total, eidx);
                            }
                        }
                    } else {
                        let neighbor_indices = self.map.neighbor_indices(tile_idx);
                        let start = plots.entries.len() as u32;
                        self.settlement_plot_adjacencies_indexed(
                            pid,
                            vietnam,
                            gaul,
                            &tiles[tile_idx],
                            &neighbor_indices,
                            tiles,
                            adjacent_center,
                            districts,
                            adj_rules,
                            multi_yields,
                            assume,
                            adj_cache,
                            Some(rules_cache),
                            &mut |index, yields| {
                                let total = yields.total();
                                if total > 0.0 {
                                    plots.entries.push((index as u16, total));
                                    plots.entry_yields.push(yields);
                                }
                            },
                        );
                        let len = plots.entries.len() as u32 - start;
                        if adjacent_center {
                            plots.first_center_adj.push((tile_idx, start, len));
                        } else {
                            plots.first_center.push((tile_idx, start, len));
                        }
                        #[cfg(test)]
                        {
                            plots.cached_plots += 1;
                        }
                        let start_u = start as usize;
                        let end_u = start_u + len as usize;
                        for (eidx, &(index, total)) in
                            (start..).zip(plots.entries[start_u..end_u].iter())
                        {
                            let slot = &mut plots.best[index as usize];
                            if total > slot.0 {
                                *slot = (total, eidx);
                            }
                        }
                    }
                }
            });
        });
    }

    /// Populate both non-adjacent (`slots[tile_idx]`) and plain-center-adjacent
    /// (`slots_adj[tile_idx]`) adjacency entries in one shared neighbor pass so
    /// tile eligibility, neighbor tile gathering, `NeighborAdjacencySummary`,
    /// `neighbor_districts_indexed`, and center-independent district rules are
    /// never computed twice for the same plot.
    #[allow(clippy::too_many_arguments)]
    fn populate_plot_both_slots_indexed(
        &self,
        pid: usize,
        vietnam: bool,
        gaul: bool,
        tile_idx: usize,
        tiles: &[crate::world::Tile],
        gen: u32,
        districts: &[PlannableDistrict],
        adj_rules: &[CompactAdjacencyRule],
        multi_yields: &[Yields],
        adj_cache: Option<&CachedDistrictAdj>,
        rules_cache: &AdjRulesCache,
        plots: &mut PlotAdjacencies,
    ) {
        let names = AdjacencyNames::get();
        let tile = &tiles[tile_idx];
        if !self.tile_could_hold_a_district_with_names_cached(
            tile,
            names,
            adj_cache,
            Some(rules_cache),
        ) {
            plots.slots[tile_idx] = (gen, 0, 0);
            plots.slots_adj[tile_idx] = (gen, 0, 0);
            #[cfg(test)]
            {
                plots.cached_plots += 1;
            }
            return;
        }
        const ASSUME_NO_CENTER: PlanAssumption = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let neighbor_indices = self.map.neighbor_indices(tile_idx);
        let nslice = neighbor_indices.as_slice();
        let mut neighbor_tiles = [None; 6];
        for (index, &ni) in nslice.iter().enumerate() {
            neighbor_tiles[index] = Some(&tiles[ni as usize]);
        }
        let is_water = adj_cache.map_or_else(
            || self.rules.is_water(tile),
            |c| c.is_water_terrain(tile.terrain),
        );
        let vietnam_feature = tile
            .feature
            .is_some_and(|f| f == names.forest || f == names.jungle || f == names.marsh);
        let has_adjacent_land = is_water
            && nslice.iter().any(|&ni| {
                let nt = &tiles[ni as usize];
                !adj_cache.map_or_else(
                    || self.rules.is_water(nt),
                    |c| c.is_water_terrain(nt.terrain),
                )
            });
        let mut has_adjacent_city: Option<bool> = None;
        let mut base_districts_nearby: Option<(NeighborDistricts, usize)> = None;
        let mut neighbor_summary: Option<NeighborAdjacencySummary> = None;

        let non_start = plots.entries.len() as u32;
        let mut adj_stack = [(0u16, 0.0f64); 32];
        let mut adj_yields_stack = [Yields::default(); 32];
        let mut adj_stack_len = 0usize;
        let mut adj_overflow: Vec<(u16, f64)> = Vec::new();
        let mut adj_yields_overflow: Vec<Yields> = Vec::new();
        let mut push_adj = |index: usize, total: f64, yields: Yields| {
            let pair = (index as u16, total);
            if adj_overflow.is_empty() && adj_stack_len < adj_stack.len() {
                adj_stack[adj_stack_len] = pair;
                adj_yields_stack[adj_stack_len] = yields;
                adj_stack_len += 1;
            } else {
                if adj_overflow.is_empty() {
                    adj_overflow.reserve(districts.len());
                    adj_overflow.extend_from_slice(&adj_stack[..adj_stack_len]);
                    adj_yields_overflow.reserve(districts.len());
                    adj_yields_overflow.extend_from_slice(&adj_yields_stack[..adj_stack_len]);
                }
                adj_overflow.push(pair);
                adj_yields_overflow.push(yields);
            }
        };

        for (index, entry) in districts.iter().copied().enumerate() {
            if vietnam && entry.specialty && !vietnam_feature {
                continue;
            }
            let (fits_non_adj, fits_adj) = match entry.placement {
                SettlementPlacement::CoastOrWaterPark => {
                    let ok = is_water
                        && (tile.terrain == names.coast || tile.terrain == names.lake)
                        && tile.feature != Some(names.reef)
                        && has_adjacent_land;
                    (ok, ok)
                }
                SettlementPlacement::FlatLand => {
                    let ok = !is_water && !tile.hills;
                    (ok, ok)
                }
                SettlementPlacement::Hills => {
                    let ok = !is_water && tile.hills;
                    (ok, ok)
                }
                SettlementPlacement::HillsAdjacentCity => (false, !is_water && tile.hills),
                SettlementPlacement::NotAdjacentCity => {
                    let ok = !is_water
                        && !*has_adjacent_city.get_or_insert_with(|| {
                            nslice
                                .iter()
                                .any(|&ni| self.city_by_pos.get_index(ni as usize).is_some())
                        });
                    (ok, false)
                }
                SettlementPlacement::Forest => {
                    let ok = !is_water
                        && tile
                            .feature
                            .is_some_and(|f| f == names.forest || f == names.jungle);
                    (ok, ok)
                }
                SettlementPlacement::VietnamFeature => {
                    let ok = !is_water && vietnam_feature;
                    (ok, ok)
                }
                SettlementPlacement::Never => (false, false),
                SettlementPlacement::Land => (!is_water, !is_water),
                SettlementPlacement::WaterMatch(water) => (is_water == water, is_water == water),
            };
            if !fits_non_adj && !fits_adj {
                continue;
            }
            let (base_nearby, base_city_centers) =
                *base_districts_nearby.get_or_insert_with(|| {
                    self.neighbor_districts_indexed(pid, gaul, nslice, tiles, &ASSUME_NO_CENTER)
                });
            let summary = neighbor_summary.get_or_insert_with(|| {
                NeighborAdjacencySummary::from_neighbors_cached(
                    &neighbor_tiles,
                    names,
                    adj_cache,
                    true,
                )
            });
            let start = entry.adj_start as usize;
            let end = start + entry.adj_len as usize;
            let rules = &adj_rules[start..end];
            if fits_non_adj {
                let y_non = self.district_adjacency_unowned_fast(
                    tile,
                    rules,
                    multi_yields,
                    summary,
                    &neighbor_tiles,
                    base_nearby,
                    Some(base_city_centers),
                    &ASSUME_NO_CENTER,
                    adj_cache,
                );
                let t_non = y_non.total();
                if t_non > 0.0 {
                    plots.entries.push((index as u16, t_non));
                    plots.entry_yields.push(y_non);
                }
                if fits_adj && !entry.depends_on_center {
                    if t_non > 0.0 {
                        push_adj(index, t_non, y_non);
                    }
                    continue;
                }
            }
            if fits_adj {
                let adj_nearby = NeighborDistricts {
                    general: base_nearby.general + usize::from(!gaul),
                    has_named: base_nearby.has_named,
                };
                let adj_city_centers = base_city_centers + 1;
                let y_adj = self.district_adjacency_unowned_fast(
                    tile,
                    rules,
                    multi_yields,
                    summary,
                    &neighbor_tiles,
                    adj_nearby,
                    Some(adj_city_centers),
                    &ASSUME_NO_CENTER,
                    adj_cache,
                );
                let t_adj = y_adj.total();
                if t_adj > 0.0 {
                    push_adj(index, t_adj, y_adj);
                }
            }
        }
        let non_len = plots.entries.len() as u32 - non_start;
        plots.slots[tile_idx] = (gen, non_start, non_len);
        let adj_start = plots.entries.len() as u32;
        if adj_overflow.is_empty() {
            plots.entries.extend_from_slice(&adj_stack[..adj_stack_len]);
            plots
                .entry_yields
                .extend_from_slice(&adj_yields_stack[..adj_stack_len]);
        } else {
            plots.entries.extend_from_slice(&adj_overflow);
            plots.entry_yields.extend_from_slice(&adj_yields_overflow);
        }
        let adj_len = plots.entries.len() as u32 - adj_start;
        plots.slots_adj[tile_idx] = (gen, adj_start, adj_len);
        #[cfg(test)]
        {
            plots.cached_plots += 1;
        }
    }

    #[cold]
    #[allow(clippy::too_many_arguments)]
    fn fill_settlement_adjacency_misses_dense(
        &self,
        pid: usize,
        tiles: &[crate::world::Tile],
        assume: &PlanAssumption,
        gen: u32,
        non_plain_indices: &[usize],
        missed: &[(usize, bool)],
        best_dense: &mut [f64; 8],
        plots: &mut PlotAdjacencies,
    ) {
        let table = plots
            .table
            .as_ref()
            .expect("plannable table prepared")
            .clone();
        let vietnam = table.vietnam;
        let gaul = table.gaul;
        let districts = &table.districts;
        let adj_rules = &table.adj_rules;
        let multi_yields = &table.multi_yields;
        AdjRulesCache::with_rules(&self.rules, |rules_cache| {
            with_district_adj_cache(&self.rules, |adj_cache| {
                for &tile_idx in non_plain_indices {
                    let neighbor_indices = self.map.neighbor_indices(tile_idx);
                    self.settlement_plot_adjacencies_indexed(
                        pid,
                        vietnam,
                        gaul,
                        &tiles[tile_idx],
                        &neighbor_indices,
                        tiles,
                        true,
                        districts,
                        adj_rules,
                        multi_yields,
                        assume,
                        adj_cache,
                        Some(rules_cache),
                        &mut |index, yields| {
                            let total = yields.total();
                            if total > best_dense[index] {
                                best_dense[index] = total;
                            }
                        },
                    );
                }
                for &(tile_idx, adjacent_center) in missed {
                    if plots.dense_gen[tile_idx] != gen {
                        self.populate_plot_both_slots_dense_indexed(
                            pid,
                            vietnam,
                            gaul,
                            tile_idx,
                            tiles,
                            gen,
                            districts,
                            adj_rules,
                            multi_yields,
                            adj_cache,
                            rules_cache,
                            plots,
                        );
                    }
                    let row = if adjacent_center {
                        &plots.dense_adj[tile_idx]
                    } else {
                        &plots.dense_non_adj[tile_idx]
                    };
                    for d in 0..8 {
                        if row[d] > best_dense[d] {
                            best_dense[d] = row[d];
                        }
                    }
                }
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn populate_plot_both_slots_dense_indexed(
        &self,
        pid: usize,
        vietnam: bool,
        gaul: bool,
        tile_idx: usize,
        tiles: &[crate::world::Tile],
        gen: u32,
        districts: &[PlannableDistrict],
        adj_rules: &[CompactAdjacencyRule],
        multi_yields: &[Yields],
        adj_cache: Option<&CachedDistrictAdj>,
        rules_cache: &AdjRulesCache,
        plots: &mut PlotAdjacencies,
    ) {
        let names = AdjacencyNames::get();
        let tile = &tiles[tile_idx];
        let mut row_non = [0.0f64; 8];
        let mut row_adj = [0.0f64; 8];
        if !self.tile_could_hold_a_district_with_names_cached(
            tile,
            names,
            adj_cache,
            Some(rules_cache),
        ) {
            plots.dense_non_adj[tile_idx] = row_non;
            plots.dense_adj[tile_idx] = row_adj;
            plots.dense_gen[tile_idx] = gen;
            #[cfg(test)]
            {
                plots.cached_plots += 1;
            }
            return;
        }
        const ASSUME_NO_CENTER: PlanAssumption = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let neighbor_indices = self.map.neighbor_indices(tile_idx);
        let nslice = neighbor_indices.as_slice();
        let mut neighbor_tiles = [None; 6];
        for (index, &ni) in nslice.iter().enumerate() {
            neighbor_tiles[index] = Some(&tiles[ni as usize]);
        }
        let is_water = adj_cache.map_or_else(
            || self.rules.is_water(tile),
            |c| c.is_water_terrain(tile.terrain),
        );
        let vietnam_feature = tile
            .feature
            .is_some_and(|f| f == names.forest || f == names.jungle || f == names.marsh);
        let has_adjacent_land = is_water
            && nslice.iter().any(|&ni| {
                let nt = &tiles[ni as usize];
                !adj_cache.map_or_else(
                    || self.rules.is_water(nt),
                    |c| c.is_water_terrain(nt.terrain),
                )
            });
        let mut has_adjacent_city: Option<bool> = None;
        let mut base_districts_nearby: Option<(NeighborDistricts, usize)> = None;
        let mut neighbor_summary: Option<NeighborAdjacencySummary> = None;

        for (index, entry) in districts.iter().copied().enumerate() {
            if vietnam && entry.specialty && !vietnam_feature {
                continue;
            }
            let (fits_non_adj, fits_adj) = match entry.placement {
                SettlementPlacement::CoastOrWaterPark => {
                    let ok = is_water
                        && (tile.terrain == names.coast || tile.terrain == names.lake)
                        && tile.feature != Some(names.reef)
                        && has_adjacent_land;
                    (ok, ok)
                }
                SettlementPlacement::FlatLand => {
                    let ok = !is_water && !tile.hills;
                    (ok, ok)
                }
                SettlementPlacement::Hills => {
                    let ok = !is_water && tile.hills;
                    (ok, ok)
                }
                SettlementPlacement::HillsAdjacentCity => (false, !is_water && tile.hills),
                SettlementPlacement::NotAdjacentCity => {
                    let ok = !is_water
                        && !*has_adjacent_city.get_or_insert_with(|| {
                            nslice
                                .iter()
                                .any(|&ni| self.city_by_pos.get_index(ni as usize).is_some())
                        });
                    (ok, false)
                }
                SettlementPlacement::Forest => {
                    let ok = !is_water
                        && tile
                            .feature
                            .is_some_and(|f| f == names.forest || f == names.jungle);
                    (ok, ok)
                }
                SettlementPlacement::VietnamFeature => {
                    let ok = !is_water && vietnam_feature;
                    (ok, ok)
                }
                SettlementPlacement::Never => (false, false),
                SettlementPlacement::Land => (!is_water, !is_water),
                SettlementPlacement::WaterMatch(water) => (is_water == water, is_water == water),
            };
            if !fits_non_adj && !fits_adj {
                continue;
            }
            let (base_nearby, base_city_centers) =
                *base_districts_nearby.get_or_insert_with(|| {
                    self.neighbor_districts_indexed(pid, gaul, nslice, tiles, &ASSUME_NO_CENTER)
                });
            let summary = neighbor_summary.get_or_insert_with(|| {
                NeighborAdjacencySummary::from_neighbors_cached(
                    &neighbor_tiles,
                    names,
                    adj_cache,
                    true,
                )
            });
            let start = entry.adj_start as usize;
            let end = start + entry.adj_len as usize;
            let rules = &adj_rules[start..end];
            if fits_non_adj {
                let y_non = self.district_adjacency_unowned_fast(
                    tile,
                    rules,
                    multi_yields,
                    summary,
                    &neighbor_tiles,
                    base_nearby,
                    Some(base_city_centers),
                    &ASSUME_NO_CENTER,
                    adj_cache,
                );
                let t_non = y_non.total();
                if t_non > 0.0 {
                    row_non[index] = t_non;
                }
                if fits_adj && !entry.depends_on_center {
                    if t_non > 0.0 {
                        row_adj[index] = t_non;
                    }
                    continue;
                }
            }
            if fits_adj {
                let adj_nearby = NeighborDistricts {
                    general: base_nearby.general + usize::from(!gaul),
                    has_named: base_nearby.has_named,
                };
                let adj_city_centers = base_city_centers + 1;
                let y_adj = self.district_adjacency_unowned_fast(
                    tile,
                    rules,
                    multi_yields,
                    summary,
                    &neighbor_tiles,
                    adj_nearby,
                    Some(adj_city_centers),
                    &ASSUME_NO_CENTER,
                    adj_cache,
                );
                let t_adj = y_adj.total();
                if t_adj > 0.0 {
                    row_adj[index] = t_adj;
                }
            }
        }
        plots.dense_non_adj[tile_idx] = row_non;
        plots.dense_adj[tile_idx] = row_adj;
        plots.dense_gen[tile_idx] = gen;
        #[cfg(test)]
        {
            plots.cached_plots += 1;
        }
    }

    /// Every district of `districts` that fits at `tile` for a city at
    /// `assume.city_center`, with the adjacency it would pay there, in list
    /// order. Uses precomputed `neighbor_indices` directly against `tiles`
    /// without constructing axial `Neighbors` or calling `map.get`.
    #[allow(clippy::too_many_arguments)]
    fn settlement_plot_adjacencies_indexed(
        &self,
        pid: usize,
        vietnam: bool,
        gaul: bool,
        tile: &crate::world::Tile,
        neighbor_indices: &crate::world::NeighborIndices,
        tiles: &[crate::world::Tile],
        adjacent_center: bool,
        districts: &[PlannableDistrict],
        adj_rules: &[CompactAdjacencyRule],
        multi_yields: &[Yields],
        assume: &PlanAssumption,
        adj_cache: Option<&CachedDistrictAdj>,
        rules_cache: Option<&AdjRulesCache>,
        visit: &mut impl FnMut(usize, Yields),
    ) {
        let names = AdjacencyNames::get();
        if !self.tile_could_hold_a_district_with_names_cached(tile, names, adj_cache, rules_cache) {
            return;
        }
        let nslice = neighbor_indices.as_slice();
        let mut neighbor_tiles = [None; 6];
        for (index, &ni) in nslice.iter().enumerate() {
            neighbor_tiles[index] = Some(&tiles[ni as usize]);
        }
        let is_water = adj_cache.map_or_else(
            || self.rules.is_water(tile),
            |c| c.is_water_terrain(tile.terrain),
        );
        let vietnam_feature = tile
            .feature
            .is_some_and(|f| f == names.forest || f == names.jungle || f == names.marsh);
        let has_adjacent_land = is_water
            && nslice.iter().any(|&ni| {
                let nt = &tiles[ni as usize];
                !adj_cache.map_or_else(
                    || self.rules.is_water(nt),
                    |c| c.is_water_terrain(nt.terrain),
                )
            });
        let mut has_adjacent_city: Option<bool> = None;
        let mut districts_nearby: Option<(NeighborDistricts, usize)> = None;
        let mut neighbor_summary: Option<NeighborAdjacencySummary> = None;
        for (index, entry) in districts.iter().copied().enumerate() {
            if vietnam && entry.specialty && !vietnam_feature {
                continue;
            }
            let fits = match entry.placement {
                SettlementPlacement::CoastOrWaterPark => {
                    is_water
                        && (tile.terrain == names.coast || tile.terrain == names.lake)
                        && tile.feature != Some(names.reef)
                        && has_adjacent_land
                }
                SettlementPlacement::FlatLand => !is_water && !tile.hills,
                SettlementPlacement::Hills => !is_water && tile.hills,
                SettlementPlacement::HillsAdjacentCity => {
                    !is_water && tile.hills && adjacent_center
                }
                SettlementPlacement::NotAdjacentCity => {
                    !is_water
                        && !adjacent_center
                        && !*has_adjacent_city.get_or_insert_with(|| {
                            nslice
                                .iter()
                                .any(|&ni| self.city_by_pos.get_index(ni as usize).is_some())
                        })
                }
                SettlementPlacement::Forest => {
                    !is_water
                        && tile
                            .feature
                            .is_some_and(|f| f == names.forest || f == names.jungle)
                }
                SettlementPlacement::VietnamFeature => !is_water && vietnam_feature,
                SettlementPlacement::Never => false,
                SettlementPlacement::Land => !is_water,
                SettlementPlacement::WaterMatch(water) => is_water == water,
            };
            if !fits {
                continue;
            }
            let (nearby, city_centers) = *districts_nearby.get_or_insert_with(|| {
                self.neighbor_districts_indexed(pid, gaul, nslice, tiles, assume)
            });
            let summary = neighbor_summary.get_or_insert_with(|| {
                NeighborAdjacencySummary::from_neighbors_cached(
                    &neighbor_tiles,
                    names,
                    adj_cache,
                    assume.foundations,
                )
            });
            let start = entry.adj_start as usize;
            let end = start + entry.adj_len as usize;
            visit(
                index,
                self.district_adjacency_unowned_fast(
                    tile,
                    &adj_rules[start..end],
                    multi_yields,
                    summary,
                    &neighbor_tiles,
                    nearby,
                    Some(city_centers),
                    assume,
                    adj_cache,
                ),
            );
        }
    }

    fn neighbor_districts_indexed(
        &self,
        pid: usize,
        gaul: bool,
        neighbor_indices: &[u32],
        tiles: &[crate::world::Tile],
        assume: &PlanAssumption,
    ) -> (NeighborDistricts, usize) {
        let mut nearby = NeighborDistricts::default();
        let mut city_centers = 0usize;
        for &ni in neighbor_indices {
            let ni = ni as usize;
            let tile = &tiles[ni];
            let named = (tile.district.is_some() && !tile.pillaged)
                || (assume.foundations && tile.district_foundation.is_some());
            nearby.has_named |= named;
            let assumed_center = assume.treats_as_city_center(tile.pos);
            let center_cid = if assumed_center {
                None
            } else {
                self.city_by_pos.get_index(ni)
            };
            if assumed_center || (tile.owner_city.is_some() && center_cid == tile.owner_city) {
                city_centers += 1;
            }
            if gaul {
                continue;
            }
            if assumed_center {
                nearby.general += 1;
                continue;
            }
            let city = if named {
                tile.owner_city
            } else {
                let Some(center) = center_cid else {
                    continue;
                };
                Some(center)
            };
            if city
                .and_then(|cid| self.cities.get(&cid))
                .is_some_and(|other| other.owner != pid)
            {
                continue;
            }
            nearby.general += 1;
        }
        (nearby, city_centers)
    }

    /// Count the same six tiles for settlement, planned sites and live
    /// yields. A new city's plots have no owner yet, so pass the founding
    /// player. Keep counting a district when its owner is unknown.
    pub(super) fn neighbor_districts(
        &self,
        owner: Option<usize>,
        neighbor_tiles: &[Option<&crate::world::Tile>; 6],
        assume: Option<&PlanAssumption>,
    ) -> NeighborDistricts {
        let gaul = owner.is_some_and(|pid| self.players[pid].civ == "Gaul");
        let mut nearby = NeighborDistricts::default();
        for tile in neighbor_tiles.iter().flatten() {
            let named = (tile.district.is_some() && !tile.pillaged)
                || (assume.is_some_and(|plan| plan.foundations)
                    && tile.district_foundation.is_some());
            nearby.has_named |= named;
            if gaul {
                continue;
            }
            if assume.is_some_and(|plan| plan.treats_as_city_center(tile.pos)) {
                nearby.general += 1;
                continue;
            }
            let city = if named {
                tile.owner_city
            } else {
                let Some(center) = self.city_at(tile.pos) else {
                    continue;
                };
                Some(center)
            };
            if owner.is_some_and(|pid| {
                city.and_then(|cid| self.cities.get(&cid))
                    .is_some_and(|other| other.owner != pid)
            }) {
                continue;
            }
            nearby.general += 1;
        }
        nearby
    }

    /// Unclaimed, physically buildable plots within `radius` of `center`.
    fn settlement_candidates(&self, center: Pos, radius: i32) -> Vec<Pos> {
        self.wdisk(center, radius)
            .into_iter()
            .filter(|pos| *pos != center && self.plot_could_hold_a_district(*pos))
            .collect()
    }

    fn site_forecast(
        &self,
        pid: usize,
        district: Name,
        pos: Pos,
        assume: &PlanAssumption,
    ) -> SiteForecast {
        let mut sources = Vec::new();
        let yields = self.district_adjacency_for_player(
            district,
            pos,
            Some(assume),
            Some(&mut sources),
            Some(pid),
        );
        SiteForecast {
            pos,
            yields,
            sources,
        }
    }

    /// The physical half of `district_sites`'s fresh-plot filter, for a plot
    /// no city owns yet: nothing standing on it, nothing irreplaceable under
    /// it.  Tech-gated feature removal is deliberately not checked.
    fn plot_could_hold_a_district(&self, pos: Pos) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        self.tile_could_hold_a_district(tile)
    }

    fn tile_could_hold_a_district(&self, tile: &crate::world::Tile) -> bool {
        self.tile_could_hold_a_district_with_names_cached(tile, AdjacencyNames::get(), None, None)
    }

    #[inline]
    fn tile_could_hold_a_district_with_names_cached(
        &self,
        tile: &crate::world::Tile,
        names: &AdjacencyNames,
        adj_cache: Option<&CachedDistrictAdj>,
        rules_cache: Option<&AdjRulesCache>,
    ) -> bool {
        if tile.flooded
            || tile.district.is_some()
            || tile.district_foundation.is_some()
            || tile.wonder.is_some()
            || tile.improvement == Some(names.national_park)
            || tile.owner_city.is_some()
        {
            return false;
        }
        let passable =
            rules_cache.map_or_else(|| self.rules.is_passable(tile), |rc| rc.is_passable(tile));
        if !passable {
            return false;
        }
        if tile.feature.is_some_and(|feature| {
            if let Some(rc) = rules_cache {
                rc.is_natural_wonder(feature)
            } else if let Some(c) = adj_cache {
                c.is_natural_wonder(feature)
            } else {
                self.rules
                    .features
                    .get_interned(feature)
                    .is_some_and(|spec| spec.natural_wonder)
            }
        }) {
            return false;
        }
        // Deposits reserve their tile exactly as in `district_sites`; buried
        // antiquity is destroyed by construction, not reserved.
        !tile.resource.is_some_and(|resource| {
            rules_cache.map_or_else(
                || {
                    !matches!(
                        self.rules.resources[resource].class.as_str(),
                        "bonus" | "artifact"
                    )
                },
                |rc| rc.resource_blocks(resource),
            )
        })
    }

    /// The placement-rule half, mirroring `district_sites` with the assumed
    /// `center` standing in for the city.  Aqueducts, Dams and Canals never
    /// reach this (no adjacency rules), so their branches answer `false`
    /// rather than approximating hydrology the settler cannot see anyway.
    pub(crate) fn plot_fits_placement(
        &self,
        pid: usize,
        district: Name,
        pos: Pos,
        center: Pos,
    ) -> bool {
        let neighbors = self.nbrs(pos);
        self.plot_fits_placement_with_neighbors(pid, district, pos, center, &neighbors)
    }

    fn plot_fits_placement_with_neighbors(
        &self,
        pid: usize,
        district: Name,
        pos: Pos,
        center: Pos,
        neighbors: &crate::hex::Neighbors,
    ) -> bool {
        let spec = &self.rules.districts[district];
        let tile = &self.map.tiles[&pos];
        let is_water = self.rules.is_water(tile);
        if self.players[pid].civ == "Vietnam"
            && spec.specialty
            && !matches!(tile.feature.as_deref(), Some("forest" | "jungle" | "marsh"))
        {
            return false;
        }
        let adjacent_center = neighbors.contains(&center);
        match spec.placement.as_str() {
            // `adjacent_land` is asked by this arm alone and costs six map
            // lookups plus six water tests; every other placement rule threw
            // it away. A settlement scan asks this question once per district
            // at every plot of the disk, so computing it here rather than
            // above is most of the six-neighbour work in the function.
            "coast" | "water_park" => {
                is_water
                    && matches!(tile.terrain.as_str(), "coast" | "lake")
                    && tile.feature.as_deref() != Some("reef")
                    && neighbors.iter().any(|neighbor| {
                        self.map
                            .get(*neighbor)
                            .is_some_and(|tile| !self.rules.is_water(tile))
                    })
            }
            "flat_land" => !is_water && !tile.hills,
            "hills" => !is_water && tile.hills,
            "hills_adjacent_city" => !is_water && tile.hills && adjacent_center,
            "not_adjacent_city" => {
                !is_water
                    && !adjacent_center
                    && !neighbors
                        .iter()
                        .any(|neighbor| self.city_at(*neighbor).is_some())
            }
            "forest" => !is_water && matches!(tile.feature.as_deref(), Some("forest" | "jungle")),
            "vietnam_feature" => {
                !is_water && matches!(tile.feature.as_deref(), Some("forest" | "jungle" | "marsh"))
            }
            "aqueduct" | "dam" | "canal" => false,
            "land" | "" => !is_water && !spec.water,
            _ => is_water == spec.water,
        }
    }
}

/// Best site first: adjacency total, then position for determinism.
fn rank(mut sites: Vec<SiteForecast>) -> Vec<SiteForecast> {
    sites.sort_by_shared(|a, b| {
        b.yields
            .total()
            .partial_cmp(&a.yields.total())
            .unwrap()
            .then(a.pos.cmp(&b.pos))
    });
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flattened_game() -> (Game, u32, Pos) {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let capital = found_capital(&mut game, 0);
        let center = game.cities[&capital].pos;
        (game, capital, center)
    }

    fn found_capital(game: &mut Game, pid: usize) -> u32 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("seat starts with a settler");
        let city = game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
        city
    }

    fn flatten(game: &mut Game, positions: &[Pos]) {
        for position in positions {
            let Some(tile) = game.map.tiles.get_mut(position) else {
                continue;
            };
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
            tile.wonder = None;
        }
    }

    /// Every adjacency key any district ships must be one the engine counts —
    /// a typo'd key would otherwise score zero forever and no live path would
    /// ever notice — and the table the count reads must say the same of it as
    /// the key's own text.
    #[test]
    fn every_shipped_adjacency_key_is_recognised() {
        let (game, _, _) = flattened_game();
        for (district, spec) in &game.rules.districts {
            let table = &game.rules.district_adjacency_counts[district.as_str()];
            assert_eq!(table.len(), spec.adjacency.len(), "{district}");
            for (key, kind) in spec.adjacency.keys().zip(table) {
                let read = game.rules.adjacency_count_of(key);
                assert_ne!(
                    read,
                    crate::rules::AdjacencyCount::Nothing,
                    "{district} adjacency key {key} is neither a counted kind nor a district"
                );
                assert_eq!(*kind, read, "{district} adjacency key {key}");
            }
        }
    }

    /// A settlement scan shares one `PlotAdjacencies` table across all the
    /// centers it prices. Every center must read exactly what it reads with
    /// a table of its own, so the table may only ever answer for plots that
    /// no center reaches. Centers ring a real capital with a district beside
    /// it, so the `city_center`, `district` and family keys all count.
    #[test]
    fn a_shared_plot_table_prices_every_center_as_its_own_table_does() {
        let (mut game, _, capital) = flattened_game();
        let campus = game
            .wdisk(capital, 2)
            .into_iter()
            .find(|position| {
                game.wdist(capital, *position) == 2 && game.map.get(*position).is_some()
            })
            .expect("a plot two from the capital");
        game.map.tiles.get_mut(&campus).unwrap().district = Some(crate::name!("campus"));
        let bits = |yields: Yields| {
            [
                yields.food,
                yields.production,
                yields.gold,
                yields.science,
                yields.culture,
                yields.faith,
            ]
            .map(f64::to_bits)
        };
        let mut shared = PlotAdjacencies::default();
        let mut paying = 0;
        for center in game.wdisk(capital, 6) {
            let positions = game.wdisk(center, 2);
            let alone = game.settlement_adjacency_summary_from_positions(
                0,
                center,
                &positions,
                &mut PlotAdjacencies::default(),
            );
            let sharing = game.settlement_adjacency_summary_from_positions(
                0,
                center,
                &positions,
                &mut shared,
            );
            assert_eq!(bits(sharing), bits(alone), "center {center:?}");
            paying += usize::from(alone.total() > 0.0);
        }
        assert!(
            paying > 0,
            "no center paid any adjacency; the test reads nothing"
        );
        assert!(!shared.is_empty(), "the scan shared no plot");
    }

    /// The calculator covers every buildable district for the seat's civ and
    /// its ledgers add up to the yields it forecasts.
    #[test]
    fn calculator_covers_every_buildable_district_and_ledgers_add_up() {
        let (game, capital, _) = flattened_game();
        let owner = game.cities[&capital].owner;
        let forecasts = game.district_adjacency_calculator(capital);
        let expected = game.plannable_districts(owner, false);
        assert_eq!(
            forecasts.len(),
            expected.len(),
            "one forecast per plannable district"
        );
        for forecast in &forecasts {
            for site in &forecast.sites {
                let mut ledger = Yields::default();
                for source in &site.sources {
                    ledger.add(source.yields);
                }
                assert_eq!(
                    ledger, site.yields,
                    "{} at {:?}: ledger must add up to the forecast",
                    forecast.district, site.pos
                );
            }
        }
    }

    #[test]
    fn empty_adjacencies_disappear_but_fractional_sources_stay() {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let site = game
            .map
            .tiles
            .keys()
            .copied()
            .find(|pos| game.nbrs(*pos).len() == 6)
            .unwrap();
        let ring = game.nbrs(site);
        flatten(&mut game, &ring);
        assert!(game
            .district_adjacency_sources(crate::name!("campus"), site)
            .is_empty());
        for (pos, feature) in ring.into_iter().zip([
            "reef",
            "great_barrier_reef",
            "pamukkale",
            "geothermal_fissure",
            "jungle",
            "forest",
        ]) {
            game.map.tiles.get_mut(&pos).unwrap().feature = Some(Name::new(feature));
        }
        game.map.tiles.get_mut(&ring[5]).unwrap().resource = Some(crate::name!("iron"));

        let mut sources = Vec::new();
        let campus = game.district_adjacency(crate::name!("campus"), site, Some(&mut sources));
        assert_eq!(campus.science, 8.0);
        assert_eq!(sources.len(), 4);
        let rainforest = sources.iter().find(|s| s.source == "rainforest").unwrap();
        assert_eq!(rainforest.count, 1);
        assert_eq!(rainforest.raw.science, 0.5);
        assert_eq!(rainforest.yields.science, 0.0);
        assert_eq!(
            game.district_adjacency(crate::name!("holy_site"), site, None)
                .faith,
            5.0
        );
        assert_eq!(
            game.district_adjacency(crate::name!("industrial_zone"), site, None)
                .production,
            1.0
        );
    }

    #[test]
    fn gaul_can_earn_a_family_bonus_when_the_general_district_count_is_zero() {
        let (mut game, capital, center) = flattened_game();
        game.players[0].civ = "Gaul".to_string();
        let site = game
            .wdisk(center, 2)
            .into_iter()
            .find(|p| game.wdist(center, *p) == 2)
            .unwrap();
        let ring = game.nbrs(site);
        flatten(&mut game, &ring);
        game.map.tiles.get_mut(&site).unwrap().owner_city = Some(capital);
        game.map.tiles.get_mut(&ring[0]).unwrap().district = Some(crate::name!("government_plaza"));
        let neighbors = std::array::from_fn(|i| ring.get(i).and_then(|pos| game.map.get(*pos)));
        let assume = PlanAssumption::default();
        let count = game.neighbor_districts(Some(0), &neighbors, Some(&assume));
        assert_eq!(count.general, 0);
        let campus = crate::name!("campus");
        let mut sources = Vec::new();
        let paid = game.district_adjacency_with_neighbors(
            campus,
            site,
            Some(&assume),
            Some(&mut sources),
            campus,
            &neighbors,
            Some(count),
        );
        assert_eq!(paid.science, 1.0);
        assert_eq!(sources, game.district_adjacency_sources(campus, site));
        assert_eq!(sources[0].source, "government_plaza");
    }

    /// A foundation under construction already pays neighbouring plans: the
    /// calculator's whole point is seeing the cluster before it stands.
    #[test]
    fn foundations_count_toward_planned_neighbors() {
        let (mut game, _capital, center) = flattened_game();
        let site = game
            .nbrs(center)
            .into_iter()
            .find(|position| game.map.get(*position).is_some())
            .unwrap();
        let ring: Vec<Pos> = game.wdisk(site, 1);
        flatten(&mut game, &ring);
        let neighbor = game
            .nbrs(site)
            .into_iter()
            .find(|position| *position != center && game.map.get(*position).is_some())
            .unwrap();
        game.map
            .tiles
            .get_mut(&neighbor)
            .unwrap()
            .district_foundation = Some(crate::world::DistrictFoundation {
            district: crate::name!("campus"),
            cost: 0.0,
        });

        let live = game.district_adjacency_sources(crate::name!("holy_site"), site);
        assert!(
            !live
                .iter()
                .any(|source| source.source == "district" && source.count > 1),
            "live yields must not pay unfinished districts"
        );
        let assume = PlanAssumption {
            city_center: None,
            foundations: true,
        };
        let mut sources = Vec::new();
        game.district_adjacency_assuming(
            crate::name!("holy_site"),
            site,
            Some(&assume),
            Some(&mut sources),
        );
        let district_line = sources
            .iter()
            .find(|source| source.source == "district")
            .expect("the planned campus and the city center are neighbours");
        // City center plus the foundation: two planned district neighbours.
        assert_eq!(district_line.count, 2);
        assert_eq!(district_line.yields.faith, 1.0);
    }

    /// Settlement planning sees the city that is not there yet: a Harbor
    /// forecast beside the assumed center pays its `city_center` key, and a
    /// mountain ridge pays a Campus, with no city founded anywhere near.
    /// A deterministic patch of open ground away from both starting settlers.
    fn open_center(game: &Game) -> Pos {
        let mut land: Vec<Pos> = game.map.tiles.keys().copied().collect();
        land.sort();
        land.into_iter()
            .find(|pos| {
                game.map
                    .get(*pos)
                    .is_some_and(|tile| !game.rules.is_water(tile) && game.rules.is_passable(tile))
                    && game
                        .units
                        .values()
                        .all(|unit| game.wdist(unit.pos, *pos) > 4)
                    && game
                        .wdisk(*pos, 1)
                        .iter()
                        .all(|ring| game.map.get(*ring).is_some())
            })
            .expect("map has open ground")
    }

    #[test]
    fn settlement_potential_pays_the_assumed_center_and_terrain() {
        let mut game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let center = open_center(&game);
        let disk = game.wdisk(center, 2);
        flatten(&mut game, &disk);
        let plot = game
            .nbrs(center)
            .into_iter()
            .find(|pos| game.map.get(*pos).is_some())
            .unwrap();
        for pos in game.nbrs(plot) {
            if pos != center && game.map.get(pos).is_some() {
                game.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
            }
        }

        let forecasts = game.settlement_adjacency_potential(0, center, 2);
        let campus = forecasts
            .iter()
            .find(|forecast| forecast.family == crate::name!("campus"))
            .expect("campus is plannable for every stock civ");
        let best = campus.sites.first().expect("open plots exist");
        assert_eq!(best.pos, plot, "the ridge plot is the best campus site");
        // Four mountains (six neighbours minus the center and the off-map or
        // flattened remainder — at least the ring we raised) plus the
        // assumed center as half a district point.
        assert!(
            best.yields.science >= 4.0,
            "a mountain ring is a real campus: got {}",
            best.yields.science
        );
        assert!(
            best.sources
                .iter()
                .any(|source| source.source == "district"),
            "the assumed city center pays the district key"
        );
    }

    /// The settlement path only proposes plots that could really hold the
    /// district: water districts on coast, land districts on land, nothing
    /// on reserved deposits or natural wonders.
    #[test]
    fn settlement_plots_respect_physical_placement() {
        let game = Game::new_full(2, 28, 18, 91_779, 200, 0, false);
        let center = open_center(&game);
        for forecast in game.settlement_adjacency_potential(0, center, 2) {
            let spec = &game.rules.districts[forecast.district];
            for site in &forecast.sites {
                let tile = game
                    .map
                    .get(site.pos)
                    .expect("forecast sites are on the map");
                assert_eq!(
                    game.rules.is_water(tile),
                    spec.water,
                    "{} forecast at {:?} is in the wrong domain",
                    forecast.district,
                    site.pos
                );
                assert!(
                    tile.owner_city.is_none(),
                    "claimed ground is not settleable"
                );
            }
        }
    }

    /// Persistent `PlotAdjacencies::with_scratch` must match fresh per-center
    /// evaluation bit-for-bit across repeated scans, incremental tile writes,
    /// and city additions.
    #[test]
    fn persistent_scratch_matches_fresh_across_tile_and_city_mutations() {
        let (mut game, _, capital) = flattened_game();
        let bits = |yields: Yields| {
            [
                yields.food,
                yields.production,
                yields.gold,
                yields.science,
                yields.culture,
                yields.faith,
            ]
            .map(f64::to_bits)
        };
        let centers = game.wdisk(capital, 5);
        // Prime the persistent TLS cache and verify initial scan.
        PlotAdjacencies::with_scratch(|plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "initial center {center:?}");
            }
        });
        // Second scan on unchanged board (full hit path).
        PlotAdjacencies::with_scratch(|plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "repeat center {center:?}");
            }
        });
        // Mutate a tile (add mountain + campus) and verify incremental invalidation.
        let mut_pos = centers
            .iter()
            .copied()
            .find(|&p| game.wdist(capital, p) == 2 && game.map.get(p).is_some())
            .unwrap();
        game.map.tiles.get_mut(&mut_pos).unwrap().district = Some(crate::name!("campus"));
        if let Some(nb) = game
            .nbrs(mut_pos)
            .into_iter()
            .find(|&p| p != capital && game.map.get(p).is_some())
        {
            game.map.tiles.get_mut(&nb).unwrap().terrain = crate::name!("mountain");
        }
        PlotAdjacencies::with_scratch(|plots| {
            for &center in &centers {
                let positions = game.wdisk(center, 2);
                let alone = game.settlement_adjacency_summary_from_positions(
                    0,
                    center,
                    &positions,
                    &mut PlotAdjacencies::default(),
                );
                let cached =
                    game.settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                assert_eq!(bits(cached), bits(alone), "after tile edit {center:?}");
            }
        });
        // Found a new city and verify city_sig invalidation.
        if let Some(spot) = centers.iter().copied().find(|&p| {
            game.wdist(capital, p) >= 4
                && game
                    .map
                    .get(p)
                    .is_some_and(|t| !game.rules.is_water(t) && game.rules.is_passable(t))
        }) {
            game.found_city_for(0, spot, None);
            PlotAdjacencies::with_scratch(|plots| {
                for &center in &centers {
                    let positions = game.wdisk(center, 2);
                    let alone = game.settlement_adjacency_summary_from_positions(
                        0,
                        center,
                        &positions,
                        &mut PlotAdjacencies::default(),
                    );
                    let cached = game
                        .settlement_adjacency_summary_from_positions(0, center, &positions, plots);
                    assert_eq!(bits(cached), bits(alone), "after city found {center:?}");
                }
            });
        }
    }
}
