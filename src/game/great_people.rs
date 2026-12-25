//! Great People: points, offers, recruitment, patronage and their effects.
//!
//! Points per turn and the market (`great_person_points_per_turn`,
//! `refresh_great_person_offers`, `gp_cost`, patronage prices), what blocks
//! or allows an offer, activating and claiming a Great Person, and the
//! effects: district and named effects, the land units that Great Generals
//! and Admirals lead, and the recruit/patronize orders.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::leader_grants::PrizePoints;
use super::*;
use crate::small_list::SmallList;

mod errands;
mod gifts;
mod great_library;
#[cfg(test)]
mod market_price_tests;
#[cfg(test)]
mod space_race;

pub(super) const GP_KIND_NAMES: [&str; 9] = [
    "admiral",
    "artist",
    "engineer",
    "general",
    "merchant",
    "musician",
    "prophet",
    "scientist",
    "writer",
];

#[inline]
fn gp_kind_slot(kind: &str) -> Option<usize> {
    match kind {
        "admiral" => Some(0),
        "artist" => Some(1),
        "engineer" => Some(2),
        "general" => Some(3),
        "merchant" => Some(4),
        "musician" => Some(5),
        "prophet" => Some(6),
        "scientist" => Some(7),
        "writer" => Some(8),
        _ => None,
    }
}

const GP_REQ_WONDER_PROD: u16 = 1 << 0;
const GP_REQ_CAMPUS_TOURISM: u16 = 1 << 1;
const GP_REQ_IZ_TOURISM: u16 = 1 << 2;
const GP_REQ_TRADE_CITY: u16 = 1 << 3;
const GP_REQ_LAND_PROMO: u16 = 1 << 4;
const GP_REQ_LAND_FORMATION: u16 = 1 << 5;
const GP_REQ_NAVAL_FORMATION: u16 = 1 << 6;
const GP_REQ_SPACEPORT: u16 = 1 << 7;
const GP_REQ_NAVAL_PROMO: u16 = 1 << 8;
const GP_REQ_SPACE_PROJECT: u16 = 1 << 9;

#[derive(Clone, Copy, Default, PartialEq)]
struct GpActivationReqs {
    flags: u16,
    land_formation: u8,
    naval_formation: u8,
    gw_writing: u8,
    gw_art: u8,
    gw_music: u8,
    gw_relic: u8,
}

impl GpActivationReqs {
    fn from_effects(effects: &BTreeMap<String, f64>) -> Self {
        let mut reqs = Self::default();
        for (k, &v) in effects {
            let s = k.as_str();
            if s.is_empty() {
                continue;
            }
            match (s.len(), s.as_bytes()[0]) {
                (17, b'w') if s == "wonder_production" => reqs.flags |= GP_REQ_WONDER_PROD,
                (15, b'w') if s == "wonder_purchase" => reqs.flags |= GP_REQ_WONDER_PROD,
                (14, b'c') if s == "campus_tourism" => reqs.flags |= GP_REQ_CAMPUS_TOURISM,
                (23, b'i') if s == "industrial_zone_tourism" => reqs.flags |= GP_REQ_IZ_TOURISM,
                (11, b'f') if s == "free_trader" => reqs.flags |= GP_REQ_TRADE_CITY,
                (15, b'f') if s == "free_quadrireme" || s == "free_lighthouse" => {
                    reqs.flags |= GP_REQ_TRADE_CITY;
                }
                (13, b'f') if s == "free_shipyard" => reqs.flags |= GP_REQ_TRADE_CITY,
                (30, b'd') if s == "destination_foreign_trade_gold" => {
                    reqs.flags |= GP_REQ_TRADE_CITY;
                }
                (25, b'l') if s == "land_unit_promotion_level" => reqs.flags |= GP_REQ_LAND_PROMO,
                (26, b'n') if s == "naval_unit_promotion_level" => reqs.flags |= GP_REQ_NAVAL_PROMO,
                (21, b's') if s == "space_race_production" => reqs.flags |= GP_REQ_SPACE_PROJECT,
                (19, b'l') if s == "land_unit_formation" => {
                    reqs.flags |= GP_REQ_LAND_FORMATION;
                    reqs.land_formation = v as u8;
                }
                (20, b'n') if s == "naval_unit_formation" => {
                    reqs.flags |= GP_REQ_NAVAL_FORMATION;
                    reqs.naval_formation = v as u8;
                }
                (18, b'g') if s == "great_work_writing" => {
                    reqs.gw_writing = (v.round() as usize).min(u8::MAX as usize) as u8;
                }
                (14, b'g') if s == "great_work_art" => {
                    reqs.gw_art = (v.round() as usize).min(u8::MAX as usize) as u8;
                }
                (16, b'g') if s == "great_work_music" => {
                    reqs.gw_music = (v.round() as usize).min(u8::MAX as usize) as u8;
                }
                // `ActionRequiresPlayerRelicSlot`: Joan of Arc.
                (6, b'r') if s == "relics" => {
                    reqs.gw_relic = (v.round() as usize).min(u8::MAX as usize) as u8;
                }
                _ => {}
            }
        }
        // `ActionRequiresCompletedDistrictType`: Kwolek and von Braun retire
        // at a Spaceport. Goddard, who brings Rocketry's Eureka, retires at an
        // Industrial Zone, before a Spaceport can stand. None of the three
        // needs a project running.
        if effects.contains_key("space_race_production_pct")
            && !effects.contains_key("rocketry_boost")
        {
            reqs.flags |= GP_REQ_SPACEPORT;
        }
        reqs
    }
}

#[derive(Clone, Copy)]
struct GpBuildingInfo {
    gpp_start: u16,
    gpp_len: u8,
    /// `0` = none, otherwise `policy_idx + 1`.
    policy_idx_plus1: u8,
    policy_gp_slot: u8,
    district_family: Option<Name>,
}

#[derive(Clone, Copy)]
struct GpDistrictInfo {
    gpp_start: u16,
    gpp_len: u8,
    stockholm_mask: u16,
    family: Name,
}

#[derive(Clone, Copy)]
struct GpPolicyInfo {
    gpp_slots: [f64; 9],
    has_gpp_slots: bool,
    bldg_start: u16,
    bldg_len: u8,
    great_people_pct: f64,
}

pub(super) struct GpKindIndex {
    listed_total: usize,
    by_slot: [Box<[Name]>; 9],
    /// `0` = absent, `1..=N` -> index into `buildings`.
    building_slot: Box<[u16]>,
    buildings: Box<[GpBuildingInfo]>,
    /// `0` = absent, `1..=N` -> index into `districts`.
    district_slot: Box<[u16]>,
    districts: Box<[GpDistrictInfo]>,
    /// `0` = no GPP, `1..=N` -> index into `wonder_gpp_ranges`.
    wonder_gpp_slot: Box<[u16]>,
    wonder_gpp_ranges: Box<[(u16, u16)]>,
    /// Shared GPP entries `(slot_or_255, kind_name, points)`.
    gpp_entries: Box<[(u8, Name, f64)]>,
    /// `0` = no GP policy effect, `1..=N` -> index into `policies`.
    policy_slot: Box<[u16]>,
    policies: Box<[GpPolicyInfo]>,
    policy_bldg_entries: Box<[(u8, f64)]>,
    /// `0` = default (no special activation requirements), `1..=N` -> index into `gp_reqs`.
    gp_req_slot: Box<[u16]>,
    gp_reqs: Box<[GpActivationReqs]>,
}

const GP_BLDG_POLICY_COUNT: usize = 13;

#[inline]
fn gp_building_policy_info(name: &str) -> Option<(u8, u8)> {
    match name {
        "art_museum" => Some((0, 1)),
        "workshop" => Some((1, 2)),
        "broadcast_center" => Some((2, 5)),
        "armory" => Some((3, 3)),
        "military_academy" => Some((4, 3)),
        "bank" => Some((5, 4)),
        "stock_exchange" => Some((6, 4)),
        "shipyard" => Some((7, 0)),
        "seaport" => Some((8, 0)),
        "university" => Some((9, 7)),
        "research_lab" => Some((10, 7)),
        "factory" => Some((11, 2)),
        "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant" => Some((12, 2)),
        _ => None,
    }
}

#[inline]
fn gp_building_policy_effect_name(idx: usize) -> Name {
    match idx {
        0 => crate::name!("gpp_artist_per_art_museum"),
        1 => crate::name!("gpp_engineer_per_workshop"),
        2 => crate::name!("gpp_musician_per_broadcast_center"),
        3 => crate::name!("gpp_general_per_armory"),
        4 => crate::name!("gpp_general_per_military_academy"),
        5 => crate::name!("gpp_merchant_per_bank"),
        6 => crate::name!("gpp_merchant_per_stock_exchange"),
        7 => crate::name!("gpp_admiral_per_shipyard"),
        8 => crate::name!("gpp_admiral_per_seaport"),
        9 => crate::name!("gpp_scientist_per_university"),
        10 => crate::name!("gpp_scientist_per_research_lab"),
        11 => crate::name!("gpp_engineer_per_factory"),
        _ => crate::name!("gpp_engineer_per_power_plant"),
    }
}

