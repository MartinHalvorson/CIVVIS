//! Districts: what a city's districts are, what they yield, and their
//! adjacency.
//!
//! District families and whether a city has one, a foundation or an active
//! one (`district_family`, `city_has_district_family`,
//! `city_has_active_district_family`), where a family sits, the specialty
//! and defensive district counts, a district's strength from its health
//! and whether it is under siege, the effects and building yields a
//! district carries, its housing and amenity, its yields
//! (`district_yields`), and the adjacency bonus with its sources and the
//! assumed-placement variants (`district_adjacency*`).
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use crate::game::adjacency::{
    AdjacencyNames, CompactAdjacencyRule, NeighborAdjacencySummary, NeighborDistricts,
};
use crate::rules::AdjacencyCount;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

#[derive(Clone, Copy, PartialEq, Eq)]
struct DistrictYieldSlotKey {
    rules_ptr: usize,
    slot_ptr: usize,
    topology: crate::world::Topology,
    has_sphere: bool,
    nbr_city_bits: u8,
    dname: Name,
    index: usize,
    owner_sig: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DistrictYieldFastStamp {
    rules_ptr: usize,
    slot_ptr: usize,
    topology: crate::world::Topology,
    has_sphere: bool,
    dname: Name,
    index: usize,
    owner_city_id: u32,
    cities_owners_ptr: usize,
    owner_player_ptr: usize,
    owner_seat_epoch: u64,
    owner_policies_sig: u64,
    cs_bits: u8,
    turn: u32,
}

struct DistrictYieldFastPinned {
    stamp: DistrictYieldFastStamp,
    tiles_state_id: u64,
    cities_owners_weak: Weak<Vec<u16>>,
    owner_player_weak: Option<Weak<crate::game::Player>>,
}

#[inline]
fn hash_district_policies(policies: &std::collections::BTreeSet<Name>) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = policies.len() as u64;
    for &p in policies {
        h = (h ^ u64::from(p.id())).wrapping_mul(MUL);
    }
    h ^ (h >> 29)
}

struct DistrictYieldSlot {
    key: DistrictYieldSlotKey,
    rules_weak: Weak<crate::rules::Rules>,
    tiles_state_id: u64,
    secondary_tiles_state_id: u64,
    local_tiles_hash: u64,
    yields: Yields,
    last_use: u32,
    fast_stamp: Option<DistrictYieldFastPinned>,
}

struct DistrictYieldSet {
    ways: [Option<DistrictYieldSlot>; 8],
    clock: u32,
}

impl DistrictYieldSet {
    const EMPTY: Self = Self {
        ways: [const { None }; 8],
        clock: 0,
    };

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(s) = slot.as_mut() {
                    s.last_use = (i as u32) + 1;
                }
            }
            self.clock = 9;
        }
        self.clock += 1;
        self.clock
    }
}

#[inline]
fn district_yield_set_index(index: usize, dname: Name) -> usize {
    (index.wrapping_mul(0x9E37_79B9) ^ (dname.id() as usize).wrapping_mul(0x517C_C1B7)) & 2047
}

#[inline]
fn hash_district_tile(h: u64, t: &crate::world::Tile) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let re = t.river_edges;
    let rbits = u64::from(re[0])
        | (u64::from(re[1]) << 1)
        | (u64::from(re[2]) << 2)
        | (u64::from(re[3]) << 3)
        | (u64::from(re[4]) << 4)
        | (u64::from(re[5]) << 5);
    let w0 = u64::from(t.terrain.id()) | (u64::from(t.feature.map_or(u32::MAX, |f| f.id())) << 32);
    let w1 = u64::from(t.resource.map_or(u32::MAX, |r| r.id()))
        | (u64::from(t.improvement.map_or(u32::MAX, |i| i.id())) << 32);
    let w2 = u64::from(t.district.map_or(u32::MAX, |d| d.id()))
        | (u64::from(t.wonder.map_or(u32::MAX, |w| w.id())) << 32);
    let w3 = u64::from(t.owner_city.unwrap_or(u32::MAX))
        | (u64::from(t.owner_city.is_some()) << 32)
        | (u64::from(t.pillaged) << 33)
        | (u64::from(t.hills) << 34)
        | (rbits << 35);
    let h = (h ^ w0).wrapping_mul(MUL);
    let h = (h ^ w1).wrapping_mul(MUL);
    let h = (h ^ w2).wrapping_mul(MUL);
    (h ^ w3).wrapping_mul(MUL)
}

#[inline]
fn district_local_tiles_hash(
    tiles: &[crate::world::Tile],
    index: usize,
    nbrs: &[u32],
    has_adjacency: bool,
) -> u64 {
    if !has_adjacency {
        return 0;
    }
    let mut h = hash_district_tile(0xcbf2_9ce4_8422_2325u64, &tiles[index]);
    for &ni in nbrs {
        h = hash_district_tile(h, &tiles[ni as usize]);
    }
    h ^ (h >> 29)
}

thread_local! {
    static DISTRICT_YIELDS_BOARD_CACHE: RefCell<Box<[DistrictYieldSet]>> = RefCell::new(
        (0..2048)
            .map(|_| DistrictYieldSet::EMPTY)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
}

#[inline]
fn district_yields_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_DISTRICT_YIELDS_AUDIT").is_some())
}

#[derive(Clone, Copy, Default)]
struct CachedDistrictInfo {
    present: bool,
    has_adjacency: bool,
    specialty: bool,
    has_building_yields: bool,
    policy_slot: u8,
    yields: Yields,
    foreign_continent_gold: f64,
    building_yields: Yields,
}

pub(crate) struct CachedDistrictAdj {
    district_family: Vec<Option<Name>>,
    district_info: Vec<CachedDistrictInfo>,
    any_district_has_building_yields: bool,
    rules_by_district: Vec<Option<Box<[CompactAdjacencyRule]>>>,
    multi_yields: Vec<Yields>,
    feature_natural_wonder: Vec<bool>,
    feature_tag: Vec<u8>,
    resource_class: Vec<u8>,
    terrain_water: Vec<bool>,
    policy_adj_pct: Vec<[f64; 6]>,
    /// Indexed by `rules.beliefs.pantheon` position (`player_fast.pantheon_idx`):
    /// amounts matching `PANTHEON_HOLY_SITE_ADJACENCY` order.
    pantheon_holy_site_adj: Vec<Option<[f64; 3]>>,
    /// Indexed by building `Name::id()`: `holy_site_woods_adj` effect amount.
    building_holy_site_woods_adj: Vec<f64>,
}

impl CachedDistrictAdj {
    pub(in crate::game) const RES_STRATEGIC: u8 = 1;
    pub(in crate::game) const RES_LUXURY: u8 = 2;
    pub(in crate::game) const FEAT_FOREST: u8 = 1;
    pub(in crate::game) const FEAT_JUNGLE: u8 = 2;
    pub(in crate::game) const FEAT_REEF: u8 = 3;
    pub(in crate::game) const FEAT_GEOTHERMAL: u8 = 4;
    pub(in crate::game) const FEAT_GBR: u8 = 5;
    pub(in crate::game) const FEAT_PAMUKKALE: u8 = 6;
    pub(in crate::game) const FEAT_NATURAL_WONDER: u8 = 7;
    pub(in crate::game) const FEAT_NW_BIT: u8 = 0x80;

    fn build(rules: &crate::rules::Rules) -> Self {
        let adj_names = AdjacencyNames::get();
        let mut district_family: Vec<Option<Name>> = Vec::new();
        let mut district_info: Vec<CachedDistrictInfo> = Vec::new();
        let mut any_district_has_building_yields = false;
        let mut rules_by_district: Vec<Option<Box<[CompactAdjacencyRule]>>> = Vec::new();
        let mut multi_yields: Vec<Yields> = Vec::new();
        for (&dname, spec) in &rules.districts {
            let id = dname.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
            }
            if id >= district_info.len() {
                district_info.resize(id + 1, CachedDistrictInfo::default());
            }
            let mut cur = dname;
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(cur).and_then(|s| s.replaces)
                else {
                    break;
                };
                cur = parent;
            }
            district_family[id] = Some(cur);

