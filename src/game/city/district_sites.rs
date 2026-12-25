//! District sites: where a city may place a district or a wonder.
//!
//! A city's specialty-district capacity and whether it accepts a new
//! district site, the district types available to it, the sites a district
//! or wonder may go on (`district_sites`, `wonder_sites`), the underbuilt
//! discount and a placement's cost, the sites the live host offers, the
//! excavation sites an Archaeologist may dig, and whether a project's
//! district is active.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use std::cell::RefCell;
use std::sync::OnceLock;

use super::*;
use crate::game::player_view::{TerrainFlagsTable, VIEW_T_PASSABLE, VIEW_T_UNKNOWN, VIEW_T_WATER};
use crate::shared_sort::SharedSort;

struct ExcavationResourceCacheEntry {
    grid: crate::world::TileGridWeak,
    /// Ascending `(tile_index, pos, is_shipwreck)` for every tile currently
    /// carrying `antiquity_site` or `shipwreck`.
    sites: Vec<(usize, Pos, bool)>,
}

thread_local! {
    static EXCAVATION_RESOURCE_CACHE: RefCell<[Option<ExcavationResourceCacheEntry>; 4]> =
        const { RefCell::new([const { None }; 4]) };
}

struct ExcavationNames {
    antiquity_site: Name,
    shipwreck: Name,
    archaeological_dig: Name,
    shipwreck_excavation: Name,
}

impl ExcavationNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<ExcavationNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            antiquity_site: crate::name!("antiquity_site"),
            shipwreck: crate::name!("shipwreck"),
            archaeological_dig: crate::name!("archaeological_dig"),
            shipwreck_excavation: crate::name!("shipwreck_excavation"),
        })
    }
}

struct DistrictSiteNames {
    mining: Name,
    bronze_working: Name,
    irrigation: Name,
    national_park: Name,
    forest: Name,
    jungle: Name,
    marsh: Name,
    reef: Name,
    coast: Name,
    lake: Name,
    mountain: Name,
    oasis: Name,
    floodplains: Name,
    grassland_floodplains: Name,
    plains_floodplains: Name,
    city_center: Name,
    canal: Name,
    free_warrior_monks: Name,
    thanh: Name,
    preserve: Name,
    government_plaza: Name,
    diplomatic_quarter: Name,
    spaceport: Name,
}

impl DistrictSiteNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<DistrictSiteNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            mining: crate::name!("mining"),
            bronze_working: crate::name!("bronze_working"),
            irrigation: crate::name!("irrigation"),
            national_park: crate::name!("national_park"),
            forest: crate::name!("forest"),
            jungle: crate::name!("jungle"),
            marsh: crate::name!("marsh"),
            reef: crate::name!("reef"),
            coast: crate::name!("coast"),
            lake: crate::name!("lake"),
            mountain: crate::name!("mountain"),
            oasis: crate::name!("oasis"),
            floodplains: crate::name!("floodplains"),
            grassland_floodplains: crate::name!("grassland_floodplains"),
            plains_floodplains: crate::name!("plains_floodplains"),
            city_center: crate::name!("city_center"),
            canal: crate::name!("canal"),
            free_warrior_monks: crate::name!("free_warrior_monks"),
            thanh: crate::name!("thanh"),
            preserve: crate::name!("preserve"),
            government_plaza: crate::name!("government_plaza"),
            diplomatic_quarter: crate::name!("diplomatic_quarter"),
            spaceport: crate::name!("spaceport"),
        })
    }
}

const SITE_IS_WATER: u16 = 1 << 0;
const SITE_IS_PASSABLE: u16 = 1 << 1;
const SITE_HILLS: u16 = 1 << 2;
const SITE_RIVER: u16 = 1 << 3;
const SITE_DIST_BASE_OK: u16 = 1 << 4;
const SITE_DIST_FEAT_REMOVABLE: u16 = 1 << 5;
const SITE_WONDER_BASE_OK: u16 = 1 << 6;
const SITE_RES_NON_BONUS_UNLOCKED: u16 = 1 << 7;
const SITE_ADJ_LAND: u16 = 1 << 8;
const SITE_ADJ_COAST: u16 = 1 << 9;
const SITE_ADJ_MOUNTAIN: u16 = 1 << 10;
const SITE_ADJ_AQUEDUCT_FRESH: u16 = 1 << 11;
const SITE_ADJ_CITY: u16 = 1 << 12;
const SITE_ADJ_OWN_CAPITAL: u16 = 1 << 13;
const SITE_ADJ_RESOURCE: u16 = 1 << 14;
const SITE_ADJ_IMPROVEMENT: u16 = 1 << 15;

#[derive(Clone, Copy)]
pub(in crate::game) struct CitySiteTile {
    pub(in crate::game) pos: Pos,
    pub(in crate::game) idx: u32,
    pub(in crate::game) dist: u8,
    pub(in crate::game) flags: u16,
    pub(in crate::game) terrain: Name,
    pub(in crate::game) feature: Option<Name>,
    pub(in crate::game) adj_dist_start: u16,
    pub(in crate::game) adj_dist_len: u8,
}

/// Shared single-pass summary of a city's owned tiles and their 6-neighborhoods
/// built once per `producible_items` call and reused across every unlocked wonder
/// and district, replacing ~45 redundant `owned_tiles` + neighbor walks per city.
pub(in crate::game) struct CitySiteScan {
    pub(in crate::game) has_offgrid: bool,
    pub(in crate::game) tiles: Vec<CitySiteTile>,
    pub(in crate::game) adj_districts: Vec<Name>,
    pub(in crate::game) city_adj_districts: Vec<Name>,
    pub(in crate::game) foundations: Vec<(Pos, Name, Name)>,
    pub(in crate::game) foundation_specialty_count: usize,
    pub(in crate::game) any_water: bool,
    pub(in crate::game) any_land: bool,
    pub(in crate::game) any_hills: bool,
    pub(in crate::game) any_flat: bool,
    pub(in crate::game) any_river: bool,
    pub(in crate::game) any_impassable: bool,
    pub(in crate::game) any_adj_coast: bool,
    pub(in crate::game) any_adj_mountain: bool,
    pub(in crate::game) any_adj_city: bool,
    pub(in crate::game) any_adj_own_capital: bool,
    pub(in crate::game) any_floodplains: bool,
    pub(in crate::game) any_forest_jungle: bool,
    pub(in crate::game) any_vietnam_feature: bool,
    pub(in crate::game) nan_madol: bool,
}

const FEAT_NATURAL_WONDER: u8 = 1;
const FEAT_BLOCKS_DISTRICT: u8 = 2;
const FEAT_IMPASSABLE: u8 = 4;

const NO_TECH_BIT: u8 = u8::MAX;

#[derive(Clone, Copy)]
struct SiteResourceMeta {
    tech: Option<Name>,
    civic: Option<Name>,
    tech_bit: u8,
    civic_bit: u8,
    is_bonus_or_artifact: bool,
    imp_tech: Option<Name>,
    imp_tech_bit: u8,
}

struct SiteRuleTables {
    feature_flags: Vec<u8>,
    terrain_adj_flags: Vec<u16>,
    resource_meta: Vec<Option<SiteResourceMeta>>,
    district_family: Vec<Option<Name>>,
    district_specialty: Vec<bool>,
    district_placement: Vec<DistrictPlacement>,
    district_uniform_base: Vec<bool>,
    wonder_placement: Vec<WonderPlacement>,
    wonder_free_monks: Vec<bool>,
}

impl SiteRuleTables {
    fn build(rules: &Rules) -> Self {
        let names = DistrictSiteNames::get();
        let mut feature_flags = Vec::new();
        for (&f, spec) in &rules.features {
            let mut flags = 0u8;
            if spec.natural_wonder {
                flags |= FEAT_NATURAL_WONDER;
            }
            if spec.blocks_district {
                flags |= FEAT_BLOCKS_DISTRICT;
            }
            if spec.impassable {
                flags |= FEAT_IMPASSABLE;
            }
            if flags != 0 {
                let id = f.id() as usize;
                if id >= feature_flags.len() {
                    feature_flags.resize(id + 1, 0);
                }
                feature_flags[id] = flags;
            }
        }
        let mut terrain_adj_flags = Vec::new();
        for (&t, spec) in &rules.terrains {
            let mut flags = 0u16;
            if !spec.water {
                flags |= SITE_ADJ_LAND;
            }
            if t == names.coast {
                flags |= SITE_ADJ_COAST;
            }
            if t == names.mountain {
                flags |= SITE_ADJ_MOUNTAIN | SITE_ADJ_AQUEDUCT_FRESH;
            } else if t == names.lake {
                flags |= SITE_ADJ_AQUEDUCT_FRESH;
            }
            if flags != 0 {
                let id = t.id() as usize;
                if id >= terrain_adj_flags.len() {
                    terrain_adj_flags.resize(id + 1, 0);
                }
                terrain_adj_flags[id] = flags;
            }
        }
        let tech_bit_of = |t: Option<Name>| -> u8 {
            t.and_then(|n| rules.techs.position_of(n))
                .filter(|&idx| idx < 128)
                .map_or(NO_TECH_BIT, |idx| idx as u8)
        };
        let civic_bit_of = |c: Option<Name>| -> u8 {
            c.and_then(|n| rules.civics.position_of(n))
                .filter(|&idx| idx < 128)
                .map_or(NO_TECH_BIT, |idx| idx as u8)
        };
        let mut resource_meta = Vec::new();
        for (&r, spec) in &rules.resources {
            let id = r.id() as usize;
            if id >= resource_meta.len() {
                resource_meta.resize(id + 1, None);
            }
            let is_bonus_or_artifact = matches!(spec.class.as_str(), "bonus" | "artifact");
            let imp_tech = if is_bonus_or_artifact {
                rules
                    .improvements
                    .get(&spec.improvement)
                    .and_then(|i| i.tech)
            } else {
                None
            };
            resource_meta[id] = Some(SiteResourceMeta {
                tech: spec.tech,
                civic: spec.civic,
                tech_bit: tech_bit_of(spec.tech),
                civic_bit: civic_bit_of(spec.civic),
                is_bonus_or_artifact,
                imp_tech,
                imp_tech_bit: tech_bit_of(imp_tech),
            });
        }
        let mut district_family = Vec::new();
        let mut district_specialty = Vec::new();
        let mut district_placement = Vec::new();
        let mut district_uniform_base = Vec::new();
        for (&d, spec) in &rules.districts {
            let id = d.id() as usize;
            if id >= district_family.len() {
                district_family.resize(id + 1, None);
                district_specialty.resize(id + 1, false);
                district_placement.resize(id + 1, DistrictPlacement::Other);
                district_uniform_base.resize(id + 1, false);
            }
            district_family[id] = Some(spec.replaces.unwrap_or(d));
            district_specialty[id] = spec.specialty;
            district_placement[id] = DistrictPlacement::parse(spec.placement.as_str());
            district_uniform_base[id] = spec.adjacency.is_empty()
                && (spec.effects.is_empty()
                    || spec
                        .effects
                        .get("foreign_continent_gold")
                        .is_none_or(|&gold| gold == 0.0));
        }
        let mut wonder_placement = Vec::new();
        let mut wonder_free_monks = Vec::new();
        for (&w, spec) in &rules.wonders {
            let id = w.id() as usize;
            if id >= wonder_placement.len() {
                wonder_placement.resize(id + 1, WonderPlacement::Other);
                wonder_free_monks.resize(id + 1, false);
            }
            wonder_placement[id] = WonderPlacement::parse(spec.placement.as_str());
            wonder_free_monks[id] = !spec.effects.is_empty()
                && spec
                    .effects
                    .get_name(names.free_warrior_monks)
                    .unwrap_or(0.0)
                    > 0.0;
        }
        Self {
            feature_flags,
            terrain_adj_flags,
            resource_meta,
            district_family,
            district_specialty,
            district_placement,
            district_uniform_base,
            wonder_placement,
            wonder_free_monks,
        }
    }
}