impl GpKindIndex {
    #[cold]
    #[inline(never)]
    fn build(rules: &crate::rules::Rules) -> Self {
        let listed_total: usize = rules.great_people_by_kind.values().map(Vec::len).sum();
        let by_slot = std::array::from_fn(|i| {
            rules
                .great_people_by_kind
                .get(GP_KIND_NAMES[i])
                .cloned()
                .unwrap_or_default()
                .into_boxed_slice()
        });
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

        let mut gpp_entries: Vec<(u8, Name, f64)> = Vec::new();
        let mut push_gpp = |map: &BTreeMap<String, f64>| -> (u16, u16) {
            let start = gpp_entries.len() as u16;
            for (kind, &pts) in map {
                let slot = gp_kind_slot(kind.as_str()).map_or(u8::MAX, |s| s as u8);
                gpp_entries.push((slot, Name::new(kind.as_str()), pts));
            }
            let len = (gpp_entries.len() as u16) - start;
            (start, len)
        };

        let mut max_b = 0usize;
        for &b in rules.buildings.keys() {
            max_b = max_b.max(b.id() as usize + 1);
        }
        let mut building_slot = vec![0u16; max_b];
        let mut buildings = Vec::with_capacity(rules.buildings.len());
        for (&b, spec) in &rules.buildings {
            let (gpp_start, gpp_len) = if !spec.great_person_points.is_empty() {
                push_gpp(&spec.great_person_points)
            } else {
                (0, 0)
            };
            let (policy_idx_plus1, policy_gp_slot) = match gp_building_policy_info(b.as_str()) {
                Some((pidx, slot)) => (pidx + 1, slot),
                None => (0, 0),
            };
            let district_family = spec.district.map(&district_family_of);
            if gpp_len > 0 || policy_idx_plus1 != 0 || district_family.is_some() {
                buildings.push(GpBuildingInfo {
                    gpp_start,
                    gpp_len: gpp_len as u8,
                    policy_idx_plus1,
                    policy_gp_slot,
                    district_family,
                });
                building_slot[b.id() as usize] = buildings.len() as u16;
            }
        }

        let mut max_d = 0usize;
        for &d in rules.districts.keys() {
            max_d = max_d.max(d.id() as usize + 1);
        }
        let mut district_slot = vec![0u16; max_d];
        let mut districts = Vec::with_capacity(rules.districts.len());
        for (&d, spec) in &rules.districts {
            let fam = district_family_of(d);
            let stockholm_mask = match fam.as_str() {
                "encampment" => 1u16 << 3,
                "harbor" => 1u16 << 0,
                "campus" => 1u16 << 7,
                "holy_site" => 1u16 << 6,
                "theater_square" => (1u16 << 8) | (1u16 << 1) | (1u16 << 5),
                "industrial_zone" => 1u16 << 2,
                "commercial_hub" => 1u16 << 4,
                _ => 0,
            };
            let (gpp_start, gpp_len) = if !spec.great_person_points.is_empty() {
                push_gpp(&spec.great_person_points)
            } else {
                (0, 0)
            };
            districts.push(GpDistrictInfo {
                gpp_start,
                gpp_len: gpp_len as u8,
                stockholm_mask,
                family: fam,
            });
            district_slot[d.id() as usize] = districts.len() as u16;
        }

        let mut max_w = 0usize;
        for (&w, spec) in &rules.wonders {
            if !spec.great_person_points.is_empty() {
                max_w = max_w.max(w.id() as usize + 1);
            }
        }
        let mut wonder_gpp_slot = vec![0u16; max_w];
        let mut wonder_gpp_ranges = Vec::new();
        for (&w, spec) in &rules.wonders {
            if !spec.great_person_points.is_empty() {
                let range = push_gpp(&spec.great_person_points);
                wonder_gpp_ranges.push(range);
                wonder_gpp_slot[w.id() as usize] = wonder_gpp_ranges.len() as u16;
            }
        }

        let slot_effect_names = [
            (3usize, crate::name!("gpp_general")),
            (0, crate::name!("gpp_admiral")),
            (7, crate::name!("gpp_scientist")),
            (6, crate::name!("gpp_prophet")),
            (8, crate::name!("gpp_writer")),
            (1, crate::name!("gpp_artist")),
            (2, crate::name!("gpp_engineer")),
            (4, crate::name!("gpp_merchant")),
            (5, crate::name!("gpp_musician")),
        ];
        let bldg_effect_names: [Name; GP_BLDG_POLICY_COUNT] =
            std::array::from_fn(gp_building_policy_effect_name);
        let great_people_pct_name = crate::name!("great_people_pct");
        let mut policy_slot: Vec<u16> = Vec::new();
        let mut policies: Vec<GpPolicyInfo> = Vec::new();
        let mut policy_bldg_entries: Vec<(u8, f64)> = Vec::new();
        for (&pname, spec) in &rules.policies {
            if spec.effects.is_empty() {
                continue;
            }
            let mut row = [0.0f64; 9];
            let mut has_gpp_slots = false;
            for &(slot, ename) in &slot_effect_names {
                if let Some(val) = spec.effects.get_name(ename) {
                    if val != 0.0 {
                        row[slot] = val;
                        has_gpp_slots = true;
                    }
                }
            }
            let bldg_start = policy_bldg_entries.len() as u16;
            for (pidx, &ename) in bldg_effect_names.iter().enumerate() {
                if let Some(val) = spec.effects.get_name(ename) {
                    if val != 0.0 {
                        policy_bldg_entries.push((pidx as u8, val));
                    }
                }
            }
            let bldg_len = (policy_bldg_entries.len() as u16 - bldg_start) as u8;
            let great_people_pct = spec.effects.get_name(great_people_pct_name).unwrap_or(0.0);
            if has_gpp_slots || bldg_len > 0 || great_people_pct != 0.0 {
                let pid = pname.id() as usize;
                if pid >= policy_slot.len() {
                    policy_slot.resize(pid + 1, 0);
                }
                policies.push(GpPolicyInfo {
                    gpp_slots: row,
                    has_gpp_slots,
                    bldg_start,
                    bldg_len,
                    great_people_pct,
                });
                policy_slot[pid] = policies.len() as u16;
            }
        }

        let mut max_gp = 0usize;
        for (&gp_id, spec) in &rules.great_people {
            if !spec.effects.is_empty() {
                max_gp = max_gp.max(gp_id.id() as usize + 1);
            }
        }
        let mut gp_req_slot = vec![0u16; max_gp];
        let mut gp_reqs = Vec::new();
        for (&gp_id, spec) in &rules.great_people {
            if spec.effects.is_empty() {
                continue;
            }
            let reqs = GpActivationReqs::from_effects(&spec.effects);
            if reqs != GpActivationReqs::default() {
                gp_reqs.push(reqs);
                gp_req_slot[gp_id.id() as usize] = gp_reqs.len() as u16;
            }
        }

        Self {
            listed_total,
            by_slot,
            building_slot: building_slot.into_boxed_slice(),
            buildings: buildings.into_boxed_slice(),
            district_slot: district_slot.into_boxed_slice(),
            districts: districts.into_boxed_slice(),
            wonder_gpp_slot: wonder_gpp_slot.into_boxed_slice(),
            wonder_gpp_ranges: wonder_gpp_ranges.into_boxed_slice(),
            gpp_entries: gpp_entries.into_boxed_slice(),
            policy_slot: policy_slot.into_boxed_slice(),
            policies: policies.into_boxed_slice(),
            policy_bldg_entries: policy_bldg_entries.into_boxed_slice(),
            gp_req_slot: gp_req_slot.into_boxed_slice(),
            gp_reqs: gp_reqs.into_boxed_slice(),
        }
    }

    #[inline]
    fn building(&self, name: Name) -> Option<&GpBuildingInfo> {
        let slot = self
            .building_slot
            .get(name.id() as usize)
            .copied()
            .unwrap_or(0);
        if slot == 0 {
            None
        } else {
            Some(&self.buildings[(slot - 1) as usize])
        }
    }

    #[inline]
    fn district(&self, name: Name) -> Option<&GpDistrictInfo> {
        let slot = self
            .district_slot
            .get(name.id() as usize)
            .copied()
            .unwrap_or(0);
        if slot == 0 {
            None
        } else {
            Some(&self.districts[(slot - 1) as usize])
        }
    }

    #[inline]
    fn wonder_gpp(&self, name: Name) -> (u16, u16) {
        let slot = self
            .wonder_gpp_slot
            .get(name.id() as usize)
            .copied()
            .unwrap_or(0);
        if slot == 0 {
            (0, 0)
        } else {
            self.wonder_gpp_ranges[(slot - 1) as usize]
        }
    }

    #[inline]
    fn policy(&self, name: Name) -> Option<&GpPolicyInfo> {
        let slot = self
            .policy_slot
            .get(name.id() as usize)
            .copied()
            .unwrap_or(0);
        if slot == 0 {
            None
        } else {
            Some(&self.policies[(slot - 1) as usize])
        }
    }

    #[inline]
    fn activation_reqs(&self, gp_id: Name) -> GpActivationReqs {
        let slot = self
            .gp_req_slot
            .get(gp_id.id() as usize)
            .copied()
            .unwrap_or(0);
        if slot == 0 {
            GpActivationReqs::default()
        } else {
            self.gp_reqs[(slot - 1) as usize]
        }
    }
}

#[inline]
fn gp_kind_index(rules: &Arc<crate::rules::Rules>) -> Option<&GpKindIndex> {
    if Arc::strong_count(rules) <= 1 {
        return None;
    }
    Some(
        super::city_states::CachedCityStateTypes::get(rules)
            .gp_kind_index
            .get_or_init(|| GpKindIndex::build(rules)),
    )
}

