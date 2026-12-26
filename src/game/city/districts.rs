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
pub(in crate::game) use leader_adjacency::{LeaderAdjacency, LEADER_ADJACENCY_CIVS};
use std::sync::{Arc, OnceLock};

mod leader_adjacency;

#[inline(always)]
fn is_gaul_civ(civ: &str) -> bool {
    civ.as_bytes() == b"Gaul"
}

#[cold]
#[inline(never)]
fn add_multi_yield_rule(ys: &mut [f64; 6], n: f64, bonus: &Yields) {
    ys[0] += (n * bonus.food).trunc();
    ys[1] += (n * bonus.production).trunc();
    ys[2] += (n * bonus.gold).trunc();
    ys[3] += (n * bonus.science).trunc();
    ys[4] += (n * bonus.culture).trunc();
    ys[5] += (n * bonus.faith).trunc();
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

#[derive(Clone, Copy)]
struct CachedAdjMeta {
    dname: Name,
    policy_slot: u8,
    nearby_general: u8,
    city_centers: u8,
    flags: u8,
}

impl CachedAdjMeta {
    const FLAG_GAUL: u8 = 1;
    const FLAG_SPECIALTY: u8 = 2;
    const FLAG_HAS_NAMED: u8 = 4;

    #[inline(always)]
    fn new(
        dname: Name,
        policy_slot: u8,
        nearby: NeighborDistricts,
        city_centers: usize,
        gaul: bool,
        specialty: bool,
    ) -> Self {
        let flags = u8::from(gaul) | (u8::from(specialty) << 1) | (u8::from(nearby.has_named) << 2);
        Self {
            dname,
            policy_slot,
            nearby_general: nearby.general as u8,
            city_centers: city_centers as u8,
            flags,
        }
    }
}

pub(crate) struct CachedDistrictAdj {
    names: &'static AdjacencyNames,
    district_family: Vec<Option<Name>>,
    district_info: Vec<CachedDistrictInfo>,
    any_district_has_building_yields: bool,
    rules_by_district: Vec<Option<Box<[CompactAdjacencyRule]>>>,
    multi_yields: Vec<Yields>,
    feature_natural_wonder: Vec<bool>,
    feature_tag: Vec<u8>,
    resource_class: Vec<u8>,
    terrain_water: Vec<bool>,
    terrain_tag: Vec<u8>,
    policy_adj_pct: Vec<[f64; 6]>,
    policy_adj_mask: [u64; 6],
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
    const TERR_MOUNTAIN: u8 = 1;
    const TERR_COAST_OR_LAKE: u8 = 2;
    const TERR_WATER: u8 = 4;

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
        let mut terrain_tag: Vec<u8> = Vec::new();
        for (&tname, spec) in &rules.terrains {
            let id = tname.id() as usize;
            let mut ttag = 0u8;
            if spec.water {
                if id >= terrain_water.len() {
                    terrain_water.resize(id + 1, false);
                }
                terrain_water[id] = true;
                ttag |= Self::TERR_WATER;
            }
            if tname == adj_names.mountain {
                ttag |= Self::TERR_MOUNTAIN;
            } else if tname == adj_names.coast || tname == adj_names.lake {
                ttag |= Self::TERR_COAST_OR_LAKE;
            }
            if ttag != 0 {
                if id >= terrain_tag.len() {
                    terrain_tag.resize(id + 1, 0);
                }
                terrain_tag[id] = ttag;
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
        let mut policy_adj_mask = [0u64; 6];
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
                        policy_adj_mask[slot] |= 1u64 << (pname.id() & 63);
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
            names: adj_names,
            district_family,
            district_info,
            any_district_has_building_yields,
            rules_by_district,
            multi_yields,
            feature_natural_wonder,
            feature_tag,
            resource_class,
            terrain_water,
            terrain_tag,
            policy_adj_pct,
            policy_adj_mask,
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

    #[inline(always)]
    fn policy_adj_sum(&self, policies: &NameSet, slot: usize) -> f64 {
        let mask = self.policy_adj_mask[slot];
        if mask == 0 || policies.is_empty() {
            return 0.0;
        }
        let mut sum = 0.0;
        for &p in policies {
            let pid = p.id() as usize;
            if (mask & (1u64 << (pid & 63))) != 0 {
                if let Some(row) = self.policy_adj_pct.get(pid) {
                    sum += row[slot];
                }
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

    #[inline(always)]
    fn terrain_tag(&self, terrain: Name) -> u8 {
        self.terrain_tag
            .get(terrain.id() as usize)
            .copied()
            .unwrap_or(0)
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
        let mut strength = self.militia_or_garrison_strength(city.owner, pos);
        if wall_hp > 0 && !city.buildings.is_empty() {
            strength += 3.0
                * city
                    .buildings
                    .iter()
                    .filter(|building| self.rules.is_wall(**building))
                    .count() as f64;
        }
        strength += 2.0 * self.city_defense_district_count(city) as f64;
        strength += self.tile_defense_bonus(pos);
        if self.city_has_palace(city) {
            strength += 3.0;
        }
        strength += self.policy_effect(city.owner, crate::name!("city_defense"));
        strength += self.city_state_envoy_strength(city.owner);
        strength += self.handicap_combat_strength(city.owner);
        (strength - super::district_wounds(hp, 100)).max(0.0)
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

    /// The kind of district the building stands in: the City Center where its row names
    /// none.
    pub(in crate::game) fn district_family_of_building(&self, building: Name) -> Name {
        let district = self.rules.buildings[building].district;
        district.map_or(crate::name!("city_center"), |district| {
            self.district_family(district)
        })
    }

    #[inline]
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
        if city.districts.0.is_empty() {
            return false;
        }
        let mut target: Option<Name> = None;
        for (district, positions) in &city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            if *district == family {
                return true;
            }
            let t = *target.get_or_insert_with(|| self.district_family(family));
            if *district == t || self.district_family(*district) == t {
                return true;
            }
        }
        false
    }

    /// Completed specialty districts, including pillaged ones. They still
    /// occupy population slots and count toward development in `gene_screen`.
    pub fn city_specialty_district_count(&self, city: &City) -> usize {
        let mut count = 0usize;
        for (district, positions) in &city.districts.0 {
            if !positions.is_empty() && self.rules.districts[district].specialty {
                count += positions.len();
            }
        }
        count
    }

    /// Whether a policy with REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS
    /// would pay here. The one, two and three district bonuses require
    /// functioning districts, including the city's unique replacements.
    pub(crate) fn city_has_active_specialty_districts(&self, city: &City, minimum: usize) -> bool {
        if minimum == 0 {
            return true;
        }
        let mut active = 0usize;
        for (district, positions) in &city.districts.0 {
            if positions.is_empty() || !self.rules.districts[district].specialty {
                continue;
            }
            for &position in positions {
                if self.district_is_active(city, district, position) {
                    active += 1;
                    if active >= minimum {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(in crate::game) fn city_foundation_count(
        &self,
        city: &City,
        family: Option<Name>,
    ) -> usize {
        if city.owned_tiles.is_empty() {
            return 0;
        }
        let tiles = self.map.tiles.values().as_slice();
        let dense_flat = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let width = self.map.width;
        let height = self.map.height;
        let wraps = self.map.topology == crate::world::Topology::Cylinder;
        let slots = self.map.tiles.slot_slice();
        let target_fam = family.map(|f| self.district_family(f));
        let mut count = 0usize;
        for &pos in &city.owned_tiles {
            let tile = if dense_flat && (pos.1 as u32) < (height as u32) {
                let mut col = pos.0 + (pos.1 >> 1);
                if (col as u32) < (width as u32) {
                    &tiles[slots[(pos.1 * width + col) as usize] as usize]
                } else if wraps {
                    col = col.rem_euclid(width);
                    &tiles[slots[(pos.1 * width + col) as usize] as usize]
                } else {
                    &self.map.tiles[&pos]
                }
            } else {
                &self.map.tiles[&pos]
            };
            if let Some(foundation) = tile.district_foundation.as_ref() {
                let matches = match target_fam {
                    None => true,
                    Some(tf) => {
                        foundation.district == tf || self.district_family(foundation.district) == tf
                    }
                };
                if matches {
                    count += 1;
                }
            }
        }
        count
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
        if city.districts.0.is_empty() {
            return false;
        }
        let mut target: Option<Name> = None;
        for (district, positions) in &city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            let matches = if *district == family {
                true
            } else {
                let t = *target.get_or_insert_with(|| self.district_family(family));
                *district == t || self.district_family(*district) == t
            };
            if matches
                && positions
                    .iter()
                    .any(|&position| self.district_is_active(city, district, position))
            {
                return true;
            }
        }
        false
    }

    pub(in crate::game) fn city_district_effect(&self, city: &City, effect: &str) -> f64 {
        if !self.rules.effect_index.districts(effect) || city.districts.0.is_empty() {
            return 0.0;
        }
        let mut sum = 0.0;
        for (district, positions) in &city.districts.0 {
            if positions.is_empty() {
                continue;
            }
            let per = self.rules.districts[district]
                .effects
                .get(effect)
                .copied()
                .unwrap_or(0.0);
            if per == 0.0 {
                continue;
            }
            for &position in positions {
                if self.district_is_active(city, district, position) {
                    sum += per;
                }
            }
        }
        sum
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
        if family == crate::name!("city_center") || city.districts.0.is_empty() {
            return Yields::default();
        }
        with_district_adj_cache(&self.rules, |cache| {
            if let Some(c) = cache {
                if !c.any_district_has_building_yields {
                    return Yields::default();
                }
                let wanted = c.family(family);
                let Some((district, position)) = city.districts.0.iter().find_map(|(d, ps)| {
                    ps.first()
                        .filter(|_| c.family(*d) == wanted)
                        .map(|p| (d, p))
                }) else {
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
            let Some((district, position)) = city.districts.0.iter().find_map(|(d, ps)| {
                ps.first()
                    .filter(|_| self.district_is_family(*d, family))
                    .map(|p| (d, p))
            }) else {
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
        if city.districts.is_empty() {
            return None;
        }
        let family = family.as_name();
        let mut target: Option<Name> = None;
        for (&district, &position) in &city.districts {
            if district == family {
                return Some(position);
            }
            let t = *target.get_or_insert_with(|| self.district_family(family));
            if district == t || self.district_family(district) == t {
                return Some(position);
            }
        }
        None
    }

    pub(in crate::game) fn city_active_district_family_position(
        &self,
        city: &City,
        family: impl AsName,
    ) -> Option<Pos> {
        if city.districts.is_empty() {
            return None;
        }
        let family = family.as_name();
        let mut target: Option<Name> = None;
        for (&district, &position) in &city.districts {
            let matches = if district == family {
                true
            } else {
                let t = *target.get_or_insert_with(|| self.district_family(family));
                district == t || self.district_family(district) == t
            };
            if matches && self.district_is_active(city, district, position) {
                return Some(position);
            }
        }
        None
    }

    #[cfg(test)]
    pub(in crate::game) fn district_housing(&self, district: &str, position: Pos) -> f64 {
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
        // `AppealHousingChanges.MinimumValue`: 4, 2, -1 and -3.
        let dynamic: f64 = if maximum >= 6.0 {
            match appeal {
                4.. => 6.0,
                2..=3 => 5.0,
                -1..=1 => 4.0,
                -3..=-2 => 3.0,
                _ => 2.0,
            }
        } else {
            match appeal {
                4.. => 3.0,
                2..=3 => 2.0,
                -1..=1 => 1.0,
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

    pub(in crate::game) fn district_yields_for_city(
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
    pub(super) fn district_neighbors_at(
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

    /// Direct district yield evaluation for a candidate site or foundation in
    /// `city` when the caller already holds the tile slice, tile index, and
    /// precomputed Nan Madol city-state bonus flag.
    #[inline]
    pub(in crate::game) fn district_yields_for_city_site(
        &self,
        city: &City,
        dname: Name,
        dpos: Pos,
        index: usize,
        nan_madol: bool,
        tiles: &[crate::world::Tile],
    ) -> Yields {
        let owner_city = if tiles[index].owner_city == Some(city.id) {
            Some(city)
        } else {
            tiles[index]
                .owner_city
                .and_then(|city_id| self.cities.get(&city_id))
        };
        let nan_madol_override = owner_city
            .is_some_and(|c| c.owner == city.owner)
            .then_some(nan_madol);
        self.district_yields_compute_at_inner(
            dname,
            dpos,
            index,
            owner_city,
            tiles,
            nan_madol_override,
        )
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
        self.district_yields_compute_at_inner(dname, dpos, index, owner_city, tiles, None)
    }

    fn district_yields_compute_at_inner(
        &self,
        dname: Name,
        dpos: Pos,
        index: usize,
        owner_city: Option<&City>,
        tiles: &[crate::world::Tile],
        nan_madol_override: Option<bool>,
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
                let gaul = owner.is_some_and(|pid| is_gaul_civ(&self.players[pid].civ));
                let mut nearby = NeighborDistricts::default();
                let mut city_centers = 0usize;
                let mut summary = NeighborAdjacencySummary {
                    has_cached_counts: cache.is_some(),
                    ..NeighborAdjacencySummary::default()
                };
                let city_slots = self.city_by_pos.slots().as_slice();
                let dense_city_slots = city_slots.len() == tiles.len();
                let tile_owner_city = tile.owner_city;
                if let Some(c) = cache {
                    for (slot, &neighbor_index) in neighbor_indices.iter().enumerate() {
                        let ni = neighbor_index as usize;
                        let nb = &tiles[ni];
                        neighbors[slot] = Some(nb);
                        let ttag = c.terrain_tag(nb.terrain);
                        if (ttag & CachedDistrictAdj::TERR_MOUNTAIN) != 0 {
                            summary.mountains += 1;
                        } else if (ttag & CachedDistrictAdj::TERR_COAST_OR_LAKE) != 0 {
                            coast_or_lake = true;
                        }
                        if let Some(feature) = nb.feature {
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
                        }
                        if nb.wonder.is_some() {
                            summary.wonders += 1;
                        }
                        if let Some(resource) = nb.resource {
                            summary.resources += 1;
                            if (ttag & CachedDistrictAdj::TERR_WATER) != 0 {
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
                        if let Some(imp) = nb.improvement {
                            summary.improvement_mask |= 1u64 << (imp.id() & 63);
                        }
                        let named = nb.district.is_some() && !nb.pillaged;
                        nearby.has_named |= named;
                        if nb.district.is_some() || nb.district_foundation.is_some() {
                            summary.has_district_or_foundation = true;
                            if named {
                                if let Some(district) = nb.district {
                                    let fam = c.family(district);
                                    summary.family_mask |= 1u64 << (fam.id() & 63);
                                }
                            }
                        }
                        if nb.owner_city.is_some() {
                            summary.has_owner_city = true;
                        }
                        let raw_center = if dense_city_slots {
                            city_slots[ni]
                        } else {
                            city_slots.get(ni).copied().unwrap_or(u32::MAX)
                        };
                        let center_cid = (raw_center != u32::MAX).then_some(raw_center);
                        if center_cid.is_some() && nb.owner_city == center_cid {
                            city_centers += 1;
                        }
                        if !gaul {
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
                                nearby.general += 1;
                            }
                        }
                    }
                } else {
                    self.scan_district_neighbors_uncached(
                        neighbor_indices,
                        tiles,
                        names,
                        owner,
                        gaul,
                        tile_owner_city,
                        city_slots,
                        &mut neighbors,
                        &mut coast_or_lake,
                        &mut nearby,
                        &mut city_centers,
                        &mut summary,
                    );
                }
                #[cfg(debug_assertions)]
                {
                    let expected = self.neighbor_districts(owner, &neighbors, None);
                    debug_assert_eq!(
                        (nearby.general, nearby.has_named),
                        (expected.general, expected.has_named)
                    );
                }
                if let (Some(c), Some(info)) = (cache, cached_info) {
                    let meta = CachedAdjMeta::new(
                        dname,
                        info.policy_slot,
                        nearby,
                        city_centers,
                        gaul,
                        info.specialty,
                    );
                    ys.add(self.district_adjacency_cached_fast(
                        tile, owner_city, &neighbors, &summary, c, meta,
                    ));
                } else {
                    let s = *spec_opt.get_or_insert_with(|| &self.rules.districts[dname]);
                    let family = self.district_family_from_spec(dname, s);
                    ys.add(self.district_adjacency_with_summary_owner_opt(
                        dname,
                        Some(s),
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
                // The row asks about the city: the Dockyard's own tile is water,
                // which no continent holds.
                if foreign_gold != 0.0 && self.on_foreign_continent(owner, city.pos) {
                    ys.gold += foreign_gold;
                }
                if !has_adjacency || coast_or_lake {
                    let has_nan_madol = match nan_madol_override {
                        Some(v) => v,
                        None => {
                            self.player_can_have_cs_bonus(owner)
                                && self.grants_city_state_unique_bonus(owner, "Nan Madol")
                        }
                    };
                    if has_nan_madol {
                        if !has_adjacency && !coast_or_lake {
                            let fallback_nbrs;
                            let nbrs = match self.map.cached_neighbor_indices() {
                                Some(adj) => adj[index].as_slice(),
                                None => {
                                    fallback_nbrs = self.map.neighbor_indices(index);
                                    fallback_nbrs.as_slice()
                                }
                            };
                            for &neighbor_index in nbrs {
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
            }
            ys
        })
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn scan_district_neighbors_uncached<'a>(
        &self,
        neighbor_indices: &[u32],
        tiles: &'a [crate::world::Tile],
        names: &AdjacencyNames,
        owner: Option<usize>,
        gaul: bool,
        tile_owner_city: Option<u32>,
        city_slots: &[u32],
        neighbors: &mut [Option<&'a crate::world::Tile>; 6],
        coast_or_lake: &mut bool,
        nearby: &mut NeighborDistricts,
        city_centers: &mut usize,
        summary: &mut NeighborAdjacencySummary,
    ) {
        for (slot, &neighbor_index) in neighbor_indices.iter().enumerate() {
            let ni = neighbor_index as usize;
            let nb = &tiles[ni];
            neighbors[slot] = Some(nb);
            if nb.terrain == names.mountain {
                summary.mountains += 1;
            } else if nb.terrain == names.coast || nb.terrain == names.lake {
                *coast_or_lake = true;
            }
            if let Some(feature) = nb.feature {
                if feature == names.forest {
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
            if nb.resource.is_some() {
                summary.resources += 1;
            }
            if let Some(imp) = nb.improvement {
                summary.improvement_mask |= 1u64 << (imp.id() & 63);
            }
            let named = nb.district.is_some() && !nb.pillaged;
            nearby.has_named |= named;
            if nb.district.is_some() || nb.district_foundation.is_some() {
                summary.has_district_or_foundation = true;
            }
            if nb.owner_city.is_some() {
                summary.has_owner_city = true;
            }
            let center_cid = city_slots.get(ni).copied().filter(|&id| id != u32::MAX);
            if center_cid.is_some() && nb.owner_city == center_cid {
                *city_centers += 1;
            }
            if !gaul {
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
                    nearby.general += 1;
                }
            }
        }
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
        mut detail: Option<&mut Vec<AdjacencySource>>,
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
        let mut paid = self.district_adjacency_with_neighbors_inner(
            dname,
            spec,
            tile,
            assume,
            detail.as_deref_mut(),
            family,
            &neighbors,
            nearby,
            true,
        );
        // A standing city's rule is already in. A plot nobody owns yet is
        // judged for the player who would found there.
        if let Some(pid) = planner.filter(|_| tile.owner_city.is_none()) {
            let names = AdjacencyNames::get();
            if let Some(rule) = LeaderAdjacency::of(&self.players[pid].civ, family, names) {
                let summary = with_district_adj_cache(&self.rules, |cache| {
                    NeighborAdjacencySummary::from_neighbors_cached(
                        &neighbors,
                        names,
                        cache,
                        assume.is_some_and(|plan| plan.foundations),
                    )
                });
                self.add_leader_adjacency(
                    rule,
                    tile,
                    &neighbors,
                    &summary,
                    Some(pid),
                    assume,
                    nearby,
                    None,
                    family,
                    names,
                    None,
                    detail.as_deref_mut(),
                    &mut paid,
                );
            }
            if let Some(appeal) = self.appeal_adjacency(pid, family, dpos) {
                Self::pay_appeal_adjacency(appeal, detail, &mut paid);
            }
        }
        paid
    }

    /// Add Australia's Appeal line, with its row in the ledger if one is kept.
    fn pay_appeal_adjacency(
        paid: Yields,
        detail: Option<&mut Vec<AdjacencySource>>,
        adj: &mut Yields,
    ) {
        adj.add(paid);
        if let Some(detail) = detail {
            detail.push(AdjacencySource {
                source: "appeal".to_string(),
                count: 1,
                percent: 0.0,
                yields: paid,
                raw: paid,
            });
        }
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
            AdjacencyCount::Coast => {
                let names = AdjacencyNames::get();
                neighbors
                    .iter()
                    .flatten()
                    .filter(|t| t.terrain == names.coast || t.terrain == names.lake)
                    .count()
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
        counts: &[u8; 18],
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: NeighborDistricts,
        city_centers: Option<usize>,
        assume: &crate::game::adjacency::PlanAssumption,
        cache: Option<&CachedDistrictAdj>,
    ) -> Yields {
        debug_assert!(tile.owner_city.is_none());
        let mut ys = [0.0f64; 6];
        let has_cached = summary.has_cached_counts;
        for rule in rules {
            let tiles = if rule.count_slot < CompactAdjacencyRule::SLOT_SCALAR_COUNT {
                let c = counts[rule.count_slot as usize];
                if c == 0 {
                    continue;
                }
                if c != u8::MAX {
                    c as usize
                } else {
                    self.count_adjacency_kind(
                        tile,
                        neighbors,
                        summary,
                        None,
                        Some(assume),
                        Some(nearby),
                        city_centers,
                        rule.kind,
                        cache,
                    )
                }
            } else if rule.count_slot == CompactAdjacencyRule::SLOT_IMPROVEMENT {
                match rule.kind {
                    AdjacencyCount::Improvement(imp)
                        if (summary.improvement_mask & (1u64 << (imp.id() & 63))) == 0 =>
                    {
                        continue;
                    }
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
                }
            } else if rule.count_slot == CompactAdjacencyRule::SLOT_FAMILY {
                if !nearby.has_named || !summary.has_district_or_foundation {
                    continue;
                }
                match rule.kind {
                    AdjacencyCount::Family(wanted)
                        if has_cached
                            && (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0 =>
                    {
                        continue;
                    }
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
                }
            } else {
                continue;
            };
            if tiles == 0 {
                continue;
            }
            let n = tiles as f64;
            let slot = rule.yield_slot as usize;
            if slot < 6 {
                ys[slot] += (n * rule.amount).trunc();
            } else {
                add_multi_yield_rule(&mut ys, n, &multi_yields[rule.multi_index as usize]);
            }
        }
        Yields {
            food: ys[0],
            production: ys[1],
            gold: ys[2],
            science: ys[3],
            culture: ys[4],
            faith: ys[5],
        }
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
        let gaul = owner_city.is_some_and(|city| is_gaul_civ(&self.players[city.owner].civ));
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

    #[inline]
    fn district_adjacency_cached_fast(
        &self,
        tile: &crate::world::Tile,
        owner_city: Option<&City>,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        cache: &CachedDistrictAdj,
        meta: CachedAdjMeta,
    ) -> Yields {
        let Some(compact_rules) = cache
            .rules_by_district
            .get(meta.dname.id() as usize)
            .and_then(|slot| slot.as_deref())
        else {
            return Yields::default();
        };
        let counts: [u8; 18] = [
            1,
            u8::from(tile.has_river()),
            summary.mountains,
            summary.forests,
            summary.jungles,
            summary.reefs,
            summary.gbrs,
            summary.geothermals,
            summary.pamukkales,
            summary.wonders,
            summary.resources,
            meta.nearby_general,
            meta.city_centers,
            summary.natural_wonders,
            summary.sea_resources,
            summary.strategic_resources,
            summary.luxury_resources,
            // No district's own rules count coast.
            0,
        ];
        let mut ys = [0.0f64; 6];
        for rule in compact_rules {
            let tiles = if rule.count_slot < CompactAdjacencyRule::SLOT_SCALAR_COUNT {
                let c = counts[rule.count_slot as usize];
                if c == 0 {
                    continue;
                }
                c as usize
            } else if rule.count_slot == CompactAdjacencyRule::SLOT_IMPROVEMENT {
                match rule.kind {
                    AdjacencyCount::Improvement(imp) => {
                        if (summary.improvement_mask & (1u64 << (imp.id() & 63))) == 0 {
                            continue;
                        }
                        neighbors
                            .iter()
                            .flatten()
                            .filter(|t| t.improvement == Some(imp))
                            .count()
                    }
                    _ => continue,
                }
            } else if rule.count_slot == CompactAdjacencyRule::SLOT_FAMILY {
                if (meta.flags & CachedAdjMeta::FLAG_HAS_NAMED) == 0
                    || !summary.has_district_or_foundation
                {
                    continue;
                }
                match rule.kind {
                    AdjacencyCount::Family(wanted) => {
                        if (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0 {
                            continue;
                        }
                        neighbors
                            .iter()
                            .flatten()
                            .filter(|t| {
                                !t.pillaged
                                    && t.district
                                        .is_some_and(|district| cache.family(district) == wanted)
                            })
                            .count()
                    }
                    _ => continue,
                }
            } else {
                continue;
            };
            if tiles == 0 {
                continue;
            }
            let n = tiles as f64;
            let slot = rule.yield_slot as usize;
            if slot < 6 {
                ys[slot] += (n * rule.amount).trunc();
            } else {
                add_multi_yield_rule(&mut ys, n, &cache.multi_yields[rule.multi_index as usize]);
            }
        }
        let mut adj = Yields {
            food: ys[0],
            production: ys[1],
            gold: ys[2],
            science: ys[3],
            culture: ys[4],
            faith: ys[5],
        };
        if let Some(city) = owner_city {
            let pid = city.owner;
            let family = cache.family(meta.dname);
            let names = cache.names;
            if (meta.flags & (CachedAdjMeta::FLAG_GAUL | CachedAdjMeta::FLAG_SPECIALTY))
                == (CachedAdjMeta::FLAG_GAUL | CachedAdjMeta::FLAG_SPECIALTY)
            {
                let nearby = NeighborDistricts {
                    general: usize::from(meta.nearby_general),
                    has_named: (meta.flags & CachedAdjMeta::FLAG_HAS_NAMED) != 0,
                };
                self.add_gaul_mine_adjacency(
                    tile,
                    neighbors,
                    summary,
                    Some(pid),
                    None,
                    Some(nearby),
                    Some(usize::from(meta.city_centers)),
                    family,
                    names,
                    Some(cache),
                    None,
                    &mut adj,
                );
            }
            if let Some(rule) = LeaderAdjacency::of(&self.players[pid].civ, family, names) {
                self.add_leader_adjacency(
                    rule,
                    tile,
                    neighbors,
                    summary,
                    Some(pid),
                    None,
                    Some(NeighborDistricts {
                        general: usize::from(meta.nearby_general),
                        has_named: (meta.flags & CachedAdjMeta::FLAG_HAS_NAMED) != 0,
                    }),
                    Some(usize::from(meta.city_centers)),
                    family,
                    names,
                    Some(cache),
                    None,
                    &mut adj,
                );
            }
            if let Some(paid) = self.appeal_adjacency(pid, family, tile.pos) {
                adj.add(paid);
            }
            if summary.mountains > 0
                && (family == names.commercial_hub
                    || family == names.industrial_zone
                    || family == names.theater_square)
                && self.cities.player_has_any_wonder(pid)
            {
                self.add_mountain_wonder_adjacency(
                    pid,
                    family,
                    summary.mountains,
                    names,
                    None,
                    &mut adj,
                );
            }
            if family == names.holy_site {
                self.add_holy_site_extra_adjacency(
                    pid,
                    city,
                    neighbors,
                    summary.forests,
                    names,
                    Some(cache),
                    None,
                    &mut adj,
                );
            }
            if adj != Yields::default() || self.query_memo.policy_reads_on.get() {
                let player = &self.players[pid];
                let mut percent = if player.attached_modifiers.is_empty()
                    && !self.query_memo.policy_reads_on.get()
                {
                    if player.policies.is_empty()
                        || player.anarchy_turns > 0
                        || meta.policy_slot == u8::MAX
                    {
                        0.0
                    } else {
                        cache.policy_adj_sum(&player.policies, meta.policy_slot as usize)
                    }
                } else {
                    self.slow_policy_adj_percent(pid, family, names)
                };
                if ((family == names.commercial_hub || family == names.harbor)
                    && !player.governor_roster.is_empty())
                    || (family == names.theater_square && !player.alliances.is_empty())
                {
                    percent += self.governor_and_vilnius_adj_percent(pid, city.id, family, names);
                }
                if percent != 0.0 {
                    let scale = percent / 100.0;
                    adj.add(Yields {
                        food: adj.food * scale,
                        production: adj.production * scale,
                        gold: adj.gold * scale,
                        science: adj.science * scale,
                        culture: adj.culture * scale,
                        faith: adj.faith * scale,
                    });
                }
            }
        }
        adj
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
            let counts = summary.count_slots(tile.has_river(), nearby, city_centers);
            let has_cached = summary.has_cached_counts;
            let mut ys = [0.0f64; 6];
            for rule in compact_rules {
                let tiles = if rule.count_slot < CompactAdjacencyRule::SLOT_SCALAR_COUNT {
                    let c = counts[rule.count_slot as usize];
                    if c == 0 {
                        continue;
                    }
                    if c != u8::MAX {
                        c as usize
                    } else {
                        self.count_adjacency_kind(
                            tile,
                            neighbors,
                            summary,
                            owner,
                            assume,
                            nearby,
                            city_centers,
                            rule.kind,
                            cache,
                        )
                    }
                } else if rule.count_slot == CompactAdjacencyRule::SLOT_IMPROVEMENT {
                    match rule.kind {
                        AdjacencyCount::Improvement(imp)
                            if (summary.improvement_mask & (1u64 << (imp.id() & 63))) == 0 =>
                        {
                            continue;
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
                    }
                } else if rule.count_slot == CompactAdjacencyRule::SLOT_FAMILY {
                    if nearby.is_some_and(|n| !n.has_named) || !summary.has_district_or_foundation {
                        continue;
                    }
                    match rule.kind {
                        AdjacencyCount::Family(wanted)
                            if has_cached
                                && (summary.family_mask & (1u64 << (wanted.id() & 63))) == 0 =>
                        {
                            continue;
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
                    }
                } else {
                    continue;
                };
                if tiles == 0 {
                    continue;
                }
                let n = tiles as f64;
                let slot = rule.yield_slot as usize;
                if slot < 6 {
                    ys[slot] += (n * rule.amount).trunc();
                } else {
                    add_multi_yield_rule(&mut ys, n, &multi_yields[rule.multi_index as usize]);
                }
            }
            adj = Yields {
                food: ys[0],
                production: ys[1],
                gold: ys[2],
                science: ys[3],
                culture: ys[4],
                faith: ys[5],
            };
        } else {
            self.district_adjacency_slow_rules(
                dname,
                spec,
                tile,
                owner,
                assume,
                detail.as_deref_mut(),
                neighbors,
                summary,
                nearby,
                city_centers,
                cache,
                &mut adj,
            );
        }
        if let Some(city) = owner_city {
            let pid = city.owner;
            if gaul
                && cached_info.map(|i| i.specialty).unwrap_or_else(|| {
                    spec.unwrap_or_else(|| &self.rules.districts[dname])
                        .specialty
                })
            {
                self.add_gaul_mine_adjacency(
                    tile,
                    neighbors,
                    summary,
                    owner,
                    assume,
                    nearby,
                    city_centers,
                    family,
                    names,
                    cache,
                    detail.as_deref_mut(),
                    &mut adj,
                );
            }
            if let Some(rule) = LeaderAdjacency::of(&self.players[pid].civ, family, names) {
                self.add_leader_adjacency(
                    rule,
                    tile,
                    neighbors,
                    summary,
                    owner,
                    assume,
                    nearby,
                    city_centers,
                    family,
                    names,
                    cache,
                    detail.as_deref_mut(),
                    &mut adj,
                );
            }
            if let Some(paid) = self.appeal_adjacency(pid, family, tile.pos) {
                Self::pay_appeal_adjacency(paid, detail.as_deref_mut(), &mut adj);
            }
            if summary.mountains > 0
                && (family == names.commercial_hub
                    || family == names.industrial_zone
                    || family == names.theater_square)
                && self.cities.player_has_any_wonder(pid)
            {
                self.add_mountain_wonder_adjacency(
                    pid,
                    family,
                    summary.mountains,
                    names,
                    detail.as_deref_mut(),
                    &mut adj,
                );
            }
            if family == names.holy_site {
                self.add_holy_site_extra_adjacency(
                    pid,
                    city,
                    neighbors,
                    summary.forests,
                    names,
                    cache,
                    detail.as_deref_mut(),
                    &mut adj,
                );
            }
            // The six adjacency-card families include unique replacements.
            // When base adjacency is zero (and policy read tracing is off),
            // scaling zero produces zero yields and no ledger line.
            if include_percent_bonus
                && (adj != Yields::default() || self.query_memo.policy_reads_on.get())
            {
                let player = &self.players[pid];
                let mut percent = match cache {
                    Some(c)
                        if player.attached_modifiers.is_empty()
                            && !self.query_memo.policy_reads_on.get() =>
                    {
                        if player.policies.is_empty() || player.anarchy_turns > 0 {
                            0.0
                        } else {
                            let slot = match cached_info {
                                Some(info) if info.policy_slot != u8::MAX => {
                                    info.policy_slot as usize
                                }
                                Some(_) => usize::MAX,
                                None if family == names.campus => 0,
                                None if family == names.holy_site => 1,
                                None if family == names.commercial_hub => 2,
                                None if family == names.harbor => 3,
                                None if family == names.theater_square => 4,
                                None if family == names.industrial_zone => 5,
                                None => usize::MAX,
                            };
                            if slot != usize::MAX {
                                c.policy_adj_sum(&player.policies, slot)
                            } else {
                                0.0
                            }
                        }
                    }
                    _ => self.slow_policy_adj_percent(pid, family, names),
                };
                if ((family == names.commercial_hub || family == names.harbor)
                    && !player.governor_roster.is_empty())
                    || (family == names.theater_square && !player.alliances.is_empty())
                {
                    percent += self.governor_and_vilnius_adj_percent(pid, city.id, family, names);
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
                        Self::push_adjacency_bonus_detail(detail, percent, bonus);
                    }
                }
            }
        }
        adj
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn add_gaul_mine_adjacency(
        &self,
        tile: &crate::world::Tile,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        owner: Option<usize>,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        family: Name,
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
        detail: Option<&mut Vec<AdjacencySource>>,
        adj: &mut Yields,
    ) {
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
        if let Some(detail) = detail {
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

    #[cold]
    #[inline(never)]
    fn add_mountain_wonder_adjacency(
        &self,
        pid: usize,
        family: Name,
        mountains: u8,
        names: &AdjacencyNames,
        detail: Option<&mut Vec<AdjacencySource>>,
        adj: &mut Yields,
    ) {
        if self.empire_wonder_effect(pid, names.mountain_wonder_adj) <= 0.0 {
            return;
        }
        let mut paid = Yields::default();
        if family == names.commercial_hub {
            paid.gold = mountains as f64;
        } else if family == names.industrial_zone {
            paid.production = mountains as f64;
        } else if family == names.theater_square {
            paid.culture = mountains as f64;
        }
        adj.add(paid);
        if let Some(detail) = detail {
            if paid != Yields::default() {
                detail.push(AdjacencySource {
                    source: "wonder_mountain".to_string(),
                    count: usize::from(mountains),
                    percent: 0.0,
                    yields: paid,
                    raw: paid,
                });
            }
        }
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn add_holy_site_extra_adjacency(
        &self,
        pid: usize,
        city: &City,
        neighbors: &[Option<&crate::world::Tile>; 6],
        forests: u8,
        names: &AdjacencyNames,
        cache: Option<&CachedDistrictAdj>,
        mut detail: Option<&mut Vec<AdjacencySource>>,
        adj: &mut Yields,
    ) {
        // ★ Desert Folklore, Dance of the Aurora and Sacred Path are
        // ONE modifier over three plot tests, so this is one predicate
        // rather than three special cases.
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
                            .filter(|t| t.terrain == plot_name || t.feature == Some(plot_name))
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
                            .filter(|t| t.terrain == plot_name || t.feature == Some(plot_name))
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
        if forests > 0 && !city.buildings.is_empty() {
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
                    faith: forests as f64 * per_wood,
                    ..Yields::default()
                };
                adj.add(paid);
                if let Some(detail) = detail {
                    if paid.faith != 0.0 {
                        detail.push(AdjacencySource {
                            source: "building_woods".to_string(),
                            count: usize::from(forests),
                            percent: 0.0,
                            yields: paid,
                            raw: paid,
                        });
                    }
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn slow_policy_adj_percent(&self, pid: usize, family: Name, names: &AdjacencyNames) -> f64 {
        let player = &self.players[pid];
        if player.policies.is_empty()
            && player.attached_modifiers.is_empty()
            && !self.query_memo.policy_reads_on.get()
        {
            return 0.0;
        }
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
    }

    #[cold]
    #[inline(never)]
    fn governor_and_vilnius_adj_percent(
        &self,
        pid: usize,
        cid: u32,
        family: Name,
        names: &AdjacencyNames,
    ) -> f64 {
        let player = &self.players[pid];
        let mut percent = 0.0;
        if (family == names.commercial_hub || family == names.harbor)
            && !player.governor_roster.is_empty()
            && player.governor_roster.values().any(|s| s.city == Some(cid))
        {
            percent += self.governor_effect(pid, cid, names.commercial_harbor_adj_pct);
        }
        if family == names.theater_square
            && !player.alliances.is_empty()
            && self.grants_city_state_unique_bonus(pid, "Vilnius")
        {
            percent += 50.0 * self.highest_active_alliance_level(pid) as f64;
        }
        percent
    }

    #[cold]
    #[inline(never)]
    fn push_adjacency_bonus_detail(detail: &mut Vec<AdjacencySource>, percent: f64, bonus: Yields) {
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

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_slow_rules(
        &self,
        dname: Name,
        spec: Option<&crate::rules::DistrictSpec>,
        tile: &crate::world::Tile,
        owner: Option<usize>,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        mut detail: Option<&mut Vec<AdjacencySource>>,
        neighbors: &[Option<&crate::world::Tile>; 6],
        summary: &NeighborAdjacencySummary,
        nearby: Option<NeighborDistricts>,
        city_centers: Option<usize>,
        cache: Option<&CachedDistrictAdj>,
        adj: &mut Yields,
    ) {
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