            let foreign_continent_gold = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get("foreign_continent_gold")
                    .copied()
                    .unwrap_or(0.0)
            };
            let building_yields = if spec.effects.is_empty() {
                Yields::default()
            } else {
                Yields {
                    food: spec.effects.get("building_food").copied().unwrap_or(0.0),
                    production: spec
                        .effects
                        .get("building_production")
                        .copied()
                        .unwrap_or(0.0),
                    gold: spec.effects.get("building_gold").copied().unwrap_or(0.0),
                    science: spec.effects.get("building_science").copied().unwrap_or(0.0),
                    culture: spec.effects.get("building_culture").copied().unwrap_or(0.0),
                    faith: spec.effects.get("building_faith").copied().unwrap_or(0.0),
                }
            };
            let has_building_yields = building_yields != Yields::default();
            any_district_has_building_yields |= has_building_yields;
            let policy_slot = if cur == adj_names.campus {
                0
            } else if cur == adj_names.holy_site {
                1
            } else if cur == adj_names.commercial_hub {
                2
            } else if cur == adj_names.harbor {
                3
            } else if cur == adj_names.theater_square {
                4
            } else if cur == adj_names.industrial_zone {
                5
            } else {
                u8::MAX
            };
            district_info[id] = CachedDistrictInfo {
                present: true,
                has_adjacency: !spec.adjacency.is_empty(),
                specialty: spec.specialty,
                has_building_yields,
                policy_slot,
                yields: spec.yields,
                foreign_continent_gold,
                building_yields,
            };

            if !spec.adjacency.is_empty() {
                if id >= rules_by_district.len() {
                    rules_by_district.resize(id + 1, None);
                }
                let kinds = rules.district_adjacency_counts.get_interned(dname);
                let mut compact = Vec::with_capacity(spec.adjacency.len());
                for (index, (key, &bonus)) in spec.adjacency.iter().enumerate() {
                    let kind = kinds
                        .and_then(|k| k.get(index).copied())
                        .unwrap_or_else(|| rules.adjacency_count_of(key));
                    compact.push(CompactAdjacencyRule::from_bonus(
                        kind,
                        bonus,
                        &mut multi_yields,
                    ));
                }
                rules_by_district[id] = Some(compact.into_boxed_slice());
            }
        }
        let mut feature_natural_wonder: Vec<bool> = Vec::new();
        let mut feature_tag: Vec<u8> = Vec::new();
        for (&fname, spec) in &rules.features {
            let id = fname.id() as usize;
            if spec.natural_wonder {
                if id >= feature_natural_wonder.len() {
                    feature_natural_wonder.resize(id + 1, false);
                }
                feature_natural_wonder[id] = true;
            }
            let tag = if fname == adj_names.forest {
                Self::FEAT_FOREST
            } else if fname == adj_names.jungle {
                Self::FEAT_JUNGLE
            } else if fname == adj_names.reef {
                Self::FEAT_REEF
            } else if fname == adj_names.great_barrier_reef {
                Self::FEAT_GBR
                    | if spec.natural_wonder {
                        Self::FEAT_NW_BIT
                    } else {
                        0
                    }
            } else if fname == adj_names.geothermal_fissure {
                Self::FEAT_GEOTHERMAL
            } else if fname == adj_names.pamukkale {
                Self::FEAT_PAMUKKALE
                    | if spec.natural_wonder {
                        Self::FEAT_NW_BIT
                    } else {
                        0
                    }
            } else if spec.natural_wonder
                && fname != adj_names.marsh
                && fname != adj_names.floodplains
                && fname != adj_names.ice
                && fname != adj_names.oasis
            {
                Self::FEAT_NATURAL_WONDER | Self::FEAT_NW_BIT
            } else {
                0
            };
            if tag != 0 {
                if id >= feature_tag.len() {
                    feature_tag.resize(id + 1, 0);
                }
                feature_tag[id] = tag;
            }
        }
        let mut resource_class: Vec<u8> = Vec::new();
        for (&rname, spec) in &rules.resources {
            let tag = if spec.class == "strategic" {
                Self::RES_STRATEGIC
            } else if spec.class == "luxury" {
                Self::RES_LUXURY
            } else {
                0
            };
            if tag != 0 {
                let id = rname.id() as usize;
                if id >= resource_class.len() {
                    resource_class.resize(id + 1, 0);
                }
                resource_class[id] = tag;
            }
        }
        let mut terrain_water: Vec<bool> = Vec::new();
        for (&tname, spec) in &rules.terrains {
            if spec.water {
                let id = tname.id() as usize;
                if id >= terrain_water.len() {
                    terrain_water.resize(id + 1, false);
                }
                terrain_water[id] = true;
            }
        }
        let adj_keys = [
            adj_names.campus_adj_pct,
            adj_names.holy_site_adj_pct,
            adj_names.commercial_hub_adj_pct,
            adj_names.harbor_adj_pct,
            adj_names.theater_square_adj_pct,
            adj_names.industrial_zone_adj_pct,
        ];
        let mut policy_adj_pct: Vec<[f64; 6]> = Vec::new();
        for (&pname, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let mut row = [0.0; 6];
            let mut any = false;
            for (slot, &key) in adj_keys.iter().enumerate() {
                if let Some(val) = spec.effects.get_name(key) {
                    if val != 0.0 {
                        row[slot] = val;
                        any = true;
                    }
                }
            }
            if any {
                let id = pname.id() as usize;
                if id >= policy_adj_pct.len() {
                    policy_adj_pct.resize(id + 1, [0.0; 6]);
                }
                policy_adj_pct[id] = row;
            }
        }
        let mut pantheon_holy_site_adj: Vec<Option<[f64; 3]>> =
            Vec::with_capacity(rules.beliefs.pantheon.len());
        let hs_entries = pantheon_holy_site_entries();
        for (_, spec) in &rules.beliefs.pantheon {
            if spec.effects.is_empty() {
                pantheon_holy_site_adj.push(None);
                continue;
            }
            let row = [
                spec.effects.get_name(hs_entries[0].1).unwrap_or(0.0),
                spec.effects.get_name(hs_entries[1].1).unwrap_or(0.0),
                spec.effects.get_name(hs_entries[2].1).unwrap_or(0.0),
            ];
            pantheon_holy_site_adj.push(row.iter().any(|&v| v != 0.0).then_some(row));
        }
        let mut building_holy_site_woods_adj: Vec<f64> = Vec::new();
        for (&bname, spec) in &rules.buildings {
            if spec.effects.is_empty() {
                continue;
            }
            if let Some(val) = spec.effects.get_name(adj_names.holy_site_woods_adj) {
                if val != 0.0 {
                    let id = bname.id() as usize;
                    if id >= building_holy_site_woods_adj.len() {
                        building_holy_site_woods_adj.resize(id + 1, 0.0);
                    }
                    building_holy_site_woods_adj[id] = val;
                }
            }
        }
        Self {
            district_family,
            district_info,
            any_district_has_building_yields,
            rules_by_district,
            multi_yields,
            feature_natural_wonder,
            feature_tag,
            resource_class,
            terrain_water,
            policy_adj_pct,
            pantheon_holy_site_adj,
            building_holy_site_woods_adj,
        }
    }

    #[inline]
    fn info(&self, district: Name) -> Option<CachedDistrictInfo> {
        self.district_info
            .get(district.id() as usize)
            .copied()
            .filter(|info| info.present)
    }

    #[inline]
    fn policy_adj_sum(&self, policies: &BTreeSet<Name>, slot: usize) -> f64 {
        if self.policy_adj_pct.is_empty() || policies.is_empty() {
            return 0.0;
        }
        let mut sum = 0.0;
        for &p in policies {
            if let Some(row) = self.policy_adj_pct.get(p.id() as usize) {
                sum += row[slot];
            }
        }
        sum
    }

    #[inline]
    pub(in crate::game) fn family(&self, district: Name) -> Name {
        self.district_family
            .get(district.id() as usize)
            .copied()
            .flatten()
            .unwrap_or(district)
    }

    #[inline]
    pub(in crate::game) fn feature_tag(&self, feature: Name) -> u8 {
        self.feature_tag
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(0)
    }

    #[inline]
    pub(in crate::game) fn is_natural_wonder(&self, feature: Name) -> bool {
        self.feature_natural_wonder
            .get(feature.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    pub(in crate::game) fn is_water_terrain(&self, terrain: Name) -> bool {
        self.terrain_water
            .get(terrain.id() as usize)
            .copied()
            .unwrap_or(false)
    }

    #[inline]
    pub(in crate::game) fn resource_tag(&self, resource: Name) -> u8 {
        self.resource_class
            .get(resource.id() as usize)
            .copied()
            .unwrap_or(0)
    }
}

#[inline]
pub(in crate::game) fn with_district_adj_cache<R>(
    rules: &Arc<crate::rules::Rules>,
    f: impl FnOnce(Option<&CachedDistrictAdj>) -> R,
) -> R {
    // Only cache shared `Arc<Rules>` instances so any test mutating a unique
    // `Arc<Rules>` in place via `Arc::make_mut` never observes stale entries.
    if Arc::strong_count(rules) <= 1 {
        return f(None);
    }
    f(Some(
        rules
            .district_adj_cache
            .get_or_init(|| CachedDistrictAdj::build(rules)),
    ))
}

#[inline]
fn pantheon_holy_site_entries() -> &'static [(&'static str, Name, Name); 3] {
    static ENTRIES: OnceLock<[(&'static str, Name, Name); 3]> = OnceLock::new();
    ENTRIES.get_or_init(|| {
        PANTHEON_HOLY_SITE_ADJACENCY
            .map(|(effect, plot)| (plot, Name::new(effect), Name::new(plot)))
    })
}

impl Game {
    pub(in crate::game) fn city_defense_district_count(&self, city: &City) -> usize {
        let preserve = crate::name!("preserve");
        let aqueduct = crate::name!("aqueduct");
        let canal = crate::name!("canal");
        let dam = crate::name!("dam");
        city.districts
            .iter()
            .filter(|(district, position)| {
                self.district_is_active(city, district, **position) && {
                    let family = self.district_family(**district);
                    family != preserve && family != aqueduct && family != canal && family != dam
                }
            })
            .count()
    }

    pub(in crate::game) fn district_strength_from_health(
        &self,
        cid: u32,
        pos: Pos,
        hp: i32,
        wall_hp: i32,
    ) -> f64 {
        let city = &self.cities[&cid];
        let strongest_built = self.players[city.owner]
            .counters
            .get("strongest_unit_built")
            .map(|value| *value as f64)
            .unwrap_or_else(|| {
                self.units
                    .values()
                    .filter(|unit| unit.owner == city.owner)
                    .map(|unit| self.rules.units[unit.kind].strength)
                    .fold(20.0, f64::max)
            });
        let mut strength = (strongest_built - 10.0).max(10.0);
        if wall_hp > 0 && !city.buildings.is_empty() {
            strength += 3.0
                * city
                    .buildings
                    .iter()
                    .filter(|building| self.rules.buildings[building].outer_defense > 0)
                    .count() as f64;
        }
        strength += 2.0 * self.city_defense_district_count(city) as f64;
        strength += self.tile_defense_bonus(pos);
        if self.city_has_palace(city) {
            strength += 3.0;
        }
        strength += self.policy_effect(city.owner, crate::name!("city_defense"));
        strength += self.city_state_envoy_strength(city.owner);
        let damaged = (10.0 - hp.clamp(0, 100) as f64 / 10.0).round();
        (strength - damaged).max(0.0)
    }

    pub(in crate::game) fn district_under_siege(&self, owner: usize, position: Pos) -> bool {
        let Some(index) = self.map.tiles.index_of(position) else {
            return true;
        };
        let tiles = self.map.tiles.values().as_slice();
        for &neighbor_index in self.map.neighbor_indices(index).as_slice() {
            let neighbor_index = neighbor_index as usize;
            let tile = &tiles[neighbor_index];
            if !self.rules.is_passable(tile) {
                continue;
            }
            let occupied = self.occ.get_index(neighbor_index).iter().any(|id| {
                let unit = &self.units[id];
                unit.owner != owner
                    && self.rules.units[unit.kind].class == "military"
                    && self.is_at_war(owner, unit.owner)
            });
            if !occupied && !self.in_enemy_zoc(owner, tile.pos) {
                return false;
            }
        }
        true
    }

    #[inline]
    pub(crate) fn district_family(&self, district: impl AsName) -> Name {
        let mut current = district.as_name();
        // Stock replacements are one level deep. Following the full chain
        // makes modded replacements compose without scattered name lists.
        for _ in 0..self.rules.districts.len() {
            let Some(parent) = self
                .rules
                .districts
                .get_interned(current)
                .and_then(|spec| spec.replaces)
            else {
                break;
            };
            current = parent;
        }
        current
    }

    pub(in crate::game) fn district_is_family(
        &self,
        district: impl AsName,
        family: impl AsName,
    ) -> bool {
        // A district is trivially of its own family, and asking a city whether
        // it holds a Campus mostly means comparing "campus" with "campus".
        let (district, family) = (district.as_name(), family.as_name());
        district == family || self.district_family(district) == self.district_family(family)
    }

    pub fn city_has_district_family(&self, city: &City, family: impl AsName) -> bool {
        let family = family.as_name();
        if family == crate::name!("city_center") {
            return true;
        }
        city.districts
            .keys()
            .any(|district| self.district_is_family(district, family))
    }

    /// Completed specialty districts, including pillaged ones. They still
    /// occupy population slots and count toward development in `gene_screen`.
    pub fn city_specialty_district_count(&self, city: &City) -> usize {
        city.districts
            .keys()
            .filter(|district| self.rules.districts[district].specialty)
            .count()
    }

    /// Whether a policy with REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS
    /// would pay here. The one, two and three district bonuses require
    /// functioning districts, including the city's unique replacements.
    pub(crate) fn city_has_active_specialty_districts(&self, city: &City, minimum: usize) -> bool {
        city.districts
            .iter()
            .filter(|(district, position)| {
                self.rules.districts[district].specialty
                    && self.district_is_active(city, district, **position)
            })
            .take(minimum)
            .count()
            == minimum
    }

    pub(in crate::game) fn city_foundation_count(
        &self,
        city: &City,
        family: Option<Name>,
    ) -> usize {
        city.owned_tiles
            .iter()
            .filter_map(|position| self.map.tiles[position].district_foundation.as_ref())
            .filter(|foundation| {
                family.is_none_or(|family| self.district_is_family(foundation.district, family))
            })
            .count()
    }

    pub fn city_has_district_or_foundation_family(&self, city: &City, family: impl AsName) -> bool {
        let family = family.as_name();
        self.city_has_district_family(city, family)
            || self.city_foundation_count(city, Some(family)) > 0
    }

    pub(in crate::game) fn district_is_active(
        &self,
        city: &City,
        district: impl AsName,
        position: Pos,
    ) -> bool {
        !self.map.tiles[&position].pillaged
            // Resolve the family only when the city-wide encampment flag
            // could disable it. Yield and upkeep queries ask this for every
            // district/building, almost always with the flag clear.
            && !(city.encampment_pillaged
                && self.district_is_family(district, crate::name!("encampment")))
    }

    pub(in crate::game) fn city_has_active_district_family(
        &self,
        city: &City,
        family: impl AsName,
    ) -> bool {
        let family = family.as_name();
        if family == crate::name!("city_center") {
            return true;
        }
        city.districts.iter().any(|(district, position)| {
            self.district_is_family(district, family)
                && self.district_is_active(city, district, *position)
        })
    }

    pub(in crate::game) fn city_district_effect(&self, city: &City, effect: &str) -> f64 {
        if !self.rules.effect_index.districts(effect) {
            return 0.0;
        }
        city.districts
            .iter()
            .filter(|(district, position)| self.district_is_active(city, district, **position))
            .map(|(district, _)| {
                self.rules.districts[district]
                    .effects
                    .get(effect)
                    .copied()
                    .unwrap_or(0.0)
            })
            .sum()
    }

    #[cfg(test)]
    pub(in crate::game) fn district_building_yields(&self, city: &City, building: &str) -> Yields {
        self.district_building_yields_for_spec(city, &self.rules.buildings[building])
    }

    pub(in crate::game) fn district_building_yields_for_family(
        &self,
        city: &City,
        family: Name,
    ) -> Yields {
        if family == crate::name!("city_center") || city.districts.is_empty() {
            return Yields::default();
        }
        with_district_adj_cache(&self.rules, |cache| {
            if let Some(c) = cache {
                if !c.any_district_has_building_yields {
                    return Yields::default();
                }
                let wanted = c.family(family);
                let Some((district, position)) = city
                    .districts
                    .iter()
                    .find(|(district, _)| c.family(**district) == wanted)
                else {
                    return Yields::default();
                };
                if let Some(info) = c.info(*district) {
                    if !info.has_building_yields {
                        return Yields::default();
                    }
                    if !self.district_is_active(city, *district, *position) {
                        return Yields::default();
                    }
                    return info.building_yields;
                }
            }
            let Some((district, position)) = city
                .districts
                .iter()
                .find(|(district, _)| self.district_is_family(*district, family))
            else {
                return Yields::default();
            };
            if !self.district_is_active(city, *district, *position) {
                return Yields::default();
            }
            let effects = &self.rules.districts[*district].effects;
            if effects.is_empty() {
                return Yields::default();
            }
            Yields {
                food: effects.get("building_food").copied().unwrap_or(0.0),
                production: effects.get("building_production").copied().unwrap_or(0.0),
                gold: effects.get("building_gold").copied().unwrap_or(0.0),
                science: effects.get("building_science").copied().unwrap_or(0.0),
                culture: effects.get("building_culture").copied().unwrap_or(0.0),
                faith: effects.get("building_faith").copied().unwrap_or(0.0),
            }
        })
    }

    pub(in crate::game) fn district_building_yields_for_spec(
        &self,
        city: &City,
        building: &crate::rules::BuildingSpec,
    ) -> Yields {
        let Some(family) = building.district else {
            return Yields::default();
        };
        self.district_building_yields_for_family(city, family)
    }

    pub(crate) fn city_district_family_position(
        &self,
        city: &City,
        family: impl AsName,
    ) -> Option<Pos> {
        city.districts.iter().find_map(|(district, position)| {
            self.district_is_family(district, family)
                .then_some(*position)
        })
    }

    pub(in crate::game) fn city_active_district_family_position(
        &self,
        city: &City,
        family: impl AsName,
    ) -> Option<Pos> {
        city.districts.iter().find_map(|(district, position)| {
            (self.district_is_family(district, family)
                && self.district_is_active(city, district, *position))
            .then_some(*position)
        })
    }

    pub(crate) fn district_housing(&self, district: &str, position: Pos) -> f64 {
        let river_goddess =
            self.pantheon_river_holy_site(district, position, "river_holy_site_housing");
        let spec = &self.rules.districts[district];
        self.district_housing_with_spec(spec, position, river_goddess)
    }

    pub(in crate::game) fn district_housing_for_family(
        &self,
        district: Name,
        family: Name,
        position: Pos,
    ) -> f64 {
        let river_goddess = self.pantheon_river_holy_site_by_family(
            family,
            position,
            crate::name!("river_holy_site_housing"),
        );
        let spec = &self.rules.districts[district];
        self.district_housing_with_spec(spec, position, river_goddess)
    }

    #[inline]
    fn district_housing_with_spec(
        &self,
        spec: &crate::rules::DistrictSpec,
        position: Pos,
        river_goddess: f64,
    ) -> f64 {
        let Some(maximum) = (!spec.effects.is_empty())
            .then(|| spec.effects.get("appeal_housing_max").copied())
            .flatten()
        else {
            return spec.housing + river_goddess;
        };
        let appeal = self.tile_appeal(position);
        let dynamic: f64 = if maximum >= 6.0 {
            match appeal {
                4.. => 6.0,
                2..=3 => 5.0,
                0..=1 => 4.0,
                -2..=-1 => 3.0,
                _ => 2.0,
            }
        } else {
            match appeal {
                4.. => 3.0,
                2..=3 => 2.0,
                0..=1 => 1.0,
                _ => 0.0,
            }
        };
        spec.housing + dynamic.min(maximum) + river_goddess
    }

    pub(crate) fn district_amenity(&self, district: &str, position: Pos) -> f64 {
        let river_goddess =
            self.pantheon_river_holy_site(district, position, "river_holy_site_amenities");
        let spec = &self.rules.districts[district];
        self.district_amenity_with_spec(spec, position, river_goddess)
    }

    pub(in crate::game) fn district_amenity_for_family(
        &self,
        district: Name,
        family: Name,
        position: Pos,
    ) -> f64 {
        let river_goddess = self.pantheon_river_holy_site_by_family(
            family,
            position,
            crate::name!("river_holy_site_amenities"),
        );
        let spec = &self.rules.districts[district];
        self.district_amenity_with_spec(spec, position, river_goddess)
    }

    #[inline]
    fn district_amenity_with_spec(
        &self,
        spec: &crate::rules::DistrictSpec,
        position: Pos,
        river_goddess: f64,
    ) -> f64 {
        let geothermal = if spec.effects.is_empty() {
            0.0
        } else {
            spec.effects
                .get("geothermal_amenity")
                .copied()
                .unwrap_or(0.0)
        };
        let has_geothermal = geothermal > 0.0
            && self.map.tiles.index_of(position).is_some_and(|index| {
                let tiles = self.map.tiles.values().as_slice();
                let fissure = crate::name!("geothermal_fissure");
                let fallback_nbrs;
                let nbrs = match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[index].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                };
                nbrs.iter()
                    .any(|&neighbor_index| tiles[neighbor_index as usize].feature == Some(fissure))
            });
        spec.amenity + river_goddess + if has_geothermal { geothermal } else { 0.0 }
    }

    pub fn district_yields(&self, dname: impl AsName, dpos: Pos) -> Yields {
        let dname = dname.as_name();
        if self.query_memo.keeps_rival_yields.get() {
            if let Some(index) = self.map.tiles.index_of(dpos) {
                let tile = &self.map.tiles.values().as_slice()[index];
                if !tile.pillaged && tile.district == Some(dname) {
                    if let Some(cid) = tile.owner_city {
                        if let Some(city) = self.cities.get(&cid) {
                            let encampment_disabled = city.encampment_pillaged
                                && self.district_is_family(dname, crate::name!("encampment"));
                            if !encampment_disabled {
                                if let Some(kept) =
                                    self.kept_district_yields(city.owner, cid, dname, dpos)
                                {
                                    return kept;
                                }
                                let ys = crate::game::remembered(
                                    &self.query_memo.district_yields,
                                    (dname, dpos),
                                    || {
                                        self.district_yields_uncached_at(
                                            dname,
                                            dpos,
                                            Some((index, Some(city))),
                                        )
                                    },
                                );
                                self.keep_district_yields(city.owner, cid, dname, dpos, ys);
                                return ys;
                            }
                        }
                    }
                }
            }
        }
        crate::game::remembered(&self.query_memo.district_yields, (dname, dpos), || {
            self.district_yields_uncached(dname, dpos)
        })
    }

    pub(super) fn district_yields_for_city(
        &self,
        city: &City,
        dname: Name,
        dpos: Pos,
        index: Option<usize>,
    ) -> Yields {
        let idx_opt = index.or_else(|| self.map.tiles.index_of(dpos));
        if let Some(idx) = idx_opt {
            let tile = &self.map.tiles.values().as_slice()[idx];
            if tile.owner_city == Some(city.id) {
                if self.query_memo.keeps_rival_yields.get()
                    && !tile.pillaged
                    && tile.district == Some(dname)
                {
                    let encampment_disabled = city.encampment_pillaged
                        && self.district_is_family(dname, crate::name!("encampment"));
                    if !encampment_disabled {
                        if let Some(kept) =
                            self.kept_district_yields(city.owner, city.id, dname, dpos)
                        {
                            return kept;
                        }
                        let ys = crate::game::remembered(
                            &self.query_memo.district_yields,
                            (dname, dpos),
                            || {
                                self.district_yields_uncached_at(
                                    dname,
                                    dpos,
                                    Some((idx, Some(city))),
                                )
                            },
                        );
                        self.keep_district_yields(city.owner, city.id, dname, dpos, ys);
                        return ys;
                    }
                }
                return crate::game::remembered(
                    &self.query_memo.district_yields,
                    (dname, dpos),
                    || self.district_yields_uncached_at(dname, dpos, Some((idx, Some(city)))),
                );
            }
        }
        self.district_yields(dname, dpos)
    }

    #[inline]
    fn district_neighbors_at(
        &self,
        dpos: Pos,
    ) -> (
        Option<&crate::world::Tile>,
        [Option<&crate::world::Tile>; 6],
    ) {
        let mut neighbors = [None; 6];
        let Some(index) = self.map.tiles.index_of(dpos) else {
            return (None, neighbors);
        };
        let tiles = self.map.tiles.values().as_slice();
        let fallback_nbrs;
        let nbr_slice = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        for (slot, &neighbor_index) in nbr_slice.iter().enumerate() {
            neighbors[slot] = Some(&tiles[neighbor_index as usize]);
        }
        (Some(&tiles[index]), neighbors)
    }

    #[inline]
    fn district_family_from_spec(&self, dname: Name, spec: &crate::rules::DistrictSpec) -> Name {
        match spec.replaces {
            Some(parent) => self.district_family(parent),
            None => dname,
        }
    }

    pub(super) fn district_yields_uncached(&self, dname: Name, dpos: Pos) -> Yields {
        self.district_yields_uncached_at(dname, dpos, None)
    }

    #[inline]
    fn district_tile_is_coast_or_lake(&self, index: usize, tiles: &[crate::world::Tile]) -> bool {
        let names = AdjacencyNames::get();
        let center_t = tiles[index].terrain;
        if center_t == names.coast || center_t == names.lake {
            return true;
        }
        let fallback_nbrs;
        let nbrs = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        nbrs.iter().any(|&ni| {
            let t = tiles[ni as usize].terrain;
            t == names.coast || t == names.lake
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn district_yield_owner_sig(
        &self,
        dname: Name,
        dpos: Pos,
        index: usize,
        tiles: &[crate::world::Tile],
        owner_city: Option<&City>,
        cache: &CachedDistrictAdj,
        precomputed_cs: Option<(bool, bool)>,
    ) -> u64 {
        let Some(city) = owner_city else {
            return 0;
        };
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let pid = city.owner;
        let player = &self.players[pid];
        let names = AdjacencyNames::get();
        let family = cache.family(dname);
        let info = cache.info(dname);
        let gaul = player.civ == "Gaul";
        // Nan Madol only grants +2 Culture to districts on or adjacent to coast/lake.
        let has_nan_madol = match precomputed_cs {
            Some((nm, _)) => nm,
            None => {
                self.player_can_have_cs_bonus(pid)
                    && self.grants_city_state_unique_bonus(pid, "Nan Madol")
            }
        };
        let nan_madol = has_nan_madol && self.district_tile_is_coast_or_lake(index, tiles);
        let foreign_gold_on = info.is_some_and(|i| i.foreign_continent_gold != 0.0)
            && self.on_foreign_continent(pid, dpos);
        let mut h = (u64::from(city.id) << 16)
            ^ (pid as u64)
            ^ (u64::from(city.encampment_pillaged) << 48)
            ^ (u64::from(gaul) << 49)
            ^ (u64::from(nan_madol) << 50)
            ^ (u64::from(foreign_gold_on) << 51);
        if info.is_none_or(|i| i.has_adjacency) {
            let slot = match info {
                Some(i) if i.policy_slot != u8::MAX => i.policy_slot as usize,
                Some(_) => usize::MAX,
                None if family == names.campus => 0,
                None if family == names.holy_site => 1,
                None if family == names.commercial_hub => 2,
                None if family == names.harbor => 3,
                None if family == names.theater_square => 4,
                None if family == names.industrial_zone => 5,
                None => usize::MAX,
            };
            let policy_pct =
                if slot != usize::MAX && player.anarchy_turns == 0 && !player.policies.is_empty() {
                    cache.policy_adj_sum(&player.policies, slot)
                } else {
                    0.0
                };
            h = (h ^ policy_pct.to_bits()).wrapping_mul(MUL);
            if slot == 1 {
                if let Some(pantheon) = player.pantheon.as_deref() {
                    if let Some((_, Some(p_idx))) = self.player_civ_and_pantheon_idx(pid) {
                        h = (h ^ ((p_idx as u64).wrapping_add(1))).wrapping_mul(MUL);
                    } else {
                        for &b in pantheon.as_bytes() {
                            h = (h ^ u64::from(b)).wrapping_mul(MUL);
                        }
                    }
                }
                if !city.buildings.is_empty() && !cache.building_holy_site_woods_adj.is_empty() {
                    let mut per_wood = 0.0;
                    for b in &city.buildings {
                        let v = cache
                            .building_holy_site_woods_adj
                            .get(b.id() as usize)
                            .copied()
                            .unwrap_or(0.0);
                        if v != 0.0
                            && !city.pillaged_buildings.contains(b)
                            && self.building_district_is_active(city, b)
                        {
                            per_wood += v;
                        }
                    }
                    h = (h ^ per_wood.to_bits()).wrapping_mul(MUL);
                }
            } else if slot == 2 || slot == 4 || slot == 5 {
                let mtn_wonder = self.cities.player_has_any_wonder(pid)
                    && self.empire_wonder_effect(pid, names.mountain_wonder_adj) > 0.0;
                h = (h ^ u64::from(mtn_wonder)).wrapping_mul(MUL);
            }
            if (slot == 2 || slot == 3)
                && !player.governor_roster.is_empty()
                && player
                    .governor_roster
                    .values()
                    .any(|s| s.city == Some(city.id))
            {
                let gov_pct = self.governor_effect(pid, city.id, names.commercial_harbor_adj_pct);
                let gov_bits = if gov_pct == 0.0 { 0 } else { gov_pct.to_bits() };
                h = (h ^ gov_bits).wrapping_mul(MUL);
            }
            if slot == 4
                && match precomputed_cs {
                    Some((_, vl)) => vl,
                    None => {
                        !player.alliances.is_empty()
                            && self.grants_city_state_unique_bonus(pid, "Vilnius")
                    }
                }
            {
                h = (h ^ (self.highest_active_alliance_level(pid) as u64).wrapping_add(1))
                    .wrapping_mul(MUL);
            }
        }
        (h ^ (h >> 29)) | 1
    }

    fn district_yields_uncached_at(
        &self,
        dname: Name,
        dpos: Pos,
        known: Option<(usize, Option<&City>)>,
    ) -> Yields {
        let tiles = self.map.tiles.values().as_slice();
        let (index, owner_city) = match known {
            Some((index, owner_city)) => (index, owner_city),
            None => {
                let Some(index) = self.map.tiles.index_of(dpos) else {
                    return with_district_adj_cache(&self.rules, |cache| {
                        cache
                            .and_then(|c| c.info(dname))
                            .map_or_else(|| self.rules.districts[dname].yields, |info| info.yields)
                    });
                };
                let owner_city = tiles[index]
                    .owner_city
                    .and_then(|city_id| self.cities.get(&city_id));
                (index, owner_city)
            }
        };
        let cur_state_id = self.map.tiles.state_id();
        let can_cache = cur_state_id != 0
            && Arc::strong_count(&self.rules) > 1
            && !self.query_memo.policy_reads_on.get()
            && owner_city.is_none_or(|c| self.players[c.owner].attached_modifiers.is_empty());
        if can_cache {
            let set_idx = district_yield_set_index(index, dname);
            let rules_ptr = Arc::as_ptr(&self.rules) as usize;
            let slot_ptr = Arc::as_ptr(self.map.tiles.slot_arc()) as usize;
            let is_stored_owner = owner_city
                .is_none_or(|c| self.cities.get(&c.id).is_some_and(|s| std::ptr::eq(s, c)));
            let cities_owners_arc = (is_stored_owner && self.active_congress_effects.is_empty())
                .then(|| self.cities.dense_owners())
                .flatten();
            let (early_no_owner_yields, has_policy_adj, is_theater_square) =
                with_district_adj_cache(&self.rules, |cache| {
                    match cache.and_then(|c| c.info(dname)) {
                        Some(info) => {
                            if owner_city.is_none() && !info.has_adjacency {
                                (Some(info.yields), false, false)
                            } else {
                                (
                                    None,
                                    info.has_adjacency && info.policy_slot != u8::MAX,
                                    info.has_adjacency && info.policy_slot == 4,
                                )
                            }
                        }
                        None => (None, true, true),
                    }
                });
            if let Some(ys) = early_no_owner_yields {
                return ys;
            }
            let mut precomputed_cs: Option<(bool, bool)> = None;
            let fast_stamp = cities_owners_arc.as_ref().map(|co_arc| {
                let (owner_player_ptr, owner_seat_epoch, owner_policies_sig, cs_bits) =
                    if let Some(c) = owner_city {
                        let pid = c.owner;
                        let (p_arc, seat_ep) = &self.players.0[pid];
                        let can_cs = self.player_can_have_cs_bonus(pid);
                        let nan_madol =
                            can_cs && self.grants_city_state_unique_bonus(pid, "Nan Madol");
                        let vilnius = is_theater_square
                            && can_cs
                            && !p_arc.alliances.is_empty()
                            && self.grants_city_state_unique_bonus(pid, "Vilnius");
                        precomputed_cs = Some((nan_madol, vilnius));
                        let policies_sig = if has_policy_adj
                            && p_arc.anarchy_turns == 0
                            && !p_arc.policies.is_empty()
                        {
                            hash_district_policies(&p_arc.policies)
                        } else {
                            0
                        };
                        (
                            Arc::as_ptr(p_arc) as usize,
                            *seat_ep,
                            policies_sig,
                            u8::from(nan_madol) | (u8::from(vilnius) << 1),
                        )
                    } else {
                        (0, 0, 0, 0)
                    };
                DistrictYieldFastStamp {
                    rules_ptr,
                    slot_ptr,
                    topology: self.map.topology,
                    has_sphere: self.map.sphere().is_some(),
                    dname,
                    index,
                    owner_city_id: owner_city.map_or(u32::MAX, |c| c.id),
                    cities_owners_ptr: Arc::as_ptr(co_arc) as usize,
                    owner_player_ptr,
                    owner_seat_epoch,
                    owner_policies_sig,
                    cs_bits,
                    turn: self.turn,
                }
            });
            let make_fast_pinned = |fs: DistrictYieldFastStamp| -> DistrictYieldFastPinned {
                DistrictYieldFastPinned {
                    stamp: fs,
                    tiles_state_id: cur_state_id,
                    cities_owners_weak: Arc::downgrade(
                        cities_owners_arc
                            .as_ref()
                            .expect("fast_stamp requires cities_owners_arc"),
                    ),
                    owner_player_weak: owner_city
                        .map(|c| Arc::downgrade(&self.players.0[c.owner].0)),
                }
            };
            if let Some(fs) = fast_stamp {
                let fast_hit = DISTRICT_YIELDS_BOARD_CACHE.with(|cell| {
                    let mut sets = cell.borrow_mut();
                    let set = &mut sets[set_idx];
                    for w in 0..set.ways.len() {
                        if let Some(slot) = set.ways[w].as_ref() {
                            if let Some(pinned) = slot.fast_stamp.as_ref() {
                                if pinned.tiles_state_id == cur_state_id
                                    && pinned.stamp.index == index
                                    && pinned.stamp.dname == dname
                                    && pinned.stamp == fs
                                    && slot.rules_weak.strong_count() > 0
                                    && pinned.cities_owners_weak.strong_count() > 0
                                    && pinned
                                        .owner_player_weak
                                        .as_ref()
                                        .is_none_or(|wk| wk.strong_count() > 0)
                                {
                                    let y = slot.yields;
                                    let stamp = set.tick();
                                    if let Some(s) = set.ways[w].as_mut() {
                                        s.last_use = stamp;
                                    }
                                    if w != 0 {
                                        set.ways.swap(0, w);
                                    }
                                    return Some(y);
                                }
                            }
                        }
                    }
                    None
                });
                if let Some(hit) = fast_hit {
                    if district_yields_audit_enabled() {
                        let fresh =
                            self.district_yields_compute_at(dname, dpos, index, owner_city, tiles);
                        assert_eq!(
                            hit, fresh,
                            "CIVVIS_DISTRICT_YIELDS_AUDIT: stale fast cached district yield for {dname} at {dpos:?}"
                        );
                    }
                    return hit;
                }
            }
            let (has_adjacency, owner_sig) = with_district_adj_cache(&self.rules, |cache| {
                let c = cache.expect("shared Arc<Rules> caches district adj");
                let has_adj = c.info(dname).is_none_or(|i| i.has_adjacency);
                (
                    has_adj,
                    self.district_yield_owner_sig(
                        dname,
                        dpos,
                        index,
                        tiles,
                        owner_city,
                        c,
                        precomputed_cs,
                    ),
                )
            });
            let fallback_nbrs;
            let nbrs: &[u32] = if has_adjacency {
                match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[index].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                }
            } else {
                &[]
            };
            // Capture the exact local city-center / neighboring-district owner
            // counts at `index`'s 6 neighbors so founding, capturing, or razing
            // distant cities elsewhere on the map never invalidates this cache.
            let nbr_city_bits = if has_adjacency {
                let tile_owner_city = tiles[index].owner_city;
                let owner = owner_city.map(|city| city.owner);
                let gaul = owner.is_some_and(|pid| self.players[pid].civ == "Gaul");
                let city_slots = self.city_by_pos.slots().as_slice();
                let mut city_centers = 0u8;
                let mut nearby_general = 0u8;
                for &ni_u32 in nbrs {
                    let ni = ni_u32 as usize;
                    let nb = &tiles[ni];
                    let center_cid = city_slots.get(ni).copied().filter(|&id| id != u32::MAX);
                    if center_cid.is_some() && nb.owner_city == center_cid {
                        city_centers += 1;
                    }
                    if !gaul {
                        let named = nb.district.is_some() && !nb.pillaged;
                        let cid = if named { nb.owner_city } else { center_cid };
                        if (named || cid.is_some())
                            && !owner.is_some_and(|pid| {
                                cid.is_some_and(|c| {
                                    Some(c) != tile_owner_city
                                        && self
                                            .cities
                                            .owner_of(c)
                                            .is_some_and(|other_owner| other_owner != pid)
                                })
                            })
                        {
                            nearby_general += 1;
                        }
                    }
                }
                (city_centers << 4) | nearby_general
            } else {
                0
            };
            let slot_key = DistrictYieldSlotKey {
                rules_ptr,
                slot_ptr,
                topology: self.map.topology,
                has_sphere: self.map.sphere().is_some(),
                nbr_city_bits,
                dname,
                index,
                owner_sig,
            };
            let mut computed_local_hash: Option<u64> = None;
            let cached = DISTRICT_YIELDS_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut has_key_match = false;
                // Pass 1: exact `tiles_state_id` (primary or cross-board secondary) hit.
                for w in 0..set.ways.len() {
                    if let Some(slot) = set.ways[w].as_ref() {
                        if slot.key == slot_key && slot.rules_weak.strong_count() > 0 {
                            has_key_match = true;
                            if slot.tiles_state_id == cur_state_id
                                || slot.secondary_tiles_state_id == cur_state_id
                            {
                                let y = slot.yields;
                                let stamp = set.tick();
                                if let Some(s) = set.ways[w].as_mut() {
                                    s.last_use = stamp;
                                    if let Some(fs) = fast_stamp {
                                        s.fast_stamp = Some(make_fast_pinned(fs));
                                    }
                                }
                                return Some(y);
                            }
                        }
                    }
                }
                if !has_key_match {
                    return None;
                }
                // Pass 2: Tier-2 distant-write reconciliation on the same board chain.
                // Test only the most recently used matching way whose write log connects
                // to `self.map.tiles`; any older same-chain entry has a superset of writes.
                let mut best_candidate: Option<(usize, u32, u64, bool)> = None;
                for (w, slot_opt) in set.ways.iter().enumerate() {
                    let Some(slot) = slot_opt.as_ref() else {
                        continue;
                    };
                    if slot.key != slot_key || slot.rules_weak.strong_count() == 0 {
                        continue;
                    }
                    if best_candidate.is_some_and(|(_, lu, _, _)| slot.last_use <= lu) {
                        continue;
                    }
                    if self
                        .map
                        .tiles
                        .single_writes_since_state(slot.tiles_state_id)
                        .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_candidate = Some((w, slot.last_use, slot.tiles_state_id, false));
                    } else if slot.secondary_tiles_state_id != 0
                        && self
                            .map
                            .tiles
                            .single_writes_since_state(slot.secondary_tiles_state_id)
                            .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_candidate =
                            Some((w, slot.last_use, slot.secondary_tiles_state_id, true));
                    }
                }
                if let Some((w, _, prev_state_id, is_secondary)) = best_candidate {
                    if let Some(written) = self.map.tiles.single_writes_since_state(prev_state_id) {
                        let clean = !has_adjacency
                            || written.iter().all(|&(_, _, pos_opt)| {
                                let Some(wp) = pos_opt else {
                                    return false;
                                };
                                if wp == dpos {
                                    return false;
                                }
                                let Some(wi) = self.map.tiles.index_of(wp) else {
                                    return false;
                                };
                                wi != index && !nbrs.contains(&(wi as u32))
                            });
                        if clean {
                            let stamp = set.tick();
                            let slot = set.ways[w].as_mut().expect("matched district slot");
                            if is_secondary {
                                slot.secondary_tiles_state_id = cur_state_id;
                            } else {
                                slot.tiles_state_id = cur_state_id;
                            }
                            if let Some(fs) = fast_stamp {
                                slot.fast_stamp = Some(make_fast_pinned(fs));
                            }
                            slot.last_use = stamp;
                            return Some(slot.yields);
                        }
                    }
                }
                // Pass 3: Cross-board 7-tile local hash match (`Game` <-> `player_decision_view`
                // and turn-to-turn candidate district plot scans).
                let local_hash = district_local_tiles_hash(tiles, index, nbrs, has_adjacency);
                computed_local_hash = Some(local_hash);
                for w in 0..set.ways.len() {
                    if let Some(slot) = set.ways[w].as_ref() {
                        if slot.key == slot_key
                            && slot.local_tiles_hash == local_hash
                            && slot.rules_weak.strong_count() > 0
                        {
                            let y = slot.yields;
                            let stamp = set.tick();
                            if let Some(s) = set.ways[w].as_mut() {
                                if s.tiles_state_id != cur_state_id {
                                    s.secondary_tiles_state_id = cur_state_id;
                                }
                                if let Some(fs) = fast_stamp {
                                    s.fast_stamp = Some(make_fast_pinned(fs));
                                }
                                s.last_use = stamp;
                            }
                            return Some(y);
                        }
                    }
                }
                None
            });
            if let Some(hit) = cached {
                if district_yields_audit_enabled() {
                    let fresh =
                        self.district_yields_compute_at(dname, dpos, index, owner_city, tiles);
                    assert_eq!(
                        hit, fresh,
                        "CIVVIS_DISTRICT_YIELDS_AUDIT: stale cached district yield for {dname} at {dpos:?}"
                    );
                }
                return hit;
            }
            let ys = self.district_yields_compute_at(dname, dpos, index, owner_city, tiles);
            let local_tiles_hash = computed_local_hash
                .unwrap_or_else(|| district_local_tiles_hash(tiles, index, nbrs, has_adjacency));
            DISTRICT_YIELDS_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                // Prefer an empty/dead way or a strictly older state on the same
                // board chain so authoritative `self` and redacted `view_0..view_N`
                // never clobber one another's cached entries.
                let mut target_way = None;
                let mut same_chain_way = None;
                let mut lru_way = 0usize;
                let mut lru_use = u32::MAX;
                for (w, s) in set.ways.iter().enumerate() {
                    match s {
                        None => {
                            target_way = Some(w);
                            break;
                        }
                        Some(e) if e.rules_weak.strong_count() == 0 => {
                            target_way = Some(w);
                            break;
                        }
                        Some(e) => {
                            if same_chain_way.is_none()
                                && e.key.index == index
                                && e.key.dname == dname
                                && e.key.rules_ptr == slot_key.rules_ptr
                                && e.tiles_state_id != cur_state_id
                                && self
                                    .map
                                    .tiles
                                    .single_writes_since_state(e.tiles_state_id)
                                    .is_some()
                            {
                                same_chain_way = Some(w);
                            }
                            if e.last_use < lru_use {
                                lru_use = e.last_use;
                                lru_way = w;
                            }
                        }
                    }
                }
                let victim = target_way.or(same_chain_way).unwrap_or(lru_way);
                let stamp = set.tick();
                set.ways[victim] = Some(DistrictYieldSlot {
                    key: slot_key,
                    rules_weak: Arc::downgrade(&self.rules),
                    tiles_state_id: cur_state_id,
                    secondary_tiles_state_id: 0,
                    local_tiles_hash,
                    yields: ys,
                    last_use: stamp,
                    fast_stamp: fast_stamp.map(make_fast_pinned),
                });
            });
            return ys;
        }
        self.district_yields_compute_at(dname, dpos, index, owner_city, tiles)
    }

    fn district_yields_compute_at(
        &self,
        dname: Name,
        dpos: Pos,
        index: usize,
        owner_city: Option<&City>,
        tiles: &[crate::world::Tile],
    ) -> Yields {
        with_district_adj_cache(&self.rules, |cache| {
            let cached_info = cache.and_then(|c| c.info(dname));
            let mut spec_opt: Option<&crate::rules::DistrictSpec> = None;
            let mut ys = match cached_info {
                Some(info) => info.yields,
                None => {
                    let s = &self.rules.districts[dname];
                    spec_opt = Some(s);
                    s.yields
                }
            };
            let tile = &tiles[index];
            let has_adjacency = match cached_info {
                Some(info) => info.has_adjacency,
                None => !spec_opt
                    .get_or_insert_with(|| &self.rules.districts[dname])
                    .adjacency
                    .is_empty(),
            };
            if !has_adjacency && owner_city.is_none() {
                return ys;
            }
            let names = AdjacencyNames::get();
            let mut coast_or_lake = tile.terrain == names.coast || tile.terrain == names.lake;
            if has_adjacency {
                let fallback_nbrs;
                let neighbor_indices = match self.map.cached_neighbor_indices() {
                    Some(adj) => adj[index].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(index);
                        fallback_nbrs.as_slice()
                    }
                };
                let mut neighbors = [None; 6];
                let owner = owner_city.map(|city| city.owner);
                let gaul = owner.is_some_and(|pid| self.players[pid].civ == "Gaul");
                let mut nearby = NeighborDistricts::default();
                let mut city_centers = 0usize;
                let mut summary = NeighborAdjacencySummary {
                    has_cached_counts: cache.is_some(),
                    ..NeighborAdjacencySummary::default()
                };
                for (slot, &neighbor_index) in neighbor_indices.iter().enumerate() {
                    let ni = neighbor_index as usize;
                    let nb = &tiles[ni];
                    neighbors[slot] = Some(nb);
                    if nb.terrain == names.mountain {
                        summary.mountains += 1;
                    } else if nb.terrain == names.coast || nb.terrain == names.lake {
                        coast_or_lake = true;
                    }
                    if let Some(feature) = nb.feature {
                        if let Some(c) = cache {
                            let tag = c.feature_tag(feature);
                            if tag != 0 {
                                match tag & 0x7F {
                                    CachedDistrictAdj::FEAT_FOREST => summary.forests += 1,
                                    CachedDistrictAdj::FEAT_JUNGLE => summary.jungles += 1,
                                    CachedDistrictAdj::FEAT_REEF => summary.reefs += 1,
                                    CachedDistrictAdj::FEAT_GEOTHERMAL => summary.geothermals += 1,
                                    CachedDistrictAdj::FEAT_GBR => {
                                        summary.reefs += 1;
                                        summary.gbrs += 1;
                                    }
                                    CachedDistrictAdj::FEAT_PAMUKKALE => {
                                        summary.pamukkales += 1;
                                    }
                                    _ => {}
                                }
                                if (tag & CachedDistrictAdj::FEAT_NW_BIT) != 0 {
                                    summary.natural_wonders += 1;
                                }
                            }
                        } else if feature == names.forest {
                            summary.forests += 1;
                        } else if feature == names.jungle {
                            summary.jungles += 1;
                        } else if feature == names.reef {
                            summary.reefs += 1;
                        } else if feature == names.great_barrier_reef {
                            summary.reefs += 1;
                            summary.gbrs += 1;
                            summary.has_possible_natural_wonder = true;
                        } else if feature == names.geothermal_fissure {
                            summary.geothermals += 1;
                        } else if feature == names.pamukkale {
                            summary.pamukkales += 1;
                            summary.has_possible_natural_wonder = true;
                        } else if feature != names.marsh
                            && feature != names.floodplains
                            && feature != names.ice
                            && feature != names.oasis
                        {
                            summary.has_possible_natural_wonder = true;
                        }
                    }
                    if nb.wonder.is_some() {
                        summary.wonders += 1;
                    }
                    if let Some(resource) = nb.resource {
                        summary.resources += 1;
                        if let Some(c) = cache {
                            if c.is_water_terrain(nb.terrain) {
                                summary.sea_resources += 1;
                            }
                            match c.resource_tag(resource) {
                                CachedDistrictAdj::RES_STRATEGIC => {
                                    summary.strategic_resources += 1;
                                }
                                CachedDistrictAdj::RES_LUXURY => {
                                    summary.luxury_resources += 1;
                                }
                                _ => {}
                            }
                        }
                    }
                    if let Some(imp) = nb.improvement {
                        summary.improvement_mask |= 1u64 << (imp.id() & 63);
                    }
                    let named = nb.district.is_some() && !nb.pillaged;
                    nearby.has_named |= named;
                    if nb.district.is_some() || nb.district_foundation.is_some() {
                        summary.has_district_or_foundation = true;
                        if let Some(c) = cache {
                            if named {
                                if let Some(district) = nb.district {
                                    let fam = c.family(district);
                                    summary.family_mask |= 1u64 << (fam.id() & 63);
                                }
                            }
                        }
                    }
                    if nb.owner_city.is_some() {
                        summary.has_owner_city = true;
                    }
                    let center_cid = self.city_by_pos.get_index(ni);
                    if center_cid.is_some() && nb.owner_city == center_cid {
                        city_centers += 1;
                    }
                    if !gaul {
                        let cid = if named { nb.owner_city } else { center_cid };
                        if (named || cid.is_some())
                            && !owner.is_some_and(|pid| {
                                cid.is_some_and(|c| {
                                    Some(c) != tile.owner_city
                                        && self
                                            .cities
                                            .owner_of(c)
                                            .is_some_and(|other_owner| other_owner != pid)
                                })
                            })
                        {
                            nearby.general += 1;
                        }
                    }
                }
                #[cfg(debug_assertions)]
                {
                    let expected = self.neighbor_districts(owner, &neighbors, None);
                    debug_assert_eq!(
                        (nearby.general, nearby.has_named),
                        (expected.general, expected.has_named)
                    );
                }
                let (family, spec_ref) = match (cache, cached_info) {
                    (Some(c), Some(_)) => (c.family(dname), None),
                    _ => {
                        let s = *spec_opt.get_or_insert_with(|| &self.rules.districts[dname]);
                        (self.district_family_from_spec(dname, s), Some(s))
                    }
                };
                ys.add(self.district_adjacency_with_summary_owner_opt(
                    dname,
                    spec_ref,
                    cached_info,
                    tile,
                    owner_city,
                    gaul,
                    None,
                    None,
                    family,
                    &neighbors,
                    &summary,
                    Some(nearby),
                    Some(city_centers),
                    true,
                    names,
                    cache,
                ));
            }
            if let Some(city) = owner_city {
                let owner = city.owner;
                let foreign_gold = match cached_info {
                    Some(info) => info.foreign_continent_gold,
                    None => {
                        let s = *spec_opt.get_or_insert_with(|| &self.rules.districts[dname]);
                        if s.effects.is_empty() {
                            0.0
                        } else {
                            s.effects
                                .get("foreign_continent_gold")
                                .copied()
                                .unwrap_or(0.0)
                        }
                    }
                };
                if foreign_gold != 0.0 && self.on_foreign_continent(owner, dpos) {
                    ys.gold += foreign_gold;
                }
                if self.player_can_have_cs_bonus(owner)
                    && self.grants_city_state_unique_bonus(owner, "Nan Madol")
                {
                    if !has_adjacency && !coast_or_lake {
                        for &neighbor_index in self.map.neighbor_indices(index).as_slice() {
                            let terrain = tiles[neighbor_index as usize].terrain;
                            if terrain == names.coast || terrain == names.lake {
                                coast_or_lake = true;
                                break;
                            }
                        }
                    }
                    if coast_or_lake {
                        ys.culture += 2.0;
                    }
                }
            }
            ys
        })
    }

    /// Every line of a district's adjacency ledger, in ruleset order, so the
    /// interface can show a player where each point came from instead of only
    /// the total.  Modifiers (Gaul's mines, a doubling policy card) are lines
    /// of their own.
    pub fn district_adjacency_sources(
        &self,
        dname: impl AsName,
        dpos: Pos,
    ) -> Vec<AdjacencySource> {
        let mut detail = Vec::new();
        self.district_adjacency(dname, dpos, Some(&mut detail));
        detail
    }

    /// The adjacency half of [`Game::district_yields`].  `detail` is `None` on
    /// every hot path, so recording the breakdown costs one branch per source
    /// and nothing else.
    pub(in crate::game) fn district_adjacency(
        &self,
        dname: impl AsName,
        dpos: Pos,
        detail: Option<&mut Vec<AdjacencySource>>,
    ) -> Yields {
        self.district_adjacency_assuming(dname, dpos, None, detail)
    }

    /// [`Game::district_adjacency`] with planning assumptions layered in — an
    /// assumed city center (settlement planning) and foundations counted as
    /// the districts they will become (build-order planning).  Every live
    /// yield path passes `None` above and is unchanged; only the adjacency
    /// calculator (`game::adjacency`) passes assumptions.
    pub(crate) fn district_adjacency_assuming(
        &self,
        dname: impl AsName,
        dpos: Pos,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
    ) -> Yields {
        self.district_adjacency_for_player(dname.as_name(), dpos, assume, detail, None)
    }

    pub(in crate::game) fn district_adjacency_for_player(
        &self,
        dname: Name,
        dpos: Pos,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
        planner: Option<usize>,
    ) -> Yields {
        let spec = &self.rules.districts[dname];
        if spec.adjacency.is_empty() {
            return Yields::default();
        }
        let (Some(tile), neighbors) = self.district_neighbors_at(dpos) else {
            return Yields::default();
        };
        let family = self.district_family_from_spec(dname, spec);
        let nearby = planner.map(|pid| self.neighbor_districts(Some(pid), &neighbors, assume));
        self.district_adjacency_with_neighbors_inner(
            dname, spec, tile, assume, detail, family, &neighbors, nearby, true,
        )
    }

    /// Base adjacency of a placed district, excluding the final percentage
    /// doubling/bonus card (`adjacency_bonus`). Avoids allocating
    /// `Vec<AdjacencySource>` when only the raw total is needed (e.g.
    /// Rationalism / Free Market / Grand Opera / Simultaneum checks).
    pub(in crate::game) fn district_base_adjacency(&self, dname: Name, dpos: Pos) -> Yields {
        let spec = &self.rules.districts[dname];
        if spec.adjacency.is_empty() {
            return Yields::default();
        }
        let (Some(tile), neighbors) = self.district_neighbors_at(dpos) else {
            return Yields::default();
        };
        let family = self.district_family_from_spec(dname, spec);
        self.district_adjacency_with_neighbors_inner(
            dname, spec, tile, None, None, family, &neighbors, None, false,
        )
    }

    /// The adjacency count itself, for a caller that already holds the
    /// plot's six neighbouring tiles (in `nbrs` order, `None` off the map)
    /// and the district's `family`. A caller that has already counted the
    /// neighbours the `district` key counts passes those as `nearby`;
    /// `None` counts them here.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn district_adjacency_with_neighbors(
        &self,
        dname: Name,
        dpos: Pos,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: Option<NeighborDistricts>,
    ) -> Yields {
        let spec = &self.rules.districts[dname];
        if spec.adjacency.is_empty() {
            return Yields::default();
        }
        let tile = &self.map.tiles[&dpos];
        self.district_adjacency_with_neighbors_inner(
            dname, spec, tile, assume, detail, family, neighbors, nearby, true,
        )
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn count_adjacency_kind(
        &self,
        tile: &crate::world::Tile,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        owner: Option<usize>,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        kind: AdjacencyCount,
        cache: Option<&CachedDistrictAdj>,
    ) -> usize {
        match kind {
            AdjacencyCount::Itself => 1,
            AdjacencyCount::River => usize::from(tile.has_river()),
            AdjacencyCount::Mountain => summary.mountains as usize,
            AdjacencyCount::Forest => summary.forests as usize,
            AdjacencyCount::Jungle => summary.jungles as usize,
            AdjacencyCount::NaturalWonder => {
                if summary.has_cached_counts {
                    summary.natural_wonders as usize
                } else if !summary.has_possible_natural_wonder {
                    0
                } else if let Some(cache) = cache {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| t.feature.is_some_and(|f| cache.is_natural_wonder(f)))
                        .count()
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.feature.is_some_and(|feature| {
                                self.rules
                                    .features
                                    .get_interned(feature)
                                    .is_some_and(|spec| spec.natural_wonder)
                            })
                        })
                        .count()
                }
            }
            AdjacencyCount::Reef => summary.reefs as usize,
            AdjacencyCount::GreatBarrierReef => summary.gbrs as usize,
            AdjacencyCount::GeothermalFissure => summary.geothermals as usize,
            AdjacencyCount::Pamukkale => summary.pamukkales as usize,
            // City Centers are districts but are represented by the
            // city index instead of `Tile::district`.
            // A PILLAGED district is not adjacent to anything: live
            // Rome's Campus (run civvis-20260816T200454Z) read "+8
            // from Campus" beside a Government Plaza and a Holy Site,
            // "+6" from the turn after the Holy Site was pillaged
            // (t82) until it was repaired (t96), Natural Philosophy
            // doubling a base that had lost its district pair.
            AdjacencyCount::District => {
                if let Some(nearby) = nearby {
                    nearby.general
                } else if !summary.has_district_or_foundation
                    && !summary.has_owner_city
                    && assume.is_none()
                {
                    0
                } else {
                    self.neighbor_districts(owner, neighbors, assume).general
                }
            }
            AdjacencyCount::CityCenter => {
                if let Some(count) = city_centers {
                    count
                } else if !summary.has_owner_city && assume.is_none() {
                    0
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.owner_city
                                .is_some_and(|cid| self.city_at(t.pos) == Some(cid))
                                || assume.is_some_and(|plan| plan.treats_as_city_center(t.pos))
                        })
                        .count()
                }
            }
            AdjacencyCount::Wonder => summary.wonders as usize,
            AdjacencyCount::SeaResource => {
                if summary.has_cached_counts {
                    summary.sea_resources as usize
                } else if summary.resources == 0 {
                    0
                } else if let Some(cache) = cache {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| t.resource.is_some() && cache.is_water_terrain(t.terrain))
                        .count()
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| t.resource.is_some() && self.rules.is_water(t))
                        .count()
                }
            }
            AdjacencyCount::StrategicResource => {
                if summary.has_cached_counts {
                    summary.strategic_resources as usize
                } else if summary.resources == 0 {
                    0
                } else if let Some(cache) = cache {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.resource.is_some_and(|r| {
                                cache.resource_tag(r) == CachedDistrictAdj::RES_STRATEGIC
                            })
                        })
                        .count()
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.resource.is_some_and(|resource| {
                                self.rules
                                    .resources
                                    .get_interned(resource)
                                    .is_some_and(|spec| spec.class == "strategic")
                            })
                        })
                        .count()
                }
            }
            AdjacencyCount::LuxuryResource => {
                if summary.has_cached_counts {
                    summary.luxury_resources as usize
                } else if summary.resources == 0 {
                    0
                } else if let Some(cache) = cache {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.resource.is_some_and(|r| {
                                cache.resource_tag(r) == CachedDistrictAdj::RES_LUXURY
                            })
                        })
                        .count()
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.resource.is_some_and(|resource| {
                                self.rules
                                    .resources
                                    .get_interned(resource)
                                    .is_some_and(|spec| spec.class == "luxury")
                            })
                        })
                        .count()
                }
            }
            AdjacencyCount::Resource => summary.resources as usize,
            AdjacencyCount::Improvement(improvement) => {
                if (summary.improvement_mask & (1u64 << (improvement.id() & 63))) == 0 {
                    0
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| t.improvement == Some(improvement))
                        .count()
                }
            }
            // A named district can pay even if the general count is
            // zero (Gaul, or a Government Plaza across a border).
            AdjacencyCount::Family(_) if nearby.is_some_and(|n| !n.has_named) => 0,
            AdjacencyCount::Family(wanted) => {
                if !summary.has_district_or_foundation
                    || (summary.has_cached_counts
                        && (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0)
                {
                    0
                } else if let Some(cache) = cache {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            (!t.pillaged
                                && t.district
                                    .is_some_and(|district| cache.family(district) == wanted))
                                || assume.is_some_and(|plan| {
                                    plan.foundations
                                        && t.district_foundation.as_ref().is_some_and(
                                            |foundation| {
                                                cache.family(foundation.district) == wanted
                                            },
                                        )
                                })
                        })
                        .count()
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            (!t.pillaged
                                && t.district.is_some_and(|district| {
                                    self.district_family(district) == wanted
                                }))
                                || assume.is_some_and(|plan| {
                                    plan.foundations
                                        && t.district_foundation.as_ref().is_some_and(
                                            |foundation| {
                                                self.district_family(foundation.district) == wanted
                                            },
                                        )
                                })
                        })
                        .count()
                }
            }
            AdjacencyCount::Nothing => 0,
        }
    }

    /// Settlement-scan hot path for unowned candidate plots (`tile.owner_city`
    /// is `None`, `detail` is `None`): reads pre-flattened rules and a shared
    /// per-plot neighbor summary, skipping `SpecMap` lookups, `BTreeMap`
    /// iteration, repeated neighbor scans, and owner-only modifiers.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(in crate::game) fn district_adjacency_unowned_fast(
        &self,
        tile: &crate::world::Tile,
        rules: &[CompactAdjacencyRule],
        multi_yields: &[Yields],
        summary: &NeighborAdjacencySummary,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: NeighborDistricts,
        city_centers: Option<usize>,
        assume: &crate::game::adjacency::PlanAssumption,
        cache: Option<&CachedDistrictAdj>,
    ) -> Yields {
        debug_assert!(tile.owner_city.is_none());
        let mut adj = Yields::default();
        let has_cached = summary.has_cached_counts;
        for rule in rules {
            let tiles = match rule.kind {
                AdjacencyCount::Itself => 1,
                AdjacencyCount::River => usize::from(tile.has_river()),
                AdjacencyCount::Mountain => summary.mountains as usize,
                AdjacencyCount::Forest => summary.forests as usize,
                AdjacencyCount::Jungle => summary.jungles as usize,
                AdjacencyCount::NaturalWonder if has_cached => summary.natural_wonders as usize,
                AdjacencyCount::Reef => summary.reefs as usize,
                AdjacencyCount::GreatBarrierReef => summary.gbrs as usize,
                AdjacencyCount::GeothermalFissure => summary.geothermals as usize,
                AdjacencyCount::Pamukkale => summary.pamukkales as usize,
                AdjacencyCount::District => nearby.general,
                AdjacencyCount::CityCenter if city_centers.is_some() => city_centers.unwrap(),
                AdjacencyCount::Wonder => summary.wonders as usize,
                AdjacencyCount::SeaResource if has_cached => summary.sea_resources as usize,
                AdjacencyCount::StrategicResource if has_cached => {
                    summary.strategic_resources as usize
                }
                AdjacencyCount::LuxuryResource if has_cached => summary.luxury_resources as usize,
                AdjacencyCount::Resource => summary.resources as usize,
                AdjacencyCount::Improvement(imp)
                    if (summary.improvement_mask & (1u64 << (imp.id() & 63))) == 0 =>
                {
                    0
                }
                AdjacencyCount::Family(_) if !nearby.has_named => 0,
                AdjacencyCount::Family(wanted)
                    if !summary.has_district_or_foundation
                        || (has_cached
                            && (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0) =>
                {
                    0
                }
                AdjacencyCount::Nothing => 0,
                _ => self.count_adjacency_kind(
                    tile,
                    neighbors,
                    summary,
                    None,
                    Some(assume),
                    Some(nearby),
                    city_centers,
                    rule.kind,
                    cache,
                ),
            };
            if tiles == 0 {
                continue;
            }
            let n = tiles as f64;
            match rule.yield_slot {
                0 => adj.food += (n * rule.amount).trunc(),
                1 => adj.production += (n * rule.amount).trunc(),
                2 => adj.gold += (n * rule.amount).trunc(),
                3 => adj.science += (n * rule.amount).trunc(),
                4 => adj.culture += (n * rule.amount).trunc(),
                5 => adj.faith += (n * rule.amount).trunc(),
                _ => {
                    let bonus = &multi_yields[rule.multi_index as usize];
                    adj.food += (n * bonus.food).trunc();
                    adj.production += (n * bonus.production).trunc();
                    adj.gold += (n * bonus.gold).trunc();
                    adj.science += (n * bonus.science).trunc();
                    adj.culture += (n * bonus.culture).trunc();
                    adj.faith += (n * bonus.faith).trunc();
                }
            }
        }
        adj
    }

    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_with_neighbors_inner(
        &self,
        dname: Name,
        spec: &crate::rules::DistrictSpec,
        tile: &crate::world::Tile,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: Option<NeighborDistricts>,
        include_percent_bonus: bool,
    ) -> Yields {
        let owner_city = tile
            .owner_city
            .and_then(|city_id| self.cities.get(&city_id));
        self.district_adjacency_with_neighbors_owner(
            dname,
            spec,
            tile,
            owner_city,
            assume,
            detail,
            family,
            neighbors,
            nearby,
            None,
            include_percent_bonus,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_with_neighbors_owner(
        &self,
        dname: Name,
        spec: &crate::rules::DistrictSpec,
        tile: &crate::world::Tile,
        owner_city: Option<&City>,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        include_percent_bonus: bool,
    ) -> Yields {
        if spec.adjacency.is_empty() {
            return Yields::default();
        }
        let names = AdjacencyNames::get();
        let gaul = owner_city.is_some_and(|city| self.players[city.owner].civ == "Gaul");
        let include_foundations = assume.is_some_and(|plan| plan.foundations);
        with_district_adj_cache(&self.rules, |cache| {
            let summary = NeighborAdjacencySummary::from_neighbors_cached(
                neighbors,
                names,
                cache,
                include_foundations,
            );
            self.district_adjacency_with_summary_owner(
                dname,
                spec,
                tile,
                owner_city,
                gaul,
                assume,
                detail,
                family,
                neighbors,
                &summary,
                nearby,
                city_centers,
                include_percent_bonus,
                names,
                cache,
            )
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_with_summary_owner(
        &self,
        dname: Name,
        spec: &crate::rules::DistrictSpec,
        tile: &crate::world::Tile,
        owner_city: Option<&City>,
        gaul: bool,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        include_percent_bonus: bool,
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
    ) -> Yields {
        self.district_adjacency_with_summary_owner_opt(
            dname,
            Some(spec),
            None,
            tile,
            owner_city,
            gaul,
            assume,
            detail,
            family,
            neighbors,
            summary,
            nearby,
            city_centers,
            include_percent_bonus,
            names,
            cache,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_with_summary_owner_opt(
        &self,
        dname: Name,
        spec: Option<&crate::rules::DistrictSpec>,
        cached_info: Option<CachedDistrictInfo>,
        tile: &crate::world::Tile,
        owner_city: Option<&City>,
        gaul: bool,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        mut detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        include_percent_bonus: bool,
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
    ) -> Yields {
        let mut adj = Yields::default();
        let owner = owner_city.map(|city| city.owner);
        let fast_rules = if detail.is_none() {
            cache.and_then(|c| {
                c.rules_by_district
                    .get(dname.id() as usize)
                    .and_then(|slot| slot.as_deref())
                    .filter(|rules| spec.is_none_or(|s| rules.len() == s.adjacency.len()))
                    .map(|rules| (rules, c.multi_yields.as_slice()))
            })
        } else {
            None
        };
        if let Some((compact_rules, multi_yields)) = fast_rules {
            let has_cached = summary.has_cached_counts;
            for rule in compact_rules {
                let tiles = match rule.kind {
                    AdjacencyCount::Itself => 1,
                    AdjacencyCount::River => usize::from(tile.has_river()),
                    AdjacencyCount::Mountain => summary.mountains as usize,
                    AdjacencyCount::Forest => summary.forests as usize,
                    AdjacencyCount::Jungle => summary.jungles as usize,
                    AdjacencyCount::NaturalWonder if has_cached => summary.natural_wonders as usize,
                    AdjacencyCount::Reef => summary.reefs as usize,
                    AdjacencyCount::GreatBarrierReef => summary.gbrs as usize,
                    AdjacencyCount::GeothermalFissure => summary.geothermals as usize,
                    AdjacencyCount::Pamukkale => summary.pamukkales as usize,
                    AdjacencyCount::District if nearby.is_some() => nearby.unwrap().general,
                    AdjacencyCount::CityCenter if city_centers.is_some() => city_centers.unwrap(),
                    AdjacencyCount::Wonder => summary.wonders as usize,
                    AdjacencyCount::SeaResource if has_cached => summary.sea_resources as usize,
                    AdjacencyCount::StrategicResource if has_cached => {
                        summary.strategic_resources as usize
                    }
                    AdjacencyCount::LuxuryResource if has_cached => {
                        summary.luxury_resources as usize
                    }
                    AdjacencyCount::Resource => summary.resources as usize,
                    AdjacencyCount::Improvement(imp)
                        if (summary.improvement_mask & (1u64 << (imp.id() & 63))) == 0 =>
                    {
                        0
                    }
                    AdjacencyCount::Family(_) if nearby.is_some_and(|n| !n.has_named) => 0,
                    AdjacencyCount::Family(wanted)
                        if !summary.has_district_or_foundation
                            || (has_cached
                                && (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0) =>
                    {
                        0
                    }
                    _ => self.count_adjacency_kind(
                        tile,
                        neighbors,
                        summary,
                        owner,
                        assume,
                        nearby,
                        city_centers,
                        rule.kind,
                        cache,
                    ),
                };
                if tiles == 0 {
                    continue;
                }
                let n = tiles as f64;
                match rule.yield_slot {
                    0 => adj.food += (n * rule.amount).trunc(),
                    1 => adj.production += (n * rule.amount).trunc(),
                    2 => adj.gold += (n * rule.amount).trunc(),
                    3 => adj.science += (n * rule.amount).trunc(),
                    4 => adj.culture += (n * rule.amount).trunc(),
                    5 => adj.faith += (n * rule.amount).trunc(),
                    _ => {
                        let bonus = &multi_yields[rule.multi_index as usize];
                        adj.food += (n * bonus.food).trunc();
                        adj.production += (n * bonus.production).trunc();
                        adj.gold += (n * bonus.gold).trunc();
                        adj.science += (n * bonus.science).trunc();
                        adj.culture += (n * bonus.culture).trunc();
                        adj.faith += (n * bonus.faith).trunc();
                    }
                }
            }
        } else {
            let spec = spec.unwrap_or_else(|| &self.rules.districts[dname]);
            // What each key counts, read when the ruleset loaded (see
            // `Rules::district_adjacency_counts`); a ruleset edited after that
            // reads the key here instead.
            let kinds = self.rules.district_adjacency_counts.get_interned(dname);
            debug_assert!(
                kinds.is_none_or(|kinds| kinds.len() == spec.adjacency.len()),
                "the adjacency count table is built in `spec.adjacency`'s own key order"
            );
            for (index, (key, bonus)) in spec.adjacency.iter().enumerate() {
                let kind = kinds
                    .and_then(|kinds| kinds.get(index).copied())
                    .unwrap_or_else(|| self.rules.adjacency_count_of(key));
                let tiles = self.count_adjacency_kind(
                    tile,
                    neighbors,
                    summary,
                    owner,
                    assume,
                    nearby,
                    city_centers,
                    kind,
                    cache,
                );
                // An absent source pays nothing and has no ledger line. One
                // matching tile can still be worth a fraction in the ledger.
                if tiles == 0 {
                    continue;
                }
                let n = tiles as f64;
                // Every source has its own TilesRequired bucket in Civ VI.
                // Fractions from different sources therefore never combine.
                if let Some(detail) = detail.as_mut() {
                    let paid = Yields {
                        food: (n * bonus.food).trunc(),
                        production: (n * bonus.production).trunc(),
                        gold: (n * bonus.gold).trunc(),
                        science: (n * bonus.science).trunc(),
                        culture: (n * bonus.culture).trunc(),
                        faith: (n * bonus.faith).trunc(),
                    };
                    adj.add(paid);
                    detail.push(AdjacencySource {
                        source: key.clone(),
                        count: tiles,
                        percent: 0.0,
                        yields: paid,
                        // Half-point sources bank their remainder, so show
                        // the unrounded figure too: a Campus beside three
                        // districts has 1.5 science and the next one pays.
                        raw: Yields {
                            food: n * bonus.food,
                            production: n * bonus.production,
                            gold: n * bonus.gold,
                            science: n * bonus.science,
                            culture: n * bonus.culture,
                            faith: n * bonus.faith,
                        },
                    });
                } else {
                    if bonus.food != 0.0 {
                        adj.food += (n * bonus.food).trunc();
                    }
                    if bonus.production != 0.0 {
                        adj.production += (n * bonus.production).trunc();
                    }
                    if bonus.gold != 0.0 {
                        adj.gold += (n * bonus.gold).trunc();
                    }
                    if bonus.science != 0.0 {
                        adj.science += (n * bonus.science).trunc();
                    }
                    if bonus.culture != 0.0 {
                        adj.culture += (n * bonus.culture).trunc();
                    }
                    if bonus.faith != 0.0 {
                        adj.faith += (n * bonus.faith).trunc();
                    }
                }
            }
        }
        if let Some(city) = owner_city {
            let pid = city.owner;
            let is_specialty = cached_info.map(|i| i.specialty).unwrap_or_else(|| {
                spec.unwrap_or_else(|| &self.rules.districts[dname])
                    .specialty
            });
            if is_specialty && gaul {
                let mines = self.count_adjacency_kind(
                    tile,
                    neighbors,
                    summary,
                    owner,
                    assume,
                    nearby,
                    city_centers,
                    AdjacencyCount::Improvement(names.mine),
                    cache,
                );
                let minor = (mines as f64 * 0.5).trunc();
                let mut paid = Yields::default();
                if family == names.campus {
                    paid.science = minor;
                } else if family == names.holy_site {
                    paid.faith = minor;
                } else if family == names.commercial_hub || family == names.harbor {
                    paid.gold = minor;
                } else if family == names.theater_square {
                    paid.culture = minor;
                } else if family == names.industrial_zone {
                    paid.production = minor;
                }
                adj.add(paid);
                if let Some(detail) = detail.as_deref_mut() {
                    if mines > 0 && paid != Yields::default() {
                        detail.push(AdjacencySource {
                            source: "gaul_mine".to_string(),
                            count: mines,
                            percent: 0.0,
                            yields: paid,
                            raw: paid,
                        });
                    }
                }
            }
            if summary.mountains > 0
                && (family == names.commercial_hub
                    || family == names.industrial_zone
                    || family == names.theater_square)
                && self.cities.player_has_any_wonder(pid)
                && self.empire_wonder_effect(pid, names.mountain_wonder_adj) > 0.0
            {
                let mut paid = Yields::default();
                if family == names.commercial_hub {
                    paid.gold = summary.mountains as f64;
                } else if family == names.industrial_zone {
                    paid.production = summary.mountains as f64;
                } else if family == names.theater_square {
                    paid.culture = summary.mountains as f64;
                }
                adj.add(paid);
                if let Some(detail) = detail.as_deref_mut() {
                    if paid != Yields::default() {
                        detail.push(AdjacencySource {
                            source: "wonder_mountain".to_string(),
                            count: usize::from(summary.mountains),
                            percent: 0.0,
                            yields: paid,
                            raw: paid,
                        });
                    }
                }
            }
            if family == names.holy_site {
                // ★ Desert Folklore, Dance of the Aurora and Sacred Path are
                // ONE modifier over three plot tests, so this is one predicate
                // rather than three special cases:
                // `MODIFIER_ALL_CITIES_TERRAIN_ADJACENCY` for the first two and
                // `MODIFIER_ALL_CITIES_FEATURE_ADJACENCY` for the third, each
                // DistrictType `DISTRICT_HOLY_SITE`, YieldType `YIELD_FAITH`,
                // Amount 1, subject `CITY_FOLLOWS_PANTHEON_REQUIREMENTS`.
                // A fourth row of this shape is data, not code.
                //
                // ⚠ Desert Folklore and Dance of the Aurora each ship TWO rows
                // — `..._FAITHDESERTADJACENCY` and `..._FAITHDESERTHILLSADJACENCY`
                // over `TERRAIN_DESERT` and `TERRAIN_DESERT_HILLS` — which is
                // one terrain here because CIVVIS carries hills as a flag on
                // the plot rather than as a terrain of its own. No id in this
                // family appears in `Expansion2_RemoveData.xml`.
                if self.players[pid].pantheon.is_some() {
                    let fast_amounts = cache.and_then(|c| {
                        self.player_civ_and_pantheon_idx(pid)
                            .and_then(|(_, p_idx)| p_idx)
                            .and_then(|idx| c.pantheon_holy_site_adj.get(idx).copied())
                    });
                    if let Some(opt_row) = fast_amounts {
                        if let Some(row) = opt_row {
                            for (&(plot, _, plot_name), &amount) in
                                pantheon_holy_site_entries().iter().zip(row.iter())
                            {
                                if amount == 0.0 {
                                    continue;
                                }
                                let tiles = neighbors
                                    .iter()
                                    .flatten()
                                    .filter(|t| {
                                        t.terrain == plot_name || t.feature == Some(plot_name)
                                    })
                                    .count();
                                let paid = Yields {
                                    faith: tiles as f64 * amount,
                                    ..Yields::default()
                                };
                                adj.add(paid);
                                if let Some(detail) = detail.as_deref_mut() {
                                    if tiles > 0 {
                                        detail.push(AdjacencySource {
                                            source: format!("pantheon_{plot}"),
                                            count: tiles,
                                            percent: 0.0,
                                            yields: paid,
                                            raw: paid,
                                        });
                                    }
                                }
                            }
                        }
                    } else if let Some(pantheon) = self.player_pantheon_spec(pid) {
                        if !pantheon.effects.is_empty() {
                            for &(plot, effect_name, plot_name) in pantheon_holy_site_entries() {
                                let amount = pantheon.effects.get_name(effect_name).unwrap_or(0.0);
                                if amount == 0.0 {
                                    continue;
                                }
                                let tiles = neighbors
                                    .iter()
                                    .flatten()
                                    .filter(|t| {
                                        t.terrain == plot_name || t.feature == Some(plot_name)
                                    })
                                    .count();
                                let paid = Yields {
                                    faith: tiles as f64 * amount,
                                    ..Yields::default()
                                };
                                adj.add(paid);
                                if let Some(detail) = detail.as_deref_mut() {
                                    if tiles > 0 {
                                        detail.push(AdjacencySource {
                                            source: format!("pantheon_{plot}"),
                                            count: tiles,
                                            percent: 0.0,
                                            yields: paid,
                                            raw: paid,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                if summary.forests > 0 && !city.buildings.is_empty() {
                    let per_wood = if let Some(c) = cache {
                        if c.building_holy_site_woods_adj.is_empty() {
                            0.0
                        } else {
                            let mut sum = 0.0;
                            for b in &city.buildings {
                                let v = c
                                    .building_holy_site_woods_adj
                                    .get(b.id() as usize)
                                    .copied()
                                    .unwrap_or(0.0);
                                if v != 0.0
                                    && !city.pillaged_buildings.contains(b)
                                    && self.building_district_is_active(city, b)
                                {
                                    sum += v;
                                }
                            }
                            sum
                        }
                    } else {
                        self.city_building_effect(city, names.holy_site_woods_adj)
                    };
                    if per_wood != 0.0 {
                        let paid = Yields {
                            faith: summary.forests as f64 * per_wood,
                            ..Yields::default()
                        };
                        adj.add(paid);
                        if let Some(detail) = detail.as_deref_mut() {
                            if paid.faith != 0.0 {
                                detail.push(AdjacencySource {
                                    source: "building_woods".to_string(),
                                    count: usize::from(summary.forests),
                                    percent: 0.0,
                                    yields: paid,
                                    raw: paid,
                                });
                            }
                        }
                    }
                }
            }
            // The six adjacency-card families include unique replacements.
            // When base adjacency is zero (and policy read tracing is off),
            // scaling zero produces zero yields and no ledger line.
            if include_percent_bonus
                && (adj != Yields::default() || self.query_memo.policy_reads_on.get())
            {
                let player = &self.players[pid];
                let fast_policy = cache.is_some()
                    && player.attached_modifiers.is_empty()
                    && !self.query_memo.policy_reads_on.get();
                let mut percent = if fast_policy {
                    if player.policies.is_empty() || player.anarchy_turns > 0 {
                        0.0
                    } else {
                        let slot = if family == names.campus {
                            0
                        } else if family == names.holy_site {
                            1
                        } else if family == names.commercial_hub {
                            2
                        } else if family == names.harbor {
                            3
                        } else if family == names.theater_square {
                            4
                        } else if family == names.industrial_zone {
                            5
                        } else {
                            usize::MAX
                        };
                        if slot != usize::MAX {
                            cache.unwrap().policy_adj_sum(&player.policies, slot)
                        } else {
                            0.0
                        }
                    }
                } else if !player.policies.is_empty()
                    || !player.attached_modifiers.is_empty()
                    || self.query_memo.policy_reads_on.get()
                {
                    if family == names.campus {
                        self.policy_effect(pid, names.campus_adj_pct)
                    } else if family == names.holy_site {
                        self.policy_effect(pid, names.holy_site_adj_pct)
                    } else if family == names.commercial_hub {
                        self.policy_effect(pid, names.commercial_hub_adj_pct)
                    } else if family == names.harbor {
                        self.policy_effect(pid, names.harbor_adj_pct)
                    } else if family == names.theater_square {
                        self.policy_effect(pid, names.theater_square_adj_pct)
                    } else if family == names.industrial_zone {
                        self.policy_effect(pid, names.industrial_zone_adj_pct)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                if (family == names.commercial_hub || family == names.harbor)
                    && !player.governor_roster.is_empty()
                    && player
                        .governor_roster
                        .values()
                        .any(|s| s.city == Some(city.id))
                {
                    percent += self.governor_effect(pid, city.id, names.commercial_harbor_adj_pct);
                }
                if family == names.theater_square
                    && !player.alliances.is_empty()
                    && self.grants_city_state_unique_bonus(pid, "Vilnius")
                {
                    percent += 50.0 * self.highest_active_alliance_level(pid) as f64;
                }
                if percent != 0.0 {
                    let scale = percent / 100.0;
                    let bonus = Yields {
                        food: adj.food * scale,
                        production: adj.production * scale,
                        gold: adj.gold * scale,
                        science: adj.science * scale,
                        culture: adj.culture * scale,
                        faith: adj.faith * scale,
                    };
                    adj.add(bonus);
                    if let Some(detail) = detail.as_mut() {
                        if bonus != Yields::default() {
                            detail.push(AdjacencySource {
                                source: "adjacency_bonus".to_string(),
                                count: 0,
                                percent,
                                yields: bonus,
                                raw: bonus,
                            });
                        }
                    }
                }
            }
        }
        adj
    }
}

#[cfg(test)]
#[path = "districts/owned_adjacency_tests.rs"]
mod owned_adjacency_tests;

#[cfg(test)]
mod board_cache_tests {
    use super::*;

    #[test]
    fn board_cache_distinguishes_governor_harbormaster_across_clones() {
        let mut g = Game::new_full(2, 28, 18, 91_780, 200, 0, false);
        g.turn = 20;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let city_a = g.found_city_for(0, g.units[&settler].pos, None);
        g.remove_unit(settler);
        let site = g.nbrs(g.cities[&city_a].pos)[0];
        let tile = g.map.tiles.get_mut(&site).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.river_edges = [true, false, false, false, false, false];
        tile.owner_city = Some(city_a);
        tile.district = Some(crate::name!("commercial_hub"));

        let mut reyna_base = GovernorState {
            city: Some(city_a),
            assigned_turn: 0,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        };
        g.players[0]
            .governor_roster
            .insert("reyna".to_string(), reyna_base.clone());

        // Two speculative clones share the exact same rules, map state_id,
        // city generation, turn, governor_roster.len(), and players_epoch
        // after one mutation each, differing only in Reyna's Harbormaster
        // promotion. The board cache must return 2.0 gold vs 4.0 gold.
        let mut without_promo = g.speculative_clone();
        without_promo.players[0]
            .governor_roster
            .insert("reyna".to_string(), reyna_base.clone());
        let mut with_promo = g.speculative_clone();
        reyna_base.promotions.insert("harbormaster".to_string());
        with_promo.players[0]
            .governor_roster
            .insert("reyna".to_string(), reyna_base);

        let hub = crate::name!("commercial_hub");
        assert_eq!(without_promo.district_yields(hub, site).gold, 2.0);
        assert_eq!(with_promo.district_yields(hub, site).gold, 4.0);
        assert_eq!(without_promo.district_yields(hub, site).gold, 2.0);
    }
}
