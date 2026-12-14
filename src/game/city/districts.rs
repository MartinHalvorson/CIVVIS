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
use crate::game::adjacency::NeighborDistricts;
use crate::rules::AdjacencyCount;

impl Game {
    pub(in crate::game) fn city_defense_district_count(&self, city: &City) -> usize {
        city.districts
            .iter()
            .filter(|(district, position)| {
                self.district_is_active(city, district, **position)
                    && !matches!(
                        self.district_family(**district).as_str(),
                        "preserve" | "aqueduct" | "canal" | "dam"
                    )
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
        self.map.around(position).into_iter().all(|pos| {
            let Some(tile) = self.map.get(pos) else {
                return true;
            };
            if !self.rules.is_passable(tile) {
                return true;
            }
            self.unit_ids_at(pos).iter().any(|id| {
                let unit = &self.units[id];
                unit.owner != owner
                    && self.is_at_war(owner, unit.owner)
                    && self.rules.units[unit.kind].class == "military"
            }) || self.in_enemy_zoc(owner, pos)
        })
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
        if family == "city_center" {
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
        if family == "city_center" {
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
        let geothermal = if spec.effects.is_empty() {
            0.0
        } else {
            spec.effects
                .get("geothermal_amenity")
                .copied()
                .unwrap_or(0.0)
        };
        spec.amenity
            + river_goddess
            + if geothermal > 0.0
                && self.nbrs(position).into_iter().any(|neighbor| {
                    self.map.get(neighbor).is_some_and(|tile| {
                        tile.feature == Some(crate::name!("geothermal_fissure"))
                    })
                })
            {
                geothermal
            } else {
                0.0
            }
    }

    pub fn district_yields(&self, dname: impl AsName, dpos: Pos) -> Yields {
        let dname = dname.as_name();
        crate::game::remembered(&self.query_memo.district_yields, (dname, dpos), || {
            self.district_yields_uncached(dname, dpos)
        })
    }

    fn district_yields_uncached(&self, dname: Name, dpos: Pos) -> Yields {
        let spec = &self.rules.districts[dname];
        let mut ys = spec.yields;
        ys.add(self.district_adjacency(dname, dpos, None));
        if let Some(tile) = self.map.get(dpos) {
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
                    let coast_or_lake = matches!(tile.terrain.as_str(), "coast" | "lake")
                        || self.nbrs(dpos).iter().any(|neighbor| {
                            matches!(self.map.tiles[neighbor].terrain.as_str(), "coast" | "lake")
                        });
                    if coast_or_lake {
                        ys.culture += 2.0;
                    }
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
        let family = self.district_family(dname);
        let mut neighbors = [None; 6];
        for (index, pos) in self.nbrs(dpos).into_iter().enumerate() {
            neighbors[index] = self.map.get(pos);
        }
        let nearby = planner.map(|pid| self.neighbor_districts(Some(pid), &neighbors, assume));
        self.district_adjacency_with_neighbors(
            dname, dpos, assume, detail, family, &neighbors, nearby,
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
        let family = self.district_family(dname);
        let mut neighbors = [None; 6];
        for (index, pos) in self.nbrs(dpos).into_iter().enumerate() {
            neighbors[index] = self.map.get(pos);
        }
        self.district_adjacency_with_neighbors_inner(
            dname, dpos, None, None, family, &neighbors, None, false,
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
        self.district_adjacency_with_neighbors_inner(
            dname, dpos, assume, detail, family, neighbors, nearby, true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn district_adjacency_with_neighbors_inner(
        &self,
        dname: Name,
        dpos: Pos,
        assume: Option<&crate::game::adjacency::PlanAssumption>,
        mut detail: Option<&mut Vec<AdjacencySource>>,
        family: Name,
        neighbors: &[Option<&crate::world::Tile>; 6],
        nearby: Option<NeighborDistricts>,
        include_percent_bonus: bool,
    ) -> Yields {
        let spec = &self.rules.districts[dname];
        let mut adj = Yields::default();
        if !spec.adjacency.is_empty() {
            let tile = &self.map.tiles[&dpos];
            let owner_city = tile
                .owner_city
                .and_then(|city_id| self.cities.get(&city_id));
            let owner = owner_city.map(|city| city.owner);
            let gaul = owner.is_some_and(|pid| self.players[pid].civ == "Gaul");
            let mountain_name = crate::name!("mountain");
            let forest_name = crate::name!("forest");
            let jungle_name = crate::name!("jungle");
            let reef_name = crate::name!("reef");
            let gbr_name = crate::name!("great_barrier_reef");
            let geothermal_name = crate::name!("geothermal_fissure");
            let pamukkale_name = crate::name!("pamukkale");
            let mut mountains = 0usize;
            let mut forests = 0usize;
            let mut jungles = 0usize;
            let mut reefs = 0usize;
            let mut gbrs = 0usize;
            let mut geothermals = 0usize;
            let mut pamukkales = 0usize;
            let mut wonders = 0usize;
            let mut resources = 0usize;
            let mut has_feature = false;
            let mut has_improvement = false;
            let mut has_district_or_foundation = false;
            let mut has_owner_city = false;
            for t in neighbors.iter().flatten() {
                if t.terrain == mountain_name {
                    mountains += 1;
                }
                if let Some(feature) = t.feature {
                    has_feature = true;
                    if feature == forest_name {
                        forests += 1;
                    } else if feature == jungle_name {
                        jungles += 1;
                    } else if feature == reef_name {
                        reefs += 1;
                    } else if feature == gbr_name {
                        reefs += 1;
                        gbrs += 1;
                    } else if feature == geothermal_name {
                        geothermals += 1;
                    } else if feature == pamukkale_name {
                        pamukkales += 1;
                    }
                }
                if t.wonder.is_some() {
                    wonders += 1;
                }
                if t.resource.is_some() {
                    resources += 1;
                }
                if t.improvement.is_some() {
                    has_improvement = true;
                }
                if t.district.is_some() || t.district_foundation.is_some() {
                    has_district_or_foundation = true;
                }
                if t.owner_city.is_some() {
                    has_owner_city = true;
                }
            }
            let count = |kind: AdjacencyCount| -> usize {
                match kind {
                    AdjacencyCount::Itself => 1,
                    AdjacencyCount::River => usize::from(tile.has_river()),
                    AdjacencyCount::Mountain => mountains,
                    AdjacencyCount::Forest => forests,
                    AdjacencyCount::Jungle => jungles,
                    AdjacencyCount::NaturalWonder => {
                        if !has_feature {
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
                    AdjacencyCount::Reef => reefs,
                    AdjacencyCount::GreatBarrierReef => gbrs,
                    AdjacencyCount::GeothermalFissure => geothermals,
                    AdjacencyCount::Pamukkale => pamukkales,
                    // City Centers are districts but are represented by the
                    // city index instead of `Tile::district`.
                    // A PILLAGED district is not adjacent to anything: live
                    // Rome's Campus (run civvis-20260816T200454Z) read "+8
                    // from Campus" beside a Government Plaza and a Holy Site,
                    // "+6" from the turn after the Holy Site was pillaged
                    // (t82) until it was repaired (t96), Natural Philosophy
                    // doubling a base that had lost its district pair.
                    AdjacencyCount::District => {
                        nearby
                            .unwrap_or_else(|| self.neighbor_districts(owner, neighbors, assume))
                            .general
                    }
                    AdjacencyCount::CityCenter => {
                        if !has_owner_city && assume.is_none() {
                            0
                        } else {
                            neighbors
                                .iter()
                                .flatten()
                                .filter(|t| {
                                    t.owner_city
                                        .and_then(|cid| self.cities.get(&cid))
                                        .is_some_and(|city| city.pos == t.pos)
                                        || assume
                                            .is_some_and(|plan| plan.treats_as_city_center(t.pos))
                                })
                                .count()
                        }
                    }
                    AdjacencyCount::Wonder => wonders,
                    AdjacencyCount::SeaResource => {
                        if resources == 0 {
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
                        if resources == 0 {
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
                        if resources == 0 {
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
                    AdjacencyCount::Resource => resources,
                    AdjacencyCount::Improvement(improvement) => {
                        if !has_improvement {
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
                        if !has_district_or_foundation {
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
                                                        self.district_family(foundation.district)
                                                            == wanted
                                                    },
                                                )
                                        })
                                })
                                .count()
                        }
                    }
                    AdjacencyCount::Nothing => 0,
                }
            };
            // What each key counts, read when the ruleset loaded (see
            // `Rules::district_adjacency_counts`); a ruleset edited after that
            // reads the key here instead.
            let kinds = self.rules.district_adjacency_counts.get_interned(dname);
            debug_assert!(
                kinds.is_none_or(|kinds| kinds.len() == spec.adjacency.len()),
                "the adjacency count table is built in `spec.adjacency`'s own key order"
            );
            for (index, (key, bonus)) in spec.adjacency.iter().enumerate() {
                let tiles = count(
                    kinds
                        .and_then(|kinds| kinds.get(index).copied())
                        .unwrap_or_else(|| self.rules.adjacency_count_of(key)),
                );
                // An absent source pays nothing and has no ledger line. One
                // matching tile can still be worth a fraction in the ledger.
                if tiles == 0 {
                    continue;
                }
                let n = tiles as f64;
                // Every source has its own TilesRequired bucket in Civ VI.
                // Fractions from different sources therefore never combine.
                let paid = Yields {
                    food: (n * bonus.food).trunc(),
                    production: (n * bonus.production).trunc(),
                    gold: (n * bonus.gold).trunc(),
                    science: (n * bonus.science).trunc(),
                    culture: (n * bonus.culture).trunc(),
                    faith: (n * bonus.faith).trunc(),
                };
                adj.add(paid);
                if let Some(detail) = detail.as_mut() {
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
                }
            }
            if gaul && spec.specialty {
                let mines = count(AdjacencyCount::Improvement(crate::name!("mine")));
                let minor = (mines as f64 * 0.5).trunc();
                let mut paid = Yields::default();
                match family.as_str() {
                    "campus" => paid.science = minor,
                    "holy_site" => paid.faith = minor,
                    "commercial_hub" | "harbor" => paid.gold = minor,
                    "theater_square" => paid.culture = minor,
                    "industrial_zone" => paid.production = minor,
                    _ => {}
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
            if mountains > 0
                && matches!(
                    family.as_str(),
                    "commercial_hub" | "industrial_zone" | "theater_square"
                )
                && owner.is_some_and(|pid| {
                    self.empire_wonder_effect(
                        pid,
                        crate::name!("mountain_commercial_industrial_theater_adjacency"),
                    ) > 0.0
                })
            {
                let mut paid = Yields::default();
                match family.as_str() {
                    "commercial_hub" => paid.gold = mountains as f64,
                    "industrial_zone" => paid.production = mountains as f64,
                    "theater_square" => paid.culture = mountains as f64,
                    _ => {}
                }
                adj.add(paid);
                if let Some(detail) = detail.as_deref_mut() {
                    if paid != Yields::default() {
                        detail.push(AdjacencySource {
                            source: "wonder_mountain".to_string(),
                            count: mountains,
                            percent: 0.0,
                            yields: paid,
                            raw: paid,
                        });
                    }
                }
            }
            if family == crate::name!("holy_site") {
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
                if let Some(pid) = owner {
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
                if let Some(city) = owner_city {
                    if forests > 0 && !city.buildings.is_empty() {
                        let per_wood = self
                            .city_building_effect(city, crate::name!("holy_site_woods_adjacency"));
                        if per_wood != 0.0 {
                            let paid = Yields {
                                faith: forests as f64 * per_wood,
                                ..Yields::default()
                            };
                            adj.add(paid);
                            if let Some(detail) = detail.as_deref_mut() {
                                if paid.faith != 0.0 {
                                    detail.push(AdjacencySource {
                                        source: "building_woods".to_string(),
                                        count: forests,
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
            // The six adjacency-card families include unique replacements.
            if include_percent_bonus {
                if let Some(pid) = owner {
                    let mut percent = match family.as_str() {
                        "campus" => self.policy_effect(pid, crate::name!("campus_adjacency_pct")),
                        "holy_site" => {
                            self.policy_effect(pid, crate::name!("holy_site_adjacency_pct"))
                        }
                        "commercial_hub" => {
                            self.policy_effect(pid, crate::name!("commercial_hub_adjacency_pct"))
                        }
                        "harbor" => self.policy_effect(pid, crate::name!("harbor_adjacency_pct")),
                        "theater_square" => {
                            self.policy_effect(pid, crate::name!("theater_square_adjacency_pct"))
                        }
                        "industrial_zone" => {
                            self.policy_effect(pid, crate::name!("industrial_zone_adjacency_pct"))
                        }
                        _ => 0.0,
                    };
                    if matches!(family.as_str(), "commercial_hub" | "harbor") {
                        if let Some(city) = owner_city {
                            percent += self.governor_effect(
                                pid,
                                city.id,
                                crate::name!("commercial_harbor_adjacency_pct"),
                            );
                        }
                    }
                    if family == crate::name!("theater_square")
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
