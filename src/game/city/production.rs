//! The production catalogue: what a city may produce, what it costs, and
//! what blocks it.
//!
//! Whether a city can produce an item or a unit (`can_produce`,
//! `can_produce_unit`) and the full list it may (`producible_items`); an
//! item's cost, base and in a given city (`item_cost`, `base_item_cost`,
//! `item_cost_for`, `item_cost_for_city`), what is already invested and
//! what remains, a unit's strategic-resource cost, and a building's
//! purchase price; the keys a queued item is tracked by; pausing a city's
//! production and dropping obsolete items; and what the live host says:
//! its production menu gates, production turns and purchase prices, the
//! production and purchases it blocks, and the resource prices it charges.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;
use std::cell::RefCell;
use std::sync::OnceLock;

/// `Districts.Cost` of `DISTRICT_CITY_CENTER`, before the game speed.
const CITY_CENTER_REPAIR: f64 = 54.0;

const B_REQ_HERMETIC: u8 = 1 << 0;
const B_REQ_OWLS: u8 = 1 << 1;
const B_REQ_VOIDSINGERS: u8 = 1 << 2;
const B_REQ_SOCIETY_MASK: u8 = B_REQ_HERMETIC | B_REQ_OWLS | B_REQ_VOIDSINGERS;
const B_PROTECT_COASTAL_LOWLANDS: u8 = 1 << 3;
const B_REQUIRES_RIVER_CITY: u8 = 1 << 4;
const B_REQUIRES_FRESH_WATER_CITY: u8 = 1 << 5;

const BX_BUILDABLE: u8 = 1 << 0;
const BX_COMPLEX_REQS: u8 = 1 << 1;
const BX_OUTER_DEFENSE: u8 = 1 << 2;
const BX_WONDER: u8 = 1 << 3;
const BX_COASTAL: u8 = 1 << 4;

const U_BUILDABLE: u8 = 1 << 0;
const U_RELIGIOUS: u8 = 1 << 1;
const U_ROCK_OR_NAT: u8 = 1 << 2;
const U_SEA: u8 = 1 << 3;
const U_AIR: u8 = 1 << 4;
const U_MILITARY: u8 = 1 << 5;
const U_CAN_FORMATIONS: u8 = 1 << 6;

const P_IS_REPAIR: u8 = 1 << 0;
const P_REPEATABLE: u8 = 1 << 1;
const P_REQUIRES_HOST_COMP: u8 = 1 << 2;
const P_IS_LASER: u8 = 1 << 3;
const P_HAS_REQ_PROJECTS: u8 = 1 << 4;
/// The project has a `Project_ResourceCosts` row.
const P_COSTS_RESOURCE: u8 = 1 << 5;

const NO_BIT: u8 = 127;
const FALLBACK_BIT: u8 = 254;

#[inline]
fn tech_bit_of(rules: &crate::rules::Rules, tech: Option<Name>) -> u8 {
    match tech {
        None => NO_BIT,
        Some(t) => rules
            .techs
            .position_of(t)
            .filter(|&i| i < 127)
            .map_or(FALLBACK_BIT, |i| i as u8),
    }
}

#[inline]
fn civic_bit_of(rules: &crate::rules::Rules, civic: Option<Name>) -> u8 {
    match civic {
        None => NO_BIT,
        Some(c) => rules
            .civics
            .position_of(c)
            .filter(|&i| i < 127)
            .map_or(FALLBACK_BIT, |i| i as u8),
    }
}

#[inline(always)]
fn test_bit_128(bits: u128, bit: u8) -> bool {
    let word = if bit < 64 {
        bits as u64
    } else {
        (bits >> 64) as u64
    };
    ((word >> (bit & 63)) & 1) != 0
}

#[inline(always)]
fn bit_unlocked(bits: Option<(u128, u128)>, t_bit: u8, c_bit: u8) -> Option<bool> {
    if t_bit == NO_BIT && c_bit == NO_BIT {
        return Some(true);
    }
    let (tbits, cbits) = bits?;
    if t_bit < 127 {
        if !test_bit_128(tbits, t_bit) {
            return Some(false);
        }
    } else if t_bit == FALLBACK_BIT {
        return None;
    }
    if c_bit < 127 {
        if !test_bit_128(cbits, c_bit) {
            return Some(false);
        }
    } else if c_bit == FALLBACK_BIT {
        return None;
    }
    Some(true)
}

#[inline(always)]
fn bit_has_tech(bits: Option<(u128, u128)>, t_bit: u8) -> Option<bool> {
    if t_bit == NO_BIT {
        return Some(false);
    }
    if t_bit < 127 {
        let (tbits, _) = bits?;
        return Some(test_bit_128(tbits, t_bit));
    }
    None
}

#[inline(always)]
fn society_bit(soc: &str) -> Option<u8> {
    match soc {
        "hermetic_order" => Some(B_REQ_HERMETIC),
        "owls_of_minerva" => Some(B_REQ_OWLS),
        "voidsingers" => Some(B_REQ_VOIDSINGERS),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct UnitFastMeta {
    name: Name,
    tech_bit: u8,
    civic_bit: u8,
    obsolete_tech_bit: u8,
    flags: u8,
    has_replacement: bool,
    upgrade_to_has_repl: bool,
    upgrade_to_buildable: bool,
    upgrade_to_tech_bit: u8,
    upgrade_to_civic_bit: u8,
    unique_to: Option<Name>,
    unique_to_civ_idx: Option<u16>,
    requires_building: Option<Name>,
    requires_district_fam: Option<Name>,
    upgrade_to: Option<Name>,
    upgrade_to_req_res: Option<Name>,
    requires_resource: Option<Name>,
    raw_resource_cost: f64,
}

#[derive(Clone, Copy)]
struct ProducibleBuildingMeta {
    name: Name,
    district_family: Name,
    tech_bit: u8,
    civic_bit: u8,
    flags: u8,
    extra_flags: u8,
    unique_to: Option<Name>,
    unique_to_civ_idx: Option<u16>,
    single_req: Option<Name>,
}

#[derive(Clone, Copy)]
struct WonderMeta {
    name: Name,
    tech_bit: u8,
    civic_bit: u8,
    founded_religion: bool,
    single_req_building: Option<Name>,
    has_complex_req_buildings: bool,
}

#[derive(Clone, Copy)]
struct ProjectMeta {
    name: Name,
    tech_bit: u8,
    civic_bit: u8,
    flags: u8,
    main_district_fam: Option<Name>,
    alt_district_range: (u16, u16),
    req_building_range: (u16, u16),
    converted_plant: Option<Name>,
}

#[derive(Clone, Copy)]
struct BuildableDistrictMeta {
    name: Name,
    family: Name,
    tech_bit: u8,
    civic_bit: u8,
    specialty: bool,
    unique_to: Option<Name>,
    unique_to_civ_idx: Option<u16>,
    max_per_city: Option<u8>,
    single_exclude_fam: Option<Name>,
    has_complex_excludes: bool,
}

type ReplacingBuildingEntry = (Name, Option<Name>, Option<&'static str>);
type BuildingReplacementMeta = (Option<Name>, Option<&'static str>);
type CivUnitReplList = Box<[(Name, Name)]>;

pub(crate) struct ProductionRuleTables {
    /// True when every tech/civic bit across all meta tables is `< 128`
    /// (`0..126` or `NO_BIT == 127`), enabling branchless single-shift checks.
    all_fit_bits: bool,
    /// Dense metadata for all units in `rules.units`.
    all_unit_meta: Box<[UnitFastMeta]>,
    /// Pre-filtered buildable units with bit-indexed unlock/obsolete metadata in exact `rules.units` order.
    buildable_unit_meta: Box<[UnitFastMeta]>,
    /// Indices into `buildable_unit_meta` for non-unique units (exact order).
    generic_unit_indices: Box<[u16]>,
    /// Per-civilization indices into `buildable_unit_meta` (generic + that civ's uniques, exact order).
    civ_unit_indices: Box<[Box<[u16]>]>,
    /// Slot index into `all_unit_meta` indexed by unit `Name::id()` (`u16::MAX` = absent).
    unit_slot_by_id: Vec<u16>,
    /// Index of `"Byzantium"` in `rules.civs`, if present.
    /// Per-civilization unique unit replacements `(base, cand)` indexed by `civ_idx`.
    civ_unit_repls: Box<[CivUnitReplList]>,
    /// Compact list of `(base, cand, unique_to_civ)` for unique unit replacements (fallback).
    unit_repl_entries: Box<[(Name, Name, Name)]>,
    /// Pre-filtered non-purchase-only buildings with bit-indexed metadata in exact `rules.buildings` order.
    producible_building_meta: Box<[ProducibleBuildingMeta]>,
    /// Indices into `producible_building_meta` for non-unique buildings (exact order).
    generic_building_indices: Box<[u16]>,
    /// Per-civilization indices into `producible_building_meta` (generic + that civ's uniques, exact order).
    civ_building_indices: Box<[Box<[u16]>]>,
    /// Slot index into `producible_building_meta` indexed by building `Name::id()` (`u16::MAX` = absent).
    building_slot_by_id: Vec<u16>,
    /// Pre-filtered buildable districts with bit-indexed metadata in exact `rules.districts` order.
    buildable_district_meta: Box<[BuildableDistrictMeta]>,
    /// Indices into `buildable_district_meta` for non-unique districts (exact order).
    generic_district_indices: Box<[u16]>,
    /// Per-civilization indices into `buildable_district_meta` (generic + that civ's uniques, exact order).
    civ_district_indices: Box<[Box<[u16]>]>,
    /// Slot index into `buildable_district_meta` indexed by district `Name::id()` (`u16::MAX` = absent).
    district_slot_by_id: Vec<u16>,
    /// Strategic resource slot (`0..16`) indexed by resource `Name::id()`, or `u8::MAX`.
    resource_slot: Vec<u8>,
    /// Distinct positive `spec.resource_cost` values per strategic resource slot (`0..16`).
    resource_base_costs: [[f64; 4]; 16],
    /// Number of entries populated in `resource_base_costs[slot]`, or `u8::MAX` if `> 4`.
    resource_base_costs_len: [u8; 16],
    /// Indexed by policy `Name::id()`: true iff this policy can affect `producible_items`
    /// (settler block, strategic/formation resource discounts, or district adjacency scaling).
    policy_affects_producible: Vec<bool>,
    /// True iff any policy in `rules.policies` grants `strategic_unit_cost_discount_pct`.
    any_policy_strategic_discount: bool,
    /// True iff any policy in `rules.policies` grants `player_corps_army_discount_pct`.
    any_policy_corps_discount: bool,
    /// Indexed by district `Name::id()`: true iff this district's family has `max_per_empire`.
    district_is_empire_limited: Vec<bool>,
    /// Precomputed `(building_name, item_progress_key)` for outer-defense wall buildings.
    outer_defense_buildings: Box<[(Name, String)]>,
    /// Precomputed wonder metadata in exact `rules.wonders` order.
    wonder_meta: Box<[WonderMeta]>,
    /// Slot index into `wonder_meta` indexed by wonder `Name::id()` (`u16::MAX` = absent).
    wonder_slot_by_id: Vec<u16>,
    /// Precomputed project metadata in exact `rules.projects` order.
    project_meta: Box<[ProjectMeta]>,
    /// Slot index into `project_meta` indexed by project `Name::id()` (`u16::MAX` = absent).
    project_slot_by_id: Vec<u16>,
    project_alt_district_fams: Box<[Name]>,
    project_req_buildings: Box<[Name]>,
    /// `(requires_resource, resource_cost)` of every project that has them.
    project_resource_costs: Box<[(Name, f64)]>,
    /// For each base building `id`, pre-resolved `(unique_to_civ, required_society)` of replacers.
    building_replaced_by_meta: Vec<Box<[BuildingReplacementMeta]>>,
    /// True when `rules.civs.len() <= 128` and every replacing unit/building/district
    /// civ and society is captured in the bitmasks below.
    civ_repl_masks_ready: bool,
    /// Per base unit `Name::id()`, bitmask of `civ_idx` that may replace it (including Byzantium).
    unit_replaced_by_civ_mask: Vec<u128>,
    /// Per base building `Name::id()`, bitmask of `civ_idx` / society bits that replace it.
    building_replaced_by_civ_mask: Vec<u128>,
    building_replaced_by_society_mask: Vec<u8>,
    /// Per base district `Name::id()`, bitmask of `civ_idx` that replace it.
    district_replaced_by_civ_mask: Vec<u128>,
    /// Compact list of `(base_name, unique_to_civ, required_society)` for buildings with `replaces.is_some()`.
    replacing_buildings: Box<[ReplacingBuildingEntry]>,
    /// Precomputed `spec.replaces` indexed by building `Name::id()`.
    building_replaces: Vec<Option<Name>>,
    /// Precomputed `B_*` effect flags indexed by building `Name::id()`.
    building_flags: Vec<u8>,
    /// Precomputed district family (or `city_center`) indexed by building `Name::id()`.
    building_district_family: Vec<Name>,
    /// For each base district `id`, pre-resolved `unique_to_civ` of replacers.
    district_replaced_by_civ: Vec<Box<[Name]>>,
    /// Compact list of `(base_name, unique_to_civ)` for districts with `replaces.is_some()`.
    replacing_districts: Box<[(Name, Option<Name>)]>,
    /// Precomputed district family indexed by district `Name::id()`.
    district_family: Vec<Option<Name>>,
    /// Precomputed `spec.specialty` indexed by district `Name::id()`.
    district_specialty: Vec<bool>,
    /// Civilization names in exact `rules.civs` slot order (indexed by `civ_idx`).
    civ_names: Box<[Name]>,
}

#[derive(Default)]
struct ProducibleScratch {
    built_families: Vec<Name>,
    all_city_district_families: Vec<Name>,
    active_district_families: Vec<Name>,
    project_active_districts: Vec<Name>,
    replaced_buildings: Vec<Name>,
    replaced_districts: Vec<Name>,
    unit_repl_pairs: Vec<(Name, Name)>,
    built_wonders: Vec<Name>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ProducibleBoardKey {
    rules_ptr: usize,
    slot_ptr: usize,
    pid: usize,
    planning_role: PlanningRole,
    topology: crate::world::Topology,
    has_sphere: bool,
}

struct CachedProducibleEntry {
    entry_sig: u64,
    city_pos: Pos,
    inv_radius: u8,
    /// Complete fingerprint of local tiles (ring `<= 4` + any ring-5+ owned
    /// tiles + empire foundations) when `PlanningRole::Seat` and not sensitive
    /// to river-wide Dam placement; lets hits survive `frontier_dirty` bulk
    /// writes, full view redactions, and distant rival cities.
    local_sig: Option<u64>,
    verified_state_id: u64,
    verified_cities_stamp: u64,
    items: std::sync::Arc<[Item]>,
}

type ProducibleEntries = crate::fast_map::FastMap<u32, CachedProducibleEntry>;

struct ProducibleBoardSlot {
    key: ProducibleBoardKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    /// Map `cid` -> latest cached production menu for that city.
    entries: ProducibleEntries,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ProducibleFastKey {
    rules_ptr: usize,
    slot_ptr: usize,
    pid: usize,
    cid: u32,
    planning_role: PlanningRole,
    topology: crate::world::Topology,
    has_sphere: bool,
    victory_science: bool,
    game_speed: u8,
    turn: u32,
    tiles_state_id: u64,
    cities_owners_ptr: usize,
    owner_policies_sig: u64,
    war_mask: u64,
    enemy_district_mask: u64,
    spy_existing: usize,
    unavailable_wonders_sig: u64,
}

struct ProducibleFastEntry {
    key: ProducibleFastKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    cities_owners_weak: std::sync::Weak<Vec<u16>>,
    players: Vec<(std::sync::Weak<crate::game::Player>, usize, u64)>,
    items: std::sync::Arc<[Item]>,
}

const PRODUCIBLE_FAST_CAP: usize = 32;

struct TileWondersSlot {
    slot_ptr: usize,
    slot_weak: std::sync::Weak<Vec<u32>>,
    tiles_len: usize,
    state_id: u64,
    wonders: Vec<(usize, Name)>,
}

const TILE_WONDERS_CAP: usize = 16;

#[inline]
fn hash_prod_policies(
    policies: &std::collections::BTreeSet<Name>,
    tables: &ProductionRuleTables,
) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut count = 0u64;
    for &p in policies {
        if tables.policy_affects_producible_of(p) {
            h = (h ^ u64::from(p.id())).wrapping_mul(MUL);
            count += 1;
        }
    }
    h = (h ^ count).wrapping_mul(MUL);
    h ^ (h >> 29)
}

thread_local! {
    static PRODUCIBLE_ITEMS_BOARD_CACHE: RefCell<Box<[Option<ProducibleBoardSlot>]>> =
        RefCell::new((0..32).map(|_| None).collect::<Vec<_>>().into_boxed_slice());
    static PRODUCIBLE_FAST_CACHE: RefCell<Vec<ProducibleFastEntry>> =
        RefCell::new(Vec::with_capacity(PRODUCIBLE_FAST_CAP));
    static TILE_WONDERS_CACHE: RefCell<Vec<TileWondersSlot>> =
        RefCell::new(Vec::with_capacity(TILE_WONDERS_CAP));
}

#[inline]
fn producible_cache_audit() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static STATE: AtomicU8 = AtomicU8::new(0);
    match STATE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            #[cold]
            fn init() -> bool {
                let on = std::env::var_os("CIVVIS_PRODUCIBLE_CACHE_AUDIT").is_some();
                STATE.store(if on { 2 } else { 1 }, Ordering::Relaxed);
                on
            }
            init()
        }
    }
}

impl ProductionRuleTables {
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = ProductionNames::get();
        let district_family_of = |dname: Name| -> Name {
            let mut cur = dname;
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(cur).and_then(|s| s.replaces)
                else {
                    break;
                };
                cur = parent;
            }
            cur
        };

        let mut all_fit_bits = rules.techs.len() < 127 && rules.civics.len() < 127;
        let mut check_bit = |b: u8| -> u8 {
            if b >= 128 {
                all_fit_bits = false;
            }
            b
        };
        let mut max_u = 0usize;
        for &uname in rules.units.keys() {
            max_u = max_u.max(uname.id() as usize + 1);
        }
        let mut unit_slot_by_id: Vec<u16> = vec![u16::MAX; max_u];
        let mut all_unit_meta: Vec<UnitFastMeta> = Vec::with_capacity(rules.units.len());
        let mut buildable_unit_meta: Vec<UnitFastMeta> = Vec::with_capacity(rules.units.len());
        for (&uname, spec) in &rules.units {
            let mut flags = 0u8;
            if spec.buildable {
                flags |= U_BUILDABLE;
            }
            if spec.class == "religious" {
                flags |= U_RELIGIOUS;
            }
            if uname == names.rock_band || uname == names.naturalist {
                flags |= U_ROCK_OR_NAT;
            }
            if spec.domain.as_deref() == Some("sea") {
                flags |= U_SEA;
            }
            if spec.domain.as_deref() == Some("air") {
                flags |= U_AIR;
            }
            if spec.class == "military" {
                flags |= U_MILITARY;
            }
            if spec.can_formations {
                flags |= U_CAN_FORMATIONS;
            }
            let has_replacement =
                is_leader_unit(uname) || rules.unit_replacements.get_interned(uname).is_some();
            let (
                upgrade_to_has_repl,
                upgrade_to_buildable,
                upgrade_to_tech_bit,
                upgrade_to_civic_bit,
                upgrade_to_req_res,
            ) = if let Some(base) = spec.upgrade_to {
                let has_r =
                    is_leader_unit(base) || rules.unit_replacements.get_interned(base).is_some();
                if let Some(tspec) = rules.units.get_interned(base) {
                    (
                        has_r,
                        tspec.buildable,
                        check_bit(tech_bit_of(rules, tspec.tech)),
                        check_bit(civic_bit_of(rules, tspec.civic)),
                        tspec.requires_resource,
                    )
                } else {
                    (has_r, false, NO_BIT, NO_BIT, None)
                }
            } else {
                (false, false, NO_BIT, NO_BIT, None)
            };
            let unique_to_civ_idx = spec
                .unique_to
                .as_deref()
                .and_then(|civ| rules.civs.position_str(civ))
                .and_then(|idx| u16::try_from(idx).ok());
            let meta = UnitFastMeta {
                name: uname,
                tech_bit: check_bit(tech_bit_of(rules, spec.tech)),
                civic_bit: check_bit(civic_bit_of(rules, spec.civic)),
                obsolete_tech_bit: check_bit(tech_bit_of(rules, spec.obsolete_tech)),
                flags,
                has_replacement,
                upgrade_to_has_repl,
                upgrade_to_buildable,
                upgrade_to_tech_bit,
                upgrade_to_civic_bit,
                unique_to: spec.unique_to.as_deref().map(Name::new),
                unique_to_civ_idx,
                requires_building: spec.requires_building,
                requires_district_fam: spec.requires_district.map(district_family_of),
                upgrade_to: spec.upgrade_to,
                upgrade_to_req_res,
                requires_resource: spec.requires_resource,
                raw_resource_cost: spec.resource_cost,
            };
            if let Ok(slot) = u16::try_from(all_unit_meta.len()) {
                if slot < u16::MAX {
                    unit_slot_by_id[uname.id() as usize] = slot;
                }
            }
            all_unit_meta.push(meta);
            if spec.buildable {
                buildable_unit_meta.push(meta);
            }
        }
        let mut unit_repl_entries: Vec<(Name, Name, Name)> = Vec::new();
        for (&base, candidates) in &rules.unit_replacements {
            for &cand in candidates {
                if cand != base {
                    if let Some(civ) = rules.units[cand].unique_to.as_deref() {
                        unit_repl_entries.push((base, cand, Name::new(civ)));
                    }
                }
            }
        }

        let mut producible_building_meta: Vec<ProducibleBuildingMeta> =
            Vec::with_capacity(rules.buildings.len());
        let mut building_slot_by_id: Vec<u16> = Vec::new();
        let mut building_replaced_meta_lists: Vec<Vec<(Option<Name>, Option<&'static str>)>> =
            Vec::new();
        let mut replacing_buildings: Vec<(Name, Option<Name>, Option<&'static str>)> = Vec::new();
        let mut building_replaces: Vec<Option<Name>> = Vec::new();
        let mut building_flags: Vec<u8> = Vec::new();
        let mut building_district_family: Vec<Name> = Vec::new();

        for (&bname, spec) in &rules.buildings {
            let id = bname.id() as usize;
            if id >= building_flags.len() {
                building_replaces.resize(id + 1, None);
                building_flags.resize(id + 1, 0);
                building_district_family.resize(id + 1, names.city_center);
                building_slot_by_id.resize(id + 1, u16::MAX);
            }
            building_replaces[id] = spec.replaces;
            let mut flags = 0u8;
            if !spec.effects.is_empty() {
                if spec
                    .effects
                    .get_name(names.requires_hermetic_order)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_HERMETIC;
                }
                if spec
                    .effects
                    .get_name(names.requires_owls_of_minerva)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_OWLS;
                }
                if spec
                    .effects
                    .get_name(names.requires_voidsingers)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQ_VOIDSINGERS;
                }
                if spec
                    .effects
                    .get_name(names.protect_coastal_lowlands)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_PROTECT_COASTAL_LOWLANDS;
                }
                if spec
                    .effects
                    .get_name(names.requires_river_city)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQUIRES_RIVER_CITY;
                }
                if spec
                    .effects
                    .get_name(names.requires_fresh_water_city)
                    .unwrap_or(0.0)
                    > 0.0
                {
                    flags |= B_REQUIRES_FRESH_WATER_CITY;
                }
            }
            building_flags[id] = flags;
            let dfam = spec
                .district
                .map(district_family_of)
                .unwrap_or(names.city_center);
            building_district_family[id] = dfam;
            let tb = check_bit(tech_bit_of(rules, spec.tech));
            let cb = check_bit(civic_bit_of(rules, spec.civic));
            let unique_to = spec.unique_to.as_deref().map(Name::new);
            if !spec.purchase_only {
                let mut extra_flags = 0u8;
                if spec.buildable {
                    extra_flags |= BX_BUILDABLE;
                }
                let single_req = if spec.requires.len() == 1
                    && spec.requires_any.is_empty()
                    && spec.excludes.is_empty()
                    && spec.government_tier == 0
                {
                    Some(spec.requires[0])
                } else {
                    if !spec.requires.is_empty()
                        || !spec.requires_any.is_empty()
                        || !spec.excludes.is_empty()
                        || spec.government_tier > 0
                    {
                        extra_flags |= BX_COMPLEX_REQS;
                    }
                    None
                };
                if spec.outer_defense > 0 {
                    extra_flags |= BX_OUTER_DEFENSE;
                }
                if spec.wonder {
                    extra_flags |= BX_WONDER;
                }
                if spec.coastal {
                    extra_flags |= BX_COASTAL;
                }
                let unique_to_civ_idx = spec
                    .unique_to
                    .as_deref()
                    .and_then(|civ| rules.civs.position_str(civ))
                    .and_then(|idx| u16::try_from(idx).ok());
                let meta = ProducibleBuildingMeta {
                    name: bname,
                    district_family: dfam,
                    tech_bit: tb,
                    civic_bit: cb,
                    flags,
                    extra_flags,
                    unique_to,
                    unique_to_civ_idx,
                    single_req,
                };
                if let Ok(slot) = u16::try_from(producible_building_meta.len()) {
                    if slot < u16::MAX {
                        building_slot_by_id[id] = slot;
                    }
                }
                producible_building_meta.push(meta);
            }
            if let Some(base) = spec.replaces {
                let req_soc = Game::building_required_society(spec);
                replacing_buildings.push((base, unique_to, req_soc));
                let bid = base.id() as usize;
                if bid >= building_replaced_meta_lists.len() {
                    building_replaced_meta_lists.resize_with(bid + 1, Vec::new);
                }
                building_replaced_meta_lists[bid].push((unique_to, req_soc));
            }
        }

        let mut buildable_district_meta: Vec<BuildableDistrictMeta> =
            Vec::with_capacity(rules.districts.len());
        let mut district_slot_by_id: Vec<u16> = Vec::new();
        let mut district_replaced_civ_lists: Vec<Vec<Name>> = Vec::new();
        let mut replacing_districts: Vec<(Name, Option<Name>)> = Vec::new();
        let mut district_family: Vec<Option<Name>> = Vec::new();
        let mut district_specialty: Vec<bool> = Vec::new();
        for (&dname, spec) in &rules.districts {
            let fam = district_family_of(dname);
            let unique_to = spec.unique_to.as_deref().map(Name::new);
            let id = dname.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
                district_specialty.resize(id + 1, false);
                district_slot_by_id.resize(id + 1, u16::MAX);
            }
            if spec.buildable {
                let (single_exclude_fam, has_complex_excludes) = if spec.excludes.len() == 1 {
                    (Some(district_family_of(spec.excludes[0])), false)
                } else {
                    (None, !spec.excludes.is_empty())
                };
                let unique_to_civ_idx = spec
                    .unique_to
                    .as_deref()
                    .and_then(|civ| rules.civs.position_str(civ))
                    .and_then(|idx| u16::try_from(idx).ok());
                let meta = BuildableDistrictMeta {
                    name: dname,
                    family: fam,
                    tech_bit: check_bit(tech_bit_of(rules, spec.tech)),
                    civic_bit: check_bit(civic_bit_of(rules, spec.civic)),
                    specialty: spec.specialty,
                    unique_to,
                    unique_to_civ_idx,
                    max_per_city: spec.max_per_city.and_then(|v| u8::try_from(v).ok()),
                    single_exclude_fam,
                    has_complex_excludes,
                };
                if let Ok(slot) = u16::try_from(buildable_district_meta.len()) {
                    if slot < u16::MAX {
                        district_slot_by_id[id] = slot;
                    }
                }
                buildable_district_meta.push(meta);
            }
            district_family[id] = Some(fam);
            district_specialty[id] = spec.specialty;
            if let Some(base) = spec.replaces {
                replacing_districts.push((base, unique_to));
                if let Some(owner_civ) = unique_to {
                    let did = base.id() as usize;
                    if did >= district_replaced_civ_lists.len() {
                        district_replaced_civ_lists.resize_with(did + 1, Vec::new);
                    }
                    district_replaced_civ_lists[did].push(owner_civ);
                }
            }
        }

        let mut wonder_meta: Vec<WonderMeta> = Vec::with_capacity(rules.wonders.len());
        let mut wonder_slot_by_id: Vec<u16> = Vec::new();
        for (&wname, spec) in &rules.wonders {
            let (single_req_building, has_complex_req_buildings) =
                if spec.requires_buildings.len() == 1 && spec.requires_any_buildings.is_empty() {
                    (Some(spec.requires_buildings[0]), false)
                } else {
                    (
                        None,
                        !spec.requires_buildings.is_empty()
                            || !spec.requires_any_buildings.is_empty(),
                    )
                };
            let meta = WonderMeta {
                name: wname,
                tech_bit: check_bit(tech_bit_of(rules, spec.tech)),
                civic_bit: check_bit(civic_bit_of(rules, spec.civic)),
                founded_religion: spec.founded_religion,
                single_req_building,
                has_complex_req_buildings,
            };
            let id = wname.id() as usize;
            if id >= wonder_slot_by_id.len() {
                wonder_slot_by_id.resize(id + 1, u16::MAX);
            }
            if let Ok(slot) = u16::try_from(wonder_meta.len()) {
                if slot < u16::MAX {
                    wonder_slot_by_id[id] = slot;
                }
            }
            wonder_meta.push(meta);
        }

        let mut project_meta: Vec<ProjectMeta> = Vec::with_capacity(rules.projects.len());
        let mut project_slot_by_id: Vec<u16> = Vec::new();
        let mut project_alt_district_fams: Vec<Name> = Vec::new();
        let mut project_req_buildings: Vec<Name> = Vec::new();
        let mut project_resource_costs: Vec<(Name, f64)> = Vec::new();
        for (&pname, spec) in &rules.projects {
            let mut flags = 0u8;
            if pname == names.repair_outer_defenses || pname == names.repair_encampment {
                flags |= P_IS_REPAIR;
            }
            if spec.repeatable {
                flags |= P_REPEATABLE;
            }
            if spec.requires_host_competition() {
                flags |= P_REQUIRES_HOST_COMP;
            }
            if pname == names.lagrange_laser_station || pname == names.terrestrial_laser_station {
                flags |= P_IS_LASER;
            }
            if !spec.requires.is_empty() {
                flags |= P_HAS_REQ_PROJECTS;
            }
            if let Some(resource) = spec.requires_resource.filter(|_| spec.resource_cost > 0.0) {
                flags |= P_COSTS_RESOURCE;
                project_resource_costs.push((resource, spec.resource_cost));
            }
            let alt_start = project_alt_district_fams.len() as u16;
            for alt in &spec.alternate_districts {
                if alt == "city_center" {
                    project_alt_district_fams.push(names.city_center);
                } else {
                    project_alt_district_fams.push(district_family_of(Name::new(alt.as_str())));
                }
            }
            let alt_len = (project_alt_district_fams.len() as u16) - alt_start;
            let req_start = project_req_buildings.len() as u16;
            for b in spec
                .requires_buildings
                .iter()
                .chain(&spec.consumes_buildings)
            {
                project_req_buildings.push(Name::new(b.as_str()));
            }
            let req_len = (project_req_buildings.len() as u16) - req_start;
            let meta = ProjectMeta {
                name: pname,
                tech_bit: check_bit(tech_bit_of(rules, spec.tech)),
                civic_bit: check_bit(civic_bit_of(rules, spec.civic)),
                flags,
                main_district_fam: spec.district.map(district_family_of),
                alt_district_range: (alt_start, alt_len),
                req_building_range: (req_start, req_len),
                converted_plant: Game::converted_power_plant(pname.as_str()).map(Name::new),
            };
            let id = pname.id() as usize;
            if id >= project_slot_by_id.len() {
                project_slot_by_id.resize(id + 1, u16::MAX);
            }
            if let Ok(slot) = u16::try_from(project_meta.len()) {
                if slot < u16::MAX {
                    project_slot_by_id[id] = slot;
                }
            }
            project_meta.push(meta);
        }

        let civ_names: Box<[Name]> = rules
            .civs
            .keys()
            .copied()
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let civ_unit_repls: Box<[CivUnitReplList]> = civ_names
            .iter()
            .map(|&civ_name| {
                let mut pairs: Vec<(Name, Name)> = Vec::new();
                for &(base, cand, civ) in &unit_repl_entries {
                    if civ == civ_name && !pairs.iter().any(|&(b, _)| b == base) {
                        pairs.push((base, cand));
                    }
                }
                pairs.into_boxed_slice()
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();

        let generic_unit_indices: Box<[u16]> = buildable_unit_meta
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.unique_to.is_none().then_some(i as u16))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let civ_unit_indices: Box<[Box<[u16]>]> = civ_names
            .iter()
            .map(|&civ_name| {
                buildable_unit_meta
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| {
                        (m.unique_to.is_none() || m.unique_to == Some(civ_name)).then_some(i as u16)
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice()
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let generic_building_indices: Box<[u16]> = producible_building_meta
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.unique_to.is_none().then_some(i as u16))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let civ_building_indices: Box<[Box<[u16]>]> = civ_names
            .iter()
            .map(|&civ_name| {
                producible_building_meta
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| {
                        (m.unique_to.is_none() || m.unique_to == Some(civ_name)).then_some(i as u16)
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice()
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let generic_district_indices: Box<[u16]> = buildable_district_meta
            .iter()
            .enumerate()
            .filter_map(|(i, m)| m.unique_to.is_none().then_some(i as u16))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let civ_district_indices: Box<[Box<[u16]>]> = civ_names
            .iter()
            .map(|&civ_name| {
                buildable_district_meta
                    .iter()
                    .enumerate()
                    .filter_map(|(i, m)| {
                        (m.unique_to.is_none() || m.unique_to == Some(civ_name)).then_some(i as u16)
                    })
                    .collect::<Vec<_>>()
                    .into_boxed_slice()
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        let mut resource_slot: Vec<u8> = Vec::new();
        let mut next_res_slot = 0u8;
        for (&rname, rspec) in &rules.resources {
            if rspec.class == "strategic" && next_res_slot < 16 {
                let id = rname.id() as usize;
                if id >= resource_slot.len() {
                    resource_slot.resize(id + 1, u8::MAX);
                }
                resource_slot[id] = next_res_slot;
                next_res_slot += 1;
            }
        }
        let mut resource_base_costs = [[0.0f64; 4]; 16];
        let mut resource_base_costs_len = [0u8; 16];
        for spec in rules.units.values() {
            if spec.resource_cost <= 0.0 {
                continue;
            }
            let Some(res) = spec.requires_resource else {
                continue;
            };
            let Some(&slot) = resource_slot
                .get(res.id() as usize)
                .filter(|&&s| s != u8::MAX)
            else {
                continue;
            };
            let s = usize::from(slot);
            let len = resource_base_costs_len[s];
            if len == u8::MAX {
                continue;
            }
            let cost = spec.resource_cost;
            if resource_base_costs[s][..usize::from(len)]
                .iter()
                .any(|&c| c.to_bits() == cost.to_bits())
            {
                continue;
            }
            if len < 4 {
                resource_base_costs[s][usize::from(len)] = cost;
                resource_base_costs_len[s] = len + 1;
            } else {
                resource_base_costs_len[s] = u8::MAX;
            }
        }
        let adj_names = crate::game::adjacency::AdjacencyNames::get();
        let prod_policy_keys = [
            names.no_settling,
            crate::name!("strategic_unit_cost_discount_pct"),
            crate::name!("player_corps_army_discount_pct"),
            adj_names.campus_adj_pct,
            adj_names.holy_site_adj_pct,
            adj_names.commercial_hub_adj_pct,
            adj_names.harbor_adj_pct,
            adj_names.theater_square_adj_pct,
            adj_names.industrial_zone_adj_pct,
        ];
        let mut policy_affects_producible: Vec<bool> = Vec::new();
        let mut any_policy_strategic_discount = false;
        let mut any_policy_corps_discount = false;
        for (&pname, spec) in &rules.policies {
            let id = pname.id() as usize;
            if id >= policy_affects_producible.len() {
                policy_affects_producible.resize(id + 1, false);
            }
            if spec.effects.is_empty() {
                continue;
            }
            let mut affects = false;
            for (ki, &key) in prod_policy_keys.iter().enumerate() {
                if spec.effects.get_name(key).is_some_and(|v| v != 0.0) {
                    affects = true;
                    if ki == 1 {
                        any_policy_strategic_discount = true;
                    } else if ki == 2 {
                        any_policy_corps_discount = true;
                    }
                }
            }
            policy_affects_producible[id] = affects;
        }
        let mut empire_limited_fams: Vec<Name> = Vec::new();
        for (&dname, spec) in &rules.districts {
            if spec.max_per_empire.is_some() {
                let fam = district_family_of(dname);
                if !empire_limited_fams.contains(&fam) {
                    empire_limited_fams.push(fam);
                }
            }
        }
        let mut district_is_empire_limited: Vec<bool> = vec![false; district_family.len()];
        for (&dname, _) in &rules.districts {
            let fam = district_family_of(dname);
            if empire_limited_fams.contains(&fam) {
                let id = dname.id() as usize;
                if id >= district_is_empire_limited.len() {
                    district_is_empire_limited.resize(id + 1, false);
                }
                district_is_empire_limited[id] = true;
            }
        }
        let outer_defense_buildings: Box<[(Name, String)]> = rules
            .buildings
            .iter()
            .filter(|(_, spec)| spec.outer_defense > 0)
            .map(|(&bname, _)| {
                (
                    bname,
                    Game::item_progress_key(&Item::Building { building: bname }),
                )
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();

        let mut civ_repl_masks_ready = rules.civs.len() <= 128;
        let mut unit_replaced_by_civ_mask: Vec<u128> = Vec::new();
        for &(base, _, civ) in &unit_repl_entries {
            if let Some(ci) = rules.civs.position_of(civ).filter(|&i| i < 128) {
                let id = base.id() as usize;
                if id >= unit_replaced_by_civ_mask.len() {
                    unit_replaced_by_civ_mask.resize(id + 1, 0);
                }
                unit_replaced_by_civ_mask[id] |= 1u128 << ci;
            } else {
                civ_repl_masks_ready = false;
            }
        }
        for row in &LEADER_UNITS {
            let Some(ci) = rules.civs.position_str(row.civ).filter(|&i| i < 128) else {
                continue;
            };
            for special in [row.unit, row.replaces] {
                let id = Name::new(special).id() as usize;
                if id >= unit_replaced_by_civ_mask.len() {
                    unit_replaced_by_civ_mask.resize(id + 1, 0);
                }
                unit_replaced_by_civ_mask[id] |= 1u128 << ci;
            }
        }
        let mut building_replaced_by_civ_mask: Vec<u128> =
            vec![0; building_replaced_meta_lists.len()];
        let mut building_replaced_by_society_mask: Vec<u8> =
            vec![0; building_replaced_meta_lists.len()];
        for (bid, list) in building_replaced_meta_lists.iter().enumerate() {
            for &(cand_unique, cand_soc) in list {
                if let Some(civ) = cand_unique {
                    if let Some(ci) = rules.civs.position_of(civ).filter(|&i| i < 128) {
                        building_replaced_by_civ_mask[bid] |= 1u128 << ci;
                    } else {
                        civ_repl_masks_ready = false;
                    }
                }
                if let Some(soc) = cand_soc {
                    if let Some(bit) = society_bit(soc) {
                        building_replaced_by_society_mask[bid] |= bit;
                    } else {
                        civ_repl_masks_ready = false;
                    }
                }
            }
        }
        let mut district_replaced_by_civ_mask: Vec<u128> =
            vec![0; district_replaced_civ_lists.len()];
        for (did, owners) in district_replaced_civ_lists.iter().enumerate() {
            for &owner in owners {
                if let Some(ci) = rules.civs.position_of(owner).filter(|&i| i < 128) {
                    district_replaced_by_civ_mask[did] |= 1u128 << ci;
                } else {
                    civ_repl_masks_ready = false;
                }
            }
        }

        Self {
            all_fit_bits,
            all_unit_meta: all_unit_meta.into_boxed_slice(),
            buildable_unit_meta: buildable_unit_meta.into_boxed_slice(),
            generic_unit_indices,
            civ_unit_indices,
            unit_slot_by_id,
            civ_unit_repls,
            unit_repl_entries: unit_repl_entries.into_boxed_slice(),
            producible_building_meta: producible_building_meta.into_boxed_slice(),
            generic_building_indices,
            civ_building_indices,
            building_slot_by_id,
            buildable_district_meta: buildable_district_meta.into_boxed_slice(),
            generic_district_indices,
            civ_district_indices,
            district_slot_by_id,
            resource_slot,
            resource_base_costs,
            resource_base_costs_len,
            policy_affects_producible,
            any_policy_strategic_discount,
            any_policy_corps_discount,
            district_is_empire_limited,
            outer_defense_buildings,
            wonder_meta: wonder_meta.into_boxed_slice(),
            wonder_slot_by_id,
            project_meta: project_meta.into_boxed_slice(),
            project_slot_by_id,
            project_alt_district_fams: project_alt_district_fams.into_boxed_slice(),
            project_req_buildings: project_req_buildings.into_boxed_slice(),
            project_resource_costs: project_resource_costs.into_boxed_slice(),
            building_replaced_by_meta: building_replaced_meta_lists
                .into_iter()
                .map(Vec::into_boxed_slice)
                .collect(),
            civ_repl_masks_ready,
            unit_replaced_by_civ_mask,
            building_replaced_by_civ_mask,
            building_replaced_by_society_mask,
            district_replaced_by_civ_mask,
            replacing_buildings: replacing_buildings.into_boxed_slice(),
            building_replaces,
            building_flags,
            building_district_family,
            district_replaced_by_civ: district_replaced_civ_lists
                .into_iter()
                .map(Vec::into_boxed_slice)
                .collect(),
            replacing_districts: replacing_districts.into_boxed_slice(),
            district_family,
            district_specialty,
            civ_names,
        }
    }

    #[inline]
    pub(in crate::game) fn get(rules: &crate::rules::Rules) -> &Self {
        rules
            .production_rule_tables
            .get_or_init(|| ProductionRuleTables::build(rules))
    }

    #[inline(always)]
    fn unit_meta(&self, name: Name) -> Option<&UnitFastMeta> {
        let slot = *self.unit_slot_by_id.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.all_unit_meta[slot as usize])
    }

    #[inline(always)]
    fn building_meta(&self, name: Name) -> Option<&ProducibleBuildingMeta> {
        let slot = *self.building_slot_by_id.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.producible_building_meta[slot as usize])
    }

    #[inline(always)]
    fn district_meta(&self, name: Name) -> Option<&BuildableDistrictMeta> {
        let slot = *self.district_slot_by_id.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.buildable_district_meta[slot as usize])
    }

    #[inline]
    fn wonder_meta(&self, name: Name) -> Option<&WonderMeta> {
        let slot = *self.wonder_slot_by_id.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.wonder_meta[slot as usize])
    }

    #[inline]
    fn project_meta(&self, name: Name) -> Option<&ProjectMeta> {
        let slot = *self.project_slot_by_id.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.project_meta[slot as usize])
    }

    #[inline]
    fn district_family_of(&self, d: Name) -> Option<Name> {
        self.district_family.get(d.id() as usize).copied().flatten()
    }

    #[inline]
    pub(in crate::game) fn building_replaces_of(&self, building: Name) -> Option<Name> {
        self.building_replaces
            .get(building.id() as usize)
            .copied()
            .flatten()
    }

    #[inline]
    pub(in crate::game) fn building_district_family_of(&self, building: Name) -> Option<Name> {
        self.building_district_family
            .get(building.id() as usize)
            .copied()
    }

    #[inline]
    pub(in crate::game) fn resource_slot_of(&self, resource: Name) -> Option<usize> {
        self.resource_slot
            .get(resource.id() as usize)
            .copied()
            .filter(|&s| s != u8::MAX)
            .map(usize::from)
    }

    #[inline]
    fn policy_affects_producible_of(&self, policy: Name) -> bool {
        self.policy_affects_producible
            .get(policy.id() as usize)
            .copied()
            .unwrap_or(true)
    }

    #[inline]
    fn is_empire_limited_district(&self, district: Name) -> bool {
        self.district_is_empire_limited
            .get(district.id() as usize)
            .copied()
            .unwrap_or(true)
    }
}

thread_local! {
    static PROD_SCRATCH: RefCell<ProducibleScratch> = RefCell::new(ProducibleScratch::default());
}

#[inline]
fn with_production_rule_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(Option<&ProductionRuleTables>) -> R,
) -> R {
    let tables = rules
        .production_rule_tables
        .get_or_init(|| ProductionRuleTables::build(rules));
    f(Some(tables))
}

#[derive(Clone, Copy)]
struct ProductionNames {
    rock_band: Name,
    naturalist: Name,
    settler: Name,
    spy: Name,
    no_settling: Name,
    city_center: Name,
    urban_defenses: Name,
    protect_coastal_lowlands: Name,
    requires_river_city: Name,
    requires_fresh_water_city: Name,
    requires_hermetic_order: Name,
    requires_owls_of_minerva: Name,
    requires_voidsingers: Name,
    repair_outer_defenses: Name,
    repair_encampment: Name,
    encampment: Name,
    spaceport: Name,
    flood_barrier: Name,
    corps_fleets: Name,
    armies_armadas: Name,
    naval_formation_civic_mercantilism: Name,
    mercantilism: Name,
    land_corps_civic_mercenaries: Name,
    mercenaries: Name,
    land_army_civic_nationalism: Name,
    nationalism: Name,
    lagrange_laser_station: Name,
    terrestrial_laser_station: Name,
    laser_station_projects: Name,
    coal_power_plant: Name,
    oil_power_plant: Name,
    nuclear_power_plant: Name,
    military_academy: Name,
    seaport: Name,
    ikanda: Name,
    buttress: Name,
    dam: Name,
    floodplains: Name,
    grassland_floodplains: Name,
    plains_floodplains: Name,
    government_plaza: Name,
    diplomatic_quarter: Name,
}

impl ProductionNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<ProductionNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            rock_band: crate::name!("rock_band"),
            naturalist: crate::name!("naturalist"),
            settler: crate::name!("settler"),
            spy: crate::name!("spy"),
            no_settling: crate::name!("no_settling"),
            city_center: crate::name!("city_center"),
            urban_defenses: crate::name!("urban_defenses"),
            protect_coastal_lowlands: crate::name!("protect_coastal_lowlands"),
            requires_river_city: crate::name!("requires_river_city"),
            requires_fresh_water_city: crate::name!("requires_fresh_water_city"),
            requires_hermetic_order: crate::name!("requires_hermetic_order"),
            requires_owls_of_minerva: crate::name!("requires_owls_of_minerva"),
            requires_voidsingers: crate::name!("requires_voidsingers"),
            repair_outer_defenses: crate::name!("repair_outer_defenses"),
            repair_encampment: crate::name!("repair_encampment"),
            encampment: crate::name!("encampment"),
            spaceport: crate::name!("spaceport"),
            flood_barrier: crate::name!("flood_barrier"),
            corps_fleets: crate::name!("corps_fleets"),
            armies_armadas: crate::name!("armies_armadas"),
            naval_formation_civic_mercantilism: crate::name!("naval_formation_civic_mercantilism"),
            mercantilism: crate::name!("mercantilism"),
            land_corps_civic_mercenaries: crate::name!("land_corps_civic_mercenaries"),
            mercenaries: crate::name!("mercenaries"),
            land_army_civic_nationalism: crate::name!("land_army_civic_nationalism"),
            nationalism: crate::name!("nationalism"),
            lagrange_laser_station: crate::name!("lagrange_laser_station"),
            terrestrial_laser_station: crate::name!("terrestrial_laser_station"),
            laser_station_projects: crate::name!("laser_station_projects"),
            coal_power_plant: crate::name!("coal_power_plant"),
            oil_power_plant: crate::name!("oil_power_plant"),
            nuclear_power_plant: crate::name!("nuclear_power_plant"),
            military_academy: crate::name!("military_academy"),
            seaport: crate::name!("seaport"),
            ikanda: crate::name!("ikanda"),
            buttress: crate::name!("buttress"),
            dam: crate::name!("dam"),
            floodplains: crate::name!("floodplains"),
            grassland_floodplains: crate::name!("grassland_floodplains"),
            plains_floodplains: crate::name!("plains_floodplains"),
            government_plaza: crate::name!("government_plaza"),
            diplomatic_quarter: crate::name!("diplomatic_quarter"),
        })
    }
}

