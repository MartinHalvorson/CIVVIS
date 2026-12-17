//! Amenities: what a city needs, where its amenities come from, and what
//! they do.
//!
//! Luxuries (`empire_luxuries`, `shared_luxuries`, `luxury_access_count`,
//! the per-city luxury allocation), a city's required and local amenities,
//! `city_amenities` and the surplus, war weariness, and the yield and growth
//! multipliers amenities apply.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock, Weak};

use super::*;
use crate::shared_sort::SharedSort;

const BLDG_AMENITY_LOCAL: u8 = 1;
const BLDG_AMENITY_GOV: u8 = 2;
const BLDG_AMENITY_GEO: u8 = 4;
const BLDG_AMENITY_LUX: u8 = 8;

#[derive(Clone, Copy, Default)]
struct BuildingAmenityEntry {
    amenity: f64,
    powered_amenity: f64,
    gov_amenity: f64,
    geo_amenity: f64,
    lux_amenity: f64,
    district_family: Option<Name>,
    is_city_center: bool,
}

const FEAT_AMENITY_GEOTHERMAL: u8 = 1;
const FEAT_AMENITY_LOCAL: u8 = 2;
const FEAT_AMENITY_ENT_ADJ: u8 = 4;

const IMP_AMENITY_NATIONAL_PARK: u8 = 1;
const IMP_AMENITY_MOUND: u8 = 2;
const IMP_AMENITY_LOCAL: u8 = 4;
const IMP_AMENITY_CITY_PARK_WATER: u8 = 8;

pub(crate) struct AmenityRuleTables {
    feature_flags: Vec<u8>,
    feature_city_amenity: Vec<f64>,
    feature_ent_adj_amenity: Vec<f64>,
    improvement_flags: Vec<u8>,
    improvement_amenity: Vec<f64>,
    improvement_adj_water_amenity: Vec<f64>,
    building_flags: Vec<u8>,
    building_entries: Vec<BuildingAmenityEntry>,
    /// 0 = other, 1 = luxury, 2 = bonus (indexed by `Name::id()`).
    resource_class: Vec<u8>,
    /// Primary improvement required to connect each resource (`None` if empty/unknown),
    /// indexed by `Name::id()`.
    resource_req_imp: Vec<Option<Name>>,
    /// Slice `(start, len)` into `resource_extra_imps` of additional improvements
    /// whose `spec.resources` lists this resource, indexed by `Name::id()`.
    resource_extra_imp_range: Vec<(u16, u16)>,
    resource_extra_imps: Vec<Name>,
    /// True when the resource requires a tech or civic unlock before connecting.
    resource_needs_unlock: Vec<bool>,
    palace_amenity: f64,
    district_specialty: Vec<bool>,
    district_family: Vec<Option<Name>>,
    /// `(base_amenity, geothermal_amenity)` indexed by district `Name::id()`.
    district_amenity: Vec<(f64, f64)>,
    wonder_local_amenity: Vec<f64>,
    wonder_has_special_amenity: Vec<bool>,
    unit_is_military: Vec<bool>,
    pub(super) improvement_housing: Vec<f64>,
    /// Extra housing per improvement indexed by `Name::id()`:
    /// `[colonialism, cultural_heritage (mound), civil_service (mekewap), civil_engineering (kampung)]`.
    pub(super) improvement_housing_civic: Vec<[f64; 4]>,
    /// 8 empire-wide policy amenity effects indexed by policy `Name::id()`:
    /// `[city_amenities, stadium_amenity, large_city_amenity, amenity_at_1_district,
    ///   garrison_amenity, amenity_at_2_districts, amenity_at_3_districts, governor_amenity]`.
    policy_amenities: Vec<[f64; 8]>,
    /// Regional building tables indexed by building `Name::id()`.
    building_regional_range: Vec<i32>,
    building_mexico_bonus_range: Vec<i32>,
    building_regional_district: Vec<Option<Name>>,
    building_is_iz: Vec<bool>,
    building_regional_group: Vec<String>,
    building_base_yields: Vec<Yields>,
    building_powered_yields: Vec<Yields>,
    building_base_amenity: Vec<f64>,
    building_powered_amenity: Vec<f64>,
    building_has_powered_regional: Vec<bool>,
    /// True when building `Name::id()` can affect local/regional amenities or
    /// luxury allocations (excluding plain buildings like Monuments/Libraries/Markets).
    building_affects_luxury_alloc: Vec<bool>,
}

impl AmenityRuleTables {
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = AmenityNames::get();
        let mut max_feat = 0usize;
        for (name, _) in &rules.features {
            max_feat = max_feat.max(name.id() as usize);
        }
        max_feat = max_feat.max(names.geothermal_fissure.id() as usize);
        let mut feature_flags = vec![0u8; max_feat + 1];
        let mut feature_city_amenity = vec![0.0; max_feat + 1];
        let mut feature_ent_adj_amenity = vec![0.0; max_feat + 1];
        feature_flags[names.geothermal_fissure.id() as usize] |= FEAT_AMENITY_GEOTHERMAL;
        for (name, spec) in &rules.features {
            if !spec.effects.is_empty() {
                let idx = name.id() as usize;
                let ca = spec.effects.get("city_amenity").copied().unwrap_or(0.0);
                let ea = spec
                    .effects
                    .get("entertainment_complex_adjacent_amenity")
                    .copied()
                    .unwrap_or(0.0);
                feature_city_amenity[idx] = ca;
                feature_ent_adj_amenity[idx] = ea;
                if ca != 0.0 {
                    feature_flags[idx] |= FEAT_AMENITY_LOCAL;
                }
                if ea != 0.0 {
                    feature_flags[idx] |= FEAT_AMENITY_ENT_ADJ;
                }
            }
        }
        let mut max_imp = 0usize;
        for (name, _) in &rules.improvements {
            max_imp = max_imp.max(name.id() as usize);
        }
        let mound = names.mound;
        let mekewap = crate::name!("mekewap");
        let kampung = crate::name!("kampung");
        max_imp = max_imp
            .max(names.national_park.id() as usize)
            .max(mound.id() as usize)
            .max(names.city_park.id() as usize);
        let mut improvement_flags = vec![0u8; max_imp + 1];
        let mut improvement_amenity = vec![0.0; max_imp + 1];
        let mut improvement_adj_water_amenity = vec![0.0; max_imp + 1];
        let mut improvement_housing = vec![0.0; max_imp + 1];
        let mut improvement_housing_civic = vec![[0.0; 4]; max_imp + 1];
        improvement_flags[names.national_park.id() as usize] |= IMP_AMENITY_NATIONAL_PARK;
        improvement_flags[mound.id() as usize] |= IMP_AMENITY_MOUND;
        for (name, spec) in &rules.improvements {
            let idx = name.id() as usize;
            improvement_housing[idx] = spec.housing;
            if !spec.effects.is_empty() {
                let ia = spec.effects.get("amenity").copied().unwrap_or(0.0);
                let wa = spec
                    .effects
                    .get("adjacent_water_amenity")
                    .copied()
                    .unwrap_or(0.0);
                improvement_amenity[idx] = ia;
                improvement_adj_water_amenity[idx] = wa;
                if ia != 0.0 {
                    improvement_flags[idx] |= IMP_AMENITY_LOCAL;
                }
                if *name == names.city_park && wa != 0.0 {
                    improvement_flags[idx] |= IMP_AMENITY_CITY_PARK_WATER;
                }
                improvement_housing_civic[idx][0] = spec
                    .effects
                    .get("housing_after_colonialism")
                    .copied()
                    .unwrap_or(0.0);
                if *name == mound {
                    improvement_housing_civic[idx][1] = spec
                        .effects
                        .get("housing_after_cultural_heritage")
                        .copied()
                        .unwrap_or(0.0);
                }
                if *name == mekewap {
                    improvement_housing_civic[idx][2] = spec
                        .effects
                        .get("housing_after_civil_service")
                        .copied()
                        .unwrap_or(0.0);
                }
                if *name == kampung {
                    improvement_housing_civic[idx][3] = spec
                        .effects
                        .get("housing_after_civil_engineering")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
        }
        let city_center_name = crate::name!("city_center");
        let resolve_district_family = |mut d: Name| -> Name {
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(d).and_then(|s| s.replaces) else {
                    break;
                };
                d = parent;
            }
            d
        };
        let mut max_bldg = 0usize;
        for (name, _) in &rules.buildings {
            max_bldg = max_bldg.max(name.id() as usize);
        }
        let mut building_flags = vec![0u8; max_bldg + 1];
        let mut building_entries = vec![BuildingAmenityEntry::default(); max_bldg + 1];
        let local_set = &rules.effect_index.local_amenity_buildings;
        for (name, spec) in &rules.buildings {
            let mut flags = 0u8;
            let mut entry = BuildingAmenityEntry::default();
            if local_set.contains_name(*name) {
                flags |= BLDG_AMENITY_LOCAL;
                entry.amenity = spec.amenity;
                if !spec.effects.is_empty() {
                    entry.powered_amenity =
                        spec.effects.get_name(names.powered_amenity).unwrap_or(0.0);
                }
            }
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(names.governor_city_amenity) {
                    flags |= BLDG_AMENITY_GOV;
                    entry.gov_amenity = val;
                }
                if let Some(val) = spec.effects.get_name(names.geothermal_fissure_amenity) {
                    flags |= BLDG_AMENITY_GEO;
                    entry.geo_amenity = val;
                }
                if let Some(val) = spec.effects.get_name(names.city_luxury_amenity) {
                    flags |= BLDG_AMENITY_LUX;
                    entry.lux_amenity = val;
                }
            }
            let idx = name.id() as usize;
            building_flags[idx] = flags;
            if flags != 0 {
                match spec.district {
                    None => {
                        entry.is_city_center = true;
                    }
                    Some(d) if d == city_center_name => {
                        entry.is_city_center = true;
                        entry.district_family = Some(city_center_name);
                    }
                    Some(d) => {
                        let fam = resolve_district_family(d);
                        entry.is_city_center = fam == city_center_name;
                        entry.district_family = Some(fam);
                    }
                }
                building_entries[idx] = entry;
            }
        }
        let mut max_res = 0usize;
        for (name, _) in &rules.resources {
            max_res = max_res.max(name.id() as usize);
        }
        let mut resource_class = vec![0u8; max_res + 1];
        let mut resource_req_imp = vec![None; max_res + 1];
        let mut resource_extra_imp_range = vec![(0u16, 0u16); max_res + 1];
        let mut resource_extra_imps: Vec<Name> = Vec::new();
        let mut resource_needs_unlock = vec![false; max_res + 1];
        for (&name, spec) in &rules.resources {
            let idx = name.id() as usize;
            resource_class[idx] = match spec.class.as_str() {
                "luxury" => 1,
                "bonus" => 2,
                _ => 0,
            };
            if !spec.improvement.is_empty() {
                resource_req_imp[idx] = Some(Name::new(&spec.improvement));
            }
            resource_needs_unlock[idx] = spec.tech.is_some() || spec.civic.is_some();
            let start = resource_extra_imps.len();
            for (&imp_name, imp_spec) in &rules.improvements {
                if imp_spec.resources.contains(&name) && resource_req_imp[idx] != Some(imp_name) {
                    resource_extra_imps.push(imp_name);
                }
            }
            let len = resource_extra_imps.len() - start;
            resource_extra_imp_range[idx] = (start as u16, len as u16);
        }
        let palace_amenity = rules
            .buildings
            .get_interned(names.palace)
            .map_or(0.0, |spec| spec.amenity);
        let mut max_dist = 0usize;
        for (name, _) in &rules.districts {
            max_dist = max_dist.max(name.id() as usize);
        }
        let mut district_specialty = vec![false; max_dist + 1];
        let mut district_family = vec![None; max_dist + 1];
        let mut district_amenity = vec![(0.0, 0.0); max_dist + 1];
        for (&name, spec) in &rules.districts {
            let idx = name.id() as usize;
            district_specialty[idx] = spec.specialty;
            district_family[idx] = Some(spec.replaces.unwrap_or(name));
            let geo_am = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get("geothermal_amenity")
                    .copied()
                    .unwrap_or(0.0)
            };
            district_amenity[idx] = (spec.amenity, geo_am);
        }
        let mut max_wonder = 0usize;
        for &name in rules.wonders.keys() {
            max_wonder = max_wonder.max(name.id() as usize);
        }
        let mut wonder_local_amenity = vec![0.0; max_wonder + 1];
        let mut wonder_has_special_amenity = vec![false; max_wonder + 1];
        for (&name, spec) in &rules.wonders {
            let idx = name.id() as usize;
            if spec.regional_range <= 0 {
                wonder_local_amenity[idx] = spec.amenity;
            }
            if !spec.effects.is_empty()
                && (spec
                    .effects
                    .get_name(names.improvement_amenity_range)
                    .is_some()
                    || spec
                        .effects
                        .get_name(names.adjacent_lake_amenity)
                        .unwrap_or(0.0)
                        != 0.0)
            {
                wonder_has_special_amenity[idx] = true;
            }
        }
        let mut max_unit = 0usize;
        for (name, _) in &rules.units {
            max_unit = max_unit.max(name.id() as usize);
        }
        let mut unit_is_military = vec![false; max_unit + 1];
        for (name, spec) in &rules.units {
            unit_is_military[name.id() as usize] = spec.class == "military";
        }
        let mut max_pol = 0usize;
        for (name, _) in &rules.policies {
            max_pol = max_pol.max(name.id() as usize);
        }
        let mut policy_amenities = vec![[0.0f64; 8]; max_pol + 1];
        for (name, spec) in &rules.policies {
            if !spec.effects.is_empty() {
                policy_amenities[name.id() as usize] = [
                    spec.effects.get_name(names.city_amenities).unwrap_or(0.0),
                    spec.effects.get_name(names.stadium_amenity).unwrap_or(0.0),
                    spec.effects
                        .get_name(names.large_city_amenity)
                        .unwrap_or(0.0),
                    spec.effects
                        .get_name(names.amenity_at_1_district)
                        .unwrap_or(0.0),
                    spec.effects.get_name(names.garrison_amenity).unwrap_or(0.0),
                    spec.effects
                        .get_name(names.amenity_at_2_districts)
                        .unwrap_or(0.0),
                    spec.effects
                        .get_name(names.amenity_at_3_districts)
                        .unwrap_or(0.0),
                    spec.effects.get_name(names.governor_amenity).unwrap_or(0.0),
                ];
            }
        }
        let district_family_of = |d: Name| -> Name {
            rules
                .districts
                .get_interned(d)
                .and_then(|s| s.replaces)
                .unwrap_or(d)
        };
        let mut building_regional_range = vec![0i32; max_bldg + 1];
        let mut building_mexico_bonus_range = vec![0i32; max_bldg + 1];
        let mut building_regional_district = vec![None; max_bldg + 1];
        let mut building_is_iz = vec![false; max_bldg + 1];
        let mut building_regional_group = vec![String::new(); max_bldg + 1];
        let mut building_base_yields = vec![Yields::default(); max_bldg + 1];
        let mut building_powered_yields = vec![Yields::default(); max_bldg + 1];
        let mut building_base_amenity = vec![0.0f64; max_bldg + 1];
        let mut building_powered_amenity = vec![0.0f64; max_bldg + 1];
        let mut building_has_powered_regional = vec![false; max_bldg + 1];
        let mut building_affects_luxury_alloc = vec![false; max_bldg + 1];
        let gov_plaza = crate::name!("government_plaza");
        for (&name, spec) in &rules.buildings {
            let idx = name.id() as usize;
            building_regional_range[idx] = spec.regional_range;
            building_regional_district[idx] = spec.district;
            if let Some(d) = spec.district {
                let fam = district_family_of(d);
                if fam == names.industrial_zone {
                    building_is_iz[idx] = true;
                    building_mexico_bonus_range[idx] = 3;
                } else if fam == names.entertainment_complex || fam == names.water_park {
                    building_mexico_bonus_range[idx] = 3;
                }
            }
            if spec.regional_range > 0 || building_mexico_bonus_range[idx] > 0 {
                building_regional_group[idx] = regional_group(name, spec).to_string();
                let base_y = spec.yields;
                let mut pow_y = base_y;
                Game::add_powered_building_yields(spec, &mut pow_y);
                let base_a = spec.amenity;
                let pow_a = base_a
                    + if !spec.effects.is_empty() {
                        spec.effects.get_name(names.powered_amenity).unwrap_or(0.0)
                    } else {
                        0.0
                    };
                building_base_yields[idx] = base_y;
                building_powered_yields[idx] = pow_y;
                building_base_amenity[idx] = base_a;
                building_powered_amenity[idx] = pow_a;
                building_has_powered_regional[idx] = pow_y != base_y || pow_a != base_a;
            }
            building_affects_luxury_alloc[idx] = building_flags[idx] != 0
                || spec.regional_range > 0
                || !spec.regional_group.is_empty()
                || spec.power != 0.0
                || spec.amenity != 0.0
                || spec.worship_belief.is_some()
                || spec.district == Some(gov_plaza)
                || spec.effects.iter_named().any(|(k, _)| {
                    let ks = k.as_str();
                    ks.contains("amenit")
                        || ks.contains("regional")
                        || ks.contains("power")
                        || ks.contains("luxury")
                });
        }
        Self {
            feature_flags,
            feature_city_amenity,
            feature_ent_adj_amenity,
            improvement_flags,
            improvement_amenity,
            improvement_adj_water_amenity,
            building_flags,
            building_entries,
            resource_class,
            resource_req_imp,
            resource_extra_imp_range,
            resource_extra_imps,
            resource_needs_unlock,
            palace_amenity,
            district_specialty,
            district_family,
            district_amenity,
            wonder_local_amenity,
            wonder_has_special_amenity,
            unit_is_military,
            improvement_housing,
            improvement_housing_civic,
            policy_amenities,
            building_regional_range,
            building_mexico_bonus_range,
            building_regional_district,
            building_is_iz,
            building_regional_group,
            building_base_yields,
            building_powered_yields,
            building_base_amenity,
            building_powered_amenity,
            building_has_powered_regional,
            building_affects_luxury_alloc,
        }
    }
}

