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

use std::sync::OnceLock;

use super::*;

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
        })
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
        self.map
            .tiles
            .keys()
            .copied()
            .filter_map(|position| {
                self.excavation_at(pid, position)
                    .map(|improvement| (position, improvement))
            })
            .collect()
    }

    pub(crate) fn city_specialty_district_capacity(&self, city: &City) -> usize {
        self.host_district_capacity
            .get(&city.id)
            .copied()
            .unwrap_or_else(|| 1 + (city.pop.max(1) - 1) as usize / 3)
    }

    /// The city-level gates a new district site must pass before any tile
    /// is looked at: the family caps, the exclusion list, and the specialty
    /// capacity. Split out of `district_sites` unchanged so a planner can
    /// ask whether owning one more plot could open a site at all — when
    /// these refuse, no plot purchase can help
    /// (`ai/advanced/district_planning.rs`).
    pub(crate) fn city_accepts_new_district_site(&self, city: &City, dname: Name) -> bool {
        let spec = &self.rules.districts[dname];
        if !spec.buildable {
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
            let mut empire_family_count = 0usize;
            for cid in self.cities.ids_for_owner(city.owner) {
                let candidate = &self.cities[&cid];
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
        let vietnam_specialty = player.civ == "Vietnam" && spec.specialty;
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
    pub(in crate::game) fn district_underbuilt_discount(
        &self,
        pid: usize,
        district: &str,
        purchased: bool,
    ) -> f64 {
        let spec = &self.rules.districts[district];
        if !spec.specialty || matches!(district, "preserve" | "thanh") {
            return 0.0;
        }
        // Borrowed family names: `Ord for &str` is `Ord for String`'s own, so
        // the set holds the same families without a copy of each.
        let available: BTreeSet<&str> = self
            .rules
            .districts
            .keys()
            .filter(|candidate| self.district_type_available(pid, **candidate))
            .map(|candidate| self.district_family(*candidate).as_str())
            .collect();
        let a = available.len();
        if a == 0 {
            return 0.0;
        }
        let mut completed = 0usize;
        let mut target_placed = 0usize;
        let target_family = self.district_family(Name::new(district));
        for city in self.cities.values().filter(|city| city.owner == pid) {
            for built in city.districts.keys() {
                let family = self.district_family(*built);
                if built != "thanh" && available.contains(family.as_str()) {
                    completed += 1;
                }
                if family == target_family {
                    target_placed += 1;
                }
            }
            target_placed += self.city_foundation_count(city, Some(target_family));
        }
        if completed < a
            || target_placed as f64 + f64::EPSILON >= completed as f64 / a as f64
            || (purchased && target_placed == 0)
        {
            return 0.0;
        }
        if matches!(
            target_family.as_str(),
            "government_plaza" | "diplomatic_quarter"
        ) {
            0.25
        } else {
            0.40
        }
    }

    pub(in crate::game) fn district_cost_for_placement(
        &self,
        pid: usize,
        district: &str,
        purchased: bool,
    ) -> f64 {
        let spec = &self.rules.districts[district];
        if self.district_is_family(Name::new(district), crate::name!("spaceport")) {
            return spec.cost;
        }
        // COST_PROGRESSION_NUM_UNDER_AVG_PLUS_TECH discounts the *base*
        // to whole Production. At 40% tree progress a discounted Holy Site
        // starts at 32, scales to 147 and costs 73 Online (host menu in
        // civvis-t11-20261212T012206Z, turn 118). Scaling 54 first gives 74.
        let discount = self.district_underbuilt_discount(pid, district, purchased);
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