#[cfg(test)]
mod dam_river_tests;
#[cfg(test)]
mod progress_cost_tests;
#[cfg(test)]
mod urban_defense_tests;

impl Game {
    pub fn item_cost(&self, item: &Item) -> f64 {
        // `AdjustForGameSpeed` hands back a whole number, cut off: a Granary
        // is 32 at Online and a Workshop 97.
        self.game_speed.scale(self.base_item_cost(item)).floor()
    }

    pub(in crate::game) fn base_item_cost(&self, item: &Item) -> f64 {
        match item {
            Item::Formation { unit, formation } => {
                // UNIT_CORPS_COST_MODIFIER 1.5 and UNIT_ARMY_COST_MODIFIER 2.0.
                // These are nominal values without a city. The actual queue
                // charges by member and training site in item_cost_for_city.
                self.rules.units[unit].cost * if *formation >= 2 { 2.0 } else { 1.5 }
            }
            Item::Unit { unit } => self.rules.units[unit].cost,
            Item::Building { building } => self.rules.buildings[building].cost,
            Item::District { district, .. } => self.rules.districts[district].cost,
            Item::Wonder { wonder, .. } => self.rules.wonders[wonder].cost,
            Item::Repair { repair, pos } => {
                if repair == "district" {
                    self.map
                        .get(*pos)
                        .and_then(|tile| tile.district.as_ref())
                        .and_then(|district| self.rules.districts.get(district))
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                } else {
                    self.rules
                        .buildings
                        .get(repair)
                        .map(|spec| spec.cost * 0.25)
                        .unwrap_or(1.0)
                }
            }
            Item::Project { project } => self.rules.projects[project].cost,
            Item::Product { .. } => 500.0,
        }
    }

    /// Number of prior copies counted by `COST_PROGRESSION_PREVIOUS_COPIES`
    /// for `unit`. Spies use `previous_spies` (covering the Intelligence
    /// Agency grant and older saves); Naturalists and Rock Bands also check
    /// their legacy `purchased:*` counters for save/test compatibility.
    pub(in crate::game) fn previous_unit_copies(&self, pid: usize, unit: &str) -> i64 {
        if unit == "spy" {
            return self.previous_spies(pid);
        }
        let counters = &self.players[pid].counters;
        let copies = match unit {
            "settler" => counters.get("trained:settler").copied().unwrap_or(0),
            "builder" => counters.get("trained:builder").copied().unwrap_or(0),
            "missionary" => counters.get("trained:missionary").copied().unwrap_or(0),
            "apostle" => counters.get("trained:apostle").copied().unwrap_or(0),
            "inquisitor" => counters.get("trained:inquisitor").copied().unwrap_or(0),
            "guru" => counters.get("trained:guru").copied().unwrap_or(0),
            "naturalist" => counters
                .get("trained:naturalist")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:naturalist").copied().unwrap_or(0)),
            "rock_band" => counters
                .get("trained:rock_band")
                .copied()
                .unwrap_or(0)
                .max(counters.get("purchased:rock_band").copied().unwrap_or(0)),
            other => counters
                .get(&format!("trained:{other}"))
                .copied()
                .unwrap_or(0),
        };
        copies.max(0)
    }