#[inline]
pub(super) fn with_amenity_rule_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&AmenityRuleTables) -> R,
) -> R {
    let tables = rules
        .amenity_rule_tables
        .get_or_init(|| AmenityRuleTables::build(rules));
    f(tables)
}

#[cfg(test)]
mod tests;

struct AmenityNames {
    city_amenities: Name,
    palace: Name,
    canal: Name,
    dam: Name,
    canal_dam_amenity: Name,
    commercial_hub: Name,
    holy_site: Name,
    stadium: Name,
    stadium_amenity: Name,
    powered_amenity: Name,
    governor_city_amenity: Name,
    geothermal_fissure: Name,
    entertainment_complex: Name,
    mound: Name,
    city_park: Name,
    geothermal_fissure_amenity: Name,
    city_luxury_amenity: Name,
    improvement_amenity_range: Name,
    adjacent_lake_amenity: Name,
    natural_history: Name,
    amenity_two_specialty: Name,
    national_park: Name,
    large_city_amenity: Name,
    amenity_at_1_district: Name,
    garrison_amenity: Name,
    amenity_at_2_districts: Name,
    amenity_at_3_districts: Name,
    governor_amenity: Name,
    regional_industry_all: Name,
    industrial_zone: Name,
    water_park: Name,
    regional_faith: Name,
    regional_faith_range: Name,
    cinnamon: Name,
    cloves: Name,
    lake: Name,
    camp: Name,
    pasture: Name,
    plantation: Name,
}

impl AmenityNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<AmenityNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            city_amenities: Name::new("city_amenities"),
            palace: Name::new("palace"),
            canal: Name::new("canal"),
            dam: Name::new("dam"),
            canal_dam_amenity: Name::new("canal_dam_amenity"),
            commercial_hub: Name::new("commercial_hub"),
            holy_site: Name::new("holy_site"),
            stadium: Name::new("stadium"),
            stadium_amenity: Name::new("stadium_amenity"),
            powered_amenity: Name::new("powered_amenity"),
            governor_city_amenity: Name::new("governor_city_amenity"),
            geothermal_fissure: Name::new("geothermal_fissure"),
            entertainment_complex: Name::new("entertainment_complex"),
            mound: Name::new("mound"),
            city_park: Name::new("city_park"),
            geothermal_fissure_amenity: Name::new("geothermal_fissure_amenity"),
            city_luxury_amenity: Name::new("city_luxury_amenity"),
            improvement_amenity_range: Name::new("improvement_amenity_range"),
            adjacent_lake_amenity: Name::new("adjacent_lake_amenity"),
            natural_history: Name::new("natural_history"),
            amenity_two_specialty: Name::new("amenity_two_specialty"),
            national_park: Name::new("national_park"),
            large_city_amenity: Name::new("large_city_amenity"),
            amenity_at_1_district: Name::new("amenity_at_1_district"),
            garrison_amenity: Name::new("garrison_amenity"),
            amenity_at_2_districts: Name::new("amenity_at_2_districts"),
            amenity_at_3_districts: Name::new("amenity_at_3_districts"),
            governor_amenity: Name::new("governor_amenity"),
            regional_industry_all: Name::new("regional_industry_all"),
            industrial_zone: Name::new("industrial_zone"),
            water_park: Name::new("water_park"),
            regional_faith: Name::new("regional_faith"),
            regional_faith_range: Name::new("regional_faith_range"),
            cinnamon: crate::name!("cinnamon"),
            cloves: crate::name!("cloves"),
            lake: Name::new("lake"),
            camp: Name::new("camp"),
            pasture: Name::new("pasture"),
            plantation: Name::new("plantation"),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LuxuryAllocBoardKey {
    rules_ptr: usize,
    pid: usize,
    tiles_state_id: u64,
    player_sig: u64,
    other_sig: u64,
    war_deals_pol_sig: u64,
    owner_cities_sig: u64,
    garrison_sig: u64,
}

struct LuxuryAllocBoardSlot {
    key: LuxuryAllocBoardKey,
    rules_weak: Weak<crate::rules::Rules>,
    secondary_tiles_state_id: u64,
    alloc: Arc<BTreeMap<u32, i64>>,
    local_amenities: Arc<Vec<(u32, i64)>>,
    no_national_parks: bool,
    last_use: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LuxuryAllocFastKey {
    rules_ptr: usize,
    pid: usize,
    tiles_state_id: u64,
    cities_owners_ptr: usize,
    owner_policies_sig: u64,
    turn: u32,
    ext_sig: u64,
}

type LuxuryAllocCached = (Arc<BTreeMap<u32, i64>>, Arc<Vec<(u32, i64)>>, bool);

struct LuxuryAllocFastEntry {
    key: LuxuryAllocFastKey,
    rules_weak: Weak<crate::rules::Rules>,
    cities_owners_weak: Weak<Vec<u16>>,
    players: Vec<(Weak<crate::game::Player>, usize, u64)>,
    has_garrison_policy: bool,
    units_ptr: usize,
    units_weak: Option<Weak<crate::idmap::IdMap<Arc<crate::game::Unit>>>>,
    units_epoch: u64,
    alloc: Arc<BTreeMap<u32, i64>>,
    local_amenities: Arc<Vec<(u32, i64)>>,
    no_national_parks: bool,
}

#[inline]
fn hash_amenity_policies(policies: &std::collections::BTreeSet<Name>) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = policies.len() as u64;
    for &p in policies {
        h = (h ^ u64::from(p.id())).wrapping_mul(MUL);
    }
    h ^ (h >> 29)
}

const LUXURY_ALLOC_FAST_CAP: usize = 32;

struct LuxuryAllocBoardSet {
    ways: [Option<LuxuryAllocBoardSlot>; 8],
    clock: u32,
}

impl LuxuryAllocBoardSet {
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
fn luxury_alloc_set_index(key: &LuxuryAllocBoardKey) -> usize {
    (key.pid.wrapping_mul(0x9E37_79B9) ^ (key.other_sig as usize) ^ (key.owner_cities_sig as usize))
        & 127
}

thread_local! {
    static LUXURY_ALLOC_BOARD_CACHE: RefCell<[LuxuryAllocBoardSet; 128]> =
        const { RefCell::new([LuxuryAllocBoardSet::EMPTY; 128]) };
    static LUXURY_ALLOC_FAST_CACHE: RefCell<Vec<LuxuryAllocFastEntry>> =
        const { RefCell::new(Vec::new()) };
}

#[inline]
fn amenity_cache_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_AMENITY_CACHE_AUDIT").is_some())
}

struct EmpireLocalAmenityCtx {
    tracing_policies: bool,
    policy_city_amenities: f64,
    policy_stadium_amenity: f64,
    policy_large_city_amenity: f64,
    policy_at_1_district: f64,
    policy_garrison_amenity: f64,
    policy_at_2_districts: f64,
    policy_at_3_districts: f64,
    policy_governor_amenity: f64,
    gov_effects: crate::rules::GovEffects,
    war_weariness_loss: i64,
    has_governors: bool,
    regional_slots: Arc<Vec<RegionalSlot>>,
    regional_amenity_wonders: Vec<(Pos, i32, f64)>,
    muscat: Cell<Option<bool>>,
}

