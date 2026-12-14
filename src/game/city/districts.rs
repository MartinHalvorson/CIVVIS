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

    pub(in crate::game) fn district_building_yields_for_spec(
        &self,
        city: &City,
        building: &crate::rules::BuildingSpec,
    ) -> Yields {
        let Some(family) = building.district else {
            return Yields::default();
        };
        if family == crate::name!("city_center") || city.districts.is_empty() {
            return Yields::default();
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
                self.map
                    .neighbor_indices(index)
                    .as_slice()
                    .iter()
                    .any(|&neighbor_index| tiles[neighbor_index as usize].feature == Some(fissure))
            });
        spec.amenity + river_goddess + if has_geothermal { geothermal } else { 0.0 }
    }

    pub fn district_yields(&self, dname: impl AsName, dpos: Pos) -> Yields {
        let dname = dname.as_name();
        crate::game::remembered(&self.query_memo.district_yields, (dname, dpos), || {
            self.district_yields_uncached(dname, dpos)
        })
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
        for (slot, &neighbor_index) in self
            .map
            .neighbor_indices(index)
            .as_slice()
            .iter()
            .enumerate()
        {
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

    fn district_yields_uncached(&self, dname: Name, dpos: Pos) -> Yields {
        let spec = &self.rules.districts[dname];
        let mut ys = spec.yields;
        let Some(index) = self.map.tiles.index_of(dpos) else {
            return ys;
        };
        let tiles = self.map.tiles.values().as_slice();
        let tile = &tiles[index];
        let neighbor_indices = self.map.neighbor_indices(index);
        if !spec.adjacency.is_empty() {
            let mut neighbors = [None; 6];
            for (slot, &neighbor_index) in neighbor_indices.as_slice().iter().enumerate() {
                neighbors[slot] = Some(&tiles[neighbor_index as usize]);
            }
            let family = self.district_family_from_spec(dname, spec);
            ys.add(self.district_adjacency_with_neighbors_inner(
                dname, spec, tile, None, None, family, &neighbors, None, true,
            ));
        }
        if let Some(owner) = tile
            .owner_city
            .and_then(|city_id| self.cities.get(&city_id))
            .map(|city| city.owner)
        {
            if !spec.effects.is_empty() {
                if let Some(&gold) = spec.effects.get("foreign_continent_gold") {
                    if gold != 0.0 && self.on_foreign_continent(owner, dpos) {
                        ys.gold += gold;
                    }
                }
            }
            if self.grants_city_state_unique_bonus(owner, "Nan Madol") {
                let names = AdjacencyNames::get();
                let coast_or_lake = tile.terrain == names.coast
                    || tile.terrain == names.lake
                    || neighbor_indices.as_slice().iter().any(|&neighbor_index| {
                        let terrain = tiles[neighbor_index as usize].terrain;
                        terrain == names.coast || terrain == names.lake
                    });
                if coast_or_lake {
                    ys.culture += 2.0;
                }
            }
        }
        ys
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
        kind: AdjacencyCount,
    ) -> usize {
        match kind {
            AdjacencyCount::Itself => 1,
            AdjacencyCount::River => usize::from(tile.has_river()),
            AdjacencyCount::Mountain => summary.mountains,
            AdjacencyCount::Forest => summary.forests,
            AdjacencyCount::Jungle => summary.jungles,
            AdjacencyCount::NaturalWonder => {
                if !summary.has_possible_natural_wonder {
                    0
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
            AdjacencyCount::Reef => summary.reefs,
            AdjacencyCount::GreatBarrierReef => summary.gbrs,
            AdjacencyCount::GeothermalFissure => summary.geothermals,
            AdjacencyCount::Pamukkale => summary.pamukkales,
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
                if !summary.has_owner_city && assume.is_none() {
                    0
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| {
                            t.owner_city
                                .and_then(|cid| self.cities.get(&cid))
                                .is_some_and(|city| city.pos == t.pos)
                                || assume.is_some_and(|plan| plan.treats_as_city_center(t.pos))
                        })
                        .count()
                }
            }
            AdjacencyCount::Wonder => summary.wonders,
            AdjacencyCount::SeaResource => {
                if summary.resources == 0 {
                    0
                } else {
                    neighbors
                        .iter()
                        .flatten()
                        .filter(|t| t.resource.is_some() && self.rules.is_water(t))
                        .count()
                }
            }
            AdjacencyCount::StrategicResource => {
                if summary.resources == 0 {
                    0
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
                if summary.resources == 0 {
                    0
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
            AdjacencyCount::Resource => summary.resources,
            AdjacencyCount::Improvement(improvement) => {
                if !summary.has_improvement {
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
                if !summary.has_district_or_foundation {
                    0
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
        assume: &crate::game::adjacency::PlanAssumption,
    ) -> Yields {
        debug_assert!(tile.owner_city.is_none());
        let mut adj = Yields::default();
        for rule in rules {
            let tiles = self.count_adjacency_kind(
                tile,
                neighbors,
                summary,
                None,
                Some(assume),
                Some(nearby),
                rule.kind,
            );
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
        mut detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: Option<NeighborDistricts>,
        include_percent_bonus: bool,
    ) -> Yields {
        let mut adj = Yields::default();
        if !spec.adjacency.is_empty() {
            let names = AdjacencyNames::get();
            let owner_city = tile
                .owner_city
                .and_then(|city_id| self.cities.get(&city_id));
            let owner = owner_city.map(|city| city.owner);
            let summary = NeighborAdjacencySummary::from_neighbors(neighbors, names);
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
                let tiles = self
                    .count_adjacency_kind(tile, neighbors, &summary, owner, assume, nearby, kind);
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
            if let Some(city) = owner_city {
                let pid = city.owner;
                if spec.specialty && self.players[pid].civ == "Gaul" {
                    let mines = self.count_adjacency_kind(
                        tile,
                        neighbors,
                        &summary,
                        owner,
                        assume,
                        nearby,
                        AdjacencyCount::Improvement(names.mine),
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
                                count: summary.mountains,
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
                        for (effect, plot) in PANTHEON_HOLY_SITE_ADJACENCY {
                            let amount = self.pantheon_effect(pid, effect);
                            if amount == 0.0 {
                                continue;
                            }
                            let tiles = neighbors
                                .iter()
                                .flatten()
                                .filter(|t| t.terrain == plot || t.feature.as_deref() == Some(plot))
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
                    if summary.forests > 0 && !city.buildings.is_empty() {
                        let per_wood = self.city_building_effect(city, names.holy_site_woods_adj);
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
                                        count: summary.forests,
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
                    let mut percent = if family == names.campus {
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
                    };
                    if (family == names.commercial_hub || family == names.harbor)
                        && !self.players[pid].governor_roster.is_empty()
                    {
                        percent +=
                            self.governor_effect(pid, city.id, names.commercial_harbor_adj_pct);
                    }
                    if family == names.theater_square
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
        }
        adj
    }
}

#[cfg(test)]
#[path = "districts/owned_adjacency_tests.rs"]
mod owned_adjacency_tests;