    pub fn item_cost_for(&self, pid: usize, item: &Item) -> f64 {
        let standard = self.base_item_cost(item);
        match item {
            Item::Unit { unit } => {
                let spec = &self.rules.units[unit];
                if spec.cost_progression_max_pct > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_GAME_PROGRESS,
                    // Param1 = 400 for UNIT_TRADER and UNIT_LAHORE_NIHANG. Their
                    // price runs from 1x to 4x as the leading tree advances.
                    let percent = (100.0 * self.game_progress_ratio(pid)).round();
                    let progressed = (standard
                        * (100.0 + (spec.cost_progression_max_pct / 100.0 - 1.0) * percent)
                        / 100.0)
                        .floor();
                    self.game_speed.scale(progressed).floor()
                } else if spec.cost_per_copy > 0.0 {
                    // Units.CostProgressionModel = COST_PROGRESSION_PREVIOUS_COPIES:
                    // Settler (+30), Builder (+4), Spy (+75), Missionary (+6),
                    // Apostle (+15), Inquisitor (+6), Guru (+12), Naturalist (+50),
                    // Rock Band (+50).
                    let copies = self.previous_unit_copies(pid, unit.as_str());
                    self.game_speed
                        .scale(standard + spec.cost_per_copy * copies as f64)
                        .floor()
                } else {
                    self.game_speed.scale(standard).floor()
                }
            }
            Item::Project { project } => {
                // `GameOptions::ai_space_project_cost_pct`: 1 unless set.
                let standard = standard * self.space_project_cost_scale(pid, project.as_str());
                let maximum = self.rules.projects[project].cost_progression_max_pct;
                if maximum <= 0.0 {
                    self.game_speed.scale(standard).floor()
                } else {
                    // GAME_PROGRESS linearly interpolates from the base to
                    // Param1 percent of base; 1500 therefore caps at 15x.
                    self.game_speed
                        .scale(
                            standard
                                * (1.0 + (maximum / 100.0 - 1.0) * self.game_progress_ratio(pid)),
                        )
                        .floor()
                }
            }
            _ => self.item_cost(item),
        }
    }

    /// Return the treasury cost of purchasing an ordinary city building.
    /// Gold follows Civ VI's four-times-Production rate; the narrower Faith
    /// purchase paths use the existing two-times rate. District purchase
    /// discounts apply to either currency.
    pub fn building_purchase_cost(
        &self,
        pid: usize,
        cid: u32,
        building: &str,
        currency: &str,
    ) -> Option<f64> {
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        if city
            .queue
            .iter()
            .any(|item| matches!(item, Item::Building { building: queued } if queued == building))
        {
            return None;
        }
        match currency {
            "gold" => self.building_gold_purchase_cost(pid, cid, building),
            "faith" => self.building_faith_purchase_cost(pid, cid, building),
            _ => None,
        }
    }

    /// Whether Mercenary Companies prices `spec`: every combat and support
    /// unit. While the resolution halved Production, the menus of the logged
    /// games asked 16 for a Battering Ram, 25 for a Siege Tower and 60 for an
    /// Observation Balloon (2026-12-24, 40 games), and the full price for a
    /// Builder, a Settler, a Trader and a Spy.
    pub(in crate::game) fn mercenary_companies_price(spec: &crate::rules::UnitSpec) -> bool {
        matches!(spec.class.as_str(), "military" | "support")
    }

    /// City-sensitive production cost. Flood Barriers scale with the number
    /// of Coastal Lowland tiles they must protect; all other items retain the
    /// civilization-wide cost rules above.
    pub fn item_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        // A foundation keeps its own quote through research, menu changes
        // and pauses. A menu entry identifies a type, not a particular site.
        if let Item::District { district, pos } = item {
            if let Some(foundation) = self
                .map
                .get(*pos)
                .and_then(|tile| tile.district_foundation.as_ref())
            {
                if foundation.district == *district {
                    return foundation.cost;
                }
            }
        }
        // For a new build take the city's GetXCost, already adjusted by
        // the host for game speed and any applicable modifiers.
        if !self.host_buildable.is_empty() {
            if let Some(cost) = self
                .host_buildable
                .get(&cid)
                .and_then(|menu| menu.get(&Self::production_block_key(item)))
                .and_then(|entry| entry.cost)
                .filter(|cost| cost.is_finite() && *cost > 0.0)
            {
                return cost;
            }
        }
        if let Item::District { district, .. } = item {
            return self
                .game_speed
                .scale(self.district_cost_for_placement(pid, district, false))
                .floor();
        }
        // Nothing was ever paid for a City Center, so its repair is the whole
        // price of one: 27 on Online, on all 392 logged offers.
        if let Item::Repair { repair, pos } = item {
            if *repair == "district" && *pos == self.cities[&cid].pos {
                return self.game_speed.scale(CITY_CENTER_REPAIR).floor();
            }
        }
        if let Item::Building { building } = item {
            let spec = &self.rules.buildings[building];
            if !self.active_congress_effects.is_empty() {
                let district = spec
                    .district
                    .map(|district| self.district_family(district))
                    .unwrap_or(crate::name!("city_center"));
                if self.congress_effect_active("urban_development_treaty", "B", district.as_str())
                    || self.congress_effect_active("global_energy_treaty", "A", building)
                {
                    return f64::INFINITY;
                }
            }
            let per_lowland = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get_name(crate::name!("cost_per_coastal_lowland"))
                    .unwrap_or(0.0)
            };
            if per_lowland > 0.0 {
                let count = self.coastal_lowland_tiles(&self.cities[&cid]).len().max(1);
                let flood_level = (self.climate_phase / 2) as f64;
                return self
                    .game_speed
                    .scale(per_lowland * count as f64 * (1.0 + flood_level))
                    .floor();
            }
        }
        let mut cost = match item {
            Item::Formation { unit, formation } => {
                // GetUnitCorpsCost and GetUnitArmyCost in
                // civvis-t11-20261207T003440Z turn 169 put an Online
                // Skirmisher at 75, a Corps at 113 and an Army at 169.
                // Take the site discount once across the full formation.
                let naval = self.rules.units[unit].domain.as_deref() == Some("sea");
                let discount = self.formation_discount_pct(&self.cities[&cid], naval);
                let single = self.item_cost_for(pid, &Item::Unit { unit: *unit }).floor();
                let members = if *formation >= 2 { 3.0 } else { 2.0 };
                (single * members * (100.0 - discount) / 100.0).ceil()
            }
            _ => self.item_cost_for(pid, item),
        };
        let for_hire = match item {
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                Self::mercenary_companies_price(&self.rules.units[unit])
            }
            _ => false,
        };
        if for_hire {
            if self.congress_effect_active("mercenary_companies", "A", "production") {
                cost *= 2.0;
            } else if self.congress_effect_active("mercenary_companies", "B", "production") {
                // A half is rounded up: 15 becomes 8, 45 becomes 23.
                cost = (cost * 0.5).round();
            }
        }
        if let Item::Building { building } = item {
            if self.congress_effect_active("global_energy_treaty", "B", building) {
                cost *= 0.5;
            }
        }
        cost
    }

    /// The cost a building's purchase price is worked out from, before the cut
    /// to a whole number. At Online a Granary takes 32 Production and sells for
    /// 130 Gold, four times 32.5; a Workshop takes 97 and sells for 390. A unit
    /// is priced from its whole cost: a Spearman takes 32 and sells for 125.
    pub(in crate::game) fn building_price_basis(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        let whole = self.item_cost_for_city(pid, cid, item);
        let uncut = self.game_speed.scale(self.base_item_cost(item));
        if whole == uncut.floor() {
            uncut
        } else {
            whole
        }
    }

    /// Work already assigned to this exact item, including a paused build.
    /// An idle city's unassigned overflow is not an investment in every menu item.
    /// A wonder's work is the city's for that wonder on whatever plot it was
    /// placed (see [`Game::saved_item_progress`]).
    pub(crate) fn item_invested_production(&self, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        Self::saved_item_progress(city, item)
            + if city
                .queue
                .first()
                .is_some_and(|head| Self::same_item_work(head, item))
            {
                city.production
            } else {
                0.0
            }
    }

    /// Whether work paid into `head` is work on `item`: the same item, or the
    /// same wonder on another plot.
    pub(crate) fn same_item_work(head: &Item, item: &Item) -> bool {
        head == item
            || matches!((head, item),
                (Item::Wonder { wonder: a, .. }, Item::Wonder { wonder: b, .. }) if a == b)
    }

    /// The work `city` holds for `item` off its queue head. A wonder's work
    /// belongs to the city and the wonder, not to the plot it was placed on:
    /// the host's production menu reports one progress per wonder type (live
    /// T11 Deity, 2026-12-15/16: Statue of Liberty rows carrying 41-99
    /// Production in cities whose queue held something else), so work saved
    /// under any plot counts. Every other item's work is keyed exactly.
    pub(crate) fn saved_item_progress(city: &City, item: &Item) -> f64 {
        match item {
            Item::Wonder { wonder, .. } => {
                let prefix = format!("wonder:{wonder}:");
                city.production_progress
                    .range(prefix.clone()..)
                    .take_while(|(key, _)| key.starts_with(&prefix))
                    .map(|(_, work)| *work)
                    .sum()
            }
            _ => city
                .production_progress
                .get(&Self::item_progress_key(item))
                .copied()
                .unwrap_or(0.0),
        }
    }

    /// Remove and return [`Game::saved_item_progress`]: the work `item`
    /// resumes with when it takes the head.
    pub(crate) fn take_saved_item_progress(city: &mut City, item: &Item) -> f64 {
        match item {
            Item::Wonder { wonder, .. } => {
                let prefix = format!("wonder:{wonder}:");
                let keys: Vec<String> = city
                    .production_progress
                    .range(prefix.clone()..)
                    .take_while(|(key, _)| key.starts_with(&prefix))
                    .map(|(key, _)| key.clone())
                    .collect();
                keys.iter()
                    .filter_map(|key| city.production_progress.remove(key))
                    .sum()
            }
            _ => city
                .production_progress
                .remove(&Self::item_progress_key(item))
                .unwrap_or(0.0),
        }
    }

    /// Pause a city's queue while keeping its paid work on the current item.
    /// A replacement may resume its own saved work, but cannot spend this
    /// item's progress as overflow. An already empty queue keeps its overflow.
    pub fn pause_city_production(&mut self, cid: u32) -> bool {
        let Some(item) = self
            .cities
            .get(&cid)
            .and_then(|city| city.queue.first())
            .cloned()
        else {
            return false;
        };
        let key = Self::item_progress_key(&item);
        let city = self.cities.get_mut(&cid).unwrap();
        let paid = Self::take_saved_item_progress(city, &item) + city.production;
        if paid > 0.0 {
            city.production_progress.insert(key, paid);
        }
        city.production = 0.0;
        city.queue.clear();
        true
    }

    /// Production still required after active progress, item-specific paused
    /// progress, and unassigned overflow are applied. Search agents use this
    /// instead of treating a nearly complete build like a fresh one.
    pub(crate) fn item_remaining_cost_for_city(&self, pid: usize, cid: u32, item: &Item) -> f64 {
        let city = &self.cities[&cid];
        let mut invested = self.item_invested_production(cid, item);
        if city.queue.is_empty() {
            invested += city.production;
        }
        (self.item_cost_for_city(pid, cid, item) - invested).max(0.0)
    }

    /// Units_XP2.ResourceCost is the Standard bill for one unit. Online
    /// halves 20 to 10 and 5 to 2, but even a one-resource bill stays one.
    /// ResourceMaintenanceAmount is a separate per-turn expense.
    pub fn unit_resource_base_cost(&self, spec: &crate::rules::UnitSpec) -> f64 {
        self.starting_resource_cost(spec.resource_cost)
    }

    /// A one-time strategic bill at this game's speed, from its Standard one.
    #[inline]
    fn starting_resource_cost(&self, standard: f64) -> f64 {
        if standard <= 0.0 {
            return 0.0;
        }
        self.game_speed.scale(standard).floor().max(1.0)
    }

    /// Whether the empire can open a project that has a
    /// `Project_ResourceCosts` row: the resource is already committed to it
    /// here, or the stockpile covers it. Where the host sent the city's menu,
    /// the menu has answered that (`can_produce_host_gated`), and it still
    /// lists a project whose resource it has taken.
    fn project_resource_ready(&self, pid: usize, cid: u32, project: Name) -> bool {
        let Some(resource) = self.rules.projects[project].requires_resource else {
            return true;
        };
        let item = Item::Project { project };
        self.strategic_stockpile(pid, resource) + f64::EPSILON
            >= self.unit_resource_cost(cid, &item)
            || self.unit_resource_is_committed(cid, &item)
            || self.host_buildable.contains_key(&cid)
    }

    pub(in crate::game) fn formation_discount_pct(&self, city: &City, naval: bool) -> f64 {
        // MODIFIER_CITY_CORPS_ARMY_ADJUST_DISCOUNT applies by domain.
        if naval {
            self.city_building_effect(city, crate::name!("fleet_armada_production_pct"))
        } else {
            self.city_building_effect(city, crate::name!("corps_army_production_pct"))
                + self.city_district_effect(city, "corps_army_discount_pct")
                // RHAI v5's AI-only Corps/Army discount, a player attachment.
                + self.policy_effect(city.owner, crate::name!("player_corps_army_discount_pct"))
        }
        .clamp(0.0, 100.0)
    }

    /// The strategic resource that starting `item` takes from the stockpile:
    /// `Units_XP2.ResourceCost` for a unit, and for a project
    /// `Project_ResourceCosts.StartProductionCost`, which no discount names.
    pub(crate) fn unit_resource_cost(&self, cid: u32, item: &Item) -> f64 {
        // The host prices the exact city/tier after all modifiers. Preserve
        // explicit zero prices and do not discount or multiply them again.
        // Empty on ordinary boards, avoiding a key allocation there.
        if !self.host_unit_resource_prices.is_empty() {
            if let Some(cost) = self
                .host_unit_resource_prices
                .get(&cid)
                .and_then(|prices| prices.get(&Self::production_block_key(item)))
                .filter(|cost| cost.is_finite() && **cost >= 0.0)
            {
                return *cost;
            }
        }
        let (unit, multiplier) = match item {
            Item::Unit { unit } => (unit, 1.0),
            Item::Formation {
                unit, formation, ..
            } => (unit, if *formation >= 2 { 3.0 } else { 2.0 }),
            Item::Project { project } => {
                return self
                    .rules
                    .projects
                    .get(project)
                    .map_or(0.0, |spec| self.starting_resource_cost(spec.resource_cost));
            }
            _ => return 0.0,
        };
        let Some(spec) = self.rules.units.get(unit) else {
            return 0.0;
        };
        let base = self.unit_resource_base_cost(spec);
        if base == 0.0 {
            return 0.0;
        }
        let city = &self.cities[&cid];
        // GetUnitResourceCost in civvis-t11-20261213T124203Z, turn 181:
        // the new Seaport took 20/30 to 15/23. Round up once at the end.
        let formation_discount = if multiplier > 1.0 {
            self.formation_discount_pct(city, spec.domain.as_deref() == Some("sea"))
        } else {
            0.0
        };
        // A runtime player attachment can cut the bill too: RHAI v5's
        // AI-only "-20% strategic unit cost" (`data/modifiers.json`, `rhai5`).
        let discount = (self.governor_effect(
            city.owner,
            cid,
            crate::name!("strategic_resource_discount_pct"),
        ) + self
            .policy_effect(city.owner, crate::name!("strategic_unit_cost_discount_pct")))
        .clamp(0.0, 100.0);
        (base * multiplier * (100.0 - formation_discount) * (100.0 - discount) / 10_000.0).ceil()
    }

    #[inline]
    fn unit_resource_cost_fast(
        &self,
        cid: u32,
        city: &City,
        raw_resource_cost: f64,
        is_sea: bool,
        multiplier: f64,
        item: &Item,
    ) -> f64 {
        if !self.host_unit_resource_prices.is_empty() {
            if let Some(cost) = self
                .host_unit_resource_prices
                .get(&cid)
                .and_then(|prices| prices.get(&Self::production_block_key(item)))
                .filter(|cost| cost.is_finite() && **cost >= 0.0)
            {
                return *cost;
            }
        }
        if raw_resource_cost <= 0.0 {
            return 0.0;
        }
        let base = self.game_speed.scale(raw_resource_cost).floor().max(1.0);
        let formation_discount = if multiplier > 1.0 {
            self.formation_discount_pct(city, is_sea)
        } else {
            0.0
        };
        let owner = city.owner;
        let player = &self.players[owner];
        let gov_disc = if player.governor_roster.is_empty() {
            0.0
        } else {
            self.governor_effect(owner, cid, crate::name!("strategic_resource_discount_pct"))
        };
        let pol_disc = if player.policies.is_empty()
            && player.attached_modifiers.is_empty()
            && !self.query_memo.policy_reads_on.get()
        {
            0.0
        } else {
            self.policy_effect(owner, crate::name!("strategic_unit_cost_discount_pct"))
        };
        let discount = (gov_disc + pol_disc).clamp(0.0, 100.0);
        (base * multiplier * (100.0 - formation_discount) * (100.0 - discount) / 10_000.0).ceil()
    }

    /// Whether the empire holds what `cid` pays in `resource` to train `unit`.
    ///
    /// ⚠ This, not "holds any", is when Civilization VI takes the unit it replaces
    /// off the menu. In 26 live Online games (2026-12-20 to 12-24) the Trebuchet
    /// was on offer beside 9 Niter and never beside 10, a Bombard's price; Warrior,
    /// Man-at-Arms, Heavy Chariot and Quadrireme alike, over 6,084 city turns with
    /// 1 to 9 held. A city whose Governor cuts the price to 2 changes over at 2.
    /// Between the two our board could train neither.
    pub(in crate::game) fn city_affords_unit(&self, cid: u32, unit: Name, resource: Name) -> bool {
        let held = self.strategic_stockpile(self.cities[&cid].owner, resource);
        // A discount only lowers the full price, so most calls stop here.
        self.stock_pays_full_price(held, unit)
            || (held > 0.0
                && held + f64::EPSILON >= self.unit_resource_cost(cid, &Item::Unit { unit }))
    }

    /// Whether `held` of its resource pays for `unit` where nothing cuts the price.
    pub(in crate::game) fn stock_pays_full_price(&self, held: f64, unit: Name) -> bool {
        let spec = self.rules.units.get_interned(unit);
        held > 0.0
            && spec.is_none_or(|spec| held + f64::EPSILON >= self.unit_resource_base_cost(spec))
    }

    /// Drop queued units the owner has just retired. Without this a city that
    /// started a Slinger keeps finishing it long after Machinery, so the very
    /// technology that should have modernized the army delivers one more copy
    /// of the unit it replaced.
    pub(in crate::game) fn drop_obsolete_production(&mut self, pid: usize) {
        for cid in self.player_city_ids(pid) {
            let doomed: Vec<Item> = self.cities[&cid]
                .queue
                .iter()
                .filter(|item| match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => {
                        self.unit_is_obsolete(pid, unit)
                    }
                    _ => false,
                })
                .cloned()
                .collect();
            if doomed.is_empty() {
                continue;
            }
            // Strategic material already committed to the abandoned order goes
            // back to the stockpile rather than evaporating with the item.
            for item in &doomed {
                let key = Self::item_progress_key(item);
                let Some(unit) = (match item {
                    Item::Unit { unit } | Item::Formation { unit, .. } => Some(*unit),
                    _ => None,
                }) else {
                    continue;
                };
                let refund = self.cities[&cid]
                    .strategic_resource_commitments
                    .get(&key)
                    .copied()
                    .unwrap_or(0.0);
                let city = self.cities.get_mut(&cid).unwrap();
                city.strategic_resource_commitments.remove(&key);
                city.production_progress.remove(&key);
                if refund > 0.0 {
                    if let Some(resource) = self.rules.units[unit].requires_resource {
                        let held = self.strategic_stockpile(pid, resource);
                        let capacity = self.strategic_stockpile_capacity(pid);
                        self.players[pid]
                            .strategic_resources
                            .insert(Name::new(&resource), (held + refund).min(capacity));
                    }
                }
            }
            let city = self.cities.get_mut(&cid).unwrap();
            let head_dropped = city.queue.first().is_some_and(|item| doomed.contains(item));
            city.queue.retain(|item| !doomed.contains(item));
            if head_dropped {
                city.production = 0.0;
            }
        }
    }

    /// Unit production rules without the recursive obsolescence check. The
    /// resource credit is used only while automatically migrating an existing
    /// queue whose already-committed material can be refunded atomically.
    pub(in crate::game) fn can_produce_unit(
        &self,
        pid: usize,
        cid: u32,
        unit: impl AsName,
        check_obsolete: bool,
        resource_credit: f64,
    ) -> bool {
        let unit = unit.as_name();
        let Some(city) = self.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        let tables = ProductionRuleTables::get(&self.rules);
        if let Some(meta) = tables.unit_meta(unit) {
            return self.can_produce_unit_fast(
                pid,
                cid,
                city,
                unit,
                meta,
                tables,
                check_obsolete,
                resource_credit,
                None,
                None,
            );
        }
        let Some(spec) = self.rules.units.get_interned(unit) else {
            return false;
        };
        let names = ProductionNames::get();
        if !spec.buildable
            || spec.class == "religious"
            || unit == names.rock_band
            || unit == names.naturalist
            || spec
                .unique_to
                .as_deref()
                .is_some_and(|civ| civ != self.players[pid].civ.as_str())
        {
            return false;
        }
        self.can_produce_unit_spec(
            pid,
            cid,
            city,
            unit,
            spec,
            check_obsolete,
            resource_credit,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn can_produce_unit_fast(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        unit: Name,
        m: &UnitFastMeta,
        t: &ProductionRuleTables,
        check_obsolete: bool,
        resource_credit: f64,
        coastal_hint: Option<bool>,
        bits_hint: Option<Option<(u128, u128)>>,
    ) -> bool {
        if (m.flags & (U_BUILDABLE | U_RELIGIOUS | U_ROCK_OR_NAT)) != U_BUILDABLE {
            return false;
        }
        let player = &self.players[pid];
        let minor_or_barb = !player.is_major();
        let fast_ctx = if bits_hint.is_none() || m.unique_to.is_some() {
            self.player_fast_prod_ctx(pid)
        } else {
            None
        };
        if let Some(civ) = m.unique_to {
            if minor_or_barb {
                return false;
            }
            if let (Some(req_idx), Some((_, _, civ_idx, uses_civ6))) =
                (m.unique_to_civ_idx, fast_ctx)
            {
                if !uses_civ6 || civ_idx != Some(usize::from(req_idx)) {
                    return false;
                }
            } else if civ.as_str() != player.civ.as_str() || !self.uses_civ6_content(pid) {
                return false;
            }
        }
        let tech_civic_bits = bits_hint.unwrap_or_else(|| fast_ctx.map(|(tb, cb, _, _)| (tb, cb)));
        let (fast_bits, tbits_ok, cbits_ok, tbits_raw) = match tech_civic_bits {
            Some((tb, cb)) if t.all_fit_bits => (
                true,
                tb | (1u128 << 127),
                cb | (1u128 << 127),
                tb & !(1u128 << 127),
            ),
            _ => (false, 0, 0, 0),
        };
        let unlocked = if fast_bits {
            test_bit_128(tbits_ok, m.tech_bit) && test_bit_128(cbits_ok, m.civic_bit)
        } else {
            bit_unlocked(tech_civic_bits, m.tech_bit, m.civic_bit).unwrap_or_else(|| {
                let spec = &self.rules.units[unit];
                self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
            })
        };
        if !unlocked {
            return false;
        }
        if check_obsolete {
            let obsolete = if fast_bits {
                test_bit_128(tbits_raw, m.obsolete_tech_bit)
            } else {
                bit_has_tech(tech_civic_bits, m.obsolete_tech_bit).unwrap_or_else(|| {
                    self.rules.units[unit]
                        .obsolete_tech
                        .is_some_and(|tech| self.has_tech_with_bits(pid, tech_civic_bits, tech))
                })
            };
            if obsolete {
                return false;
            }
        }
        let names = ProductionNames::get();
        if unit == names.settler
            && (player.is_minor
                || city.pop < 2
                || ((!player.policies.is_empty()
                    || !player.attached_modifiers.is_empty()
                    || self.query_memo.policy_reads_on.get())
                    && self.policy_effect(pid, names.no_settling) > 0.0))
        {
            return false;
        }
        if (m.flags & U_SEA) != 0 {
            let coastal = coastal_hint.unwrap_or_else(|| self.city_is_coastal(city));
            if !coastal {
                return false;
            }
        }
        if let Some(building) = m.requires_building {
            let has_b = city.buildings.iter().any(|&built| {
                built == building
                    || t.building_replaces
                        .get(built.id() as usize)
                        .copied()
                        .flatten()
                        == Some(building)
            });
            if !has_b {
                return false;
            }
        }
        if let Some(req_fam) = m.requires_district_fam {
            let has_d = req_fam == names.city_center
                || city.districts.0.iter().any(|(built, positions)| {
                    !positions.is_empty()
                        && t.district_family_of(*built)
                            .unwrap_or_else(|| self.district_family(*built))
                            == req_fam
                });
            if !has_d {
                return false;
            }
        }
        let prod_ctx_cache = std::cell::Cell::new(
            fast_ctx.map(|(_, _, civ_idx, uses_civ6)| Some((civ_idx, uses_civ6))),
        );
        let get_prod_ctx = || -> Option<(Option<usize>, bool)> {
            if let Some(cached) = prod_ctx_cache.get() {
                return cached;
            }
            let fresh = self
                .player_fast_prod_ctx(pid)
                .map(|(_, _, civ_idx, uses_civ6)| (civ_idx, uses_civ6));
            prod_ctx_cache.set(Some(fresh));
            fresh
        };
        let civ_may_replace = |u: Name| -> bool {
            if minor_or_barb {
                return false;
            }
            if !t.civ_repl_masks_ready {
                return true;
            }
            let mask = t
                .unit_replaced_by_civ_mask
                .get(u.id() as usize)
                .copied()
                .unwrap_or(0);
            if mask == 0 {
                return false;
            }
            match get_prod_ctx() {
                Some((Some(civ_idx), uses_civ6)) => uses_civ6 && test_bit_128(mask, civ_idx as u8),
                Some((None, _)) => false,
                None => true,
            }
        };
        let resolve_repl = |u: Name| -> Name {
            if let Some((Some(civ_idx), uses_civ6)) = get_prod_ctx() {
                if let Some(pairs) = t.civ_unit_repls.get(civ_idx) {
                    if pairs.is_empty() || !uses_civ6 {
                        return u;
                    }
                    if let Some((base, unique)) = self.withheld_leader_unit(pid) {
                        if u == base || u == unique {
                            return base;
                        }
                    }
                    for &(from, to) in pairs.iter() {
                        if from == u {
                            return to;
                        }
                    }
                    return u;
                }
            }
            self.player_unit_replacement(pid, u)
        };
        if !minor_or_barb
            && m.has_replacement
            && civ_may_replace(unit)
            && resolve_repl(unit) != unit
        {
            return false;
        }
        let has_any_strategic = !player.strategic_resources.is_empty();
        if check_obsolete {
            if let Some(base) = m.upgrade_to {
                if minor_or_barb || !m.upgrade_to_has_repl || !civ_may_replace(base) {
                    if m.upgrade_to_buildable {
                        let target_unlocked = if fast_bits {
                            test_bit_128(tbits_ok, m.upgrade_to_tech_bit)
                                && test_bit_128(cbits_ok, m.upgrade_to_civic_bit)
                        } else {
                            bit_unlocked(
                                tech_civic_bits,
                                m.upgrade_to_tech_bit,
                                m.upgrade_to_civic_bit,
                            )
                            .unwrap_or_else(|| {
                                self.rules.units.get_interned(base).is_some_and(|ts| {
                                    self.unlocked_with_bits(
                                        pid,
                                        tech_civic_bits,
                                        &ts.tech,
                                        &ts.civic,
                                    )
                                })
                            })
                        };
                        if target_unlocked
                            && m.upgrade_to_req_res.is_none_or(|resource| {
                                has_any_strategic && self.city_affords_unit(cid, base, resource)
                            })
                        {
                            return false;
                        }
                    }
                } else {
                    let target = resolve_repl(base);
                    if let Some(tmeta) = t.unit_meta(target) {
                        if (tmeta.flags & U_BUILDABLE) != 0 {
                            let target_unlocked = if fast_bits {
                                test_bit_128(tbits_ok, tmeta.tech_bit)
                                    && test_bit_128(cbits_ok, tmeta.civic_bit)
                            } else {
                                bit_unlocked(tech_civic_bits, tmeta.tech_bit, tmeta.civic_bit)
                                    .unwrap_or_else(|| {
                                        self.rules.units.get_interned(target).is_some_and(|ts| {
                                            self.unlocked_with_bits(
                                                pid,
                                                tech_civic_bits,
                                                &ts.tech,
                                                &ts.civic,
                                            )
                                        })
                                    })
                            };
                            if target_unlocked
                                && tmeta.requires_resource.is_none_or(|resource| {
                                    has_any_strategic
                                        && self.city_affords_unit(cid, target, resource)
                                })
                            {
                                return false;
                            }
                        }
                    } else if let Some(target_spec) = self.rules.units.get_interned(target) {
                        if target_spec.buildable
                            && self.unlocked_with_bits(
                                pid,
                                tech_civic_bits,
                                &target_spec.tech,
                                &target_spec.civic,
                            )
                            && target_spec.requires_resource.is_none_or(|resource| {
                                has_any_strategic && self.city_affords_unit(cid, target, resource)
                            })
                        {
                            return false;
                        }
                    }
                }
            }
        }
        if unit == names.spy && !self.can_produce_spy_unit(pid, cid, names.spy) {
            return false;
        }
        if let Some(resource) = m.requires_resource {
            let item = Item::Unit { unit };
            let resource_cost = self.unit_resource_cost_fast(
                cid,
                city,
                m.raw_resource_cost,
                (m.flags & U_SEA) != 0,
                1.0,
                &item,
            );
            if resource_cost > 0.0
                && !(!city.strategic_resource_commitments.is_empty()
                    && self.unit_resource_is_committed(cid, &item))
                && (if has_any_strategic {
                    self.strategic_stockpile(pid, resource)
                } else {
                    0.0
                }) + resource_credit
                    + f64::EPSILON
                    < resource_cost
            {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(in crate::game) fn city_is_coastal(&self, city: &City) -> bool {
        let Some(index) = self.map.tiles.index_of(city.pos) else {
            return false;
        };
        let tiles = self.map.tiles.values().as_slice();
        let mtables = crate::game::movement::movement_tables(&self.rules);
        match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index]
                .as_slice()
                .iter()
                .any(|&nb| mtables.is_water(&tiles[nb as usize])),
            None => self
                .map
                .neighbor_indices(index)
                .as_slice()
                .iter()
                .any(|&nb| mtables.is_water(&tiles[nb as usize])),
        }
    }

    #[inline]
    fn building_required_society(spec: &crate::rules::BuildingSpec) -> Option<&'static str> {
        if spec.effects.is_empty() {
            return None;
        }
        let names = ProductionNames::get();
        for (effect, society) in [
            (names.requires_hermetic_order, "hermetic_order"),
            (names.requires_owls_of_minerva, "owls_of_minerva"),
            (names.requires_voidsingers, "voidsingers"),
        ] {
            if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0 {
                return Some(society);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn can_produce_unit_spec(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        check_obsolete: bool,
        resource_credit: f64,
        coastal_hint: Option<bool>,
    ) -> bool {
        let bits = self.player_tech_civic_bits(pid);
        self.can_produce_unit_spec_with_bits(
            pid,
            cid,
            city,
            unit,
            spec,
            check_obsolete,
            resource_credit,
            coastal_hint,
            bits,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::game) fn can_produce_unit_spec_with_bits(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        unit: Name,
        spec: &crate::rules::UnitSpec,
        check_obsolete: bool,
        resource_credit: f64,
        coastal_hint: Option<bool>,
        tech_civic_bits: Option<(u128, u128)>,
    ) -> bool {
        let names = ProductionNames::get();
        let player = &self.players[pid];
        with_production_rule_tables(&self.rules, |tables| {
            let meta = tables.and_then(|t| t.unit_meta(unit));
            if let Some(m) = meta {
                if (m.flags & (U_BUILDABLE | U_RELIGIOUS | U_ROCK_OR_NAT)) != U_BUILDABLE {
                    return false;
                }
                if let Some(civ) = m.unique_to {
                    if civ.as_str() != player.civ.as_str() {
                        return false;
                    }
                }
                let unlocked = bit_unlocked(tech_civic_bits, m.tech_bit, m.civic_bit)
                    .unwrap_or_else(|| {
                        self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    });
                if !unlocked {
                    return false;
                }
                if m.unique_to.is_some() && !self.uses_civ6_content(pid) {
                    return false;
                }
            } else {
                if !spec.buildable
                    || spec.class == "religious"
                    || unit == names.rock_band
                    || unit == names.naturalist
                    || spec
                        .unique_to
                        .as_deref()
                        .is_some_and(|civilization| civilization != player.civ.as_str())
                {
                    return false;
                }
                if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic) {
                    return false;
                }
                if spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civilization| !self.owns_civ_unique(pid, civilization))
                {
                    return false;
                }
            }
            // A city-state is permanently one city. This is an engine rule rather
            // than an AI preference so captured, granted, and externally commanded
            // minor Settlers cannot turn it into an ordinary empire.
            if unit == names.settler
                && (player.is_minor
                    || city.pop < 2
                    || ((!player.policies.is_empty()
                        || !player.attached_modifiers.is_empty()
                        || self.query_memo.policy_reads_on.get())
                        && self.policy_effect(pid, names.no_settling) > 0.0))
            {
                return false;
            }
            let is_sea = meta.map_or_else(
                || spec.domain.as_deref() == Some("sea"),
                |m| (m.flags & U_SEA) != 0,
            );
            if is_sea {
                let coastal = coastal_hint.unwrap_or_else(|| self.city_is_coastal(city));
                if !coastal {
                    return false;
                }
            }
            if let Some(building) = spec.requires_building {
                let has_b = if let Some(t) = tables {
                    city.buildings.iter().any(|&built| {
                        built == building
                            || t.building_replaces
                                .get(built.id() as usize)
                                .copied()
                                .flatten()
                                == Some(building)
                    })
                } else {
                    self.city_has_building_family(city, building)
                };
                if !has_b {
                    return false;
                }
            }
            if let Some(district) = spec.requires_district {
                let has_d = if let Some(t) = tables {
                    let req_fam = meta
                        .and_then(|m| m.requires_district_fam)
                        .or_else(|| t.district_family_of(district))
                        .unwrap_or_else(|| self.district_family(district));
                    req_fam == names.city_center
                        || city.districts.0.iter().any(|(built, positions)| {
                            !positions.is_empty()
                                && t.district_family_of(*built)
                                    .unwrap_or_else(|| self.district_family(*built))
                                    == req_fam
                        })
                } else {
                    self.city_has_district_family(city, district)
                };
                if !has_d {
                    return false;
                }
            }
            let minor_or_barb = !player.is_major();
            let resolve_repl = |u: Name| -> Name {
                if minor_or_barb {
                    return u;
                }
                if let Some(t) = tables {
                    if let Some((Some(civ_idx), _)) = self.player_civ_and_pantheon_idx(pid) {
                        if let Some(pairs) = t.civ_unit_repls.get(civ_idx) {
                            if pairs.is_empty() || !self.uses_civ6_content(pid) {
                                return u;
                            }
                            if let Some((base, unique)) = self.withheld_leader_unit(pid) {
                                if u == base || u == unique {
                                    return base;
                                }
                            }
                            for &(from, to) in pairs.iter() {
                                if from == u {
                                    return to;
                                }
                            }
                            return u;
                        }
                    }
                }
                self.player_unit_replacement(pid, u)
            };
            // A civilization with a unique replacement cannot train the base.
            let has_repl = meta.map_or_else(
                || {
                    is_leader_unit(unit)
                        || self.rules.unit_replacements.get_interned(unit).is_some()
                },
                |m| m.has_replacement,
            );
            if !minor_or_barb && has_repl && resolve_repl(unit) != unit {
                return false;
            }
            if check_obsolete {
                let obsolete = meta
                    .and_then(|m| bit_has_tech(tech_civic_bits, m.obsolete_tech_bit))
                    .unwrap_or_else(|| {
                        spec.obsolete_tech
                            .is_some_and(|tech| self.has_tech_with_bits(pid, tech_civic_bits, tech))
                    });
                if obsolete {
                    return false;
                }
                if let Some(base) = spec.upgrade_to {
                    let upg_has_repl = meta.map_or_else(
                        || {
                            is_leader_unit(base)
                                || self.rules.unit_replacements.get_interned(base).is_some()
                        },
                        |m| m.upgrade_to_has_repl,
                    );
                    if let (Some(m), true) = (meta, minor_or_barb || !upg_has_repl) {
                        if m.upgrade_to_buildable {
                            let target_unlocked = bit_unlocked(
                                tech_civic_bits,
                                m.upgrade_to_tech_bit,
                                m.upgrade_to_civic_bit,
                            )
                            .unwrap_or_else(|| {
                                self.rules.units.get_interned(base).is_some_and(|ts| {
                                    self.unlocked_with_bits(
                                        pid,
                                        tech_civic_bits,
                                        &ts.tech,
                                        &ts.civic,
                                    )
                                })
                            });
                            if target_unlocked
                                && m.upgrade_to_req_res.is_none_or(|resource| {
                                    self.city_affords_unit(cid, base, resource)
                                })
                            {
                                return false;
                            }
                        }
                    } else {
                        let target = if minor_or_barb || !upg_has_repl {
                            base
                        } else {
                            resolve_repl(base)
                        };
                        if let Some(tmeta) = tables.and_then(|t| t.unit_meta(target)) {
                            if (tmeta.flags & U_BUILDABLE) != 0 {
                                let target_unlocked =
                                    bit_unlocked(tech_civic_bits, tmeta.tech_bit, tmeta.civic_bit)
                                        .unwrap_or_else(|| {
                                            self.rules.units.get_interned(target).is_some_and(
                                                |ts| {
                                                    self.unlocked_with_bits(
                                                        pid,
                                                        tech_civic_bits,
                                                        &ts.tech,
                                                        &ts.civic,
                                                    )
                                                },
                                            )
                                        });
                                if target_unlocked
                                    && tmeta.requires_resource.is_none_or(|resource| {
                                        self.city_affords_unit(cid, target, resource)
                                    })
                                {
                                    return false;
                                }
                            }
                        } else if let Some(target_spec) = self.rules.units.get_interned(target) {
                            if target_spec.buildable
                                && self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &target_spec.tech,
                                    &target_spec.civic,
                                )
                                && target_spec.requires_resource.is_none_or(|resource| {
                                    self.city_affords_unit(cid, target, resource)
                                })
                            {
                                return false;
                            }
                        }
                    }
                }
            }
            if unit == names.spy {
                let capacity = self.spy_capacity(pid).max(0) as usize;
                if capacity == 0 {
                    return false;
                }
                // Counts mirrored `UNIT_SPY` units too — see `spy_agents`.
                let existing = self.spy_agents(pid);
                if existing >= capacity {
                    return false;
                }
                // Spies queued in the empire's OTHER cities. A `Produce` order
                // replaces the asking city's whole queue, so a Spy already at the
                // head of this city's queue is the claim being asked about, not a
                // second one: counting it made a queued Spy illegal the moment the
                // empire had exactly one free slot, and the AI then replaced it and
                // queued it again every turn without ever finishing it.
                let mut queued = 0usize;
                self.cities.with_ids_for_owner(pid, |cids| {
                    for &other_cid in cids {
                        if other_cid != cid
                            && self.cities[&other_cid]
                                .queue
                                .iter()
                                .any(|q| matches!(q, Item::Unit { unit } if *unit == names.spy))
                        {
                            queued += 1;
                        }
                    }
                });
                if existing + queued >= capacity {
                    return false;
                }
            }
            if let Some(resource) = spec.requires_resource {
                let item = Item::Unit { unit };
                let resource_cost = self.unit_resource_cost(cid, &item);
                if resource_cost > 0.0
                    && !(!city.strategic_resource_commitments.is_empty()
                        && self.unit_resource_is_committed(cid, &item))
                    && self.strategic_stockpile(pid, resource) + resource_credit + f64::EPSILON
                        < resource_cost
                {
                    return false;
                }
            }
            true
        })
    }

    /// Non-allocating twin of [`Game::production_block_key`], for callers
    /// that only ever compare or hash the key — never look it up in a
    /// `String`-keyed map fed by the live mirror (`blocked_production`,
    /// `blocked_purchases`, `host_buildable`, `host_purchasable`; those stay
    /// `String`-keyed because they cross the bridge's serde boundary).
    /// `Name` is already an interned, `Copy` id, so building this key touches
    /// no allocator.
    pub(crate) fn production_key(item: &Item) -> ProductionKey {
        match item {
            Item::Formation { unit, formation } => ProductionKey::Formation(*unit, *formation),
            Item::Unit { unit } => ProductionKey::Unit(*unit),
            Item::Building { building } => ProductionKey::Building(*building),
            Item::District { district, .. } => ProductionKey::District(*district),
            Item::Wonder { wonder, .. } => ProductionKey::Wonder(*wonder),
            Item::Repair { repair, .. } => ProductionKey::Repair(*repair),
            Item::Project { project } => ProductionKey::Project(*project),
            Item::Product { product } => ProductionKey::Product(*product),
        }
    }

    pub(crate) fn production_block_key(item: &Item) -> String {
        Self::production_key(item).to_block_string()
    }

    pub(crate) fn replace_blocked_production(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_production = Arc::new(blocked);
        // This field is mirror input rather than an Action, so it does not cross the
        // ordinary successful-apply invalidation below. A menu derived before sync
        // must not survive after the host has rejected one of its entries.
        self.query_memo.producible.borrow_mut().clear();
    }

    pub(crate) fn replace_blocked_purchases(&mut self, blocked: BTreeMap<u32, BTreeSet<String>>) {
        self.blocked_purchases = Arc::new(blocked);
    }

    pub(crate) fn replace_host_unit_resource_prices(
        &mut self,
        prices: BTreeMap<u32, BTreeMap<String, f64>>,
    ) {
        self.host_unit_resource_prices = Arc::new(prices);
        self.query_memo.producible.borrow_mut().clear();
    }

    /// The host's own turns-to-complete for an item in this city
    /// (`BuildQueue:GetTurnsLeft`), when the export carried it.
    pub fn host_production_turns(&self, cid: u32, item: &Item) -> Option<f64> {
        if self.host_buildable.is_empty() {
            return None;
        }
        self.host_buildable
            .get(&cid)?
            .get(&Self::production_block_key(item))?
            .turns
    }

    /// Whether the host menu is asked about this kind of item at all. Repairs
    /// and Corporation products are not among the exported families.
    pub(in crate::game) fn host_menu_gates(item: &Item) -> bool {
        !matches!(item, Item::Repair { .. } | Item::Product { .. })
    }

    /// The host's purchase price for an item in this city in a currency, when
    /// the export carried this city's purchase menu: `Some(None)` is the host
    /// declining to sell, `None` is no menu — ask the model.
    pub(in crate::game) fn host_purchase_price(
        &self,
        cid: u32,
        item: &Item,
        currency: &str,
    ) -> Option<Option<f64>> {
        if self.host_purchasable.is_empty() {
            return None;
        }
        let menu = self.host_purchasable.get(&cid)?;
        let entry = menu.get(&Self::production_block_key(item));
        Some(match currency {
            "gold" => entry.and_then(|entry| entry.gold),
            "faith" => entry.and_then(|entry| entry.faith),
            _ => None,
        })
    }

    /// Whether the host recently refused to let this city BUY this item.
    ///
    /// ⚠ `pub(crate)` because the legal-action enumeration is not the only way a
    /// purchase happens. `buy_gold_infrastructure`, `buy_gold_unit`,
    /// `buy_gold_military` and the missionary buyer all build an `Action::Buy*`
    /// themselves and call `apply` directly, so a gate that lives only in the
    /// enumeration never runs for them — which is exactly how the same Granary
    /// was re-bought in the same city on turns 114, 117, 121, 122, 123 and 128 of
    /// live run `civvis-20260804T091315Z`, 8 of that game's 9 purchases refused.
    pub(crate) fn purchase_is_blocked(&self, cid: u32, item: &Item) -> bool {
        if self.blocked_purchases.is_empty() {
            return false;
        }
        let Some(blocked) = self.blocked_purchases.get(&cid) else {
            return false;
        };
        let key = Self::production_block_key(item);
        if blocked.contains(&key) {
            return true;
        }
        // The host purchase event names the unit type, not the Corps/Army wrapper.
        // One refusal therefore cools down every formation of that unit in this city.
        matches!(item, Item::Formation { unit, .. } if blocked.contains(&format!("unit:{unit}")))
    }

    pub(in crate::game) fn purchase_action_is_blocked(&self, action: &Action) -> bool {
        match action {
            Action::Buy {
                city,
                unit,
                formation,
                ..
            } => {
                let item = if *formation == 0 {
                    Item::Unit { unit: *unit }
                } else {
                    Item::Formation {
                        unit: *unit,
                        formation: *formation,
                    }
                };
                self.purchase_is_blocked(*city, &item)
            }
            Action::BuyBuilding { city, building, .. } => self.purchase_is_blocked(
                *city,
                &Item::Building {
                    building: *building,
                },
            ),
            Action::BuyDistrict {
                city,
                district,
                pos,
                ..
            } => self.purchase_is_blocked(
                *city,
                &Item::District {
                    district: *district,
                    pos: *pos,
                },
            ),
            _ => false,
        }
    }

    fn has_formation_infrastructure(&self, city: &City, naval: bool) -> bool {
        if naval {
            self.city_has_building_family(city, crate::name!("seaport"))
        } else {
            self.city_has_building_family(city, crate::name!("military_academy"))
                || city.districts.0.iter().any(|(district, positions)| {
                    district == "ikanda"
                        && positions
                            .iter()
                            .any(|&position| self.district_is_active(city, district, position))
                })
        }
    }

    #[cold]
    #[inline(never)]
    fn can_produce_spy_unit(&self, pid: usize, cid: u32, spy_name: Name) -> bool {
        let capacity = self.spy_capacity(pid).max(0) as usize;
        if capacity == 0 {
            return false;
        }
        let existing = self.spy_agents(pid);
        if existing >= capacity {
            return false;
        }
        let mut queued = 0usize;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &other_cid in cids {
                if other_cid != cid
                    && self.cities[&other_cid]
                        .queue
                        .iter()
                        .any(|q| matches!(q, Item::Unit { unit } if *unit == spy_name))
                {
                    queued += 1;
                }
            }
        });
        existing + queued < capacity
    }

    #[cold]
    #[inline(never)]
    fn can_produce_host_gated(&self, cid: u32, item: &Item) -> bool {
        // Both maps a block key is looked up in are keyed by the live
        // mirror, and empty otherwise — so build the (allocating) `String`
        // form only when a map actually holds an entry for this city, not
        // unconditionally on every candidate item of every ordinary board.
        if !self.blocked_production.is_empty()
            && self.blocked_production.get(&cid).is_some_and(|items| {
                !items.is_empty() && items.contains(Self::production_block_key(item).as_str())
            })
        {
            return false;
        }
        let city = &self.cities[&cid];
        // ★ THE POSITIVE GATE. The set above says what the host REFUSED; this
        // one says what the host OFFERS — `BuildQueue:CanProduce(hash, false,
        // true)` for every family, exported per city (`StateCity::buildable`)
        // and translated onto the same keys. Empty on an ordinary board and on
        // an older export, so nothing changes there. The queue is exempt: the
        // head is the host's own `producing`, listed or not at its discretion.
        if (!self.host_buildable.is_empty() || !self.host_district_plots.is_empty())
            && Self::host_menu_gates(item)
        {
            if !self.host_buildable.is_empty() {
                if let Some(menu) = self.host_buildable.get(&cid) {
                    // The queue scan below only ever compares keys, never looks
                    // one up in a `String`-keyed map, so it stays on the
                    // non-allocating `ProductionKey` throughout.
                    let key = Self::production_key(item);
                    if !menu.contains_key(key.to_block_string().as_str())
                        && !city
                            .queue
                            .iter()
                            .any(|queued| Self::production_key(queued) == key)
                    {
                        return false;
                    }
                }
            }
            if let Item::District { district, pos } = item {
                if !self.host_district_plots.is_empty()
                    && self
                        .host_district_plots
                        .get(&cid)
                        .and_then(|plots| plots.get(district))
                        .is_some_and(|plots| !plots.contains(pos))
                    && !city.queue.contains(item)
                {
                    return false;
                }
            }
        }
        true
    }

    #[inline(never)]
    fn can_produce_formation(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        item: &Item,
        unit: Name,
        formation: u8,
    ) -> bool {
        let tables = ProductionRuleTables::get(&self.rules);
        let Some(meta) = tables.unit_meta(unit) else {
            return false;
        };
        if self.players[pid].is_minor
            || !matches!(formation, 1 | 2)
            || (meta.flags & U_MILITARY) == 0
            || (meta.flags & U_AIR) != 0
            || (meta.flags & U_CAN_FORMATIONS) == 0
            || !self.formation_unlocked(pid, &unit, formation)
        {
            return false;
        }
        if !self.has_formation_infrastructure(city, (meta.flags & U_SEA) != 0) {
            return false;
        }
        let committed = !city.strategic_resource_commitments.is_empty()
            && self.unit_resource_is_committed(cid, item);
        let base_unit_ok = if !self.is_arena()
            && self.blocked_production.is_empty()
            && self.host_buildable.is_empty()
        {
            city.owner == pid
                && self.can_produce_unit_fast(
                    pid, cid, city, unit, meta, tables, true, 0.0, None, None,
                )
        } else {
            self.can_produce(pid, cid, &Item::Unit { unit })
        };
        if !base_unit_ok {
            if !committed || (meta.flags & U_BUILDABLE) == 0 {
                return false;
            }
            let unlocked = bit_unlocked(
                self.player_tech_civic_bits(pid),
                meta.tech_bit,
                meta.civic_bit,
            )
            .unwrap_or_else(|| {
                let spec = &self.rules.units[unit];
                self.unlocked(pid, &spec.tech, &spec.civic)
            });
            if !unlocked {
                return false;
            }
        }
        if let Some(resource) = meta.requires_resource {
            let mult = if formation >= 2 { 3.0 } else { 2.0 };
            let resource_cost = self.unit_resource_cost_fast(
                cid,
                city,
                meta.raw_resource_cost,
                (meta.flags & U_SEA) != 0,
                mult,
                item,
            );
            if resource_cost > 0.0
                && !committed
                && (if self.players[pid].strategic_resources.is_empty() {
                    0.0
                } else {
                    self.strategic_stockpile(pid, resource)
                }) + f64::EPSILON
                    < resource_cost
            {
                return false;
            }
        }
        true
    }

    #[cold]
    #[inline(never)]
    fn can_produce_building_special_checks(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        item: &Item,
        meta: &ProducibleBuildingMeta,
    ) -> bool {
        let names = ProductionNames::get();
        let building = meta.name;
        let congress_district = meta.district_family;
        let flags = meta.flags;
        if !self.active_congress_effects.is_empty()
            && (self.congress_effect_active(
                "urban_development_treaty",
                "B",
                congress_district.as_str(),
            ) || self.congress_effect_active("global_energy_treaty", "A", &building))
        {
            return false;
        }
        if (meta.extra_flags & BX_OUTER_DEFENSE) != 0 {
            if city.wall_hp < self.city_max_wall_hp(city) {
                return false;
            }
            // STEEL_UNLOCK_URBAN_DEFENSES closes new starts. The
            // native menu keeps work already paid for, even paused
            // walls whose exported progress rounds down to zero.
            if (self.host_buildable.is_empty() || !self.host_buildable.contains_key(&cid))
                && self.tree_effect(pid, names.urban_defenses) > 0.0
                && self.item_invested_production(cid, item) <= 0.0
            {
                return false;
            }
        }
        if (flags & B_PROTECT_COASTAL_LOWLANDS) != 0 && self.coastal_lowland_tiles(city).is_empty()
        {
            return false;
        }
        if (meta.extra_flags & BX_WONDER) != 0 && self.wonder_built_name(building) {
            return false; // one per world
        }
        if (meta.extra_flags & BX_COASTAL) != 0 && !self.city_is_coastal(city) {
            return false;
        }
        if (flags & B_REQUIRES_RIVER_CITY) != 0 && !self.map.tiles[&city.pos].has_river() {
            return false;
        }
        if (flags & B_REQUIRES_FRESH_WATER_CITY) != 0 {
            let fresh = self.map.tiles.index_of(city.pos).is_some_and(|index| {
                let tiles = self.map.tiles.values().as_slice();
                if tiles[index].has_river() {
                    return true;
                }
                let lake = crate::name!("lake");
                let oasis = crate::name!("oasis");
                match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[index].as_slice().iter().any(|&nb| {
                        let tile = &tiles[nb as usize];
                        tile.terrain == lake || tile.feature == Some(oasis)
                    }),
                    None => self
                        .map
                        .neighbor_indices(index)
                        .as_slice()
                        .iter()
                        .any(|&nb| {
                            let tile = &tiles[nb as usize];
                            tile.terrain == lake || tile.feature == Some(oasis)
                        }),
                }
            });
            if !fresh {
                return false;
            }
        }
        true
    }

    #[inline(never)]
    fn can_produce_building(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        item: &Item,
        building: Name,
    ) -> bool {
        let tables = ProductionRuleTables::get(&self.rules);
        let Some(meta) = tables.building_meta(building) else {
            return false;
        };
        let player = &self.players[pid];
        let player_society = player.secret_society.as_deref();
        // Reject locked/duplicate/non-owned buildings before checking districts
        // or searching for a replacement.
        let is_buildable = (meta.extra_flags & BX_BUILDABLE) != 0;
        if (!is_buildable && player_society.is_none()) || city.buildings.contains(&building) {
            return false;
        }
        let prod_ctx = self.player_fast_prod_ctx(pid);
        if let Some(civ) = meta.unique_to {
            if let (Some(req_idx), Some((_, _, civ_idx, uses_civ6))) =
                (meta.unique_to_civ_idx, prod_ctx)
            {
                if !uses_civ6 || civ_idx != Some(usize::from(req_idx)) {
                    return false;
                }
            } else if !self.owns_civ_unique(pid, civ.as_str()) {
                return false;
            }
        }
        let unlocked = bit_unlocked(
            prod_ctx.map(|(tb, cb, _, _)| (tb, cb)),
            meta.tech_bit,
            meta.civic_bit,
        )
        .unwrap_or_else(|| {
            let spec = &self.rules.buildings[building];
            self.unlocked(pid, &spec.tech, &spec.civic)
        });
        if !unlocked {
            return false;
        }
        let flags = meta.flags;
        if !is_buildable {
            let req_soc = if (flags & B_REQ_HERMETIC) != 0 {
                Some("hermetic_order")
            } else if (flags & B_REQ_OWLS) != 0 {
                Some("owls_of_minerva")
            } else if (flags & B_REQ_VOIDSINGERS) != 0 {
                Some("voidsingers")
            } else {
                None
            };
            if req_soc != player_society {
                return false;
            }
        }
        if (flags & B_REQ_SOCIETY_MASK) != 0
            && (((flags & B_REQ_HERMETIC) != 0 && player_society != Some("hermetic_order"))
                || ((flags & B_REQ_OWLS) != 0 && player_society != Some("owls_of_minerva"))
                || ((flags & B_REQ_VOIDSINGERS) != 0 && player_society != Some("voidsingers")))
        {
            return false;
        }
        let has_b_family = |family: Name| -> bool {
            city.buildings.iter().any(|&built| {
                built == family
                    || tables
                        .building_replaces
                        .get(built.id() as usize)
                        .copied()
                        .flatten()
                        == Some(family)
            })
        };
        if let Some(req) = meta.single_req {
            if !has_b_family(req) {
                return false;
            }
        } else if (meta.extra_flags & BX_COMPLEX_REQS) != 0 {
            let spec = &self.rules.buildings[building];
            if !spec.requires.iter().all(|required| has_b_family(*required))
                || (!spec.requires_any.is_empty()
                    && !spec
                        .requires_any
                        .iter()
                        .any(|required| has_b_family(*required)))
                || spec.excludes.iter().any(|excluded| has_b_family(*excluded))
                || !self.government_tier_reached(pid, spec.government_tier)
            {
                return false;
            }
        }
        let names = ProductionNames::get();
        let congress_district = meta.district_family;
        if congress_district != names.city_center {
            let mut has_active_district = false;
            for (built, positions) in &city.districts.0 {
                if positions.is_empty() {
                    continue;
                }
                let same_fam = tables.district_family_of(*built).map_or_else(
                    || self.district_is_family(built, congress_district),
                    |f| f == congress_district,
                );
                if !same_fam {
                    continue;
                }
                for &position in positions {
                    if self.district_is_active(city, built, position)
                        && !self.unit_ids_at(position).iter().any(|unit| {
                            self.units[unit].owner != pid
                                && self.is_at_war(pid, self.units[unit].owner)
                        })
                    {
                        has_active_district = true;
                        break;
                    }
                }
                if has_active_district {
                    break;
                }
            }
            if !has_active_district {
                return false;
            }
        }
        if ((meta.extra_flags & (BX_OUTER_DEFENSE | BX_WONDER | BX_COASTAL)) != 0
            || (flags
                & (B_PROTECT_COASTAL_LOWLANDS
                    | B_REQUIRES_RIVER_CITY
                    | B_REQUIRES_FRESH_WATER_CITY))
                != 0
            || !self.active_congress_effects.is_empty())
            && !self.can_produce_building_special_checks(pid, cid, city, item, meta)
        {
            return false;
        }
        let minor_or_barb = !player.is_major();
        if minor_or_barb && player_society.is_none() {
            return true;
        }
        let bid = building.id() as usize;
        if tables.civ_repl_masks_ready {
            let civ_mask = tables
                .building_replaced_by_civ_mask
                .get(bid)
                .copied()
                .unwrap_or(0);
            let soc_mask = tables
                .building_replaced_by_society_mask
                .get(bid)
                .copied()
                .unwrap_or(0);
            if civ_mask == 0 && soc_mask == 0 {
                return true;
            }
            if soc_mask != 0
                && player_society
                    .and_then(society_bit)
                    .is_some_and(|bit| (soc_mask & bit) != 0)
            {
                return false;
            }
            if !minor_or_barb && civ_mask != 0 {
                if let Some((_, _, civ_idx, uses_civ6)) = prod_ctx {
                    return !(uses_civ6
                        && civ_idx.is_some_and(|ci| test_bit_128(civ_mask, ci as u8)));
                }
            } else {
                return true;
            }
        }
        let Some(replacers) = tables.building_replaced_by_meta.get(bid) else {
            return true;
        };
        if replacers.is_empty() {
            return true;
        }
        !replacers.iter().any(|&(cand_unique, cand_soc)| {
            (!minor_or_barb
                && cand_unique.is_some_and(|owner| self.owns_civ_unique(pid, owner.as_str())))
                || player_society.is_some_and(|ps| cand_soc == Some(ps))
        })
    }

    #[inline(never)]
    fn can_produce_district(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        district: Name,
        pos: Pos,
    ) -> bool {
        let tables = ProductionRuleTables::get(&self.rules);
        let Some(meta) = tables.district_meta(district) else {
            return false;
        };
        let minor_or_barb = !self.players[pid].is_major();
        let prod_ctx = self.player_fast_prod_ctx(pid);
        if let Some(civ) = meta.unique_to {
            if minor_or_barb {
                return false;
            }
            if let (Some(req_idx), Some((_, _, civ_idx, uses_civ6))) =
                (meta.unique_to_civ_idx, prod_ctx)
            {
                if !uses_civ6 || civ_idx != Some(usize::from(req_idx)) {
                    return false;
                }
            } else if !self.owns_civ_unique(pid, civ.as_str()) {
                return false;
            }
        }
        let unlocked = bit_unlocked(
            prod_ctx.map(|(tb, cb, _, _)| (tb, cb)),
            meta.tech_bit,
            meta.civic_bit,
        )
        .unwrap_or_else(|| {
            let spec = &self.rules.districts[district];
            self.unlocked(pid, &spec.tech, &spec.civic)
        });
        if !unlocked || pos == city.pos {
            return false;
        }
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        if tile.owner_city != Some(cid)
            || tile.district.is_some()
            || tile.wonder.is_some()
            || tile.submerged
        {
            return false;
        }
        if !minor_or_barb {
            let did = district.id() as usize;
            let replaced = if tables.civ_repl_masks_ready {
                let civ_mask = tables
                    .district_replaced_by_civ_mask
                    .get(did)
                    .copied()
                    .unwrap_or(0);
                if civ_mask == 0 {
                    false
                } else if let Some((_, _, civ_idx, uses_civ6)) = prod_ctx {
                    uses_civ6 && civ_idx.is_some_and(|ci| test_bit_128(civ_mask, ci as u8))
                } else {
                    tables
                        .district_replaced_by_civ
                        .get(did)
                        .is_some_and(|owners| {
                            owners
                                .iter()
                                .any(|&owner| self.owns_civ_unique(pid, owner.as_str()))
                        })
                }
            } else {
                tables
                    .district_replaced_by_civ
                    .get(did)
                    .is_some_and(|owners| {
                        owners
                            .iter()
                            .any(|&owner| self.owns_civ_unique(pid, owner.as_str()))
                    })
            };
            if replaced {
                return false;
            }
        }
        self.district_sites(cid, district).contains(&pos)
    }

    #[inline(never)]
    fn can_produce_wonder(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        wonder: Name,
        pos: Pos,
    ) -> bool {
        if self.players[pid].is_minor {
            return false;
        }
        let tables = ProductionRuleTables::get(&self.rules);
        let Some(meta) = tables.wonder_meta(wonder) else {
            return false;
        };
        let unlocked = bit_unlocked(
            self.player_tech_civic_bits(pid),
            meta.tech_bit,
            meta.civic_bit,
        )
        .unwrap_or_else(|| {
            let spec = &self.rules.wonders[wonder];
            self.unlocked(pid, &spec.tech, &spec.civic)
        });
        if !unlocked
            || pos == city.pos
            || self.map.get(pos).is_none_or(|t| {
                t.owner_city != Some(cid)
                    || t.district.is_some()
                    || t.wonder.is_some()
                    || t.submerged
            })
        {
            return false;
        }
        !self.wonder_built_name(wonder) && self.wonder_sites(cid, &wonder).contains(&pos)
    }

    #[inline(never)]
    fn can_produce_repair(
        &self,
        pid: usize,
        cid: u32,
        city: &City,
        item: &Item,
        repair: Name,
        pos: Pos,
    ) -> bool {
        let Some(tile) = self.map.get(pos) else {
            return false;
        };
        let is_district = repair == crate::name!("district");
        // The City Center is no `tile.district`: the city itself remembers it.
        // Its buildings wait for it, as the host offers none of them before.
        let is_center = pos == city.pos;
        let broken = match (is_district, is_center) {
            (true, true) => city.center_pillaged,
            (true, false) => tile.pillaged,
            (false, true) => !city.center_pillaged && city.pillaged_buildings.contains(&repair),
            (false, false) => city.pillaged_buildings.contains(&repair),
        };
        if !broken
            || tile.owner_city != Some(cid)
            || (tile.district.is_none() && !is_center)
            // Expansion2_InGameText: LOC_DISTRICT_REPAIR_LOCATION_FLOODED.
            // A Flood Barrier must clear flooding before repairs can start.
            || tile.flooded
            || tile.submerged
            || self.unit_ids_at(pos).iter().any(|unit| {
                self.units[unit].owner != pid && self.is_at_war(pid, self.units[unit].owner)
            })
        {
            return false;
        }
        // Civ VI exports repairable districts and buildings in the city's
        // `buildable` menu under `district:<name>` / `building:<name>`.
        // When the host omits a pillaged item from that menu (e.g., a
        // worship building whose faith changed, fallout-contaminated
        // districts, or a building inside a pillaged district), ordering
        // it leaves the city idle on `producing=None`.
        if !self.host_buildable.is_empty() {
            if let Some(menu) = self.host_buildable.get(&cid) {
                let key = if is_district && is_center {
                    ProductionKey::District(crate::name!("city_center"))
                } else if is_district {
                    let Some(district) = tile.district else {
                        return false;
                    };
                    ProductionKey::District(district)
                } else {
                    ProductionKey::Building(repair)
                };
                if !menu.contains_key(key.to_block_string().as_str())
                    && !city
                        .queue
                        .iter()
                        .any(|queued| Self::production_key(queued) == key || queued == item)
                {
                    return false;
                }
            }
        }
        if is_district {
            true
        } else {
            // ★★★ A PILLAGED PREREQUISITE IS REPAIRED FIRST. The host
            // refuses a Coal Power Plant repair while the Factory it
            // requires is still pillaged ("This building requires a
            // Factory building."). Live King 20261004T083931Z: Caracas
            // lost its Workshop, Factory and Coal Power Plant at turn
            // 144; the plant was the cheapest repair, so the city chose
            // it and the host refused it every turn from 147 to 205,
            // 59 turns with an empty queue.
            self.rules.buildings.get(repair).is_some_and(|building| {
                building.district.as_ref().is_some_and(|family| {
                    if is_center {
                        return *family == crate::name!("city_center");
                    }
                    tile.district
                        .is_some_and(|district| self.district_is_family(district, family))
                }) && !building
                    .requires
                    .iter()
                    .any(|required| city.pillaged_buildings.contains(required))
            })
        }
    }

    #[inline(never)]
    fn can_produce_project(&self, pid: usize, cid: u32, city: &City, project: Name) -> bool {
        // `GameOptions::ai_space_tech_floor`: true unless set.
        if self.ai_space_tech_floor.is_some()
            && !self.space_project_tech_floor_met(pid, project.as_str())
        {
            return false;
        }
        let names = ProductionNames::get();
        if project == names.repair_outer_defenses {
            let max = self.city_max_wall_hp(city);
            return max > 0
                && city.wall_hp < max
                && self.turn.saturating_sub(city.last_attacked) >= 3
                // "Production cannot be applied to anything in tiles
                // containing contamination" (`NUKES_3`).
                && !self.fallout_at(city.pos);
        }
        if project == names.repair_encampment {
            let max_wall = self.city_max_wall_hp(city);
            return self.city_has_district_family(city, names.encampment)
                && (city.encampment_pillaged
                    || city.encampment_hp < 100
                    || city.encampment_wall_hp < max_wall)
                && self.turn.saturating_sub(city.encampment_last_attacked) >= 3;
        }
        // Repairs keep the one city functional; ordinary district,
        // Great Person, loyalty, victory, and conversion projects are
        // major-civilization activity and are never a minor fallback.
        let player = &self.players[pid];
        if !player.is_major() {
            return false;
        }
        let tables = ProductionRuleTables::get(&self.rules);
        let Some(meta) = tables.project_meta(project) else {
            return false;
        };
        if (meta.flags & P_REQUIRES_HOST_COMP) != 0 {
            let spec = &self.rules.projects[project];
            if !spec
                .host_competition_kinds()
                .any(|kind| self.host_competition(pid, kind).is_some())
            {
                return false;
            }
        }
        let unlocked = bit_unlocked(
            self.player_tech_civic_bits(pid),
            meta.tech_bit,
            meta.civic_bit,
        )
        .unwrap_or_else(|| {
            let spec = &self.rules.projects[project];
            spec.tech.as_ref().is_none_or(|t| player.techs.contains(t))
                && spec
                    .civic
                    .as_ref()
                    .is_none_or(|c| player.civics.contains(c))
        });
        if !unlocked {
            return false;
        }
        if (meta.flags & P_IS_LASER) != 0
            && self.tree_effect(pid, names.laser_station_projects) <= 0.0
        {
            return false;
        }
        if let Some(main_fam) = meta.main_district_fam {
            let has_active_fam = |fam: Name| -> bool {
                if fam == names.city_center {
                    return true;
                }
                city.districts.0.iter().any(|(d, positions)| {
                    !positions.is_empty()
                        && tables
                            .district_family_of(*d)
                            .map_or_else(|| self.district_is_family(d, fam), |f| f == fam)
                        && positions
                            .iter()
                            .any(|&pos| self.district_is_active(city, d, pos))
                })
            };
            let (alt_start, alt_len) = meta.alt_district_range;
            let alts = &tables.project_alt_district_fams
                [alt_start as usize..(alt_start + alt_len) as usize];
            if !has_active_fam(main_fam) && !alts.iter().any(|&alt| has_active_fam(alt)) {
                return false;
            }
        }
        if (meta.flags & P_HAS_REQ_PROJECTS) != 0
            && !self.rules.projects[project]
                .requires
                .iter()
                .all(|required| player.science_projects.contains(required.as_str()))
        {
            return false;
        }
        if (meta.flags & P_COSTS_RESOURCE) != 0 && !self.project_resource_ready(pid, cid, project) {
            return false;
        }
        let (rb_start, rb_len) = meta.req_building_range;
        if rb_len > 0 {
            let req_bs =
                &tables.project_req_buildings[rb_start as usize..(rb_start + rb_len) as usize];
            if !req_bs.iter().all(|&family| {
                city.buildings.iter().any(|&built| {
                    built == family
                        || tables
                            .building_replaces
                            .get(built.id() as usize)
                            .copied()
                            .flatten()
                            == Some(family)
                })
            }) {
                return false;
            }
        }
        if let Some(target) = meta.converted_plant {
            let current = city.buildings.iter().find(|&&building| {
                building == names.coal_power_plant
                    || building == names.oil_power_plant
                    || building == names.nuclear_power_plant
            });
            if current.is_none_or(|&plant| plant == target) {
                return false;
            }
        }
        (meta.flags & P_REPEATABLE) != 0 || !player.science_projects.contains(project.as_str())
    }

    #[cold]
    #[inline(never)]
    fn can_produce_product(&self, pid: usize, cid: u32, city: &City, product: Name) -> bool {
        if !self.players[pid].is_major()
            || self
                .rules
                .resources
                .get(product)
                .is_none_or(|resource| resource.class != "luxury")
            || self.world_product_count(&product) >= 5
            || self.product_slot_city(pid, cid).is_none()
        {
            return false;
        }
        self.city_active_economic_improvement(city)
            .is_some_and(|(resource, corporation)| corporation && resource == product)
    }

    pub fn can_produce(&self, pid: usize, cid: u32, item: &Item) -> bool {
        // An arena builds things that fight and nothing else. Stated once
        // here, at the gate every queue, every AI production choice and every
        // client menu already asks, rather than as a rule each of them has to
        // remember separately.
        if self.is_arena() && (self.tactics.production == 0 || !self.arena_allows_production(item))
        {
            return false;
        }
        if (!self.blocked_production.is_empty()
            || !self.host_buildable.is_empty()
            || !self.host_district_plots.is_empty())
            && !self.can_produce_host_gated(cid, item)
        {
            return false;
        }
        let city = &self.cities[&cid];
        match item {
            Item::Formation { unit, formation } => {
                self.can_produce_formation(pid, cid, city, item, *unit, *formation)
            }
            Item::Unit { unit } => {
                if city.owner != pid {
                    return false;
                }
                let tables = ProductionRuleTables::get(&self.rules);
                if let Some(meta) = tables.unit_meta(*unit) {
                    self.can_produce_unit_fast(
                        pid, cid, city, *unit, meta, tables, true, 0.0, None, None,
                    )
                } else {
                    self.can_produce_unit(pid, cid, unit, true, 0.0)
                }
            }
            Item::Building { building } => {
                self.can_produce_building(pid, cid, city, item, *building)
            }
            Item::District { district, pos } => {
                self.can_produce_district(pid, cid, city, *district, *pos)
            }
            Item::Wonder { wonder, pos } => self.can_produce_wonder(pid, cid, city, *wonder, *pos),
            Item::Repair { repair, pos } => {
                self.can_produce_repair(pid, cid, city, item, *repair, *pos)
            }
            Item::Project { project } => self.can_produce_project(pid, cid, city, *project),
            Item::Product { product } => self.can_produce_product(pid, cid, city, *product),
        }
    }

    /// The `Item::Repair`s of [`Game::producible_items`], in its order,
    /// without deciding the rest of the menu.
    ///
    /// ★ Every production pick (`pick_item_unprotected`) opened by building
    /// the whole menu (every unit and formation, every wonder's sites, every
    /// district's ranked sites) only to look for a repair in it. The repairs
    /// are the menu's one part read from the city's own districts, and this
    /// is the very loop the menu adds them with.
    pub fn producible_repairs(&self, pid: usize, cid: u32) -> Vec<Item> {
        let mut repairs = Vec::new();
        self.push_producible_repairs(pid, cid, &mut repairs);
        repairs
    }

    fn push_producible_repairs(&self, pid: usize, cid: u32, items: &mut Vec<Item>) {
        if self.is_arena() {
            return;
        }
        let city = &self.cities[&cid];
        let has_pillaged_buildings = !city.pillaged_buildings.is_empty();
        if city.center_pillaged {
            let ruin = Item::Repair {
                repair: crate::name!("district"),
                pos: city.pos,
            };
            if self.can_produce(pid, cid, &ruin) {
                items.push(ruin);
            }
        }
        // Conquest breaks every City Center building the city keeps.
        for building in &city.pillaged_buildings {
            let repair = Item::Repair {
                repair: *building,
                pos: city.pos,
            };
            if self.can_produce(pid, cid, &repair) {
                items.push(repair);
            }
        }
        for (_, positions) in &city.districts.0 {
            for pos in positions {
                let tile = &self.map.tiles[pos];
                if !tile.pillaged && !has_pillaged_buildings {
                    continue;
                }
                if tile.pillaged {
                    let district_repair = Item::Repair {
                        repair: crate::name!("district"),
                        pos: *pos,
                    };
                    if self.can_produce(pid, cid, &district_repair) {
                        items.push(district_repair);
                    }
                }
                if has_pillaged_buildings {
                    let district = tile.district.unwrap_or(crate::name!(""));
                    for building in &city.pillaged_buildings {
                        let matches_district =
                            self.rules.buildings.get(building).is_some_and(|spec| {
                                spec.district
                                    .as_ref()
                                    .is_some_and(|family| self.district_is_family(district, family))
                            });
                        if matches_district {
                            let repair = Item::Repair {
                                repair: *building,
                                pos: *pos,
                            };
                            if self.can_produce(pid, cid, &repair) {
                                items.push(repair);
                            }
                        }
                    }
                }
            }
        }
    }

    fn producible_board_cache_keys(
        &self,
        pid: usize,
        cid: u32,
    ) -> Option<(ProducibleBoardKey, u64, u64, u64, Pos)> {
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0
            || !self.blocked_production.is_empty()
            || !self.blocked_districts.is_empty()
            || !self.blocked_wonders.is_empty()
            || !self.host_buildable.is_empty()
            || !self.host_unit_resource_prices.is_empty()
            || !self.host_wonder_sites.is_empty()
            || !self.host_district_sites.is_empty()
            || !self.host_district_plots.is_empty()
            || !self.host_district_capacity.is_empty()
            || !self.host_observed.is_empty()
            || !self.host_competitions.is_empty()
            || self.ai_space_tech_floor.is_some()
            || !self.game_modes.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            return None;
        }
        let city = self.cities.get(&cid)?;
        if !city.strategic_resource_commitments.is_empty() {
            return None;
        }
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty()
            || (city.owner != pid
                && self
                    .players
                    .get(city.owner)
                    .is_some_and(|co| !co.attached_modifiers.is_empty()))
        {
            return None;
        }
        let tables = ProductionRuleTables::get(&self.rules);
        let war_mask = self.war_mask_cached(pid)?;
        let (tech_bits, civic_bits) = self.player_tech_civic_bits(pid)?;

        #[inline(always)]
        fn mix(h: &mut u64, v: u64) {
            *h ^= v;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }

        #[inline(always)]
        fn mix_str(h: &mut u64, s: &str) {
            mix(h, s.len() as u64);
            for &b in s.as_bytes() {
                mix(h, u64::from(b));
            }
        }

        let mut enemy_district_mask = 0u64;
        if war_mask != 0 && !city.districts.is_empty() {
            if city.districts.len() > 64 {
                return None;
            }
            let mut bit_i = 0usize;
            for (_, positions) in &city.districts.0 {
                for &pos in positions {
                    let occupied = self.unit_ids_at(pos).iter().any(|uid| {
                        let owner = self.units[uid].owner;
                        owner != pid && owner < 64 && ((war_mask >> owner) & 1) != 0
                    });
                    if occupied {
                        enemy_district_mask |= 1u64 << bit_i;
                    }
                    bit_i += 1;
                }
            }
        }

        let names = ProductionNames::get();
        let mut sig = 0xcbf2_9ce4_8422_2325_u64;
        mix(&mut sig, war_mask);
        mix(&mut sig, enemy_district_mask);

        // Combine spy capacity/queued count and empire-wide districts (for
        // `max_per_empire` districts like Government Plaza / Diplomatic
        // Quarter) into a single pass over the seat's cities.
        let spy_cap = if player.is_major() {
            self.spy_capacity(pid).max(0) as usize
        } else {
            0
        };
        let spy_existing = if spy_cap > 0 { self.spy_agents(pid) } else { 0 };
        let check_spy_queue = spy_cap > 0 && spy_existing < spy_cap;
        let mut spy_queued = 0usize;
        self.cities.with_ids_for_owner(city.owner, |cids| {
            for &other_cid in cids {
                let c = &self.cities[&other_cid];
                if check_spy_queue
                    && city.owner == pid
                    && other_cid != cid
                    && c.queue
                        .iter()
                        .any(|q| matches!(q, Item::Unit { unit } if *unit == names.spy))
                {
                    spy_queued += 1;
                }
                if !c.districts.0.is_empty() {
                    for &(d, ref positions) in &c.districts.0 {
                        if !positions.is_empty() && tables.is_empire_limited_district(d) {
                            for _ in positions {
                                mix(&mut sig, (u64::from(other_cid) << 32) | u64::from(d.id()));
                            }
                        }
                    }
                }
            }
        });
        if check_spy_queue && city.owner != pid {
            self.cities.with_ids_for_owner(pid, |cids| {
                for &other_cid in cids {
                    if other_cid != cid
                        && self.cities[&other_cid]
                            .queue
                            .iter()
                            .any(|q| matches!(q, Item::Unit { unit } if *unit == names.spy))
                    {
                        spy_queued += 1;
                    }
                }
            });
        }
        mix(&mut sig, spy_cap as u64);
        mix(&mut sig, spy_existing as u64);
        mix(&mut sig, spy_queued as u64);

        // Active World Congress effects and native competitions.
        if !self.active_congress_effects.is_empty() {
            for e in &self.active_congress_effects {
                if e.expires > self.turn {
                    mix_str(&mut sig, &e.resolution);
                    mix_str(&mut sig, &e.outcome);
                    mix_str(&mut sig, &e.target);
                }
            }
        }
        if let Some(comp) = self
            .competition
            .as_ref()
            .filter(|c| c.ends > self.turn && c.target != Some(pid))
        {
            mix(&mut sig, 0x636f_6d70);
            mix_str(&mut sig, &comp.kind);
        }

        // City state (omitting raw `city.production` float and `last_attacked`
        // turn counters in favor of the exact boolean thresholds read by
        // `producible_items`).
        let wall_repair_ready =
            self.turn.saturating_sub(city.last_attacked) >= 3 && !self.fallout_at(city.pos);
        let enc_repair_ready = self.turn.saturating_sub(city.encampment_last_attacked) >= 3;
        mix(&mut sig, city.owner as u64);
        mix(
            &mut sig,
            ((city.pos.0 as i64 as u64) << 32) | (city.pos.1 as u32 as u64),
        );
        let pop_bucket = u64::from(city.pop >= 2) | ((1 + (city.pop.max(1) - 1) as u64 / 3) << 1);
        mix(&mut sig, pop_bucket);
        mix(&mut sig, city.keepsakes.stamp());
        mix(&mut sig, city.wall_hp as i64 as u64);
        mix(&mut sig, city.encampment_hp as i64 as u64);
        mix(&mut sig, city.encampment_wall_hp as i64 as u64);
        mix(
            &mut sig,
            u64::from(city.encampment_pillaged)
                | (u64::from(wall_repair_ready) << 1)
                | (u64::from(enc_repair_ready) << 2)
                | (u64::from(city.center_pillaged) << 3),
        );
        mix(&mut sig, city.buildings.len() as u64);
        for &b in &city.buildings {
            mix(&mut sig, u64::from(b.id()));
        }
        mix(&mut sig, city.pillaged_buildings.len() as u64);
        for &b in &city.pillaged_buildings {
            mix(&mut sig, u64::from(b.id()));
        }
        for ruin in &city.ruined {
            mix(&mut sig, (1u64 << 63) ^ u64::from(ruin.id()));
        }
        mix(&mut sig, city.districts.len() as u64);
        for (d, positions) in &city.districts.0 {
            for &pos in positions {
                mix(&mut sig, u64::from(d.id()));
                mix(
                    &mut sig,
                    ((pos.0 as i64 as u64) << 32) | (pos.1 as u32 as u64),
                );
            }
        }
        mix(&mut sig, city.owned_tiles.len() as u64);
        for &p in &city.owned_tiles {
            mix(&mut sig, ((p.0 as i64 as u64) << 32) | (p.1 as u32 as u64));
        }
        // The Government Plaza's buildings wait for their government tier.
        if city.districts.contains_key(names.government_plaza) {
            mix(&mut sig, u64::from(self.highest_government_tier(pid)));
        }
        // Invested production only affects outer-defense walls after Urban
        // Defenses is unlocked (`item_invested_production(cid, &it) <= 0.0`).
        let has_urban = self.tree_effect(pid, names.urban_defenses) > 0.0;
        mix(&mut sig, u64::from(has_urban));
        if has_urban {
            let mut wall_invested_mask = 0u64;
            for (i, (bname, pkey)) in tables.outer_defense_buildings.iter().enumerate() {
                let saved = city.production_progress.get(pkey).copied().unwrap_or(0.0);
                let active = if city.production > 0.0
                    && matches!(city.queue.first(), Some(Item::Building { building }) if building == bname)
                {
                    city.production
                } else {
                    0.0
                };
                if saved + active > 0.0 {
                    if i < 64 {
                        wall_invested_mask |= 1u64 << i;
                    } else {
                        mix(&mut sig, u64::from(bname.id()));
                    }
                }
            }
            mix(&mut sig, wall_invested_mask);
        }

        // Fold every built wonder on the board (and any wonder built in fog
        // recorded on `host_unavailable_wonders` by redacted decision views)
        // so wonder uniqueness and empire mountain-wonder adjacency stay exact.
        for c in self.cities.values() {
            if !c.wonders.is_empty() {
                mix(&mut sig, (c.owner as u64) << 32 | u64::from(c.id));
                for &w in c.wonders.keys() {
                    mix(&mut sig, u64::from(w.id()));
                }
            }
        }
        if !self.host_unavailable_wonders.is_empty() {
            mix(&mut sig, self.host_unavailable_wonders.len() as u64);
            for &w in self.host_unavailable_wonders.iter() {
                mix(&mut sig, u64::from(w.id()));
            }
        }
        // A calibrated rival chair is offered no Statue of Liberty plot.
        if self.wonder_left_to_others(pid, crate::name!("statue_of_liberty")) {
            mix(&mut sig, 0x5354_4154_5545);
        }
        if let Some(&obs_wall) = self.observed_city_max_wall_hp.get(&cid) {
            mix(&mut sig, 0x7761_6c6c);
            mix(&mut sig, obs_wall as i64 as u64);
        }

        // Player state read by production rules and district site yield ranking.
        let uses_civ6 = self.uses_civ6_content(pid);
        let basil = player.civ == "Byzantium" && self.byzantium_uses_basil_kit(pid);
        let nan_madol = self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Nan Madol");
        let vilnius_level = if !player.alliances.is_empty()
            && self.grants_city_state_unique_bonus(pid, "Vilnius")
        {
            self.highest_active_alliance_level(pid) as u64 + 1
        } else {
            0
        };
        let (gov_adj_pct, gov_res_disc_val) = if !player.governor_roster.is_empty()
            && player.governor_roster.values().any(|s| s.city == Some(cid))
        {
            let v1 =
                self.governor_effect(pid, cid, crate::name!("commercial_harbor_adjacency_pct"));
            let v2 = self.governor_effect(
                city.owner,
                cid,
                crate::name!("strategic_resource_discount_pct"),
            );
            (if v1 == 0.0 { 0 } else { v1.to_bits() }, v2)
        } else if city.owner != pid
            && self.players.get(city.owner).is_some_and(|co| {
                !co.governor_roster.is_empty()
                    && co.governor_roster.values().any(|s| s.city == Some(cid))
            })
        {
            let v2 = self.governor_effect(
                city.owner,
                cid,
                crate::name!("strategic_resource_discount_pct"),
            );
            (0, v2)
        } else {
            (0, 0.0)
        };
        let gov_res_disc = if gov_res_disc_val == 0.0 {
            0
        } else {
            gov_res_disc_val.to_bits()
        };
        let city_has_religion = player.religion.is_none() && self.city_religion(city).is_some();
        if let Some((civ_idx, pantheon_idx)) = self.player_civ_and_pantheon_idx(pid) {
            mix(&mut sig, civ_idx.map_or(u64::MAX, |i| i as u64));
            mix(&mut sig, pantheon_idx.map_or(u64::MAX, |i| i as u64));
        } else {
            mix_str(&mut sig, &player.civ);
            if let Some(pantheon) = player.pantheon.as_deref() {
                mix_str(&mut sig, pantheon);
            }
        }
        if let Some(leader) = self.observed_leader_types.get(&pid) {
            mix_str(&mut sig, leader);
        }
        mix(&mut sig, tech_bits as u64);
        mix(&mut sig, (tech_bits >> 64) as u64);
        mix(&mut sig, civic_bits as u64);
        mix(&mut sig, (civic_bits >> 64) as u64);
        mix(
            &mut sig,
            u64::from(player.is_minor)
                | (u64::from(player.is_barbarian) << 1)
                | (u64::from(player.religion.is_some()) << 2)
                | (u64::from(self.victory_conditions.science) << 3)
                | (u64::from(uses_civ6) << 4)
                | (u64::from(basil) << 5)
                | (u64::from(player.anarchy_turns == 0) << 6)
                | (u64::from(nan_madol) << 7)
                | (u64::from(city_has_religion) << 8)
                | ((self.game_speed as u64) << 9),
        );
        mix(&mut sig, vilnius_level);
        mix(&mut sig, gov_adj_pct);
        mix(&mut sig, gov_res_disc);
        if let Some(soc) = player.secret_society.as_deref() {
            mix_str(&mut sig, soc);
        }
        mix(&mut sig, player.science_projects.len() as u64);
        for proj in &player.science_projects {
            mix_str(&mut sig, proj);
        }
        let mut relevant_policies = 0u64;
        for &card in &player.policies {
            if tables.policy_affects_producible_of(card) {
                mix(&mut sig, u64::from(card.id()));
                relevant_policies += 1;
            }
        }
        mix(&mut sig, relevant_policies);
        let mut pos_res_count = 0u64;
        if !player.strategic_resources.is_empty() {
            let disc = (gov_res_disc_val
                + if tables.any_policy_strategic_discount
                    && self
                        .players
                        .get(city.owner)
                        .is_some_and(|co| !co.policies.is_empty())
                {
                    self.policy_effect(city.owner, crate::name!("strategic_unit_cost_discount_pct"))
                } else {
                    0.0
                })
            .clamp(0.0, 100.0);
            let land_fdisc = if !city.buildings.is_empty()
                || !city.districts.is_empty()
                || (tables.any_policy_corps_discount
                    && self
                        .players
                        .get(city.owner)
                        .is_some_and(|co| !co.policies.is_empty()))
            {
                self.formation_discount_pct(city, false)
            } else {
                0.0
            };
            let sea_fdisc = if !city.buildings.is_empty() {
                self.formation_discount_pct(city, true)
            } else {
                0.0
            };
            if city.owner != pid {
                mix(&mut sig, if disc == 0.0 { 0 } else { disc.to_bits() });
                mix(
                    &mut sig,
                    if land_fdisc == 0.0 {
                        0
                    } else {
                        land_fdisc.to_bits()
                    },
                );
                mix(
                    &mut sig,
                    if sea_fdisc == 0.0 {
                        0
                    } else {
                        sea_fdisc.to_bits()
                    },
                );
            }
            for (&res, &amt) in &player.strategic_resources {
                if amt <= 0.0 || amt.is_nan() {
                    continue;
                }
                pos_res_count += 1;
                mix(&mut sig, u64::from(res.id()));
                let bucket = if let Some(slot) = tables.resource_slot_of(res) {
                    let len = tables.resource_base_costs_len[slot];
                    if len <= 4 {
                        let mut mask = 1u64;
                        let mut shift = 1u32;
                        let eps_amt = amt + f64::EPSILON;
                        for &raw_cost in &tables.resource_base_costs[slot][..usize::from(len)] {
                            let base = self.game_speed.scale(raw_cost).floor().max(1.0);
                            let c1 = (base * 1.0 * 100.0 * (100.0 - disc) / 10_000.0).ceil();
                            let cl2 = (base * 2.0 * (100.0 - land_fdisc) * (100.0 - disc)
                                / 10_000.0)
                                .ceil();
                            let cl3 = (base * 3.0 * (100.0 - land_fdisc) * (100.0 - disc)
                                / 10_000.0)
                                .ceil();
                            let cs2 = (base * 2.0 * (100.0 - sea_fdisc) * (100.0 - disc)
                                / 10_000.0)
                                .ceil();
                            let cs3 = (base * 3.0 * (100.0 - sea_fdisc) * (100.0 - disc)
                                / 10_000.0)
                                .ceil();
                            if c1 <= 0.0 || eps_amt >= c1 {
                                mask |= 1u64 << shift;
                            }
                            if cl2 <= 0.0 || eps_amt >= cl2 {
                                mask |= 1u64 << (shift + 1);
                            }
                            if cl3 <= 0.0 || eps_amt >= cl3 {
                                mask |= 1u64 << (shift + 2);
                            }
                            if cs2 <= 0.0 || eps_amt >= cs2 {
                                mask |= 1u64 << (shift + 3);
                            }
                            if cs3 <= 0.0 || eps_amt >= cs3 {
                                mask |= 1u64 << (shift + 4);
                            }
                            shift += 5;
                        }
                        mask
                    } else if amt >= 80.0 {
                        u64::MAX
                    } else {
                        amt.to_bits()
                    }
                } else {
                    amt.to_bits()
                };
                mix(&mut sig, bucket);
            }
        }
        mix(&mut sig, pos_res_count);
        // Which of the projects that take a strategic resource it covers.
        let mut covered_projects = 0u64;
        if pos_res_count > 0 {
            for (i, &(resource, standard)) in tables.project_resource_costs.iter().enumerate() {
                if self.strategic_stockpile(pid, resource) + f64::EPSILON
                    >= self.starting_resource_cost(standard)
                {
                    covered_projects |= 1u64 << (i & 63);
                }
            }
        }
        mix(&mut sig, covered_projects);
        if city.owner != pid {
            if let Some((ctb, ccb)) = self.player_tech_civic_bits(city.owner) {
                mix(&mut sig, ctb as u64);
                mix(&mut sig, (ctb >> 64) as u64);
                mix(&mut sig, ccb as u64);
                mix(&mut sig, (ccb >> 64) as u64);
            } else {
                return None;
            }
        }

        if let Some(home_cont) = self.home_continent(pid) {
            mix(&mut sig, 0x686f_6d65);
            mix(&mut sig, home_cont as u64);
        }
        let cities_stamp = {
            let mut cs = self.cities.location_stamp();
            mix(&mut cs, self.cities.len() as u64);
            cs
        };
        let board_key = ProducibleBoardKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            slot_ptr: Arc::as_ptr(self.map.tiles.slot_arc()) as usize,
            pid,
            planning_role: self.planning_role,
            topology: self.map.topology,
            has_sphere: self.map.sphere().is_some(),
        };
        Some((board_key, tiles_state_id, cities_stamp, sig, city.pos))
    }

    /// Complete fingerprint of every tile and local city-center bit that
    /// `producible_items_with_tables` can read for `(pid, cid)` on a redacted
    /// decision view (`PlanningRole::Seat`, where `host_unavailable_wonders`
    /// already carries all built world wonders). Returns `None` on non-dense /
    /// spherical maps or when Buttress is unlocked in a floodplain city without
    /// a Dam (whose river check can walk past ring 4).
    fn producible_local_tile_sig(&self, pid: usize, cid: u32) -> Option<u64> {
        if self.planning_role != PlanningRole::Seat
            || self.map.sphere().is_some()
            || !matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            || !self.map.tiles.is_complete_dense()
        {
            return None;
        }
        let width = self.map.width;
        let height = self.map.height;
        let slot_slice = self.map.tiles.slot_slice();
        if width <= 8 || height <= 0 || slot_slice.len() != (width * height) as usize {
            return None;
        }
        let city = self.cities.get(&cid)?;
        let center = city.pos;
        let col_center = center.0 + (center.1 >> 1);
        if !(0..width).contains(&col_center) || !(0..height).contains(&center.1) {
            return None;
        }
        let wraps = self.map.topology == crate::world::Topology::Cylinder;
        let tiles = self.map.tiles.values().as_slice();
        let names = ProductionNames::get();
        let cur_turn = self.turn;
        let check_buttress_dam = !city.districts.contains_key(names.dam)
            && self.has_tech_with_bits(pid, self.player_tech_civic_bits(pid), names.buttress);

        #[inline(always)]
        fn mix(h: &mut u64, v: u64) {
            *h ^= v;
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }

        #[inline(always)]
        fn mix_tile(
            h: &mut u64,
            t: &crate::world::Tile,
            city_here: Option<u32>,
            tile_owner_player: Option<usize>,
            city_here_owner: Option<usize>,
            cur_turn: u32,
        ) {
            let bits = u64::from(t.river_edges[0])
                | (u64::from(t.river_edges[1]) << 1)
                | (u64::from(t.river_edges[2]) << 2)
                | (u64::from(t.river_edges[3]) << 3)
                | (u64::from(t.river_edges[4]) << 4)
                | (u64::from(t.river_edges[5]) << 5)
                | (u64::from(t.riverside) << 6)
                | (u64::from(t.hills) << 7)
                | (u64::from(t.pillaged) << 8)
                | (u64::from(t.flooded) << 9)
                | (u64::from(t.submerged) << 10)
                | (u64::from(t.fallout_until > cur_turn) << 11)
                | (u64::from(t.coastal_lowland) << 12)
                | (u64::from(t.continent.map_or(255, |c| (c & 255) as u8)) << 20)
                | (u64::from(t.terrain.id()) << 28);
            mix(h, bits);
            mix(
                h,
                (u64::from(t.feature.map_or(u32::MAX, Name::id)) << 32)
                    | u64::from(t.resource.map_or(u32::MAX, Name::id)),
            );
            mix(
                h,
                (u64::from(t.improvement.map_or(u32::MAX, Name::id)) << 32)
                    | u64::from(t.district.map_or(u32::MAX, Name::id)),
            );
            mix(
                h,
                (u64::from(t.wonder.map_or(u32::MAX, Name::id)) << 32)
                    | u64::from(
                        t.district_foundation
                            .as_ref()
                            .map_or(u32::MAX, |f| f.district.id()),
                    ),
            );
            mix(
                h,
                (u64::from(t.owner_city.unwrap_or(u32::MAX)) << 32)
                    | u64::from(city_here.unwrap_or(u32::MAX)),
            );
            mix(
                h,
                ((tile_owner_player.unwrap_or(usize::MAX) as u64) << 32)
                    | (city_here_owner.unwrap_or(usize::MAX) as u32 as u64),
            );
        }

        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut last_owner_cid = cid;
        let mut last_owner_pid = Some(city.owner);
        let mut owner_of_fast = |c: u32| -> Option<usize> {
            if c == last_owner_cid {
                last_owner_pid
            } else {
                let o = self.cities.owner_of(c);
                last_owner_cid = c;
                last_owner_pid = o;
                o
            }
        };
        let radius = 4i32;
        let dr_min = (-radius).max(-center.1);
        let dr_max = radius.min(height - 1 - center.1);
        for dr in dr_min..=dr_max {
            let r = center.1 + dr;
            let row_base = (r * width) as usize;
            let col_base = center.0 + (r >> 1);
            let dq_min = (-radius).max(-radius - dr);
            let dq_max = radius.min(radius - dr);
            for dq in dq_min..=dq_max {
                let mut col = col_base + dq;
                if col < 0 {
                    if wraps {
                        col += width;
                    } else {
                        continue;
                    }
                } else if col >= width {
                    if wraps {
                        col -= width;
                    } else {
                        continue;
                    }
                }
                let idx = slot_slice[row_base + col as usize] as usize;
                let t = &tiles[idx];
                if check_buttress_dam
                    && t.owner_city == Some(cid)
                    && t.feature.is_some_and(|f| {
                        f == names.floodplains
                            || f == names.grassland_floodplains
                            || f == names.plains_floodplains
                    })
                {
                    return None;
                }
                let city_here = self.city_by_pos.get_index(idx);
                let tile_owner_player = t.owner_city.and_then(&mut owner_of_fast);
                let city_here_owner = city_here.and_then(&mut owner_of_fast);
                mix_tile(
                    &mut h,
                    t,
                    city_here,
                    tile_owner_player,
                    city_here_owner,
                    cur_turn,
                );
            }
        }
        // Any ring-5+ owned tiles (only inspected by `coastal_lowland_tiles`).
        for &p in &city.owned_tiles {
            if self.wdist_capped(center, p, 4) > 4 {
                if let Some(idx) = self.map.tiles.index_of(p) {
                    let t = &tiles[idx];
                    let city_here = self.city_by_pos.get_index(idx);
                    let tile_owner_player = t.owner_city.and_then(&mut owner_of_fast);
                    let city_here_owner = city_here.and_then(&mut owner_of_fast);
                    mix_tile(
                        &mut h,
                        t,
                        city_here,
                        tile_owner_player,
                        city_here_owner,
                        cur_turn,
                    );
                }
            }
        }
        // Fold `max_per_empire` district foundations in other cities of `city.owner`
        // unless both `government_plaza` and `diplomatic_quarter` are already built.
        let mut has_gov_plaza = false;
        let mut has_dip_quarter = false;
        self.cities.with_ids_for_owner(city.owner, |cids| {
            for &other_cid in cids {
                let c = &self.cities[&other_cid];
                if c.districts.contains_key(names.government_plaza) {
                    has_gov_plaza = true;
                }
                if c.districts.contains_key(names.diplomatic_quarter) {
                    has_dip_quarter = true;
                }
            }
            if !(has_gov_plaza && has_dip_quarter) {
                for &other_cid in cids {
                    if other_cid == cid {
                        continue;
                    }
                    let c = &self.cities[&other_cid];
                    for &p in &c.owned_tiles {
                        if let Some(idx) = self.map.tiles.index_of(p) {
                            if let Some(f) = tiles[idx].district_foundation.as_ref() {
                                mix(
                                    &mut h,
                                    (u64::from(other_cid) << 32) | u64::from(f.district.id()),
                                );
                            }
                        }
                    }
                }
            }
        });
        Some(h)
    }

    fn producible_fast_key(
        &self,
        pid: usize,
        cid: u32,
    ) -> Option<(ProducibleFastKey, Arc<Vec<u16>>)> {
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0
            || !self.blocked_production.is_empty()
            || !self.blocked_districts.is_empty()
            || !self.blocked_wonders.is_empty()
            || !self.host_buildable.is_empty()
            || !self.host_unit_resource_prices.is_empty()
            || !self.host_wonder_sites.is_empty()
            || !self.host_district_sites.is_empty()
            || !self.host_district_plots.is_empty()
            || !self.host_district_capacity.is_empty()
            || !self.host_observed.is_empty()
            || !self.host_competitions.is_empty()
            || self.ai_space_tech_floor.is_some()
            || !self.game_modes.is_empty()
            || !self.active_congress_effects.is_empty()
            || self.competition.is_some()
            || !self.observed_city_max_wall_hp.is_empty()
            || !self.observed_leader_types.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            return None;
        }
        let city = self.cities.get(&cid)?;
        if !city.strategic_resource_commitments.is_empty() {
            return None;
        }
        let player = self.players.get(pid)?;
        if !player.attached_modifiers.is_empty()
            || (city.owner != pid
                && self
                    .players
                    .get(city.owner)
                    .is_some_and(|co| !co.attached_modifiers.is_empty()))
        {
            return None;
        }
        let tables = ProductionRuleTables::get(&self.rules);
        let war_mask = self.war_mask_cached(pid)?;
        let cities_owners_arc = self.cities.dense_owners()?;
        let mut enemy_district_mask = 0u64;
        if war_mask != 0 && !city.districts.is_empty() {
            if city.districts.len() > 64 {
                return None;
            }
            let mut bit_i = 0usize;
            for (_, positions) in &city.districts.0 {
                for &pos in positions {
                    let occupied = self.unit_ids_at(pos).iter().any(|uid| {
                        let owner = self.units[uid].owner;
                        owner != pid && owner < 64 && ((war_mask >> owner) & 1) != 0
                    });
                    if occupied {
                        enemy_district_mask |= 1u64 << bit_i;
                    }
                    bit_i += 1;
                }
            }
        }
        let spy_existing = if player.is_major() && self.spy_capacity(pid) > 0 {
            self.spy_agents(pid)
        } else {
            0
        };
        let unavailable_wonders_sig = if self.host_unavailable_wonders.is_empty() {
            0
        } else {
            const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
            let mut h = self.host_unavailable_wonders.len() as u64;
            for &w in self.host_unavailable_wonders.iter() {
                h = (h ^ u64::from(w.id())).wrapping_mul(MUL);
            }
            (h ^ (h >> 29)) | 1
        };
        // A calibrated rival chair is offered no Statue of Liberty plot.
        let unavailable_wonders_sig =
            if self.wonder_left_to_others(pid, crate::name!("statue_of_liberty")) {
                (unavailable_wonders_sig ^ 0x5354_4154_5545_0000) | 1
            } else {
                unavailable_wonders_sig
            };
        let key = ProducibleFastKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            slot_ptr: Arc::as_ptr(self.map.tiles.slot_arc()) as usize,
            pid,
            cid,
            planning_role: self.planning_role,
            topology: self.map.topology,
            has_sphere: self.map.sphere().is_some(),
            victory_science: self.victory_conditions.science,
            game_speed: self.game_speed as u8,
            turn: self.turn,
            tiles_state_id,
            cities_owners_ptr: Arc::as_ptr(&cities_owners_arc) as usize,
            owner_policies_sig: hash_prod_policies(&player.policies, tables),
            war_mask,
            enemy_district_mask,
            spy_existing,
            unavailable_wonders_sig,
        };
        Some((key, cities_owners_arc))
    }

    fn producible_fast_lookup(&self, key: ProducibleFastKey) -> Option<Vec<Item>> {
        let players_slice = self.players.0.as_slice();
        PRODUCIBLE_FAST_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let pos = cache.iter().position(|e| {
                e.key == key
                    && e.rules_weak.strong_count() > 0
                    && e.cities_owners_weak.strong_count() > 0
                    && e.players.len() == players_slice.len()
                    && e.players.iter().zip(players_slice.iter()).all(
                        |((wk, ptr, ep), (arc, cur_ep))| {
                            Arc::as_ptr(arc) as usize == *ptr
                                && *cur_ep == *ep
                                && wk.strong_count() > 0
                        },
                    )
            })?;
            if pos != 0 {
                cache[..=pos].rotate_right(1);
            }
            Some(cache[0].items.to_vec())
        })
    }

    fn producible_fast_store(
        &self,
        key: ProducibleFastKey,
        cities_owners_arc: &Arc<Vec<u16>>,
        items: std::sync::Arc<[Item]>,
    ) {
        let players: Vec<(std::sync::Weak<crate::game::Player>, usize, u64)> = self
            .players
            .0
            .iter()
            .map(|(arc, ep)| (Arc::downgrade(arc), Arc::as_ptr(arc) as usize, *ep))
            .collect();
        let entry = ProducibleFastEntry {
            key,
            rules_weak: Arc::downgrade(&self.rules),
            cities_owners_weak: Arc::downgrade(cities_owners_arc),
            players,
            items,
        };
        PRODUCIBLE_FAST_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some(pos) = cache.iter().position(|e| {
                e.key == key
                    || e.rules_weak.strong_count() == 0
                    || e.cities_owners_weak.strong_count() == 0
            }) {
                cache[pos] = entry;
                if pos != 0 {
                    cache[..=pos].rotate_right(1);
                }
            } else {
                if cache.len() >= PRODUCIBLE_FAST_CAP {
                    cache.pop();
                }
                cache.insert(0, entry);
            }
        });
    }

    fn collect_built_wonders_into(&self, mask: &mut u64, out: &mut Vec<Name>) {
        for city in self.cities.values() {
            for &w in city.wonders.keys() {
                *mask |= 1u64 << (w.id() & 63);
                out.push(w);
            }
        }
        let state_id = self.map.tiles.state_id();
        let tiles = self.map.tiles.values().as_slice();
        if state_id == 0 {
            for tile in tiles {
                if let Some(w) = tile.wonder {
                    *mask |= 1u64 << (w.id() & 63);
                    out.push(w);
                }
            }
            return;
        }
        let slot_arc = self.map.tiles.slot_arc();
        let slot_ptr = Arc::as_ptr(slot_arc) as usize;
        let tiles_len = tiles.len();
        TILE_WONDERS_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some(pos) = cache.iter().position(|s| {
                s.state_id == state_id
                    && s.slot_ptr == slot_ptr
                    && s.tiles_len == tiles_len
                    && s.slot_weak.strong_count() > 0
            }) {
                if pos != 0 {
                    cache[..=pos].rotate_right(1);
                }
                for &(_, w) in &cache[0].wonders {
                    *mask |= 1u64 << (w.id() & 63);
                    out.push(w);
                }
                return;
            }
            let mut best_delta: Option<(usize, usize)> = None;
            for (i, s) in cache.iter().enumerate() {
                if s.slot_ptr != slot_ptr
                    || s.tiles_len != tiles_len
                    || s.slot_weak.strong_count() == 0
                {
                    continue;
                }
                if let Some(ws) = self.map.tiles.single_writes_since_state(s.state_id) {
                    if ws.len() <= 256 && best_delta.is_none_or(|(_, blen)| ws.len() < blen) {
                        best_delta = Some((i, ws.len()));
                    }
                }
            }
            if let Some((pos, _)) = best_delta {
                let prev_state_id = cache[pos].state_id;
                if let Some(written) = self.map.tiles.single_writes_since_state(prev_state_id) {
                    let mut all_indexed = true;
                    for &(_, _, pos_opt) in written {
                        if pos_opt.and_then(|wp| self.map.tiles.index_of(wp)).is_none() {
                            all_indexed = false;
                            break;
                        }
                    }
                    if all_indexed {
                        let mut updated = cache[pos].wonders.clone();
                        for &(_, _, pos_opt) in written {
                            let wi = self
                                .map
                                .tiles
                                .index_of(pos_opt.expect("checked"))
                                .expect("checked");
                            let cur_w = tiles[wi].wonder;
                            if let Some(existing) = updated.iter().position(|&(idx, _)| idx == wi) {
                                if let Some(w) = cur_w {
                                    updated[existing].1 = w;
                                } else {
                                    updated.swap_remove(existing);
                                }
                            } else if let Some(w) = cur_w {
                                updated.push((wi, w));
                            }
                        }
                        for &(_, w) in &updated {
                            *mask |= 1u64 << (w.id() & 63);
                            out.push(w);
                        }
                        let slot = TileWondersSlot {
                            slot_ptr,
                            slot_weak: Arc::downgrade(slot_arc),
                            tiles_len,
                            state_id,
                            wonders: updated,
                        };
                        if let Some(dead) =
                            cache.iter().position(|s| s.slot_weak.strong_count() == 0)
                        {
                            cache[dead] = slot;
                            if dead != 0 {
                                cache[..=dead].rotate_right(1);
                            }
                        } else {
                            if cache.len() >= TILE_WONDERS_CAP {
                                cache.pop();
                            }
                            cache.insert(0, slot);
                        }
                        return;
                    }
                }
            }
            let mut wonders = Vec::new();
            for (wi, tile) in tiles.iter().enumerate() {
                if let Some(w) = tile.wonder {
                    wonders.push((wi, w));
                    *mask |= 1u64 << (w.id() & 63);
                    out.push(w);
                }
            }
            let slot = TileWondersSlot {
                slot_ptr,
                slot_weak: Arc::downgrade(slot_arc),
                tiles_len,
                state_id,
                wonders,
            };
            if let Some(dead) = cache.iter().position(|s| s.slot_weak.strong_count() == 0) {
                cache[dead] = slot;
                if dead != 0 {
                    cache[..=dead].rotate_right(1);
                }
            } else {
                if cache.len() >= TILE_WONDERS_CAP {
                    cache.pop();
                }
                cache.insert(0, slot);
            }
        });
    }

    pub fn producible_items(&self, pid: usize, cid: u32) -> Vec<Item> {
        if let Some(items) = self
            .query_memo
            .producible
            .borrow()
            .get(&(pid, cid))
            .cloned()
        {
            return items;
        }
        let is_arena = self.is_arena();
        if is_arena && self.tactics.production == 0 {
            self.query_memo
                .producible
                .borrow_mut()
                .insert((pid, cid), Vec::new());
            return Vec::new();
        }
        let fast_key = if !is_arena {
            self.producible_fast_key(pid, cid)
        } else {
            None
        };
        if let Some((fkey, _)) = fast_key.as_ref() {
            if let Some(cached) = self.producible_fast_lookup(*fkey) {
                if producible_cache_audit() {
                    let fresh = with_production_rule_tables(&self.rules, |tables| {
                        self.producible_items_with_tables(pid, cid, is_arena, tables)
                    });
                    assert_eq!(
                        fresh, cached,
                        "producible_items fast TLS cache mismatch for pid={pid} cid={cid} turn={}",
                        self.turn
                    );
                }
                self.query_memo
                    .producible
                    .borrow_mut()
                    .insert((pid, cid), cached.clone());
                return cached;
            }
        }
        let cache_keys = if !is_arena {
            self.producible_board_cache_keys(pid, cid)
        } else {
            None
        };
        let mut computed_local_sig: Option<Option<u64>> = None;
        if let Some((board_key, cur_state_id, cur_cities_stamp, entry_sig, _city_pos)) = cache_keys
        {
            let hit = PRODUCIBLE_ITEMS_BOARD_CACHE.with(|cell| {
                let mut slots = cell.borrow_mut();
                let pos = slots.iter().position(|slot| {
                    slot.as_ref()
                        .is_some_and(|s| s.key == board_key && s.rules_weak.strong_count() > 0)
                })?;
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                let slot = slots[0].as_mut().unwrap();
                let entry = slot.entries.get_mut(&cid)?;
                if entry.entry_sig != entry_sig {
                    return None;
                }
                if entry.verified_state_id == cur_state_id
                    && entry.verified_cities_stamp == cur_cities_stamp
                {
                    return Some(std::sync::Arc::clone(&entry.items));
                }
                if entry.verified_cities_stamp == cur_cities_stamp {
                    if let Some(written) = self
                        .map
                        .tiles
                        .single_writes_since_state(entry.verified_state_id)
                    {
                        if written.len() <= 64 {
                            let tiles = self.map.tiles.values().as_slice();
                            let r = i32::from(entry.inv_radius);
                            let cpos = entry.city_pos;
                            let tables = ProductionRuleTables::get(&self.rules);
                            // ★ A Dam is one per river, whoever owns the river:
                            // a Dam or its foundation placed or cleared anywhere
                            // on it opens or closes this city's Dam
                            // (`dam_has_available_river`). A written tile far
                            // away is read as it stands after the write, so a
                            // cleared foundation looked like nothing at all and
                            // the list kept no Dam (`CIVVIS_PRODUCIBLE_CACHE_AUDIT`,
                            // pangaea, turn 106). While the city can still take
                            // a Dam, a write on any tile a Dam can stand on is
                            // not far enough. Such a tile is known by its two
                            // river edges alone, which nothing built on it
                            // changes (`CIVVIS_PRODUCIBLE_CACHE_AUDIT`, 8-player
                            // Deity pangaea, turn 140).
                            let names = ProductionNames::get();
                            let watches_river_dams = self
                                .cities
                                .get(&cid)
                                .is_some_and(|city| !city.districts.contains_key(names.dam))
                                && self.has_tech_with_bits(
                                    pid,
                                    self.player_tech_civic_bits(pid),
                                    names.buttress,
                                );
                            let safe = written.iter().all(|&(_, _, pos_opt)| {
                                let Some(wp) = pos_opt else {
                                    return false;
                                };
                                if let Some(wi) = self.map.tiles.index_of(wp) {
                                    let t = &tiles[wi];
                                    if watches_river_dams
                                        && t.river_edges.iter().filter(|&&edge| edge).count() >= 2
                                    {
                                        return false;
                                    }
                                    if t.wonder.is_some()
                                        || t.district_foundation.as_ref().is_some_and(|f| {
                                            tables.is_empire_limited_district(f.district)
                                        })
                                    {
                                        return false;
                                    }
                                }
                                self.wdist_capped(cpos, wp, r) > r
                            });
                            if safe {
                                entry.verified_state_id = cur_state_id;
                                return Some(std::sync::Arc::clone(&entry.items));
                            }
                        }
                    }
                }
                if let Some(saved_local) = entry.local_sig {
                    let cur_local = self.producible_local_tile_sig(pid, cid);
                    computed_local_sig = Some(cur_local);
                    if cur_local == Some(saved_local) {
                        entry.verified_state_id = cur_state_id;
                        entry.verified_cities_stamp = cur_cities_stamp;
                        return Some(std::sync::Arc::clone(&entry.items));
                    }
                }
                None
            });
            if let Some(cached_arc) = hit {
                let cached = cached_arc.to_vec();
                if producible_cache_audit() {
                    let fresh = with_production_rule_tables(&self.rules, |tables| {
                        self.producible_items_with_tables(pid, cid, is_arena, tables)
                    });
                    assert_eq!(
                        fresh, cached,
                        "producible_items TLS cache mismatch for pid={pid} cid={cid} turn={}",
                        self.turn
                    );
                }
                if let Some((fkey, co_arc)) = fast_key.as_ref() {
                    self.producible_fast_store(*fkey, co_arc, cached_arc);
                }
                self.query_memo
                    .producible
                    .borrow_mut()
                    .insert((pid, cid), cached.clone());
                return cached;
            }
        }
        let items = with_production_rule_tables(&self.rules, |tables| {
            self.producible_items_with_tables(pid, cid, is_arena, tables)
        });
        let arc_items_for_fast = if cache_keys.is_some() || fast_key.is_some() {
            Some(std::sync::Arc::<[Item]>::from(items.as_slice()))
        } else {
            None
        };
        if let (Some((fkey, co_arc)), Some(arc_items)) =
            (fast_key.as_ref(), arc_items_for_fast.as_ref())
        {
            self.producible_fast_store(*fkey, co_arc, std::sync::Arc::clone(arc_items));
        }
        if let Some((board_key, cur_state_id, cur_cities_stamp, entry_sig, city_pos)) = cache_keys {
            let inv_radius = self.cities.get(&cid).map_or(4u8, |city| {
                city.owned_tiles
                    .iter()
                    .map(|&p| self.wdist(city_pos, p))
                    .max()
                    .unwrap_or(0)
                    .max(3)
                    .saturating_add(1)
                    .min(255) as u8
            });
            let local_sig =
                computed_local_sig.unwrap_or_else(|| self.producible_local_tile_sig(pid, cid));
            let arc_items: std::sync::Arc<[Item]> =
                arc_items_for_fast.unwrap_or_else(|| std::sync::Arc::from(items.as_slice()));
            let new_entry = CachedProducibleEntry {
                entry_sig,
                city_pos,
                inv_radius,
                local_sig,
                verified_state_id: cur_state_id,
                verified_cities_stamp: cur_cities_stamp,
                items: arc_items,
            };
            PRODUCIBLE_ITEMS_BOARD_CACHE.with(|cell| {
                let mut slots = cell.borrow_mut();
                if let Some(pos) = slots.iter().position(|slot| {
                    slot.as_ref()
                        .is_some_and(|s| s.key == board_key && s.rules_weak.strong_count() > 0)
                }) {
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                    let slot = slots[0].as_mut().unwrap();
                    slot.entries.insert(cid, new_entry);
                } else {
                    slots.rotate_right(1);
                    let mut entries = crate::fast_map::FastMap::default();
                    entries.insert(cid, new_entry);
                    slots[0] = Some(ProducibleBoardSlot {
                        key: board_key,
                        rules_weak: Arc::downgrade(&self.rules),
                        entries,
                    });
                }
            });
        }
        items
    }

    fn producible_items_with_tables(
        &self,
        pid: usize,
        cid: u32,
        is_arena: bool,
        tables: Option<&ProductionRuleTables>,
    ) -> Vec<Item> {
        // Every unit, building, district and wonder in the ruleset is offered
        // to the same city in turn, and each offer re-asks that city the same
        // things.
        let _memo = self.city_yields_query_memo();
        let mut items = Vec::new();
        let city = &self.cities[&cid];
        let player = &self.players[pid];
        let blocked = (!self.blocked_production.is_empty())
            .then(|| self.blocked_production.get(&cid).filter(|s| !s.is_empty()))
            .flatten();
        let host_menu = (!self.host_buildable.is_empty())
            .then(|| self.host_buildable.get(&cid))
            .flatten();
        let has_host_gate = blocked.is_some() || host_menu.is_some();
        let host_allows = |item: &Item| -> bool {
            if let Some(blocked_items) = blocked {
                if blocked_items.contains(Self::production_block_key(item).as_str()) {
                    return false;
                }
            }
            if Self::host_menu_gates(item) {
                if let Some(menu) = host_menu {
                    let key = Self::production_key(item);
                    if !menu.contains_key(key.to_block_string().as_str())
                        && !city
                            .queue
                            .iter()
                            .any(|queued| Self::production_key(queued) == key)
                    {
                        return false;
                    }
                }
            }
            true
        };
        let names = ProductionNames::get();
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        let player_civ = player.civ.as_str();
        let minor_or_barb = !player.is_major();
        let uses_civ6_cache: std::cell::Cell<Option<bool>> = std::cell::Cell::new(None);
        let uses_civ6_flag = || -> bool {
            if let Some(v) = uses_civ6_cache.get() {
                v
            } else {
                let v = self.uses_civ6_content(pid);
                uses_civ6_cache.set(Some(v));
                v
            }
        };
        let mut owns_civ_unique = |civ: &str| -> bool { civ == player_civ && uses_civ6_flag() };
        let mut coastal_cache: Option<bool> = None;
        let mut is_coastal =
            || -> bool { *coastal_cache.get_or_insert_with(|| self.city_is_coastal(city)) };

        let civ_idx_opt = if minor_or_barb {
            None
        } else {
            self.player_civ_and_pantheon_idx(pid)
                .and_then(|(civ_idx, _)| civ_idx)
        };
        let player_civ_name = if minor_or_barb {
            crate::name!("")
        } else {
            tables
                .and_then(|t| civ_idx_opt.and_then(|idx| t.civ_names.get(idx).copied()))
                .unwrap_or_else(|| Name::new(player_civ))
        };
        let (fast_bits, tbits_ok, cbits_ok, tbits_raw) = match (tables, tech_civic_bits) {
            (Some(t), Some((tb, cb))) if t.all_fit_bits => (
                true,
                tb | (1u128 << 127),
                cb | (1u128 << 127),
                tb & !(1u128 << 127),
            ),
            _ => (false, 0, 0, 0),
        };
        let district_family_fast = |d: Name| -> Name {
            tables
                .and_then(|t| t.district_family_of(d))
                .unwrap_or_else(|| self.district_family(d))
        };
        let mut scratch = PROD_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        scratch.built_families.clear();
        scratch.all_city_district_families.clear();
        scratch.active_district_families.clear();
        scratch.project_active_districts.clear();
        scratch.replaced_buildings.clear();
        scratch.replaced_districts.clear();
        scratch.unit_repl_pairs.clear();
        scratch.built_wonders.clear();

        // Precompute city buildings, district families, and city/player
        // invariants once so both the unit catalogue and the building/district
        // catalogues avoid repeating per-item `city.buildings`/`city.districts`
        // scans and `uses_civ6_content` checks.
        let mut city_buildings_mask = 0u64;
        let mut built_families_mask = 0u64;
        for &built in &city.buildings {
            city_buildings_mask |= 1u64 << (built.id() & 63);
            built_families_mask |= 1u64 << (built.id() & 63);
            scratch.built_families.push(built);
            let replaces = match tables {
                Some(t) => t
                    .building_replaces
                    .get(built.id() as usize)
                    .copied()
                    .flatten(),
                None => self
                    .rules
                    .buildings
                    .get_interned(built)
                    .and_then(|s| s.replaces),
            };
            if let Some(replaces) = replaces {
                built_families_mask |= 1u64 << (replaces.id() & 63);
                scratch.built_families.push(replaces);
            }
        }
        let mut all_districts_mask = 0u64;
        let mut built_specialty_count = 0usize;
        let mut has_ikanda = false;
        for &(built, ref positions) in &city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            if built == names.ikanda {
                has_ikanda = true;
            }
            let fam = district_family_fast(built);
            all_districts_mask |= 1u64 << (fam.id() & 63);
            scratch.all_city_district_families.push(fam);
            let is_spec = match tables {
                Some(t) => t
                    .district_specialty
                    .get(built.id() as usize)
                    .copied()
                    .unwrap_or_else(|| self.rules.districts[built].specialty),
                None => self.rules.districts[built].specialty,
            };
            if is_spec {
                built_specialty_count += positions.len();
            }
        }
        let mut no_settling_cache: Option<bool> = None;
        let mut check_no_settling = || -> bool {
            *no_settling_cache.get_or_insert_with(|| {
                (!player.policies.is_empty()
                    || !player.attached_modifiers.is_empty()
                    || self.query_memo.policy_reads_on.get())
                    && self.policy_effect(pid, names.no_settling) > 0.0
            })
        };

        // Every formation needs one of these, even a paused order with
        // resources already committed. Such an order can still qualify
        // when a fresh single unit would fail its own check.
        let formations_land_infra = !player.is_minor
            && (((built_families_mask & (1u64 << (names.military_academy.id() & 63))) != 0
                && scratch.built_families.contains(&names.military_academy))
                || (has_ikanda
                    && city.districts.0.iter().any(|(district, positions)| {
                        *district == names.ikanda
                            && positions
                                .iter()
                                .any(|&position| self.district_is_active(city, district, position))
                    })));
        let formations_sea_infra = !player.is_minor
            && (built_families_mask & (1u64 << (names.seaport.id() & 63))) != 0
            && scratch.built_families.contains(&names.seaport);
        let (land_corps_ok, land_army_ok, sea_fleet_ok, sea_armada_ok) =
            if formations_land_infra || formations_sea_infra {
                let has_corps_std = self.tree_effect(pid, names.corps_fleets) > 0.0;
                let has_armies_std = self.tree_effect(pid, names.armies_armadas) > 0.0;
                let land_corps = formations_land_infra
                    && (has_corps_std
                        || (self.civ_effect(pid, names.land_corps_civic_mercenaries) > 0.0
                            && self.has_civic_with_bits(pid, tech_civic_bits, names.mercenaries)));
                let land_army = formations_land_infra
                    && (has_armies_std
                        || (self.civ_effect(pid, names.land_army_civic_nationalism) > 0.0
                            && self.has_civic_with_bits(pid, tech_civic_bits, names.nationalism)));
                let sea_mercantilism = formations_sea_infra
                    && self.civ_effect(pid, names.naval_formation_civic_mercantilism) > 0.0
                    && self.has_civic_with_bits(pid, tech_civic_bits, names.mercantilism);
                let sea_fleet = formations_sea_infra && (has_corps_std || sea_mercantilism);
                let sea_armada = formations_sea_infra && (has_armies_std || sea_mercantilism);
                (land_corps, land_army, sea_fleet, sea_armada)
            } else {
                (false, false, false, false)
            };
        let formations_land = land_corps_ok || land_army_ok;
        let formations_sea = sea_fleet_ok || sea_armada_ok;
        let has_commitments = !city.strategic_resource_commitments.is_empty();
        let city_owned = city.owner == pid;
        // Precompute this player's 0..2 unique unit replacements once for the
        // entire unit catalogue instead of invoking `player_unit_replacement`
        // twice per unlocked unit.
        if !minor_or_barb && (!is_arena || self.tactics.unique_units) {
            let withheld = self.withheld_leader_unit(pid);
            let kept = withheld.map(|(base, _)| base);
            if let Some((base, unique)) = withheld {
                scratch.unit_repl_pairs.push((unique, base));
            }
            if let Some(t) = tables {
                if uses_civ6_flag() {
                    if let Some(pairs) = civ_idx_opt.and_then(|idx| t.civ_unit_repls.get(idx)) {
                        for &(base, cand) in pairs.iter() {
                            if kept == Some(base) {
                                continue;
                            }
                            scratch.unit_repl_pairs.push((base, cand));
                        }
                    } else {
                        let mut last_base: Option<Name> = None;
                        for &(base, cand, civ) in t.unit_repl_entries.iter() {
                            if civ != player_civ_name || kept == Some(base) {
                                continue;
                            }
                            if last_base != Some(base) {
                                scratch.unit_repl_pairs.push((base, cand));
                                last_base = Some(base);
                            }
                        }
                    }
                }
            } else {
                for (&base, candidates) in &self.rules.unit_replacements {
                    if kept == Some(base) {
                        continue;
                    }
                    if let Some(&cand) = candidates.iter().find(|&&cand| {
                        self.rules.units[cand]
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique)
                    }) {
                        if cand != base {
                            scratch.unit_repl_pairs.push((base, cand));
                        }
                    }
                }
            }
        }
        let built_families = scratch.built_families.as_slice();
        let all_city_district_families = scratch.all_city_district_families.as_slice();
        let unit_repl_pairs = scratch.unit_repl_pairs.as_slice();
        let resolve_unit_replacement = |u: Name| -> Name {
            for &(from, to) in unit_repl_pairs {
                if from == u {
                    return to;
                }
            }
            u
        };
        if city_owned || has_commitments {
            if let Some(t) = tables {
                let has_strategic = !player.strategic_resources.is_empty();
                let mut stockpile_cache = [f64::NAN; 16];
                let affords =
                    |unit: Name, resource: Name| self.city_affords_unit(cid, unit, resource);
                let mut stockpile_fast = |resource: Name| -> f64 {
                    if !has_strategic {
                        return 0.0;
                    }
                    if let Some(slot) = t
                        .resource_slot
                        .get(resource.id() as usize)
                        .copied()
                        .filter(|&s| (s as usize) < stockpile_cache.len())
                    {
                        let cached = stockpile_cache[slot as usize];
                        if !cached.is_nan() {
                            return cached;
                        }
                        let v = self.strategic_stockpile(pid, resource);
                        stockpile_cache[slot as usize] = v;
                        v
                    } else {
                        self.strategic_stockpile(pid, resource)
                    }
                };
                let mut process_unit_meta = |meta: &UnitFastMeta| {
                    let unlocked = if fast_bits {
                        (((tbits_ok >> meta.tech_bit) & (cbits_ok >> meta.civic_bit)) & 1) != 0
                    } else {
                        bit_unlocked(tech_civic_bits, meta.tech_bit, meta.civic_bit).unwrap_or_else(
                            || {
                                let spec = &self.rules.units[meta.name];
                                self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                )
                            },
                        )
                    };
                    if !unlocked {
                        return;
                    }
                    let name = meta.name;
                    let flags = meta.flags;
                    let unit_item = Item::Unit { unit: name };
                    let unit_ok = city_owned
                        && (flags & (U_RELIGIOUS | U_ROCK_OR_NAT)) == 0
                        && !(if fast_bits {
                            ((tbits_raw >> meta.obsolete_tech_bit) & 1) != 0
                        } else {
                            bit_has_tech(tech_civic_bits, meta.obsolete_tech_bit).unwrap_or_else(
                                || {
                                    self.rules.units[name].obsolete_tech.is_some_and(|tech| {
                                        self.has_tech_with_bits(pid, tech_civic_bits, tech)
                                    })
                                },
                            )
                        })
                        && meta
                            .unique_to
                            .is_none_or(|civ| civ == player_civ_name && uses_civ6_flag())
                        && !(name == names.settler
                            && (player.is_minor || city.pop < 2 || check_no_settling()))
                        && (!is_arena || self.arena_allows_production(&unit_item))
                        && (!has_host_gate || host_allows(&unit_item))
                        && !((flags & U_SEA) != 0 && !is_coastal())
                        && !meta.requires_building.is_some_and(|b| {
                            (built_families_mask & (1u64 << (b.id() & 63))) == 0
                                || !built_families.contains(&b)
                        })
                        && !meta.requires_district_fam.is_some_and(|fam| {
                            fam != names.city_center
                                && ((all_districts_mask & (1u64 << (fam.id() & 63))) == 0
                                    || !all_city_district_families.contains(&fam))
                        })
                        && (minor_or_barb || resolve_unit_replacement(name) == name)
                        && !meta.upgrade_to.is_some_and(|base| {
                            let target = if minor_or_barb || !meta.upgrade_to_has_repl {
                                base
                            } else {
                                resolve_unit_replacement(base)
                            };
                            if target == base {
                                meta.upgrade_to_buildable
                                    && (if fast_bits {
                                        (((tbits_ok >> meta.upgrade_to_tech_bit)
                                            & (cbits_ok >> meta.upgrade_to_civic_bit))
                                            & 1)
                                            != 0
                                    } else {
                                        bit_unlocked(
                                            tech_civic_bits,
                                            meta.upgrade_to_tech_bit,
                                            meta.upgrade_to_civic_bit,
                                        )
                                        .unwrap_or_else(
                                            || {
                                                self.rules.units.get_interned(base).is_some_and(
                                                    |ts| {
                                                        self.unlocked_with_bits(
                                                            pid,
                                                            tech_civic_bits,
                                                            &ts.tech,
                                                            &ts.civic,
                                                        )
                                                    },
                                                )
                                            },
                                        )
                                    })
                                    && meta
                                        .upgrade_to_req_res
                                        .is_none_or(|resource| affords(base, resource))
                            } else if let Some(tmeta) = t.unit_meta(target) {
                                (tmeta.flags & U_BUILDABLE) != 0
                                    && (if fast_bits {
                                        (((tbits_ok >> tmeta.tech_bit)
                                            & (cbits_ok >> tmeta.civic_bit))
                                            & 1)
                                            != 0
                                    } else {
                                        bit_unlocked(
                                            tech_civic_bits,
                                            tmeta.tech_bit,
                                            tmeta.civic_bit,
                                        )
                                        .unwrap_or_else(
                                            || {
                                                self.rules.units.get_interned(target).is_some_and(
                                                    |ts| {
                                                        self.unlocked_with_bits(
                                                            pid,
                                                            tech_civic_bits,
                                                            &ts.tech,
                                                            &ts.civic,
                                                        )
                                                    },
                                                )
                                            },
                                        )
                                    })
                                    && tmeta
                                        .requires_resource
                                        .is_none_or(|resource| affords(target, resource))
                            } else {
                                self.rules
                                    .units
                                    .get_interned(target)
                                    .is_some_and(|target_spec| {
                                        target_spec.buildable
                                            && self.unlocked_with_bits(
                                                pid,
                                                tech_civic_bits,
                                                &target_spec.tech,
                                                &target_spec.civic,
                                            )
                                            && target_spec
                                                .requires_resource
                                                .is_none_or(|resource| affords(target, resource))
                                    })
                            }
                        })
                        && (name != names.spy
                            || {
                                let capacity = self.spy_capacity(pid).max(0) as usize;
                                if capacity == 0 {
                                    false
                                } else {
                                    let existing = self.spy_agents(pid);
                                    if existing >= capacity {
                                        false
                                    } else {
                                        let mut queued = 0usize;
                                        self.cities.with_ids_for_owner(pid, |cids| {
                                            for &other_cid in cids {
                                                if other_cid != cid
                                                    && self.cities[&other_cid].queue.iter().any(|q| {
                                                        matches!(q, Item::Unit { unit } if *unit == names.spy)
                                                    })
                                                {
                                                    queued += 1;
                                                }
                                            }
                                        });
                                        existing + queued < capacity
                                    }
                                }
                            })
                        && meta.requires_resource.is_none_or(|resource| {
                            let resource_cost = self.unit_resource_cost(cid, &unit_item);
                            resource_cost <= 0.0
                                || (has_commitments
                                    && self.unit_resource_is_committed(cid, &unit_item))
                                || stockpile_fast(resource) + f64::EPSILON >= resource_cost
                        });
                    if unit_ok {
                        items.push(unit_item);
                    }
                    if (flags & (U_CAN_FORMATIONS | U_MILITARY)) != (U_CAN_FORMATIONS | U_MILITARY)
                        || (flags & U_AIR) != 0
                    {
                        return;
                    }
                    let naval = (flags & U_SEA) != 0;
                    if !(if naval {
                        formations_sea
                    } else {
                        formations_land
                    }) {
                        return;
                    }
                    for formation in 1..=2 {
                        let tier_ok = match (naval, formation) {
                            (false, 1) => land_corps_ok,
                            (false, 2) => land_army_ok,
                            (true, 1) => sea_fleet_ok,
                            (true, 2) => sea_armada_ok,
                            _ => false,
                        };
                        if !tier_ok {
                            continue;
                        }
                        let formation_item = Item::Formation {
                            unit: name,
                            formation,
                        };
                        if (is_arena && !self.arena_allows_production(&formation_item))
                            || (has_host_gate && !host_allows(&formation_item))
                        {
                            continue;
                        }
                        let committed = has_commitments
                            && self.unit_resource_is_committed(cid, &formation_item);
                        if !unit_ok && !committed {
                            continue;
                        }
                        if let Some(resource) = meta.requires_resource {
                            if !committed {
                                let resource_cost = self.unit_resource_cost(cid, &formation_item);
                                if resource_cost > 0.0
                                    && stockpile_fast(resource) + f64::EPSILON < resource_cost
                                {
                                    continue;
                                }
                            }
                        }
                        items.push(formation_item);
                    }
                };
                let unit_indices: Option<&[u16]> = if has_commitments {
                    None
                } else if minor_or_barb {
                    Some(&t.generic_unit_indices)
                } else {
                    civ_idx_opt.and_then(|idx| t.civ_unit_indices.get(idx).map(|b| &**b))
                };
                if let Some(indices) = unit_indices {
                    for &idx in indices {
                        process_unit_meta(&t.buildable_unit_meta[idx as usize]);
                    }
                } else {
                    for meta in t.buildable_unit_meta.iter() {
                        process_unit_meta(meta);
                    }
                }
            } else {
                let mut eval_unit = |name: Name, spec: &crate::rules::UnitSpec| {
                    // Both plain units and committed formations require `spec.buildable`
                    // and being unlocked by `pid`; skip locked/non-buildable entries
                    // before `host_allows` or formation checks.
                    if !spec.buildable
                        || !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                    {
                        return;
                    }
                    let unit_item = Item::Unit { unit: name };
                    let unit_ok = city_owned
                        && spec.class != "religious"
                        && name != names.rock_band
                        && name != names.naturalist
                        && !spec
                            .unique_to
                            .as_deref()
                            .is_some_and(|civ| !owns_civ_unique(civ))
                        && !(name == names.settler
                            && (player.is_minor || city.pop < 2 || check_no_settling()))
                        && (!is_arena || self.arena_allows_production(&unit_item))
                        && (!has_host_gate || host_allows(&unit_item))
                        && !(spec.domain.as_deref() == Some("sea") && !is_coastal())
                        && !spec
                            .requires_building
                            .is_some_and(|b| !built_families.contains(&b))
                        && !spec.requires_district.is_some_and(|d| {
                            let fam = district_family_fast(d);
                            fam != names.city_center && !all_city_district_families.contains(&fam)
                        })
                        && (minor_or_barb || resolve_unit_replacement(name) == name)
                        && !spec.obsolete_tech.is_some_and(|tech| {
                            self.has_tech_with_bits(pid, tech_civic_bits, tech)
                        })
                        && !spec.upgrade_to.is_some_and(|base| {
                            let target = if minor_or_barb {
                                base
                            } else {
                                resolve_unit_replacement(base)
                            };
                            self.rules
                                .units
                                .get_interned(target)
                                .is_some_and(|target_spec| {
                                    target_spec.buildable
                                        && self.unlocked_with_bits(
                                            pid,
                                            tech_civic_bits,
                                            &target_spec.tech,
                                            &target_spec.civic,
                                        )
                                        && target_spec.requires_resource.is_none_or(|resource| {
                                            self.city_affords_unit(cid, target, resource)
                                        })
                                })
                        })
                        && (name != names.spy
                            || {
                                let capacity = self.spy_capacity(pid).max(0) as usize;
                                if capacity == 0 {
                                    false
                                } else {
                                    let existing = self.spy_agents(pid);
                                    if existing >= capacity {
                                        false
                                    } else {
                                        let mut queued = 0usize;
                                        self.cities.with_ids_for_owner(pid, |cids| {
                                            for &other_cid in cids {
                                                if other_cid != cid
                                                    && self.cities[&other_cid].queue.iter().any(|q| {
                                                        matches!(q, Item::Unit { unit } if *unit == names.spy)
                                                    })
                                                {
                                                    queued += 1;
                                                }
                                            }
                                        });
                                        existing + queued < capacity
                                    }
                                }
                            })
                        && spec.requires_resource.is_none_or(|resource| {
                            let resource_cost = self.unit_resource_cost(cid, &unit_item);
                            resource_cost <= 0.0
                                || (has_commitments
                                    && self.unit_resource_is_committed(cid, &unit_item))
                                || self.strategic_stockpile(pid, resource) + f64::EPSILON
                                    >= resource_cost
                        });
                    if unit_ok {
                        items.push(unit_item);
                    }
                    if !spec.can_formations
                        || spec.class != "military"
                        || spec.domain.as_deref() == Some("air")
                    {
                        return;
                    }
                    let naval = spec.domain.as_deref() == Some("sea");
                    if !(if naval {
                        formations_sea
                    } else {
                        formations_land
                    }) {
                        return;
                    }
                    for formation in 1..=2 {
                        let tier_ok = match (naval, formation) {
                            (false, 1) => land_corps_ok,
                            (false, 2) => land_army_ok,
                            (true, 1) => sea_fleet_ok,
                            (true, 2) => sea_armada_ok,
                            _ => false,
                        };
                        if !tier_ok {
                            continue;
                        }
                        let formation_item = Item::Formation {
                            unit: name,
                            formation,
                        };
                        if (is_arena && !self.arena_allows_production(&formation_item))
                            || (has_host_gate && !host_allows(&formation_item))
                        {
                            continue;
                        }
                        let committed = has_commitments
                            && self.unit_resource_is_committed(cid, &formation_item);
                        if !unit_ok && !committed {
                            continue;
                        }
                        if let Some(resource) = spec.requires_resource {
                            if !committed {
                                let resource_cost = self.unit_resource_cost(cid, &formation_item);
                                if resource_cost > 0.0
                                    && self.strategic_stockpile(pid, resource) + f64::EPSILON
                                        < resource_cost
                                {
                                    continue;
                                }
                            }
                        }
                        items.push(formation_item);
                    }
                };
                for (&name, spec) in &self.rules.units {
                    eval_unit(name, spec);
                }
            }
        }
        if is_arena {
            PROD_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
            self.query_memo
                .producible
                .borrow_mut()
                .insert((pid, cid), items.clone());
            return items;
        }

        // Precompute city/player invariants once for the building catalogue.
        let player_society = player.secret_society.as_deref();
        let mut active_districts_mask = 0u64;
        let mut project_active_mask = 0u64;
        let at_war_any = self.war_mask_cached(pid) != Some(0);
        for &(built, ref positions) in &city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            let family = district_family_fast(built);
            let bit = 1u64 << (family.id() & 63);
            for &position in positions {
                if self.district_is_active(city, built, position) {
                    project_active_mask |= bit;
                    scratch.project_active_districts.push(family);
                    if !at_war_any
                        || !self.unit_ids_at(position).iter().any(|unit| {
                            self.units[unit].owner != pid
                                && self.is_at_war(pid, self.units[unit].owner)
                        })
                    {
                        active_districts_mask |= bit;
                        scratch.active_district_families.push(family);
                    }
                }
            }
        }
        if !minor_or_barb || player_society.is_some() {
            if let Some(t) = tables {
                for &(base, unique_to, req_society) in t.replacing_buildings.iter() {
                    let owned = (!minor_or_barb
                        && unique_to.is_some_and(|civ| civ == player_civ_name && uses_civ6_flag()))
                        || (player_society.is_some() && req_society == player_society);
                    if owned {
                        scratch.replaced_buildings.push(base);
                    }
                }
            } else {
                for candidate in self.rules.buildings.values() {
                    let Some(base) = candidate.replaces else {
                        continue;
                    };
                    let owned = (!minor_or_barb
                        && candidate
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique))
                        || player_society.is_some_and(|ps| {
                            Self::building_required_society(candidate) == Some(ps)
                        });
                    if owned {
                        scratch.replaced_buildings.push(base);
                    }
                }
            }
        }
        let active_district_families = scratch.active_district_families.as_slice();
        let project_active_districts = scratch.project_active_districts.as_slice();
        let replaced_buildings = scratch.replaced_buildings.as_slice();
        let has_congress = !self.active_congress_effects.is_empty();
        let has_host_menu = host_menu.is_some();
        let city_center = names.city_center;
        let city_has_river = self.map.tiles[&city.pos].has_river();
        let mut max_wall_hp: Option<i32> = None;
        let mut has_urban_defenses: Option<bool> = None;
        let mut has_coastal_lowlands: Option<bool> = None;
        let mut has_fresh_water: Option<bool> = None;
        {
            if let Some(t) = tables {
                let mut process_building_meta = |meta: &ProducibleBuildingMeta| {
                    let bx = meta.extra_flags;
                    if (bx & BX_BUILDABLE) == 0 && player_society.is_none() {
                        return;
                    }
                    let congress_district = meta.district_family;
                    if congress_district != city_center
                        && (active_districts_mask & (1u64 << (congress_district.id() & 63))) == 0
                    {
                        return;
                    }
                    let name = meta.name;
                    let unlocked = if fast_bits {
                        (((tbits_ok >> meta.tech_bit) & (cbits_ok >> meta.civic_bit)) & 1) != 0
                    } else {
                        bit_unlocked(tech_civic_bits, meta.tech_bit, meta.civic_bit).unwrap_or_else(
                            || {
                                let spec = &self.rules.buildings[name];
                                self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                )
                            },
                        )
                    };
                    if !unlocked {
                        return;
                    }
                    if congress_district != city_center
                        && !active_district_families.contains(&congress_district)
                    {
                        return;
                    }
                    if ((city_buildings_mask & (1u64 << (name.id() & 63))) != 0
                        && city.buildings.contains(&name))
                        || (!replaced_buildings.is_empty() && replaced_buildings.contains(&name))
                    {
                        return;
                    }
                    let flags = meta.flags;
                    if (flags & B_REQ_SOCIETY_MASK) != 0
                        && (((flags & B_REQ_HERMETIC) != 0
                            && player_society != Some("hermetic_order"))
                            || ((flags & B_REQ_OWLS) != 0
                                && player_society != Some("owls_of_minerva"))
                            || ((flags & B_REQ_VOIDSINGERS) != 0
                                && player_society != Some("voidsingers")))
                    {
                        return;
                    }
                    if let Some(civ) = meta.unique_to {
                        if civ != player_civ_name || !uses_civ6_flag() {
                            return;
                        }
                    }
                    if let Some(req) = meta.single_req {
                        if (built_families_mask & (1u64 << (req.id() & 63))) == 0
                            || !built_families.contains(&req)
                        {
                            return;
                        }
                    }
                    if (bx & BX_COMPLEX_REQS) != 0 || (bx & BX_BUILDABLE) == 0 {
                        let spec = &self.rules.buildings[name];
                        if (bx & BX_COMPLEX_REQS) != 0
                            && (!spec.requires.iter().all(|req| built_families.contains(req))
                                || (!spec.requires_any.is_empty()
                                    && !spec
                                        .requires_any
                                        .iter()
                                        .any(|req| built_families.contains(req)))
                                || spec.excludes.iter().any(|ex| built_families.contains(ex))
                                || !self.government_tier_reached(pid, spec.government_tier))
                        {
                            return;
                        }
                        if (bx & BX_BUILDABLE) == 0
                            && Self::building_required_society(spec) != player_society
                        {
                            return;
                        }
                    }
                    if has_congress
                        && (self.congress_effect_active(
                            "urban_development_treaty",
                            "B",
                            congress_district.as_str(),
                        ) || self.congress_effect_active(
                            "global_energy_treaty",
                            "A",
                            name.as_str(),
                        ))
                    {
                        return;
                    }
                    let it = Item::Building { building: name };
                    if (bx & BX_OUTER_DEFENSE) != 0 {
                        let max = *max_wall_hp.get_or_insert_with(|| self.city_max_wall_hp(city));
                        if city.wall_hp < max {
                            return;
                        }
                        if !has_host_menu {
                            let urban = *has_urban_defenses.get_or_insert_with(|| {
                                self.tree_effect(pid, names.urban_defenses) > 0.0
                            });
                            if urban && self.item_invested_production(cid, &it) <= 0.0 {
                                return;
                            }
                        }
                    }
                    if (flags & B_PROTECT_COASTAL_LOWLANDS) != 0
                        && !*has_coastal_lowlands
                            .get_or_insert_with(|| !self.coastal_lowland_tiles(city).is_empty())
                    {
                        return;
                    }
                    if (bx & BX_WONDER) != 0 && self.wonder_built_name(name) {
                        return;
                    }
                    if (bx & BX_COASTAL) != 0 && !is_coastal() {
                        return;
                    }
                    if (flags & B_REQUIRES_RIVER_CITY) != 0 && !city_has_river {
                        return;
                    }
                    if (flags & B_REQUIRES_FRESH_WATER_CITY) != 0 {
                        let fresh = *has_fresh_water.get_or_insert_with(|| {
                            city_has_river
                                || self.map.tiles.index_of(city.pos).is_some_and(|index| {
                                    let tiles = self.map.tiles.values().as_slice();
                                    let lake = crate::name!("lake");
                                    let oasis = crate::name!("oasis");
                                    let nbrs;
                                    let slice: &[u32] = match self.map.cached_neighbor_indices() {
                                        Some(adj) => adj[index].as_slice(),
                                        None => {
                                            nbrs = self.map.neighbor_indices(index);
                                            nbrs.as_slice()
                                        }
                                    };
                                    slice.iter().any(|&nb| {
                                        let tile = &tiles[nb as usize];
                                        tile.terrain == lake || tile.feature == Some(oasis)
                                    })
                                })
                        });
                        if !fresh {
                            return;
                        }
                    }
                    if has_host_gate && !host_allows(&it) {
                        return;
                    }
                    items.push(it);
                };
                let building_indices: Option<&[u16]> = if minor_or_barb {
                    Some(&t.generic_building_indices)
                } else {
                    civ_idx_opt.and_then(|idx| t.civ_building_indices.get(idx).map(|b| &**b))
                };
                if let Some(indices) = building_indices {
                    for &idx in indices {
                        process_building_meta(&t.producible_building_meta[idx as usize]);
                    }
                } else {
                    for meta in t.producible_building_meta.iter() {
                        process_building_meta(meta);
                    }
                }
            } else {
                let mut eval_building = |name: Name, spec: &crate::rules::BuildingSpec| {
                    if spec.purchase_only || (!spec.buildable && player_society.is_none()) {
                        return;
                    }
                    let congress_district = tables
                        .and_then(|t| t.building_district_family.get(name.id() as usize).copied())
                        .unwrap_or_else(|| {
                            spec.district
                                .map(|district| self.district_family(district))
                                .unwrap_or(city_center)
                        });
                    if congress_district != city_center
                        && !active_district_families.contains(&congress_district)
                    {
                        return;
                    }
                    if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                        || spec
                            .unique_to
                            .as_deref()
                            .is_some_and(|civ| !owns_civ_unique(civ))
                    {
                        return;
                    }
                    if city.buildings.contains(&name)
                        || (!replaced_buildings.is_empty() && replaced_buildings.contains(&name))
                    {
                        return;
                    }
                    if !spec.requires.iter().all(|req| built_families.contains(req))
                        || (!spec.requires_any.is_empty()
                            && !spec
                                .requires_any
                                .iter()
                                .any(|req| built_families.contains(req)))
                        || spec.excludes.iter().any(|ex| built_families.contains(ex))
                        || !self.government_tier_reached(pid, spec.government_tier)
                    {
                        return;
                    }
                    if !spec.buildable && Self::building_required_society(spec) != player_society {
                        return;
                    }
                    let bflags =
                        tables.and_then(|t| t.building_flags.get(name.id() as usize).copied());
                    if let Some(flags) = bflags {
                        if (flags & B_REQ_SOCIETY_MASK) != 0
                            && (((flags & B_REQ_HERMETIC) != 0
                                && player_society != Some("hermetic_order"))
                                || ((flags & B_REQ_OWLS) != 0
                                    && player_society != Some("owls_of_minerva"))
                                || ((flags & B_REQ_VOIDSINGERS) != 0
                                    && player_society != Some("voidsingers")))
                        {
                            return;
                        }
                    } else if !spec.effects.is_empty() {
                        let mut society_blocked = false;
                        for (effect, society) in [
                            (names.requires_hermetic_order, "hermetic_order"),
                            (names.requires_owls_of_minerva, "owls_of_minerva"),
                            (names.requires_voidsingers, "voidsingers"),
                        ] {
                            if spec.effects.get_name(effect).unwrap_or(0.0) > 0.0
                                && player_society != Some(society)
                            {
                                society_blocked = true;
                                break;
                            }
                        }
                        if society_blocked {
                            return;
                        }
                    }
                    if has_congress
                        && (self.congress_effect_active(
                            "urban_development_treaty",
                            "B",
                            congress_district.as_str(),
                        ) || self.congress_effect_active(
                            "global_energy_treaty",
                            "A",
                            name.as_str(),
                        ))
                    {
                        return;
                    }
                    let it = Item::Building { building: name };
                    if spec.outer_defense > 0 {
                        let max = *max_wall_hp.get_or_insert_with(|| self.city_max_wall_hp(city));
                        if city.wall_hp < max {
                            return;
                        }
                        if !has_host_menu {
                            let urban = *has_urban_defenses.get_or_insert_with(|| {
                                self.tree_effect(pid, names.urban_defenses) > 0.0
                            });
                            if urban && self.item_invested_production(cid, &it) <= 0.0 {
                                return;
                            }
                        }
                    }
                    let needs_lowlands = match bflags {
                        Some(flags) => (flags & B_PROTECT_COASTAL_LOWLANDS) != 0,
                        None => {
                            !spec.effects.is_empty()
                                && spec
                                    .effects
                                    .get_name(names.protect_coastal_lowlands)
                                    .unwrap_or(0.0)
                                    > 0.0
                        }
                    };
                    if needs_lowlands
                        && !*has_coastal_lowlands
                            .get_or_insert_with(|| !self.coastal_lowland_tiles(city).is_empty())
                    {
                        return;
                    }
                    if spec.wonder && self.wonder_built_name(name) {
                        return;
                    }
                    if spec.coastal && !is_coastal() {
                        return;
                    }
                    let (needs_river, needs_fresh) = match bflags {
                        Some(flags) => (
                            (flags & B_REQUIRES_RIVER_CITY) != 0,
                            (flags & B_REQUIRES_FRESH_WATER_CITY) != 0,
                        ),
                        None => (
                            !spec.effects.is_empty()
                                && spec
                                    .effects
                                    .get_name(names.requires_river_city)
                                    .unwrap_or(0.0)
                                    > 0.0,
                            !spec.effects.is_empty()
                                && spec
                                    .effects
                                    .get_name(names.requires_fresh_water_city)
                                    .unwrap_or(0.0)
                                    > 0.0,
                        ),
                    };
                    if needs_river && !city_has_river {
                        return;
                    }
                    if needs_fresh {
                        let fresh = *has_fresh_water.get_or_insert_with(|| {
                            city_has_river
                                || self.map.tiles.index_of(city.pos).is_some_and(|index| {
                                    let tiles = self.map.tiles.values().as_slice();
                                    let lake = crate::name!("lake");
                                    let oasis = crate::name!("oasis");
                                    let nbrs;
                                    let slice: &[u32] = match self.map.cached_neighbor_indices() {
                                        Some(adj) => adj[index].as_slice(),
                                        None => {
                                            nbrs = self.map.neighbor_indices(index);
                                            nbrs.as_slice()
                                        }
                                    };
                                    slice.iter().any(|&nb| {
                                        let tile = &tiles[nb as usize];
                                        tile.terrain == lake || tile.feature == Some(oasis)
                                    })
                                })
                        });
                        if !fresh {
                            return;
                        }
                    }
                    if has_host_gate && !host_allows(&it) {
                        return;
                    }
                    items.push(it);
                };
                for (&name, spec) in &self.rules.buildings {
                    eval_building(name, spec);
                }
            }
        }

        // Build the shared single-pass city tile & neighborhood scan lazily when
        // either wonders or districts need placement evaluation on a full grid.
        let mut city_site_scan: Option<super::district_sites::CitySiteScan> = None;
        let has_host_wonder_sites = !self.host_wonder_sites.is_empty();
        let no_host_district_sites = self.host_district_sites.is_empty();
        let no_host_district_plots = self.host_district_plots.is_empty();
        let city_bits = if city.owner == pid {
            tech_civic_bits
        } else {
            self.player_tech_civic_bits(city.owner)
        };

        if !player.is_minor && city_owned {
            if let Some(t) = tables {
                // Lazily load already-built wonders once on the first unlocked wonder
                // candidate so already-built wonders skip `rules.wonders[name]` BTreeMap
                // lookups and avoid allocating a temporary candidates Vec.
                let mut built_wonders_loaded = false;
                let mut built_wonders_mask = 0u64;
                for meta in t.wonder_meta.iter() {
                    if !has_host_wonder_sites && meta.founded_religion && player.religion.is_none()
                    {
                        continue;
                    }
                    let unlocked = if fast_bits {
                        (((tbits_ok >> meta.tech_bit) & (cbits_ok >> meta.civic_bit)) & 1) != 0
                    } else {
                        bit_unlocked(tech_civic_bits, meta.tech_bit, meta.civic_bit).unwrap_or_else(
                            || {
                                let spec = &self.rules.wonders[meta.name];
                                self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                )
                            },
                        )
                    };
                    if !unlocked {
                        continue;
                    }
                    if !has_host_wonder_sites {
                        if let Some(req) = meta.single_req_building {
                            if (built_families_mask & (1u64 << (req.id() & 63))) == 0
                                || !built_families.contains(&req)
                            {
                                continue;
                            }
                        }
                    }
                    if !built_wonders_loaded {
                        built_wonders_loaded = true;
                        self.collect_built_wonders_into(
                            &mut built_wonders_mask,
                            &mut scratch.built_wonders,
                        );
                    }
                    if (built_wonders_mask & (1u64 << (meta.name.id() & 63))) != 0
                        && scratch.built_wonders.contains(&meta.name)
                    {
                        continue;
                    }
                    let spec = &self.rules.wonders[meta.name];
                    if !has_host_wonder_sites
                        && meta.has_complex_req_buildings
                        && (!spec
                            .requires_buildings
                            .iter()
                            .all(|req| built_families.contains(req))
                            || (!spec.requires_any_buildings.is_empty()
                                && !spec
                                    .requires_any_buildings
                                    .iter()
                                    .any(|req| built_families.contains(req))))
                    {
                        continue;
                    }
                    if has_host_gate
                        && !host_allows(&Item::Wonder {
                            wonder: meta.name,
                            pos: city.pos,
                        })
                    {
                        continue;
                    }
                    if !has_host_wonder_sites {
                        let scan = city_site_scan
                            .get_or_insert_with(|| self.build_city_site_scan(city, city_bits));
                        if !scan.has_offgrid {
                            self.push_producible_wonders_from_scan(
                                city, scan, meta.name, spec, &mut items,
                            );
                        } else {
                            let sites = self.wonder_sites_for(cid, meta.name, spec, true);
                            for pos in sites.into_iter().take(2) {
                                items.push(Item::Wonder {
                                    wonder: meta.name,
                                    pos,
                                });
                            }
                        }
                    } else {
                        let sites = self.wonder_sites_for(cid, meta.name, spec, false);
                        if !sites.is_empty() {
                            for pos in sites.into_iter().take(2) {
                                items.push(Item::Wonder {
                                    wonder: meta.name,
                                    pos,
                                });
                            }
                        }
                    }
                }
            } else {
                let mut wonder_candidates: Vec<(Name, &crate::rules::WonderSpec)> = Vec::new();
                for (&name, spec) in &self.rules.wonders {
                    if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic) {
                        continue;
                    }
                    if !has_host_wonder_sites
                        && ((spec.founded_religion && player.religion.is_none())
                            || !spec
                                .requires_buildings
                                .iter()
                                .all(|req| built_families.contains(req))
                            || (!spec.requires_any_buildings.is_empty()
                                && !spec
                                    .requires_any_buildings
                                    .iter()
                                    .any(|req| built_families.contains(req))))
                    {
                        continue;
                    }
                    // `production_key` / `production_block_key` for `Item::Wonder`
                    // depends only on the wonder name, not on `pos`.
                    if has_host_gate
                        && !host_allows(&Item::Wonder {
                            wonder: name,
                            pos: city.pos,
                        })
                    {
                        continue;
                    }
                    wonder_candidates.push((name, spec));
                }
                if !wonder_candidates.is_empty() {
                    // Filter already-built wonders under a single `world_stamp()`
                    // and `vision` cache borrow instead of repeating both per wonder.
                    let stamp = self.world_stamp();
                    {
                        let mut cache = self.vision.borrow_mut();
                        let built = cache.wonders(stamp, || {
                            let mut built: BTreeSet<Name> = BTreeSet::new();
                            for city in self.cities.values() {
                                built.extend(city.wonders.keys().cloned());
                            }
                            for tile in self.map.tiles.values() {
                                if let Some(wonder) = &tile.wonder {
                                    built.insert(*wonder);
                                }
                            }
                            built
                        });
                        wonder_candidates.retain(|(name, _)| !built.contains(name));
                    }
                    if !wonder_candidates.is_empty() {
                        if !has_host_wonder_sites {
                            let scan = city_site_scan
                                .get_or_insert_with(|| self.build_city_site_scan(city, city_bits));
                            if !scan.has_offgrid {
                                for (name, spec) in wonder_candidates {
                                    self.push_producible_wonders_from_scan(
                                        city, scan, name, spec, &mut items,
                                    );
                                }
                            } else {
                                for (name, spec) in wonder_candidates {
                                    let sites = self.wonder_sites_for(cid, name, spec, true);
                                    for pos in sites.into_iter().take(2) {
                                        items.push(Item::Wonder { wonder: name, pos });
                                    }
                                }
                            }
                        } else {
                            for (name, spec) in wonder_candidates {
                                // `wonder_sites_for` returns sites already sorted by `Pos`.
                                let sites = self.wonder_sites_for(cid, name, spec, false);
                                if sites.is_empty() {
                                    continue;
                                }
                                for pos in sites.into_iter().take(2) {
                                    // `wonder_sites` plus the unlock/world-unique/host gates
                                    // above are the complete `Item::Wonder` validation from
                                    // `can_produce`.
                                    items.push(Item::Wonder { wonder: name, pos });
                                }
                            }
                        }
                    }
                }
            }
        }
        self.push_producible_repairs(pid, cid, &mut items);
        if city_owned {
            let mut has_laser_projects: Option<bool> = None;
            let mut power_plant: Option<Option<Name>> = None;
            let check_space_floor = self.ai_space_tech_floor.is_some();
            if let Some(t) = tables {
                let alt_fams: &[Name] = &t.project_alt_district_fams;
                let req_bldgs: &[Name] = &t.project_req_buildings;
                for meta in t.project_meta.iter() {
                    let pflags = meta.flags;
                    let is_repair = (pflags & P_IS_REPAIR) != 0;
                    if minor_or_barb && !is_repair {
                        continue;
                    }
                    let name = meta.name;
                    let it = Item::Project { project: name };
                    if is_repair {
                        let may_repair = if name == names.repair_outer_defenses {
                            let max =
                                *max_wall_hp.get_or_insert_with(|| self.city_max_wall_hp(city));
                            max > 0
                                && city.wall_hp < max
                                && self.turn.saturating_sub(city.last_attacked) >= 3
                        } else if name == names.repair_encampment {
                            (all_districts_mask & (1u64 << (names.encampment.id() & 63))) != 0
                                && all_city_district_families.contains(&names.encampment)
                                && self.turn.saturating_sub(city.encampment_last_attacked) >= 3
                                && (city.encampment_pillaged
                                    || city.encampment_hp < 100
                                    || city.encampment_wall_hp
                                        < *max_wall_hp
                                            .get_or_insert_with(|| self.city_max_wall_hp(city)))
                        } else {
                            true
                        };
                        if may_repair && self.can_produce(pid, cid, &it) {
                            items.push(it);
                        }
                        continue;
                    }
                    if let Some(main_fam) = meta.main_district_fam {
                        let main_ok = main_fam == city_center
                            || ((project_active_mask & (1u64 << (main_fam.id() & 63))) != 0
                                && project_active_districts.contains(&main_fam));
                        let alt_ok = !main_ok && {
                            let (start, len) = meta.alt_district_range;
                            len > 0
                                && alt_fams[start as usize..(start + len) as usize].iter().any(
                                    |&af| {
                                        af == city_center
                                            || ((project_active_mask & (1u64 << (af.id() & 63)))
                                                != 0
                                                && project_active_districts.contains(&af))
                                    },
                                )
                        };
                        if !main_ok && !alt_ok {
                            continue;
                        }
                    }
                    let unlocked = if fast_bits {
                        (((tbits_ok >> meta.tech_bit) & (cbits_ok >> meta.civic_bit)) & 1) != 0
                    } else {
                        bit_unlocked(tech_civic_bits, meta.tech_bit, meta.civic_bit).unwrap_or_else(
                            || {
                                let spec = &self.rules.projects[name];
                                self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                )
                            },
                        )
                    };
                    if !unlocked
                        || ((pflags & P_REPEATABLE) == 0
                            && player.science_projects.contains(name.as_str()))
                    {
                        continue;
                    }
                    if check_space_floor && !self.space_project_tech_floor_met(pid, name.as_str()) {
                        continue;
                    }
                    if (pflags & P_REQUIRES_HOST_COMP) != 0 {
                        let spec = &self.rules.projects[name];
                        if !spec
                            .host_competition_kinds()
                            .any(|kind| self.host_competition(pid, kind).is_some())
                        {
                            continue;
                        }
                    }
                    if (pflags & P_IS_LASER) != 0
                        && !*has_laser_projects.get_or_insert_with(|| {
                            self.tree_effect(pid, names.laser_station_projects) > 0.0
                        })
                    {
                        continue;
                    }
                    if (pflags & P_HAS_REQ_PROJECTS) != 0
                        && !self.rules.projects[name]
                            .requires
                            .iter()
                            .all(|required| player.science_projects.contains(required.as_str()))
                    {
                        continue;
                    }
                    if (pflags & P_COSTS_RESOURCE) != 0
                        && !self.project_resource_ready(pid, cid, name)
                    {
                        continue;
                    }
                    let (rstart, rlen) = meta.req_building_range;
                    if rlen > 0
                        && !req_bldgs[rstart as usize..(rstart + rlen) as usize]
                            .iter()
                            .all(|req| built_families.contains(req))
                    {
                        continue;
                    }
                    if let Some(target) = meta.converted_plant {
                        let current = *power_plant.get_or_insert_with(|| {
                            let coal = names.coal_power_plant;
                            let oil = names.oil_power_plant;
                            let nuclear = names.nuclear_power_plant;
                            city.buildings
                                .iter()
                                .find(|&&building| {
                                    building == coal || building == oil || building == nuclear
                                })
                                .copied()
                        });
                        if current.is_none_or(|plant| plant == target) {
                            continue;
                        }
                    }
                    if has_host_gate && !host_allows(&it) {
                        continue;
                    }
                    items.push(it);
                }
            } else {
                for (&name, spec) in &self.rules.projects {
                    let is_repair =
                        name == names.repair_outer_defenses || name == names.repair_encampment;
                    if minor_or_barb && !is_repair {
                        continue;
                    }
                    let it = Item::Project { project: name };
                    if is_repair {
                        let may_repair = if name == names.repair_outer_defenses {
                            let max =
                                *max_wall_hp.get_or_insert_with(|| self.city_max_wall_hp(city));
                            max > 0
                                && city.wall_hp < max
                                && self.turn.saturating_sub(city.last_attacked) >= 3
                        } else if name == names.repair_encampment {
                            all_city_district_families.contains(&names.encampment)
                                && self.turn.saturating_sub(city.encampment_last_attacked) >= 3
                                && (city.encampment_pillaged
                                    || city.encampment_hp < 100
                                    || city.encampment_wall_hp
                                        < *max_wall_hp
                                            .get_or_insert_with(|| self.city_max_wall_hp(city)))
                        } else {
                            true
                        };
                        if may_repair && self.can_produce(pid, cid, &it) {
                            items.push(it);
                        }
                        continue;
                    }
                    if !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                        || (!spec.repeatable && player.science_projects.contains(name.as_str()))
                    {
                        continue;
                    }
                    if let Some(district) = spec.district {
                        let main_ok = district == city_center
                            || (!project_active_districts.is_empty()
                                && project_active_districts
                                    .contains(&self.district_family(district)));
                        let alt_ok = !main_ok
                            && !spec.alternate_districts.is_empty()
                            && spec.alternate_districts.iter().any(|alt| {
                                alt == "city_center"
                                    || (!project_active_districts.is_empty()
                                        && project_active_districts.contains(
                                            &self.district_family(Name::new(alt.as_str())),
                                        ))
                            });
                        if !main_ok && !alt_ok {
                            continue;
                        }
                    }
                    if !self.space_project_tech_floor_met(pid, name.as_str()) {
                        continue;
                    }
                    if spec.requires_host_competition()
                        && !spec
                            .host_competition_kinds()
                            .any(|kind| self.host_competition(pid, kind).is_some())
                    {
                        continue;
                    }
                    if (name == names.lagrange_laser_station
                        || name == names.terrestrial_laser_station)
                        && !*has_laser_projects.get_or_insert_with(|| {
                            self.tree_effect(pid, names.laser_station_projects) > 0.0
                        })
                    {
                        continue;
                    }
                    if !spec
                        .requires
                        .iter()
                        .all(|required| player.science_projects.contains(required.as_str()))
                    {
                        continue;
                    }
                    if !self.project_resource_ready(pid, cid, name) {
                        continue;
                    }
                    if !spec
                        .requires_buildings
                        .iter()
                        .chain(&spec.consumes_buildings)
                        .all(|building| {
                            built_families
                                .iter()
                                .any(|built| built.as_str() == building.as_str())
                        })
                    {
                        continue;
                    }
                    if let Some(target) = Self::converted_power_plant(&name) {
                        let current = *power_plant.get_or_insert_with(|| {
                            let coal = names.coal_power_plant;
                            let oil = names.oil_power_plant;
                            let nuclear = names.nuclear_power_plant;
                            city.buildings
                                .iter()
                                .find(|&&building| {
                                    building == coal || building == oil || building == nuclear
                                })
                                .copied()
                        });
                        if current.is_none_or(|plant| plant == target) {
                            continue;
                        }
                    }
                    if !host_allows(&it) {
                        continue;
                    }
                    items.push(it);
                }
            }
        }
        if !minor_or_barb && !self.game_modes.is_empty() {
            if let Some((resource, true)) = self.city_active_economic_improvement(city) {
                let product = Item::Product { product: resource };
                if self.can_produce(pid, cid, &product) {
                    items.push(product);
                }
            }
        }
        if !minor_or_barb {
            if let Some(t) = tables {
                for &(base, unique_to) in t.replacing_districts.iter() {
                    if unique_to.is_some_and(|civ| civ == player_civ_name && uses_civ6_flag()) {
                        scratch.replaced_districts.push(base);
                    }
                }
            } else {
                for candidate in self.rules.districts.values() {
                    if let Some(base) = candidate.replaces {
                        if candidate
                            .unique_to
                            .as_deref()
                            .is_some_and(&mut owns_civ_unique)
                        {
                            scratch.replaced_districts.push(base);
                        }
                    }
                }
            }
        }
        let replaced_districts = scratch.replaced_districts.as_slice();
        // Reuse the precomputed city district families and single-pass site
        // scan so districts blocked by specialty cap, per-city limit, or
        // exclusions skip site evaluation and eligible districts avoid
        // per-district `owned_tiles` scans, `Vec<Pos>` allocations, and
        // full-site sorts.
        let scan_for_districts = if no_host_district_sites {
            Some(city_site_scan.get_or_insert_with(|| self.build_city_site_scan(city, city_bits)))
        } else {
            None
        };
        let foundation_specialty_count = scan_for_districts
            .as_ref()
            .map_or(0, |scan| scan.foundation_specialty_count);
        let specialty_used = built_specialty_count + foundation_specialty_count;
        let specialty_cap = if no_host_district_sites {
            self.city_specialty_district_capacity(city)
        } else {
            usize::MAX
        };
        let spaceport_wants_dry = self.host_observed.is_empty()
            && self.victory_conditions.science
            && !(city.buildings.contains(&names.flood_barrier)
                && !city.pillaged_buildings.contains(&names.flood_barrier));
        {
            let push_district_sites = |name: Name, items: &mut Vec<Item>| {
                let sites = self.district_sites(cid, name);
                if sites.is_empty() {
                    return;
                }
                if sites.len() == 1 {
                    items.push(Item::District {
                        district: name,
                        pos: sites[0],
                    });
                    return;
                }
                // Rank the sites on values taken once each. Deriving a site's
                // yields means walking its neighbours for adjacency, and a
                // comparator that re-derives both sides pays that for every
                // comparison in the sort rather than for every site.
                let mut ranked: Vec<(bool, f64, Pos)> = sites
                    .into_iter()
                    .map(|site| {
                        (
                            self.map.tiles[&site].district_foundation.is_some(),
                            self.district_yields(name, site).total(),
                            site,
                        )
                    })
                    .collect();
                ranked.sort_by_shared(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                        .then(a.2.cmp(&b.2))
                });
                // Leave the usual two fresh options in place. In the model,
                // also expose one legal dry Spaceport option to the selectors
                // when the city's unprotected top sites might later flood.
                let extra_dry_pad = if name == names.spaceport && spaceport_wants_dry {
                    ranked.iter().find_map(|&(foundation, _, pos)| {
                        let tile = &self.map.tiles[&pos];
                        (!foundation
                            && tile.coastal_lowland == 0
                            && !tile.flooded
                            && !tile.submerged)
                            .then_some(pos)
                    })
                } else {
                    None
                };
                let mut fresh_sites = 0usize;
                for (foundation, _, s) in ranked {
                    if !foundation && fresh_sites >= 2 && Some(s) != extra_dry_pad {
                        continue;
                    }
                    // The filters above and `district_sites` together are the
                    // complete `Item::District` validation from `can_produce`.
                    items.push(Item::District {
                        district: name,
                        pos: s,
                    });
                    fresh_sites += usize::from(!foundation);
                }
            };
            if let Some(t) = tables {
                let mut process_district_meta = |meta: &BuildableDistrictMeta| {
                    let name = meta.name;
                    let unlocked = if fast_bits {
                        (((tbits_ok >> meta.tech_bit) & (cbits_ok >> meta.civic_bit)) & 1) != 0
                    } else {
                        bit_unlocked(tech_civic_bits, meta.tech_bit, meta.civic_bit).unwrap_or_else(
                            || {
                                let spec = &self.rules.districts[name];
                                self.unlocked_with_bits(
                                    pid,
                                    tech_civic_bits,
                                    &spec.tech,
                                    &spec.civic,
                                )
                            },
                        )
                    };
                    if !unlocked
                        || (!replaced_districts.is_empty() && replaced_districts.contains(&name))
                    {
                        return;
                    }
                    if let Some(civ) = meta.unique_to {
                        if civ != player_civ_name || !uses_civ6_flag() {
                            return;
                        }
                    }
                    if let Some(scan) = scan_for_districts.as_deref() {
                        let has_foundation = !scan.foundations.is_empty()
                            && scan.foundations.iter().any(|&(_, fd, _)| fd == name);
                        let mut accepts_new_city_gates = true;
                        if meta.specialty && specialty_used >= specialty_cap {
                            accepts_new_city_gates = false;
                        } else {
                            let family = meta.family;
                            if let Some(limit) = meta.max_per_city {
                                let fam_bit = 1u64 << (family.id() & 63);
                                let built_count = if (all_districts_mask & fam_bit) == 0 {
                                    0
                                } else {
                                    all_city_district_families
                                        .iter()
                                        .filter(|&&fam| fam == family)
                                        .count()
                                };
                                let count = built_count
                                    + if scan.foundations.is_empty() {
                                        0
                                    } else {
                                        scan.foundations
                                            .iter()
                                            .filter(|&&(_, _, fam)| fam == family)
                                            .count()
                                    };
                                if count >= limit as usize {
                                    accepts_new_city_gates = false;
                                }
                            }
                            if accepts_new_city_gates {
                                if let Some(ex_fam) = meta.single_exclude_fam {
                                    if ((all_districts_mask & (1u64 << (ex_fam.id() & 63))) != 0
                                        && all_city_district_families.contains(&ex_fam))
                                        || (!scan.foundations.is_empty()
                                            && scan
                                                .foundations
                                                .iter()
                                                .any(|&(_, _, fam)| fam == ex_fam))
                                    {
                                        accepts_new_city_gates = false;
                                    }
                                } else if meta.has_complex_excludes
                                    && self.rules.districts[name].excludes.iter().any(|excluded| {
                                        let ex_fam = district_family_fast(*excluded);
                                        ((all_districts_mask & (1u64 << (ex_fam.id() & 63))) != 0
                                            && all_city_district_families.contains(&ex_fam))
                                            || (!scan.foundations.is_empty()
                                                && scan
                                                    .foundations
                                                    .iter()
                                                    .any(|&(_, _, fam)| fam == ex_fam))
                                    })
                                {
                                    accepts_new_city_gates = false;
                                }
                            }
                        }
                        if !accepts_new_city_gates && !has_foundation {
                            return;
                        }
                        if no_host_district_plots && !scan.has_offgrid {
                            let spec = &self.rules.districts[name];
                            self.push_producible_district_from_scan(
                                city,
                                scan,
                                name,
                                spec,
                                accepts_new_city_gates,
                                name == names.spaceport && spaceport_wants_dry,
                                &mut items,
                            );
                            return;
                        }
                    }
                    push_district_sites(name, &mut items);
                };
                let district_indices: Option<&[u16]> = if minor_or_barb {
                    Some(&t.generic_district_indices)
                } else {
                    civ_idx_opt.and_then(|idx| t.civ_district_indices.get(idx).map(|b| &**b))
                };
                if let Some(indices) = district_indices {
                    for &idx in indices {
                        process_district_meta(&t.buildable_district_meta[idx as usize]);
                    }
                } else {
                    for meta in t.buildable_district_meta.iter() {
                        process_district_meta(meta);
                    }
                }
            } else {
                for (&name, spec) in &self.rules.districts {
                    if !spec.buildable
                        || !self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic)
                        || spec
                            .unique_to
                            .as_deref()
                            .is_some_and(|civ| !owns_civ_unique(civ))
                        || (!replaced_districts.is_empty() && replaced_districts.contains(&name))
                    {
                        continue;
                    }
                    if let Some(scan) = scan_for_districts.as_deref() {
                        let has_foundation = scan.foundations.iter().any(|&(_, fd, _)| fd == name);
                        let mut accepts_new_city_gates = true;
                        if spec.specialty && specialty_used >= specialty_cap {
                            accepts_new_city_gates = false;
                        } else {
                            let family = district_family_fast(name);
                            if let Some(limit) = spec.max_per_city {
                                let count = all_city_district_families
                                    .iter()
                                    .filter(|&&fam| fam == family)
                                    .count()
                                    + scan
                                        .foundations
                                        .iter()
                                        .filter(|&&(_, _, fam)| fam == family)
                                        .count();
                                if count >= limit {
                                    accepts_new_city_gates = false;
                                }
                            }
                            if accepts_new_city_gates
                                && !spec.excludes.is_empty()
                                && spec.excludes.iter().any(|excluded| {
                                    let ex_fam = district_family_fast(*excluded);
                                    all_city_district_families.contains(&ex_fam)
                                        || scan.foundations.iter().any(|&(_, _, fam)| fam == ex_fam)
                                })
                            {
                                accepts_new_city_gates = false;
                            }
                        }
                        if !accepts_new_city_gates && !has_foundation {
                            continue;
                        }
                        if no_host_district_plots && !scan.has_offgrid {
                            self.push_producible_district_from_scan(
                                city,
                                scan,
                                name,
                                spec,
                                accepts_new_city_gates,
                                name == names.spaceport && spaceport_wants_dry,
                                &mut items,
                            );
                            continue;
                        }
                    }
                    push_district_sites(name, &mut items);
                }
            }
        }
        PROD_SCRATCH.with(|cell| *cell.borrow_mut() = scratch);
        self.query_memo
            .producible
            .borrow_mut()
            .insert((pid, cid), items.clone());
        items
    }
}

