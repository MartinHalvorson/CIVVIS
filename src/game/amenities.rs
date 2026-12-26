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

use crate::small_list::SmallList;
use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock, Weak};

use super::key_mix::KeyMix;
use super::*;
use crate::shared_sort::SharedSort;

const BLDG_AMENITY_LOCAL: u8 = 1;
const BLDG_AMENITY_GOV: u8 = 2;
const BLDG_AMENITY_GEO: u8 = 4;
const BLDG_AMENITY_LUX: u8 = 8;

#[derive(Clone, Copy, Default)]
struct FeatureAmenityEntry {
    flags: u8,
    city_amenity: f64,
    ent_adj_amenity: f64,
}

#[derive(Clone, Copy, Default)]
struct ImpAmenityEntry {
    flags: u8,
    amenity: f64,
    adj_water_amenity: f64,
}

/// What an improvement houses more once its owner has a technology or a civic
/// (`MODIFIER_SINGLE_CITY_ADJUST_IMPROVEMENT_HOUSING`): the effect, what brings
/// it, and whether that is a technology.
pub(super) const LATER_HOUSING: [(&str, &str, bool); 6] = [
    ("housing_after_colonialism", "colonialism", false),
    (
        "housing_after_cultural_heritage",
        "cultural_heritage",
        false,
    ),
    ("housing_after_civil_service", "civil_service", false),
    ("housing_after_globalization", "globalization", false),
    ("housing_after_sanitation", "sanitation", true),
    ("housing_after_mass_production", "mass_production", true),
];

#[derive(Clone, Copy, Default)]
pub(super) struct ImpHousingEntry {
    pub(super) base: f64,
    /// In the order of [`LATER_HOUSING`].
    pub(super) later: [f64; LATER_HOUSING.len()],
    pub(super) has_later: bool,
}

#[derive(Clone, Copy)]
struct ImpMeta {
    amenity_idx: u16,
    housing_idx: u16,
}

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

#[derive(Clone, Copy, Default)]
pub(super) struct BuildingHousingEntry {
    pub(super) base: f64,
    pub(super) coastal: f64,
    pub(super) governor: f64,
    pub(super) district_family: Option<Name>,
}

pub(super) const BLDG_META_CITY_CENTER: u8 = 1 << 0;
pub(super) const BLDG_META_WALL: u8 = 1 << 1;
pub(super) const BLDG_META_ANY_HOUSING: u8 = 1 << 2;
pub(super) const BLDG_META_SHRINE_FAMILY: u8 = 1 << 3;
pub(super) const BLDG_META_TEMPLE_FAMILY: u8 = 1 << 4;
const BLDG_META_AFFECTS_LUX_ALLOC: u8 = 1 << 5;
const BLDG_META_IS_IZ: u8 = 1 << 6;
const BLDG_META_HAS_POWERED_REGIONAL: u8 = 1 << 7;

#[derive(Clone, Copy)]
struct BuildingMeta {
    amenity_flags: u8,
    meta_flags: u8,
    regional_range: i16,
    mexico_bonus_range: i16,
    regional_group_rank: u16,
    amenity_idx: u16,
    housing_idx: u16,
    regional_idx: u16,
}

struct BuildingRegionalEntry {
    district: Option<Name>,
    group: Box<str>,
    base_yields: Yields,
    powered_yields: Yields,
    base_amenity: f64,
    powered_amenity: f64,
}

#[derive(Clone, Copy, Default)]
struct ResourceEntry {
    class: u8,
    needs_unlock: bool,
    req_imp: Option<Name>,
    extra_start: u16,
    extra_len: u16,
}

#[derive(Clone, Copy)]
pub(super) struct DistrictEntry {
    pub(super) family: Name,
    pub(super) specialty: bool,
    pub(super) has_appeal_housing: bool,
    pub(super) base_amenity: f64,
    pub(super) geo_amenity: f64,
    pub(super) base_housing: f64,
}

#[derive(Clone, Copy, Default)]
struct WonderEntry {
    local_amenity: f64,
    housing: f64,
    has_special_amenity: bool,
    has_regional: bool,
    regional_range: i32,
    regional_yields: Yields,
    regional_amenity: f64,
    regional_faith: f64,
    regional_faith_range: i32,
}

const FEAT_AMENITY_LOCAL: u8 = 2;
const FEAT_AMENITY_ENT_ADJ: u8 = 4;

const IMP_AMENITY_NATIONAL_PARK: u8 = 1;
const IMP_AMENITY_MOUND: u8 = 2;
const IMP_AMENITY_LOCAL: u8 = 4;
const IMP_AMENITY_CITY_PARK_WATER: u8 = 8;
/// A Camp, a Pasture or a Plantation: an Amenity near the Temple of Artemis.
const IMP_AMENITY_NEAR_ARTEMIS: u8 = 16;

pub(crate) struct AmenityRuleTables {
    /// How far the Temple of Artemis reaches, in tiles.
    artemis_range: i32,
    /// Dense slot index (`u16::MAX` = no amenity/geothermal flags) keyed by feature `Name::id()`.
    feature_slot: Vec<u16>,
    feature_entries: Box<[FeatureAmenityEntry]>,
    /// Dense slot index (`u16::MAX` = unknown improvement) keyed by improvement `Name::id()`.
    imp_slot: Vec<u16>,
    imp_meta: Box<[ImpMeta]>,
    imp_amenity_entries: Box<[ImpAmenityEntry]>,
    imp_housing_entries: Box<[ImpHousingEntry]>,
    /// Dense slot index (`u16::MAX` = unknown building) keyed by building `Name::id()`.
    building_slot: Vec<u16>,
    building_meta: Box<[BuildingMeta]>,
    building_amenity_entries: Box<[BuildingAmenityEntry]>,
    building_housing_entries: Box<[BuildingHousingEntry]>,
    building_regional_entries: Box<[BuildingRegionalEntry]>,
    /// Dense slot index (`u16::MAX` = unknown resource) keyed by resource `Name::id()`.
    resource_slot: Vec<u16>,
    resource_entries: Box<[ResourceEntry]>,
    resource_extra_imps: Box<[Name]>,
    /// What every city has for nothing.
    free_amenities: f64,
    palace_amenity: f64,
    pub(super) palace_housing: f64,
    pub(super) encampment: Name,
    pub(super) holy_site: Name,
    /// Dense slot index (`u16::MAX` = unknown district) keyed by district `Name::id()`.
    district_slot: Vec<u16>,
    district_entries: Box<[DistrictEntry]>,
    /// Dense slot index (`u16::MAX` = unknown wonder) keyed by wonder `Name::id()`.
    wonder_slot: Vec<u16>,
    wonder_entries: Box<[WonderEntry]>,
    /// Bitset of military units (`1` = military) indexed by unit `Name::id()`.
    unit_military_bits: Vec<u64>,
    unit_military_len: usize,
    /// Dense non-zero policy amenity rows:
    /// `[city_amenities, stadium_amenity, large_city_amenity, amenity_at_1_district,
    ///   garrison_amenity, amenity_at_2_districts, amenity_at_3_districts, governor_amenity]`.
    policy_amenity_cards: Box<[(Name, [f64; 8])]>,
    policy_amenity_mask: u64,
    /// Dense non-zero policy housing rows:
    /// `[city_housing, housing_at_2_districts, housing_at_3_districts,
    ///   housing_at_1_district, governor_housing, housing_per_specialty_district]`.
    policy_housing_cards: Box<[(Name, [f64; 6])]>,
    policy_housing_mask: u64,
    /// Beliefs granting `amenity_two_specialty` or the league's
    /// `amenity_one_specialty` (Zen Meditation).
    belief_amenity_two_specialty_cards: Box<[Name]>,
    /// Whether any of them asks for one specialty district only.
    belief_amenity_one_specialty: bool,
}

impl AmenityRuleTables {
    #[cold]
    #[inline(never)]
    fn build(rules: &crate::rules::Rules) -> Self {
        let names = AmenityNames::get();
        let city_center_name = crate::name!("city_center");
        let mound = names.mound;
        let coastal_city_housing = crate::name!("coastal_city_housing");
        let governor_city_housing = crate::name!("governor_city_housing");
        let shrine = crate::name!("shrine");
        let temple = crate::name!("temple");
        let city_housing = crate::name!("city_housing");
        let housing_at_2_districts = crate::name!("housing_at_2_districts");
        let housing_at_3_districts = crate::name!("housing_at_3_districts");
        let housing_at_1_district = crate::name!("housing_at_1_district");
        let governor_housing = crate::name!("governor_housing");
        let housing_per_specialty = crate::name!("housing_per_specialty_district");

        let mut max_feat = names.geothermal_fissure.id() as usize;
        for (name, _) in &rules.features {
            max_feat = max_feat.max(name.id() as usize);
        }
        let mut feature_slot = vec![u16::MAX; max_feat + 1];
        let mut feature_entries: Vec<FeatureAmenityEntry> = Vec::new();
        for (name, spec) in &rules.features {
            if spec.effects.is_empty() {
                continue;
            }
            let ca = spec.effects.get("city_amenity").copied().unwrap_or(0.0);
            let ea = spec
                .effects
                .get("entertainment_complex_adjacent_amenity")
                .copied()
                .unwrap_or(0.0);
            let mut flags = 0u8;
            if ca != 0.0 {
                flags |= FEAT_AMENITY_LOCAL;
            }
            if ea != 0.0 {
                flags |= FEAT_AMENITY_ENT_ADJ;
            }
            if flags == 0 {
                continue;
            }
            let idx = name.id() as usize;
            let existing = feature_slot[idx];
            if existing != u16::MAX {
                let entry = &mut feature_entries[usize::from(existing)];
                entry.flags |= flags;
                entry.city_amenity = ca;
                entry.ent_adj_amenity = ea;
            } else {
                feature_slot[idx] = feature_entries.len() as u16;
                feature_entries.push(FeatureAmenityEntry {
                    flags,
                    city_amenity: ca,
                    ent_adj_amenity: ea,
                });
            }
        }

        let mut max_imp = names
            .national_park
            .id()
            .max(mound.id())
            .max(names.city_park.id()) as usize;
        for (name, _) in &rules.improvements {
            max_imp = max_imp.max(name.id() as usize);
        }
        let artemis_range = rules
            .wonders
            .get("temple_artemis")
            .and_then(|spec| spec.effects.get("improvement_amenity_range"))
            .map_or(0, |range| *range as i32);
        let mut imp_slot = vec![u16::MAX; max_imp + 1];
        let mut imp_meta: Vec<ImpMeta> = Vec::with_capacity(rules.improvements.len() + 2);
        let mut imp_amenity_entries: Vec<ImpAmenityEntry> = Vec::new();
        let mut imp_housing_entries: Vec<ImpHousingEntry> = Vec::new();
        for (name, spec) in &rules.improvements {
            let mut aflags = 0u8;
            if *name == names.national_park {
                aflags |= IMP_AMENITY_NATIONAL_PARK;
            }
            if *name == mound {
                aflags |= IMP_AMENITY_MOUND;
            }
            if artemis_range > 0
                && (*name == names.camp || *name == names.pasture || *name == names.plantation)
            {
                aflags |= IMP_AMENITY_NEAR_ARTEMIS;
            }
            let mut ia = 0.0;
            let mut wa = 0.0;
            let mut later = [0.0; LATER_HOUSING.len()];
            if !spec.effects.is_empty() {
                ia = spec.effects.get("amenity").copied().unwrap_or(0.0);
                wa = spec
                    .effects
                    .get("adjacent_water_amenity")
                    .copied()
                    .unwrap_or(0.0);
                if ia != 0.0 {
                    aflags |= IMP_AMENITY_LOCAL;
                }
                if *name == names.city_park && wa != 0.0 {
                    aflags |= IMP_AMENITY_CITY_PARK_WATER;
                }
                for (more, (effect, ..)) in later.iter_mut().zip(LATER_HOUSING) {
                    *more = spec.effects.get(effect).copied().unwrap_or(0.0);
                }
            }
            let amenity_idx = if aflags != 0 {
                let slot = imp_amenity_entries.len() as u16;
                imp_amenity_entries.push(ImpAmenityEntry {
                    flags: aflags,
                    amenity: ia,
                    adj_water_amenity: wa,
                });
                slot
            } else {
                u16::MAX
            };
            let has_later = later.iter().any(|&v| v != 0.0);
            let housing_idx = if spec.housing != 0.0 || has_later {
                let slot = imp_housing_entries.len() as u16;
                imp_housing_entries.push(ImpHousingEntry {
                    base: spec.housing,
                    later,
                    has_later,
                });
                slot
            } else {
                u16::MAX
            };
            imp_slot[name.id() as usize] = imp_meta.len() as u16;
            imp_meta.push(ImpMeta {
                amenity_idx,
                housing_idx,
            });
        }
        // Ensure sentinel flags for `national_park` and `mound` even if absent from a minimal ruleset.
        for (sentinel, flag) in [
            (names.national_park, IMP_AMENITY_NATIONAL_PARK),
            (mound, IMP_AMENITY_MOUND),
        ] {
            let sid = sentinel.id() as usize;
            if imp_slot[sid] == u16::MAX {
                let amenity_idx = imp_amenity_entries.len() as u16;
                imp_amenity_entries.push(ImpAmenityEntry {
                    flags: flag,
                    amenity: 0.0,
                    adj_water_amenity: 0.0,
                });
                imp_slot[sid] = imp_meta.len() as u16;
                imp_meta.push(ImpMeta {
                    amenity_idx,
                    housing_idx: u16::MAX,
                });
            }
        }

        let resolve_district_family = |mut d: Name| -> Name {
            for _ in 0..rules.districts.len() {
                let Some(parent) = rules.districts.get_interned(d).and_then(|s| s.replaces) else {
                    break;
                };
                d = parent;
            }
            d
        };

        let mut max_dist = 0usize;
        for (name, _) in &rules.districts {
            max_dist = max_dist.max(name.id() as usize);
        }
        let mut district_slot = vec![u16::MAX; max_dist + 1];
        let mut district_entries = Vec::with_capacity(rules.districts.len());
        for (&name, spec) in &rules.districts {
            let family = spec.replaces.unwrap_or(name);
            let geo_amenity = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects
                    .get("geothermal_amenity")
                    .copied()
                    .unwrap_or(0.0)
            };
            let has_appeal_housing =
                !spec.effects.is_empty() && spec.effects.contains_key("appeal_housing_max");
            district_slot[name.id() as usize] = district_entries.len() as u16;
            district_entries.push(DistrictEntry {
                family,
                specialty: spec.specialty,
                has_appeal_housing,
                base_amenity: spec.amenity,
                geo_amenity,
                base_housing: spec.housing,
            });
        }

