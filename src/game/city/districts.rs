//! Districts: what a city's districts are and what they yield.
//!
//! District families and whether a city has one, a foundation or an active
//! one (`district_family`, `city_has_district_family`,
//! `city_has_active_district_family`), where a family sits, the specialty
//! and defensive district counts, a district's strength from its health
//! and whether it is under siege, the effects and building yields a
//! district carries, its housing and amenity, and its yields
//! (`district_yields`). What its neighbours pay it is worked out in
//! `game/adjacency.rs`.
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use crate::game::adjacency::{AdjacencyTables, Kinds, Look, PlanAssumption, Surroundings};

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

    /// The specialty districts of the city that work: what the host counts in
    /// "from having 3 districts" (`EFFECT_ADJUST_CITY_YIELD_PER_DISTRICT`).
    pub(in crate::game) fn working_specialty_districts(&self, city: &City) -> usize {
        let mut working = 0;
        for (district, positions) in &city.districts.0 {
            if self.rules.districts[district].specialty {
                working += (positions.iter())
                    .filter(|&&position| self.district_is_active(city, district, position))
                    .count();
            }
        }
        working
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
        self.district_yields_at(dname, index, owner_city, tiles, nan_madol_override)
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
                    return self.rules.districts[dname].yields;
                };
                let owner_city = tiles[index]
                    .owner_city
                    .and_then(|city_id| self.cities.get(&city_id));
                (index, owner_city)
            }
        };
        self.district_yields_at(dname, index, owner_city, tiles, None)
    }

    fn district_yields_at(
        &self,
        dname: Name,
        index: usize,
        owner_city: Option<&City>,
        tiles: &[crate::world::Tile],
        nan_madol_override: Option<bool>,
    ) -> Yields {
        let tables = AdjacencyTables::get(&self.rules);
        let district = &tables.districts[dname];
        let plot = &tiles[index];
        let mut ys = district.own;
        let look = || {
            let owner = owner_city.map(|city| city.owner);
            let look = Look::new(self, &tables.kinds, owner, PlanAssumption::default());
            look.around(plot, self.neighbors_at(index))
        };
        let around = (!district.rows.is_empty()).then(look);
        if let Some(around) = &around {
            ys.add(self.standing_adjacency(district, plot, owner_city, around));
        }
        let Some(city) = owner_city else {
            return ys;
        };
        // The row asks about the city: the Dockyard's own tile is water,
        // which no continent holds.
        let foreign_gold = district.foreign_continent_gold;
        if foreign_gold != 0.0 && self.on_foreign_continent(city.owner, city.pos) {
            ys.gold += foreign_gold;
        }
        // Nan Madol's Culture for a district on the coast or beside it.
        let on_coast = tables.kinds.ground(plot).has(Kinds::COAST);
        let by_the_sea = |around: Surroundings| on_coast || around.has(Kinds::COAST);
        let nan_madol = || {
            nan_madol_override.unwrap_or_else(|| {
                self.player_can_have_cs_bonus(city.owner)
                    && self.grants_city_state_unique_bonus(city.owner, "Nan Madol")
            })
        };
        let pays = match around {
            Some(around) => by_the_sea(around) && nan_madol(),
            None => nan_madol() && by_the_sea(look()),
        };
        if pays {
            ys.culture += 2.0;
        }
        ys
    }
}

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