#[cfg(test)]
#[path = "production_menu_tests.rs"]
mod production_menu_tests;

#[cfg(test)]
#[path = "producible_repairs_tests.rs"]
mod producible_repairs_tests;

#[cfg(test)]
#[path = "center_repair_tests.rs"]
mod center_repair_tests;

#[cfg(test)]
mod fast_menu_parity_tests {
    use super::*;
    use crate::game::install_test_district;

    /// Every non-district item offered by `producible_items` must match calling
    /// `can_produce` exhaustively across the entire catalogue, in catalogue order.
    fn assert_full_menu_parity(game: &Game, pid: usize, cid: u32, label: &str) {
        let g = game.clone();
        let mut expected = Vec::new();
        for &unit in g.rules.units.keys() {
            for item in [
                Item::Unit { unit },
                Item::Formation { unit, formation: 1 },
                Item::Formation { unit, formation: 2 },
            ] {
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        for &building in g.rules.buildings.keys() {
            let item = Item::Building { building };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        for &wonder in g.rules.wonders.keys() {
            let mut sites = g.wonder_sites(cid, wonder.as_str());
            sites.sort();
            for pos in sites.into_iter().take(2) {
                let item = Item::Wonder { wonder, pos };
                if g.can_produce(pid, cid, &item) {
                    expected.push(item);
                }
            }
        }
        expected.extend(g.producible_repairs(pid, cid));
        for &project in g.rules.projects.keys() {
            let item = Item::Project { project };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let city = &g.cities[&cid];
        if let Some((resource, true)) = g.city_active_economic_improvement(city) {
            let item = Item::Product { product: resource };
            if g.can_produce(pid, cid, &item) {
                expected.push(item);
            }
        }
        let actual: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| !matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(actual, expected, "{label}: seat {pid} city {cid}");

        // Also assert exact district menu parity (including ranking order,
        // foundations first, top-2 fresh sites, and dry Spaceport extra option).
        let city = &g.cities[&cid];
        let mut expected_districts = Vec::new();
        let barrier = crate::name!("flood_barrier");
        let spaceport = crate::name!("spaceport");
        let spaceport_wants_dry = g.host_observed.is_empty()
            && g.victory_conditions.science
            && !(city.buildings.contains(&barrier) && !city.pillaged_buildings.contains(&barrier));
        let mut replaced_districts = Vec::new();
        if g.players[pid].is_major() {
            for candidate in g.rules.districts.values() {
                if let Some(base) = candidate.replaces {
                    if candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|civ| g.owns_civ_unique(pid, civ))
                    {
                        replaced_districts.push(base);
                    }
                }
            }
        }
        for (name, spec) in &g.rules.districts {
            if !spec.buildable
                || !g.unlocked(pid, &spec.tech, &spec.civic)
                || spec
                    .unique_to
                    .as_deref()
                    .is_some_and(|civ| !g.owns_civ_unique(pid, civ))
                || replaced_districts.contains(name)
            {
                continue;
            }
            let sites = g.district_sites(cid, *name);
            if sites.is_empty() {
                continue;
            }
            if sites.len() == 1 {
                expected_districts.push(Item::District {
                    district: *name,
                    pos: sites[0],
                });
                continue;
            }
            let mut ranked: Vec<(bool, f64, Pos)> = sites
                .into_iter()
                .map(|site| {
                    (
                        g.map.tiles[&site].district_foundation.is_some(),
                        g.district_yields(name, site).total(),
                        site,
                    )
                })
                .collect();
            ranked.sort_by_shared(|a, b| {
                b.0.cmp(&a.0)
                    .then_with(|| b.1.partial_cmp(&a.1).unwrap())
                    .then(a.2.cmp(&b.2))
            });
            let extra_dry_pad = if *name == spaceport && spaceport_wants_dry {
                ranked.iter().find_map(|&(foundation, _, pos)| {
                    let tile = &g.map.tiles[&pos];
                    (!foundation && tile.coastal_lowland == 0 && !tile.flooded && !tile.submerged)
                        .then_some(pos)
                })
            } else {
                None
            };
            let mut fresh = 0usize;
            for (foundation, _, pos) in ranked {
                if !foundation && fresh >= 2 && Some(pos) != extra_dry_pad {
                    continue;
                }
                expected_districts.push(Item::District {
                    district: *name,
                    pos,
                });
                fresh += usize::from(!foundation);
            }
        }
        let actual_districts: Vec<Item> = g
            .producible_items(pid, cid)
            .into_iter()
            .filter(|item| matches!(item, Item::District { .. }))
            .collect();
        assert_eq!(
            actual_districts, expected_districts,
            "{label} districts: seat {pid} city {cid}"
        );
    }

    #[test]
    fn fast_producible_items_matches_can_produce_across_modes() {
        let mut g = Game::new_full(2, 28, 18, 71_329, 300, 0, false);
        for pid in 0..2 {
            let settler = g
                .player_unit_ids(pid)
                .into_iter()
                .find(|id| g.units[id].kind == "settler")
                .unwrap();
            g.found_city_for(pid, g.units[&settler].pos, None);
            g.remove_unit(settler);
        }
        let c0 = g.player_city_ids(0)[0];
        let c1 = g.player_city_ids(1)[0];
        g.players[0].civ = "Zulu".to_string();
        g.players[1].is_minor = true;
        assert_full_menu_parity(&g, 0, c0, "turn 0 major");
        assert_full_menu_parity(&g, 1, c1, "turn 0 minor");

        let techs: Vec<Name> = g.rules.techs.keys().copied().collect();
        let civics: Vec<Name> = g.rules.civics.keys().copied().collect();
        for pid in 0..2 {
            g.players[pid].techs.extend(techs.iter().copied());
            g.players[pid].civics.extend(civics.iter().copied());
        }
        g.cities.get_mut(&c0).unwrap().pop = 15;
        g.cities.get_mut(&c1).unwrap().pop = 10;
        install_test_district(&mut g, c0, "campus");
        install_test_district(&mut g, c0, "ikanda");
        install_test_district(&mut g, c0, "industrial_zone");
        g.cities
            .get_mut(&c0)
            .unwrap()
            .buildings
            .extend([crate::name!("library"), crate::name!("workshop")]);
        g.game_modes.insert("secret_societies".to_string());
        g.players[0].secret_society = Some("hermetic_order".to_string());
        assert_full_menu_parity(&g, 0, c0, "late major with society");
        assert_full_menu_parity(&g, 1, c1, "late minor");

        // Verify host blocked_production gate still filters wonders & buildings.
        let mut blocked = BTreeMap::new();
        let mut set = BTreeSet::new();
        set.insert("wonder:pyramids".to_string());
        set.insert("building:monument".to_string());
        blocked.insert(c0, set);
        g.replace_blocked_production(blocked);
        assert_full_menu_parity(&g, 0, c0, "host blocked");

        // Verify civ-specific district placement rules (Vietnam & Gaul) and
        // coastal-lowland Spaceport extra_dry_pad parity.
        g.players[0].civ = "Vietnam".to_string();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(&g, 0, c0, "vietnam districts and wonders");

        g.players[0].civ = "Gaul".to_string();
        g.cities.get_mut(&c0).unwrap().owned_tiles.reverse();
        g.query_memo.producible.borrow_mut().clear();
        assert_full_menu_parity(
            &g,
            0,
            c0,
            "gaul districts and wonders (unsorted owned_tiles)",
        );
    }
}