        let mut max_bldg = 0usize;
        for (name, _) in &rules.buildings {
            max_bldg = max_bldg.max(name.id() as usize);
        }
        let mut building_slot = vec![u16::MAX; max_bldg + 1];
        let mut building_meta = Vec::with_capacity(rules.buildings.len());
        let mut building_amenity_entries = Vec::new();
        let mut building_housing_entries = Vec::new();
        let mut building_regional_entries: Vec<BuildingRegionalEntry> = Vec::new();
        let local_set = &rules.effect_index.local_amenity_buildings;
        let gov_plaza = crate::name!("government_plaza");
        for (&name, spec) in &rules.buildings {
            let mut amenity_flags = 0u8;
            let mut aentry = BuildingAmenityEntry::default();
            if local_set.contains_name(name) {
                amenity_flags |= BLDG_AMENITY_LOCAL;
                aentry.amenity = spec.amenity;
                if !spec.effects.is_empty() {
                    aentry.powered_amenity =
                        spec.effects.get_name(names.powered_amenity).unwrap_or(0.0);
                }
            }
            let mut h_coastal = 0.0;
            let mut h_governor = 0.0;
            if !spec.effects.is_empty() {
                if let Some(val) = spec.effects.get_name(names.governor_city_amenity) {
                    amenity_flags |= BLDG_AMENITY_GOV;
                    aentry.gov_amenity = val;
                }
                if let Some(val) = spec.effects.get_name(names.geothermal_fissure_amenity) {
                    amenity_flags |= BLDG_AMENITY_GEO;
                    aentry.geo_amenity = val;
                }
                if let Some(val) = spec.effects.get_name(names.city_luxury_amenity) {
                    amenity_flags |= BLDG_AMENITY_LUX;
                    aentry.lux_amenity = val;
                }
                h_coastal = spec.effects.get_name(coastal_city_housing).unwrap_or(0.0);
                h_governor = spec.effects.get_name(governor_city_housing).unwrap_or(0.0);
            }
            let (resolved_fam, is_city_center) = match spec.district {
                None => (None, true),
                Some(d) if d == city_center_name => (Some(city_center_name), true),
                Some(d) => {
                    let fam = resolve_district_family(d);
                    (Some(fam), fam == city_center_name)
                }
            };
            let amenity_idx = if amenity_flags != 0 {
                aentry.is_city_center = is_city_center;
                aentry.district_family = resolved_fam;
                let slot = building_amenity_entries.len() as u16;
                building_amenity_entries.push(aentry);
                slot
            } else {
                u16::MAX
            };

            let any_housing = spec.housing != 0.0 || h_coastal != 0.0 || h_governor != 0.0;
            let is_wall = spec.is_wall();
            let is_shrine_family = name == shrine || spec.replaces == Some(shrine);
            let is_temple_family = name == temple || spec.replaces == Some(temple);
            let mut meta_flags = 0u8;
            if is_city_center {
                meta_flags |= BLDG_META_CITY_CENTER;
            }
            if is_wall {
                meta_flags |= BLDG_META_WALL;
            }
            if any_housing {
                meta_flags |= BLDG_META_ANY_HOUSING;
            }
            if is_shrine_family {
                meta_flags |= BLDG_META_SHRINE_FAMILY;
            }
            if is_temple_family {
                meta_flags |= BLDG_META_TEMPLE_FAMILY;
            }
            let housing_idx = if any_housing || is_wall || is_shrine_family || is_temple_family {
                let slot = building_housing_entries.len() as u16;
                building_housing_entries.push(BuildingHousingEntry {
                    base: spec.housing,
                    coastal: h_coastal,
                    governor: h_governor,
                    district_family: if is_city_center { None } else { resolved_fam },
                });
                slot
            } else {
                u16::MAX
            };

            let mut mexico_bonus_range = 0i16;
            if let Some(d) = spec.district {
                let fam = rules
                    .districts
                    .get_interned(d)
                    .and_then(|s| s.replaces)
                    .unwrap_or(d);
                let is_iz = fam == names.industrial_zone;
                if is_iz {
                    meta_flags |= BLDG_META_IS_IZ;
                }
                // See `Game::regional_building_range`: only what already
                // reaches out is stretched.
                if spec.regional_range > 0
                    && (is_iz || fam == names.entertainment_complex || fam == names.water_park)
                {
                    mexico_bonus_range = 3;
                }
            }
            let regional_range =
                spec.regional_range
                    .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            let regional_idx = if spec.regional_range > 0 {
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
                if pow_y != base_y || pow_a != base_a {
                    meta_flags |= BLDG_META_HAS_POWERED_REGIONAL;
                }
                let slot = building_regional_entries.len() as u16;
                building_regional_entries.push(BuildingRegionalEntry {
                    district: spec.district,
                    group: regional_group(name, spec).into(),
                    base_yields: base_y,
                    powered_yields: pow_y,
                    base_amenity: base_a,
                    powered_amenity: pow_a,
                });
                slot
            } else {
                u16::MAX
            };

            let affects_lux_alloc = amenity_flags != 0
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
            if affects_lux_alloc {
                meta_flags |= BLDG_META_AFFECTS_LUX_ALLOC;
            }

            building_slot[name.id() as usize] = building_meta.len() as u16;
            building_meta.push(BuildingMeta {
                amenity_flags,
                meta_flags,
                regional_range,
                mexico_bonus_range,
                regional_group_rank: 0,
                amenity_idx,
                housing_idx,
                regional_idx,
            });
        }
        let mut distinct_groups: Vec<&str> = building_regional_entries
            .iter()
            .filter(|e| !e.group.is_empty())
            .map(|e| e.group.as_ref())
            .collect();
        distinct_groups.sort_unstable();
        distinct_groups.dedup();
        if distinct_groups.len() < u16::MAX as usize {
            for meta in &mut building_meta {
                if meta.regional_idx != u16::MAX {
                    let g = building_regional_entries[usize::from(meta.regional_idx)]
                        .group
                        .as_ref();
                    if !g.is_empty() {
                        if let Ok(rank) = distinct_groups.binary_search(&g) {
                            meta.regional_group_rank = (rank + 1) as u16;
                        }
                    }
                }
            }
        }

        let mut max_res = 0usize;
        for (name, _) in &rules.resources {
            max_res = max_res.max(name.id() as usize);
        }
        let mut resource_slot = vec![u16::MAX; max_res + 1];
        let mut resource_entries = Vec::with_capacity(rules.resources.len());
        let mut resource_extra_imps: Vec<Name> = Vec::new();
        for (&name, spec) in &rules.resources {
            let class = match spec.class.as_str() {
                "luxury" => 1,
                "bonus" => 2,
                _ => 0,
            };
            let req_imp = (!spec.improvement.is_empty()).then(|| Name::new(&spec.improvement));
            let needs_unlock = spec.tech.is_some() || spec.civic.is_some();
            let start = resource_extra_imps.len();
            for (&imp_name, imp_spec) in &rules.improvements {
                if imp_spec.resources.contains(&name) && req_imp != Some(imp_name) {
                    resource_extra_imps.push(imp_name);
                }
            }
            let len = resource_extra_imps.len() - start;
            resource_slot[name.id() as usize] = resource_entries.len() as u16;
            resource_entries.push(ResourceEntry {
                class,
                needs_unlock,
                req_imp,
                extra_start: start as u16,
                extra_len: len as u16,
            });
        }

        let palace_spec = rules.buildings.get_interned(names.palace);
        let palace_amenity = palace_spec.map_or(0.0, |spec| spec.amenity);
        let palace_housing = palace_spec.map_or(0.0, |spec| spec.housing);

        let mut max_wonder = 0usize;
        for &name in rules.wonders.keys() {
            max_wonder = max_wonder.max(name.id() as usize);
        }
        let mut wonder_slot = vec![u16::MAX; max_wonder + 1];
        let mut wonder_entries = Vec::with_capacity(rules.wonders.len());
        for (&name, spec) in &rules.wonders {
            let local_amenity = if spec.regional_range <= 0 {
                spec.amenity
            } else {
                0.0
            };
            let has_special_amenity = !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(names.adjacent_lake_amenity)
                    .unwrap_or(0.0)
                    != 0.0;
            let regional_faith = if spec.effects.is_empty() {
                0.0
            } else {
                spec.effects.get_name(names.regional_faith).unwrap_or(0.0)
            };
            let regional_faith_range = if regional_faith != 0.0 {
                spec.effects
                    .get_name(names.regional_faith_range)
                    .unwrap_or(0.0) as i32
            } else {
                0
            };
            let has_regional = spec.regional_range > 0 || regional_faith != 0.0;
            wonder_slot[name.id() as usize] = wonder_entries.len() as u16;
            wonder_entries.push(WonderEntry {
                local_amenity,
                housing: spec.housing,
                has_special_amenity,
                has_regional,
                regional_range: spec.regional_range,
                regional_yields: spec.yields,
                regional_amenity: spec.amenity,
                regional_faith,
                regional_faith_range,
            });
        }

        let max_unit = rules
            .units
            .keys()
            .map(|n| n.id() as usize)
            .max()
            .map_or(0, |m| m + 1);
        let mut unit_military_bits = vec![0u64; max_unit.div_ceil(64)];
        for (name, spec) in &rules.units {
            if spec.class == "military" {
                let id = name.id() as usize;
                unit_military_bits[id >> 6] |= 1u64 << (id & 63);
            }
        }

        let mut policy_amenity_cards = Vec::new();
        let mut policy_amenity_mask = 0u64;
        let mut policy_housing_cards = Vec::new();
        let mut policy_housing_mask = 0u64;
        for (&name, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let arow = [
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
            if arow.iter().any(|&v| v != 0.0) {
                policy_amenity_cards.push((name, arow));
                policy_amenity_mask |= 1u64 << (name.id() & 63);
            }
            let hrow = [
                spec.effects.get_name(city_housing).unwrap_or(0.0),
                spec.effects.get_name(housing_at_2_districts).unwrap_or(0.0),
                spec.effects.get_name(housing_at_3_districts).unwrap_or(0.0),
                spec.effects.get_name(housing_at_1_district).unwrap_or(0.0),
                spec.effects.get_name(governor_housing).unwrap_or(0.0),
                spec.effects.get_name(housing_per_specialty).unwrap_or(0.0),
            ];
            if hrow.iter().any(|&v| v != 0.0) {
                policy_housing_cards.push((name, hrow));
                policy_housing_mask |= 1u64 << (name.id() & 63);
            }
        }

        let mut belief_amenity_two_specialty_cards = Vec::new();
        let mut belief_amenity_one_specialty = false;
        for map in [
            &rules.beliefs.founder,
            &rules.beliefs.follower,
            &rules.beliefs.enhancer,
            &rules.beliefs.worship,
        ] {
            for (&bname, bspec) in map {
                let pays = |effect| bspec.effects.get_name(effect).unwrap_or(0.0) != 0.0;
                let from_one = pays(names.amenity_one_specialty);
                belief_amenity_one_specialty |= from_one;
                if (from_one || pays(names.amenity_two_specialty))
                    && !belief_amenity_two_specialty_cards.contains(&bname)
                {
                    belief_amenity_two_specialty_cards.push(bname);
                }
            }
        }

        Self {
            artemis_range,
            feature_slot,
            feature_entries: feature_entries.into_boxed_slice(),
            imp_slot,
            imp_meta: imp_meta.into_boxed_slice(),
            imp_amenity_entries: imp_amenity_entries.into_boxed_slice(),
            imp_housing_entries: imp_housing_entries.into_boxed_slice(),
            building_slot,
            building_meta: building_meta.into_boxed_slice(),
            building_amenity_entries: building_amenity_entries.into_boxed_slice(),
            building_housing_entries: building_housing_entries.into_boxed_slice(),
            building_regional_entries: building_regional_entries.into_boxed_slice(),
            resource_slot,
            resource_entries: resource_entries.into_boxed_slice(),
            resource_extra_imps: resource_extra_imps.into_boxed_slice(),
            free_amenities: rules.parameters.city_amenities_for_free,
            palace_amenity,
            palace_housing,
            encampment: names.encampment,
            holy_site: names.holy_site,
            district_slot,
            district_entries: district_entries.into_boxed_slice(),
            wonder_slot,
            wonder_entries: wonder_entries.into_boxed_slice(),
            unit_military_bits,
            unit_military_len: max_unit,
            policy_amenity_cards: policy_amenity_cards.into_boxed_slice(),
            policy_amenity_mask,
            policy_housing_cards: policy_housing_cards.into_boxed_slice(),
            policy_housing_mask,
            belief_amenity_one_specialty,
            belief_amenity_two_specialty_cards: belief_amenity_two_specialty_cards
                .into_boxed_slice(),
        }
    }