#[inline]
fn with_site_rule_tables<R>(rules: &Rules, f: impl FnOnce(&SiteRuleTables) -> R) -> R {
    let tables = rules
        .site_rule_tables
        .get_or_init(|| SiteRuleTables::build(rules));
    f(tables)
}

#[derive(Default)]
struct CitySiteScanBuffers {
    tiles: Vec<CitySiteTile>,
    adj_districts: Vec<Name>,
    city_adj_districts: Vec<Name>,
    foundations: Vec<(Pos, Name, Name)>,
}

thread_local! {
    static CITY_SITE_SCAN_SCRATCH: RefCell<CitySiteScanBuffers> =
        const { RefCell::new(CitySiteScanBuffers {
            tiles: Vec::new(),
            adj_districts: Vec::new(),
            city_adj_districts: Vec::new(),
            foundations: Vec::new(),
        }) };
}

impl Drop for CitySiteScan {
    fn drop(&mut self) {
        let _ = CITY_SITE_SCAN_SCRATCH.try_with(|cell| {
            if let Ok(mut scratch) = cell.try_borrow_mut() {
                if self.tiles.capacity() >= scratch.tiles.capacity() {
                    scratch.tiles = std::mem::take(&mut self.tiles);
                }
                if self.adj_districts.capacity() >= scratch.adj_districts.capacity() {
                    scratch.adj_districts = std::mem::take(&mut self.adj_districts);
                }
                if self.city_adj_districts.capacity() >= scratch.city_adj_districts.capacity() {
                    scratch.city_adj_districts = std::mem::take(&mut self.city_adj_districts);
                }
                if self.foundations.capacity() >= scratch.foundations.capacity() {
                    scratch.foundations = std::mem::take(&mut self.foundations);
                }
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DistrictPlacement {
    CoastOrWaterPark,
    FlatLand,
    Canal,
    Hills,
    HillsAdjacentCity,
    NotAdjacentCity,
    Forest,
    VietnamFeature,
    Aqueduct,
    Dam,
    Land,
    Other,
}

impl DistrictPlacement {
    #[inline]
    fn parse(s: &str) -> Self {
        match s {
            "coast" | "water_park" => Self::CoastOrWaterPark,
            "flat_land" => Self::FlatLand,
            "canal" => Self::Canal,
            "hills" => Self::Hills,
            "hills_adjacent_city" => Self::HillsAdjacentCity,
            "not_adjacent_city" => Self::NotAdjacentCity,
            "forest" => Self::Forest,
            "vietnam_feature" => Self::VietnamFeature,
            "aqueduct" => Self::Aqueduct,
            "dam" => Self::Dam,
            "land" | "" => Self::Land,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WonderPlacement {
    Mountain,
    AdjacentCapital,
    LakeAdjacentLand,
    PanamaCanal,
    GoldenGateBridge,
    Other,
}

impl WonderPlacement {
    #[inline]
    fn parse(s: &str) -> Self {
        match s {
            "mountain" => Self::Mountain,
            "adjacent_capital" => Self::AdjacentCapital,
            "lake_adjacent_land" => Self::LakeAdjacentLand,
            "panama_canal" => Self::PanamaCanal,
            "golden_gate_bridge" => Self::GoldenGateBridge,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod vietnam_tests;

impl Game {
    pub(crate) fn excavation_sites(&self, pid: usize) -> Vec<(Pos, String)> {
        if !self.can_house_additional_great_work(pid, "artifact") {
            return Vec::new();
        }
        self.excavation_sites_ignoring_slots(pid)
    }

    /// `excavation_sites` without its empty-Artifact-slot gate: every site
    /// `pid` could dig if a slot stood empty. A planner asking how many
    /// Archaeological Museums the land would fill reads this
    /// (`culture-digs-every-site`).
    pub(crate) fn excavation_sites_ignoring_slots(&self, pid: usize) -> Vec<(Pos, String)> {
        let enames = ExcavationNames::get();
        let can_dig = self.resource_visible_to(pid, enames.antiquity_site)
            && self
                .rules
                .improvements
                .get_interned(enames.archaeological_dig)
                .is_some_and(|spec| self.unlocked(pid, &spec.tech, &spec.civic));
        let can_wreck = self.resource_visible_to(pid, enames.shipwreck)
            && self
                .rules
                .improvements
                .get_interned(enames.shipwreck_excavation)
                .is_some_and(|spec| self.unlocked(pid, &spec.tech, &spec.civic));
        if !can_dig && !can_wreck {
            return Vec::new();
        }
        let tiles = self.map.tiles.values().as_slice();
        EXCAVATION_RESOURCE_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            let hit_pos = slots.iter().position(|slot| {
                slot.as_ref()
                    .is_some_and(|e| e.grid.matches(&self.map.tiles))
            });
            let entry = if let Some(pos) = hit_pos {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                slots[0].as_ref().unwrap()
            } else {
                let mut reconciled = None;
                for (slot_i, slot) in slots.iter_mut().enumerate() {
                    let Some(e) = slot.as_mut() else {
                        continue;
                    };
                    if !e.grid.same_shape(&self.map.tiles) {
                        continue;
                    }
                    let Some(writes) = self.map.tiles.single_writes_since_state(e.grid.state_id())
                    else {
                        continue;
                    };
                    if writes.len() > 64 {
                        continue;
                    }
                    let mut ok = true;
                    for &(_, _, pos_opt) in writes {
                        let Some(wp) = pos_opt else {
                            ok = false;
                            break;
                        };
                        let Some(idx) = self.map.tiles.index_of(wp) else {
                            ok = false;
                            break;
                        };
                        let res = tiles[idx].resource;
                        let new_kind = if res == Some(enames.antiquity_site) {
                            Some(false)
                        } else if res == Some(enames.shipwreck) {
                            Some(true)
                        } else {
                            None
                        };
                        match e.sites.binary_search_by_key(&idx, |&(i, _, _)| i) {
                            Ok(at) => match new_kind {
                                Some(is_wreck) => e.sites[at] = (idx, wp, is_wreck),
                                None => {
                                    e.sites.remove(at);
                                }
                            },
                            Err(at) => {
                                if let Some(is_wreck) = new_kind {
                                    e.sites.insert(at, (idx, wp, is_wreck));
                                }
                            }
                        }
                    }
                    if ok {
                        e.grid = self.map.tiles.weak_token();
                        reconciled = Some(slot_i);
                        break;
                    }
                }
                if let Some(pos) = reconciled {
                    if pos != 0 {
                        slots[..=pos].rotate_right(1);
                    }
                    slots[0].as_ref().unwrap()
                } else {
                    let mut sites = Vec::new();
                    for (idx, tile) in tiles.iter().enumerate() {
                        if let Some(res) = tile.resource {
                            if res == enames.antiquity_site {
                                sites.push((idx, tile.pos, false));
                            } else if res == enames.shipwreck {
                                sites.push((idx, tile.pos, true));
                            }
                        }
                    }
                    slots.rotate_right(1);
                    slots[0] = Some(ExcavationResourceCacheEntry {
                        grid: self.map.tiles.weak_token(),
                        sites,
                    });
                    slots[0].as_ref().unwrap()
                }
            };
            let mut out = Vec::new();
            for &(_, pos, is_wreck) in &entry.sites {
                if (is_wreck && !can_wreck) || (!is_wreck && !can_dig) {
                    continue;
                }
                if let Some(improvement) = self.excavation_at(pid, pos) {
                    out.push((pos, improvement));
                }
            }
            out
        })
    }

    pub(crate) fn city_specialty_district_capacity(&self, city: &City) -> usize {
        self.host_district_capacity
            .get(&city.id)
            .copied()
            .unwrap_or_else(|| {
                1 + (city.pop.max(1) - 1) as usize / 3
                    + usize::try_from(city.keepsakes.district_slots).unwrap_or(0)
                    // Germany, Free Imperial Cities: one more in every city.
                    + usize::from(self.owns_civ_unique(city.owner, "Germany"))
            })
    }

    /// The city-level gates a new district site must pass before any tile
    /// is looked at: the family caps, the exclusion list, and the specialty
    /// capacity. Split out of `district_sites` unchanged so a planner can
    /// ask whether owning one more plot could open a site at all — when
    /// these refuse, no plot purchase can help
    /// (`ai/advanced/district_planning.rs`).
    pub(crate) fn city_accepts_new_district_site(&self, city: &City, dname: Name) -> bool {
        let spec = &self.rules.districts[dname];
        if !spec.buildable || self.leader_never_builds(city.owner, dname) {
            return false;
        }
        if let Some(limit) = spec.max_per_city {
            let city_family_count = city
                .districts
                .keys()
                .filter(|built| self.district_is_family(*built, dname))
                .count()
                + self.city_foundation_count(city, Some(dname));
            if city_family_count >= limit {
                return false;
            }
        }
        if let Some(limit) = spec.max_per_empire {
            let under_limit = self.cities.with_ids_for_owner(city.owner, |cids| {
                let mut empire_family_count = 0usize;
                for cid in cids {
                    let candidate = &self.cities[cid];
                    empire_family_count += candidate
                        .districts
                        .keys()
                        .filter(|built| self.district_is_family(*built, dname))
                        .count()
                        + self.city_foundation_count(candidate, Some(dname));
                    if empire_family_count >= limit {
                        return false;
                    }
                }
                true
            });
            if !under_limit {
                return false;
            }
        }
        if !spec.excludes.is_empty()
            && spec
                .excludes
                .iter()
                .any(|excluded| self.city_has_district_or_foundation_family(city, excluded))
        {
            return false;
        }
        if spec.specialty {
            let capacity = self.city_specialty_district_capacity(city);
            let mut built = city
                .districts
                .keys()
                .filter(|name| self.rules.districts[name].specialty)
                .count();
            if built >= capacity {
                return false;
            }
            let tiles_slice = self.map.tiles.values().as_slice();
            for &position in &city.owned_tiles {
                let tile = self
                    .map
                    .tiles
                    .index_of(position)
                    .map(|i| &tiles_slice[i])
                    .unwrap_or_else(|| &self.map.tiles[&position]);
                if let Some(foundation) = tile.district_foundation.as_ref() {
                    if self.rules.districts[foundation.district].specialty {
                        built += 1;
                        if built >= capacity {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    pub(in crate::game) fn build_city_site_scan(
        &self,
        city: &City,
        bits: Option<(u128, u128)>,
    ) -> CitySiteScan {
        let names = DistrictSiteNames::get();
        let terrain_flags = &TerrainFlagsTable::get(&self.rules).terrain_flags;
        let tiles_slice = self.map.tiles.values().as_slice();
        let has_mining = self.has_tech_with_bits(city.owner, bits, names.mining);
        let has_bronze_working = self.has_tech_with_bits(city.owner, bits, names.bronze_working);
        let has_irrigation = self.has_tech_with_bits(city.owner, bits, names.irrigation);

        let mut bufs = CITY_SITE_SCAN_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let mut b = std::mem::take(&mut *scratch);
            b.tiles.clear();
            b.adj_districts.clear();
            b.city_adj_districts.clear();
            b.foundations.clear();
            b
        });
        if bufs.tiles.capacity() < city.owned_tiles.len() {
            bufs.tiles.reserve(city.owned_tiles.len());
        }

        let mut scan = CitySiteScan {
            has_offgrid: false,
            tiles: bufs.tiles,
            adj_districts: bufs.adj_districts,
            city_adj_districts: bufs.city_adj_districts,
            foundations: bufs.foundations,
            foundation_specialty_count: 0,
            any_water: false,
            any_land: false,
            any_hills: false,
            any_flat: false,
            any_river: false,
            any_impassable: false,
            any_adj_coast: false,
            any_adj_mountain: false,
            any_adj_city: false,
            any_adj_own_capital: false,
            any_floodplains: false,
            any_forest_jungle: false,
            any_vietnam_feature: false,
            nan_madol: self.player_can_have_cs_bonus(city.owner)
                && self.grants_city_state_unique_bonus(city.owner, "Nan Madol"),
        };

        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let flat_rectangle =
            self.map.sphere().is_none() && self.map.topology == crate::world::Topology::Rectangle;
        let dense_flat =
            (flat_cylinder_width.is_some() || flat_rectangle) && self.map.tiles.is_complete_dense();
        let map_width = self.map.width;
        let map_height = self.map.height;
        let slot_slice = self.map.tiles.slot_slice();
        let adj = self.map.cached_neighbor_indices();
        let city_slots = self.city_by_pos.slots().as_slice();
        let city_is_capital = self.city_capital_flag(city);

        with_site_rule_tables(&self.rules, |stables| {
            for &pos in &city.owned_tiles {
                let pos_idx_opt = if dense_flat && pos.1 >= 0 && pos.1 < map_height {
                    let mut col = pos.0 + (pos.1 >> 1);
                    if flat_cylinder_width.is_some() {
                        if col < 0 || col >= map_width {
                            col = col.rem_euclid(map_width);
                        }
                        Some(slot_slice[(pos.1 * map_width + col) as usize] as usize)
                    } else if col >= 0 && col < map_width {
                        Some(slot_slice[(pos.1 * map_width + col) as usize] as usize)
                    } else {
                        None
                    }
                } else {
                    self.map.tiles.index_of(pos)
                };
                let Some(pos_idx) = pos_idx_opt else {
                    scan.has_offgrid = true;
                    if let Some(foundation) = self.map.tiles[&pos].district_foundation.as_ref() {
                        let d = foundation.district;
                        let fam = stables
                            .district_family
                            .get(d.id() as usize)
                            .copied()
                            .flatten()
                            .unwrap_or_else(|| self.district_family(d));
                        scan.foundations.push((pos, d, fam));
                        if stables
                            .district_specialty
                            .get(d.id() as usize)
                            .copied()
                            .unwrap_or_else(|| self.rules.districts[d].specialty)
                        {
                            scan.foundation_specialty_count += 1;
                        }
                    }
                    continue;
                };
                let tile = &tiles_slice[pos_idx];
                if let Some(foundation) = tile.district_foundation.as_ref() {
                    let d = foundation.district;
                    let fam = stables
                        .district_family
                        .get(d.id() as usize)
                        .copied()
                        .flatten()
                        .unwrap_or_else(|| self.district_family(d));
                    scan.foundations.push((pos, d, fam));
                    if stables
                        .district_specialty
                        .get(d.id() as usize)
                        .copied()
                        .unwrap_or_else(|| self.rules.districts[d].specialty)
                    {
                        scan.foundation_specialty_count += 1;
                    }
                    continue;
                }
                if pos == city.pos {
                    continue;
                }
                let dist = match flat_cylinder_width {
                    Some(width) => crate::hex::wdistance(pos, city.pos, width),
                    None => self.wdist(pos, city.pos),
                };
                if dist > 3 {
                    continue;
                }
                if tile.flooded
                    || tile.fallout_until > self.turn
                    || tile.district.is_some()
                    || tile.wonder.is_some()
                    || tile.improvement == Some(names.national_park)
                {
                    continue;
                }
                let ff = tile.feature.map_or(0, |f| {
                    stables
                        .feature_flags
                        .get(f.id() as usize)
                        .copied()
                        .unwrap_or(0)
                });
                if (ff & FEAT_NATURAL_WONDER) != 0 {
                    continue;
                }
                let feat_blocks_district = (ff & FEAT_BLOCKS_DISTRICT) != 0;
                let feat_impassable = (ff & FEAT_IMPASSABLE) != 0;
                let tf = terrain_flags
                    .get(tile.terrain.id() as usize)
                    .copied()
                    .unwrap_or(0);
                let is_passable = !feat_impassable
                    && if (tf & VIEW_T_UNKNOWN) != 0 {
                        tile.assumed_traversable
                    } else {
                        (tf & VIEW_T_PASSABLE) != 0
                    };
                let wonder_base_ok = !feat_impassable && tile.feature != Some(names.reef);
                let mut res_blocks_district = false;
                let mut res_non_bonus_unlocked = false;
                if let Some(rm) = tile.resource.and_then(|r| {
                    stables
                        .resource_meta
                        .get(r.id() as usize)
                        .copied()
                        .flatten()
                }) {
                    let res_unlocked = match bits {
                        Some((tb, cb)) => {
                            let tech_ok = rm.tech.is_none()
                                || if rm.tech_bit != NO_TECH_BIT {
                                    (tb & (1u128 << rm.tech_bit)) != 0
                                } else {
                                    self.players[city.owner]
                                        .techs
                                        .contains(rm.tech.as_ref().unwrap())
                                };
                            tech_ok
                                && (rm.civic.is_none()
                                    || if rm.civic_bit != NO_TECH_BIT {
                                        (cb & (1u128 << rm.civic_bit)) != 0
                                    } else {
                                        self.players[city.owner]
                                            .civics
                                            .contains(rm.civic.as_ref().unwrap())
                                    })
                        }
                        None => self.unlocked_with_bits(city.owner, bits, &rm.tech, &rm.civic),
                    };
                    if res_unlocked {
                        if !rm.is_bonus_or_artifact {
                            res_blocks_district = true;
                            res_non_bonus_unlocked = true;
                        } else if let Some(imp_tech) = rm.imp_tech {
                            let has_imp_tech = match bits {
                                Some((tb, _)) if rm.imp_tech_bit != NO_TECH_BIT => {
                                    (tb & (1u128 << rm.imp_tech_bit)) != 0
                                }
                                _ => self.has_tech_with_bits(city.owner, bits, imp_tech),
                            };
                            if !has_imp_tech {
                                res_blocks_district = true;
                            }
                        }
                    }
                }
                let district_base_ok = is_passable && !feat_blocks_district && !res_blocks_district;
                if !wonder_base_ok && !district_base_ok {
                    continue;
                }
                let is_water = (tf & VIEW_T_WATER) != 0;
                let has_river = tile.has_river();
                let dist_feat_removable = match tile.feature {
                    Some(f) if f == names.forest => has_mining,
                    Some(f) if f == names.jungle => has_bronze_working,
                    Some(f) if f == names.marsh => has_irrigation,
                    _ => true,
                };

                let mut flags = 0u16;
                if is_water {
                    flags |= SITE_IS_WATER;
                    scan.any_water = true;
                } else {
                    scan.any_land = true;
                }
                if is_passable {
                    flags |= SITE_IS_PASSABLE;
                } else {
                    scan.any_impassable = true;
                }
                if tile.hills {
                    flags |= SITE_HILLS;
                    scan.any_hills = true;
                } else {
                    scan.any_flat = true;
                }
                if has_river {
                    flags |= SITE_RIVER;
                    scan.any_river = true;
                }
                if district_base_ok {
                    flags |= SITE_DIST_BASE_OK;
                }
                if dist_feat_removable {
                    flags |= SITE_DIST_FEAT_REMOVABLE;
                }
                if wonder_base_ok {
                    flags |= SITE_WONDER_BASE_OK;
                }
                if res_non_bonus_unlocked {
                    flags |= SITE_RES_NON_BONUS_UNLOCKED;
                }
                if let Some(f) = tile.feature {
                    if f == names.forest || f == names.jungle {
                        scan.any_forest_jungle = true;
                        scan.any_vietnam_feature = true;
                    } else if f == names.marsh {
                        scan.any_vietnam_feature = true;
                    } else if f == names.floodplains
                        || f == names.grassland_floodplains
                        || f == names.plains_floodplains
                    {
                        scan.any_floodplains = true;
                    }
                }

                let adj_dist_start = scan.adj_districts.len() as u16;
                let fallback_nbrs;
                let nbr_slice = match adj {
                    Some(a) => a[pos_idx].as_slice(),
                    None => {
                        fallback_nbrs = self.map.neighbor_indices(pos_idx);
                        fallback_nbrs.as_slice()
                    }
                };
                for &ni in nbr_slice {
                    let ni = ni as usize;
                    let nt = &tiles_slice[ni];
                    let ntid = nt.terrain.id() as usize;
                    flags |= stables
                        .terrain_adj_flags
                        .get(ntid)
                        .copied()
                        .unwrap_or_else(|| {
                            let ntf = terrain_flags.get(ntid).copied().unwrap_or(0);
                            if (ntf & VIEW_T_WATER) == 0 {
                                SITE_ADJ_LAND
                            } else {
                                0
                            }
                        });
                    if nt.feature == Some(names.oasis) {
                        flags |= SITE_ADJ_AQUEDUCT_FRESH;
                    }
                    let cslot = city_slots.get(ni);
                    if pos_map::CityIndex::names_a_city(cslot) {
                        flags |= SITE_ADJ_CITY;
                        let adj_cid = *cslot.unwrap();
                        if adj_cid == city.id {
                            if city_is_capital {
                                flags |= SITE_ADJ_OWN_CAPITAL;
                            }
                        } else if self.cities.owner_of(adj_cid) == Some(city.owner)
                            && self.city_capital_flag(&self.cities[&adj_cid])
                        {
                            flags |= SITE_ADJ_OWN_CAPITAL;
                        }
                    }
                    if let Some(d) = nt.district {
                        let fam = stables
                            .district_family
                            .get(d.id() as usize)
                            .copied()
                            .flatten()
                            .unwrap_or_else(|| self.district_family(d));
                        scan.adj_districts.push(fam);
                        if !scan.city_adj_districts.contains(&fam) {
                            scan.city_adj_districts.push(fam);
                        }
                    }
                    if nt.resource.is_some() {
                        flags |= SITE_ADJ_RESOURCE;
                    }
                    if nt.improvement.is_some() {
                        flags |= SITE_ADJ_IMPROVEMENT;
                    }
                }
                let adj_dist_len = (scan.adj_districts.len() - adj_dist_start as usize) as u8;
                if (flags & SITE_ADJ_COAST) != 0 {
                    scan.any_adj_coast = true;
                }
                if (flags & SITE_ADJ_MOUNTAIN) != 0 {
                    scan.any_adj_mountain = true;
                }
                if (flags & SITE_ADJ_CITY) != 0 {
                    scan.any_adj_city = true;
                }
                if (flags & SITE_ADJ_OWN_CAPITAL) != 0 {
                    scan.any_adj_own_capital = true;
                }

                scan.tiles.push(CitySiteTile {
                    pos,
                    idx: pos_idx as u32,
                    dist: dist as u8,
                    flags,
                    terrain: tile.terrain,
                    feature: tile.feature,
                    adj_dist_start,
                    adj_dist_len,
                });
            }
        });
        // `city.owned_tiles` is a `Vec<Pos>` in border-growth order, not
        // sorted by `Pos`. Sort once here so early-exit wonder scans
        // (`.take(2)`) and foundation tie-breaks match `sort_unstable()`.
        scan.tiles.sort_unstable_by_shared(|a, b| a.pos.cmp(&b.pos));
        if scan.foundations.len() > 1 {
            scan.foundations
                .sort_unstable_by_shared(|a, b| a.0.cmp(&b.0));
        }
        scan
    }

    /// Push up to 2 legal `Item::Wonder` placements for `wname` directly from `scan`,
    /// stopping as soon as 2 sites are found (since `scan.tiles` is in `Pos` order).
    /// Matches `wonder_sites_for(cid, wname, spec, true).into_iter().take(2)` bit-identically.
    pub(in crate::game) fn push_producible_wonders_from_scan(
        &self,
        city: &City,
        scan: &CitySiteScan,
        wname: Name,
        spec: &crate::rules::WonderSpec,
        items: &mut Vec<Item>,
    ) {
        if !self.host_unavailable_wonders.is_empty()
            && self.host_unavailable_wonders.contains(&wname)
        {
            return;
        }
        if self.wonder_left_to_others(city.owner, wname) {
            return;
        }
        if !self.blocked_wonders.is_empty()
            && self
                .blocked_wonders
                .get(&city.id)
                .is_some_and(|blocked| blocked.contains(&wname))
        {
            return;
        }
        let names = DistrictSiteNames::get();
        let (placement, free_monks) = with_site_rule_tables(&self.rules, |stables| {
            let wid = wname.id() as usize;
            let p = stables
                .wonder_placement
                .get(wid)
                .copied()
                .unwrap_or_else(|| WonderPlacement::parse(spec.placement.as_str()));
            let fm = stables
                .wonder_free_monks
                .get(wid)
                .copied()
                .unwrap_or_else(|| {
                    !spec.effects.is_empty()
                        && spec
                            .effects
                            .get_name(names.free_warrior_monks)
                            .unwrap_or(0.0)
                            > 0.0
                });
            (p, fm)
        });
        if (spec.water && !scan.any_water)
            || (!spec.water && !scan.any_land)
            || (spec.hills == Some(true) && !scan.any_hills)
            || (spec.hills == Some(false) && !scan.any_flat)
            || (spec.river && !scan.any_river)
            || (spec.coast && !spec.water && !scan.any_adj_coast)
            || (spec.adjacent_mountain && !scan.any_adj_mountain)
            || (placement == WonderPlacement::AdjacentCapital && !scan.any_adj_own_capital)
        {
            return;
        }
        if let Some(required) = spec.adjacent_district {
            if required == names.city_center {
                if !scan.any_adj_city {
                    return;
                }
            } else if !scan
                .city_adj_districts
                .contains(&self.district_family(required))
            {
                return;
            }
        }
        if free_monks
            && self.players[city.owner].religion.is_none()
            && self.city_religion(city).is_none()
        {
            return;
        }

        let tiles_slice = self.map.tiles.values().as_slice();
        let mut found = 0usize;
        for st in &scan.tiles {
            if (st.flags & SITE_WONDER_BASE_OK) == 0 {
                continue;
            }
            if ((st.flags & SITE_IS_WATER) != 0) != spec.water {
                continue;
            }
            if spec
                .hills
                .is_some_and(|hills| ((st.flags & SITE_HILLS) != 0) != hills)
            {
                continue;
            }
            if spec.river && (st.flags & SITE_RIVER) == 0 {
                continue;
            }
            if (st.flags & SITE_IS_PASSABLE) == 0 && placement != WonderPlacement::Mountain {
                continue;
            }
            if !spec.terrain.is_empty() && !spec.terrain.contains(&st.terrain) {
                continue;
            }
            if !spec.feature.is_empty() && !st.feature.is_some_and(|f| spec.feature.contains(&f)) {
                continue;
            }
            if (st.flags & SITE_RES_NON_BONUS_UNLOCKED) != 0
                && !city.queue.first().is_some_and(|item| {
                    matches!(item, Item::Wonder { wonder, pos: placed }
                        if *wonder == wname && *placed == st.pos)
                })
                && !city
                    .production_progress
                    .contains_key(&Self::item_progress_key(&Item::Wonder {
                        wonder: wname,
                        pos: st.pos,
                    }))
            {
                continue;
            }
            if spec.coast {
                let valid_coast = if spec.water {
                    st.terrain == names.coast && (st.flags & SITE_ADJ_LAND) != 0
                } else {
                    (st.flags & SITE_ADJ_COAST) != 0
                };
                if !valid_coast {
                    continue;
                }
            }
            if spec.adjacent_mountain && (st.flags & SITE_ADJ_MOUNTAIN) == 0 {
                continue;
            }
            if let Some(required) = spec.adjacent_district {
                let has_required = if required == names.city_center {
                    (st.flags & SITE_ADJ_CITY) != 0
                } else {
                    let req_fam = self.district_family(required);
                    let start = st.adj_dist_start as usize;
                    let end = start + st.adj_dist_len as usize;
                    scan.adj_districts[start..end].contains(&req_fam)
                };
                if !has_required {
                    continue;
                }
            }
            if let Some(required) = spec.adjacent_resource {
                if (st.flags & SITE_ADJ_RESOURCE) == 0
                    || !self
                        .map
                        .neighbor_indices(st.idx as usize)
                        .as_slice()
                        .iter()
                        .any(|&ni| tiles_slice[ni as usize].resource == Some(required))
                {
                    continue;
                }
            }
            if let Some(required) = spec.adjacent_improvement {
                if (st.flags & SITE_ADJ_IMPROVEMENT) == 0
                    || !self
                        .map
                        .neighbor_indices(st.idx as usize)
                        .as_slice()
                        .iter()
                        .any(|&ni| tiles_slice[ni as usize].improvement == Some(required))
                {
                    continue;
                }
            }
            let special_valid = match placement {
                WonderPlacement::AdjacentCapital => (st.flags & SITE_ADJ_OWN_CAPITAL) != 0,
                WonderPlacement::LakeAdjacentLand => (st.flags & SITE_ADJ_LAND) != 0,
                WonderPlacement::PanamaCanal => {
                    if (st.flags & SITE_HILLS) != 0 {
                        false
                    } else {
                        let neighbors = self.nbrs(st.pos);
                        let mut connections = [0usize; 6];
                        let mut conn_len = 0usize;
                        for (index, neighbor) in neighbors.iter().enumerate() {
                            if *neighbor == city.pos
                                || self.map.get(*neighbor).is_some_and(|candidate| {
                                    self.rules.is_water(candidate)
                                        || candidate.district.is_some_and(|district| {
                                            self.district_is_family(district, names.canal)
                                        })
                                })
                            {
                                connections[conn_len] = index;
                                conn_len += 1;
                            }
                        }
                        let connections = &connections[..conn_len];
                        connections.iter().any(|a| {
                            connections.iter().any(|b| {
                                let difference = (*a as i32 - *b as i32).abs();
                                difference.min(6 - difference) >= 2
                            })
                        })
                    }
                }
                WonderPlacement::GoldenGateBridge => {
                    let neighbors = self.nbrs(st.pos);
                    let mut land_sides = [0usize; 6];
                    let mut land_len = 0usize;
                    for (index, neighbor) in neighbors.iter().enumerate() {
                        if self
                            .map
                            .get(*neighbor)
                            .is_some_and(|candidate| !self.rules.is_water(candidate))
                        {
                            land_sides[land_len] = index;
                            land_len += 1;
                        }
                    }
                    let land_sides = &land_sides[..land_len];
                    land_sides.iter().any(|a| {
                        land_sides
                            .iter()
                            .any(|b| (*a as i32 - *b as i32).abs() == 3)
                    })
                }
                _ => true,
            };
            if special_valid {
                items.push(Item::Wonder {
                    wonder: wname,
                    pos: st.pos,
                });
                found += 1;
                if found >= 2 {
                    break;
                }
            }
        }
    }

    /// Push ranked `Item::District` placements for `dname` directly from `scan`,
    /// avoiding per-district `owned_tiles` rescans, `Vec<Pos>` allocations, and
    /// full-site sorts. Matches `producible_items`'s ranked top-2 (+ foundations
    /// + dry Spaceport pad) bit-identically.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::game) fn push_producible_district_from_scan(
        &self,
        city: &City,
        scan: &CitySiteScan,
        dname: Name,
        spec: &crate::rules::DistrictSpec,
        accepts_new_city_gates: bool,
        want_extra_dry_pad: bool,
        items: &mut Vec<Item>,
    ) {
        if !self.blocked_districts.is_empty()
            && self
                .blocked_districts
                .get(&city.id)
                .is_some_and(|blocked| blocked.contains(&dname))
        {
            return;
        }
        let accepts_new = accepts_new_city_gates
            && !self.leader_never_builds(city.owner, dname)
            && spec.max_per_empire.is_none_or(|limit| {
                self.cities.with_ids_for_owner(city.owner, |cids| {
                    let mut empire_family_count = 0usize;
                    for other_cid in cids {
                        let candidate = &self.cities[other_cid];
                        empire_family_count += candidate
                            .districts
                            .keys()
                            .filter(|built| self.district_is_family(*built, dname))
                            .count()
                            + self.city_foundation_count(candidate, Some(dname));
                        if empire_family_count >= limit {
                            return false;
                        }
                    }
                    true
                })
            });

        let (placement, uniform_base) = with_site_rule_tables(&self.rules, |stables| {
            let did = dname.id() as usize;
            let p = stables
                .district_placement
                .get(did)
                .copied()
                .unwrap_or_else(|| DistrictPlacement::parse(spec.placement.as_str()));
            let ub = stables
                .district_uniform_base
                .get(did)
                .copied()
                .unwrap_or_else(|| {
                    spec.adjacency.is_empty()
                        && (spec.effects.is_empty()
                            || spec
                                .effects
                                .get("foreign_continent_gold")
                                .is_none_or(|&gold| gold == 0.0))
                });
            (p, ub)
        });
        let uniform_yields = uniform_base && !scan.nan_madol;

        let mut foundations: Vec<Pos> = Vec::new();
        if !scan.foundations.is_empty() {
            for &(pos, fd, _) in &scan.foundations {
                if fd == dname {
                    foundations.push(pos);
                }
            }
        }
        if !accepts_new {
            if foundations.is_empty() {
                return;
            }
            if foundations.len() == 1 || uniform_yields {
                for pos in foundations {
                    items.push(Item::District {
                        district: dname,
                        pos,
                    });
                }
                return;
            }
            let tiles_slice = self.map.tiles.values().as_slice();
            let mut ranked: Vec<(f64, Pos)> = foundations
                .into_iter()
                .map(|pos| {
                    let y = if let Some(idx) = self.map.tiles.index_of(pos) {
                        self.district_yields_for_city_site(
                            city,
                            dname,
                            pos,
                            idx,
                            scan.nan_madol,
                            tiles_slice,
                        )
                        .total()
                    } else {
                        self.district_yields(dname, pos).total()
                    };
                    (y, pos)
                })
                .collect();
            ranked.sort_by_shared(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(&b.1)));
            for (_, pos) in ranked {
                items.push(Item::District {
                    district: dname,
                    pos,
                });
            }
            return;
        }

        let names = DistrictSiteNames::get();
        let skip_fresh = match placement {
            DistrictPlacement::CoastOrWaterPark => !scan.any_water,
            DistrictPlacement::FlatLand | DistrictPlacement::Canal => {
                !scan.any_land || !scan.any_flat
            }
            DistrictPlacement::Hills | DistrictPlacement::HillsAdjacentCity => {
                !scan.any_land || !scan.any_hills
            }
            DistrictPlacement::NotAdjacentCity | DistrictPlacement::Aqueduct => !scan.any_land,
            DistrictPlacement::Forest => !scan.any_land || !scan.any_forest_jungle,
            DistrictPlacement::VietnamFeature => !scan.any_land || !scan.any_vietnam_feature,
            DistrictPlacement::Dam => !scan.any_land || !scan.any_floodplains,
            DistrictPlacement::Land => !scan.any_land || spec.water,
            DistrictPlacement::Other => {
                (spec.water && !scan.any_water) || (!spec.water && !scan.any_land)
            }
        };

        let tiles_slice = self.map.tiles.values().as_slice();
        let site_yield_total = |pos: Pos, idx: usize| -> f64 {
            self.district_yields_for_city_site(city, dname, pos, idx, scan.nan_madol, tiles_slice)
                .total()
        };

        let mut first_fresh: Option<(Pos, usize)> = None;
        let mut best1: Option<(f64, Pos)> = None;
        let mut best2: Option<(f64, Pos)> = None;
        let mut best_dry: Option<(f64, Pos)> = None;

        if !skip_fresh {
            let player_civ = self.players[city.owner].civ.as_str();
            let vietnam_specialty = player_civ == "Vietnam" && spec.is_land_specialty();
            let gaul_specialty = player_civ == "Gaul" && spec.specialty;
            let has_foundations = !foundations.is_empty();

            #[inline]
            fn is_better(cand: (f64, Pos), cur: (f64, Pos)) -> bool {
                cand.0
                    .partial_cmp(&cur.0)
                    .unwrap()
                    .then_with(|| cur.1.cmp(&cand.1))
                    .is_gt()
            }

            let mut consider_fresh = |pos: Pos, idx: usize| -> bool {
                if uniform_yields {
                    if best1.is_none() {
                        best1 = Some((0.0, pos));
                    } else if best2.is_none() {
                        best2 = Some((0.0, pos));
                    }
                    if want_extra_dry_pad && best_dry.is_none() {
                        let t = &tiles_slice[idx];
                        if t.coastal_lowland == 0 && !t.flooded && !t.submerged {
                            best_dry = Some((0.0, pos));
                        }
                    }
                    return best2.is_some() && (!want_extra_dry_pad || best_dry.is_some());
                }
                if !has_foundations && best1.is_none() && first_fresh.is_none() {
                    first_fresh = Some((pos, idx));
                    return false;
                }
                if let Some((prev, prev_idx)) = first_fresh.take() {
                    let prev_y = site_yield_total(prev, prev_idx);
                    let cand = (prev_y, prev);
                    best1 = Some(cand);
                    if want_extra_dry_pad {
                        let pt = &tiles_slice[prev_idx];
                        if pt.coastal_lowland == 0 && !pt.flooded && !pt.submerged {
                            best_dry = Some(cand);
                        }
                    }
                }
                let y = site_yield_total(pos, idx);
                let cand = (y, pos);
                if best1.is_none_or(|b1| is_better(cand, b1)) {
                    best2 = best1;
                    best1 = Some(cand);
                } else if best2.is_none_or(|b2| is_better(cand, b2)) {
                    best2 = Some(cand);
                }
                if want_extra_dry_pad {
                    let t = &tiles_slice[idx];
                    if t.coastal_lowland == 0
                        && !t.flooded
                        && !t.submerged
                        && best_dry.is_none_or(|bd| is_better(cand, bd))
                    {
                        best_dry = Some(cand);
                    }
                }
                false
            };

            for st in &scan.tiles {
                if (st.flags & SITE_DIST_BASE_OK) == 0 {
                    continue;
                }
                if gaul_specialty && st.dist == 1 {
                    continue;
                }
                if vietnam_specialty {
                    if !matches!(
                        st.feature,
                        Some(f) if f == names.forest || f == names.jungle || f == names.marsh
                    ) {
                        continue;
                    }
                } else if (st.flags & SITE_DIST_FEAT_REMOVABLE) == 0 {
                    continue;
                }
                let is_water = (st.flags & SITE_IS_WATER) != 0;
                let hills = (st.flags & SITE_HILLS) != 0;
                let basic_ok = match placement {
                    DistrictPlacement::CoastOrWaterPark => {
                        is_water
                            && (st.terrain == names.coast || st.terrain == names.lake)
                            && st.feature != Some(names.reef)
                    }
                    DistrictPlacement::FlatLand | DistrictPlacement::Canal => !is_water && !hills,
                    DistrictPlacement::Hills => !is_water && hills,
                    DistrictPlacement::HillsAdjacentCity => !is_water && hills && st.dist == 1,
                    DistrictPlacement::NotAdjacentCity => !is_water,
                    DistrictPlacement::Forest => {
                        !is_water
                            && matches!(st.feature, Some(f) if f == names.forest || f == names.jungle)
                    }
                    DistrictPlacement::VietnamFeature => {
                        !is_water
                            && matches!(
                                st.feature,
                                Some(f) if f == names.forest || f == names.jungle || f == names.marsh
                            )
                    }
                    DistrictPlacement::Aqueduct => !is_water && st.dist == 1,
                    DistrictPlacement::Dam => {
                        !is_water
                            && matches!(
                                st.feature,
                                Some(f) if f == names.floodplains
                                    || f == names.grassland_floodplains
                                    || f == names.plains_floodplains
                            )
                    }
                    DistrictPlacement::Land => !is_water && !spec.water,
                    DistrictPlacement::Other => is_water == spec.water,
                };
                if !basic_ok {
                    continue;
                }
                let valid = match placement {
                    DistrictPlacement::CoastOrWaterPark => (st.flags & SITE_ADJ_LAND) != 0,
                    DistrictPlacement::NotAdjacentCity => (st.flags & SITE_ADJ_CITY) == 0,
                    DistrictPlacement::Aqueduct => {
                        if (st.flags & SITE_ADJ_AQUEDUCT_FRESH) != 0 {
                            true
                        } else if (st.flags & SITE_RIVER) == 0 {
                            false
                        } else {
                            let center_edge = self.map.direction_to(st.pos, city.pos);
                            tiles_slice[st.idx as usize]
                                .river_edges
                                .iter()
                                .enumerate()
                                .any(|(edge, present)| *present && Some(edge) != center_edge)
                        }
                    }
                    DistrictPlacement::Dam => self.dam_has_available_river(st.pos),
                    DistrictPlacement::Canal => {
                        let mut connections = [0usize; 6];
                        let mut conn_len = 0usize;
                        for (index, neighbor) in self.nbrs(st.pos).iter().enumerate() {
                            if *neighbor == city.pos
                                || self
                                    .map
                                    .get(*neighbor)
                                    .is_some_and(|tile| self.rules.is_water(tile))
                            {
                                connections[conn_len] = index;
                                conn_len += 1;
                            }
                        }
                        let connections = &connections[..conn_len];
                        connections.iter().any(|a| {
                            connections.iter().any(|b| {
                                let difference = (*a as i32 - *b as i32).abs();
                                difference.min(6 - difference) >= 2
                            })
                        })
                    }
                    _ => true,
                };
                if valid && consider_fresh(st.pos, st.idx as usize) {
                    break;
                }
            }
        }

        // Emit foundations first (matching `b.0.cmp(&a.0)`), then top 2 fresh sites,
        // then `best_dry` if distinct from both.
        if foundations.len() == 1 || (uniform_yields && !foundations.is_empty()) {
            for pos in foundations {
                items.push(Item::District {
                    district: dname,
                    pos,
                });
            }
        } else if foundations.len() > 1 {
            let mut ranked_f: Vec<(f64, Pos)> = foundations
                .into_iter()
                .map(|pos| {
                    let y = if let Some(idx) = self.map.tiles.index_of(pos) {
                        site_yield_total(pos, idx)
                    } else {
                        self.district_yields(dname, pos).total()
                    };
                    (y, pos)
                })
                .collect();
            ranked_f.sort_by_shared(|a, b| b.0.partial_cmp(&a.0).unwrap().then(a.1.cmp(&b.1)));
            for (_, pos) in ranked_f {
                items.push(Item::District {
                    district: dname,
                    pos,
                });
            }
        }
        if let Some((only, _)) = first_fresh {
            items.push(Item::District {
                district: dname,
                pos: only,
            });
            return;
        }
        if let Some((_, p1)) = best1 {
            items.push(Item::District {
                district: dname,
                pos: p1,
            });
            if let Some((_, p2)) = best2 {
                items.push(Item::District {
                    district: dname,
                    pos: p2,
                });
                if let Some((_, pd)) = best_dry {
                    if pd != p1 && pd != p2 {
                        items.push(Item::District {
                            district: dname,
                            pos: pd,
                        });
                    }
                }
            }
        }
    }

    pub fn district_sites(&self, cid: u32, dname: impl AsName) -> Vec<Pos> {
        let dname = dname.as_name();
        // A positive answer from the host is stronger than our reconstructed
        // placement model. These coordinates are kept only for the short refusal
        // window and only when their tile is on the mirrored board; if the export
        // did not reveal one, retain the ordinary fallback below.
        if !self.host_district_sites.is_empty() {
            if let Some(sites) = self
                .host_district_sites
                .get(&cid)
                .and_then(|by_district| by_district.get(&dname))
            {
                let sites: Vec<Pos> = sites
                    .iter()
                    .copied()
                    .filter(|position| self.map.tiles.contains_key(position))
                    .collect();
                if !sites.is_empty() {
                    return sites;
                }
            }
        }
        // A district the HOST refused to place IN THIS CITY. Empty in an ordinary
        // game; see `blocked_districts` for why this is per city and not global.
        if !self.blocked_districts.is_empty()
            && self
                .blocked_districts
                .get(&cid)
                .is_some_and(|blocked| blocked.contains(&dname))
        {
            return vec![];
        }
        let city = &self.cities[&cid];
        let spec = &self.rules.districts[dname];
        let tiles_slice = self.map.tiles.values().as_slice();
        if !self.city_accepts_new_district_site(city, dname) {
            let mut out: Vec<Pos> = city
                .owned_tiles
                .iter()
                .copied()
                .filter(|position| {
                    self.map.tiles[position]
                        .district_foundation
                        .as_ref()
                        .is_some_and(|foundation| foundation.district == dname)
                })
                .collect();
            out.sort_unstable();
            return self.host_offered_district_sites(cid, dname, out);
        }
        let mut out: Vec<Pos> = Vec::new();
        let names = DistrictSiteNames::get();
        let player = &self.players[city.owner];
        let bits = self.player_tech_civic_bits(city.owner);
        let vietnam_specialty = player.civ == "Vietnam" && spec.is_land_specialty();
        let gaul_specialty = player.civ == "Gaul" && spec.specialty;
        let has_mining = self.has_tech_with_bits(city.owner, bits, names.mining);
        let has_bronze_working = self.has_tech_with_bits(city.owner, bits, names.bronze_working);
        let has_irrigation = self.has_tech_with_bits(city.owner, bits, names.irrigation);
        let national_park = names.national_park;
        let forest = names.forest;
        let jungle = names.jungle;
        let marsh = names.marsh;
        let reef = names.reef;
        let coast = names.coast;
        let lake = names.lake;
        let mountain = names.mountain;
        let oasis = names.oasis;
        let floodplains = names.floodplains;
        let grassland_floodplains = names.grassland_floodplains;
        let plains_floodplains = names.plains_floodplains;
        let placement = DistrictPlacement::parse(spec.placement.as_str());
        for &pos in &city.owned_tiles {
            let pos_idx = self.map.tiles.index_of(pos);
            let t = pos_idx
                .map(|i| &tiles_slice[i])
                .unwrap_or_else(|| &self.map.tiles[&pos]);
            if let Some(foundation) = t.district_foundation.as_ref() {
                if foundation.district == dname {
                    out.push(pos);
                }
                continue;
            }
            if pos == city.pos {
                continue;
            }
            let dist = self.wdist(pos, city.pos);
            if dist > 3 || (gaul_specialty && dist == 1) {
                continue;
            }
            if t.flooded
                || t.fallout_until > self.turn
                || t.district.is_some()
                || t.wonder.is_some()
                || t.improvement == Some(national_park)
                || !self.rules.is_passable(t)
            {
                continue;
            }
            if vietnam_specialty
                && !matches!(t.feature, Some(f) if f == forest || f == jungle || f == marsh)
            {
                continue;
            }
            if let Some(feature) = t.feature {
                if !vietnam_specialty
                    && ((feature == forest && !has_mining)
                        || (feature == jungle && !has_bronze_working)
                        || (feature == marsh && !has_irrigation))
                {
                    continue;
                }
                if self
                    .rules
                    .features
                    .get_interned(feature)
                    .is_some_and(|feature| feature.natural_wonder || feature.blocks_district)
                {
                    continue;
                }
            }
            let is_water = self.rules.is_water(t);
            // Quick terrain/water/feature check before resource and neighbor
            // lookups: rejects wrong-domain tiles in O(1).
            let basic_ok = match placement {
                DistrictPlacement::CoastOrWaterPark => {
                    is_water && (t.terrain == coast || t.terrain == lake) && t.feature != Some(reef)
                }
                DistrictPlacement::FlatLand | DistrictPlacement::Canal => !is_water && !t.hills,
                DistrictPlacement::Hills => !is_water && t.hills,
                DistrictPlacement::HillsAdjacentCity => !is_water && t.hills && dist == 1,
                DistrictPlacement::NotAdjacentCity => !is_water,
                DistrictPlacement::Forest => {
                    !is_water && matches!(t.feature, Some(f) if f == forest || f == jungle)
                }
                DistrictPlacement::VietnamFeature => {
                    !is_water
                        && matches!(
                            t.feature,
                            Some(f) if f == forest || f == jungle || f == marsh
                        )
                }
                DistrictPlacement::Aqueduct => !is_water && dist == 1,
                DistrictPlacement::Dam => {
                    !is_water
                        && matches!(
                            t.feature,
                            Some(f) if f == floodplains
                                || f == grassland_floodplains
                                || f == plains_floodplains
                        )
                }
                DistrictPlacement::Land => !is_water && !spec.water,
                DistrictPlacement::Other => is_water == spec.water,
            };
            if !basic_ok {
                continue;
            }
            // Undiscovered deposits cannot veto a site the owner observes as
            // resource-free, including through the removal-technology check.
            // Antiquity Sites and Shipwrecks are buried, not deposits: they
            // are invisible until Natural History or Cultural Heritage and
            // never reserve a tile. Building over one destroys it, exactly as
            // a Bonus resource is destroyed.
            if let Some(res_spec) = t
                .resource
                .and_then(|r| self.rules.resources.get_interned(r))
            {
                if self.unlocked_with_bits(city.owner, bits, &res_spec.tech, &res_spec.civic) {
                    if !matches!(res_spec.class.as_str(), "bonus" | "artifact") {
                        continue;
                    }
                    if self.rules.improvements[&res_spec.improvement]
                        .tech
                        .is_some_and(|tech| !self.has_tech_with_bits(city.owner, bits, tech))
                    {
                        continue;
                    }
                }
            }
            let valid = match placement {
                DistrictPlacement::CoastOrWaterPark => match pos_idx {
                    Some(idx) => self
                        .map
                        .neighbor_indices(idx)
                        .as_slice()
                        .iter()
                        .any(|&ni| !self.rules.is_water(&tiles_slice[ni as usize])),
                    None => self.nbrs(pos).iter().any(|neighbor| {
                        self.map
                            .get(*neighbor)
                            .is_some_and(|tile| !self.rules.is_water(tile))
                    }),
                },
                DistrictPlacement::NotAdjacentCity => match pos_idx {
                    Some(idx) => !self
                        .map
                        .neighbor_indices(idx)
                        .as_slice()
                        .iter()
                        .any(|&ni| self.city_by_pos.get_index(ni as usize).is_some()),
                    None => !self
                        .nbrs(pos)
                        .iter()
                        .any(|neighbor| self.city_at(*neighbor).is_some()),
                },
                DistrictPlacement::Aqueduct => {
                    let center_edge = self.map.direction_to(pos, city.pos);
                    let river_source = t
                        .river_edges
                        .iter()
                        .enumerate()
                        .any(|(edge, present)| *present && Some(edge) != center_edge);
                    river_source
                        || match pos_idx {
                            Some(idx) => {
                                self.map.neighbor_indices(idx).as_slice().iter().any(|&ni| {
                                    let tile = &tiles_slice[ni as usize];
                                    tile.terrain == mountain
                                        || tile.feature == Some(oasis)
                                        || tile.terrain == lake
                                })
                            }
                            None => self.nbrs(pos).iter().any(|neighbor| {
                                self.map.get(*neighbor).is_some_and(|tile| {
                                    tile.terrain == mountain
                                        || tile.feature == Some(oasis)
                                        || tile.terrain == lake
                                })
                            }),
                        }
                }
                DistrictPlacement::Dam => self.dam_has_available_river(pos),
                DistrictPlacement::Canal => {
                    let mut connections = [0usize; 6];
                    let mut conn_len = 0usize;
                    for (index, neighbor) in self.nbrs(pos).iter().enumerate() {
                        if *neighbor == city.pos
                            || self
                                .map
                                .get(*neighbor)
                                .is_some_and(|tile| self.rules.is_water(tile))
                        {
                            connections[conn_len] = index;
                            conn_len += 1;
                        }
                    }
                    let connections = &connections[..conn_len];
                    connections.iter().any(|a| {
                        connections.iter().any(|b| {
                            let difference = (*a as i32 - *b as i32).abs();
                            difference.min(6 - difference) >= 2
                        })
                    })
                }
                _ => true,
            };
            if !valid {
                continue;
            }
            out.push(pos);
        }
        out.sort_unstable();
        self.host_offered_district_sites(cid, dname, out)
    }

    /// Whether a reef keeps every wonder off `tile`. The shipped rules let a
    /// wonder stand on a feature that can be cleared, or on one its own
    /// `Building_ValidFeatures` row names. A reef cannot be cleared
    /// (`Features` gives it no `Removable`) and no row names it. Live, to
    /// 2026-12-12: 101 water wonders went onto a tile already seen, none of
    /// them a reef (5.4% of the coast beside land is), and the three cities
    /// whose only free coast beside a finished Harbor was reef were not offered
    /// the Statue of Liberty (`civvis-t11-20261212T055216Z`, Solokha).
    pub(crate) fn reef_bars_a_wonder(tile: &crate::game::Tile) -> bool {
        tile.feature == Some(crate::name!("reef"))
    }

    pub fn wonder_sites(&self, cid: u32, wname: &str) -> Vec<Pos> {
        let (&wname, spec) = self
            .rules
            .wonders
            .get_key_value(wname)
            .unwrap_or_else(|| panic!("no ruleset entry named {wname:?}"));
        self.wonder_sites_for(cid, wname, spec, false)
    }

    pub(in crate::game) fn wonder_sites_for(
        &self,
        cid: u32,
        wname: Name,
        spec: &crate::rules::WonderSpec,
        skip_prereqs: bool,
    ) -> Vec<Pos> {
        let city = &self.cities[&cid];
        if !self.host_unavailable_wonders.is_empty()
            && self.host_unavailable_wonders.contains(&wname)
        {
            return Vec::new();
        }
        if self.wonder_left_to_others(city.owner, wname) {
            return Vec::new();
        }
        // A positive host answer is stronger than our reconstructed placement
        // model. Keep only fresh mirrored tiles; an incomplete map must retain
        // the ordinary fallback rather than fabricate a wonder site.
        if !self.host_wonder_sites.is_empty() {
            if let Some(sites) = self
                .host_wonder_sites
                .get(&cid)
                .and_then(|by_wonder| by_wonder.get(&wname))
            {
                let sites: Vec<Pos> = sites
                    .iter()
                    .copied()
                    .filter(|position| self.map.tiles.contains_key(position))
                    .collect();
                if !sites.is_empty() {
                    return sites;
                }
            }
        }
        // A host that has already said it has no ground for this wonder HERE is
        // answering about the city, not about one tile, so there is nothing left to
        // offer and no point re-deriving a site next turn. See `blocked_wonders`.
        if !self.blocked_wonders.is_empty()
            && self
                .blocked_wonders
                .get(&cid)
                .is_some_and(|blocked| blocked.contains(&wname))
        {
            return Vec::new();
        }
        let bits = self.player_tech_civic_bits(city.owner);
        if !skip_prereqs
            && (!self.unlocked_with_bits(city.owner, bits, &spec.tech, &spec.civic)
                || (spec.founded_religion && self.players[city.owner].religion.is_none())
                || spec
                    .requires_buildings
                    .iter()
                    .any(|required| !self.city_has_building_family(city, *required))
                || (!spec.requires_any_buildings.is_empty()
                    && !spec
                        .requires_any_buildings
                        .iter()
                        .any(|required| self.city_has_building_family(city, *required)))
                || self.wonder_built(wname.as_str()))
        {
            return Vec::new();
        }
        let names = DistrictSiteNames::get();
        if !spec.effects.is_empty()
            && spec
                .effects
                .get_name(names.free_warrior_monks)
                .unwrap_or(0.0)
                > 0.0
            && self.players[city.owner].religion.is_none()
            && self.city_religion(city).is_none()
        {
            return Vec::new();
        }
        let national_park = names.national_park;
        let coast = names.coast;
        let mountain = names.mountain;
        let city_center = names.city_center;
        let canal = names.canal;
        let reef = names.reef;
        let placement = WonderPlacement::parse(spec.placement.as_str());
        let needs_neighbors = spec.coast
            || spec.adjacent_mountain
            || spec.adjacent_district.is_some()
            || spec.adjacent_resource.is_some()
            || spec.adjacent_improvement.is_some()
            || matches!(
                placement,
                WonderPlacement::AdjacentCapital
                    | WonderPlacement::PanamaCanal
                    | WonderPlacement::GoldenGateBridge
                    | WonderPlacement::LakeAdjacentLand
            );
        let tiles_slice = self.map.tiles.values().as_slice();
        let mut out = Vec::new();
        for &pos in &city.owned_tiles {
            if pos == city.pos || self.wdist(pos, city.pos) > 3 {
                continue;
            }
            let pos_idx = self.map.tiles.index_of(pos);
            let tile = pos_idx
                .map(|i| &tiles_slice[i])
                .unwrap_or_else(|| &self.map.tiles[&pos]);
            if tile.flooded
                || tile.fallout_until > self.turn
                || tile.district.is_some()
                || tile.district_foundation.is_some()
                || tile.wonder.is_some()
                || tile.improvement == Some(national_park)
                || spec.hills.is_some_and(|hills| tile.hills != hills)
                || (spec.river && !tile.has_river())
                || (!spec.terrain.is_empty() && !spec.terrain.contains(&tile.terrain))
                || (!spec.feature.is_empty()
                    && !tile
                        .feature
                        .is_some_and(|feature| spec.feature.contains(&feature)))
                || tile.feature == Some(reef)
                || self.rules.is_water(tile) != spec.water
                || (!self.rules.is_passable(tile) && placement != WonderPlacement::Mountain)
                || tile.feature.is_some_and(|feature| {
                    let feature = &self.rules.features[feature];
                    feature.natural_wonder || feature.impassable
                })
                || tile.resource.is_some_and(|resource| {
                    // A buried Artifact reserves nothing — see `district_sites`.
                    // As with districts, an undiscovered deposit cannot veto
                    // a site its owner observes as resource-free. Discovery
                    // also cannot invalidate a wonder already placed here,
                    // including one paused in favor of another queue head.
                    self.rules
                        .resources
                        .get_interned(resource)
                        .is_some_and(|res_spec| {
                            self.unlocked_with_bits(
                                city.owner,
                                bits,
                                &res_spec.tech,
                                &res_spec.civic,
                            ) && !matches!(res_spec.class.as_str(), "bonus" | "artifact")
                        })
                        && !city.queue.first().is_some_and(|item| {
                            matches!(item, Item::Wonder { wonder, pos: placed }
                                if *wonder == wname && *placed == pos)
                        })
                        && !city
                            .production_progress
                            .contains_key(&Self::item_progress_key(&Item::Wonder {
                                wonder: wname,
                                pos,
                            }))
                })
            {
                continue;
            }
            if !needs_neighbors {
                out.push(pos);
                continue;
            }
            if let Some(idx) = pos_idx {
                let nbr_idxs = self.map.neighbor_indices(idx);
                let nbrs_slice = nbr_idxs.as_slice();
                if spec.coast {
                    let valid_coast = if spec.water {
                        tile.terrain == coast
                            && nbrs_slice
                                .iter()
                                .any(|&ni| !self.rules.is_water(&tiles_slice[ni as usize]))
                    } else {
                        nbrs_slice
                            .iter()
                            .any(|&ni| tiles_slice[ni as usize].terrain == coast)
                    };
                    if !valid_coast {
                        continue;
                    }
                }
                if spec.adjacent_mountain
                    && !nbrs_slice
                        .iter()
                        .any(|&ni| tiles_slice[ni as usize].terrain == mountain)
                {
                    continue;
                }
                if let Some(required) = spec.adjacent_district {
                    let has_required = if required == city_center {
                        nbrs_slice
                            .iter()
                            .any(|&ni| self.city_by_pos.get_index(ni as usize).is_some())
                    } else {
                        nbrs_slice.iter().any(|&ni| {
                            tiles_slice[ni as usize]
                                .district
                                .is_some_and(|district| self.district_is_family(district, required))
                        })
                    };
                    if !has_required {
                        continue;
                    }
                }
                if let Some(required) = spec.adjacent_resource {
                    if !nbrs_slice
                        .iter()
                        .any(|&ni| tiles_slice[ni as usize].resource == Some(required))
                    {
                        continue;
                    }
                }
                if let Some(required) = spec.adjacent_improvement {
                    if !nbrs_slice
                        .iter()
                        .any(|&ni| tiles_slice[ni as usize].improvement == Some(required))
                    {
                        continue;
                    }
                }
                let special_valid = match placement {
                    WonderPlacement::AdjacentCapital => nbrs_slice.iter().any(|&ni| {
                        self.city_by_pos
                            .get_index(ni as usize)
                            .is_some_and(|candidate| {
                                self.cities[&candidate].owner == city.owner
                                    && self.city_capital_flag(&self.cities[&candidate])
                            })
                    }),
                    WonderPlacement::LakeAdjacentLand => nbrs_slice
                        .iter()
                        .any(|&ni| !self.rules.is_water(&tiles_slice[ni as usize])),
                    WonderPlacement::PanamaCanal => {
                        if tile.hills {
                            false
                        } else {
                            let neighbors = self.nbrs(pos);
                            let mut connections = [0usize; 6];
                            let mut conn_len = 0usize;
                            for (index, neighbor) in neighbors.iter().enumerate() {
                                if *neighbor == city.pos
                                    || self.map.get(*neighbor).is_some_and(|candidate| {
                                        self.rules.is_water(candidate)
                                            || candidate.district.is_some_and(|district| {
                                                self.district_is_family(district, canal)
                                            })
                                    })
                                {
                                    connections[conn_len] = index;
                                    conn_len += 1;
                                }
                            }
                            let connections = &connections[..conn_len];
                            connections.iter().any(|a| {
                                connections.iter().any(|b| {
                                    let difference = (*a as i32 - *b as i32).abs();
                                    difference.min(6 - difference) >= 2
                                })
                            })
                        }
                    }
                    WonderPlacement::GoldenGateBridge => {
                        let neighbors = self.nbrs(pos);
                        let mut land_sides = [0usize; 6];
                        let mut land_len = 0usize;
                        for (index, neighbor) in neighbors.iter().enumerate() {
                            if self
                                .map
                                .get(*neighbor)
                                .is_some_and(|candidate| !self.rules.is_water(candidate))
                            {
                                land_sides[land_len] = index;
                                land_len += 1;
                            }
                        }
                        let land_sides = &land_sides[..land_len];
                        land_sides.iter().any(|a| {
                            land_sides
                                .iter()
                                .any(|b| (*a as i32 - *b as i32).abs() == 3)
                        })
                    }
                    _ => true,
                };
                if special_valid {
                    out.push(pos);
                }
                continue;
            }
            let neighbors = self.nbrs(pos);
            if spec.coast {
                let valid_coast = if spec.water {
                    tile.terrain == coast
                        && neighbors.iter().any(|neighbor| {
                            self.map
                                .get(*neighbor)
                                .is_some_and(|candidate| !self.rules.is_water(candidate))
                        })
                } else {
                    neighbors.iter().any(|neighbor| {
                        self.map
                            .get(*neighbor)
                            .is_some_and(|candidate| candidate.terrain == coast)
                    })
                };
                if !valid_coast {
                    continue;
                }
            }
            if spec.adjacent_mountain
                && !neighbors.iter().any(|neighbor| {
                    self.map
                        .get(*neighbor)
                        .is_some_and(|candidate| candidate.terrain == mountain)
                })
            {
                continue;
            }
            if let Some(required) = spec.adjacent_district {
                let has_required = if required == city_center {
                    neighbors
                        .iter()
                        .any(|neighbor| self.city_at(*neighbor).is_some())
                } else {
                    neighbors.iter().any(|neighbor| {
                        self.map.get(*neighbor).is_some_and(|candidate| {
                            candidate
                                .district
                                .is_some_and(|district| self.district_is_family(district, required))
                        })
                    })
                };
                if !has_required {
                    continue;
                }
            }
            if let Some(required) = spec.adjacent_resource {
                if !neighbors.iter().any(|neighbor| {
                    self.map
                        .get(*neighbor)
                        .is_some_and(|candidate| candidate.resource == Some(required))
                }) {
                    continue;
                }
            }
            if let Some(required) = spec.adjacent_improvement {
                if !neighbors.iter().any(|neighbor| {
                    self.map
                        .get(*neighbor)
                        .is_some_and(|candidate| candidate.improvement == Some(required))
                }) {
                    continue;
                }
            }
            let special_valid = match placement {
                WonderPlacement::AdjacentCapital => neighbors.iter().any(|neighbor| {
                    self.city_at(*neighbor).is_some_and(|candidate| {
                        self.cities[&candidate].owner == city.owner
                            && self.city_capital_flag(&self.cities[&candidate])
                    })
                }),
                WonderPlacement::PanamaCanal => {
                    if tile.hills {
                        false
                    } else {
                        let mut connections = [0usize; 6];
                        let mut conn_len = 0usize;
                        for (index, neighbor) in neighbors.iter().enumerate() {
                            if *neighbor == city.pos
                                || self.map.get(*neighbor).is_some_and(|candidate| {
                                    self.rules.is_water(candidate)
                                        || candidate.district.is_some_and(|district| {
                                            self.district_is_family(district, canal)
                                        })
                                })
                            {
                                connections[conn_len] = index;
                                conn_len += 1;
                            }
                        }
                        let connections = &connections[..conn_len];
                        connections.iter().any(|a| {
                            connections.iter().any(|b| {
                                let difference = (*a as i32 - *b as i32).abs();
                                difference.min(6 - difference) >= 2
                            })
                        })
                    }
                }
                WonderPlacement::GoldenGateBridge => {
                    let mut land_sides = [0usize; 6];
                    let mut land_len = 0usize;
                    for (index, neighbor) in neighbors.iter().enumerate() {
                        if self
                            .map
                            .get(*neighbor)
                            .is_some_and(|candidate| !self.rules.is_water(candidate))
                        {
                            land_sides[land_len] = index;
                            land_len += 1;
                        }
                    }
                    let land_sides = &land_sides[..land_len];
                    land_sides.iter().any(|a| {
                        land_sides
                            .iter()
                            .any(|b| (*a as i32 - *b as i32).abs() == 3)
                    })
                }
                WonderPlacement::LakeAdjacentLand => neighbors.iter().any(|neighbor| {
                    self.map
                        .get(*neighbor)
                        .is_some_and(|candidate| !self.rules.is_water(candidate))
                }),
                _ => true,
            };
            if special_valid {
                out.push(pos);
            }
        }
        out.sort_unstable();
        out
    }

    pub(in crate::game) fn project_has_active_district(
        &self,
        city: &City,
        project: &crate::rules::ProjectSpec,
    ) -> bool {
        project.district.is_none_or(|district| {
            std::iter::once(district)
                .chain(
                    project
                        .alternate_districts
                        .iter()
                        .map(|name| Name::new(name.as_str())),
                )
                .any(|family| self.city_has_active_district_family(city, family))
        })
    }

    #[cfg(test)]
    pub(in crate::game) fn district_type_available(&self, pid: usize, district: Name) -> bool {
        let spec = &self.rules.districts[district];
        spec.buildable
            && spec.specialty
            && district != crate::name!("thanh")
            && self.unlocked(pid, &spec.tech, &spec.civic)
            && spec
                .unique_to
                .as_deref()
                .is_none_or(|civilization| self.owns_civ_unique(pid, civilization))
            // ★ By the name in hand: this interned the district's text
            // again, taking the registry lock, for every district in the
            // ruleset, and the discount below asks it of every district.
            && !self.rules.districts.values().any(|candidate| {
                candidate.replaces == Some(district)
                    && candidate
                        .unique_to
                        .as_deref()
                        .is_some_and(|owner| self.owns_civ_unique(pid, owner))
            })
    }

    /// Gathering Storm's district discount compares the number of completed
    /// specialty districts (B) with the number of unlocked district families
    /// (A), then discounts an underbuilt family T when C(T) < B / A.
    ///
    /// Completed districts are counted when a technology or a civic completes
    /// (`refresh_district_tally`), and districts under construction at once.
    /// So a Harbor that finishes makes the next one cheap again until the
    /// next technology. Of 10,953 prices offered in 14 logged games
    /// (2026-12-24), 169 disagreed when every district counted on the turn it
    /// finished, and 59 disagree this way.
    #[cfg(test)]
    pub(in crate::game) fn district_underbuilt_discount(
        &self,
        pid: usize,
        district: &str,
        purchased: bool,
    ) -> f64 {
        self.district_underbuilt_discount_name(pid, Name::new(district), purchased)
    }

    pub(in crate::game) fn district_underbuilt_discount_name(
        &self,
        pid: usize,
        district: Name,
        purchased: bool,
    ) -> f64 {
        let names = DistrictSiteNames::get();
        let spec = &self.rules.districts[district];
        if !spec.specialty || district == names.preserve || district == names.thanh {
            return 0.0;
        }
        let available = self.available_district_families(pid);
        let a = available.len();
        if a == 0 {
            return 0.0;
        }
        let target_family = self.district_family(district);
        let counted;
        let tally = match &self.players[pid].district_tally {
            Some(tally) => tally,
            None => {
                counted = self.count_districts(pid, &available);
                &counted
            }
        };
        let completed = usize::from(tally.completed);
        let mut target_placed = tally
            .families
            .iter()
            .find(|(family, _)| *family == target_family)
            .map_or(0, |(_, count)| usize::from(*count));
        self.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                target_placed += self.city_foundation_count(&self.cities[cid], Some(target_family));
            }
        });
        if completed < a
            || target_placed as f64 + f64::EPSILON >= completed as f64 / a as f64
            || (purchased && target_placed == 0)
        {
            return 0.0;
        }
        if target_family == names.government_plaza || target_family == names.diplomatic_quarter {
            0.25
        } else {
            0.40
        }
    }

    /// The specialty district families this player has unlocked.
    fn available_district_families(&self, pid: usize) -> Vec<Name> {
        let names = DistrictSiteNames::get();
        let bits = self.player_tech_civic_bits(pid);
        let player_civ = self.players[pid].civ.as_str();
        let mut uses_civ6_cache: Option<bool> = None;
        let mut owns_civ = |civ: &str| -> bool {
            civ == player_civ && *uses_civ6_cache.get_or_insert_with(|| self.uses_civ6_content(pid))
        };
        let mut replaced_by_civ: Vec<Name> = Vec::new();
        for cand_spec in self.rules.districts.values() {
            if let Some(base) = cand_spec.replaces {
                if cand_spec.unique_to.as_deref().is_some_and(&mut owns_civ) {
                    replaced_by_civ.push(base);
                }
            }
        }
        let mut available: Vec<Name> = Vec::with_capacity(16);
        for (&candidate, cand_spec) in &self.rules.districts {
            if cand_spec.buildable
                && cand_spec.specialty
                && candidate != names.thanh
                && self.unlocked_with_bits(pid, bits, &cand_spec.tech, &cand_spec.civic)
                && cand_spec.unique_to.as_deref().is_none_or(&mut owns_civ)
                && (replaced_by_civ.is_empty() || !replaced_by_civ.contains(&candidate))
            {
                let family = self.district_family(candidate);
                if !available.contains(&family) {
                    available.push(family);
                }
            }
        }
        available
    }

    /// This player's districts as they stand: how many of each family, and how
    /// many belong to an `available` one.
    fn count_districts(&self, pid: usize, available: &[Name]) -> DistrictTally {
        let thanh = DistrictSiteNames::get().thanh;
        let mut tally = DistrictTally::default();
        self.cities.with_ids_for_owner(pid, |cids| {
            for cid in cids {
                for &built in self.cities[cid].districts.keys() {
                    let family = self.district_family(built);
                    if built != thanh && available.contains(&family) {
                        tally.completed += 1;
                    }
                    match tally
                        .families
                        .iter_mut()
                        .find(|(known, _)| *known == family)
                    {
                        Some((_, count)) => *count += 1,
                        None => tally.families.push((family, 1)),
                    }
                }
            }
        });
        tally
    }

    /// Count this player's districts again for the discount, on a completed
    /// technology or civic. The host completes those before its cities work,
    /// so a district finished in the same turn joins its own family's count
    /// and not the total.
    pub(in crate::game) fn refresh_district_tally(&mut self, pid: usize) {
        let available = self.available_district_families(pid);
        let mut tally = self.count_districts(pid, &available);
        tally.completed = tally
            .completed
            .saturating_sub(self.players[pid].districts_finished_now);
        self.players[pid].district_tally = Some(tally);
    }

    pub(in crate::game) fn district_cost_for_placement(
        &self,
        pid: usize,
        district: &str,
        purchased: bool,
    ) -> f64 {
        let dname = Name::new(district);
        let spec = &self.rules.districts[dname];
        let names = DistrictSiteNames::get();
        if self.district_is_family(dname, names.spaceport) {
            return spec.cost;
        }
        // COST_PROGRESSION_NUM_UNDER_AVG_PLUS_TECH discounts the *base*
        // to whole Production. At 40% tree progress a discounted Holy Site
        // starts at 32, scales to 147 and costs 73 Online (host menu in
        // civvis-t11-20261212T012206Z, turn 118). Scaling 54 first gives 74.
        let discount = self.district_underbuilt_discount_name(pid, dname, purchased);
        let base = (spec.cost * (1.0 - discount)).floor();
        // game_progress_ratio already truncated the leading tree to a
        // whole percent. Recover that integer before multiplying so a
        // floating point approximation cannot drop a whole Production.
        let percent = (100.0 * self.game_progress_ratio(pid)).round();
        (base * (100.0 + 9.0 * percent) / 100.0).floor()
    }

    /// Keep only the sites the host's own placement offer includes, when the
    /// export carried the complete offer for this district in this city.
    pub(in crate::game) fn host_offered_district_sites(
        &self,
        cid: u32,
        dname: Name,
        mut sites: Vec<Pos>,
    ) -> Vec<Pos> {
        if self.host_district_plots.is_empty() {
            return sites;
        }
        if let Some(offered) = self
            .host_district_plots
            .get(&cid)
            .and_then(|plots| plots.get(&dname))
        {
            sites.retain(|pos| offered.contains(pos));
        }
        sites
    }
}

#[cfg(test)]
#[path = "district_name_tests.rs"]
mod district_name_tests;