#[derive(Clone, Copy)]
enum GpActivationBlocker<'a> {
    Live(&'a str),
    LeaderNeverAttracts,
    NeedsCampus(&'static str),
    NeedsIndustrialZone(&'static str),
    NeedsSpaceport,
    AlreadyAttractedProphet,
    NoReligionsLeft,
    NeedsHolySiteOrStonehenge,
    NeedsQueuedWonder,
    NeedsTradeCity { is_admiral: bool },
    NeedsPromotableLandUnit,
    NeedsPromotableSeaUnit,
    NeedsSpaceRaceProject,
    NeedsDistrict(Name),
    NeedsPort,
    NeedsLandFormationUnit,
    NeedsSeaFormationUnit,
    NeedsGreatWorkSlots { count: usize, work: &'static str },
}

impl GpActivationBlocker<'_> {
    #[cold]
    #[inline(never)]
    fn into_message(self) -> String {
        match self {
            Self::Live(blocker) => blocker.to_string(),
            Self::LeaderNeverAttracts => {
                "this leader never attracts a Great Person of this class".into()
            }
            Self::NeedsCampus(role) => format!("this Great {role} requires an active Campus"),
            Self::NeedsIndustrialZone(role) => {
                format!("this Great {role} requires an active Industrial Zone")
            }
            Self::NeedsSpaceport => "this Great Person requires an active Spaceport".into(),
            Self::AlreadyAttractedProphet => {
                "this civilization has already attracted a Great Prophet".into()
            }
            Self::NoReligionsLeft => "all available religions already have Great Prophets".into(),
            Self::NeedsHolySiteOrStonehenge => {
                "this Great Prophet requires an active Holy Site or Stonehenge".into()
            }
            Self::NeedsQueuedWonder => {
                "this Great Engineer requires a Wonder under construction".into()
            }
            Self::NeedsTradeCity { is_admiral } => format!(
                "this Great {} requires an active {}",
                if is_admiral { "Admiral" } else { "Merchant" },
                if is_admiral {
                    "Harbor"
                } else {
                    "Commercial Hub"
                }
            ),
            Self::NeedsPromotableLandUnit => {
                "this Great General requires a promotable military land unit".into()
            }
            Self::NeedsPromotableSeaUnit => {
                "this Great Admiral requires a promotable military sea unit".into()
            }
            Self::NeedsSpaceRaceProject => {
                "this Great Person requires a Space Race project under construction".into()
            }
            Self::NeedsDistrict(district) => format!(
                "this Great Person requires an active {}",
                pretty(district.as_str())
            ),
            Self::NeedsPort => "this Great Admiral requires a coastal city or a Harbor".into(),
            Self::NeedsLandFormationUnit => {
                "this Great General requires a military land unit".into()
            }
            Self::NeedsSeaFormationUnit => "this Great Admiral requires a military sea unit".into(),
            Self::NeedsGreatWorkSlots { count, work } => {
                format!("this Great Person requires {count} open {work} Great Work slots")
            }
        }
    }
}

/// What a Great Person leaves on the whole empire for good, and the counter
/// that keeps it.
const LASTING_EFFECTS: [(&str, &str); 26] = [
    ("campus_tourism", "great_person:campus_tourism"),
    (
        "industrial_zone_tourism",
        "great_person:industrial_zone_tourism",
    ),
    ("oil_per_turn", "great_person:oil_per_turn"),
    (
        "strategic_destination_trade_gold",
        "great_person:strategic_destination_trade_gold",
    ),
    (
        "naval_flanking_bonus_pct",
        "great_person:naval_flanking_bonus_pct",
    ),
    (
        "naval_ranged_production_pct",
        "great_person:naval_ranged_production_pct",
    ),
    ("libraries_science", "great_person:library_science"),
    ("universities_science", "great_person:university_science"),
    ("research_labs_science", "great_person:research_lab_science"),
    (
        "space_race_production_pct",
        "great_person:space_race_production_pct",
    ),
    ("workshops_culture", "great_person:workshop_culture"),
    ("factories_production", "great_person:factory_production"),
    ("coal_per_turn", "great_person:coal_per_turn"),
    (
        "naval_raider_production_pct",
        "great_person:naval_raider_production_pct",
    ),
    (
        "industrial_zone_culture_bomb",
        "great_person:industrial_zone_culture_bomb",
    ),
    (
        "land_flanking_bonus_pct",
        "great_person:land_flanking_bonus_pct",
    ),
    ("naval_ocean_access", "great_person:naval_ocean_access"),
    ("naval_sight", "great_person:naval_sight"),
    (
        "naval_combat_strength",
        "great_person:naval_combat_strength",
    ),
    (
        "naval_trade_plunder_pct",
        "great_person:naval_trade_plunder_pct",
    ),
    (
        "war_weariness_reduction_pct",
        "great_person:war_weariness_reduction_pct",
    ),
    (
        "diplomatic_visibility",
        "great_person:diplomatic_visibility",
    ),
    (
        "trade_partner_tourism_pct",
        "great_person:trade_partner_tourism_pct",
    ),
    ("land_unit_heal", "great_person:land_unit_heal"),
    ("artifact_tourism_pct", "great_person:artifact_tourism_pct"),
    // Hundredths of a Gold: the counters are whole numbers.
    (
        "domestic_route_gold_per_specialty_pct",
        "great_person:domestic_route_gold_per_specialty_pct",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct GpMarketCacheKey {
    rules_ptr: usize,
    rules_gp_len: usize,
    retired_state_id: u64,
    offer_costs_state_id: u64,
    world_era: usize,
    speed_scale_bits: u64,
}

struct GpMarketCacheEntry {
    key: GpMarketCacheKey,
    rules_weak: std::sync::Weak<crate::rules::Rules>,
    /// Per GP kind slot (`0..9`): `None` = not computed yet, `Some(None)` = class exhausted,
    /// `Some(Some(id))` = current unretired Great Person id.
    current: [Option<Option<Name>>; 9],
    /// Per GP kind slot (`0..9`): `None` = not computed yet, `Some(None)` = class exhausted,
    /// `Some(Some(cost))` = exact point cost (from `great_person_offer_costs` or market formula).
    offer_cost: [Option<Option<f64>>; 9],
}

thread_local! {
    static GP_MARKET_CACHE: std::cell::RefCell<[Option<GpMarketCacheEntry>; 4]> =
        const { std::cell::RefCell::new([None, None, None, None]) };
}

impl Game {
    #[inline]
    fn gp_market_cache_key(&self) -> GpMarketCacheKey {
        GpMarketCacheKey {
            rules_ptr: std::sync::Arc::as_ptr(&self.rules) as usize,
            rules_gp_len: self.rules.great_people.len(),
            retired_state_id: self.retired_great_people.state_id(),
            offer_costs_state_id: self.great_person_offer_costs.state_id(),
            world_era: self.world_era,
            speed_scale_bits: self.game_speed.scale(100.0).to_bits(),
        }
    }

    #[inline]
    fn with_gp_market_cache_mut<R>(&self, f: impl FnOnce(&mut GpMarketCacheEntry) -> R) -> R {
        let key = self.gp_market_cache_key();
        let rules_ptr = std::sync::Arc::as_ptr(&self.rules);
        GP_MARKET_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|e| e.key == key && std::ptr::eq(e.rules_weak.as_ptr(), rules_ptr))
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return f(slots[0].as_mut().unwrap());
            }
            slots.rotate_right(1);
            slots[0] = Some(GpMarketCacheEntry {
                key,
                rules_weak: std::sync::Arc::downgrade(&self.rules),
                current: [None; 9],
                offer_cost: [None; 9],
            });
            f(slots[0].as_mut().unwrap())
        })
    }

    /// The person of a class on offer: whoever of `people`, listed by era and
    /// then id, has entered the market and is not recruited yet. Where nobody
    /// was drawn, as in a save from before 2026-12-25, the first who still could
    /// be stands in.
    fn person_on_offer(&self, people: &[Name]) -> Option<Name> {
        let costs = &self.great_person_offer_costs;
        let drawn = people.iter().find(|id| {
            costs.contains_key(id.as_str()) && !self.retired_great_people.contains(id.as_str())
        });
        drawn
            .copied()
            .or_else(|| self.next_in_class(people).first().copied())
    }

    /// Who may enter the market next: those left of the earliest era that has
    /// somebody and that the world has not passed. What is left of an era when
    /// the world moves on is never offered, and nobody new comes in the Future
    /// era. All 551 people drawn in six logged games, and 3,239 in the live
    /// ones, came this way (docs/FIDELITY.md, "Who the next Great Person is").
    fn next_in_class(&self, people: &[Name]) -> Vec<Name> {
        let mut left: Vec<Name> = Vec::new();
        for &id in people {
            let Some(spec) = self.rules.great_people.get_interned(id) else {
                continue;
            };
            if spec.era < self.world_era || self.retired_great_people.contains(id.as_str()) {
                continue;
            }
            match left.first() {
                Some(first) if self.rules.great_people[*first].era != spec.era => break,
                _ => left.push(id),
            }
        }
        left
    }

    /// Everybody of a class, by era and then id. The list made at load serves
    /// unless the ruleset was edited since (tests trim it with `retain` or add
    /// to it with `insert`).
    fn great_people_of(&self, kind: &str) -> std::borrow::Cow<'_, [Name]> {
        let rules = &self.rules;
        let lists = &rules.great_people_by_kind;
        let listed = lists.values().map(Vec::len).sum::<usize>();
        let people = lists.get(kind).map_or(&[][..], Vec::as_slice);
        if listed == rules.great_people.len()
            && people
                .iter()
                .all(|id| rules.great_people.get_interned(*id).is_some())
        {
            return people.into();
        }
        let mut people: Vec<Name> = rules
            .great_people
            .iter()
            .filter(|(_, spec)| spec.kind == kind)
            .map(|(id, _)| *id)
            .collect();
        people.sort_by_key_shared(|id| (rules.great_people[*id].era, *id));
        people.into()
    }

    fn current_great_person_with_id(
        &self,
        kind: &str,
    ) -> Option<(Option<Name>, &str, &crate::rules::GreatPersonSpec)> {
        let rules = &self.rules;
        let cached = gp_kind_slot(kind).and_then(|slot| {
            self.with_gp_market_cache_mut(|entry| {
                if let Some(found) = entry.current[slot] {
                    return Some(found);
                }
                let idx = gp_kind_index(rules)?;
                if idx.listed_total != rules.great_people.len() {
                    return None;
                }
                let found = self.person_on_offer(&idx.by_slot[slot]);
                entry.current[slot] = Some(found);
                Some(found)
            })
        });
        let listed = |id: Name| {
            let spec = rules.great_people.get_interned(id)?;
            Some((Some(id), id.as_str(), spec))
        };
        match cached {
            Some(None) => None,
            Some(Some(id)) if rules.great_people.get_interned(id).is_some() => listed(id),
            _ => listed(self.person_on_offer(&self.great_people_of(kind))?),
        }
    }

    pub fn current_great_person(
        &self,
        kind: &str,
    ) -> Option<(&str, &crate::rules::GreatPersonSpec)> {
        self.current_great_person_with_id(kind)
            .map(|(_, id, spec)| (id, spec))
    }

    /// A class can run out through recruitment or the Great Merchant
    /// spent on a Corporation. That retires its cards for every
    /// civilization, including players with no points in the class.
    pub(super) fn retire_great_person(&mut self, id: String, kind: &str) {
        self.retired_great_people.insert(id);
        if self.current_great_person(kind).is_none() {
            self.retire_class_policies(kind);
        }
    }

    /// Revelation can close for its owner before the last religion
    /// slot fills. Stonehenge and a normal recruitment use the same cap.
    pub(super) fn receive_great_prophet(&mut self, pid: usize) {
        self.players[pid].prophet_pending = true;
        self.retire_class_policies("prophet");
        self.send_last_prophet();
    }

    fn retire_class_policies(&mut self, kind: &str) {
        for pid in 0..self.players.len() {
            if self.great_person_class_earnable(pid, kind) {
                continue;
            }
            self.players[pid].policies.retain(|card| {
                self.rules
                    .policies
                    .get(card)
                    .and_then(|policy| policy.requires_great_person)
                    .is_none_or(|required| required != kind)
            });
        }
    }

    /// What a named person asks on entering the market: the price of their era
    /// at the game's speed, and for one `n` eras ahead of the world
    /// `(1 + 0.3 n)^n` times that, rounded down to a multiple of 5 after the
    /// speed. Two offers go without the surcharge: a Prophet, and everybody
    /// while the world is in the Ancient era, so a game opens with its Medieval
    /// Engineer at 60 points Online and its Industrial Musician at 210.
    ///
    /// Read from 240 live games (docs/FIDELITY.md, "What a Great Person costs
    /// ahead of the era"): all 906 offers made ahead of a later world era stood
    /// at this price, 107 Writers, Artists and Musicians among them, and all 31
    /// made in the Ancient era at the bare one.
    pub(crate) fn great_person_market_cost(&self, person: &crate::rules::GreatPersonSpec) -> f64 {
        let ahead = person.era.saturating_sub(self.world_era);
        if ahead == 0 || self.world_era == 0 || person.kind == "prophet" {
            return self.game_speed.scale(person.cost);
        }
        let step = 1.0 + 0.3 * ahead as f64;
        let surcharged = person.cost * step.powi(ahead.try_into().unwrap_or(i32::MAX));
        // The nudge keeps a price that is a whole multiple of 5 from falling
        // to the one below it.
        (self.game_speed.scale(surcharged) / 5.0 + 1e-9).floor() * 5.0
    }

    /// Draw somebody for every class with nobody on offer, and record the price
    /// they enter at. That price stays when the World Era advances. The draw has
    /// a stream of its own, so whom a civilization recruits does not move the
    /// game's other dice.
    pub(super) fn refresh_great_person_offers(&mut self) {
        let kinds: BTreeSet<String> = self
            .rules
            .great_people
            .values()
            .map(|person| person.kind.clone())
            .collect();
        for kind in kinds {
            let people = self.great_people_of(&kind);
            let waiting = people.iter().any(|id| {
                self.great_person_offer_costs.contains_key(id.as_str())
                    && !self.retired_great_people.contains(id.as_str())
            });
            let next = self.next_in_class(&people);
            if waiting || next.is_empty() {
                continue;
            }
            let gone = self.retired_great_people.len() as u64;
            let drawn = next[self.disaster_rng(&kind, gone).below(next.len())];
            let cost = self.great_person_market_cost(&self.rules.great_people[drawn]);
            self.great_person_offer_costs
                .insert(drawn.to_string(), cost);
        }
    }

    /// Put `person` on offer for their class at `cost`, in place of whoever is.
    /// The live game names its own. `None`, and somebody the roster does not
    /// have, price whoever is on offer here.
    pub(crate) fn name_great_person_offer(&mut self, kind: &str, person: Option<&str>, cost: f64) {
        let known = person.filter(|id| {
            let spec = self.rules.great_people.get(*id);
            spec.is_some_and(|spec| spec.kind == kind)
        });
        let id = match known {
            Some(id) => {
                for other in self.great_people_of(kind).into_owned() {
                    if !self.retired_great_people.contains(other.as_str())
                        && self.great_person_offer_costs.contains_key(other.as_str())
                    {
                        self.great_person_offer_costs.remove(other.as_str());
                    }
                }
                if self.retired_great_people.contains(id) {
                    self.retired_great_people.remove(id);
                }
                id.to_string()
            }
            None => match self.current_great_person(kind) {
                Some((id, _)) => id.to_string(),
                None => return,
            },
        };
        self.great_person_offer_costs.insert(id, cost);
    }

    /// Point cost of the named person currently offered in this global
    /// market. The legacy fallback keeps old/modded saves playable when a
    /// ruleset has no named entry for a point type.
    pub fn gp_cost(&self, pid: usize, kind: &str) -> f64 {
        if let Some(slot) = gp_kind_slot(kind) {
            let cached_cost = self.with_gp_market_cache_mut(|entry| entry.offer_cost[slot]);
            if let Some(opt_cost) = cached_cost {
                if let Some(cost) = opt_cost {
                    return cost;
                }
                let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
                return 60.0 * (1u64 << n.min(6) as u64) as f64;
            }
            let resolved = self.current_great_person(kind).map(|(id, person)| {
                if !self.great_person_offer_costs.is_empty() {
                    if let Some(&cost) = self.great_person_offer_costs.get(id) {
                        return cost;
                    }
                }
                self.great_person_market_cost(person)
            });
            let can_cache = gp_kind_index(&self.rules)
                .is_some_and(|idx| idx.listed_total == self.rules.great_people.len());
            if can_cache {
                self.with_gp_market_cache_mut(|entry| {
                    entry.offer_cost[slot] = Some(resolved);
                });
            }
            if let Some(cost) = resolved {
                return cost;
            }
            let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
            return 60.0 * (1u64 << n.min(6) as u64) as f64;
        }
        if let Some((id, person)) = self.current_great_person(kind) {
            if !self.great_person_offer_costs.is_empty() {
                if let Some(&cost) = self.great_person_offer_costs.get(id) {
                    return cost;
                }
            }
            return self.great_person_market_cost(person);
        }
        let n = self.players[pid].gp_claimed.get(kind).copied().unwrap_or(0);
        60.0 * (1u64 << n.min(6) as u64) as f64
    }

    /// Exact Standard-speed patronage quote for the outstanding points.
    /// The fixed fee is charged in addition to the per-point component.
    /// Only whole points already earned lower it: 13,020 live quotes with a
    /// fractional gap all charge the next whole point.
    pub fn great_person_patronage_price(
        &self,
        pid: usize,
        kind: &str,
        currency: &str,
    ) -> Option<f64> {
        if !self.great_person_class_offered_now(pid, kind) {
            return None;
        }
        let cost = if let Some(slot) = gp_kind_slot(kind) {
            let cached_cost = self.with_gp_market_cache_mut(|entry| entry.offer_cost[slot]);
            if let Some(opt_cost) = cached_cost {
                opt_cost?
            } else {
                let (id, person) = self.current_great_person(kind)?;
                let c = if !self.great_person_offer_costs.is_empty() {
                    self.great_person_offer_costs
                        .get(id)
                        .copied()
                        .unwrap_or_else(|| self.great_person_market_cost(person))
                } else {
                    self.great_person_market_cost(person)
                };
                let can_cache = gp_kind_index(&self.rules)
                    .is_some_and(|idx| idx.listed_total == self.rules.great_people.len());
                if can_cache {
                    self.with_gp_market_cache_mut(|entry| {
                        entry.offer_cost[slot] = Some(Some(c));
                    });
                }
                c
            }
        } else {
            let (id, person) = self.current_great_person(kind)?;
            if !self.great_person_offer_costs.is_empty() {
                self.great_person_offer_costs
                    .get(id)
                    .copied()
                    .unwrap_or_else(|| self.great_person_market_cost(person))
            } else {
                self.great_person_market_cost(person)
            }
        };
        let points = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let missing = (cost - points).max(0.0);
        if missing <= f64::EPSILON {
            return None;
        }
        match currency {
            "gold" => Some(200.0 + 15.0 * missing.ceil()),
            "faith" => {
                let discount = if self.cities.player_has_any_wonder(pid) {
                    self.empire_wonder_effect(
                        pid,
                        crate::name!("great_person_faith_patronage_discount_pct"),
                    )
                } else {
                    0.0
                };
                Some((150.0 + 10.0 * missing.ceil()) * (1.0 - discount / 100.0))
            }
            _ => None,
        }
    }

    fn has_foundable_corporation(&self, pid: usize) -> bool {
        if !self.game_mode("monopolies") {
            return false;
        }
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().any(|&cid| {
                self.cities[&cid]
                    .owned_tiles
                    .iter()
                    .any(|&position| self.can_found_corporation(pid, position))
            })
        })
    }

    /// Whether this empire can still recruit a Great Person of `kind`.
    ///
    /// Civilization VI stops paying a class into the bank the moment nobody of
    /// that class is left to earn: a Great Prophet once the empire holds a
    /// religion (or one is pending, or every religion the map allows has been
    /// founded), and any other class once the last named individual anywhere
    /// has been claimed. On a mirrored seat the host's own timeline is the
    /// authority for the latter (`live_great_person_exhausted`); headless
    /// games ask CIVVIS's roster. Two leaders never attract a class at all
    /// ([`Self::leader_never_attracts`]). What such a class earns is not lost — see
    /// [`Self::unused_great_person_faith`].
    pub fn great_person_class_earnable(&self, pid: usize, kind: &str) -> bool {
        if self.leader_never_attracts(pid, kind) {
            return false;
        }
        if kind == "prophet" {
            let player = &self.players[pid];
            if player.religion.is_some() || player.prophet_pending {
                return false;
            }
            let claimed = self.religions_founded()
                + self
                    .players
                    .iter()
                    .filter(|player| player.prophet_pending)
                    .count();
            return claimed < self.max_religions();
        }
        if let Some(exhausted) = self.players[pid].live_great_person_exhausted.as_ref() {
            return !exhausted.contains(kind);
        }
        self.current_great_person(kind).is_some()
    }

    /// Faith Civilization VI grants each turn for Great Person points nobody
    /// can spend: every point per turn of a class this empire can no longer
    /// earn (`great_person_class_earnable`) becomes one Faith, the engine's
    /// `GetFaithFromUnusedGreatPeoplePoints`. Measured on the live Settler
    /// seat across seven games: after the last Great Scientist was claimed the
    /// balance grew by the Campus points to the point (ratio 0.97–1.10, run
    /// civvis-20260816T123936Z t219–239: 23–60 a turn, more than every city
    /// together), and a Holy Site's Prophet points arrive as Faith from the
    /// turn the empire has a religion or the map runs out of them. Zero under
    /// Anarchy, when the empire collects no Faith at all.
    pub fn unused_great_person_faith(&self, pid: usize) -> f64 {
        if self.players[pid].is_minor || self.in_anarchy(pid) {
            return 0.0;
        }
        let (earn_slots, earn_present, earn_extra) = self.great_person_points_per_turn_slots(pid);
        let mut total = 0.0;
        for slot in 0..9 {
            if earn_present[slot] && !self.great_person_class_earnable(pid, GP_KIND_NAMES[slot]) {
                total += earn_slots[slot].max(0.0);
            }
        }
        for (kind, points) in earn_extra {
            if !self.great_person_class_earnable(pid, &kind) {
                total += points.max(0.0);
            }
        }
        total
    }

    /// Great Person points this empire earns per turn, by class, after every
    /// multiplier (Governor, government, World Congress Patronage) — the
    /// figure Civilization VI's `GetPointsPerTurn` reports. Pure: what
    /// `process_great_people` banks each turn, readable without a turn.
    pub fn great_person_points_per_turn(&self, pid: usize) -> BTreeMap<String, f64> {
        let mut earn: BTreeMap<String, f64> = BTreeMap::new();
        if self.players[pid].is_minor {
            return earn;
        }
        let (earn_slots, earn_present, earn_extra) = self.great_person_points_per_turn_slots(pid);
        for slot in 0..9 {
            if earn_present[slot] {
                earn.insert(GP_KIND_NAMES[slot].to_string(), earn_slots[slot]);
            }
        }
        for (kind, amount) in earn_extra {
            earn.insert(kind, amount);
        }
        earn
    }

    /// The Oracle has one row for each district, with one class each: the
    /// Theater Square's is `ORACLE_GREATWRITERPOINTS`, not its Artist or
    /// Musician.
    fn oracle_adds_to(&self, district: Name, kind: &str) -> bool {
        matches!(
            (self.district_family(district).as_str(), kind),
            ("campus", "scientist")
                | ("commercial_hub", "merchant")
                | ("encampment", "general")
                | ("harbor", "admiral")
                | ("holy_site", "prophet")
                | ("industrial_zone", "engineer")
                | ("theater_square", "writer")
        )
    }

    fn great_person_points_per_turn_slots(
        &self,
        pid: usize,
    ) -> ([f64; 9], [bool; 9], Vec<(String, f64)>) {
        let mut earn_slots = [0.0_f64; 9];
        let mut earn_present = [false; 9];
        let mut earn_extra: Vec<(String, f64)> = Vec::new();
        let player = &self.players[pid];
        if player.is_minor {
            return (earn_slots, earn_present, earn_extra);
        }

        let monopolies = !self.game_modes.is_empty() && self.game_mode("monopolies");
        let industry_name = crate::name!("industry");
        let oracle_name = crate::name!("oracle");
        let lavra_name = crate::name!("lavra");
        let shrine_name = crate::name!("shrine");
        let temple_name = crate::name!("temple");
        let holy_site_name = crate::name!("holy_site");
        let great_people_pct_name = crate::name!("great_people_pct");
        let scottish_sci = self.civ_effect(pid, crate::name!("happy_campus_scientist_gpp"));
        let scottish_eng = self.civ_effect(pid, crate::name!("happy_industrial_engineer_gpp"));
        let has_scottish = scottish_sci != 0.0 || scottish_eng != 0.0;
        let has_stockholm_or_bologna = self.player_can_have_cs_bonus(pid)
            && self.city_yield_cs_bonus_mask(
                pid,
                super::city::CS_BONUS_STOCKHOLM | super::city::CS_BONUS_BOLOGNA,
            ) != 0;
        let has_cultural_alliance = !self.routes.is_empty()
            && !player.alliances.is_empty()
            && player.alliances.values().any(|alliance| {
                alliance.ends > self.turn && alliance.kind == "cultural" && alliance.level >= 2
            });
        let trace_policy_reads = self.query_memo.policy_reads_on.get();
        let has_policies = !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || trace_policy_reads;
        let fast_policies_ok =
            has_policies && player.attached_modifiers.is_empty() && !trace_policy_reads;
        let has_governors = !player.governor_roster.is_empty();
        let prize = self.prize_points(pid);
        let oracle_district_gpp = if self.cities.player_has_any_wonder(pid) {
            self.rules
                .wonders
                .get_interned(oracle_name)
                .and_then(|w| w.effects.get("city_district_gpp").copied())
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let mut bldg_policy_cache: [Option<f64>; GP_BLDG_POLICY_COUNT] =
            [None; GP_BLDG_POLICY_COUNT];
        let mut fast_policy_slot_totals: Option<[f64; 9]> = None;
        let mut fast_policy_pct: Option<f64> = None;

        let gp_idx = gp_kind_index(&self.rules);
        if let Some(idx) = gp_idx {
            if fast_policies_ok {
                let mut slot_totals = [0.0f64; 9];
                let mut bldg_totals = [0.0f64; GP_BLDG_POLICY_COUNT];
                let mut pct_total = 0.0f64;
                if player.anarchy_turns == 0 {
                    for &card in &player.policies {
                        if let Some(pinfo) = idx.policy(card) {
                            if pinfo.has_gpp_slots {
                                for (tot, &delta) in slot_totals.iter_mut().zip(&pinfo.gpp_slots) {
                                    *tot += delta;
                                }
                            }
                            if pinfo.bldg_len > 0 {
                                let start = pinfo.bldg_start as usize;
                                for &(pidx, val) in
                                    &idx.policy_bldg_entries[start..start + pinfo.bldg_len as usize]
                                {
                                    bldg_totals[pidx as usize] += val;
                                }
                            }
                            pct_total += pinfo.great_people_pct;
                        }
                    }
                }
                fast_policy_slot_totals = Some(slot_totals);
                fast_policy_pct = Some(pct_total);
                for i in 0..GP_BLDG_POLICY_COUNT {
                    bldg_policy_cache[i] = Some(bldg_totals[i]);
                }
            }
        }
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                if c.districts.is_empty()
                    && c.buildings.is_empty()
                    && c.wonders.is_empty()
                    && !monopolies
                {
                    continue;
                }
                let mut city_slots = [0.0_f64; 9];
                let mut city_present = [false; 9];
                let mut city_extra: Vec<(String, f64)> = Vec::new();
                let mut add_city = |slot: Option<usize>, kind: &str, amount: f64| {
                    if let Some(slot) = slot.or_else(|| gp_kind_slot(kind)) {
                        city_present[slot] = true;
                        city_slots[slot] += amount;
                    } else if let Some((_, v)) = city_extra.iter_mut().find(|(k, _)| k == kind) {
                        *v += amount;
                    } else {
                        city_extra.push((kind.to_string(), amount));
                    }
                };
                // `EFFECT_ADJUST_GREAT_PERSON_POINTS` adds to the empire's own
                // total, which this city's Governor does not multiply, though
                // it is this city's building that earns it.
                let mut add_empire = |slot: usize, amount: f64| {
                    earn_present[slot] = true;
                    earn_slots[slot] += amount;
                };
                if let Some(prize) = prize {
                    for (slot, earned) in self.city_prize_points(prize, c) {
                        // Taxis is a district's row, the Nobel Prize an empire's.
                        match prize {
                            _ if !earned => {}
                            PrizePoints::Taxis => add_city(Some(slot), "", 1.0),
                            PrizePoints::Nobel => add_empire(slot, 1.0),
                        }
                    }
                }
                if monopolies {
                    let industry_gpp = self.rules.improvements[industry_name]
                        .effects
                        .get("great_merchant_points")
                        .copied()
                        .unwrap_or(0.0);
                    let tiles = self.map.tiles.values().as_slice();
                    for &position in &c.owned_tiles {
                        let tile = self
                            .map
                            .tiles
                            .index_of(position)
                            .map(|i| &tiles[i])
                            .unwrap_or_else(|| &self.map.tiles[&position]);
                        if !tile.pillaged && tile.improvement == Some(industry_name) {
                            add_city(Some(4), "", industry_gpp);
                        }
                    }
                }
                let scottish_happiness = if has_scottish && !c.districts.is_empty() {
                    self.scottish_enlightenment_happiness_scale(c)
                } else {
                    0.0
                };
                let mut cultural_alliance_route: Option<bool> = None;
                let has_oracle = !c.wonders.is_empty() && c.wonders.contains_key(&oracle_name);
                // Track active district families once during the district walk so the
                // building pass below checks `building_district_is_active` in O(1) without
                // re-walking `c.districts` / `c.defending_districts` / `self.map.tiles`.
                let mut active_fams = SmallList::<Name, 16>::new(holy_site_name);
                let record_active_fams = gp_idx.is_some() && !c.buildings.is_empty();
                for (d, position) in &c.districts {
                    if !self.district_is_active(c, d, *position) {
                        continue;
                    }
                    let dinfo_opt = gp_idx.and_then(|idx| idx.district(*d));
                    if record_active_fams {
                        let dfam =
                            dinfo_opt.map_or_else(|| self.district_family(*d), |di| di.family);
                        active_fams.push_new(dfam);
                    }
                    if let (Some(idx), Some(dinfo)) = (gp_idx, dinfo_opt) {
                        if dinfo.gpp_len > 0 {
                            let start = dinfo.gpp_start as usize;
                            for &(slot, kind, points) in
                                &idx.gpp_entries[start..start + dinfo.gpp_len as usize]
                            {
                                let slot_opt = (slot < 9).then_some(slot as usize);
                                add_city(slot_opt, kind.as_str(), points);
                                let cultural_route = if !has_cultural_alliance {
                                    false
                                } else {
                                    *cultural_alliance_route.get_or_insert_with(|| {
                                        self.routes.iter().any(|route| {
                                            route.origin == c.id
                                                && self.cities.get(&route.dest).is_some_and(
                                                    |destination| {
                                                        self.alliance_with(pid, destination.owner)
                                                            .is_some_and(|alliance| {
                                                                alliance.kind == "cultural"
                                                                    && alliance.level >= 2
                                                            })
                                                    },
                                                )
                                        })
                                    })
                                };
                                if cultural_route {
                                    add_city(slot_opt, kind.as_str(), 1.0);
                                }
                                if has_oracle && self.oracle_adds_to(*d, kind.as_str()) {
                                    add_city(slot_opt, kind.as_str(), oracle_district_gpp);
                                }
                            }
                        }
                    } else {
                        let d_gpp = &self.rules.districts[d].great_person_points;
                        if !d_gpp.is_empty() {
                            for (kind, points) in d_gpp {
                                add_city(None, kind.as_str(), *points);
                                let cultural_route = if !has_cultural_alliance {
                                    false
                                } else {
                                    *cultural_alliance_route.get_or_insert_with(|| {
                                        self.routes.iter().any(|route| {
                                            route.origin == c.id
                                                && self.cities.get(&route.dest).is_some_and(
                                                    |destination| {
                                                        self.alliance_with(pid, destination.owner)
                                                            .is_some_and(|alliance| {
                                                                alliance.kind == "cultural"
                                                                    && alliance.level >= 2
                                                            })
                                                    },
                                                )
                                        })
                                    })
                                };
                                if cultural_route {
                                    add_city(None, kind.as_str(), 1.0);
                                }
                                if has_oracle && self.oracle_adds_to(*d, kind.as_str()) {
                                    add_city(None, kind.as_str(), oracle_district_gpp);
                                }
                            }
                        }
                    }
                    if scottish_happiness != 0.0 {
                        match d.as_str() {
                            "campus" => add_city(Some(7), "", scottish_happiness * scottish_sci),
                            "industrial_zone" => {
                                add_city(Some(2), "", scottish_happiness * scottish_eng)
                            }
                            _ => {}
                        }
                    }
                    if has_stockholm_or_bologna && !c.buildings.is_empty() {
                        let has_pillaged = !c.pillaged_buildings.is_empty();
                        let has_active_building = if let Some(idx) = gp_idx {
                            let dfam =
                                dinfo_opt.map_or_else(|| self.district_family(*d), |di| di.family);
                            c.buildings.iter().any(|&building| {
                                !(has_pillaged && c.pillaged_buildings.contains(&building))
                                    && idx.building(building).and_then(|bi| bi.district_family)
                                        == Some(dfam)
                            })
                        } else {
                            c.buildings.iter().any(|building| {
                                !(has_pillaged && c.pillaged_buildings.contains(building))
                                    && self.rules.buildings.get(building).is_some_and(|spec| {
                                        spec.district.is_some_and(|family| {
                                            self.district_is_family(d, family)
                                        })
                                    })
                            })
                        };
                        if has_active_building {
                            if let Some(dinfo) = dinfo_opt {
                                let mut mask = dinfo.stockholm_mask;
                                while mask != 0 {
                                    let slot = mask.trailing_zeros() as usize;
                                    mask &= mask - 1;
                                    add_empire(slot, 1.0);
                                }
                            } else {
                                let dfam = self.district_family(*d);
                                let kinds: &[usize] = match dfam.as_str() {
                                    "encampment" => &[3],
                                    "harbor" => &[0],
                                    "campus" => &[7],
                                    "holy_site" => &[6],
                                    "theater_square" => &[8, 1, 5],
                                    "industrial_zone" => &[2],
                                    "commercial_hub" => &[4],
                                    _ => &[],
                                };
                                for &slot in kinds {
                                    add_empire(slot, 1.0);
                                }
                            }
                        }
                    }
                    if *d == lavra_name {
                        if self.city_has_active_building_family(c, shrine_name) {
                            add_empire(8, 1.0);
                        }
                        if self.city_has_active_building_family(c, temple_name) {
                            add_empire(1, 1.0);
                        }
                        let has_worship_building = c.buildings.iter().any(|building| {
                            !c.pillaged_buildings.contains(building)
                                && self.building_district_is_active(c, building)
                                && self.rules.buildings.get(building).is_some_and(|spec| {
                                    spec.district == Some(holy_site_name)
                                        && spec.requires.iter().any(|required| required == "temple")
                                })
                        });
                        if has_worship_building {
                            add_empire(5, 1.0);
                        }
                    }
                }
                if !c.buildings.is_empty() {
                    let has_pillaged = !c.pillaged_buildings.is_empty();
                    if let Some(idx) = gp_idx {
                        for &b in &c.buildings {
                            let Some(binfo) = idx.building(b) else {
                                continue;
                            };
                            let pinfo = if has_policies && binfo.policy_idx_plus1 != 0 {
                                Some((binfo.policy_idx_plus1 - 1, binfo.policy_gp_slot))
                            } else {
                                None
                            };
                            if binfo.gpp_len == 0 && pinfo.is_none() {
                                continue;
                            }
                            if has_pillaged && c.pillaged_buildings.contains(&b) {
                                continue;
                            }
                            if let Some(req_fam) = binfo.district_family {
                                if !active_fams.contains(&req_fam) {
                                    continue;
                                }
                            }
                            if binfo.gpp_len > 0 {
                                let start = binfo.gpp_start as usize;
                                for &(slot, kind, points) in
                                    &idx.gpp_entries[start..start + binfo.gpp_len as usize]
                                {
                                    add_city(
                                        (slot < 9).then_some(slot as usize),
                                        kind.as_str(),
                                        points,
                                    );
                                }
                            }
                            if let Some((pidx, slot)) = pinfo {
                                let amount =
                                    *bldg_policy_cache[pidx as usize].get_or_insert_with(|| {
                                        self.policy_effect(
                                            pid,
                                            gp_building_policy_effect_name(pidx as usize),
                                        )
                                    });
                                if amount != 0.0 {
                                    add_empire(slot as usize, amount);
                                }
                            }
                        }
                    } else {
                        for b in &c.buildings {
                            let b_gpp = &self.rules.buildings[b].great_person_points;
                            let pinfo = if has_policies {
                                gp_building_policy_info(b.as_str())
                            } else {
                                None
                            };
                            if b_gpp.is_empty() && pinfo.is_none() {
                                continue;
                            }
                            if (has_pillaged && c.pillaged_buildings.contains(b))
                                || !self.building_district_is_active(c, b)
                            {
                                continue;
                            }
                            for (kind, points) in b_gpp {
                                add_city(None, kind.as_str(), *points);
                            }
                            if let Some((pidx, slot)) = pinfo {
                                let amount =
                                    *bldg_policy_cache[pidx as usize].get_or_insert_with(|| {
                                        self.policy_effect(
                                            pid,
                                            gp_building_policy_effect_name(pidx as usize),
                                        )
                                    });
                                if amount != 0.0 {
                                    add_empire(slot as usize, amount);
                                }
                            }
                        }
                    }
                }
                if !c.wonders.is_empty() {
                    if let Some(idx) = gp_idx {
                        for &wonder in c.wonders.keys() {
                            let (start, len) = idx.wonder_gpp(wonder);
                            if len > 0 {
                                for &(slot, kind, points) in
                                    &idx.gpp_entries[start as usize..(start + len) as usize]
                                {
                                    add_city(
                                        (slot < 9).then_some(slot as usize),
                                        kind.as_str(),
                                        points,
                                    );
                                }
                            }
                        }
                    } else {
                        for wonder in c.wonders.keys() {
                            for (kind, points) in &self.rules.wonders[wonder].great_person_points {
                                add_city(None, kind.as_str(), *points);
                            }
                        }
                    }
                }
                let any_city_gpp =
                    city_present.iter().any(|&present| present) || !city_extra.is_empty();
                if !any_city_gpp {
                    continue;
                }
                let city_multiplier = if has_governors {
                    1.0 + self.governor_effect(pid, c.id, great_people_pct_name) / 100.0
                } else {
                    1.0
                };
                for slot in 0..9 {
                    if city_present[slot] {
                        earn_present[slot] = true;
                        earn_slots[slot] += city_slots[slot] * city_multiplier;
                    }
                }
                for (kind, amount) in city_extra {
                    let scaled = amount * city_multiplier;
                    if let Some((_, v)) = earn_extra.iter_mut().find(|(k, _)| *k == kind) {
                        *v += scaled;
                    } else {
                        earn_extra.push((kind, scaled));
                    }
                }
            }
        });
        let mut add_total_slot = |slot: usize, amount: f64| {
            earn_present[slot] = true;
            earn_slots[slot] += amount;
        };
        if has_policies {
            if let Some(totals) = fast_policy_slot_totals {
                for (slot, &amount) in totals.iter().enumerate() {
                    if amount != 0.0 {
                        add_total_slot(slot, amount);
                    }
                }
            } else {
                for (slot, effect) in [
                    (3usize, crate::name!("gpp_general")),
                    (0, crate::name!("gpp_admiral")),
                    (7, crate::name!("gpp_scientist")),
                    (6, crate::name!("gpp_prophet")),
                    (8, crate::name!("gpp_writer")),
                    (1, crate::name!("gpp_artist")),
                    (2, crate::name!("gpp_engineer")),
                    (4, crate::name!("gpp_merchant")),
                    (5, crate::name!("gpp_musician")),
                ] {
                    let amount = self.policy_effect(pid, effect);
                    if amount != 0.0 {
                        add_total_slot(slot, amount);
                    }
                }
            }
        }
        // Exodus of the Evangelists' Golden Age half:
        // COMMEMORATION_RELIGIOUS_GA_GREAT_PROPHET_POINTS, +4 Great Prophet
        // points per turn at the player level. Live Rome (run
        // civvis-20260816T223457Z, t66) earned 8.04 Prophet points a turn
        // from a Holy Site, Shrine and Temple under Classical Republic —
        // (3 + 4) × 1.15 — where the model made 3.45; and with the Prophet
        // class exhausted the four became "+8 from excess Great Person
        // points" of Faith the model was short by.
        if !player.dedications.is_empty()
            && self.dedication_active(pid, "exodus_of_the_evangelists")
        {
            add_total_slot(6, 4.0);
        }
        // `GREAT_GENERAL_ZHANGYE` and `GREAT_MERCHANT_ZHANGYE`.
        let zhangye = self.zhangye_danxia_points(pid);
        if zhangye > 0.0 {
            add_total_slot(3, zhangye);
            add_total_slot(4, zhangye);
        }
        let divine_spark = if player.pantheon.is_some() {
            self.pantheon_effect(pid, crate::name!("district_gpp"))
        } else {
            0.0
        };
        if divine_spark > 0.0 {
            let campus_name = crate::name!("campus");
            let library_name = crate::name!("library");
            let theater_name = crate::name!("theater_square");
            let amphitheater_name = crate::name!("amphitheater");
            self.cities.with_ids_for_owner(pid, |cids| {
                for &cid in cids {
                    let c = &self.cities[&cid];
                    if c.districts.is_empty() {
                        continue;
                    }
                    for (district, building, slot) in [
                        (campus_name, Some(library_name), 7usize),
                        (holy_site_name, None, 6),
                        (theater_name, Some(amphitheater_name), 8),
                    ] {
                        if self.city_has_active_district_family(c, district)
                            && building.is_none_or(|building| {
                                self.city_has_active_building_family(c, building)
                            })
                        {
                            // The Prophet's row is the Holy Site's, so the
                            // Governor multiplies it; the other two are the
                            // empire's.
                            let city_multiplier = if has_governors && building.is_none() {
                                1.0 + self.governor_effect(pid, c.id, great_people_pct_name) / 100.0
                            } else {
                                1.0
                            };
                            add_total_slot(slot, divine_spark * city_multiplier);
                        }
                    }
                }
            });
        }
        let policy_pct = if let Some(pct) = fast_policy_pct {
            pct
        } else if has_policies {
            self.policy_effect(pid, great_people_pct_name)
        } else {
            0.0
        };
        let mult = 1.0 + (self.gov_effects(pid).great_people_pct + policy_pct) / 100.0;
        let has_congress = !self.active_congress_effects.is_empty();
        for slot in 0..9 {
            if earn_present[slot] {
                let kind = GP_KIND_NAMES[slot];
                let congress_mult = if !has_congress {
                    1.0
                } else if self.congress_effect_active("patronage", "A", kind) {
                    2.0
                } else if self.congress_effect_active("patronage", "B", kind) {
                    0.0
                } else {
                    1.0
                };
                let leader_mult = mult + self.leader_great_person_pct(pid, kind) / 100.0;
                earn_slots[slot] *= leader_mult * congress_mult;
            }
        }
        for (t, amt) in earn_extra.iter_mut() {
            let congress_mult = if !has_congress {
                1.0
            } else if self.congress_effect_active("patronage", "A", t) {
                2.0
            } else if self.congress_effect_active("patronage", "B", t) {
                0.0
            } else {
                1.0
            };
            *amt *= mult * congress_mult;
        }
        (earn_slots, earn_present, earn_extra)
    }

    /// Accrue great person points and auto-claim on reaching the threshold
    /// (simplified: generic named-less great people with instant effects).
    ///
    /// Points of a class the empire can no longer earn still land in the
    /// bank — Firaxis's `GetPointsTotal` keeps counting them (773 Scientist
    /// points banked against a 660 cost, twenty turns after the last
    /// Scientist was claimed) — and are paid out again as Faith, one for one,
    /// which is where a late-game empire's Faith actually comes from
    /// (`unused_great_person_faith`).
    pub(super) fn process_great_people(&mut self, pid: usize) {
        if self.players[pid].is_minor {
            return;
        }
        self.send_waiting_great_people(pid);
        self.comandantes_retire(pid);
        let earn = self.great_person_points_per_turn(pid);
        let anarchy = self.in_anarchy(pid);
        // The World's Fair scores the points as they are generated, not the
        // people they eventually buy. Points that pay out as Faith because the
        // class has run dry were still generated, and Firaxis' `FromGreatPerson`
        // rows do not ask where they went.
        let generated: f64 = earn.values().map(|amount| amount.max(0.0)).sum();
        for (t, amt) in earn {
            if !anarchy && !self.great_person_class_earnable(pid, &t) {
                self.players[pid].faith += amt.max(0.0);
            }
            *self.players[pid].gpp.entry(t).or_insert(0.0) += amt;
        }
        self.score_great_person_point_competition(pid, generated);
        let due: Vec<String> = self.players[pid]
            .gpp
            .iter()
            .filter(|(t, _)| self.great_person_class_offered_now(pid, t))
            .filter(|(t, _)| self.great_person_class_earnable(pid, t))
            .filter(|(t, pts)| **pts >= self.gp_cost(pid, t))
            .map(|(t, _)| t.clone())
            .collect();
        for t in due {
            // A ready Great Merchant may be retired either for their named
            // effect or to found a Corporation. Preserve that player choice
            // instead of auto-activating the Merchant at turn start.
            if t == "merchant" && self.has_foundable_corporation(pid) {
                continue;
            }
            if self.current_great_person(&t).is_some_and(|(_, person)| {
                person.effects.contains_key("wonder_production") && !self.has_queued_wonder(pid)
            }) {
                continue;
            }
            let _ = self.claim_great_person(pid, &t, None);
        }
    }

    fn has_queued_wonder(&self, pid: usize) -> bool {
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .any(|cid| matches!(self.cities[cid].queue.first(), Some(Item::Wonder { .. })))
        })
    }

    fn has_great_person_district(&self, pid: usize, family: impl AsName) -> bool {
        let family = family.as_name();
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .any(|cid| self.city_has_active_district_family(&self.cities[cid], family))
        })
    }

    /// A live bridge may know that Firaxis's named offer has a prerequisite
    /// CIVVIS's current generic person does not. For example, a Campus empire
    /// can model a Scientist as usable while the host is actually offering
    /// Hildegard of Bingen, who cannot activate without a Holy Site.
    ///
    /// This is deliberately player-local and defaults empty: ordinary games,
    /// saved games, and the frozen tournament anchor retain their historical
    /// offer model unless an authoritative host export supplies a blocker.
    pub fn live_great_person_offer_blocker(&self, pid: usize, kind: &str) -> Option<&str> {
        self.players[pid]
            .live_great_person_offer_blockers
            .get(kind)
            .map(String::as_str)
    }

    /// The normalized named individual presently offered by the host for a
    /// Great Person class. Unlike [`Self::current_great_person`], this is
    /// host authority rather than CIVVIS's native roster, so an AI can value
    /// the actual effect before deciding whether a project race is worthwhile.
    pub fn live_great_person_offer_individual(&self, pid: usize, kind: &str) -> Option<&str> {
        self.players[pid]
            .live_great_person_offer_individuals
            .get(kind)
            .map(String::as_str)
    }

    /// Whether this class is presently recruitable on the host's Great People
    /// screen. The live set is intentionally narrower than
    /// [`Self::great_person_class_earnable`]: a class can have someone later
    /// in Firaxis's timeline without being today's offer. Native and older
    /// mirrored boards retain the historical roster because they leave the
    /// set as `None`.
    pub fn great_person_class_offered_now(&self, pid: usize, kind: &str) -> bool {
        self.players[pid]
            .live_great_person_offers
            .as_ref()
            .is_none_or(|offers| offers.contains(kind))
    }

    /// Why this Great Person cannot be claimed right now, if they cannot.
    /// The reasons are written for a person to read: the observation hands
    /// them to the client so a card with enough points but no Recruit button
    /// can say what is missing instead of looking broken.
    pub(crate) fn great_person_blocker(&self, pid: usize, kind: &str) -> Option<String> {
        let (gp_id, _, spec) = self.current_great_person_with_id(kind)?;
        self.validate_great_person_activation_status(pid, kind, gp_id, spec)
            .err()
            .map(GpActivationBlocker::into_message)
    }

    pub(super) fn validate_great_person_activation(
        &self,
        pid: usize,
        kind: &str,
        spec: &crate::rules::GreatPersonSpec,
    ) -> Result<(), String> {
        self.validate_great_person_activation_status(pid, kind, None, spec)
            .map_err(GpActivationBlocker::into_message)
    }

    fn validate_great_person_activation_status<'a>(
        &'a self,
        pid: usize,
        kind: &str,
        gp_id: Option<Name>,
        spec: &crate::rules::GreatPersonSpec,
    ) -> Result<(), GpActivationBlocker<'a>> {
        if let Some(blocker) = self.live_great_person_offer_blocker(pid, kind) {
            return Err(GpActivationBlocker::Live(blocker));
        }
        if self.leader_never_attracts(pid, kind) {
            return Err(GpActivationBlocker::LeaderNeverAttracts);
        }
        // The live named offer is authoritative. Its exported blocker above
        // carries the host's actual district requirement; applying CIVVIS's
        // locally-current *different* person afterward can invent a false
        // Wonder, Campus, or Industrial Zone gate. Native/older boards keep
        // the complete local activation model.
        let live_named_offer = self.live_great_person_offer_individual(pid, kind).is_some();
        // Where a person with gifts may retire is written with the gifts and
        // replaces the class-wide Campus and Industrial Zone rules.
        let gifts = spec.gifts.as_deref().filter(|_| !live_named_offer);
        // One who can wait for a district is recruited without it.
        if let Some(district) = gifts
            .filter(|gifts| gifts.errand.is_none())
            .and_then(|gifts| gifts.district)
        {
            if !self.has_great_person_district(pid, district) {
                return Err(GpActivationBlocker::NeedsDistrict(district));
            }
        }
        // An Admiral's ship appears on the open water they stand on.
        if kind == "admiral"
            && gifts.is_some_and(|gifts| gifts.unit.is_some() || gifts.unit_class.is_some())
            && self.cities_to_muster_in(pid, kind).is_empty()
        {
            return Err(GpActivationBlocker::NeedsPort);
        }
        let class_district = !live_named_offer && gifts.is_none();
        let reqs = if live_named_offer || spec.effects.is_empty() {
            GpActivationReqs::default()
        } else if let Some(id) = gp_id {
            if let Some(idx) = gp_kind_index(&self.rules) {
                if idx.listed_total == self.rules.great_people.len() {
                    idx.activation_reqs(id)
                } else {
                    GpActivationReqs::from_effects(&spec.effects)
                }
            } else {
                GpActivationReqs::from_effects(&spec.effects)
            }
        } else {
            GpActivationReqs::from_effects(&spec.effects)
        };
        let has_wonder_prod = (reqs.flags & GP_REQ_WONDER_PROD) != 0;
        let has_campus_tourism = (reqs.flags & GP_REQ_CAMPUS_TOURISM) != 0;
        let has_iz_tourism = (reqs.flags & GP_REQ_IZ_TOURISM) != 0;
        let has_trade_city_req = (reqs.flags & GP_REQ_TRADE_CITY) != 0;
        let has_land_promo = (reqs.flags & GP_REQ_LAND_PROMO) != 0;
        let needs_spaceport = (reqs.flags & GP_REQ_SPACEPORT) != 0;
        if needs_spaceport && !self.has_great_person_district(pid, crate::name!("spaceport")) {
            return Err(GpActivationBlocker::NeedsSpaceport);
        }
        if class_district
            && !needs_spaceport
            && kind == "scientist"
            && !self.has_great_person_district(pid, crate::name!("campus"))
        {
            return Err(GpActivationBlocker::NeedsCampus("Scientist"));
        }
        if class_district
            && !needs_spaceport
            && kind == "engineer"
            && !has_wonder_prod
            && !self.has_great_person_district(pid, crate::name!("industrial_zone"))
        {
            return Err(GpActivationBlocker::NeedsIndustrialZone("Engineer"));
        }
        if !live_named_offer && kind == "merchant" {
            if has_campus_tourism && !self.has_great_person_district(pid, crate::name!("campus")) {
                return Err(GpActivationBlocker::NeedsCampus("Merchant"));
            }
            if has_iz_tourism
                && !self.has_great_person_district(pid, crate::name!("industrial_zone"))
            {
                return Err(GpActivationBlocker::NeedsIndustrialZone("Merchant"));
            }
        }
        if kind == "prophet" {
            if self.players[pid].religion.is_some() || self.players[pid].prophet_pending {
                return Err(GpActivationBlocker::AlreadyAttractedProphet);
            }
            let claimed = self.religions_founded()
                + self
                    .players
                    .iter()
                    .filter(|player| player.prophet_pending)
                    .count();
            if claimed >= self.max_religions() {
                return Err(GpActivationBlocker::NoReligionsLeft);
            }
            let has_site = self.has_great_person_district(pid, crate::name!("holy_site"))
                || (self.cities.player_has_any_wonder(pid)
                    && self.cities.with_ids_for_owner(pid, |cids| {
                        let stonehenge = crate::name!("stonehenge");
                        cids.iter()
                            .any(|cid| self.cities[cid].wonders.contains_key(&stonehenge))
                    }));
            if !has_site {
                return Err(GpActivationBlocker::NeedsHolySiteOrStonehenge);
            }
        }
        if !live_named_offer && has_wonder_prod && !self.has_queued_wonder(pid) {
            return Err(GpActivationBlocker::NeedsQueuedWonder);
        }
        if !live_named_offer && has_trade_city_req {
            let district = if kind == "admiral" {
                crate::name!("harbor")
            } else {
                crate::name!("commercial_hub")
            };
            if !self.has_great_person_district(pid, district) {
                return Err(GpActivationBlocker::NeedsTradeCity {
                    is_admiral: kind == "admiral",
                });
            }
        }
        if !live_named_offer
            && has_land_promo
            && self.great_person_promotion_unit(pid, false).is_none()
        {
            return Err(GpActivationBlocker::NeedsPromotableLandUnit);
        }
        if (reqs.flags & GP_REQ_NAVAL_PROMO) != 0
            && self.great_person_promotion_unit(pid, true).is_none()
        {
            return Err(GpActivationBlocker::NeedsPromotableSeaUnit);
        }
        if (reqs.flags & GP_REQ_SPACE_PROJECT) != 0 && self.space_race_city(pid).is_none() {
            return Err(GpActivationBlocker::NeedsSpaceRaceProject);
        }
        if !live_named_offer {
            if (reqs.flags & GP_REQ_LAND_FORMATION) != 0
                && !self.has_great_person_formation_unit(pid, reqs.land_formation, false)
            {
                return Err(GpActivationBlocker::NeedsLandFormationUnit);
            }
            if (reqs.flags & GP_REQ_NAVAL_FORMATION) != 0
                && !self.has_great_person_formation_unit(pid, reqs.naval_formation, true)
            {
                return Err(GpActivationBlocker::NeedsSeaFormationUnit);
            }
        }
        if !live_named_offer {
            for (count, work) in [
                (reqs.gw_writing as usize, "writing"),
                (reqs.gw_art as usize, "art"),
                (reqs.gw_music as usize, "music"),
                (reqs.gw_relic as usize, "relic"),
            ] {
                if count > 0 && !self.can_house_great_works(pid, work, count) {
                    return Err(GpActivationBlocker::NeedsGreatWorkSlots { count, work });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn can_activate_current_great_person(&self, pid: usize, kind: &str) -> bool {
        self.current_great_person_with_id(kind)
            .is_some_and(|(gp_id, _, spec)| {
                self.validate_great_person_activation_status(pid, kind, gp_id, spec)
                    .is_ok()
            })
    }

    pub(super) fn claim_great_person(
        &mut self,
        pid: usize,
        kind: &str,
        patronage: Option<&str>,
    ) -> Result<(), String> {
        if !self.great_person_class_offered_now(pid, kind) {
            return Err("Great Person class is not currently offered by the live game".into());
        }
        let (id, spec) = self
            .current_great_person(kind)
            .map(|(id, spec)| (id.to_string(), spec.clone()))
            .ok_or_else(|| "no Great Person of that type is currently available".to_string())?;
        self.validate_great_person_activation(pid, kind, &spec)?;
        let points = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
        let cost = self.gp_cost(pid, kind);
        let missing = (cost - points).max(0.0);
        match patronage {
            None if missing > 0.0 => return Err("not enough Great Person points".into()),
            Some("gold") => {
                let price = self
                    .great_person_patronage_price(pid, kind, "gold")
                    .ok_or_else(|| "cannot patronize with Gold".to_string())?;
                if missing <= 0.0 || self.players[pid].gold < price {
                    return Err("cannot patronize with Gold".into());
                }
                self.players[pid].gold -= price;
            }
            Some("faith") => {
                let price = self
                    .great_person_patronage_price(pid, kind, "faith")
                    .ok_or_else(|| "cannot patronize with Faith".to_string())?;
                if missing <= 0.0 || self.players[pid].faith < price {
                    return Err("cannot patronize with Faith".into());
                }
                self.players[pid].faith -= price;
            }
            Some(_) => return Err("patronage currency must be gold or faith".into()),
            None => {}
        }
        // Recruiting takes the price and leaves the rest, and patronage buys
        // whole points. In twenty live games no recruitment emptied the bank:
        // `civvis-t12-20261222T090359Z` went 1700.91 + 25 to 1065.91 across a
        // 660-point Scientist, and `civvis-t12-20261222T101856Z` patronized a
        // Merchant at 447.86 of 480, bought 33 and kept the .86.
        let kept = if patronage.is_some() {
            missing.ceil() - missing
        } else {
            points - cost
        };
        let left = kept + self.great_person_refund(pid, cost);
        self.players[pid].gpp.insert(kind.to_string(), left);
        if let Some(offers) = self.players[pid].live_great_person_offers.as_mut() {
            // Native recruitment creates a physical unit. Its separate
            // activation (and any recruitment bonuses) must come from the
            // next host observation, not the effects of our fallback roster.
            // Consume only this observed offer so the same plan cannot buy
            // another local individual before the native timeline refreshes.
            offers.remove(kind);
            *self.players[pid]
                .gp_claimed
                .entry(kind.to_string())
                .or_insert(0) += 1;
            let individual = self
                .live_great_person_offer_individual(pid, kind)
                .unwrap_or(kind)
                .to_string();
            self.note(
                pid,
                "People",
                format!("recruited native {individual}"),
                None,
            );
            return Ok(());
        }
        self.retire_great_person(id.clone(), kind);
        self.note(pid, "People", format!("recruited {}", spec.name), None);
        self.players[pid].great_people.push(id.clone());
        *self.players[pid]
            .gp_claimed
            .entry(kind.to_string())
            .or_insert(0) += 1;
        self.add_historic_moment(
            pid,
            if patronage == Some("faith") && missing > cost / 2.0 {
                "MOMENT_GREAT_PERSON_CREATED_PATRONAGE_FAITH_OVER_HALF"
            } else if patronage == Some("gold") && missing > cost / 2.0 {
                "MOMENT_GREAT_PERSON_CREATED_PATRONAGE_GOLD_OVER_HALF"
            } else if spec.era < self.world_era {
                "MOMENT_GREAT_PERSON_CREATED_PAST_ERA"
            } else {
                "MOMENT_GREAT_PERSON_CREATED_GAME_ERA"
            },
        );
        self.dedication_trigger(pid, "great_person", 1);
        bump(&mut self.players[pid], "great_people");
        self.award_nobel_favor(pid);
        let activations = spec.charges
            + if kind == "engineer" {
                self.empire_wonder_effect(pid, crate::name!("great_engineer_charges")) as usize
            } else {
                0
            };
        for _ in 0..activations {
            self.use_great_person(pid, &id, &spec);
        }
        self.apply_great_person_district_effects(pid);
        self.rivals_learn_of_great_person(pid, kind);
        self.refresh_great_person_offers();
        Ok(())
    }

    /// Great People are recruited and expended immediately in this rules
    /// model. When more than one city could host the activation, use the
    /// largest eligible city (stable city ID breaks ties).
    pub(super) fn apply_great_person_district_effects(&mut self, pid: usize) {
        let target = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .copied()
                .filter(|cid| {
                    self.city_district_effect(&self.cities[cid], "border_growth_on_great_person")
                        > 0.0
                })
                .max_by_key(|cid| (self.cities[cid].pop, Reverse(*cid)))
        });
        if let Some(city) = target {
            self.expand_borders(city);
        }
    }

    fn vatican_great_person_pressure(&mut self, pid: usize) {
        if !self.grants_city_state_unique_bonus(pid, "Vatican City") {
            return;
        }
        let Some(source) = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .copied()
                .max_by_key(|cid| (self.cities[cid].pop, Reverse(*cid)))
        }) else {
            return;
        };
        let religion = self.players[pid].religion.clone().or_else(|| {
            self.city_religion(&self.cities[&source])
                .map(str::to_string)
        });
        let Some(religion) = religion else {
            return;
        };
        let source_pos = self.cities[&source].pos;
        let targets: Vec<u32> = self
            .cities
            .values()
            .filter(|city| self.wdist(source_pos, city.pos) <= 10)
            .filter(|city| !self.city_ignores_foreign_religion(city, &religion))
            .map(|city| city.id)
            .collect();
        for cid in targets {
            *self
                .cities
                .get_mut(&cid)
                .unwrap()
                .pressure
                .entry(religion.clone())
                .or_insert(0.0) += 400.0;
        }
        self.check_religious_victory();
    }

    /// Give a live seat the lasting bonuses of the people it has used, by name.
    /// Native recruitment adds them one at a time; a board rebuilt from the
    /// host is told who they were, and may be told again every turn.
    pub(crate) fn set_used_great_people(&mut self, pid: usize, used: &BTreeSet<String>) {
        for (effect, counter) in LASTING_EFFECTS {
            let total: f64 = used
                .iter()
                .filter_map(|name| self.rules.great_people.get(name.as_str()))
                .filter_map(|person| person.effects.get(effect))
                .sum();
            let counters = &mut self.players[pid].counters;
            if total != 0.0 {
                counters.insert(counter.to_string(), total.round() as i64);
            } else {
                counters.remove(counter);
            }
        }
    }

    pub(super) fn named_great_person_effect(
        &mut self,
        pid: usize,
        spec: &crate::rules::GreatPersonSpec,
    ) {
        if let Some(amount) = spec.effects.get("gold") {
            self.players[pid].gold += self.game_speed.scale(*amount);
        }
        self.grant_great_person_gifts(pid, spec);
        if spec.effects.contains_key("plot_luxury") {
            if let Some(luxury) = self.luxury_to_send_home(pid) {
                self.keep_luxury_at_the_capital(pid, luxury);
            }
        }
        if let Some(amount) = spec.effects.get("envoys") {
            self.players[pid].envoys_free += *amount as i64;
        }
        if let Some(amount) = spec.effects.get("trade_capacity") {
            *self.players[pid]
                .counters
                .entry("great_person_trade_capacity".to_string())
                .or_insert(0) += *amount as i64;
        }
        if spec.effects.get("annex_tile").copied().unwrap_or(0.0) > 0.0 {
            if let Some(city) = self
                .player_city_ids(pid)
                .into_iter()
                .max_by_key(|city| (self.cities[city].pop, Reverse(*city)))
            {
                self.expand_borders(city);
            }
        }
        if let Some(city) = self.great_person_trade_city(pid, &spec.kind) {
            if spec.effects.get("free_trader").copied().unwrap_or(0.0) > 0.0 {
                self.place_new_unit("trader", pid, self.cities[&city].pos);
            }
            if spec.effects.get("free_quadrireme").copied().unwrap_or(0.0) > 0.0 {
                self.place_new_unit("quadrireme", pid, self.cities[&city].pos);
            }
            if let Some(amount) = spec.effects.get("destination_foreign_trade_gold") {
                self.cities
                    .get_mut(&city)
                    .unwrap()
                    .great_person_foreign_route_gold += *amount;
            }
            for (effect, family) in [
                ("free_lighthouse", "lighthouse"),
                ("free_shipyard", "shipyard"),
            ] {
                if spec.effects.get(effect).copied().unwrap_or(0.0) > 0.0 {
                    self.grant_free_building_family(pid, city, family);
                }
            }
        }
        for (effect, counter) in LASTING_EFFECTS {
            if let Some(amount) = spec.effects.get(effect) {
                *self.players[pid]
                    .counters
                    .entry(counter.to_string())
                    .or_insert(0) += amount.round() as i64;
            }
        }
        if let Some(amount) = spec.effects.get("land_unit_promotion_level") {
            for _ in 0..amount.round() as usize {
                let Some(unit) = self.great_person_promotion_unit(pid, false) else {
                    break;
                };
                self.earn_next_promotion(unit);
            }
        }
        for (effect, domain) in [
            ("land_unit_formation", "land"),
            ("naval_unit_formation", "sea"),
        ] {
            if let Some(formation) = spec.effects.get(effect) {
                let formation = (*formation as u8).min(2);
                if let Some(unit) = self.great_person_formation_unit(pid, formation, domain) {
                    self.set_unit_formation(unit, formation);
                    if formation == 1 {
                        bump(&mut self.players[pid], "corps");
                    }
                    self.note_formation_moment(pid, unit);
                }
            }
        }
        if let Some(amount) = spec.effects.get("tech_boosts") {
            self.grant_great_person_boosts(pid, *amount as usize, spec.boost_targets.as_deref());
        }
        if let Some(amount) = spec.effects.get("modern_atomic_tech_boosts") {
            self.grant_boosts_in_eras(pid, *amount as usize, true, [5, 6]);
        }
        if let Some(amount) = spec.effects.get("great_person_points") {
            // Alfred Nobel, `GREATPERSON_GREAT_PERSON_FREE_POINTS`: toward
            // every class, and `ScaleByGameSpeed`.
            let points = self.one_time_yield(*amount);
            for kind in GP_KIND_NAMES {
                *self.players[pid].gpp.entry(kind.to_string()).or_insert(0.0) += points;
            }
        }
        if let Some(amount) = spec.effects.get("modern_tech_boosts") {
            self.grant_boosts_in_eras(pid, *amount as usize, true, [5, 5]);
        }
        if spec.effects.contains_key("rocketry_boost") {
            self.grant_eureka(pid, crate::name!("rocketry"));
        }
        if let Some(amount) = spec.effects.get("city_production") {
            if let Some(cid) = self
                .player_city_ids(pid)
                .into_iter()
                .max_by_key(|cid| self.cities[cid].pop)
            {
                self.cities.get_mut(&cid).unwrap().production += *amount;
            }
        }
        if spec.effects.contains_key("free_library") || spec.effects.contains_key("free_university")
        {
            let target = self.cities.with_ids_for_owner(pid, |cids| {
                cids.iter()
                    .copied()
                    .filter(|cid| {
                        self.city_has_active_district_family(
                            &self.cities[cid],
                            crate::name!("campus"),
                        )
                    })
                    .max_by_key(|cid| (self.cities[cid].pop, Reverse(*cid)))
            });
            if let Some(city_id) = target {
                for (effect, family) in [
                    ("free_library", "library"),
                    ("free_university", "university"),
                ] {
                    if spec.effects.get(effect).copied().unwrap_or(0.0) <= 0.0
                        || self.city_has_building_family(&self.cities[&city_id], Name::new(family))
                    {
                        continue;
                    }
                    let building = self.player_building_of_family(pid, Name::new(family));
                    let city = self.cities.get_mut(&city_id).unwrap();
                    city.buildings.push(building);
                    city.building_eras.insert(building, self.world_era);
                    self.note_building_completed_moments(pid, &building);
                }
            }
        }
        if spec.effects.contains_key("wonder_purchase") {
            self.buy_wonder_production(pid);
        }
        if let Some(amount) = spec.effects.get("wonder_production") {
            let target = self
                .player_city_ids(pid)
                .into_iter()
                .filter(|city| matches!(self.cities[city].queue.first(), Some(Item::Wonder { .. })))
                .max_by_key(|city| (self.cities[city].pop, Reverse(*city)));
            if let Some(city) = target {
                let wonder = match self.cities[&city].queue.first() {
                    Some(Item::Wonder { wonder, .. }) => *wonder,
                    _ => unreachable!(),
                };
                let wonder_spec = &self.rules.wonders[wonder];
                let wonder_era = wonder_spec
                    .tech
                    .as_deref()
                    .and_then(|technology| self.rules.techs.get(technology))
                    .map(|technology| technology.era)
                    .or_else(|| {
                        wonder_spec
                            .civic
                            .as_deref()
                            .and_then(|civic| self.rules.civics.get(civic))
                            .map(|civic| civic.era)
                    })
                    .unwrap_or(0);
                let multiplier = if wonder_era <= 1 {
                    spec.effects
                        .get("ancient_classical_wonder_multiplier")
                        .copied()
                        .unwrap_or(1.0)
                } else {
                    1.0
                };
                // `KeepOverflow` is 0, but every charge fires at once here
                // where a player would carry the second to another Wonder, so
                // what this one cannot use stays with the city.
                self.cities.get_mut(&city).unwrap().production +=
                    self.game_speed.scale(amount * multiplier);
            }
        }
        for (effect, kind) in [
            ("great_work_writing", "writing"),
            ("great_work_art", "art"),
            ("great_work_music", "music"),
        ] {
            if let Some(amount) = spec.effects.get(effect).copied() {
                for _ in 0..amount as usize {
                    self.grant_great_work(pid, kind, spec.era, &spec.name);
                }
            }
        }
        // The existing class effects cover Prophets and military people and
        // remain the fallback primitive for modded named entries.
        if spec.effects.contains_key("found_religion")
            || spec.effects.contains_key("military_promotion")
            || spec.effects.contains_key("naval_promotion")
        {
            self.great_person_effect(pid, &spec.kind);
        }
    }

    /// Shah Jahan, `EFFECT_PURCHASE_PRODUCTION_IN_CITY`: Production toward the
    /// Wonder under construction at 2 Gold each, no more than it needs or the
    /// treasury pays for.
    fn buy_wonder_production(&mut self, pid: usize) {
        const GOLD_EACH: f64 = 2.0;
        let target = self
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|city| {
                let item = self.cities[&city].queue.first()?;
                matches!(item, Item::Wonder { .. }).then(|| {
                    let left =
                        self.item_cost_for_city(pid, city, item) - self.cities[&city].production;
                    (left, city)
                })
            })
            .max_by(|(a, a_id), (b, b_id)| a.total_cmp(b).then(b_id.cmp(a_id)));
        let Some((left, city)) = target else {
            return;
        };
        let bought = left
            .min(self.players[pid].gold / GOLD_EACH)
            .floor()
            .max(0.0);
        self.players[pid].gold -= bought * GOLD_EACH;
        self.cities.get_mut(&city).unwrap().production += bought;
    }

    fn great_person_trade_city(&self, pid: usize, kind: &str) -> Option<u32> {
        let district = if kind == "admiral" {
            crate::name!("harbor")
        } else {
            crate::name!("commercial_hub")
        };
        self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter()
                .copied()
                .filter(|cid| self.city_has_active_district_family(&self.cities[cid], district))
                .max_by_key(|cid| (self.cities[cid].pop, Reverse(*cid)))
        })
    }

    fn great_person_promotion_unit(&self, pid: usize, sea: bool) -> Option<u32> {
        self.units.with_owner_ids(pid, |uids| {
            uids.iter()
                .copied()
                .filter(|&uid| {
                    let state = &self.units[&uid];
                    if state.level >= 8 {
                        return false;
                    }
                    let spec = &self.rules.units[state.kind];
                    spec.class == "military"
                        && spec.domain.as_deref() != Some("air")
                        && (spec.domain.as_deref() == Some("sea")) == sea
                        && spec.earns_xp
                        && !spec.promotion_class.is_empty()
                        && !self.promotion_pending(uid)
                })
                .max_by_key(|&uid| {
                    let state = &self.units[&uid];
                    let spec = &self.rules.units[state.kind];
                    (
                        (spec.strength + self.unit_formation_bonus(state)).round() as i64,
                        Reverse(uid),
                    )
                })
        })
    }

    fn has_great_person_formation_unit(&self, pid: usize, formation: u8, sea: bool) -> bool {
        self.units.with_owner_ids(pid, |uids| {
            uids.iter().any(|&uid| {
                let unit = &self.units[&uid];
                if unit.formation >= formation {
                    return false;
                }
                let spec = &self.rules.units[unit.kind];
                let domain_matches = if sea {
                    spec.domain.as_deref() == Some("sea")
                } else {
                    !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                };
                spec.class == "military" && spec.can_formations && domain_matches
            })
        })
    }

    fn great_person_formation_unit(&self, pid: usize, formation: u8, domain: &str) -> Option<u32> {
        let sea = domain == "sea";
        self.units.with_owner_ids(pid, |uids| {
            uids.iter()
                .copied()
                .filter(|&uid| {
                    let unit = &self.units[&uid];
                    if unit.formation >= formation {
                        return false;
                    }
                    let spec = &self.rules.units[unit.kind];
                    let domain_matches = if sea {
                        spec.domain.as_deref() == Some("sea")
                    } else {
                        !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    };
                    spec.class == "military" && spec.can_formations && domain_matches
                })
                .max_by_key(|&uid| {
                    let unit = &self.units[&uid];
                    let spec = &self.rules.units[unit.kind];
                    (
                        (spec.strength + self.unit_formation_bonus(unit)).round() as i64,
                        Reverse(uid),
                    )
                })
        })
    }

    fn player_building_of_family(&self, pid: usize, family: Name) -> Name {
        self.rules
            .buildings
            .iter()
            .find(|(_, candidate)| {
                candidate.replaces == Some(family)
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
            .map_or(family, |(name, _)| Name::new(name))
    }

    pub(super) fn grant_free_building_family(&mut self, pid: usize, city_id: u32, family: &str) {
        if self.city_has_building_family(&self.cities[&city_id], Name::new(family)) {
            return;
        }
        let building = self.player_building_of_family(pid, Name::new(family));
        let city = self.cities.get_mut(&city_id).unwrap();
        city.buildings.push(building);
        city.building_eras.insert(building, self.world_era);
        self.note_building_completed_moments(pid, &building);
    }

    pub(super) fn do_recruit_great_person(&mut self, pid: usize, kind: &str) -> Result<(), String> {
        self.claim_great_person(pid, kind, None)
    }

    pub(super) fn do_patronize_great_person(
        &mut self,
        pid: usize,
        kind: &str,
        currency: &str,
    ) -> Result<(), String> {
        self.claim_great_person(pid, kind, Some(currency))
    }

    /// Simplified instant retirement effects for a claimed great person.
    pub(super) fn great_person_effect(&mut self, pid: usize, kind: &str) {
        match kind {
            "scientist" => self.grant_random_boosts(pid, 2, true),
            "artist" => self.grant_random_boosts(pid, 2, false),
            "engineer" => {
                let best = self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter().copied().max_by(|a, b| {
                        self.cities[a]
                            .production
                            .partial_cmp(&self.cities[b].production)
                            .unwrap()
                            .then(a.cmp(b))
                    })
                });
                if let Some(cid) = best {
                    self.cities.get_mut(&cid).unwrap().production += 150.0;
                }
            }
            "merchant" => {
                self.players[pid].gold += 200.0;
                self.players[pid].envoys_free += 1;
            }
            "prophet" => {
                let can_found = self.players[pid].religion.is_none()
                    && self.religions_founded() < self.max_religions()
                    && (self.has_great_person_district(pid, crate::name!("holy_site"))
                        || (self.cities.player_has_any_wonder(pid)
                            && self.cities.with_ids_for_owner(pid, |cids| {
                                let stonehenge = crate::name!("stonehenge");
                                cids.iter()
                                    .any(|cid| self.cities[cid].wonders.contains_key(&stonehenge))
                            })));
                if can_found {
                    self.receive_great_prophet(pid);
                } else {
                    self.players[pid].faith += 100.0;
                }
            }
            "general" | "admiral" => {
                let sea = kind == "admiral";
                for uid in self.player_unit_ids(pid) {
                    let spec = &self.rules.units[self.units[&uid].kind];
                    if spec.class == "military" && (spec.domain.as_deref() == Some("sea")) == sea {
                        let u = self.units.get_mut(&uid).unwrap();
                        u.level = (u.level + 1).min(8);
                    }
                }
                if sea {
                    self.players[pid].gold += 100.0;
                }
            }
            _ => {}
        }
    }

    fn grant_great_person_boosts(
        &mut self,
        pid: usize,
        n: usize,
        targets: Option<&crate::rules::GreatPersonBoostTargets>,
    ) {
        let Some(targets) = targets else {
            self.grant_random_boosts(pid, n, true);
            return;
        };
        for &tech in targets.technologies.iter().take(n) {
            if !self.rules.techs.contains_key(tech) || self.players[pid].techs.contains(&tech) {
                continue;
            }
            if targets.grant_if_boosted && self.players[pid].boosted_techs.contains(&tech) {
                self.grant_free_technology(pid, tech);
            } else {
                self.grant_eureka(pid, tech);
            }
        }
        let random = n.saturating_sub(targets.technologies.len());
        let eras = targets.eras.unwrap_or([0, usize::MAX]);
        self.grant_boosts_in_eras(pid, random, true, eras);
        self.grant_boosts_in_eras(pid, targets.inspirations, false, eras);
    }

    // -------------------------------------------------- city-state envoys

    pub fn city_happiness(&self, city: &City) -> &'static str {
        match self.city_amenity_surplus(city) {
            5.. => "ecstatic",
            3..=4 => "happy",
            0..=2 => "content",
            -2..=-1 => "displeased",
            -4..=-3 => "unhappy",
            -6..=-5 => "unrest",
            _ => "revolt",
        }
    }

    /// Scottish Enlightenment has four city-local happiness modifiers. Its
    /// Happy values apply at a +3 surplus and its Ecstatic values are exactly
    /// double at +5; Content and lower bands receive none of the trait.
    pub(super) fn scottish_enlightenment_happiness_scale(&self, city: &City) -> f64 {
        if !self.owns_civ_unique(city.owner, "Scotland") {
            return 0.0;
        }
        self.happiness_scale(city)
    }

    /// Civ VI's bonuses for a happy city are twice as large in an ecstatic
    /// one, and there are none below.
    pub(super) fn happiness_scale(&self, city: &City) -> f64 {
        match self.city_happiness(city) {
            "ecstatic" => 2.0,
            "happy" => 1.0,
            _ => 0.0,
        }
    }

    pub(crate) fn can_house_great_works(&self, pid: usize, kind: &str, additional: usize) -> bool {
        if self.query_memo.gw_housing.borrow().is_none() {
            return self.can_house_great_works_fast(pid, kind, additional);
        }
        crate::game::remembered(
            &self.query_memo.gw_housing,
            (pid, kind.to_string(), additional),
            || self.can_house_great_works_fast(pid, kind, additional),
        )
    }

    /// Great People are recruited and retired immediately in this rules
    /// model, so they cannot physically stand beside a battle. Preserve the
    /// shipped Moment's useful semantics by letting each recruited General or
    /// Admiral oversee one future offensive in its matching domain.
    pub(super) fn note_great_person_assisted_kill(&mut self, pid: usize, attacker: &Unit) {
        if self.rules.units[attacker.kind].class != "military" {
            return;
        }
        let kind = match self.rules.units[attacker.kind].domain.as_deref() {
            Some("sea") => "admiral",
            Some("air") => return,
            _ => "general",
        };
        let person = self.players[pid].great_people.iter().find(|person| {
            self.rules
                .great_people
                .get(person)
                .is_some_and(|spec| spec.kind == kind)
                && !self.players[pid]
                    .counters
                    .contains_key(&format!("historic_moment:assisted_kill:{person}"))
        });
        if let Some(person) = person.cloned() {
            let moment = if kind == "admiral" {
                "MOMENT_UNIT_KILLED_ASSISTED_BY_ADMIRAL"
            } else {
                "MOMENT_UNIT_KILLED_ASSISTED_BY_GENERAL"
            };
            self.first_historic_moment(pid, &format!("assisted_kill:{person}"), Some(moment), None);
        }
    }
}