    #[inline]
    fn feature_entry(&self, name: Name) -> Option<FeatureAmenityEntry> {
        let &slot = self.feature_slot.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| self.feature_entries[usize::from(slot)])
    }

    #[inline]
    fn imp_amenity_entry(&self, name: Name) -> Option<ImpAmenityEntry> {
        let &slot = self.imp_slot.get(name.id() as usize)?;
        if slot == u16::MAX {
            return None;
        }
        let idx = self.imp_meta[usize::from(slot)].amenity_idx;
        (idx != u16::MAX).then(|| self.imp_amenity_entries[usize::from(idx)])
    }

    /// Returns `None` if `name` is unknown to the ruleset table, `Some(None)` if
    /// known to provide zero base and civic housing, or `Some(Some(entry))`.
    #[inline]
    pub(super) fn imp_housing(&self, name: Name) -> Option<Option<&ImpHousingEntry>> {
        let &slot = self.imp_slot.get(name.id() as usize)?;
        if slot == u16::MAX {
            return None;
        }
        let idx = self.imp_meta[usize::from(slot)].housing_idx;
        if idx == u16::MAX {
            Some(None)
        } else {
            Some(Some(&self.imp_housing_entries[usize::from(idx)]))
        }
    }

    #[inline]
    fn building_meta_opt(&self, name: Name) -> Option<&BuildingMeta> {
        let &slot = self.building_slot.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| &self.building_meta[usize::from(slot)])
    }

    #[inline]
    pub(super) fn building_housing_meta(&self, name: Name) -> (u8, Option<&BuildingHousingEntry>) {
        let Some(meta) = self.building_meta_opt(name) else {
            return (0, None);
        };
        let entry = (meta.housing_idx != u16::MAX)
            .then(|| &self.building_housing_entries[usize::from(meta.housing_idx)]);
        (meta.meta_flags, entry)
    }

    #[inline]
    fn building_affects_luxury_alloc(&self, name: Name) -> bool {
        self.building_meta_opt(name)
            .is_none_or(|m| (m.meta_flags & BLDG_META_AFFECTS_LUX_ALLOC) != 0)
    }

    #[inline]
    fn resource_entry(&self, name: Name) -> Option<ResourceEntry> {
        let &slot = self.resource_slot.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| self.resource_entries[usize::from(slot)])
    }

    #[inline]
    pub(super) fn district_entry(&self, name: Name) -> Option<DistrictEntry> {
        let &slot = self.district_slot.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| self.district_entries[usize::from(slot)])
    }

    #[inline]
    fn wonder_entry(&self, name: Name) -> Option<WonderEntry> {
        let &slot = self.wonder_slot.get(name.id() as usize)?;
        (slot != u16::MAX).then(|| self.wonder_entries[usize::from(slot)])
    }

    #[inline]
    pub(super) fn wonder_housing(&self, name: Name) -> f64 {
        self.wonder_entry(name).map_or(0.0, |w| w.housing)
    }

    #[inline]
    fn unit_is_military(&self, kind: Name) -> Option<bool> {
        let id = kind.id() as usize;
        if id < self.unit_military_len {
            Some((self.unit_military_bits[id >> 6] & (1u64 << (id & 63))) != 0)
        } else {
            None
        }
    }

    #[inline]
    fn sum_policy_amenities(&self, policies: &NameSet) -> [f64; 8] {
        let mut sums = [0.0f64; 8];
        if self.policy_amenity_cards.is_empty() {
            return sums;
        }
        let mask = self.policy_amenity_mask;
        let cards = self.policy_amenity_cards.as_ref();
        for &policy in policies {
            if (mask & (1u64 << (policy.id() & 63))) == 0 {
                continue;
            }
            for &(card, row) in cards {
                if card == policy {
                    for (acc, &val) in sums.iter_mut().zip(row.iter()) {
                        *acc += val;
                    }
                    break;
                }
            }
        }
        sums
    }

    #[inline]
    fn policy_has_garrison_amenity(&self, policy: Name) -> bool {
        if (self.policy_amenity_mask & (1u64 << (policy.id() & 63))) == 0 {
            return false;
        }
        self.policy_amenity_cards
            .iter()
            .any(|&(card, row)| card == policy && row[4] != 0.0)
    }

    #[inline]
    pub(super) fn sum_policy_housing(&self, policies: &NameSet) -> [f64; 6] {
        let mut sums = [0.0f64; 6];
        if self.policy_housing_cards.is_empty() {
            return sums;
        }
        let mask = self.policy_housing_mask;
        let cards = self.policy_housing_cards.as_ref();
        for &policy in policies {
            if (mask & (1u64 << (policy.id() & 63))) == 0 {
                continue;
            }
            for &(card, row) in cards {
                if card == policy {
                    for (acc, &val) in sums.iter_mut().zip(row.iter()) {
                        *acc += val;
                    }
                    break;
                }
            }
        }
        sums
    }

    #[inline]
    fn belief_has_amenity_two_specialty(&self, belief: Name) -> bool {
        match self.belief_amenity_two_specialty_cards.as_ref() {
            [b0] => belief == *b0,
            [] => false,
            slice => slice.contains(&belief),
        }
    }
}

#[inline]
pub(super) fn amenity_rule_tables(rules: &crate::rules::Rules) -> &AmenityRuleTables {
    rules
        .amenity_rule_tables
        .get_or_init(|| AmenityRuleTables::build(rules))
}

#[inline]
pub(super) fn with_amenity_rule_tables<R>(
    rules: &crate::rules::Rules,
    f: impl FnOnce(&AmenityRuleTables) -> R,
) -> R {
    f(amenity_rule_tables(rules))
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
    adjacent_lake_amenity: Name,
    natural_history: Name,
    amenity_two_specialty: Name,
    amenity_one_specialty: Name,
    national_park: Name,
    large_city_amenity: Name,
    amenity_at_1_district: Name,
    garrison_amenity: Name,
    amenity_at_2_districts: Name,
    amenity_at_3_districts: Name,
    governor_amenity: Name,
    regional_industry_all: Name,
    power_plant_production: Name,
    power_plants: [Name; 3],
    industrial_zone: Name,
    factory: Name,
    water_park: Name,
    regional_faith: Name,
    regional_faith_range: Name,
    cinnamon: Name,
    cloves: Name,
    perfume: Name,
    lake: Name,
    camp: Name,
    pasture: Name,
    plantation: Name,
    encampment: Name,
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
            adjacent_lake_amenity: Name::new("adjacent_lake_amenity"),
            natural_history: Name::new("natural_history"),
            amenity_two_specialty: Name::new("amenity_two_specialty"),
            amenity_one_specialty: Name::new("amenity_one_specialty"),
            national_park: Name::new("national_park"),
            large_city_amenity: Name::new("large_city_amenity"),
            amenity_at_1_district: Name::new("amenity_at_1_district"),
            garrison_amenity: Name::new("garrison_amenity"),
            amenity_at_2_districts: Name::new("amenity_at_2_districts"),
            amenity_at_3_districts: Name::new("amenity_at_3_districts"),
            governor_amenity: Name::new("governor_amenity"),
            regional_industry_all: Name::new("regional_industry_all"),
            power_plant_production: Name::new("power_plant_production"),
            power_plants: ["coal_power_plant", "oil_power_plant", "nuclear_power_plant"]
                .map(Name::new),
            industrial_zone: Name::new("industrial_zone"),
            factory: Name::new("factory"),
            water_park: Name::new("water_park"),
            regional_faith: Name::new("regional_faith"),
            regional_faith_range: Name::new("regional_faith_range"),
            cinnamon: crate::name!("cinnamon"),
            cloves: crate::name!("cloves"),
            perfume: crate::name!("perfume"),
            lake: Name::new("lake"),
            camp: Name::new("camp"),
            pasture: Name::new("pasture"),
            plantation: Name::new("plantation"),
            encampment: Name::new("encampment"),
        })
    }

    /// `Resources.Happiness` is 6 on these three rows and 4 on every other
    /// luxury.
    fn serves_six_cities(&self, luxury: Name) -> bool {
        luxury == self.cinnamon || luxury == self.cloves || luxury == self.perfume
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

fn hash_bytes_fast(bytes: &[u8]) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ (bytes.len() as u64);
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        h = (h ^ word).wrapping_mul(MUL);
    }
    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= u64::from(b) << (i * 8);
        }
        h = (h ^ tail).wrapping_mul(MUL);
    }
    h
}

struct LuxuryAllocBoardSet {
    ways: [Option<LuxuryAllocBoardSlot>; 4],
    clock: u32,
}