/// Give each copy to the cities with the lowest current surplus, breaking
/// ties by city id. Carry the surplus with the city through each sort, so
/// comparisons need no tree lookups. Each new copy sees all earlier grants.
fn split_luxuries(
    cities: impl Iterator<Item = (u32, i64)>,
    reaches: impl AsRef<[usize]>,
) -> BTreeMap<u32, i64> {
    let reaches = reaches.as_ref();
    type SplitBufs = (Vec<(u32, i64, i64)>, Vec<(u32, i64, i64)>);
    thread_local! {
        static SPLIT_BUFS: std::cell::RefCell<SplitBufs> =
            const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    SPLIT_BUFS.with(|cell| {
        let (ranked, scratch) = &mut *cell.borrow_mut();
        ranked.clear();
        ranked.extend(cities.map(|(id, surplus)| (id, surplus, 0)));
        let n = ranked.len();
        if !reaches.is_empty() && n > 0 {
            ranked.sort_by_key_shared(|&(id, surplus, _)| (surplus, id));
            for &reach in reaches {
                let take = reach.min(n);
                for (_, surplus, given) in ranked.iter_mut().take(take) {
                    *surplus += 1;
                    *given += 1;
                }
                if take > 0
                    && take < n
                    && (ranked[take - 1].1, ranked[take - 1].0) > (ranked[take].1, ranked[take].0)
                {
                    // Both `ranked[..take]` and `ranked[take..]` remain strictly
                    // sorted by `(surplus, id)`; merge them in O(n).
                    scratch.clear();
                    scratch.reserve(n);
                    let mut i = 0;
                    let mut j = take;
                    while i < take && j < n {
                        if (ranked[i].1, ranked[i].0) <= (ranked[j].1, ranked[j].0) {
                            scratch.push(ranked[i]);
                            i += 1;
                        } else {
                            scratch.push(ranked[j]);
                            j += 1;
                        }
                    }
                    scratch.extend_from_slice(&ranked[i..take]);
                    scratch.extend_from_slice(&ranked[j..n]);
                    std::mem::swap(ranked, scratch);
                }
            }
        }
        ranked.iter().map(|&(id, _, given)| (id, given)).collect()
    })
}

/// Same distribution as [`split_luxuries`], returning only `target`'s share
/// without allocating a `BTreeMap`.
fn split_luxuries_for(
    cities: impl Iterator<Item = (u32, i64)>,
    reaches: &[usize],
    target: u32,
) -> i64 {
    type SplitBufs = (Vec<(u32, i64, i64)>, Vec<(u32, i64, i64)>);
    thread_local! {
        static SPLIT_FOR_BUFS: std::cell::RefCell<SplitBufs> =
            const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
    }
    SPLIT_FOR_BUFS.with(|cell| {
        let (ranked, scratch) = &mut *cell.borrow_mut();
        ranked.clear();
        ranked.extend(cities.map(|(id, surplus)| (id, surplus, 0)));
        let n = ranked.len();
        if !reaches.is_empty() && n > 0 {
            ranked.sort_by_key_shared(|&(id, surplus, _)| (surplus, id));
            for &reach in reaches {
                let take = reach.min(n);
                for (_, surplus, given) in ranked.iter_mut().take(take) {
                    *surplus += 1;
                    *given += 1;
                }
                if take > 0
                    && take < n
                    && (ranked[take - 1].1, ranked[take - 1].0) > (ranked[take].1, ranked[take].0)
                {
                    scratch.clear();
                    scratch.reserve(n);
                    let mut i = 0;
                    let mut j = take;
                    while i < take && j < n {
                        if (ranked[i].1, ranked[i].0) <= (ranked[j].1, ranked[j].0) {
                            scratch.push(ranked[i]);
                            i += 1;
                        } else {
                            scratch.push(ranked[j]);
                            j += 1;
                        }
                    }
                    scratch.extend_from_slice(&ranked[i..take]);
                    scratch.extend_from_slice(&ranked[j..n]);
                    std::mem::swap(ranked, scratch);
                }
            }
        }
        ranked
            .iter()
            .find_map(|&(id, _, given)| (id == target).then_some(given))
            .unwrap_or(0)
    })
}

fn regional_group(building: Name, spec: &crate::rules::BuildingSpec) -> &str {
    if spec.regional_group.is_empty() {
        spec.replaces.unwrap_or(building).as_str()
    } else {
        &spec.regional_group
    }
}

impl Game {
    /// Montezuma: he approves of luxuries he already enjoys, and covets the
    /// ones he does not.
    pub(super) fn shared_luxuries(&self, observer: usize, subject: usize) -> f64 {
        let mine = self.empire_luxury_names(observer);
        let theirs = self.empire_luxury_names(subject);
        if theirs.is_empty() {
            return 0.0;
        }
        let shared = theirs.iter().filter(|name| mine.contains(*name)).count() as f64;
        // Half the range rewards overlap, half punishes what he is missing.
        (2.0 * shared / theirs.len() as f64) - 1.0
    }

    /// Shipped `WAR_WEARINESS_POINTS_FOR_AMENITY_LOSS`: every 400 points cost
    /// one Amenity, in every city the civilization owns.
    pub fn war_weariness_amenity_loss(&self, pid: usize) -> i64 {
        (self.players[pid].war_weariness / 400.0).floor() as i64
    }

    pub(super) fn city_governor_active(&self, pid: usize, cid: u32) -> bool {
        self.players[pid].governors.contains(&cid)
            && self.players[pid]
                .governor_roster
                .values()
                .any(|state| state.city == Some(cid) && self.turn >= state.disabled_until)
    }

    /// Non-stacking regional building yields and Amenities reaching a city.
    pub(super) fn regional_building_effects(&self, city: &City) -> (Yields, f64) {
        crate::game::remembered(&self.query_memo.regional, city.id, || {
            self.regional_building_effects_uncached(city)
        })
    }

    pub(super) fn regional_slots(&self, pid: usize) -> Arc<Vec<RegionalSlot>> {
        crate::game::remembered(&self.query_memo.regional_slots, pid, || {
            Arc::new(self.regional_slots_uncached(pid))
        })
    }

    /// Every active regional building `pid` owns, in city then building
    /// order: that is the order the one additive term, integrated Industrial
    /// Zone production, is summed in.
    fn regional_slots_uncached(&self, pid: usize) -> Vec<RegionalSlot> {
        // ⭐ HOISTED. Mexico City's suzerain bonus depends on the owner and a
        // literal. `grants_city_state_unique_bonus` walks an alliance map and
        // then every player, so asking it per building was once 7.2% of
        // running samples on its own.
        let tables = self
            .rules
            .amenity_rule_tables
            .get_or_init(|| AmenityRuleTables::build(&self.rules));
        let mut mexico_city_regional_range: Option<bool> = None;
        let mut slots = Vec::new();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let source = &self.cities[&cid];
                if source.buildings.is_empty() {
                    continue;
                }
                let mexico = *mexico_city_regional_range
                    .get_or_insert_with(|| self.grants_city_state_unique_bonus(pid, "Mexico City"));
                let has_pillaged = !source.pillaged_buildings.is_empty();
                for building in &source.buildings {
                    let bid = building.id() as usize;
                    let range = if bid < tables.building_regional_range.len() {
                        tables.building_regional_range[bid]
                            + if mexico {
                                tables.building_mexico_bonus_range[bid]
                            } else {
                                0
                            }
                    } else {
                        self.regional_building_range(&self.rules.buildings[building], mexico)
                    };
                    // Most buildings have no regional effect. Include Mexico
                    // City's range bonus before rejecting them, then resolve
                    // activity and the origin only for buildings that can reach.
                    if range <= 0
                        || (has_pillaged && source.pillaged_buildings.contains(building))
                        || !self.building_district_is_active(source, building)
                    {
                        continue;
                    }
                    let district = if bid < tables.building_regional_district.len() {
                        tables.building_regional_district[bid]
                    } else {
                        self.rules.buildings[building].district
                    };
                    let origin = district
                        .and_then(|d| self.city_district_family_position(source, d))
                        .unwrap_or(source.pos);
                    slots.push(RegionalSlot {
                        source: source.id,
                        building: *building,
                        origin,
                        range,
                    });
                }
            }
        });
        slots
    }

    fn regional_building_range(
        &self,
        spec: &crate::rules::BuildingSpec,
        mexico_city_regional_range: bool,
    ) -> i32 {
        let names = AmenityNames::get();
        spec.regional_range
            + if mexico_city_regional_range
                && spec.district.is_some_and(|district| {
                    self.district_is_family(district, names.industrial_zone)
                        || self.district_is_family(district, names.entertainment_complex)
                        || self.district_is_family(district, names.water_park)
                })
            {
                3
            } else {
                0
            }
    }

    /// How many other cities in the supplied deficit snapshot receive new
    /// Amenities from this legal build. Use the actual district origin and
    /// active regional copies. Credit only the candidate's guaranteed,
    /// unpowered amount, even if it may be powered when it finishes.
    pub(crate) fn short_cities_reached_by_regional_amenity(
        &self,
        source: &City,
        building: Name,
        shortfalls: &[(u32, i64)],
    ) -> usize {
        let spec = &self.rules.buildings[&building];
        if spec.regional_range <= 0 || spec.amenity <= 0.0 {
            return 0;
        }
        let range = self.regional_building_range(
            spec,
            self.grants_city_state_unique_bonus(source.owner, "Mexico City"),
        );
        let origin = spec
            .district
            .and_then(|district| self.city_district_family_position(source, district))
            .unwrap_or(source.pos);
        let group = regional_group(building, spec);
        let slots = self.regional_slots(source.owner);
        shortfalls
            .iter()
            .filter(|&&(cid, need)| {
                if cid == source.id || need <= 0 {
                    return false;
                }
                let target = self.cities[&cid].pos;
                self.wdist(origin, target) <= range
                    && !slots.iter().any(|slot| {
                        let existing = &self.rules.buildings[&slot.building];
                        if regional_group(slot.building, existing) != group
                            || self.wdist(slot.origin, target) > slot.range
                        {
                            return false;
                        }
                        let powered = if !existing.effects.is_empty()
                            && self.city_is_powered(&self.cities[&slot.source])
                        {
                            existing
                                .effects
                                .get_name(AmenityNames::get().powered_amenity)
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        existing.amenity + powered >= spec.amenity
                    })
            })
            .count()
    }

    pub(super) fn regional_building_effects_uncached(&self, city: &City) -> (Yields, f64) {
        let slots = self.regional_slots(city.owner);
        self.regional_building_effects_with_slots(city, &slots)
    }

    fn regional_building_effects_with_slots(
        &self,
        city: &City,
        slots: &[RegionalSlot],
    ) -> (Yields, f64) {
        if slots.is_empty() {
            return (Yields::default(), 0.0);
        }
        let names = AmenityNames::get();
        let tables = self
            .rules
            .amenity_rule_tables
            .get_or_init(|| AmenityRuleTables::build(&self.rules));
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        // Stock rules have at most three regional building groups; accumulate
        // inline on the stack and spill to a `Vec` only if modded rules exceed 8.
        let mut stack_groups: [(&str, Yields, f64); 8] = [("", Yields::default(), 0.0); 8];
        let mut stack_len = 0usize;
        let mut spill_groups: Option<Vec<(&str, Yields, f64)>> = None;
        let mut integrate_industry: Option<bool> = None;
        for slot in slots {
            let dist = match flat_cylinder_width {
                Some(w) => crate::hex::wdistance(slot.origin, city.pos, w),
                None => self.wdist_capped(slot.origin, city.pos, slot.range),
            };
            if dist > slot.range {
                continue;
            }
            let bid = slot.building.id() as usize;
            let (group, is_iz, source_yields, source_amenity) = if bid
                < tables.building_regional_group.len()
                && !tables.building_regional_group[bid].is_empty()
            {
                let powered = tables.building_has_powered_regional[bid]
                    && self.city_is_powered(&self.cities[&slot.source]);
                (
                    tables.building_regional_group[bid].as_str(),
                    tables.building_is_iz[bid],
                    if powered {
                        tables.building_powered_yields[bid]
                    } else {
                        tables.building_base_yields[bid]
                    },
                    if powered {
                        tables.building_powered_amenity[bid]
                    } else {
                        tables.building_base_amenity[bid]
                    },
                )
            } else {
                let source = &self.cities[&slot.source];
                let spec = &self.rules.buildings[slot.building];
                let mut sy = spec.yields;
                let mut sa = spec.amenity;
                if self.city_is_powered(source) {
                    Self::add_powered_building_yields(spec, &mut sy);
                    if !spec.effects.is_empty() {
                        sa += spec.effects.get_name(names.powered_amenity).unwrap_or(0.0);
                    }
                }
                let iz = spec.district.is_some_and(|district| {
                    self.district_is_family(district, names.industrial_zone)
                });
                (regional_group(slot.building, spec), iz, sy, sa)
            };
            let integrate_this_group = is_iz
                && *integrate_industry.get_or_insert_with(|| {
                    self.governor_effect(city.owner, city.id, names.regional_industry_all) > 0.0
                });
            let entry: &mut (&str, Yields, f64) = if let Some(ref mut vec) = spill_groups {
                if let Some(pos) = vec.iter().position(|(k, _, _)| *k == group) {
                    &mut vec[pos]
                } else {
                    vec.push((group, Yields::default(), 0.0));
                    vec.last_mut().unwrap()
                }
            } else if let Some(pos) = stack_groups[..stack_len]
                .iter()
                .position(|(k, _, _)| *k == group)
            {
                &mut stack_groups[pos]
            } else if stack_len < stack_groups.len() {
                let idx = stack_len;
                stack_groups[idx] = (group, Yields::default(), 0.0);
                stack_len += 1;
                &mut stack_groups[idx]
            } else {
                let mut vec = Vec::with_capacity(stack_groups.len() + 4);
                vec.extend_from_slice(&stack_groups);
                vec.push((group, Yields::default(), 0.0));
                spill_groups = Some(vec);
                spill_groups.as_mut().unwrap().last_mut().unwrap()
            };
            entry.1.food = entry.1.food.max(source_yields.food);
            if integrate_this_group {
                entry.1.production += source_yields.production;
            } else {
                entry.1.production = entry.1.production.max(source_yields.production);
            }
            entry.1.gold = entry.1.gold.max(source_yields.gold);
            entry.1.science = entry.1.science.max(source_yields.science);
            entry.1.culture = entry.1.culture.max(source_yields.culture);
            entry.1.faith = entry.1.faith.max(source_yields.faith);
            entry.2 = entry.2.max(source_amenity);
        }
        let slice: &mut [(&str, Yields, f64)] = match spill_groups.as_mut() {
            Some(vec) => vec.as_mut_slice(),
            None => &mut stack_groups[..stack_len],
        };
        if slice.is_empty() {
            return (Yields::default(), 0.0);
        }
        match slice.len() {
            0 | 1 => {}
            2 => {
                if slice[0].0 > slice[1].0 {
                    slice.swap(0, 1);
                }
            }
            _ => slice.sort_by_key_shared(|(group, _, _)| *group),
        }
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        for &(_, group_yields, group_amenities) in slice.iter() {
            yields.add(group_yields);
            amenities += group_amenities;
        }
        (yields, amenities)
    }

    /// World-wonder yields whose Civilopedia text names a radius are emitted
    /// from the wonder tile, not duplicated as an ordinary local yield.
    pub(super) fn regional_wonder_effects(&self, city: &City) -> (Yields, f64) {
        if !self.cities.player_has_any_wonder(city.owner) {
            return (Yields::default(), 0.0);
        }
        let names = AmenityNames::get();
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        self.cities.with_ids_for_owner(city.owner, |cids| {
            for &scid in cids {
                let source = &self.cities[&scid];
                if source.wonders.is_empty() {
                    continue;
                }
                for (wonder, position) in &source.wonders {
                    let spec = &self.rules.wonders[wonder];
                    if spec.regional_range > 0
                        && self.wdist(*position, city.pos) <= spec.regional_range
                    {
                        yields.add(spec.yields);
                        amenities += spec.amenity;
                    }
                    if !spec.effects.is_empty() {
                        let faith = spec.effects.get_name(names.regional_faith).unwrap_or(0.0);
                        if faith != 0.0 {
                            let range = spec
                                .effects
                                .get_name(names.regional_faith_range)
                                .unwrap_or(0.0) as i32;
                            if self.wdist(*position, city.pos) <= range {
                                yields.faith += faith;
                            }
                        }
                    }
                }
            }
        });
        (yields, amenities)
    }

    pub fn empire_luxuries(&self, pid: usize) -> usize {
        self.empire_luxury_names(pid).len()
    }

    /// Distinct luxury resources that actually supply the empire. A resource
    /// must be improved (or lie under a City Center); merely owning an
    /// unimproved copy does not unlock its Amenities or Aztec combat bonus.
    /// Zanzibar's two synthetic luxuries participate in those same systems.
    /// Asked once per luxury allocation, which is itself asked once per city,
    /// so a six-city empire re-derived its own luxuries dozens of times a turn.
    pub(super) fn empire_luxury_names(&self, pid: usize) -> BTreeSet<Name> {
        self.with_empire_luxury_names(pid, |set| set.clone())
    }

    fn with_empire_luxury_names<R>(&self, pid: usize, f: impl FnOnce(&BTreeSet<Name>) -> R) -> R {
        {
            let borrow = self.query_memo.lux_names.borrow();
            if let Some(set) = borrow.as_ref().and_then(|memo| memo.get(&pid)) {
                return f(set);
            }
        }
        if let Some(kept) = self.kept_luxury_names(pid) {
            let result = f(&kept);
            if let Some(memo) = self.query_memo.lux_names.borrow_mut().as_mut() {
                memo.insert(pid, (*kept).clone());
            }
            return result;
        }
        let shared = self.empire_luxury_names_arc(pid);
        let result = f(&shared);
        if self.kept_derivations_for(pid).is_some() {
            self.keep_luxury_names(pid, &shared);
        }
        if let Some(memo) = self.query_memo.lux_names.borrow_mut().as_mut() {
            memo.insert(pid, (*shared).clone());
        }
        result
    }

    pub(super) fn empire_luxury_names_uncached(&self, pid: usize) -> BTreeSet<Name> {
        let shared = self.empire_luxury_names_arc(pid);
        Arc::try_unwrap(shared).unwrap_or_else(|arc| (*arc).clone())
    }

    fn empire_luxury_names_arc(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        // Which city-states this player is suzerain of, and whether an Amani
        // is sharing their luxuries, are the same for every luxury in the
        // ruleset; deciding them per resource meant re-deriving every
        // city-state's patron twenty-odd times over.
        let can_cs = self.player_can_have_cs_bonus(pid);
        let clients = if can_cs {
            self.suzerained_minors(pid)
        } else {
            Vec::new()
        };
        let amani_minor = if self.players[pid].governor_roster.is_empty() {
            None
        } else {
            self.amani_city_state_for_effect(pid, "luxury_resources")
                .map(|(_, minor)| minor)
        };
        let bonuses = can_cs && self.grants_city_state_unique_bonus(pid, "Buenos Aires");
        let has_resource_trade = !self.active_trade_deals.is_empty()
            && self.active_trade_deals.iter().any(|deal| {
                deal.ends > self.turn
                    && (deal.from == pid || deal.to == pid)
                    && (!deal.offer.resources.is_empty() || !deal.request.resources.is_empty())
            });
        let zanzibar = can_cs && self.grants_city_state_unique_bonus(pid, "Zanzibar");
        let tiles_state_id = self.map.tiles.state_id();
        let tech_civic_bits = self.player_tech_civic_bits(pid);
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct EmpireLuxKey {
            rules_ptr: usize,
            tiles_state_id: u64,
            tech_bits: u128,
            civic_bits: u128,
            owned_sig: u64,
            trade_deals_sig: u64,
            flags: u8,
        }
        struct EmpireLuxSlot {
            key: EmpireLuxKey,
            rules_weak: Weak<crate::rules::Rules>,
            secondary_tiles_state_id: u64,
            local_tiles_hash: u64,
            luxuries: Arc<BTreeSet<Name>>,
            last_use: u32,
        }
        struct EmpireLuxSet {
            ways: [Option<EmpireLuxSlot>; 4],
            clock: u32,
        }
        impl EmpireLuxSet {
            const EMPTY: Self = Self {
                ways: [const { None }; 4],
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
                    self.clock = 5;
                }
                self.clock += 1;
                self.clock
            }
        }
        thread_local! {
            static EMPIRE_LUXURY_NAMES_TLS: RefCell<Box<[EmpireLuxSet]>> = RefCell::new(
                (0..32)
                    .map(|_| EmpireLuxSet::EMPTY)
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            );
        }
        let compute_lux_local_hash = || -> u64 {
            const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
            let tiles = self.map.tiles.values().as_slice();
            let dense_flat = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && matches!(
                    self.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                );
            let map_width = self.map.width;
            let map_height = self.map.height;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = self.map.tiles.slot_slice();
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut hash_owner = |owner: usize| {
                self.cities.with_ids_for_owner(owner, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        h = (h ^ u64::from(cid)).wrapping_mul(MUL);
                        for &pos in &city.owned_tiles {
                            let tile = if dense_flat && pos.1 >= 0 && pos.1 < map_height {
                                let mut col = pos.0 + (pos.1 >> 1);
                                if wraps {
                                    if col < 0 {
                                        col += map_width;
                                        if col < 0 {
                                            col = col.rem_euclid(map_width);
                                        }
                                    } else if col >= map_width {
                                        col -= map_width;
                                        if col >= map_width {
                                            col = col.rem_euclid(map_width);
                                        }
                                    }
                                    &tiles[slot_slice[(pos.1 * map_width + col) as usize] as usize]
                                } else if col >= 0 && col < map_width {
                                    &tiles[slot_slice[(pos.1 * map_width + col) as usize] as usize]
                                } else {
                                    &self.map.tiles[&pos]
                                }
                            } else {
                                match self.map.tiles.index_of(pos) {
                                    Some(index) => &tiles[index],
                                    None => &self.map.tiles[&pos],
                                }
                            };
                            let Some(resource) = tile.resource else {
                                continue;
                            };
                            let w0 = u64::from(resource.id())
                                | (u64::from(tile.improvement.map_or(u32::MAX, |i| i.id())) << 32);
                            let w1 = u64::from(tile.district.map_or(u32::MAX, |d| d.id()))
                                | (u64::from(tile.pillaged) << 32)
                                | (u64::from(pos == city.pos) << 33);
                            h = (h ^ w0).wrapping_mul(MUL);
                            h = (h ^ w1).wrapping_mul(MUL);
                        }
                    }
                });
            };
            hash_owner(pid);
            for &minor in &clients {
                hash_owner(minor);
            }
            if let Some(minor) = amani_minor {
                if !clients.contains(&minor) {
                    hash_owner(minor);
                }
            }
            h ^ (h >> 29)
        };
        let cache_key = if tiles_state_id != 0
            && self.rules.techs.len() <= 128
            && self.rules.civics.len() <= 128
        {
            tech_civic_bits.map(|(tech_bits, civic_bits)| {
                const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
                let city_stamps = self.cities.vision_stamps();
                let mut owned_sig = city_stamps.owned(pid).wrapping_mul(MUL);
                for &minor in &clients {
                    owned_sig = (owned_sig
                        ^ (minor as u64).wrapping_mul(0x517c_c1b7_2722_0a95)
                        ^ city_stamps.owned(minor))
                    .wrapping_mul(MUL);
                }
                if let Some(minor) = amani_minor {
                    if !clients.contains(&minor) {
                        owned_sig = (owned_sig
                            ^ (minor as u64).wrapping_mul(0x94d0_49bb_1331_11eb)
                            ^ city_stamps.owned(minor))
                        .wrapping_mul(MUL);
                    }
                }
                owned_sig ^= owned_sig >> 29;
                let trade_deals_sig = if has_resource_trade {
                    let mut sig = 1u64;
                    for deal in &self.active_trade_deals {
                        if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                            let dir = u64::from(deal.from == pid) | 2;
                            sig = (sig ^ dir).wrapping_mul(MUL);
                            for (res, &amt) in &deal.offer.resources {
                                let mut rh = 0xcbf2_9ce4_8422_2325u64 ^ (res.len() as u64);
                                for &b in res.as_bytes() {
                                    rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                                }
                                sig = (sig ^ rh ^ (amt as u64)).wrapping_mul(MUL);
                            }
                            sig = (sig ^ 0xA5A5_5A5A).wrapping_mul(MUL);
                            for (res, &amt) in &deal.request.resources {
                                let mut rh = 0xcbf2_9ce4_8422_2325u64 ^ (res.len() as u64);
                                for &b in res.as_bytes() {
                                    rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                                }
                                sig = (sig ^ rh ^ ((amt as u64).rotate_left(17))).wrapping_mul(MUL);
                            }
                        }
                    }
                    sig ^ (sig >> 29)
                } else {
                    0
                };
                EmpireLuxKey {
                    rules_ptr: Arc::as_ptr(&self.rules) as usize,
                    tiles_state_id,
                    tech_bits,
                    civic_bits,
                    owned_sig,
                    trade_deals_sig,
                    flags: u8::from(bonuses) | (u8::from(zanzibar) << 1),
                }
            })
        } else {
            None
        };
        let mut computed_local_hash: Option<u64> = None;
        if let Some(key) = cache_key {
            let set_idx = (pid.wrapping_mul(0x9E37_79B9)
                ^ (key.owned_sig as usize)
                ^ (key.trade_deals_sig as usize))
                & 31;
            let hit = EMPIRE_LUXURY_NAMES_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut has_key_match = false;
                let key_core_eq = |s: &EmpireLuxSlot| {
                    s.key.rules_ptr == key.rules_ptr
                        && s.key.tech_bits == key.tech_bits
                        && s.key.civic_bits == key.civic_bits
                        && s.key.owned_sig == key.owned_sig
                        && s.key.trade_deals_sig == key.trade_deals_sig
                        && s.key.flags == key.flags
                        && s.rules_weak.strong_count() > 0
                };
                // Pass 1: exact primary or cross-board secondary `tiles_state_id` hit.
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if key_core_eq(s) {
                            has_key_match = true;
                            if s.key.tiles_state_id == key.tiles_state_id
                                || s.secondary_tiles_state_id == key.tiles_state_id
                            {
                                let lux = Arc::clone(&s.luxuries);
                                let stamp = set.tick();
                                if let Some(slot) = set.ways[w].as_mut() {
                                    slot.last_use = stamp;
                                }
                                return Some(lux);
                            }
                        }
                    }
                }
                if !has_key_match {
                    return None;
                }
                // Pass 2: newest matching way whose write log connects to `self.map.tiles`.
                let mut best_cand: Option<(usize, u32, u64, bool)> = None;
                for (w, slot_opt) in set.ways.iter().enumerate() {
                    let Some(s) = slot_opt.as_ref() else {
                        continue;
                    };
                    if !key_core_eq(s) {
                        continue;
                    }
                    if best_cand.is_some_and(|(_, lu, _, _)| s.last_use <= lu) {
                        continue;
                    }
                    if self
                        .map
                        .tiles
                        .single_writes_since_state(s.key.tiles_state_id)
                        .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.key.tiles_state_id, false));
                    } else if s.secondary_tiles_state_id != 0
                        && self
                            .map
                            .tiles
                            .single_writes_since_state(s.secondary_tiles_state_id)
                            .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.secondary_tiles_state_id, true));
                    }
                }
                if let Some((w, _, prev_state_id, is_secondary)) = best_cand {
                    if let Some(writes) = self.map.tiles.single_writes_since_state(prev_state_id) {
                        let tiles_slice = self.map.tiles.values().as_slice();
                        let untouched = writes.iter().all(|&(_, _, pos_opt)| {
                            let Some(pos) = pos_opt else {
                                return false;
                            };
                            let Some(idx) = self.map.tiles.index_of(pos) else {
                                return false;
                            };
                            let Some(cid) = tiles_slice[idx].owner_city else {
                                return true;
                            };
                            let Some(owner) = self.cities.owner_of(cid) else {
                                return true;
                            };
                            owner != pid && !clients.contains(&owner) && amani_minor != Some(owner)
                        });
                        if untouched {
                            let stamp = set.tick();
                            let slot = set.ways[w].as_mut().expect("matched luxury names slot");
                            if is_secondary {
                                slot.secondary_tiles_state_id = key.tiles_state_id;
                            } else {
                                slot.key.tiles_state_id = key.tiles_state_id;
                            }
                            slot.last_use = stamp;
                            return Some(Arc::clone(&slot.luxuries));
                        }
                    }
                }
                // Pass 3: Cross-board resource-tile hash match (`Game` <-> `player_decision_view`).
                let local_hash = compute_lux_local_hash();
                computed_local_hash = Some(local_hash);
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if key_core_eq(s) && s.local_tiles_hash == local_hash {
                            let lux = Arc::clone(&s.luxuries);
                            let stamp = set.tick();
                            if let Some(slot) = set.ways[w].as_mut() {
                                if slot.key.tiles_state_id != key.tiles_state_id {
                                    slot.secondary_tiles_state_id = key.tiles_state_id;
                                }
                                slot.last_use = stamp;
                            }
                            return Some(lux);
                        }
                    }
                }
                None
            });
            if let Some(cached) = hit {
                if !amenity_cache_audit_enabled() {
                    return cached;
                }
                let fresh = self.empire_luxury_names_compute(
                    pid,
                    &clients,
                    amani_minor,
                    bonuses,
                    zanzibar,
                    has_resource_trade,
                    tech_civic_bits,
                );
                assert_eq!(
                    *cached, fresh,
                    "CIVVIS_AMENITY_CACHE_AUDIT: stale empire_luxury_names for seat {pid} on turn {}",
                    self.turn
                );
                return cached;
            }
        }
        let luxuries = Arc::new(self.empire_luxury_names_compute(
            pid,
            &clients,
            amani_minor,
            bonuses,
            zanzibar,
            has_resource_trade,
            tech_civic_bits,
        ));
        if let Some(key) = cache_key {
            let local_tiles_hash = computed_local_hash.unwrap_or_else(compute_lux_local_hash);
            let set_idx = (pid.wrapping_mul(0x9E37_79B9)
                ^ (key.owned_sig as usize)
                ^ (key.trade_deals_sig as usize))
                & 31;
            EMPIRE_LUXURY_NAMES_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut victim = 0usize;
                let mut lru = u32::MAX;
                for (w, slot) in set.ways.iter().enumerate() {
                    match slot {
                        None => {
                            victim = w;
                            break;
                        }
                        Some(s) if s.rules_weak.strong_count() == 0 => {
                            victim = w;
                            break;
                        }
                        Some(s) if s.last_use < lru => {
                            lru = s.last_use;
                            victim = w;
                        }
                        _ => {}
                    }
                }
                let stamp = set.tick();
                set.ways[victim] = Some(EmpireLuxSlot {
                    key,
                    rules_weak: Arc::downgrade(&self.rules),
                    secondary_tiles_state_id: 0,
                    local_tiles_hash,
                    luxuries: Arc::clone(&luxuries),
                    last_use: stamp,
                });
            });
        }
        luxuries
    }

    #[allow(clippy::too_many_arguments)]
    fn empire_luxury_names_compute(
        &self,
        pid: usize,
        clients: &[usize],
        amani_minor: Option<usize>,
        bonuses: bool,
        zanzibar: bool,
        has_resource_trade: bool,
        tech_civic_bits: Option<(u128, u128)>,
    ) -> BTreeSet<Name> {
        let mut luxuries: BTreeSet<Name> = if !has_resource_trade {
            // Fast path: with no active resource trades for `pid`, every
            // connected copy held by `pid`, a suzerained city-state, or Amani's
            // city-state yields a positive net count iff `pid` has unlocked the
            // resource. Scanning directly avoids allocating per-owner census
            // maps and skips non-luxury resources and already-seen luxuries.
            let mut found = BTreeSet::new();
            let mut seen_bits = [0u64; 8];
            let industry = crate::name!("industry");
            let corporation = crate::name!("corporation");
            let dense_flat = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && matches!(
                    self.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                );
            let map_width = self.map.width;
            let map_height = self.map.height;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = self.map.tiles.slot_slice();
            with_amenity_rule_tables(&self.rules, |tables| {
                let rclasses = &tables.resource_class;
                let req_imps = &tables.resource_req_imp;
                let extra_ranges = &tables.resource_extra_imp_range;
                let extra_imps = &tables.resource_extra_imps;
                let needs_unlock = &tables.resource_needs_unlock;
                let map_tiles = self.map.tiles.values().as_slice();
                let mut collect_owner = |owner: usize| {
                    self.cities.with_ids_for_owner(owner, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            for &position in &city.owned_tiles {
                                let tile =
                                    if dense_flat && position.1 >= 0 && position.1 < map_height {
                                        let mut col = position.0 + (position.1 >> 1);
                                        if wraps {
                                            if col < 0 {
                                                col += map_width;
                                                if col < 0 {
                                                    col = col.rem_euclid(map_width);
                                                }
                                            } else if col >= map_width {
                                                col -= map_width;
                                                if col >= map_width {
                                                    col = col.rem_euclid(map_width);
                                                }
                                            }
                                            &map_tiles[slot_slice
                                                [(position.1 * map_width + col) as usize]
                                                as usize]
                                        } else if col >= 0 && col < map_width {
                                            &map_tiles[slot_slice
                                                [(position.1 * map_width + col) as usize]
                                                as usize]
                                        } else {
                                            &self.map.tiles[&position]
                                        }
                                    } else {
                                        match self.map.tiles.index_of(position) {
                                            Some(index) => &map_tiles[index],
                                            None => &self.map.tiles[&position],
                                        }
                                    };
                                let Some(resource) = tile.resource else {
                                    continue;
                                };
                                if tile.pillaged {
                                    continue;
                                }
                                let rid = resource.id() as usize;
                                if rid >= rclasses.len() {
                                    continue;
                                }
                                let class = rclasses[rid];
                                if class != 1 && !(bonuses && class == 2) {
                                    continue;
                                }
                                if rid < 512 {
                                    if (seen_bits[rid >> 6] & (1u64 << (rid & 63))) != 0 {
                                        continue;
                                    }
                                } else if found.contains(&resource) {
                                    continue;
                                }
                                let connects = position == city.pos
                                    || tile.improvement.is_some_and(|improvement| {
                                        req_imps[rid] == Some(improvement)
                                            || improvement == industry
                                            || improvement == corporation
                                            || {
                                                let (start, len) = extra_ranges[rid];
                                                len > 0
                                                    && extra_imps
                                                        [start as usize..(start + len) as usize]
                                                        .contains(&improvement)
                                            }
                                    });
                                if !connects {
                                    continue;
                                }
                                let unlocked = if !needs_unlock[rid] {
                                    true
                                } else if let Some(spec) =
                                    self.rules.resources.get_interned(resource)
                                {
                                    self.unlocked_with_bits(
                                        pid,
                                        tech_civic_bits,
                                        &spec.tech,
                                        &spec.civic,
                                    )
                                } else {
                                    false
                                };
                                if unlocked {
                                    if rid < 512 {
                                        seen_bits[rid >> 6] |= 1u64 << (rid & 63);
                                    }
                                    found.insert(resource);
                                }
                            }
                        }
                    });
                };
                collect_owner(pid);
                for &minor in clients {
                    collect_owner(minor);
                }
                if let Some(minor) = amani_minor {
                    if !clients.contains(&minor) {
                        collect_owner(minor);
                    }
                }
            });
            found
        } else {
            let held = LuxuryHoldings {
                own: self.connected_resource_census(pid),
                clients: clients
                    .iter()
                    .map(|minor| self.connected_resource_census(*minor))
                    .collect(),
                amani: amani_minor.map(|minor| self.connected_resource_census(minor)),
            };
            // A positive count needs a connected copy or a trade involving
            // this player. Include both sides of every current deal. A trade
            // can supply even a resource the player cannot see on the map.
            let connected = std::iter::once(&held.own)
                .chain(&held.clients)
                .chain(&held.amani)
                .flat_map(|census| census.keys().copied());
            let traded = self
                .active_trade_deals
                .iter()
                .filter(|deal| deal.ends > self.turn && (deal.from == pid || deal.to == pid))
                .flat_map(|deal| {
                    deal.offer
                        .resources
                        .keys()
                        .chain(deal.request.resources.keys())
                })
                .filter_map(|key| {
                    self.rules
                        .resources
                        .get_key_value(key)
                        .map(|(&name, _)| name)
                });
            // Only the ordered set escapes this walk. A name that occurs in
            // several sources still uses the net count across all of them.
            connected
                .chain(traded)
                .filter(|&name| {
                    self.rules.resources.get_interned(name).is_some_and(|spec| {
                        (spec.class == "luxury" || (bonuses && spec.class == "bonus"))
                            && self.luxury_access_count(pid, name, spec, &held) > 0
                    })
                })
                .collect()
        };
        if zanzibar {
            let names = AmenityNames::get();
            luxuries.insert(names.cinnamon);
            luxuries.insert(names.cloves);
        }
        luxuries
    }

    /// Gathering Storm removed the free population Amenity: cities require
    /// ceil(population / 2), while the final Palace supplies the capital with
    /// two Amenities.
    pub fn city_amenities_required(city: &City) -> i64 {
        (city.pop.max(1) as i64 + 1) / 2
    }

    /// `luxury_amenity_allocations_uncached` values every city in the empire, so asking
    /// each of N cities for its Amenities cost N * N of these. Under a memo
    /// scope each city is valued once.
    pub fn city_local_amenities(&self, city: &City) -> i64 {
        let is_stored = self
            .cities
            .get(&city.id)
            .is_some_and(|stored| std::ptr::eq(stored, city));
        if is_stored {
            if let Some(memo) = self.query_memo.amenities.borrow().as_ref() {
                if let Some(&cached) = memo.get(&city.id) {
                    return cached;
                }
            }
            if let Some(kept) = self.kept_local_amenities(city) {
                if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                    memo.insert(city.id, kept);
                }
                return kept;
            }
        }
        let value = self.city_local_amenities_uncached(city);
        if is_stored {
            if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                memo.insert(city.id, value);
            }
            self.keep_local_amenities(city, value);
        }
        value
    }

    fn build_empire_local_amenity_ctx(
        &self,
        pid: usize,
        cities: &[&City],
    ) -> EmpireLocalAmenityCtx {
        let names = AmenityNames::get();
        let tracing_policies = self.query_memo.policy_reads_on.get();
        let player = &self.players[pid];
        let pols = if tracing_policies || player.policies.is_empty() || player.anarchy_turns > 0 {
            [0.0f64; 8]
        } else if player.attached_modifiers.is_empty() {
            let tables = self
                .rules
                .amenity_rule_tables
                .get_or_init(|| AmenityRuleTables::build(&self.rules));
            let mut sums = [0.0f64; 8];
            for &policy in &player.policies {
                let id = policy.id() as usize;
                if let Some(row) = tables.policy_amenities.get(id) {
                    for (acc, &val) in sums.iter_mut().zip(row.iter()) {
                        *acc += val;
                    }
                }
            }
            sums
        } else {
            [
                self.policy_effect(pid, names.city_amenities),
                self.policy_effect(pid, names.stadium_amenity),
                self.policy_effect(pid, names.large_city_amenity),
                self.policy_effect(pid, names.amenity_at_1_district),
                self.policy_effect(pid, names.garrison_amenity),
                self.policy_effect(pid, names.amenity_at_2_districts),
                self.policy_effect(pid, names.amenity_at_3_districts),
                self.policy_effect(pid, names.governor_amenity),
            ]
        };
        let mut regional_amenity_wonders = Vec::new();
        if self.cities.player_has_any_wonder(pid) {
            for source in cities {
                if source.wonders.is_empty() {
                    continue;
                }
                for (wonder, &position) in &source.wonders {
                    let spec = &self.rules.wonders[wonder];
                    if spec.regional_range > 0 {
                        regional_amenity_wonders.push((
                            position,
                            spec.regional_range,
                            spec.amenity,
                        ));
                    }
                }
            }
        }
        EmpireLocalAmenityCtx {
            tracing_policies,
            policy_city_amenities: pols[0],
            policy_stadium_amenity: pols[1],
            policy_large_city_amenity: pols[2],
            policy_at_1_district: pols[3],
            policy_garrison_amenity: pols[4],
            policy_at_2_districts: pols[5],
            policy_at_3_districts: pols[6],
            policy_governor_amenity: pols[7],
            gov_effects: self.gov_effects(pid),
            war_weariness_loss: self.war_weariness_amenity_loss(pid),
            has_governors: !player.governors.is_empty(),
            regional_slots: self.regional_slots(pid),
            regional_amenity_wonders,
            muscat: Cell::new(None),
        }
    }

    pub(super) fn city_local_amenities_uncached(&self, city: &City) -> i64 {
        let mut ignored_park_flag = false;
        self.city_local_amenities_inner(city, None, None, &mut ignored_park_flag)
    }

    fn city_local_amenities_inner(
        &self,
        city: &City,
        ctx: Option<&EmpireLocalAmenityCtx>,
        parks_override: Option<&[(u32, [Pos; 4])]>,
        saw_national_park: &mut bool,
    ) -> i64 {
        let names = AmenityNames::get();
        let pid = city.owner;
        let tracing_policies = ctx
            .map(|c| c.tracing_policies)
            .unwrap_or_else(|| self.query_memo.policy_reads_on.get());
        let mut supply = match ctx {
            Some(c) if !c.tracing_policies => c.policy_city_amenities,
            _ => self.policy_effect(pid, names.city_amenities),
        };
        let tables = self
            .rules
            .amenity_rule_tables
            .get_or_init(|| AmenityRuleTables::build(&self.rules));
        supply += if self.city_has_palace(city) {
            tables.palace_amenity
        } else {
            0.0
        };
        let has_governor_roster = !self.players[pid].governor_roster.is_empty();
        let tiles = self.map.tiles.values().as_slice();
        let dense_flat = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && matches!(
                self.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let map_width = self.map.width;
        let map_height = self.map.height;
        let wraps = self.map.topology == crate::world::Topology::Cylinder;
        let slot_slice = self.map.tiles.slot_slice();
        let encampment = crate::name!("encampment");
        // REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS counts functioning
        // districts for Classical Republic, Liberalism, Zen Meditation and
        // New Deal. A pillaged one still occupies its population slot.
        let mut specialty_districts = 0;
        let district_specialty = &tables.district_specialty;
        let mut active_fams = [encampment; 16];
        let mut active_fams_len = 0usize;
        let mut active_fams_mask = 0u64;
        let mut active_fams_overflow = false;
        for (district, position) in city.districts.iter() {
            let did = district.id() as usize;
            let family = tables
                .district_family
                .get(did)
                .copied()
                .flatten()
                .unwrap_or_else(|| self.district_family(*district));
            if city.encampment_pillaged && family == encampment {
                continue;
            }
            let pillaged = if dense_flat && position.1 >= 0 && position.1 < map_height {
                let mut col = position.0 + (position.1 >> 1);
                if wraps {
                    if col < 0 || col >= map_width {
                        col = col.rem_euclid(map_width);
                    }
                    tiles[slot_slice[(position.1 * map_width + col) as usize] as usize].pillaged
                } else if col >= 0 && col < map_width {
                    tiles[slot_slice[(position.1 * map_width + col) as usize] as usize].pillaged
                } else {
                    self.map.get(*position).is_some_and(|t| t.pillaged)
                }
            } else {
                match self.map.tiles.index_of(*position) {
                    Some(index) => tiles[index].pillaged,
                    None => self.map.get(*position).is_some_and(|t| t.pillaged),
                }
            };
            if !pillaged {
                if active_fams_len < active_fams.len() {
                    active_fams[active_fams_len] = family;
                    active_fams_len += 1;
                    active_fams_mask |= 1u64 << (family.id() & 63);
                } else {
                    active_fams_overflow = true;
                }
                specialty_districts += usize::from(
                    district_specialty
                        .get(did)
                        .copied()
                        .unwrap_or_else(|| self.rules.districts[district].specialty),
                );
                let (base_am, geo_am) = tables
                    .district_amenity
                    .get(did)
                    .copied()
                    .unwrap_or((0.0, 0.0));
                if family != names.holy_site && geo_am <= 0.0 {
                    supply += base_am;
                } else {
                    supply += self.district_amenity_for_family(*district, family, *position);
                }
                if has_governor_roster && (family == names.canal || family == names.dam) {
                    supply += self.governor_effect(pid, city.id, names.canal_dam_amenity);
                }
                if family == names.commercial_hub {
                    let muscat = match ctx {
                        Some(c) => match c.muscat.get() {
                            Some(value) => value,
                            None => {
                                let value = self.player_can_have_cs_bonus(pid)
                                    && self.grants_city_state_unique_bonus(pid, "Muscat");
                                c.muscat.set(Some(value));
                                value
                            }
                        },
                        None => {
                            self.player_can_have_cs_bonus(pid)
                                && self.grants_city_state_unique_bonus(pid, "Muscat")
                        }
                    };
                    if muscat {
                        supply += 1.0;
                    }
                }
            }
        }
        let active_fams_slice = &active_fams[..active_fams_len];
        let mut gov_building_amenity = 0.0_f64;
        let mut geo_building_amenity = 0.0_f64;
        let mut per_luxury = 0.0_f64;
        if !city.buildings.is_empty() {
            let has_pillaged = !city.pillaged_buildings.is_empty();
            let bldg_flags = &tables.building_flags;
            let mut powered_cached: Option<bool> = None;
            for b in &city.buildings {
                let bid = b.id() as usize;
                let bf = bldg_flags.get(bid).copied().unwrap_or(0);
                if bf == 0 || (has_pillaged && city.pillaged_buildings.contains(b)) {
                    continue;
                }
                let entry = &tables.building_entries[bid];
                let district_active = if entry.is_city_center {
                    true
                } else if !active_fams_overflow {
                    entry.district_family.is_some_and(|fam| {
                        (active_fams_mask & (1u64 << (fam.id() & 63))) != 0
                            && active_fams_slice.contains(&fam)
                    })
                } else {
                    self.building_district_is_active(city, b)
                };
                if !district_active {
                    continue;
                }
                if bf & BLDG_AMENITY_LOCAL != 0 {
                    supply += entry.amenity;
                    if *b == names.stadium {
                        supply += match ctx {
                            Some(c) if !c.tracing_policies => c.policy_stadium_amenity,
                            _ => self.policy_effect(pid, names.stadium_amenity),
                        };
                    }
                    if entry.powered_amenity != 0.0
                        && *powered_cached.get_or_insert_with(|| self.city_is_powered(city))
                    {
                        supply += entry.powered_amenity;
                    }
                }
                if bf & BLDG_AMENITY_GOV != 0 {
                    gov_building_amenity += entry.gov_amenity;
                }
                if bf & BLDG_AMENITY_GEO != 0 {
                    geo_building_amenity += entry.geo_amenity;
                }
                if bf & BLDG_AMENITY_LUX != 0 {
                    per_luxury += entry.lux_amenity;
                }
            }
        }
        match ctx {
            Some(c) if c.regional_slots.is_empty() => {}
            Some(c) => {
                supply += crate::game::remembered(&self.query_memo.regional, city.id, || {
                    self.regional_building_effects_with_slots(city, &c.regional_slots)
                })
                .1;
            }
            None => {
                supply += self.regional_building_effects(city).1;
            }
        }
        if let Some(c) = ctx {
            if !c.regional_amenity_wonders.is_empty() {
                let mut wonder_amenities = 0.0;
                for &(position, range, amenity) in &c.regional_amenity_wonders {
                    if self.wdist(position, city.pos) <= range {
                        wonder_amenities += amenity;
                    }
                }
                supply += wonder_amenities;
            }
        } else {
            supply += self.regional_wonder_effects(city).1;
        }
        if !city.wonders.is_empty() {
            let wonder_local = &tables.wonder_local_amenity;
            for wonder in city.wonders.keys() {
                let wid = wonder.id() as usize;
                if let Some(&amenity) = wonder_local.get(wid) {
                    supply += amenity;
                } else {
                    let spec = &self.rules.wonders[wonder];
                    if spec.regional_range <= 0 {
                        supply += spec.amenity;
                    }
                }
            }
        }
        let need_gov_check = gov_building_amenity != 0.0
            || match ctx {
                Some(c) if !c.tracing_policies => c.policy_governor_amenity != 0.0,
                _ => true,
            };
        let governor_active = if !need_gov_check || ctx.is_some_and(|c| !c.has_governors) {
            false
        } else {
            self.city_governor_active(pid, city.id)
        };
        if governor_active && gov_building_amenity != 0.0 {
            supply += gov_building_amenity;
        }
        // Scan owned tiles once, accumulating feature, geothermal, improvement,
        // and mound contributions separately so floating-point addition order
        // stays identical to the separate passes.
        let mut feature_supply = 0.0_f64;
        let mut has_geothermal = false;
        let mut improvement_supply = 0.0_f64;
        let mut mound_count = 0_usize;
        let ent_complex = names.entertainment_complex;
        let mound_name = names.mound;
        let national_park_name = names.national_park;
        let feat_flags = &tables.feature_flags;
        let imp_flags = &tables.improvement_flags;
        for &position in &city.owned_tiles {
            let index = if dense_flat && position.1 >= 0 && position.1 < map_height {
                let mut col = position.0 + (position.1 >> 1);
                if wraps {
                    if col < 0 || col >= map_width {
                        col = col.rem_euclid(map_width);
                    }
                    slot_slice[(position.1 * map_width + col) as usize] as usize
                } else if col >= 0 && col < map_width {
                    slot_slice[(position.1 * map_width + col) as usize] as usize
                } else {
                    continue;
                }
            } else {
                let Some(index) = self.map.tiles.index_of(position) else {
                    continue;
                };
                index
            };
            let tile = &tiles[index];
            if tile.feature.is_none() && tile.improvement.is_none() {
                continue;
            }
            if let Some(feature) = tile.feature {
                let fid = feature.id() as usize;
                let ff = feat_flags.get(fid).copied().unwrap_or(0);
                if ff != 0 {
                    if ff & FEAT_AMENITY_GEOTHERMAL != 0 {
                        has_geothermal = true;
                    }
                    if ff & FEAT_AMENITY_LOCAL != 0 {
                        feature_supply += tables.feature_city_amenity[fid];
                    }
                    // Pamukkale grants one more Amenity while its plot is adjacent to
                    // an Entertainment Complex.
                    if ff & FEAT_AMENITY_ENT_ADJ != 0
                        && self
                            .map
                            .neighbor_indices(index)
                            .as_slice()
                            .iter()
                            .any(|&nb| tiles[nb as usize].district == Some(ent_complex))
                    {
                        feature_supply += tables.feature_ent_adj_amenity[fid];
                    }
                }
            }
            if let Some(improvement) = tile.improvement {
                let iid = improvement.id() as usize;
                let imf = imp_flags.get(iid).copied().unwrap_or(0);
                if imf != 0 {
                    if imf & IMP_AMENITY_NATIONAL_PARK != 0 {
                        *saw_national_park = true;
                    }
                    if !tile.pillaged {
                        if imf & IMP_AMENITY_MOUND != 0 {
                            mound_count += 1;
                        }
                        if imf & IMP_AMENITY_LOCAL != 0 {
                            improvement_supply += tables.improvement_amenity[iid];
                        }
                        if imf & IMP_AMENITY_CITY_PARK_WATER != 0
                            && (tile.has_river()
                                || self
                                    .map
                                    .neighbor_indices(index)
                                    .as_slice()
                                    .iter()
                                    .any(|&nb| self.rules.is_water(&tiles[nb as usize])))
                        {
                            improvement_supply += tables.improvement_adj_water_amenity[iid];
                        }
                    }
                }
            }
        }
        supply += feature_supply;
        if has_geothermal && geo_building_amenity != 0.0 {
            supply += geo_building_amenity;
        }
        if per_luxury != 0.0 {
            let luxuries: BTreeSet<&str> = city
                .owned_tiles
                .iter()
                .filter_map(|position| {
                    let tile = &self.map.tiles[position];
                    let resource = tile.resource?;
                    let spec = self.rules.resources.get_interned(resource)?;
                    (spec.class == "luxury"
                        && self.tile_connects_resource(tile, resource, *position == city.pos))
                    .then_some(resource.as_str())
                })
                .collect();
            supply += per_luxury * luxuries.len() as f64;
        }
        if !city.wonders.is_empty() {
            let special_wonders = &tables.wonder_has_special_amenity;
            for (wonder, position) in &city.wonders {
                if !special_wonders
                    .get(wonder.id() as usize)
                    .copied()
                    .unwrap_or(true)
                {
                    continue;
                }
                let spec = &self.rules.wonders[wonder];
                if spec.effects.is_empty() {
                    continue;
                }
                if let Some(range) = spec.effects.get_name(names.improvement_amenity_range) {
                    let mut count = 0usize;
                    self.map
                        .for_each_disk(*position, range as i32, |candidate| {
                            if self.map.get(candidate).is_some_and(|tile| {
                                tile.owner_city
                                    .and_then(|owner_city| self.cities.get(&owner_city))
                                    .is_some_and(|owner_city| owner_city.owner == pid)
                                    && tile.improvement.is_some_and(|imp| {
                                        imp == names.camp
                                            || imp == names.pasture
                                            || imp == names.plantation
                                    })
                                    && !tile.pillaged
                            }) {
                                count += 1;
                            }
                        });
                    supply += count as f64;
                }
                let lake_amenity = spec
                    .effects
                    .get_name(names.adjacent_lake_amenity)
                    .unwrap_or(0.0);
                if lake_amenity != 0.0 {
                    let lakes = if let Some(widx) = self.map.tiles.index_of(*position) {
                        self.map
                            .neighbor_indices(widx)
                            .as_slice()
                            .iter()
                            .filter(|&&nb| tiles[nb as usize].terrain == names.lake)
                            .count()
                    } else {
                        self.nbrs(*position)
                            .iter()
                            .filter(|candidate| self.map.tiles[candidate].terrain == names.lake)
                            .count()
                    };
                    supply += lake_amenity * lakes as f64;
                }
            }
        }
        supply += improvement_supply;
        if mound_count > 0 {
            let mound = &self.rules.improvements[mound_name];
            let mound_limit = if self.has_civic(pid, names.natural_history) {
                mound
                    .effects
                    .get("city_amenity_limit_after_natural_history")
                    .copied()
                    .unwrap_or(0.0)
            } else {
                mound
                    .effects
                    .get("city_amenity_limit")
                    .copied()
                    .unwrap_or(0.0)
            };
            supply += (mound_count as f64).min(mound_limit)
                * mound.effects.get("city_amenity").copied().unwrap_or(0.0);
        }
        if specialty_districts >= 2 && !city.pressure.is_empty() {
            supply += self.city_religion_belief_effect(city, names.amenity_two_specialty);
        }
        let owned_parks;
        let parks: &[(u32, [Pos; 4])] = match parks_override {
            Some(slice) => slice,
            None => {
                owned_parks = self.established_national_parks(pid);
                &owned_parks
            }
        };
        if !parks.is_empty() {
            let effects = &self.rules.improvements[national_park_name].effects;
            let host_amenity = effects.get("host_city_amenity").copied().unwrap_or(0.0);
            let nearby_count = effects
                .get("nearby_city_count")
                .copied()
                .unwrap_or(0.0)
                .max(0.0) as usize;
            let nearby_amenity = effects.get("nearby_city_amenity").copied().unwrap_or(0.0);
            for &(source_city, positions) in parks {
                if source_city == city.id {
                    supply += host_amenity;
                    continue;
                }
                let mut nearest: Vec<(i32, u32)> = self
                    .cities
                    .values()
                    .filter(|candidate| candidate.owner == pid && candidate.id != source_city)
                    .map(|candidate| {
                        (
                            positions
                                .iter()
                                .map(|position| self.wdist(candidate.pos, *position))
                                .min()
                                .unwrap_or(i32::MAX),
                            candidate.id,
                        )
                    })
                    .collect();
                nearest.sort_unstable();
                if nearest
                    .into_iter()
                    .take(nearby_count)
                    .any(|(_, candidate)| candidate == city.id)
                {
                    supply += nearby_amenity;
                }
            }
        }
        if city.pop >= 10 {
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_large_city_amenity,
                _ => self.policy_effect(pid, names.large_city_amenity),
            };
        }
        let government = ctx
            .map(|c| c.gov_effects)
            .unwrap_or_else(|| self.gov_effects(pid));
        supply += government.amenity;
        if specialty_districts >= 1 {
            supply += government.district_city_amenity;
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_at_1_district,
                _ => self.policy_effect(pid, names.amenity_at_1_district),
            };
        }
        let garrison_bonus = match ctx {
            Some(c) if !c.tracing_policies => Some(c.policy_garrison_amenity),
            _ if !tracing_policies && self.players[pid].policies.is_empty() => Some(0.0),
            _ => None,
        };
        if garrison_bonus != Some(0.0) {
            let unit_is_military = &tables.unit_is_military;
            let garrison = self.unit_ids_at(city.pos).iter().any(|id| {
                let o = &self.units[id];
                o.owner == pid
                    && unit_is_military
                        .get(o.kind.id() as usize)
                        .copied()
                        .unwrap_or_else(|| self.rules.units[o.kind].class == "military")
            });
            if garrison {
                supply += garrison_bonus
                    .unwrap_or_else(|| self.policy_effect(pid, names.garrison_amenity));
            }
        }
        if specialty_districts >= 2 {
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_at_2_districts,
                _ => self.policy_effect(pid, names.amenity_at_2_districts),
            };
        }
        if specialty_districts >= 3 {
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_at_3_districts,
                _ => self.policy_effect(pid, names.amenity_at_3_districts),
            };
        }
        if governor_active {
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_governor_amenity,
                _ => self.policy_effect(pid, names.governor_amenity),
            };
        }
        // War Weariness "is applied to every city you own as a negative
        // Amenity" — it is empire-wide, not a property of the cities doing
        // the fighting.
        let war_weariness_loss = ctx
            .map(|c| c.war_weariness_loss)
            .unwrap_or_else(|| self.war_weariness_amenity_loss(pid));
        supply.round() as i64 - war_weariness_loss
    }

    /// Each distinct luxury gives +1 Amenity to the four cities that need it
    /// most. Gifts for the Tlatoani raises that reach to six for the Aztecs.
    /// Allocating luxuries is an empire-wide decision, but every caller wants
    /// one city's share of it. Deriving it per city was the single largest
    /// redundancy in the city layer.
    pub(super) fn city_luxury_amenities(&self, city: &City) -> i64 {
        let pid = city.owner;
        if let Some(memo) = self.query_memo.lux_alloc.borrow().as_ref() {
            if let Some(value) = memo.get(&pid) {
                return value.get(&city.id).copied().unwrap_or(0);
            }
        } else if let Some(amenities) = self.kept_luxury_for_city(pid, city.id) {
            return amenities;
        }
        // The split is the empire's, not the city's: every city of `pid`
        // asks for the same one. It is kept beside the yields from one
        // read-only pass to the next (`KeptDerivations`), so a caller with no
        // query scope open across the cities no longer splits the empire's
        // luxuries once per city.
        let value = match self.kept_luxury_split(pid) {
            Some(kept) => kept,
            None => {
                let value = self.luxury_amenity_allocations_uncached(pid);
                self.keep_luxury_split(pid, &value);
                value
            }
        };
        let amenities = value.get(&city.id).copied().unwrap_or(0);
        if let Some(memo) = self.query_memo.lux_alloc.borrow_mut().as_mut() {
            memo.insert(pid, value);
        }
        amenities
    }

    fn luxury_alloc_board_key(
        &self,
        pid: usize,
        cities: &[&City],
        tables: &AmenityRuleTables,
    ) -> Option<LuxuryAllocBoardKey> {
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let (tech_bits, civic_bits) = self.player_tech_civic_bits(pid)?;
        let player = &self.players[pid];
        let mix_str = |acc: &mut u64, s: &str| {
            let mut sh = 0xcbf2_9ce4_8422_2325u64 ^ (s.len() as u64);
            for &b in s.as_bytes() {
                sh = (sh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
            *acc = (*acc ^ sh).wrapping_mul(MUL);
        };
        let mut player_sig = (tech_bits as u64)
            ^ ((tech_bits >> 64) as u64).rotate_left(13)
            ^ (civic_bits as u64).rotate_left(29)
            ^ ((civic_bits >> 64) as u64).rotate_left(43);
        player_sig = (player_sig
            ^ (((player.techs.len() as u64) << 32)
                | (player.civics.len() as u64)
                | (u64::from(player.is_minor) << 61)
                | (u64::from(player.is_barbarian) << 62)
                | (u64::from(player.is_free_city) << 63)))
            .wrapping_mul(MUL);
        mix_str(&mut player_sig, player.civ.as_str());
        if let Some(gov) = player.government.as_deref() {
            mix_str(&mut player_sig, gov);
        }
        if let Some(pan) = player.pantheon.as_deref() {
            mix_str(&mut player_sig, pan);
        }
        if let Some(rel) = player.religion.as_deref() {
            mix_str(&mut player_sig, rel);
        }
        player_sig = (player_sig ^ (player.governors.len() as u64)).wrapping_mul(MUL);
        for &gcid in &player.governors {
            player_sig = (player_sig ^ u64::from(gcid)).wrapping_mul(MUL);
        }
        player_sig = (player_sig ^ (player.governor_roster.len() as u64)).wrapping_mul(MUL);
        for (gname, gstate) in &player.governor_roster {
            let established = self
                .established_roster_governor(pid, *gname, gstate)
                .unwrap_or(u32::MAX);
            let active = self.turn >= gstate.disabled_until;
            player_sig = (player_sig ^ u64::from(gname.id())).wrapping_mul(MUL);
            player_sig = (player_sig
                ^ ((u64::from(gstate.city.unwrap_or(u32::MAX)) << 32)
                    | u64::from(established)
                    | (u64::from(active) << 63)))
                .wrapping_mul(MUL);
            for promo in &gstate.promotions {
                mix_str(&mut player_sig, promo.as_str());
            }
        }
        player_sig = (player_sig ^ (player.city_power.len() as u64)).wrapping_mul(MUL);
        for (&pcid, &pwr) in &player.city_power {
            player_sig = (player_sig ^ ((u64::from(pcid) << 32) ^ pwr.to_bits())).wrapping_mul(MUL);
        }
        player_sig ^= player_sig >> 29;
        let mut wdp = (self.wars.len() as u64)
            .wrapping_mul(MUL)
            .wrapping_add(self.at_war.len() as u64);
        for &(a, b) in &self.at_war {
            wdp = (wdp ^ (((a as u64) << 32) | (b as u64))).wrapping_mul(MUL);
        }
        let mut active_deals = 0u64;
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                active_deals += 1;
                let mut d = ((deal.from as u64) << 16) ^ (deal.to as u64);
                for (res, &amt) in &deal.offer.resources {
                    let mut rh = 0xcbf2_9ce4_8422_2325u64;
                    for &b in res.as_bytes() {
                        rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                    d = (d ^ rh ^ (amt as u64)).wrapping_mul(MUL);
                }
                for (res, &amt) in &deal.request.resources {
                    let mut rh = 0xcbf2_9ce4_8422_2325u64;
                    for &b in res.as_bytes() {
                        rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                    d = (d ^ rh ^ ((amt as u64).rotate_left(17))).wrapping_mul(MUL);
                }
                wdp = (wdp ^ d).wrapping_mul(MUL);
            }
        }
        wdp = (wdp ^ active_deals ^ (u64::from(player.anarchy_turns > 0) << 63)).wrapping_mul(MUL);
        wdp = (wdp ^ (self.war_weariness_amenity_loss(pid) as u64)).wrapping_mul(MUL);
        wdp = (wdp ^ (player.policies.len() as u64)).wrapping_mul(MUL);
        let mut has_garrison_policy = false;
        for &p in &player.policies {
            let pid_u = p.id() as usize;
            wdp = (wdp ^ (pid_u as u64)).wrapping_mul(MUL);
            if player.anarchy_turns == 0
                && tables
                    .policy_amenities
                    .get(pid_u)
                    .is_some_and(|row| row[4] != 0.0)
            {
                has_garrison_policy = true;
            }
        }
        if !self.active_congress_effects.is_empty() {
            for eff in &self.active_congress_effects {
                if eff.expires > self.turn {
                    for s in [
                        eff.resolution.as_str(),
                        eff.outcome.as_str(),
                        eff.target.as_str(),
                    ] {
                        let mut sh = 0xcbf2_9ce4_8422_2325u64 ^ (s.len() as u64);
                        for &b in s.as_bytes() {
                            sh = (sh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                        }
                        wdp = (wdp ^ sh).wrapping_mul(MUL);
                    }
                }
            }
        }
        wdp ^= wdp >> 29;

        let mut oc = cities.len() as u64;
        for &c in cities {
            oc = (oc
                ^ ((u64::from(c.id) << 32)
                    | (u64::from(c.pop as u32) << 16)
                    | (u64::from(c.is_capital) << 62)))
                .wrapping_mul(MUL);
            oc = (oc
                ^ (((c.pos.0 as i64 as u64) << 32)
                    | (c.pos.1 as u32 as u64)
                    | (u64::from(c.encampment_pillaged) << 63)))
                .wrapping_mul(MUL);
            oc = (oc ^ (c.original_owner as u64)).wrapping_mul(MUL);
            let proj_id = match c.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            oc = (oc ^ u64::from(proj_id)).wrapping_mul(MUL);
            oc = (oc ^ (c.districts.len() as u64)).wrapping_mul(MUL);
            for (d, p) in c.districts.iter() {
                oc = (oc ^ (u64::from(d.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64)))
                    .wrapping_mul(MUL);
            }
            let mut bldg_count = 0u64;
            for &b in &c.buildings {
                if tables
                    .building_affects_luxury_alloc
                    .get(b.id() as usize)
                    .copied()
                    .unwrap_or(true)
                {
                    bldg_count += 1;
                    oc = (oc ^ u64::from(b.id())).wrapping_mul(MUL);
                }
            }
            oc = (oc ^ bldg_count).wrapping_mul(MUL);
            let mut pillaged_count = 0u64;
            for &b in &c.pillaged_buildings {
                if tables
                    .building_affects_luxury_alloc
                    .get(b.id() as usize)
                    .copied()
                    .unwrap_or(true)
                {
                    pillaged_count += 1;
                    oc = (oc ^ u64::from(b.id())).wrapping_mul(MUL);
                }
            }
            oc = (oc ^ pillaged_count).wrapping_mul(MUL);
            oc = (oc ^ (c.wonders.len() as u64)).wrapping_mul(MUL);
            for (&w, p) in &c.wonders {
                oc = (oc ^ (u64::from(w.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64)))
                    .wrapping_mul(MUL);
            }
            if let Some(rel) = self.city_religion(c) {
                mix_str(&mut oc, rel);
            } else {
                oc = oc.wrapping_mul(MUL);
            }
        }
        oc ^= oc >> 29;

        let city_stamps = self.cities.vision_stamps();
        let has_roster = !player.governor_roster.is_empty();
        let mut other_sig = self.game_speed.scale(100.0).to_bits().wrapping_mul(MUL)
            ^ city_stamps.owned(pid).rotate_left(13);
        for &b in self.base_ruleset.id().as_bytes() {
            other_sig = (other_sig ^ u64::from(b)).wrapping_mul(MUL);
        }
        for p in &self.players {
            if p.is_minor && !p.is_barbarian {
                let suz = self.suzerain_of(p.id);
                let suz_u = suz.unwrap_or(usize::MAX) as u64;
                other_sig = (other_sig
                    ^ ((p.id as u64) << 48)
                    ^ (u64::from(p.alive) << 40)
                    ^ (suz_u << 16))
                    .wrapping_mul(MUL);
                if suz == Some(pid) || (has_roster && p.alive) {
                    other_sig = (other_sig ^ city_stamps.owned(p.id)).wrapping_mul(MUL);
                    for &b in p.civ.as_bytes() {
                        other_sig = (other_sig ^ u64::from(b)).wrapping_mul(MUL);
                    }
                }
            }
            if let Some(rel) = p.religion.as_deref() {
                other_sig = (other_sig
                    ^ ((p.id as u64) << 16)
                    ^ (p.religion_beliefs.len() as u64)
                    ^ 0x5555_0001)
                    .wrapping_mul(MUL);
                for &b in rel.as_bytes() {
                    other_sig = (other_sig ^ u64::from(b)).wrapping_mul(MUL);
                }
                for &belief in &p.religion_beliefs {
                    other_sig = (other_sig ^ u64::from(belief.id())).wrapping_mul(MUL);
                }
            }
        }
        if self.player_can_have_cs_bonus(pid) {
            let cs_bits = u64::from(self.grants_city_state_unique_bonus(pid, "Mexico City"))
                | (u64::from(self.grants_city_state_unique_bonus(pid, "Buenos Aires")) << 1)
                | (u64::from(self.grants_city_state_unique_bonus(pid, "Zanzibar")) << 2)
                | (u64::from(self.grants_city_state_unique_bonus(pid, "Muscat")) << 3);
            other_sig = (other_sig ^ (cs_bits << 56)).wrapping_mul(MUL);
        }
        other_sig ^= other_sig >> 29;

        let garrison_sig = if has_garrison_policy {
            let unit_is_military = &tables.unit_is_military;
            let mut gsig = 1u64;
            for &c in cities {
                let garrison = self.unit_ids_at(c.pos).iter().any(|id| {
                    let o = &self.units[id];
                    o.owner == pid
                        && unit_is_military
                            .get(o.kind.id() as usize)
                            .copied()
                            .unwrap_or_else(|| self.rules.units[o.kind].class == "military")
                });
                gsig = (gsig ^ ((u64::from(c.id) << 1) | u64::from(garrison))).wrapping_mul(MUL);
            }
            gsig
        } else {
            0
        };

        Some(LuxuryAllocBoardKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            pid,
            tiles_state_id: self.map.tiles.state_id(),
            player_sig,
            other_sig,
            war_deals_pol_sig: wdp,
            owner_cities_sig: oc,
            garrison_sig,
        })
    }

    fn luxury_alloc_fast_key(&self, pid: usize) -> Option<(LuxuryAllocFastKey, Arc<Vec<u16>>)> {
        if self.query_memo.policy_reads_on.get()
            || !self.active_congress_effects.is_empty()
            || !self.observed_city_palaces.is_empty()
            || !self.players[pid].attached_modifiers.is_empty()
            || self.rules.techs.len() > 128
            || self.rules.civics.len() > 128
        {
            return None;
        }
        let tiles_state_id = self.map.tiles.state_id();
        if tiles_state_id == 0 {
            return None;
        }
        let cities_owners_arc = self.cities.dense_owners()?;
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut ext = self
            .game_speed
            .scale(100.0)
            .to_bits()
            .wrapping_mul(MUL)
            .wrapping_add(self.wars.len() as u64);
        for &b in self.base_ruleset.id().as_bytes() {
            ext = (ext ^ u64::from(b)).wrapping_mul(MUL);
        }
        ext = (ext ^ (self.at_war.len() as u64)).wrapping_mul(MUL);
        for &(a, b) in &self.at_war {
            ext = (ext ^ (((a as u64) << 32) | (b as u64))).wrapping_mul(MUL);
        }
        let mut active_deals = 0u64;
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                active_deals += 1;
                let mut d = ((deal.from as u64) << 16) ^ (deal.to as u64);
                for (res, &amt) in &deal.offer.resources {
                    let mut rh = 0xcbf2_9ce4_8422_2325u64;
                    for &b in res.as_bytes() {
                        rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                    d = (d ^ rh ^ (amt as u64)).wrapping_mul(MUL);
                }
                for (res, &amt) in &deal.request.resources {
                    let mut rh = 0xcbf2_9ce4_8422_2325u64;
                    for &b in res.as_bytes() {
                        rh = (rh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                    }
                    d = (d ^ rh ^ ((amt as u64).rotate_left(17))).wrapping_mul(MUL);
                }
                ext = (ext ^ d).wrapping_mul(MUL);
            }
        }
        ext = (ext ^ active_deals).wrapping_mul(MUL);
        ext ^= ext >> 29;
        let owner_player = &self.players[pid];
        let owner_policies_sig =
            if owner_player.anarchy_turns == 0 && !owner_player.policies.is_empty() {
                hash_amenity_policies(&owner_player.policies)
            } else {
                0
            };
        let key = LuxuryAllocFastKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            pid,
            tiles_state_id,
            cities_owners_ptr: Arc::as_ptr(&cities_owners_arc) as usize,
            owner_policies_sig,
            turn: self.turn,
            ext_sig: ext,
        };
        Some((key, cities_owners_arc))
    }

    fn luxury_alloc_fast_lookup(&self, key: LuxuryAllocFastKey) -> Option<LuxuryAllocCached> {
        let cur_units_epoch = self.units.vision_epoch();
        let cur_units_ptr = Arc::as_ptr(&self.units.0) as usize;
        let players_slice = self.players.0.as_slice();
        LUXURY_ALLOC_FAST_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let pos = cache.iter().position(|e| {
                e.key.pid == key.pid
                    && e.key.tiles_state_id == key.tiles_state_id
                    && e.key == key
                    && e.players.len() == players_slice.len()
                    && e.rules_weak.strong_count() > 0
                    && e.cities_owners_weak.strong_count() > 0
                    && e.players.iter().zip(players_slice.iter()).all(
                        |((wk, ptr, ep), (arc, cur_ep))| {
                            Arc::as_ptr(arc) as usize == *ptr
                                && *cur_ep == *ep
                                && wk.strong_count() > 0
                        },
                    )
                    && (!e.has_garrison_policy
                        || (e.units_epoch == cur_units_epoch
                            && e.units_ptr == cur_units_ptr
                            && e.units_weak
                                .as_ref()
                                .is_some_and(|wk| wk.strong_count() > 0)))
            })?;
            if pos != 0 {
                cache[..=pos].rotate_right(1);
            }
            let e = &cache[0];
            Some((
                Arc::clone(&e.alloc),
                Arc::clone(&e.local_amenities),
                e.no_national_parks,
            ))
        })
    }

    fn luxury_alloc_fast_store(
        &self,
        key: LuxuryAllocFastKey,
        cities_owners_arc: &Arc<Vec<u16>>,
        has_garrison_policy: bool,
        alloc: Arc<BTreeMap<u32, i64>>,
        local_amenities: Arc<Vec<(u32, i64)>>,
        no_national_parks: bool,
    ) {
        let units_epoch = self.units.vision_epoch();
        let (units_ptr, units_weak) = if has_garrison_policy {
            (
                Arc::as_ptr(&self.units.0) as usize,
                Some(Arc::downgrade(&self.units.0)),
            )
        } else {
            (0, None)
        };
        let players: Vec<(Weak<crate::game::Player>, usize, u64)> = self
            .players
            .0
            .iter()
            .map(|(arc, ep)| (Arc::downgrade(arc), Arc::as_ptr(arc) as usize, *ep))
            .collect();
        let entry = LuxuryAllocFastEntry {
            key,
            rules_weak: Arc::downgrade(&self.rules),
            cities_owners_weak: Arc::downgrade(cities_owners_arc),
            players,
            has_garrison_policy,
            units_ptr,
            units_weak,
            units_epoch,
            alloc,
            local_amenities,
            no_national_parks,
        };
        LUXURY_ALLOC_FAST_CACHE.with(|cell| {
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
                if cache.len() >= LUXURY_ALLOC_FAST_CAP {
                    cache.pop();
                }
                cache.insert(0, entry);
            }
        });
    }

    pub(in crate::game) fn luxury_amenity_allocations_uncached(
        &self,
        pid: usize,
    ) -> BTreeMap<u32, i64> {
        let arc = self.luxury_amenity_allocations_uncached_arc(pid, None);
        Arc::try_unwrap(arc).unwrap_or_else(|shared| (*shared).clone())
    }

    pub(in crate::game) fn luxury_amenity_allocations_shared(
        &self,
        pid: usize,
    ) -> Arc<BTreeMap<u32, i64>> {
        self.luxury_amenity_allocations_uncached_arc(pid, None)
    }

    fn luxury_amenity_allocations_uncached_arc(
        &self,
        pid: usize,
        precomputed_fast: Option<Option<(LuxuryAllocFastKey, Arc<Vec<u16>>)>>,
    ) -> Arc<BTreeMap<u32, i64>> {
        let fast_key = match precomputed_fast {
            Some(pre) => pre,
            None => {
                let fk = self.luxury_alloc_fast_key(pid);
                if let Some((fkey, _)) = fk.as_ref() {
                    if let Some((alloc_arc, local_arc, no_national_parks)) =
                        self.luxury_alloc_fast_lookup(*fkey)
                    {
                        if amenity_cache_audit_enabled() {
                            let cities: Vec<&City> = self.cities.with_ids_for_owner(pid, |cids| {
                                cids.iter().map(|cid| &self.cities[cid]).collect()
                            });
                            let (fresh, _, _) =
                                self.luxury_amenity_allocations_compute(pid, &cities, false);
                            assert_eq!(
                                *alloc_arc, fresh,
                                "CIVVIS_AMENITY_CACHE_AUDIT: stale fast luxury allocation for seat {pid} on turn {}",
                                self.turn
                            );
                        }
                        if no_national_parks {
                            if let Some(memo) = self.query_memo.national_parks.borrow_mut().as_mut()
                            {
                                memo.entry(pid).or_default();
                            }
                        }
                        if !local_arc.is_empty() {
                            if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                                for &(cid, val) in local_arc.iter() {
                                    memo.insert(cid, val);
                                }
                            }
                            self.keep_local_amenities_batch(pid, &local_arc);
                        }
                        return alloc_arc;
                    }
                }
                fk
            }
        };
        let cities: Vec<&City> = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().map(|cid| &self.cities[cid]).collect()
        });
        if cities.is_empty() {
            return Arc::new(BTreeMap::new());
        }
        let has_luxury_congress = self
            .active_congress_effects
            .iter()
            .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
        // Every ordinary luxury reaches at least 4 cities; without a World
        // Congress luxury resolution, an empire of 4 or fewer cities always
        // gives every city every luxury.
        if !has_luxury_congress && cities.len() <= 4 {
            let count = self.with_empire_luxury_names(pid, |set| set.len() as i64);
            return Arc::new(cities.iter().map(|city| (city.id, count)).collect());
        }
        // ★ One memo scope over the whole split. Ranking the cities by need
        // derives every city's local Amenities, and each of those walks the
        // empire's regional slots and asks whether their source cities are
        // powered: facts of the empire, not of the city. With no scope open
        // (a caller asking for one city's share, outside any decision) each
        // city derived them again. Nothing is written while `&self` is held,
        // so an answer kept for one city is the one the next would derive.
        let _memo = self.city_yields_query_memo();
        let can_board_cache = !self.query_memo.policy_reads_on.get()
            && self.players[pid].attached_modifiers.is_empty()
            && self.observed_city_palaces.is_empty()
            && self.map.tiles.state_id() != 0
            && self.rules.techs.len() <= 128
            && self.rules.civics.len() <= 128;
        let board_key = if can_board_cache {
            let tables = self
                .rules
                .amenity_rule_tables
                .get_or_init(|| AmenityRuleTables::build(&self.rules));
            self.luxury_alloc_board_key(pid, &cities, tables)
        } else {
            None
        };
        if let Some(key) = board_key {
            let set_idx = luxury_alloc_set_index(&key);
            let cached = LUXURY_ALLOC_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let core_eq = |s: &LuxuryAllocBoardSlot| {
                    s.key.rules_ptr == key.rules_ptr
                        && s.key.pid == key.pid
                        && s.key.player_sig == key.player_sig
                        && s.key.other_sig == key.other_sig
                        && s.key.war_deals_pol_sig == key.war_deals_pol_sig
                        && s.key.owner_cities_sig == key.owner_cities_sig
                        && s.key.garrison_sig == key.garrison_sig
                        && s.rules_weak.strong_count() > 0
                };
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if core_eq(s)
                            && (s.key.tiles_state_id == key.tiles_state_id
                                || s.secondary_tiles_state_id == key.tiles_state_id)
                        {
                            let res = (
                                Arc::clone(&s.alloc),
                                Arc::clone(&s.local_amenities),
                                s.no_national_parks,
                            );
                            let stamp = set.tick();
                            if let Some(slot) = set.ways[w].as_mut() {
                                slot.last_use = stamp;
                            }
                            if w != 0 {
                                set.ways.swap(0, w);
                            }
                            return Some(res);
                        }
                    }
                }
                let mut best_cand: Option<(usize, u32, u64, bool)> = None;
                for (w, slot_opt) in set.ways.iter().enumerate() {
                    let Some(s) = slot_opt.as_ref() else {
                        continue;
                    };
                    if !core_eq(s) {
                        continue;
                    }
                    if best_cand.is_some_and(|(_, lu, _, _)| s.last_use <= lu) {
                        continue;
                    }
                    if self
                        .map
                        .tiles
                        .single_writes_since_state(s.key.tiles_state_id)
                        .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.key.tiles_state_id, false));
                    } else if s.secondary_tiles_state_id != 0
                        && self
                            .map
                            .tiles
                            .single_writes_since_state(s.secondary_tiles_state_id)
                            .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.secondary_tiles_state_id, true));
                    }
                }
                if let Some((w, _, prev_state_id, is_secondary)) = best_cand {
                    if let Some(writes) = self.map.tiles.single_writes_since_state(prev_state_id) {
                        let tiles_slice = self.map.tiles.values().as_slice();
                        let has_roster = !self.players[pid].governor_roster.is_empty();
                        let max_dist = if self.cities.player_has_any_wonder(pid) {
                            9
                        } else {
                            6
                        };
                        let owners_mask = if self.players.len() <= 64 {
                            let mut m = 1u64 << pid;
                            for op in &self.players {
                                if op.is_minor
                                    && !op.is_barbarian
                                    && (self.suzerain_of(op.id) == Some(pid)
                                        || (has_roster && op.alive))
                                {
                                    m |= 1u64 << op.id;
                                }
                            }
                            Some(m)
                        } else {
                            None
                        };
                        let untouched = writes.iter().all(|&(_, _, pos_opt)| {
                            let Some(pos) = pos_opt else {
                                return false;
                            };
                            let Some(idx) = self.map.tiles.index_of(pos) else {
                                return false;
                            };
                            if let Some(owner) = tiles_slice[idx]
                                .owner_city
                                .and_then(|cid| self.cities.owner_of(cid))
                            {
                                if let Some(mask) = owners_mask {
                                    if (mask & (1u64 << owner)) != 0 {
                                        return false;
                                    }
                                } else {
                                    if owner == pid {
                                        return false;
                                    }
                                    let op = &self.players[owner];
                                    if op.is_minor
                                        && !op.is_barbarian
                                        && (self.suzerain_of(owner) == Some(pid)
                                            || (has_roster && op.alive))
                                    {
                                        return false;
                                    }
                                }
                            }
                            cities
                                .iter()
                                .all(|c| self.wdist_capped(c.pos, pos, max_dist) > max_dist)
                        });
                        if untouched {
                            let stamp = set.tick();
                            let slot = set.ways[w].as_mut().expect("matched luxury slot");
                            if is_secondary {
                                slot.secondary_tiles_state_id = key.tiles_state_id;
                            } else {
                                slot.key.tiles_state_id = key.tiles_state_id;
                            }
                            slot.last_use = stamp;
                            return Some((
                                Arc::clone(&slot.alloc),
                                Arc::clone(&slot.local_amenities),
                                slot.no_national_parks,
                            ));
                        }
                    }
                }
                None
            });
            if let Some((alloc_arc, local_arc, no_national_parks)) = cached {
                if amenity_cache_audit_enabled() {
                    let (fresh, _, _) =
                        self.luxury_amenity_allocations_compute(pid, &cities, has_luxury_congress);
                    assert_eq!(
                        *alloc_arc, fresh,
                        "CIVVIS_AMENITY_CACHE_AUDIT: stale luxury allocation for seat {pid} on turn {}",
                        self.turn
                    );
                }
                if let Some((fkey, co_arc)) = fast_key.as_ref() {
                    self.luxury_alloc_fast_store(
                        *fkey,
                        co_arc,
                        key.garrison_sig != 0,
                        Arc::clone(&alloc_arc),
                        Arc::clone(&local_arc),
                        no_national_parks,
                    );
                }
                if no_national_parks {
                    if let Some(memo) = self.query_memo.national_parks.borrow_mut().as_mut() {
                        memo.entry(pid).or_default();
                    }
                }
                if !local_arc.is_empty() {
                    if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                        for &(cid, val) in local_arc.iter() {
                            memo.insert(cid, val);
                        }
                    }
                    self.keep_local_amenities_batch(pid, &local_arc);
                }
                return alloc_arc;
            }
        }
        let (alloc, local_amenities, no_national_parks) =
            self.luxury_amenity_allocations_compute(pid, &cities, has_luxury_congress);
        let alloc_arc = Arc::new(alloc);
        if let Some(key) = board_key {
            let local_arc = Arc::new(local_amenities);
            if let Some((fkey, co_arc)) = fast_key.as_ref() {
                self.luxury_alloc_fast_store(
                    *fkey,
                    co_arc,
                    key.garrison_sig != 0,
                    Arc::clone(&alloc_arc),
                    Arc::clone(&local_arc),
                    no_national_parks,
                );
            }
            let set_idx = luxury_alloc_set_index(&key);
            LUXURY_ALLOC_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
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
                                && e.key.pid == key.pid
                                && e.key.rules_ptr == key.rules_ptr
                                && e.key.tiles_state_id != key.tiles_state_id
                                && self
                                    .map
                                    .tiles
                                    .single_writes_since_state(e.key.tiles_state_id)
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
                set.ways[victim] = Some(LuxuryAllocBoardSlot {
                    key,
                    rules_weak: Arc::downgrade(&self.rules),
                    secondary_tiles_state_id: 0,
                    alloc: Arc::clone(&alloc_arc),
                    local_amenities: local_arc,
                    no_national_parks,
                    last_use: stamp,
                });
            });
        }
        alloc_arc
    }

    fn luxury_amenity_allocations_compute(
        &self,
        pid: usize,
        cities: &[&City],
        has_congress: bool,
    ) -> (BTreeMap<u32, i64>, Vec<(u32, i64)>, bool) {
        let names = AmenityNames::get();
        let mut reaches_stack = [0usize; 32];
        let mut reaches_len = 0usize;
        let mut reaches_overflow: Vec<usize> = Vec::new();
        let tlatoani = self.has_ability(pid, "gifts_for_the_tlatoani");
        let cinnamon = names.cinnamon;
        let cloves = names.cloves;
        self.with_empire_luxury_names(pid, |luxuries| {
            for &luxury in luxuries {
                if has_congress && self.congress_effect_active("luxury_policy", "B", &luxury) {
                    continue;
                }
                let copies =
                    if has_congress && self.congress_effect_active("luxury_policy", "A", &luxury) {
                        self.resource_access_count(pid, &luxury).max(1) as usize
                    } else {
                        1_usize
                    };
                // Cinnamon and Cloves each provide six Amenities. The Aztec
                // ability independently raises every ordinary Luxury to the same
                // six-city reach.
                let reach = if luxury == cinnamon || luxury == cloves || tlatoani {
                    6
                } else {
                    4
                };
                for _ in 0..copies {
                    if reaches_overflow.is_empty() && reaches_len < reaches_stack.len() {
                        reaches_stack[reaches_len] = reach;
                        reaches_len += 1;
                    } else {
                        if reaches_overflow.is_empty() {
                            reaches_overflow.extend_from_slice(&reaches_stack[..reaches_len]);
                        }
                        reaches_overflow.push(reach);
                    }
                }
            }
        });
        let reaches: &[usize] = if reaches_overflow.is_empty() {
            &reaches_stack[..reaches_len]
        } else {
            &reaches_overflow
        };
        // If every luxury reaches every city (including no luxuries at all),
        // need cannot affect the answer. Avoid valuing the whole empire just
        // to discover that every city receives the same supply.
        if reaches.iter().all(|reach| *reach >= cities.len()) {
            return (
                cities
                    .iter()
                    .map(|city| (city.id, reaches.len() as i64))
                    .collect(),
                Vec::new(),
                false,
            );
        }
        let ctx = self.build_empire_local_amenity_ctx(pid, cities);
        let cached_parks = self
            .query_memo
            .national_parks
            .borrow()
            .as_ref()
            .and_then(|memo| memo.get(&pid).cloned());
        let mut saw_national_park = false;
        let mut city_surpluses: Vec<(u32, i64)> = Vec::with_capacity(cities.len());
        let mut computed_local: Vec<(u32, i64)> = Vec::with_capacity(cities.len());
        let mut all_local_for_cache: Vec<(u32, i64)> = Vec::with_capacity(cities.len());
        let mut no_national_parks = false;
        if let Some(parks) = cached_parks.as_deref() {
            no_national_parks = parks.is_empty();
            for &city in cities {
                let local = crate::game::remembered(&self.query_memo.amenities, city.id, || {
                    self.city_local_amenities_inner(
                        city,
                        Some(&ctx),
                        Some(parks),
                        &mut saw_national_park,
                    )
                });
                all_local_for_cache.push((city.id, local));
                city_surpluses.push((city.id, local - Self::city_amenities_required(city)));
            }
        } else {
            // Fast path: evaluate all cities assuming zero National Parks while
            // watching every owned tile for the `national_park` improvement. If
            // none appears (99.9% of turns), we skip the duplicate whole-empire
            // tile pass in `established_national_parks_uncached` and populate
            // both memos cleanly.
            let mut any_pre_cached = false;
            let has_amenities_memo = self
                .query_memo
                .amenities
                .borrow()
                .as_ref()
                .is_some_and(|m| !m.is_empty());
            for &city in cities {
                let pre = if has_amenities_memo {
                    self.query_memo
                        .amenities
                        .borrow()
                        .as_ref()
                        .and_then(|memo| memo.get(&city.id).copied())
                } else {
                    None
                };
                let local = if let Some(val) = pre {
                    any_pre_cached = true;
                    val
                } else {
                    let val = self.city_local_amenities_inner(
                        city,
                        Some(&ctx),
                        Some(&[]),
                        &mut saw_national_park,
                    );
                    computed_local.push((city.id, val));
                    val
                };
                all_local_for_cache.push((city.id, local));
                city_surpluses.push((city.id, local - Self::city_amenities_required(city)));
            }
            if saw_national_park || any_pre_cached {
                let parks = self.established_national_parks(pid);
                if !parks.is_empty() {
                    city_surpluses.clear();
                    all_local_for_cache.clear();
                    for &city in cities {
                        let local =
                            crate::game::remembered(&self.query_memo.amenities, city.id, || {
                                self.city_local_amenities_inner(
                                    city,
                                    Some(&ctx),
                                    Some(&parks),
                                    &mut saw_national_park,
                                )
                            });
                        all_local_for_cache.push((city.id, local));
                        city_surpluses.push((city.id, local - Self::city_amenities_required(city)));
                    }
                } else {
                    no_national_parks = true;
                    if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                        for &(cid, val) in &computed_local {
                            memo.insert(cid, val);
                        }
                    }
                    self.keep_local_amenities_batch(pid, &computed_local);
                }
            } else {
                no_national_parks = true;
                if let Some(memo) = self.query_memo.national_parks.borrow_mut().as_mut() {
                    memo.insert(pid, Vec::new());
                }
                if let Some(memo) = self.query_memo.amenities.borrow_mut().as_mut() {
                    for &(cid, val) in &computed_local {
                        memo.insert(cid, val);
                    }
                }
                self.keep_local_amenities_batch(pid, &computed_local);
            }
        }
        (
            split_luxuries(city_surpluses.into_iter(), reaches),
            all_local_for_cache,
            no_national_parks,
        )
    }

    /// Amenities supplied to this city before subtracting its population need
    /// or an empire-wide bankruptcy penalty.
    ///
    /// On a mirrored board this includes the host-to-model correction the
    /// mirror derived (`observed_city_amenity_adjustments`), so the count a
    /// viewer reads beside `amenities_required` is the host's own count and
    /// not the model's — the two disagreed by up to three on live Rome
    /// (host 3, model 6, run civvis-20260816T011314Z t151) because Firaxis
    /// does not hand luxuries to the neediest city first the way CIVVIS does.
    /// The surplus below reads through here, so the correction is applied
    /// exactly once.
    pub fn city_amenities(&self, city: &City) -> i64 {
        let adj = if self.observed_city_amenity_adjustments.is_empty() {
            0
        } else {
            self.observed_city_amenity_adjustments
                .get(&city.id)
                .copied()
                .unwrap_or(0)
        };
        // When no outer memo scope is active and the luxury split is not yet
        // cached, check the fast board-state cache first for stored cities so
        // repeated queries read both luxury and local amenities with zero
        // QueryMemo allocation, zero BTreeMap clone, and zero key rehashing.
        let (_memo, luxury) = if self.query_memo.lux_alloc.borrow().is_some() {
            (None, self.city_luxury_amenities(city))
        } else if let Some(amenities) = self.kept_luxury_for_city(city.owner, city.id) {
            (None, amenities)
        } else {
            let is_stored = self
                .cities
                .get(&city.id)
                .is_some_and(|stored| std::ptr::eq(stored, city));
            let precomputed_fast = if is_stored {
                let has_luxury_congress = !self.active_congress_effects.is_empty()
                    && self
                        .active_congress_effects
                        .iter()
                        .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
                if !has_luxury_congress
                    && self
                        .cities
                        .with_ids_for_owner(city.owner, |cids| cids.len())
                        <= 4
                {
                    let count = self.with_empire_luxury_names(city.owner, |set| set.len() as i64);
                    return self.city_local_amenities(city) + count + adj;
                }
                let fk = self.luxury_alloc_fast_key(city.owner);
                if let Some((fkey, _)) = fk.as_ref() {
                    if let Some((alloc_arc, local_arc, _)) = self.luxury_alloc_fast_lookup(*fkey) {
                        let lux = alloc_arc.get(&city.id).copied().unwrap_or(0);
                        let local = local_arc
                            .iter()
                            .find(|&&(cid, _)| cid == city.id)
                            .map(|&(_, v)| v);
                        if !amenity_cache_audit_enabled() {
                            return local.unwrap_or_else(|| self.city_local_amenities(city))
                                + lux
                                + adj;
                        }
                        let ans =
                            local.unwrap_or_else(|| self.city_local_amenities(city)) + lux + adj;
                        let fresh_alloc = {
                            let _m = self.city_yields_query_memo();
                            self.luxury_amenity_allocations_uncached(city.owner)
                        };
                        let fresh = self.city_local_amenities(city)
                            + fresh_alloc.get(&city.id).copied().unwrap_or(0)
                            + adj;
                        assert_eq!(
                            ans, fresh,
                            "CIVVIS_AMENITY_CACHE_AUDIT: stale fast city_amenities for city {} (seat {}) on turn {}",
                            city.id, city.owner, self.turn
                        );
                        return ans;
                    }
                }
                Some(fk)
            } else {
                None
            };
            let memo = self.city_yields_query_memo();
            let value = self.luxury_amenity_allocations_uncached_arc(city.owner, precomputed_fast);
            self.keep_luxury_split(city.owner, &value);
            let amenities = value.get(&city.id).copied().unwrap_or(0);
            (Some(memo), amenities)
        };
        self.city_local_amenities(city) + luxury + adj
    }

    pub fn city_amenity_surplus(&self, city: &City) -> i64 {
        self.city_amenities(city)
            - Self::city_amenities_required(city)
            - self.players[city.owner].bankruptcy_amenity_penalty
    }

    /// Exact clone-free [`Game::city_amenity_surplus`] for a hypothetical
    /// freshly founded `pop == 1` city at `site` (`cid = next_id`), returning
    /// `None` on rare edge cases so the caller can fall back to
    /// `speculative_clone`.
    pub(super) fn speculative_new_city_amenity_surplus(
        &self,
        pid: usize,
        site: Pos,
        is_capital: bool,
        has_trajan_monument: bool,
        next_id: u32,
    ) -> Option<i64> {
        if self
            .active_congress_effects
            .iter()
            .any(|e| e.expires > self.turn && e.resolution == "luxury_policy")
            || !self.observed_city_palaces.is_empty()
            || (!self.observed_city_amenity_adjustments.is_empty()
                && self
                    .observed_city_amenity_adjustments
                    .contains_key(&next_id))
        {
            return None;
        }
        let tables = self
            .rules
            .amenity_rule_tables
            .get_or_init(|| AmenityRuleTables::build(&self.rules));
        if has_trajan_monument {
            let mid = crate::name!("monument").id() as usize;
            if tables.building_flags.get(mid).copied().unwrap_or(0) != 0 {
                return None;
            }
        }
        let existing_palace = self.cities.palace_city_id(pid);
        if is_capital && existing_palace.is_some() {
            return None;
        }
        let is_palace = is_capital || existing_palace.is_none();
        let site_idx = self.map.tiles.index_of(site)?;
        let tiles = self.map.tiles.values().as_slice();
        let site_tile = &tiles[site_idx];
        if site_tile.owner_city.is_some() || self.city_at(site).is_some() {
            return None;
        }

        let _memo = self.query_memo();
        let parks_empty = {
            let cached = self
                .query_memo
                .national_parks
                .borrow()
                .as_ref()
                .and_then(|memo| memo.get(&pid).map(Vec::is_empty));
            cached.unwrap_or_else(|| self.established_national_parks(pid).is_empty())
        };
        if !parks_empty {
            return None;
        }

        // Check whether founding here changes `empire_luxury_names(pid)`.
        let mut has_resource_trade: Option<bool> = None;
        let check_trade = |cache: &mut Option<bool>| -> bool {
            *cache.get_or_insert_with(|| {
                !self.active_trade_deals.is_empty()
                    && self.active_trade_deals.iter().any(|deal| {
                        deal.ends > self.turn
                            && (deal.from == pid || deal.to == pid)
                            && (!deal.offer.resources.is_empty()
                                || !deal.request.resources.is_empty())
                    })
            })
        };
        if let Some(res) = site_tile.resource {
            if !site_tile.pillaged {
                let rid = res.id() as usize;
                let rclass = tables.resource_class.get(rid).copied().unwrap_or(0);
                if rclass == 1
                    || (rclass == 2 && self.grants_city_state_unique_bonus(pid, "Buenos Aires"))
                {
                    if check_trade(&mut has_resource_trade) {
                        return None;
                    }
                    let already_have = self.with_empire_luxury_names(pid, |s| s.contains(&res));
                    if !already_have {
                        return None;
                    }
                }
            }
        }

        let names = AmenityNames::get();
        let ent_complex = names.entertainment_complex;
        let feat_flags = &tables.feature_flags;
        let imp_flags = &tables.improvement_flags;
        let mut feature_supply = 0.0_f64;

        // City center tile (`prepare_city_center` clears forest/jungle/marsh and improvements).
        if let Some(feature) = site_tile.feature {
            if !matches!(feature.as_str(), "forest" | "jungle" | "marsh") {
                let fid = feature.id() as usize;
                let ff = feat_flags.get(fid).copied().unwrap_or(0);
                if ff & FEAT_AMENITY_LOCAL != 0 {
                    feature_supply += tables.feature_city_amenity[fid];
                }
                if ff & FEAT_AMENITY_ENT_ADJ != 0
                    && self
                        .map
                        .neighbor_indices(site_idx)
                        .as_slice()
                        .iter()
                        .any(|&nb| tiles[nb as usize].district == Some(ent_complex))
                {
                    feature_supply += tables.feature_ent_adj_amenity[fid];
                }
            }
        }

        // First-ring unowned tiles claimed in `self.nbrs(site)` order.
        for nb in self.nbrs(site) {
            let Some(nb_idx) = self.map.tiles.index_of(nb) else {
                continue;
            };
            let nb_tile = &tiles[nb_idx];
            if nb_tile.owner_city.is_some() {
                continue;
            }
            if nb_tile.resource.is_some() && nb_tile.improvement.is_some() && !nb_tile.pillaged {
                return None;
            }
            if let Some(feature) = nb_tile.feature {
                let fid = feature.id() as usize;
                let ff = feat_flags.get(fid).copied().unwrap_or(0);
                if ff & FEAT_AMENITY_LOCAL != 0 {
                    feature_supply += tables.feature_city_amenity[fid];
                }
                if ff & FEAT_AMENITY_ENT_ADJ != 0
                    && self
                        .map
                        .neighbor_indices(nb_idx)
                        .as_slice()
                        .iter()
                        .any(|&adj| tiles[adj as usize].district == Some(ent_complex))
                {
                    feature_supply += tables.feature_ent_adj_amenity[fid];
                }
            }
            if let Some(improvement) = nb_tile.improvement {
                let iid = improvement.id() as usize;
                if imp_flags.get(iid).copied().unwrap_or(0) != 0 {
                    return None;
                }
            }
        }

        let mut supply = self.policy_effect(pid, names.city_amenities);
        supply += if is_palace {
            tables.palace_amenity
        } else {
            0.0
        };
        let regional_slots = self.regional_slots(pid);
        if !regional_slots.is_empty() {
            supply += self.regional_amenity_at(site, &regional_slots);
        }
        if self.cities.player_has_any_wonder(pid) {
            let mut wonder_amenities = 0.0;
            self.cities.with_ids_for_owner(pid, |cids| {
                for &scid in cids {
                    let source = &self.cities[&scid];
                    if source.wonders.is_empty() {
                        continue;
                    }
                    for (wonder, position) in &source.wonders {
                        let spec = &self.rules.wonders[wonder];
                        if spec.regional_range > 0
                            && self.wdist(*position, site) <= spec.regional_range
                        {
                            wonder_amenities += spec.amenity;
                        }
                    }
                }
            });
            supply += wonder_amenities;
        }
        supply += feature_supply;
        supply += self.gov_effects(pid).amenity;
        let player = &self.players[pid];
        if !player.policies.is_empty() || !player.attached_modifiers.is_empty() {
            let unit_is_military = &tables.unit_is_military;
            let garrison = self.unit_ids_at(site).iter().any(|id| {
                let o = &self.units[id];
                o.owner == pid
                    && unit_is_military
                        .get(o.kind.id() as usize)
                        .copied()
                        .unwrap_or_else(|| self.rules.units[o.kind].class == "military")
            });
            if garrison {
                supply += self.policy_effect(pid, names.garrison_amenity);
            }
        }
        let new_local = supply.round() as i64 - self.war_weariness_amenity_loss(pid);

        let existing_count = self.cities.with_ids_for_owner(pid, |cids| cids.len());
        let new_count = existing_count + 1;
        let luxury = if new_count <= 4 {
            self.with_empire_luxury_names(pid, |set| set.len() as i64)
        } else {
            let tlatoani = self.has_ability(pid, "gifts_for_the_tlatoani");
            let cinnamon = names.cinnamon;
            let cloves = names.cloves;
            let mut reaches = Vec::new();
            self.with_empire_luxury_names(pid, |luxuries| {
                reaches.reserve(luxuries.len());
                for &luxury in luxuries {
                    let reach = if luxury == cinnamon || luxury == cloves || tlatoani {
                        6
                    } else {
                        4
                    };
                    reaches.push(reach);
                }
            });
            if reaches.iter().all(|&reach| reach >= new_count) {
                reaches.len() as i64
            } else {
                let existing_cities: Vec<&City> = self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter().map(|cid| &self.cities[cid]).collect()
                });
                let ctx = self.build_empire_local_amenity_ctx(pid, &existing_cities);
                let mut saw_park = false;
                let mut surpluses = Vec::with_capacity(new_count);
                for &city in &existing_cities {
                    let local =
                        crate::game::remembered(&self.query_memo.amenities, city.id, || {
                            self.city_local_amenities_inner(
                                city,
                                Some(&ctx),
                                Some(&[]),
                                &mut saw_park,
                            )
                        });
                    surpluses.push((city.id, local - Self::city_amenities_required(city)));
                }
                surpluses.push((next_id, new_local - 1));
                split_luxuries_for(surpluses.into_iter(), &reaches, next_id)
            }
        };
        Some(new_local + luxury - 1 - player.bankruptcy_amenity_penalty)
    }

    fn regional_amenity_at(&self, pos: Pos, slots: &[RegionalSlot]) -> f64 {
        let names = AmenityNames::get();
        let mut stack_groups: [(&str, f64); 8] = [("", 0.0); 8];
        let mut stack_len = 0usize;
        let mut spill_groups: Option<Vec<(&str, f64)>> = None;
        for slot in slots {
            if self.wdist_capped(slot.origin, pos, slot.range) > slot.range {
                continue;
            }
            let source = &self.cities[&slot.source];
            let spec = &self.rules.buildings[&slot.building];
            let group = regional_group(slot.building, spec);
            let mut source_amenity = spec.amenity;
            if self.city_is_powered(source) && !spec.effects.is_empty() {
                source_amenity += spec.effects.get_name(names.powered_amenity).unwrap_or(0.0);
            }
            let entry: &mut (&str, f64) = if let Some(ref mut vec) = spill_groups {
                if let Some(i) = vec.iter().position(|(k, _)| *k == group) {
                    &mut vec[i]
                } else {
                    vec.push((group, 0.0));
                    vec.last_mut().unwrap()
                }
            } else if let Some(i) = stack_groups[..stack_len]
                .iter()
                .position(|(k, _)| *k == group)
            {
                &mut stack_groups[i]
            } else if stack_len < stack_groups.len() {
                let i = stack_len;
                stack_groups[i] = (group, 0.0);
                stack_len += 1;
                &mut stack_groups[i]
            } else {
                let mut vec = Vec::with_capacity(stack_groups.len() + 4);
                vec.extend_from_slice(&stack_groups);
                vec.push((group, 0.0));
                spill_groups = Some(vec);
                spill_groups.as_mut().unwrap().last_mut().unwrap()
            };
            entry.1 = entry.1.max(source_amenity);
        }
        let slice: &mut [(&str, f64)] = match spill_groups.as_mut() {
            Some(vec) => vec.as_mut_slice(),
            None => &mut stack_groups[..stack_len],
        };
        if slice.is_empty() {
            return 0.0;
        }
        match slice.len() {
            0 | 1 => {}
            2 => {
                if slice[0].0 > slice[1].0 {
                    slice.swap(0, 1);
                }
            }
            _ => slice.sort_by_key_shared(|(group, _)| *group),
        }
        let mut amenities = 0.0;
        for &(_, group_amenities) in slice.iter() {
            amenities += group_amenities;
        }
        amenities
    }

    pub(super) fn amenity_yield_mult(&self, city: &City) -> f64 {
        Self::amenity_yield_mult_for(self.city_amenity_surplus(city))
    }

    /// Final Gathering Storm satisfaction bands after the December 2020
    /// restoration: Ecstatic begins at +5 and Happy at +3; the negative
    /// bands remain Displeased -1/-2 through Revolt at -7 or worse.
    pub(super) fn amenity_yield_mult_for(surplus: i64) -> f64 {
        if surplus >= 5 {
            1.20
        } else if surplus >= 3 {
            1.10
        } else if surplus >= 0 {
            1.0
        } else if surplus >= -2 {
            0.90
        } else if surplus >= -4 {
            0.80
        } else if surplus >= -6 {
            0.70
        } else {
            0.60
        }
    }

    /// Final Gathering Storm growth bands: Ecstatic +20%, Happy +10%,
    /// Displeased -15%, Unhappy -30%, Unrest and Revolt -100%. These are
    /// the Happiness contribution before adding other growth bonuses.
    pub(super) fn amenity_growth_mult(surplus: i64) -> f64 {
        if surplus >= 5 {
            1.20
        } else if surplus >= 3 {
            1.10
        } else if surplus >= 0 {
            1.0
        } else if surplus >= -2 {
            0.85
        } else if surplus >= -4 {
            0.70
        } else {
            0.0
        }
    }

    /// How many connected copies of every resource a player holds, in one
    /// pass over their cities.
    ///
    /// [`Self::connected_resource_count_unchecked`] walks every tile of every
    /// city the player owns to count one resource. Anything that sweeps the
    /// whole luxury or strategic table was doing that walk twenty-odd times
    /// over for a set of answers one walk produces.
    ///
    /// Keyed by interned name. Readers use point queries or collect the
    /// eligible keys into a sorted set before distributing any resources.
    pub(super) fn connected_resource_census(
        &self,
        pid: usize,
    ) -> crate::fast_map::FastMap<Name, i32> {
        let mut counts = crate::fast_map::FastMap::default();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                for position in &city.owned_tiles {
                    let tile = &self.map.tiles[position];
                    let Some(resource) = tile.resource else {
                        continue;
                    };
                    if self.tile_connects_resource(tile, resource, *position == city.pos) {
                        *counts.entry(resource).or_insert(0) += 1;
                    }
                }
            }
        });
        counts
    }

    fn resource_trade_balance(&self, pid: usize, res: &str) -> i32 {
        if self.active_trade_deals.is_empty() {
            return 0;
        }
        self.active_trade_deals
            .iter()
            .filter(|deal| deal.ends > self.turn)
            .map(|deal| {
                let offered = deal.offer.resources.get(res).copied().unwrap_or(0);
                let requested = deal.request.resources.get(res).copied().unwrap_or(0);
                if deal.from == pid {
                    requested - offered
                } else if deal.to == pid {
                    offered - requested
                } else {
                    0
                }
            })
            .sum()
    }

    /// Luxuries use connected and temporarily traded copies. Gathering Storm
    /// strategic resources instead expose the integer amount in their stockpile.
    /// [`Self::resource_access_count`] for a luxury, with the two answers
    /// that do not depend on which luxury it is passed in.
    /// `spec` is `res`'s own ruleset entry, so its visibility is read off it
    /// rather than looked up by name again.
    fn luxury_access_count(
        &self,
        pid: usize,
        res: Name,
        spec: &crate::rules::ResourceSpec,
        held: &LuxuryHoldings,
    ) -> i32 {
        let visible = self.unlocked(pid, &spec.tech, &spec.civic);
        let count =
            |census: &crate::fast_map::FastMap<Name, i32>| census.get(&res).copied().unwrap_or(0);
        let ordinary = if visible {
            count(&held.own) + held.clients.iter().map(count).sum::<i32>()
        } else {
            0
        } + self.resource_trade_balance(pid, res.as_str());
        let shared = held
            .amani
            .as_ref()
            .filter(|census| visible && count(census) > 0)
            .map(|_| 1)
            .unwrap_or(0);
        ordinary.max(shared).max(0)
    }

    pub(in crate::game) fn luxury_holdings(&self, pid: usize) -> LuxuryHoldings {
        let clients = self.suzerained_minors(pid);
        let amani_minor = if self.players[pid].governor_roster.is_empty() {
            None
        } else {
            self.amani_city_state_for_effect(pid, "luxury_resources")
                .map(|(_, minor)| minor)
        };
        LuxuryHoldings {
            own: self.connected_resource_census(pid),
            clients: clients
                .iter()
                .map(|minor| self.connected_resource_census(*minor))
                .collect(),
            amani: amani_minor.map(|minor| self.connected_resource_census(minor)),
        }
    }

    pub(in crate::game) fn resource_access_count_with_holdings(
        &self,
        pid: usize,
        res: Name,
        spec: &crate::rules::ResourceSpec,
        held: &LuxuryHoldings,
    ) -> i32 {
        if spec.class == "strategic" {
            self.strategic_stockpile(pid, res).floor().max(0.0) as i32
        } else {
            self.luxury_access_count(pid, res, spec, held)
        }
    }

    pub fn resource_access_count(&self, pid: usize, res: &str) -> i32 {
        match self
            .rules
            .resources
            .get(res)
            .map(|spec| spec.class.as_str())
        {
            Some("strategic") => self
                .strategic_stockpile(pid, Name::new(res))
                .floor()
                .max(0.0) as i32,
            _ => {
                let ordinary = self.controlled_resource_count(pid, res)
                    + self.resource_trade_balance(pid, res);
                let amani = self
                    .amani_city_state_for_effect(pid, "luxury_resources")
                    .filter(|(_, minor)| {
                        self.resource_visible_to(pid, res)
                            && self.connected_resource_count_unchecked(*minor, res) > 0
                    })
                    .map(|_| 1)
                    .unwrap_or(0);
                ordinary.max(amani).max(0)
            }
        }
    }

    // -------------------------------------------------------- unit helpers
}