impl LuxuryAllocBoardSet {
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

#[inline]
fn luxury_alloc_set_index(key: &LuxuryAllocBoardKey) -> usize {
    (key.pid.wrapping_mul(0x9E37_79B9) ^ (key.other_sig as usize) ^ (key.owner_cities_sig as usize))
        & 31
}

thread_local! {
    static LUXURY_ALLOC_BOARD_CACHE: RefCell<Box<[LuxuryAllocBoardSet]>> =
        RefCell::new(
            (0..32)
                .map(|_| LuxuryAllocBoardSet::EMPTY)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        );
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
    /// By city, for the cities that pay any.
    war_weariness_losses: Vec<(u32, i64)>,
    has_governors: bool,
    regional_slots: Arc<Vec<RegionalSlot>>,
    /// Lazily memoized `city_is_powered` state per `regional_slots[i]` (`0`=unknown, `1`=false, `2`=true).
    regional_slot_powered: [Cell<u8>; 32],
    regional_amenity_wonders: Vec<(Pos, i32, f64)>,
    muscat: Cell<Option<bool>>,
    any_amenity_religion_belief: bool,
}

/// A city's place in the queue for luxuries: its id, its surplus so far and
/// the luxuries it has been given.
type LuxuryTurn = (u32, i64, i64);

/// Share out an empire's luxuries as Civ VI does. Each serves the `reach`
/// cities with the lowest surplus, and the next one sees what it gave.
///
/// The queue starts in the order of the empire's cities and is put in order of
/// surplus again for each luxury, so cities level with each other stay as the
/// last luxury left them. Those that serve six cities go before those that
/// serve four, and a bonus resource, which serves one, comes last. (Read off
/// 330 recorded games, 2026-12-25; see FIDELITY.md.)
fn deal_luxuries(ranked: &mut Vec<LuxuryTurn>, scratch: &mut Vec<LuxuryTurn>, reaches: &[usize]) {
    let n = ranked.len();
    if reaches.is_empty() || n == 0 {
        return;
    }
    ranked.sort_by_key_shared(|&(id, surplus, _)| (surplus, id));
    let wide = reaches.iter().filter(|reach| **reach > 4);
    let rest = reaches.iter().filter(|reach| (2..=4).contains(*reach));
    let single = reaches.iter().filter(|reach| **reach < 2);
    for &reach in wide.chain(rest).chain(single) {
        let take = reach.min(n);
        for (_, surplus, given) in ranked.iter_mut().take(take) {
            *surplus += 1;
            *given += 1;
        }
        if take == 0 || take == n || ranked[take - 1].1 <= ranked[take].1 {
            continue;
        }
        // The served and the rest are each still in order of surplus: merge
        // them in O(n), the served first where they are level.
        scratch.clear();
        scratch.reserve(n);
        let (mut i, mut j) = (0, take);
        while i < take && j < n {
            if ranked[i].1 <= ranked[j].1 {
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

/// Run [`deal_luxuries`] over `cities` and read the answer off the queue.
fn with_luxuries_dealt<R>(
    cities: impl Iterator<Item = (u32, i64)>,
    reaches: &[usize],
    read: impl FnOnce(&[LuxuryTurn]) -> R,
) -> R {
    thread_local! {
        static SPLIT_BUFS: RefCell<(Vec<LuxuryTurn>, Vec<LuxuryTurn>)> =
            const { RefCell::new((Vec::new(), Vec::new())) };
    }
    SPLIT_BUFS.with(|cell| {
        let (ranked, scratch) = &mut *cell.borrow_mut();
        ranked.clear();
        ranked.extend(cities.map(|(id, surplus)| (id, surplus, 0)));
        deal_luxuries(ranked, scratch, reaches);
        read(ranked)
    })
}

/// Every city's share of the luxuries.
fn split_luxuries(
    cities: impl Iterator<Item = (u32, i64)>,
    reaches: impl AsRef<[usize]>,
) -> BTreeMap<u32, i64> {
    with_luxuries_dealt(cities, reaches.as_ref(), |ranked| {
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
    with_luxuries_dealt(cities, reaches, |ranked| {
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
        let names = AmenityNames::get();
        let mut mexico_city_regional_range: Option<bool> = None;
        // A city with its own Factory takes the better of that one, with
        // Watt's 2, and the best other in reach, without them. Khmer's
        // cities in civvis-20261223T060358Z were paid 6 with no Power of
        // their own, max(3 + 2, 6), and 5 when no powered one was in reach.
        let watt = self.great_person_bonus(pid, "great_person:factory_production");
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
                let keepsakes = &source.keepsakes;
                let any_kept = !keepsakes.is_empty();
                for building in &source.buildings {
                    let meta_opt = tables.building_meta_opt(*building);
                    let range = if let Some(meta) = meta_opt {
                        i32::from(meta.regional_range)
                            + if mexico {
                                i32::from(meta.mexico_bonus_range)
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
                    let district = meta_opt
                        .filter(|m| m.regional_idx != u16::MAX)
                        .map(|m| {
                            tables.building_regional_entries[usize::from(m.regional_idx)].district
                        })
                        .unwrap_or_else(|| self.rules.buildings[building].district);
                    let origin = district
                        .and_then(|d| self.city_district_family_position(source, d))
                        .unwrap_or(source.pos);
                    // Tesla and Paxton: "this district's regional buildings".
                    let (reach, production, amenity) = match district.filter(|_| any_kept) {
                        Some(d) if self.district_is_family(d, names.industrial_zone) => {
                            (keepsakes.industry_reach, keepsakes.industry_production, 0)
                        }
                        Some(d) if self.district_is_family(d, names.entertainment_complex) => (
                            keepsakes.entertainment_reach,
                            0,
                            keepsakes.entertainment_amenities,
                        ),
                        _ => (0, 0, 0),
                    };
                    slots.push(RegionalSlot {
                        source: source.id,
                        building: *building,
                        origin,
                        range: range + i32::from(reach),
                        production: f64::from(production),
                        amenity: f64::from(amenity),
                        at_home: if watt != 0.0 && self.building_is_family(*building, names.factory)
                        {
                            watt - f64::from(keepsakes.missed.factory_production)
                        } else {
                            0.0
                        },
                    });
                }
            }
        });
        slots
    }

    /// What `city`'s own Power Plant makes beside its regional yield: a Coal
    /// Power Plant's adjacency and Magnus's 2.
    ///
    /// A city takes the better of its own plant, with those, and the best
    /// other in reach, never both. In 330 live games no city without Vertical
    /// Integration was paid for two, on some 6,000 turns with an Oil or
    /// Nuclear Power Plant in reach of a Coal one; all 449 with it were.
    /// Zaragoza's own Oil Power Plant paid 5 with Magnus's 2 beside a Nuclear
    /// one's 4, and Tervanna's Coal one, 0 and 2, gave way to an Oil one's 3.
    pub(in crate::game) fn own_power_plant_production(&self, city: &City) -> f64 {
        let names = AmenityNames::get();
        let Some(plant) = (city.buildings.iter())
            .copied()
            .find(|building| names.power_plants.contains(building))
        else {
            return 0.0;
        };
        if city.pillaged_buildings.contains(&plant)
            || !self.building_district_is_active(city, plant)
        {
            return 0.0;
        }
        let mut own = Yields::default();
        self.add_building_adjacency(city, &self.rules.buildings[&plant], &mut own);
        own.production + self.governor_effect(city.owner, city.id, names.power_plant_production)
    }

    /// The Production `slot` adds to `city`, of `made` at its source. `own`
    /// keeps [`Game::own_power_plant_production`] between slots.
    ///
    /// Tesla's 2 on a Coal Power Plant, which has no regional yield, goes the
    /// same way. In civvis-t12-20261222T123730Z-cont1, from the turn after he
    /// retired in Addis Ababa, that city's plant paid 4 (its 2 of adjacency
    /// and his 2), Axum's own went on paying 3, and the nine cities in reach
    /// without one were paid 2.
    fn regional_production_reaching(
        &self,
        city: &City,
        slot: &RegionalSlot,
        made: f64,
        integrated: bool,
        own: &mut Option<f64>,
    ) -> f64 {
        let made = made + slot.production;
        if slot.source == city.id {
            return made + slot.at_home;
        }
        if integrated || made <= 0.0 || !AmenityNames::get().power_plants.contains(&slot.building) {
            return made;
        }
        let own = *own.get_or_insert_with(|| self.own_power_plant_production(city));
        (made - own).max(0.0)
    }

    /// How far `spec` pays. Mexico City (`EXTRA_REGIONAL_RANGE` 3) stretches
    /// what already reaches out; it does not make a local building regional.
    /// Three live games held it with Workshops standing: 90 city-turns within
    /// 3 tiles of another city's Workshop and without their own, none paid.
    fn regional_building_range(
        &self,
        spec: &crate::rules::BuildingSpec,
        mexico_city_regional_range: bool,
    ) -> i32 {
        let names = AmenityNames::get();
        spec.regional_range
            + if mexico_city_regional_range
                && spec.regional_range > 0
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
        self.regional_building_effects_with_slots(city, &slots, None)
    }

    /// Workshop of the World (`TRAIT_POWERED_BUILDINGS_MORE_*`): England's
    /// powered buildings pay 4 more of every yield that Power adds to them.
    /// London's Factory read 3 without Power and 10 with it, 3 + 3 + 4.
    pub(crate) fn with_england_power(
        &self,
        owner: usize,
        unpowered: Yields,
        mut powered: Yields,
    ) -> Yields {
        if self.players[owner].civ == "England" {
            for (paid, before) in [
                (&mut powered.food, unpowered.food),
                (&mut powered.production, unpowered.production),
                (&mut powered.gold, unpowered.gold),
                (&mut powered.science, unpowered.science),
                (&mut powered.culture, unpowered.culture),
            ] {
                if *paid > before {
                    *paid += self.rules.abilities.trait_powered_buildings_more_production;
                }
            }
        }
        powered
    }

    fn regional_building_effects_with_slots(
        &self,
        city: &City,
        slots: &[RegionalSlot],
        slot_powered_cache: Option<&[Cell<u8>]>,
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
        let mut ranked_groups: [(u16, Yields, f64); 8] = [(0, Yields::default(), 0.0); 8];
        let mut ranked_len = 0usize;
        let mut integrate_industry: Option<bool> = None;
        let mut own_plant: Option<f64> = None;
        let mut use_fallback = false;
        for (slot_idx, slot) in slots.iter().enumerate() {
            if flat_cylinder_width.is_some() && (slot.origin.1 - city.pos.1).abs() > slot.range {
                continue;
            }
            let dist = match flat_cylinder_width {
                Some(w) => crate::hex::wdistance(slot.origin, city.pos, w),
                None => self.wdist_capped(slot.origin, city.pos, slot.range),
            };
            if dist > slot.range {
                continue;
            }
            let Some(meta) = tables.building_meta_opt(slot.building) else {
                use_fallback = true;
                break;
            };
            let rank = meta.regional_group_rank;
            if rank == 0 || meta.regional_idx == u16::MAX {
                use_fallback = true;
                break;
            }
            let reg = &tables.building_regional_entries[usize::from(meta.regional_idx)];
            let powered = if (meta.meta_flags & BLDG_META_HAS_POWERED_REGIONAL) != 0 {
                if let Some(cell) = slot_powered_cache.and_then(|c| c.get(slot_idx)) {
                    match cell.get() {
                        2 => true,
                        1 => false,
                        _ => {
                            let val = self.city_is_powered(&self.cities[&slot.source]);
                            cell.set(if val { 2 } else { 1 });
                            val
                        }
                    }
                } else {
                    self.city_is_powered(&self.cities[&slot.source])
                }
            } else {
                false
            };
            let is_iz = (meta.meta_flags & BLDG_META_IS_IZ) != 0;
            let mut source_yields = if powered {
                self.with_england_power(city.owner, reg.base_yields, reg.powered_yields)
            } else {
                reg.base_yields
            };
            let source_amenity = slot.amenity
                + if powered {
                    reg.powered_amenity
                } else {
                    reg.base_amenity
                };
            let integrate_this_group = is_iz
                && *integrate_industry.get_or_insert_with(|| {
                    self.governor_effect(city.owner, city.id, names.regional_industry_all) > 0.0
                });
            source_yields.production = self.regional_production_reaching(
                city,
                slot,
                source_yields.production,
                integrate_this_group,
                &mut own_plant,
            );
            let entry = if let Some(pos) = ranked_groups[..ranked_len]
                .iter()
                .position(|&(r, _, _)| r == rank)
            {
                &mut ranked_groups[pos]
            } else if ranked_len < ranked_groups.len() {
                let idx = ranked_len;
                ranked_groups[idx] = (rank, Yields::default(), 0.0);
                ranked_len += 1;
                &mut ranked_groups[idx]
            } else {
                use_fallback = true;
                break;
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
        if !use_fallback {
            let slice = &mut ranked_groups[..ranked_len];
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
                _ => slice.sort_by_key_shared(|&(r, _, _)| r),
            }
            let mut yields = Yields::default();
            let mut amenities = 0.0;
            for &(_, group_yields, group_amenities) in slice.iter() {
                yields.add(group_yields);
                amenities += group_amenities;
            }
            return (yields, amenities);
        }
        self.regional_building_effects_with_slots_fallback(city, slots, tables, flat_cylinder_width)
    }

    #[cold]
    #[inline(never)]
    fn regional_building_effects_with_slots_fallback(
        &self,
        city: &City,
        slots: &[RegionalSlot],
        tables: &AmenityRuleTables,
        flat_cylinder_width: Option<i32>,
    ) -> (Yields, f64) {
        let names = AmenityNames::get();
        // Stock rules have at most three regional building groups; accumulate
        // inline on the stack and spill to a `Vec` only if modded rules exceed 8.
        let mut stack_groups: [(&str, Yields, f64); 8] = [("", Yields::default(), 0.0); 8];
        let mut stack_len = 0usize;
        let mut spill_groups: Option<Vec<(&str, Yields, f64)>> = None;
        let mut integrate_industry: Option<bool> = None;
        let mut own_plant: Option<f64> = None;
        for slot in slots {
            let dist = match flat_cylinder_width {
                Some(w) => crate::hex::wdistance(slot.origin, city.pos, w),
                None => self.wdist_capped(slot.origin, city.pos, slot.range),
            };
            if dist > slot.range {
                continue;
            }
            let (group, is_iz, mut source_yields, source_amenity) = if let Some(meta) = tables
                .building_meta_opt(slot.building)
                .filter(|m| m.regional_idx != u16::MAX)
            {
                let reg = &tables.building_regional_entries[usize::from(meta.regional_idx)];
                let powered = (meta.meta_flags & BLDG_META_HAS_POWERED_REGIONAL) != 0
                    && self.city_is_powered(&self.cities[&slot.source]);
                (
                    reg.group.as_ref(),
                    (meta.meta_flags & BLDG_META_IS_IZ) != 0,
                    if powered {
                        self.with_england_power(city.owner, reg.base_yields, reg.powered_yields)
                    } else {
                        reg.base_yields
                    },
                    if powered {
                        reg.powered_amenity
                    } else {
                        reg.base_amenity
                    },
                )
            } else {
                let source = &self.cities[&slot.source];
                let spec = &self.rules.buildings[slot.building];
                let mut sy = spec.yields;
                let mut sa = spec.amenity;
                if self.city_is_powered(source) {
                    Self::add_powered_building_yields(spec, &mut sy);
                    sy = self.with_england_power(city.owner, spec.yields, sy);
                    if !spec.effects.is_empty() {
                        sa += spec.effects.get_name(names.powered_amenity).unwrap_or(0.0);
                    }
                }
                let iz = spec.district.is_some_and(|district| {
                    self.district_is_family(district, names.industrial_zone)
                });
                (regional_group(slot.building, spec), iz, sy, sa)
            };
            let source_amenity = source_amenity + slot.amenity;
            let integrate_this_group = is_iz
                && *integrate_industry.get_or_insert_with(|| {
                    self.governor_effect(city.owner, city.id, names.regional_industry_all) > 0.0
                });
            source_yields.production = self.regional_production_reaching(
                city,
                slot,
                source_yields.production,
                integrate_this_group,
                &mut own_plant,
            );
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
        let tables = amenity_rule_tables(&self.rules);
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        self.cities.with_ids_for_owner(city.owner, |cids| {
            for &scid in cids {
                let source = &self.cities[&scid];
                if source.wonders.is_empty() {
                    continue;
                }
                for (&wonder, &position) in source.working_wonders() {
                    let Some(entry) = tables.wonder_entry(wonder) else {
                        let spec = &self.rules.wonders[wonder];
                        if spec.regional_range > 0
                            && self.wdist(position, city.pos) <= spec.regional_range
                        {
                            yields.add(spec.yields);
                            amenities += spec.amenity;
                        }
                        if !spec.effects.is_empty() {
                            let names = AmenityNames::get();
                            let faith = spec.effects.get_name(names.regional_faith).unwrap_or(0.0);
                            if faith != 0.0 {
                                let range =
                                    spec.effects
                                        .get_name(names.regional_faith_range)
                                        .unwrap_or(0.0) as i32;
                                if self.wdist(position, city.pos) <= range {
                                    yields.faith += faith;
                                }
                            }
                        }
                        continue;
                    };
                    if !entry.has_regional {
                        continue;
                    }
                    let dist_within = |range: i32| -> bool {
                        if let Some(w) = flat_cylinder_width {
                            (position.1 - city.pos.1).abs() <= range
                                && crate::hex::wdistance(position, city.pos, w) <= range
                        } else {
                            self.wdist(position, city.pos) <= range
                        }
                    };
                    if entry.regional_range > 0 && dist_within(entry.regional_range) {
                        yields.add(entry.regional_yields);
                        amenities += entry.regional_amenity;
                    }
                    if entry.regional_faith != 0.0 && dist_within(entry.regional_faith_range) {
                        yields.faith += entry.regional_faith;
                    }
                }
            }
        });
        (yields, amenities)
    }

    pub fn empire_luxuries(&self, pid: usize) -> usize {
        self.with_amenity_kinds(pid, |kinds| {
            kinds.iter().filter(|kind| !self.is_bonus(**kind)).count()
        })
    }

    /// Distinct luxury resources that actually supply the empire. A resource
    /// must be improved (or lie under a City Center); merely owning an
    /// unimproved copy does not unlock its Amenities or Aztec combat bonus.
    /// Zanzibar's two synthetic luxuries participate in those same systems.
    /// Asked once per luxury allocation, which is itself asked once per city,
    /// so a six-city empire re-derived its own luxuries dozens of times a turn.
    pub(super) fn empire_luxury_names(&self, pid: usize) -> BTreeSet<Name> {
        let mut names = self.amenity_kinds(pid);
        names.retain(|kind| !self.is_bonus(*kind));
        names
    }

    /// [`Self::empire_luxury_names`], and for the Suzerain of Buenos Aires the
    /// bonus resources, which give an Amenity without being Luxuries.
    pub(super) fn amenity_kinds(&self, pid: usize) -> BTreeSet<Name> {
        self.with_amenity_kinds(pid, |set| set.clone())
    }

    pub(super) fn is_bonus(&self, resource: Name) -> bool {
        let spec = self.rules.resources.get_interned(resource);
        spec.is_some_and(|spec| spec.class == "bonus")
    }

    /// How many cities one kind gives an Amenity. Cinnamon, Cloves and Perfume
    /// serve six and other Luxuries four, or six for Montezuma. A bonus
    /// resource of Buenos Aires' Suzerain serves one (`Amount` 1): on 197 turns
    /// of four live games the cities had one Amenity more for each kind, dealt
    /// after the Luxuries.
    fn cities_served(&self, names: &AmenityNames, kind: Name, tlatoani: bool) -> usize {
        if self.is_bonus(kind) {
            1
        } else if names.serves_six_cities(kind) || tlatoani {
            6
        } else {
            4
        }
    }

    /// What each of `cities` cities gets when every kind reaches them all.
    fn amenities_for_every_city(&self, pid: usize, cities: usize) -> Option<i64> {
        self.with_amenity_kinds(pid, |kinds| {
            (cities <= 1 || cities <= 4 && !kinds.iter().any(|kind| self.is_bonus(*kind)))
                .then_some(kinds.len() as i64)
        })
    }

    fn with_amenity_kinds<R>(&self, pid: usize, f: impl FnOnce(&BTreeSet<Name>) -> R) -> R {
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
        let mut on_board = self.empire_luxury_names_on_board(pid);
        // Outside the kept answer, whose key is the tiles and the deals.
        for (luxury, copies) in self.merchant_luxuries(pid) {
            if !on_board.contains(&luxury)
                && copies + self.resource_trade_balance(pid, luxury.as_str()) > 0
            {
                Arc::make_mut(&mut on_board).insert(luxury);
            }
        }
        // What a live board is told of its own Luxuries (deals, mostly).
        for &(_, luxury) in self
            .observed_luxury_adjustments
            .keys()
            .filter(|(seat, _)| *seat == pid)
        {
            let held = self.resource_access_count(pid, luxury.as_str()) > 0;
            if held && !on_board.contains(&luxury) {
                Arc::make_mut(&mut on_board).insert(luxury);
            } else if !held && on_board.contains(&luxury) {
                Arc::make_mut(&mut on_board).remove(&luxury);
            }
        }
        match &self.client_luxuries {
            Some((seat, names)) if *seat == pid && !names.is_subset(&on_board) => {
                Arc::new(on_board.union(names).copied().collect())
            }
            _ => on_board,
        }
    }

    /// The same names from the tiles, clients and deals this board carries.
    pub(super) fn empire_luxury_names_on_board(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        // Which city-states this player is suzerain of, and whether an Amani
        // is sharing their luxuries, are the same for every luxury in the
        // ruleset; deciding them per resource meant re-deriving every
        // city-state's patron twenty-odd times over.
        let can_cs = self.player_can_have_cs_bonus(pid);
        let owner_player = &self.players[pid];
        let mut clients = SmallList::<usize, 16>::new(0);
        if can_cs && (!owner_player.envoys.is_empty() || !owner_player.governor_roster.is_empty()) {
            for player in self.players.iter() {
                if player.is_city_state() && self.suzerain_of(player.id) == Some(pid) {
                    clients.push(player.id);
                }
            }
        }
        let clients: &[usize] = &clients;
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
            let dense_cyl = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && self.map.topology == crate::world::Topology::Cylinder;
            let map_width = self.map.width;
            let map_height = self.map.height;
            let slot_slice = self.map.tiles.slot_slice();
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut hash_owner = |owner: usize| {
                self.cities.with_ids_for_owner(owner, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        h = (h ^ u64::from(cid)).wrapping_mul(MUL);
                        if dense_cyl {
                            for &pos in &city.owned_tiles {
                                let tile = if pos.1 >= 0 && pos.1 < map_height {
                                    let mut col = pos.0 + (pos.1 >> 1);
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
                                } else {
                                    &self.map.tiles[&pos]
                                };
                                let Some(resource) = tile.resource else {
                                    continue;
                                };
                                let w0 = u64::from(resource.id())
                                    | (u64::from(tile.improvement.map_or(u32::MAX, |i| i.id()))
                                        << 32);
                                let w1 = u64::from(tile.district.map_or(u32::MAX, |d| d.id()))
                                    | (u64::from(tile.pillaged) << 32)
                                    | (u64::from(pos == city.pos) << 33);
                                h = (h ^ w0).wrapping_mul(MUL);
                                h = (h ^ w1).wrapping_mul(MUL);
                            }
                        } else {
                            for &pos in &city.owned_tiles {
                                let tile = match self.map.tiles.index_of(pos) {
                                    Some(index) => &tiles[index],
                                    None => &self.map.tiles[&pos],
                                };
                                let Some(resource) = tile.resource else {
                                    continue;
                                };
                                let w0 = u64::from(resource.id())
                                    | (u64::from(tile.improvement.map_or(u32::MAX, |i| i.id()))
                                        << 32);
                                let w1 = u64::from(tile.district.map_or(u32::MAX, |d| d.id()))
                                    | (u64::from(tile.pillaged) << 32)
                                    | (u64::from(pos == city.pos) << 33);
                                h = (h ^ w0).wrapping_mul(MUL);
                                h = (h ^ w1).wrapping_mul(MUL);
                            }
                        }
                    }
                });
            };
            hash_owner(pid);
            for &minor in clients {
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
                for &minor in clients {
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
                                let rh = hash_bytes_fast(res.as_bytes());
                                sig = (sig ^ rh ^ (amt as u64)).wrapping_mul(MUL);
                            }
                            sig = (sig ^ 0xA5A5_5A5A).wrapping_mul(MUL);
                            for (res, &amt) in &deal.request.resources {
                                let rh = hash_bytes_fast(res.as_bytes());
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
                    // `s.rules_weak` pins the `ArcInner<Rules>` address, so matching
                    // live `key.rules_ptr` guarantees `strong_count >= 1` with no atomic load.
                    s.key.rules_ptr == key.rules_ptr
                        && s.key.tech_bits == key.tech_bits
                        && s.key.civic_bits == key.civic_bits
                        && s.key.owned_sig == key.owned_sig
                        && s.key.trade_deals_sig == key.trade_deals_sig
                        && s.key.flags == key.flags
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
                    clients,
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
            clients,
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
                let extra_imps = tables.resource_extra_imps.as_ref();
                let map_tiles = self.map.tiles.values().as_slice();
                let mut collect_owner = |owner: usize, bonuses: bool| {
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
                                let Some(rentry) = tables.resource_entry(resource) else {
                                    continue;
                                };
                                if rentry.class != 1 && !(bonuses && rentry.class == 2) {
                                    continue;
                                }
                                let rid = resource.id() as usize;
                                if rid < 512 {
                                    if (seen_bits[rid >> 6] & (1u64 << (rid & 63))) != 0 {
                                        continue;
                                    }
                                } else if found.contains(&resource) {
                                    continue;
                                }
                                let connects = position == city.pos
                                    || tile.improvement.is_some_and(|improvement| {
                                        rentry.req_imp == Some(improvement)
                                            || improvement == industry
                                            || improvement == corporation
                                            || (rentry.extra_len > 0
                                                && extra_imps[rentry.extra_start as usize
                                                    ..(rentry.extra_start + rentry.extra_len)
                                                        as usize]
                                                    .contains(&improvement))
                                    });
                                if !connects {
                                    continue;
                                }
                                let unlocked = if !rentry.needs_unlock {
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
                // Buenos Aires counts the bonus resources its Suzerain owns.
                collect_owner(pid, bonuses);
                for &minor in clients {
                    collect_owner(minor, false);
                }
                if let Some(minor) = amani_minor {
                    if !clients.contains(&minor) {
                        collect_owner(minor, false);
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
            // Single pass over active deals involving `pid` to accumulate net
            // traded copies per interned resource Name — avoiding repeated
            // O(deals) `BTreeMap<String, i32>` scans + `memcmp` per candidate.
            let mut trade_net: crate::fast_map::FastMap<Name, i32> =
                crate::fast_map::FastMap::default();
            for deal in &self.active_trade_deals {
                if deal.ends <= self.turn {
                    continue;
                }
                let sign = if deal.from == pid {
                    -1
                } else if deal.to == pid {
                    1
                } else {
                    continue;
                };
                for (key, &amt) in &deal.offer.resources {
                    if let Some((&name, _)) = self.rules.resources.get_key_value(key) {
                        *trade_net.entry(name).or_insert(0) += sign * amt;
                    }
                }
                for (key, &amt) in &deal.request.resources {
                    if let Some((&name, _)) = self.rules.resources.get_key_value(key) {
                        *trade_net.entry(name).or_insert(0) -= sign * amt;
                    }
                }
            }
            let mut found = BTreeSet::new();
            let mut seen_bits = [0u64; 8];
            let mut eval_cand = |name: Name| {
                let rid = name.id() as usize;
                if rid < 512 {
                    let word = &mut seen_bits[rid >> 6];
                    let bit = 1u64 << (rid & 63);
                    if (*word & bit) != 0 {
                        return;
                    }
                    *word |= bit;
                } else if found.contains(&name) {
                    return;
                }
                let Some(spec) = self.rules.resources.get_interned(name) else {
                    return;
                };
                let bonus = spec.class == "bonus";
                if spec.class != "luxury" && !(bonuses && bonus) {
                    return;
                }
                let visible =
                    self.unlocked_with_bits(pid, tech_civic_bits, &spec.tech, &spec.civic);
                let ordinary = if visible {
                    held.own.get(&name).copied().unwrap_or(0)
                        + held
                            .clients
                            .iter()
                            .filter(|_| !bonus)
                            .map(|c| c.get(&name).copied().unwrap_or(0))
                            .sum::<i32>()
                } else {
                    0
                } + trade_net.get(&name).copied().unwrap_or(0);
                let shared = held
                    .amani
                    .as_ref()
                    .filter(|c| !bonus && visible && c.get(&name).copied().unwrap_or(0) > 0)
                    .map(|_| 1)
                    .unwrap_or(0);
                if ordinary.max(shared) > 0 {
                    found.insert(name);
                }
            };
            for &name in held.own.keys() {
                eval_cand(name);
            }
            for census in &held.clients {
                for &name in census.keys() {
                    eval_cand(name);
                }
            }
            if let Some(census) = &held.amani {
                for &name in census.keys() {
                    eval_cand(name);
                }
            }
            for &name in trade_net.keys() {
                eval_cand(name);
            }
            found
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
        let tables = self
            .rules
            .amenity_rule_tables
            .get_or_init(|| AmenityRuleTables::build(&self.rules));
        let pols = if tracing_policies || player.policies.is_empty() || player.anarchy_turns > 0 {
            [0.0f64; 8]
        } else if player.attached_modifiers.is_empty() {
            tables.sum_policy_amenities(&player.policies)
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
                for (wonder, &position) in source.working_wonders() {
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
        let any_amenity_religion_belief = !tables.belief_amenity_two_specialty_cards.is_empty()
            && self.players.iter().any(|p| {
                p.religion.is_some()
                    && p.religion_beliefs
                        .iter()
                        .any(|&b| tables.belief_has_amenity_two_specialty(b))
            });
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
            war_weariness_losses: self.war_weariness_losses(pid, cities.iter().copied()),
            has_governors: !player.governors.is_empty(),
            regional_slots: self.regional_slots(pid),
            regional_slot_powered: [const { Cell::new(0) }; 32],
            regional_amenity_wonders,
            muscat: Cell::new(None),
            any_amenity_religion_belief,
        }
    }

    pub(super) fn city_local_amenities_uncached(&self, city: &City) -> i64 {
        let mut ignored_park_flag = false;
        self.city_local_amenities_inner(city, None, None, &mut ignored_park_flag)
    }

    /// Pamukkale's second Amenity: `PAMUKKALE_AMENITY_ENTERTAINMENT_COMPLEX`
    /// asks for a working Entertainment Complex beside the plot of its
    /// subject, and its subject is the city. So it is the City Center that
    /// has to stand beside one, whoever's it is, and not the wonder.
    #[cold]
    #[inline(never)]
    fn center_is_beside_an_entertainment_complex(&self, center: Pos) -> bool {
        self.nbrs(center).into_iter().any(|beside| {
            self.map.get(beside).is_some_and(|tile| {
                !tile.pillaged
                    && tile.district.is_some_and(|district| {
                        self.district_is_family(district, crate::name!("entertainment_complex"))
                    })
            })
        })
    }

    fn natural_wonder_amenities(&self, center: Pos, entry: FeatureAmenityEntry) -> f64 {
        let mut supply = 0.0;
        if entry.flags & FEAT_AMENITY_LOCAL != 0 {
            supply += entry.city_amenity;
        }
        if entry.flags & FEAT_AMENITY_ENT_ADJ != 0
            && self.center_is_beside_an_entertainment_complex(center)
        {
            supply += entry.ent_adj_amenity;
        }
        supply
    }

    /// An Amenity for each of the city's own Camps, Pastures and Plantations
    /// within reach of the Temple of Artemis, whoever built it. The rows sit
    /// on the improvement and name `SINGLE_CITY`: the city that owns it.
    fn amenities_near_artemis(&self, city: &City, tables: &AmenityRuleTables) -> f64 {
        let Some(temple) = self.cities.temple_of_artemis() else {
            return 0.0;
        };
        city.owned_tiles
            .iter()
            .filter(|&&at| {
                self.wdist(at, temple) <= tables.artemis_range
                    && self.map.get(at).is_some_and(|tile| {
                        !tile.pillaged
                            && tile
                                .improvement
                                .and_then(|improvement| tables.imp_amenity_entry(improvement))
                                .is_some_and(|entry| entry.flags & IMP_AMENITY_NEAR_ARTEMIS != 0)
                    })
            })
            .count() as f64
    }

    #[cold]
    #[inline(never)]
    fn tile_is_adjacent_to_water(&self, index: usize) -> bool {
        let tiles = self.map.tiles.values().as_slice();
        let fallback_nbrs;
        let nbrs = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        nbrs.iter()
            .any(|&nb| self.rules.is_water(&tiles[nb as usize]))
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn accumulate_tile_local_amenities(
        &self,
        index: usize,
        tile: &Tile,
        tables: &AmenityRuleTables,
        wonder: &mut Option<FeatureAmenityEntry>,
        improvement_supply: &mut f64,
        mound_count: &mut usize,
        near_artemis: &mut bool,
        saw_national_park: &mut bool,
    ) {
        if tile.feature.is_none() && tile.improvement.is_none() {
            return;
        }
        if let Some(feature) = tile.feature {
            // Pamukkale covers two tiles and pays the city that has it once.
            if let Some(fe) = tables.feature_entry(feature) {
                *wonder = Some(fe);
            }
        }
        if let Some(improvement) = tile.improvement {
            if let Some(ie) = tables.imp_amenity_entry(improvement) {
                let imf = ie.flags;
                if imf & IMP_AMENITY_NATIONAL_PARK != 0 {
                    *saw_national_park = true;
                }
                if !tile.pillaged {
                    *near_artemis |= imf & IMP_AMENITY_NEAR_ARTEMIS != 0;
                    if imf & IMP_AMENITY_MOUND != 0 {
                        *mound_count += 1;
                    }
                    if imf & IMP_AMENITY_LOCAL != 0 {
                        *improvement_supply += ie.amenity;
                    }
                    if imf & IMP_AMENITY_CITY_PARK_WATER != 0
                        && (tile.has_river() || self.tile_is_adjacent_to_water(index))
                    {
                        *improvement_supply += ie.adj_water_amenity;
                    }
                }
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn scan_owned_tiles_local_amenities_slow(
        &self,
        city: &City,
        tables: &AmenityRuleTables,
        saw_national_park: &mut bool,
    ) -> (Option<FeatureAmenityEntry>, f64, usize, bool) {
        let tiles = self.map.tiles.values().as_slice();
        let mut wonder = None;
        let mut improvement_supply = 0.0_f64;
        let mut mound_count = 0_usize;
        let mut near_artemis = false;
        for &position in &city.owned_tiles {
            let Some(index) = self.map.tiles.index_of(position) else {
                continue;
            };
            self.accumulate_tile_local_amenities(
                index,
                &tiles[index],
                tables,
                &mut wonder,
                &mut improvement_supply,
                &mut mound_count,
                &mut near_artemis,
                saw_national_park,
            );
        }
        (wonder, improvement_supply, mound_count, near_artemis)
    }

    #[cold]
    #[inline(never)]
    fn add_per_luxury_building_amenities(
        &self,
        city: &City,
        tables: &AmenityRuleTables,
        per_luxury: f64,
    ) -> f64 {
        let mut seen_bits = [0u64; 8];
        let mut distinct_lux = 0usize;
        let mut overflow: Option<BTreeSet<Name>> = None;
        for &position in &city.owned_tiles {
            let tile = &self.map.tiles[&position];
            let Some(resource) = tile.resource else {
                continue;
            };
            let rid = resource.id() as usize;
            let is_lux = tables.resource_entry(resource).map_or_else(
                || {
                    self.rules
                        .resources
                        .get_interned(resource)
                        .is_some_and(|spec| spec.class == "luxury")
                },
                |e| e.class == 1,
            );
            if !is_lux || !self.tile_connects_resource(tile, resource, position == city.pos) {
                continue;
            }
            if rid < 512 {
                let word = &mut seen_bits[rid >> 6];
                let bit = 1u64 << (rid & 63);
                if (*word & bit) == 0 {
                    *word |= bit;
                    distinct_lux += 1;
                }
            } else if overflow.get_or_insert_with(BTreeSet::new).insert(resource) {
                distinct_lux += 1;
            }
        }
        per_luxury * distinct_lux as f64
    }

    #[cold]
    #[inline(never)]
    fn add_wonder_special_amenities(
        &self,
        city: &City,
        tables: &AmenityRuleTables,
        names: &AmenityNames,
    ) -> f64 {
        let tiles = self.map.tiles.values().as_slice();
        let cached_adj = self.map.cached_neighbor_indices();
        let mut extra = 0.0_f64;
        for (wonder, position) in city.working_wonders() {
            if !tables
                .wonder_entry(*wonder)
                .is_none_or(|w| w.has_special_amenity)
            {
                continue;
            }
            let spec = &self.rules.wonders[wonder];
            if spec.effects.is_empty() {
                continue;
            }
            let lake_amenity = spec
                .effects
                .get_name(names.adjacent_lake_amenity)
                .unwrap_or(0.0);
            if lake_amenity != 0.0 {
                let lakes = if let Some(widx) = self.map.tiles.index_of(*position) {
                    let fallback_nbrs;
                    let nbrs = match cached_adj {
                        Some(adj) => adj[widx].as_slice(),
                        None => {
                            fallback_nbrs = self.map.neighbor_indices(widx);
                            fallback_nbrs.as_slice()
                        }
                    };
                    let around = nbrs
                        .iter()
                        .filter(|&&nb| tiles[nb as usize].terrain == names.lake)
                        .count();
                    // Huey Teocalli's own Lake counts with those around it.
                    // In five live games its city had exactly one Amenity
                    // more than the Lakes beside it, on 135 of 135
                    // city-turns (2026-12-24).
                    around + usize::from(tiles[widx].terrain == names.lake)
                } else {
                    self.nbrs(*position)
                        .iter()
                        .filter(|candidate| self.map.tiles[candidate].terrain == names.lake)
                        .count()
                };
                extra += lake_amenity * lakes as f64;
            }
        }
        extra
    }

    #[cold]
    #[inline(never)]
    fn add_mound_amenities(&self, pid: usize, mound_count: usize, names: &AmenityNames) -> f64 {
        let mound = &self.rules.improvements[names.mound];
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
        (mound_count as f64).min(mound_limit)
            * mound.effects.get("city_amenity").copied().unwrap_or(0.0)
    }

    #[cold]
    #[inline(never)]
    fn add_national_park_amenities(
        &self,
        pid: usize,
        city: &City,
        parks: &[(u32, [Pos; 4])],
        names: &AmenityNames,
    ) -> f64 {
        let effects = &self.rules.improvements[names.national_park].effects;
        let host_amenity = effects.get("host_city_amenity").copied().unwrap_or(0.0);
        let nearby_count = effects
            .get("nearby_city_count")
            .copied()
            .unwrap_or(0.0)
            .max(0.0) as usize;
        let nearby_amenity = effects.get("nearby_city_amenity").copied().unwrap_or(0.0);
        let mut extra = 0.0;
        for &(source_city, positions) in parks {
            if source_city == city.id {
                extra += host_amenity;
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
                extra += nearby_amenity;
            }
        }
        extra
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
        supply += tables.free_amenities;
        supply += if self.palace_works(city) {
            tables.palace_amenity
        } else {
            0.0
        };
        supply += f64::from(city.keepsakes.amenities);
        supply += self.leader_amenities(city);
        // `Projects.AmenitiesWhileActive`: Brazil's Carnival.
        supply += self.city_active_project_effect(city, "amenity_while_active");
        let has_governor_roster = !self.players[pid].governor_roster.is_empty();
        let tiles = self.map.tiles.values().as_slice();
        let dense_cyl = self.map.sphere().is_none()
            && self.map.tiles.is_complete_dense()
            && self.map.topology == crate::world::Topology::Cylinder;
        let map_width = self.map.width;
        let map_height = self.map.height;
        let slot_slice = self.map.tiles.slot_slice();
        let encampment = names.encampment;
        // REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS counts functioning
        // districts for Classical Republic, Liberalism, Zen Meditation and
        // New Deal. A pillaged one still occupies its population slot.
        let mut specialty_districts = 0;
        let mut active_fams = [encampment; 16];
        let mut active_fams_len = 0usize;
        let mut active_fams_mask = 0u64;
        let mut active_fams_overflow = false;
        if !city.districts.0.is_empty() {
            for &(district, ref positions) in &city.districts.0 {
                let drow = tables.district_entry(district);
                let family = drow
                    .map(|d| d.family)
                    .unwrap_or_else(|| self.district_family(district));
                if city.encampment_pillaged && family == encampment {
                    continue;
                }
                let is_specialty = drow
                    .map(|d| d.specialty)
                    .unwrap_or_else(|| self.rules.districts[district].specialty);
                let (base_am, geo_am) =
                    drow.map_or((0.0, 0.0), |d| (d.base_amenity, d.geo_amenity));
                let is_holy_site = family == names.holy_site;
                let is_canal_or_dam =
                    has_governor_roster && (family == names.canal || family == names.dam);
                let is_commercial_hub = family == names.commercial_hub;
                for &position in positions {
                    let tile_opt = if dense_cyl && position.1 >= 0 && position.1 < map_height {
                        let mut col = position.0 + (position.1 >> 1);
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
                        Some(&tiles[slot_slice[(position.1 * map_width + col) as usize] as usize])
                    } else {
                        match self.map.tiles.index_of(position) {
                            Some(index) => Some(&tiles[index]),
                            None => self.map.get(position),
                        }
                    };
                    let pillaged = tile_opt.is_some_and(|t| t.pillaged);
                    if !pillaged {
                        if active_fams_len < active_fams.len() {
                            active_fams[active_fams_len] = family;
                            active_fams_len += 1;
                            active_fams_mask |= 1u64 << (family.id() & 63);
                        } else {
                            active_fams_overflow = true;
                        }
                        specialty_districts += usize::from(is_specialty);
                        if (!is_holy_site || !tile_opt.is_some_and(Tile::has_river))
                            && geo_am <= 0.0
                        {
                            supply += base_am;
                        } else {
                            supply += self.district_amenity_for_family(district, family, position);
                        }
                        if is_canal_or_dam {
                            supply += self.governor_effect(pid, city.id, names.canal_dam_amenity);
                        }
                        if is_commercial_hub {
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
            }
        }
        let active_fams_slice = &active_fams[..active_fams_len];
        let mut gov_building_amenity = 0.0_f64;
        let mut geo_building_amenity = 0.0_f64;
        let mut per_luxury = 0.0_f64;
        if !city.buildings.is_empty() {
            let has_pillaged = !city.pillaged_buildings.is_empty();
            let mut powered_cached: Option<bool> = None;
            for b in &city.buildings {
                let Some(meta) = tables.building_meta_opt(*b) else {
                    continue;
                };
                let bf = meta.amenity_flags;
                if bf == 0 || (has_pillaged && city.pillaged_buildings.contains(b)) {
                    continue;
                }
                let entry = &tables.building_amenity_entries[usize::from(meta.amenity_idx)];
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
                    self.regional_building_effects_with_slots(
                        city,
                        &c.regional_slots,
                        Some(&c.regional_slot_powered),
                    )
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
                    if self.wdist_capped(position, city.pos, range) <= range {
                        wonder_amenities += amenity;
                    }
                }
                supply += wonder_amenities;
            }
        } else {
            supply += self.regional_wonder_effects(city).1;
        }
        if !city.wonders.is_empty() {
            for (wonder, _) in city.working_wonders() {
                if let Some(wentry) = tables.wonder_entry(*wonder) {
                    supply += wentry.local_amenity;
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
        // Established, and with two titles for Civil Prestige: see
        // `city_housing_sources_uncached`.
        let governor_titles = if !need_gov_check || ctx.is_some_and(|c| !c.has_governors) {
            0
        } else {
            self.city_governor_titles(city)
        };
        if governor_titles >= 1 && gov_building_amenity != 0.0 {
            supply += gov_building_amenity;
        }
        // Scan owned tiles once, accumulating feature, improvement,
        // and mound contributions separately so floating-point addition order
        // stays identical to the separate passes.
        let (natural_wonder, improvement_supply, mound_count, near_artemis) = if dense_cyl {
            let mut natural_wonder = None;
            let mut improvement_supply = 0.0_f64;
            let mut mound_count = 0_usize;
            let mut near_artemis = false;
            for &position in &city.owned_tiles {
                if position.1 < 0 || position.1 >= map_height {
                    continue;
                }
                let mut col = position.0 + (position.1 >> 1);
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
                let index = slot_slice[(position.1 * map_width + col) as usize] as usize;
                self.accumulate_tile_local_amenities(
                    index,
                    &tiles[index],
                    tables,
                    &mut natural_wonder,
                    &mut improvement_supply,
                    &mut mound_count,
                    &mut near_artemis,
                    saw_national_park,
                );
            }
            (
                natural_wonder,
                improvement_supply,
                mound_count,
                near_artemis,
            )
        } else {
            self.scan_owned_tiles_local_amenities_slow(city, tables, saw_national_park)
        };
        if let Some(entry) = natural_wonder {
            supply += self.natural_wonder_amenities(city.pos, entry);
        }
        // The Thermal Bath's own: `CITY_HAS_X_FEATURE_TYPE`.
        if geo_building_amenity != 0.0
            && self.held_plots_about(city, |tile| tile.feature == Some(names.geothermal_fissure))
                > 0
        {
            supply += geo_building_amenity;
        }
        if per_luxury != 0.0 {
            supply += self.add_per_luxury_building_amenities(city, tables, per_luxury);
        }
        if !city.wonders.is_empty() {
            supply += self.add_wonder_special_amenities(city, tables, names);
        }
        if near_artemis {
            supply += self.amenities_near_artemis(city, tables);
        }
        supply += improvement_supply;
        if mound_count > 0 {
            supply += self.add_mound_amenities(pid, mound_count, names);
        }
        if (specialty_districts >= 2
            || specialty_districts == 1 && tables.belief_amenity_one_specialty)
            && !city.pressure.is_empty()
            && !tables.belief_amenity_two_specialty_cards.is_empty()
            && ctx.is_none_or(|c| c.any_amenity_religion_belief)
        {
            if specialty_districts >= 2 {
                supply += self.city_religion_belief_effect(city, names.amenity_two_specialty);
            }
            if tables.belief_amenity_one_specialty {
                supply += self.city_religion_belief_effect(city, names.amenity_one_specialty);
            }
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
            supply += self.add_national_park_amenities(pid, city, parks, names);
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
        if garrison_bonus != Some(0.0) && self.garrison_formation(city).is_some() {
            supply +=
                garrison_bonus.unwrap_or_else(|| self.policy_effect(pid, names.garrison_amenity));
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
        if governor_titles >= 2 {
            supply += match ctx {
                Some(c) if !c.tracing_policies => c.policy_governor_amenity,
                _ => self.policy_effect(pid, names.governor_amenity),
            };
        }
        let war_weariness_loss = match ctx {
            Some(ctx) => war_weariness::loss_of(&ctx.war_weariness_losses, city.id),
            None => self.war_weariness_city_loss(city),
        };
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
        let (amenities, owned_for_memo) = match self.kept_luxury_split(pid) {
            Some(kept) => {
                let amenities = kept.get(&city.id).copied().unwrap_or(0);
                (amenities, Some(kept))
            }
            None => {
                let shared = self.luxury_amenity_allocations_shared(pid);
                self.keep_luxury_split(pid, &shared);
                let amenities = shared.get(&city.id).copied().unwrap_or(0);
                let owned = if self.query_memo.lux_alloc.borrow().is_some() {
                    Some(Arc::try_unwrap(shared).unwrap_or_else(|arc| (*arc).clone()))
                } else {
                    None
                };
                (amenities, owned)
            }
        };
        if let Some(value) = owned_for_memo {
            if let Some(memo) = self.query_memo.lux_alloc.borrow_mut().as_mut() {
                memo.insert(pid, value);
            }
        }
        amenities
    }

    fn luxury_alloc_board_key(
        &self,
        pid: usize,
        cities: &[&City],
        tables: &AmenityRuleTables,
    ) -> Option<LuxuryAllocBoardKey> {
        let (tech_bits, civic_bits) = self.player_tech_civic_bits(pid)?;
        let player = &self.players[pid];
        let mix_str = |acc: &mut u64, s: &str| {
            *acc = (*acc ^ hash_bytes_fast(s.as_bytes())).key_mix();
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
            .key_mix();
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
        player_sig = (player_sig ^ (player.governors.len() as u64)).key_mix();
        for &gcid in &player.governors {
            player_sig = (player_sig ^ u64::from(gcid)).key_mix();
        }
        player_sig = (player_sig ^ (player.governor_roster.len() as u64)).key_mix();
        for (gname, gstate) in &player.governor_roster {
            let established = self
                .established_roster_governor(pid, *gname, gstate)
                .unwrap_or(u32::MAX);
            let active = self.turn >= gstate.disabled_until;
            player_sig = (player_sig ^ u64::from(gname.id())).key_mix();
            player_sig = (player_sig
                ^ ((u64::from(gstate.city.unwrap_or(u32::MAX)) << 32)
                    | u64::from(established)
                    | (u64::from(active) << 63)))
                .key_mix();
            for promo in &gstate.promotions {
                mix_str(&mut player_sig, promo.as_str());
            }
        }
        player_sig = (player_sig ^ (player.city_power.len() as u64)).key_mix();
        for (&pcid, &pwr) in &player.city_power {
            player_sig = (player_sig ^ ((u64::from(pcid) << 32) ^ pwr.to_bits())).key_mix();
        }
        if let Some((_, names)) = self
            .client_luxuries
            .as_ref()
            .filter(|(seat, _)| *seat == pid)
        {
            for name in names.iter() {
                player_sig = (player_sig ^ u64::from(name.id())).key_mix();
            }
        }
        for (&(seat, luxury), &copies) in self.observed_luxury_adjustments.iter() {
            if seat == pid {
                let entry = (u64::from(luxury.id()) << 32) | u64::from(copies as u32);
                player_sig = (player_sig ^ entry).key_mix();
            }
        }
        player_sig ^= player_sig >> 29;
        let mut wdp = (self.wars.len() as u64)
            .key_mix()
            .wrapping_add(self.at_war.len() as u64);
        for &(a, b) in &self.at_war {
            wdp = (wdp ^ (((a as u64) << 32) | (b as u64))).key_mix();
        }
        let mut active_deals = 0u64;
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                active_deals += 1;
                let mut d = ((deal.from as u64) << 16) ^ (deal.to as u64);
                for (res, &amt) in &deal.offer.resources {
                    let rh = hash_bytes_fast(res.as_bytes());
                    d = (d ^ rh ^ (amt as u64)).key_mix();
                }
                for (res, &amt) in &deal.request.resources {
                    let rh = hash_bytes_fast(res.as_bytes());
                    d = (d ^ rh ^ ((amt as u64).rotate_left(17))).key_mix();
                }
                wdp = (wdp ^ d).key_mix();
            }
        }
        wdp = (wdp ^ active_deals ^ (u64::from(player.anarchy_turns > 0) << 63)).key_mix();
        wdp = (wdp ^ (self.war_weariness_amenity_loss(pid) as u64)).key_mix();
        wdp = (wdp ^ (player.policies.len() as u64)).key_mix();
        let mut has_garrison_policy = false;
        for &p in &player.policies {
            let pid_u = p.id() as usize;
            wdp = (wdp ^ (pid_u as u64)).key_mix();
            if player.anarchy_turns == 0 && tables.policy_has_garrison_amenity(p) {
                has_garrison_policy = true;
            }
        }
        if !self.active_congress_effects.is_empty() {
            for eff in &self.active_congress_effects {
                if eff.expires > self.turn {
                    mix_str(&mut wdp, eff.resolution.as_str());
                    mix_str(&mut wdp, eff.outcome.as_str());
                    mix_str(&mut wdp, eff.target.as_str());
                }
            }
        }
        wdp ^= wdp >> 29;

        let city_stamps = self.cities.vision_stamps();
        let has_roster = !player.governor_roster.is_empty();
        let mut other_sig = self.game_speed.scale(100.0).to_bits().key_mix()
            ^ city_stamps.owned(pid).rotate_left(13);
        mix_str(&mut other_sig, self.base_ruleset.id());
        let check_amenity_rel = !tables.belief_amenity_two_specialty_cards.is_empty();
        let mut any_amenity_religion = false;
        let has_alliances = !player.alliances.is_empty();
        let mut cs_candidate_mask = 0u8;
        for p in &self.players {
            if p.is_city_state() {
                let suz = self.suzerain_of(p.id);
                let suz_u = suz.unwrap_or(usize::MAX) as u64;
                other_sig = (other_sig
                    ^ ((p.id as u64) << 48)
                    ^ (u64::from(p.alive) << 40)
                    ^ (suz_u << 16))
                    .key_mix();
                if suz == Some(pid) || (has_roster && p.alive) {
                    other_sig = (other_sig ^ city_stamps.owned(p.id)).key_mix();
                    mix_str(&mut other_sig, p.civ.as_str());
                }
                if p.alive && (suz == Some(pid) || (has_alliances && suz.is_some())) {
                    let civ_bytes = p.civ.as_bytes();
                    if crate::specmap::same_bytes(civ_bytes, b"Mexico City") {
                        cs_candidate_mask |= 1;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Buenos Aires") {
                        cs_candidate_mask |= 2;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Zanzibar") {
                        cs_candidate_mask |= 4;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Muscat") {
                        cs_candidate_mask |= 8;
                    }
                }
            }
            if let Some(rel) = p.religion.as_deref() {
                other_sig = (other_sig
                    ^ ((p.id as u64) << 16)
                    ^ (p.religion_beliefs.len() as u64)
                    ^ 0x5555_0001)
                    .key_mix();
                mix_str(&mut other_sig, rel);
                for &belief in &p.religion_beliefs {
                    let bid = belief.id() as usize;
                    other_sig = (other_sig ^ (bid as u64)).key_mix();
                    if check_amenity_rel
                        && !any_amenity_religion
                        && tables.belief_has_amenity_two_specialty(belief)
                    {
                        any_amenity_religion = true;
                    }
                }
            }
        }
        if cs_candidate_mask != 0 && self.player_can_have_cs_bonus(pid) {
            let mut cs_bits = 0u64;
            if (cs_candidate_mask & 1) != 0
                && self.grants_city_state_unique_bonus(pid, "Mexico City")
            {
                cs_bits |= 1;
            }
            if (cs_candidate_mask & 2) != 0
                && self.grants_city_state_unique_bonus(pid, "Buenos Aires")
            {
                cs_bits |= 2;
            }
            if (cs_candidate_mask & 4) != 0 && self.grants_city_state_unique_bonus(pid, "Zanzibar")
            {
                cs_bits |= 4;
            }
            if (cs_candidate_mask & 8) != 0 && self.grants_city_state_unique_bonus(pid, "Muscat") {
                cs_bits |= 8;
            }
            other_sig = (other_sig ^ (cs_bits << 56)).key_mix();
        }
        other_sig ^= other_sig >> 29;

        let leader_amenities = self.has_leader_amenities(pid);
        let minority_amenity = any_amenity_religion && self.gains_every_follower_belief(pid);
        let mut oc = cities.len() as u64;
        for &c in cities {
            if leader_amenities {
                // India's follow the followers, which nothing else here does.
                oc = (oc ^ self.leader_amenities(c).to_bits()).key_mix();
            }
            oc = (oc
                ^ ((u64::from(c.id) << 32)
                    | (u64::from(c.pop as u32) << 16)
                    | (u64::from(c.is_capital) << 62)))
                .key_mix();
            oc = (oc
                ^ (((c.pos.0 as i64 as u64) << 32)
                    | (c.pos.1 as u32 as u64)
                    | (u64::from(c.encampment_pillaged) << 63)))
                .key_mix();
            oc = (oc ^ (c.original_owner as u64) ^ (c.palace_key() << 32)).key_mix();
            let proj_id = match c.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            oc = (oc ^ u64::from(proj_id)).key_mix();
            let mut dist_count = 0u64;
            for &(d, ref positions) in &c.districts.0 {
                let did = u64::from(d.id());
                dist_count += positions.len() as u64;
                for &p in positions {
                    oc = (oc ^ (did ^ ((p.0 as u64) << 16) ^ (p.1 as u64))).key_mix();
                }
            }
            oc = (oc ^ dist_count).key_mix();
            let mut bldg_count = 0u64;
            if !c.buildings.is_empty() {
                for &b in &c.buildings {
                    if tables.building_affects_luxury_alloc(b) {
                        bldg_count += 1;
                        oc = (oc ^ u64::from(b.id())).key_mix();
                    }
                }
            }
            oc = (oc ^ bldg_count).key_mix();
            let mut pillaged_count = 0u64;
            if !c.pillaged_buildings.is_empty() {
                for &b in &c.pillaged_buildings {
                    if tables.building_affects_luxury_alloc(b) {
                        pillaged_count += 1;
                        oc = (oc ^ u64::from(b.id())).key_mix();
                    }
                }
            }
            oc = (oc ^ pillaged_count).key_mix();
            oc = (oc ^ (c.wonders.len() as u64)).key_mix();
            if !c.wonders.is_empty() {
                for (&w, p) in &c.wonders {
                    oc = (oc ^ (u64::from(w.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64))).key_mix();
                }
            }
            for ruin in &c.ruined {
                oc = (oc ^ (1u64 << 63) ^ u64::from(ruin.id())).key_mix();
            }
            // What Great People left here for good: Amenities, luxuries, and
            // the reach of this city's entertainment buildings.
            if !c.keepsakes.is_empty() {
                oc = (oc ^ c.keepsakes.stamp()).key_mix();
            }
            if any_amenity_religion && !c.pressure.is_empty() {
                if let Some(rel) = self.city_religion(c) {
                    mix_str(&mut oc, rel);
                } else {
                    oc = oc.key_mix();
                }
                if minority_amenity {
                    let names = AmenityNames::get();
                    for effect in [names.amenity_two_specialty, names.amenity_one_specialty] {
                        let gained = self.minority_follower_belief_effect(c, effect);
                        oc = (oc ^ gained.to_bits()).key_mix();
                    }
                }
            }
        }
        oc ^= oc >> 29;

        let garrison_sig = if has_garrison_policy {
            let mut gsig = 1u64;
            for &c in cities {
                let garrison = self.garrison_formation(c).is_some();
                gsig = (gsig ^ ((u64::from(c.id) << 1) | u64::from(garrison))).key_mix();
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

    pub(in crate::game) fn luxury_amenity_allocations_uncached(
        &self,
        pid: usize,
    ) -> BTreeMap<u32, i64> {
        let arc = self.luxury_amenity_allocations_uncached_arc(pid);
        Arc::try_unwrap(arc).unwrap_or_else(|shared| (*shared).clone())
    }

    pub(in crate::game) fn luxury_amenity_allocations_shared(
        &self,
        pid: usize,
    ) -> Arc<BTreeMap<u32, i64>> {
        self.luxury_amenity_allocations_uncached_arc(pid)
    }

    fn luxury_amenity_allocations_uncached_arc(&self, pid: usize) -> Arc<BTreeMap<u32, i64>> {
        let cities = self.cities.with_ids_for_owner(pid, |cids| {
            let first = &self.cities[cids.first()?];
            let mut cities = SmallList::<&City, 32>::new(first);
            cities.extend(cids.iter().map(|cid| &self.cities[cid]));
            Some(cities)
        });
        let Some(cities) = cities else {
            return Arc::new(BTreeMap::new());
        };
        let cities: &[&City] = &cities;
        let has_luxury_congress = self
            .active_congress_effects
            .iter()
            .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
        // Every ordinary luxury reaches at least 4 cities; without a World
        // Congress luxury resolution, an empire of 4 or fewer cities always
        // gives every city every luxury.
        if !has_luxury_congress {
            if let Some(count) = self.amenities_for_every_city(pid, cities.len()) {
                return Arc::new(cities.iter().map(|city| (city.id, count)).collect());
            }
        }
        let can_board_cache = !self.query_memo.policy_reads_on.get()
            && self.players[pid].attached_modifiers.is_empty()
            && self.observed_city_palaces.is_empty()
            && self.map.tiles.state_id() != 0
            && self.rules.techs.len() <= 128
            && self.rules.civics.len() <= 128;
        let board_key = if can_board_cache {
            let tables = amenity_rule_tables(&self.rules);
            self.luxury_alloc_board_key(pid, cities, tables)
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
                                if op.is_city_state()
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
                                    if op.is_city_state()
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
                    let _audit_memo = self.city_yields_query_memo();
                    let (fresh, _, _) =
                        self.luxury_amenity_allocations_compute(pid, cities, has_luxury_congress);
                    assert_eq!(
                        *alloc_arc, fresh,
                        "CIVVIS_AMENITY_CACHE_AUDIT: stale luxury allocation for seat {pid} on turn {}",
                        self.turn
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
        // ★ One memo scope over the whole split (opened only after a board-cache
        // miss so hits avoid QueryMemo setup/teardown).
        let _memo = self.city_yields_query_memo();
        let (alloc, local_amenities, no_national_parks) =
            self.luxury_amenity_allocations_compute(pid, cities, has_luxury_congress);
        let alloc_arc = Arc::new(alloc);
        if let Some(key) = board_key {
            let local_arc = Arc::new(local_amenities);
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
        let mut reaches = SmallList::<usize, 32>::new(0);
        let tlatoani = self.has_ability(pid, "gifts_for_the_tlatoani");
        self.with_amenity_kinds(pid, |luxuries| {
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
                let reach = self.cities_served(names, luxury, tlatoani);
                for _ in 0..copies {
                    reaches.push(reach);
                }
            }
        });
        let reaches: &[usize] = &reaches;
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
                    self.keep_local_amenities_batch(pid, &all_local_for_cache);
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
    /// (host 3, model 6, run civvis-20260816T011314Z t151). The host shares its
    /// luxuries out before the turn's growth, and holds some we cannot see.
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
        let luxury = if self.query_memo.lux_alloc.borrow().is_some() {
            self.city_luxury_amenities(city)
        } else if let Some(amenities) = self.kept_luxury_for_city(city.owner, city.id) {
            amenities
        } else {
            let is_stored = self
                .cities
                .get(&city.id)
                .is_some_and(|stored| std::ptr::eq(stored, city));
            if is_stored {
                let has_luxury_congress = !self.active_congress_effects.is_empty()
                    && self
                        .active_congress_effects
                        .iter()
                        .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
                if !has_luxury_congress {
                    let cities = self
                        .cities
                        .with_ids_for_owner(city.owner, |cids| cids.len());
                    if let Some(count) = self.amenities_for_every_city(city.owner, cities) {
                        return self.city_local_amenities(city) + count + adj;
                    }
                }
            }
            let value = self.luxury_amenity_allocations_uncached_arc(city.owner);
            self.keep_luxury_split(city.owner, &value);
            value.get(&city.id).copied().unwrap_or(0)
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
        let tables = amenity_rule_tables(&self.rules);
        if has_trajan_monument
            && tables
                .building_meta_opt(crate::name!("monument"))
                .is_some_and(|m| m.amenity_flags != 0)
        {
            return None;
        }
        let existing_palace = self.cities.palace_city_id(pid);
        if is_capital && existing_palace.is_some() {
            return None;
        }
        let is_palace =
            is_capital || (existing_palace.is_none() && !self.palace_passes_by_a_new_city(pid));
        let leader_amenities = self.leader_amenities_once_founded(pid, site, is_palace)?;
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
                let rclass = tables.resource_entry(res).map_or(0, |e| e.class);
                if rclass == 1
                    || (rclass == 2 && self.grants_city_state_unique_bonus(pid, "Buenos Aires"))
                {
                    if check_trade(&mut has_resource_trade) {
                        return None;
                    }
                    let already_have = self.with_amenity_kinds(pid, |s| s.contains(&res));
                    if !already_have {
                        return None;
                    }
                }
            }
        }

        let names = AmenityNames::get();
        let mut natural_wonder = None;

        // City center tile (`prepare_city_center` clears forest/jungle/marsh and improvements).
        if let Some(feature) = site_tile.feature {
            if !matches!(feature.as_str(), "forest" | "jungle" | "marsh") {
                natural_wonder = natural_wonder.or(tables.feature_entry(feature));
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
                natural_wonder = natural_wonder.or(tables.feature_entry(feature));
            }
            if let Some(improvement) = nb_tile.improvement {
                if tables.imp_amenity_entry(improvement).is_some() {
                    return None;
                }
            }
        }

        let mut supply = self.policy_effect(pid, names.city_amenities);
        supply += tables.free_amenities;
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
                    for (wonder, position) in source.working_wonders() {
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
        if let Some(entry) = natural_wonder {
            supply += self.natural_wonder_amenities(site, entry);
        }
        supply += leader_amenities;
        supply += self.gov_effects(pid).amenity;
        let player = &self.players[pid];
        if !player.policies.is_empty() || !player.attached_modifiers.is_empty() {
            let garrison = self.unit_ids_at(site).iter().any(|id| {
                let o = &self.units[id];
                o.owner == pid
                    && tables
                        .unit_is_military(o.kind)
                        .unwrap_or_else(|| self.rules.units[o.kind].class == "military")
            });
            if garrison {
                supply += self.policy_effect(pid, names.garrison_amenity);
            }
        }
        let new_local = supply.round() as i64 - self.war_weariness_new_city_loss(pid);

        let existing_count = self.cities.with_ids_for_owner(pid, |cids| cids.len());
        let new_count = existing_count + 1;
        let luxury = if let Some(count) = self.amenities_for_every_city(pid, new_count) {
            count
        } else {
            let tlatoani = self.has_ability(pid, "gifts_for_the_tlatoani");
            let mut reaches = Vec::new();
            self.with_amenity_kinds(pid, |luxuries| {
                reaches.reserve(luxuries.len());
                for &luxury in luxuries {
                    reaches.push(self.cities_served(names, luxury, tlatoani));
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

    pub(in crate::game) fn regional_amenity_at(&self, pos: Pos, slots: &[RegionalSlot]) -> f64 {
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
            let mut source_amenity = spec.amenity + slot.amenity;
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

    /// The row of `Happinesses` a city stands on. The stock game's, since the
    /// December 2020 restoration: Ecstatic from 5 Amenities over the need,
    /// Happy from 3, and Displeased from -2 down to Revolt at -7 or worse.
    pub(super) fn happiness_band(&self, city: &City) -> &HappinessBand {
        self.rules
            .parameters
            .happiness_at(self.city_amenity_surplus(city))
    }

    pub(super) fn amenity_yield_mult(&self, city: &City) -> f64 {
        self.happiness_band(city).yield_multiplier()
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

    /// Copies of a Luxury the host counts for `pid` beyond this board's own.
    fn luxury_adjustment(&self, pid: usize, luxury: Name) -> i32 {
        if self.observed_luxury_adjustments.is_empty() {
            return 0;
        }
        self.observed_luxury_adjustments
            .get(&(pid, luxury))
            .copied()
            .unwrap_or(0)
    }

    /// Take the host's count of `pid`'s Luxuries: every kind not in `copies`
    /// is one it holds none of. Kept as the difference from this board's own
    /// count, so call it once the tiles, city-states and Great People stand.
    pub(crate) fn observe_luxuries(&mut self, pid: usize, copies: &BTreeMap<Name, i32>) {
        Arc::make_mut(&mut self.observed_luxury_adjustments).retain(|(seat, _), _| *seat != pid);
        let kinds: Vec<Name> = self
            .rules
            .resources
            .iter()
            .filter(|(_, spec)| spec.class == "luxury")
            .map(|(name, _)| *name)
            .collect();
        for luxury in kinds {
            let told = copies.get(&luxury).copied().unwrap_or(0);
            let ours = self.resource_access_count(pid, luxury.as_str());
            if told != ours {
                Arc::make_mut(&mut self.observed_luxury_adjustments)
                    .insert((pid, luxury), told - ours);
            }
        }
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
        (ordinary.max(shared) + self.luxury_adjustment(pid, res)).max(0)
    }

    pub(in crate::game) fn luxury_holdings(&self, pid: usize) -> LuxuryHoldings {
        let clients = self.suzerained_minors(pid);
        let amani_minor = if self.players[pid].governor_roster.is_empty() {
            None
        } else {
            self.amani_city_state_for_effect(pid, "luxury_resources")
                .map(|(_, minor)| minor)
        };
        let mut own = self.connected_resource_census(pid);
        for (luxury, copies) in self.merchant_luxuries(pid) {
            *own.entry(luxury).or_insert(0) += copies;
        }
        LuxuryHoldings {
            own,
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
                let merchants: i32 = self
                    .merchant_luxuries(pid)
                    .into_iter()
                    .filter(|(luxury, _)| luxury.as_str() == res)
                    .map(|(_, copies)| copies)
                    .sum();
                let ordinary = self.controlled_resource_count(pid, res)
                    + merchants
                    + self.resource_trade_balance(pid, res);
                let amani = self
                    .amani_city_state_for_effect(pid, "luxury_resources")
                    .filter(|(_, minor)| {
                        self.resource_visible_to(pid, res)
                            && self.connected_resource_count_unchecked(*minor, res) > 0
                    })
                    .map(|_| 1)
                    .unwrap_or(0);
                (ordinary.max(amani) + self.luxury_adjustment(pid, Name::new(res))).max(0)
            }
        }
    }

    // -------------------------------------------------------- unit helpers
}
