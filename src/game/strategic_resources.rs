//! Strategic resources: which tiles supply them, what an empire earns each
//! turn, and its stockpiles.
//!
//! Whether an improvement or a tile connects a resource
//! (`improvement_connects_resource`, `tile_connects_resource`); the
//! per-turn income, as the host reports it and as the engine models it
//! (`strategic_resource_rate`, `modeled_strategic_resource_rate`); the
//! stockpile and its capacity; and the turn's
//! `process_strategic_resources`, which banks income and burns the fuel
//! that power plants consume. The fuel profile itself is shared with
//! `game/power.rs` and stays in `game.rs`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::emissions::Burner;
use super::*;
use crate::game::city::parks::is_unimproved;
use crate::small_list::SmallList;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct StrategicNames {
    horses: Name,
    iron: Name,
    niter: Name,
    coal: Name,
    oil: Name,
    aluminum: Name,
    uranium: Name,
    industry: Name,
    corporation: Name,
    strategic_resource_accumulation: Name,
    spaceport: Name,
    early_strategic_resource_rate: Name,
    industrial_strategic_resource_rate: Name,
    modern_strategic_resource_rate: Name,
    early_strategic_resource_income: Name,
    industrial_strategic_resource_income: Name,
    modern_strategic_resource_income: Name,
    spaceport_aluminum: Name,
    iron_per_turn: Name,
    amani: Name,
    /// Each resource beside the effect [`Game::attached_source_bonus`] reads.
    source_accumulation: [(Name, Name); 7],
}

impl StrategicNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<StrategicNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            horses: crate::name!("horses"),
            iron: crate::name!("iron"),
            niter: crate::name!("niter"),
            coal: crate::name!("coal"),
            oil: crate::name!("oil"),
            aluminum: crate::name!("aluminum"),
            uranium: crate::name!("uranium"),
            industry: crate::name!("industry"),
            corporation: crate::name!("corporation"),
            strategic_resource_accumulation: crate::name!("strategic_resource_accumulation"),
            spaceport: crate::name!("spaceport"),
            early_strategic_resource_rate: crate::name!("early_strategic_resource_rate"),
            industrial_strategic_resource_rate: crate::name!("industrial_strategic_resource_rate"),
            modern_strategic_resource_rate: crate::name!("modern_strategic_resource_rate"),
            early_strategic_resource_income: crate::name!("early_strategic_resource_income"),
            industrial_strategic_resource_income: crate::name!(
                "industrial_strategic_resource_income"
            ),
            modern_strategic_resource_income: crate::name!("modern_strategic_resource_income"),
            spaceport_aluminum: crate::name!("spaceport_aluminum"),
            iron_per_turn: crate::name!("iron_per_turn"),
            amani: crate::name!("amani"),
            source_accumulation: [
                (
                    crate::name!("horses"),
                    crate::name!("source_accumulation_horses"),
                ),
                (
                    crate::name!("iron"),
                    crate::name!("source_accumulation_iron"),
                ),
                (
                    crate::name!("niter"),
                    crate::name!("source_accumulation_niter"),
                ),
                (
                    crate::name!("coal"),
                    crate::name!("source_accumulation_coal"),
                ),
                (crate::name!("oil"), crate::name!("source_accumulation_oil")),
                (
                    crate::name!("aluminum"),
                    crate::name!("source_accumulation_aluminum"),
                ),
                (
                    crate::name!("uranium"),
                    crate::name!("source_accumulation_uranium"),
                ),
            ],
        })
    }

    #[inline]
    fn resource_name(&self, res: &str) -> Name {
        match res {
            "horses" => self.horses,
            "iron" => self.iron,
            "niter" => self.niter,
            "coal" => self.coal,
            "oil" => self.oil,
            "aluminum" => self.aluminum,
            "uranium" => self.uranium,
            _ => Name::new(res),
        }
    }
}

impl Game {
    /// Whether an improvement is one of the ruleset-defined ways to connect
    /// the resource beneath it. Water alternates such as Offshore Oil Rigs on
    /// Oil and Fishing Boats on Amber live in `ImprovementSpec.resources`,
    /// while Industries and Corporations inherit their resource from the tile.
    #[inline]
    pub(super) fn improvement_connects_resource(&self, improvement: Name, resource: Name) -> bool {
        let Some(resource_spec) = self.rules.resources.get_interned(resource) else {
            return false;
        };
        let names = StrategicNames::get();
        resource_spec.improvement == improvement.as_str()
            || improvement == names.industry
            || improvement == names.corporation
            || self
                .rules
                .improvements
                .get_interned(improvement)
                .is_some_and(|spec| spec.resources.contains(&resource))
    }

    /// A resource connection is live only while the tile is unpillaged. City
    /// Centers connect their resource directly; every other tile must have a
    /// matching improvement under the shared ruleset predicate above.
    #[inline]
    pub(super) fn tile_connects_resource(
        &self,
        tile: &Tile,
        resource: Name,
        city_center: bool,
    ) -> bool {
        tile.resource == Some(resource)
            && !tile.pillaged
            && self.rules.resources.contains_name(resource)
            && (city_center
                || tile.improvement.is_some_and(|improvement| {
                    self.improvement_connects_resource(improvement, resource)
                }))
    }

    /// `TRAIT_ACCUMULATE_MORE_COAL` and `_IRON`: 2 more from each source
    /// England works, one under a district or a City Center included.
    #[inline]
    fn england_source_bonus(&self, pid: usize, resource: Name, names: &StrategicNames) -> f64 {
        if (resource == names.iron || resource == names.coal) && self.players[pid].civ == "England"
        {
            2.0
        } else {
            0.0
        }
    }

    /// `MODIFIER_PLAYER_CITIES_ADJUST_EXTRA_ACCUMULATION_SPECIFIC_RESOURCE` on a
    /// runtime attachment, which is how an AI mod gives its own seats more of
    /// one resource: so much more from each source worked, by the same effect
    /// as [`Self::england_source_bonus`]. The attachment names the resource in
    /// the effect: `source_accumulation_iron`.
    #[inline]
    fn attached_source_bonus(&self, pid: usize, resource: Name, names: &StrategicNames) -> f64 {
        if self.players[pid].attached_modifiers.is_empty() {
            return 0.0;
        }
        names
            .source_accumulation
            .iter()
            .find(|(named, _)| *named == resource)
            .map_or(0.0, |&(_, effect)| self.policy_effect(pid, effect))
    }

    /// What a Golden or Heroic Age's Dedication adds to `resource`: per source
    /// worked, by the same effect as [`Self::england_source_bonus`], and per
    /// turn whatever the empire works.
    ///
    /// `COMMEMORATION_AERONAUTICAL_GA_ALUMINUM` 2 a source, Sky and Stars;
    /// `COMMEMORATION_AUTOMATON_GA_URANIUM_MINES` 1 a source and
    /// `..._FREE_URANIUM` 3 a turn, Automaton Warfare. None of them scales with
    /// the game speed (`docs/FIDELITY.md`, "Golden Ages that paid too little").
    #[inline]
    fn dedication_resource(
        &self,
        pid: usize,
        resource: Name,
        names: &StrategicNames,
    ) -> (f64, f64) {
        if self.players[pid].dedications.is_empty() {
            (0.0, 0.0)
        } else if resource == names.aluminum && self.dedication_active(pid, "sky_and_stars") {
            (2.0, 0.0)
        } else if resource == names.uranium && self.dedication_active(pid, "automaton_warfare") {
            (1.0, 3.0)
        } else if (resource == names.horses || resource == names.iron || resource == names.niter)
            && self.drums_of_war(pid)
        {
            // Free imports once revealed, regardless of improved sources.
            (0.0, 2.0)
        } else {
            (0.0, 0.0)
        }
    }

    /// A strategic resource under a district accumulates as if it were
    /// improved, from the turn the district is placed until it is pillaged.
    /// Only one placed before the resource was revealed can stand on it. See
    /// `docs/FIDELITY.md`, "a strategic resource under a district".
    #[inline]
    fn under_a_district(tile: &Tile) -> bool {
        tile.district.is_some() || tile.district_foundation.is_some()
    }

    pub fn strategic_resource_rate(&self, pid: usize, res: &str) -> f64 {
        let modeled = self.modeled_strategic_resource_rate(pid, res);
        if self.observed_strategic_income_adjustments.is_empty() {
            return modeled;
        }
        let adjustment = self
            .observed_strategic_income_adjustments
            .get(&pid)
            .and_then(|rates| rates.get(&StrategicNames::get().resource_name(res)))
            .copied();
        adjustment.map_or(modeled, |delta| (modeled + delta).max(0.0))
    }

    pub(super) fn modeled_strategic_resource_rate(&self, pid: usize, res: &str) -> f64 {
        self.modeled_strategic_resource_rate_uncached(pid, res)
    }

    /// What the Grand Bazaar adds to each source in its city: 1 for every
    /// different kind of Strategic resource the city has improved. In the logged
    /// games two Horses beside two Niter gave 4 more of each, and one source of
    /// each of three kinds gave 3 more of each.
    fn bazaar_source_bonus(&self, city: &City, accumulation: Name) -> f64 {
        let each = self.city_building_effect(city, accumulation);
        if each == 0.0 {
            return 0.0;
        }
        each * self.kinds_improved_in(city, "strategic") as f64
    }

    /// As how many sources the one on `tile` pays. `Last Best West` doubles what a
    /// source on Tundra or Snow gives with all that a card, a Governor, an age or
    /// the Grand Bazaar adds to it: the percentage goes on the sum (`a120bc` in the
    /// installed library).
    #[inline]
    fn source_counts(cold_pays_double: bool, tile: &Tile) -> f64 {
        if cold_pays_double && Self::is_last_best_west(tile.terrain) {
            2.0
        } else {
            1.0
        }
    }

    fn great_person_extraction(&self, pid: usize, resource: Name, names: &StrategicNames) -> f64 {
        let counter = if resource == names.oil {
            "great_person:oil_per_turn"
        } else if resource == names.coal {
            "great_person:coal_per_turn"
        } else if resource == names.aluminum {
            "great_person:aluminum_per_turn"
        } else if resource == names.uranium {
            "great_person:uranium_per_turn"
        } else {
            return 0.0;
        };
        self.great_person_bonus(pid, counter)
    }

    /// League buildings pay once per working copy, independent of mines,
    /// resource policies or other per-source bonuses. Of these grants only
    /// an Airport's Aluminum lacks a visibility test in the gameplay data.
    fn building_resource_income(&self, pid: usize, resource: Name, visible: bool) -> f64 {
        if !self.base_ruleset.uses_bbg() {
            return 0.0;
        }
        let aluminum = resource == crate::name!("aluminum");
        if !visible && !aluminum {
            return 0.0;
        }
        let effect = match resource.as_str() {
            "horses" => crate::name!("horses_per_turn"),
            "iron" => crate::name!("iron_per_turn"),
            "niter" => crate::name!("niter_per_turn"),
            "coal" => crate::name!("coal_per_turn"),
            "oil" => crate::name!("oil_per_turn"),
            "aluminum" => crate::name!("aluminum_per_turn"),
            "uranium" => crate::name!("uranium_per_turn"),
            _ => return 0.0,
        };
        self.empire_building_sum(pid, |building| {
            let mut income = if visible {
                building.effects.get_name(effect).unwrap_or(0.0)
            } else {
                0.0
            };
            if aluminum {
                income += building
                    .effects
                    .get_name(crate::name!("free_aluminum_per_turn"))
                    .unwrap_or(0.0);
            }
            income
        })
    }

    fn modeled_strategic_resource_rate_uncached(&self, pid: usize, res: &str) -> f64 {
        let names = StrategicNames::get();
        let resource = names.resource_name(res);
        let Some(resource_spec) = self.rules.resources.get_interned(resource) else {
            return 0.0;
        };
        if !self.resource_visible_to(pid, resource) {
            return self.building_resource_income(pid, resource, false);
        }
        let player = &self.players[pid];
        let is_major = player.is_major();
        let can_have_cs_bonus = !player.is_minor || !player.alliances.is_empty();
        let has_governors = !player.governor_roster.is_empty();
        let accumulation_effect = names.strategic_resource_accumulation;
        let spaceport_family = names.spaceport;
        let check_spaceport = resource == names.aluminum;
        let mut spaceport_cities = 0.0;
        let mut improved = 0.0;
        let mut any_improvement = false;
        let sources = self.rules.parameters.strategic_resources_are_sources;
        let cold_pays_double = !sources && self.has_last_best_west(pid);
        let mut governor_accumulation = 0.0;
        let mut building = 0.0;
        let map_tiles = self.map.tiles.values().as_slice();
        let grid = &self.map.tiles;
        let dense = grid.is_complete_dense();
        let slots = grid.slot_slice();
        let width = self.map.width;
        let height = self.map.height;
        let industry = names.industry;
        let corporation = names.corporation;
        let req_imp =
            (!resource_spec.improvement.is_empty()).then(|| Name::new(&resource_spec.improvement));
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                if check_spaceport
                    && !c.districts.is_empty()
                    && self.city_has_active_district_family(c, spaceport_family)
                {
                    spaceport_cities += 1.0;
                }
                let mut city_sources = 0.0;
                let mut city_gov_accum: Option<f64> = None;
                for &pos in &c.owned_tiles {
                    let tile = if dense {
                        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
                        if col >= 0 && col < width && row >= 0 && row < height {
                            &map_tiles[slots[(row * width + col) as usize] as usize]
                        } else {
                            &grid[&pos]
                        }
                    } else {
                        match grid.index_of(pos) {
                            Some(index) => &map_tiles[index],
                            None => &grid[&pos],
                        }
                    };
                    if tile.resource != Some(resource) {
                        continue;
                    }
                    any_improvement |= !is_unimproved(tile) && !tile.pillaged;
                    if tile.pillaged {
                        continue;
                    }
                    let imp_connects = tile.improvement.is_some_and(|improvement| {
                        req_imp == Some(improvement)
                            || improvement == industry
                            || improvement == corporation
                            || self
                                .rules
                                .improvements
                                .get_interned(improvement)
                                .is_some_and(|imp_spec| imp_spec.resources.contains(&resource))
                    });
                    if imp_connects || pos == c.pos || Self::under_a_district(tile) {
                        let counts = Self::source_counts(cold_pays_double, tile);
                        city_sources += counts;
                        improved += counts;
                        if has_governors {
                            governor_accumulation += counts
                                * *city_gov_accum.get_or_insert_with(|| {
                                    self.governor_effect(pid, c.id, accumulation_effect)
                                });
                        }
                    }
                }
                if city_sources > 0.0 && !c.buildings.is_empty() {
                    building += city_sources * self.bazaar_source_bonus(c, accumulation_effect);
                }
            }
        });
        let extra = if improved > 0.0 {
            if resource == names.horses || resource == names.iron {
                self.policy_effect(pid, names.early_strategic_resource_rate)
            } else if resource == names.niter || resource == names.coal {
                self.policy_effect(pid, names.industrial_strategic_resource_rate)
            } else if resource == names.oil || resource == names.aluminum {
                self.policy_effect(pid, names.modern_strategic_resource_rate)
            } else {
                0.0
            }
        } else {
            0.0
        };
        // Aerospace Contractors pays each city with a working Spaceport.
        let spaceport = if spaceport_cities > 0.0 {
            spaceport_cities * self.policy_effect(pid, names.spaceport_aluminum)
        } else {
            0.0
        };
        let wonder = if resource == names.iron && self.cities.player_has_any_wonder(pid) {
            self.empire_wonder_effect(pid, names.iron_per_turn)
        } else {
            0.0
        };
        // Gathering Storm sources do not all accumulate at one unit per turn:
        // Horses/Iron/Niter/Aluminum produce 2, while Coal/Oil/Uranium produce 3.
        // The three resource policies add one to each improved source.
        let base = if resource == names.horses
            || resource == names.iron
            || resource == names.niter
            || resource == names.aluminum
        {
            2.0
        } else if resource == names.coal || resource == names.oil || resource == names.uranium {
            3.0
        } else {
            0.0
        };
        let base = if sources { f64::min(base, 1.0) } else { base };
        let amani_minor = if base > 0.0 && has_governors {
            self.established_governor_city(pid, names.amani)
                .and_then(|cid| self.cities.get(&cid).map(|city| city.owner))
        } else {
            None
        };
        let emissary = self.emissary_minor(pid);
        let represented = amani_minor.is_some() || emissary.is_some();
        let suzerain_city_states = if base > 0.0
            && is_major
            && (represented || player.envoys.iter().any(|&(_, n)| n >= 3))
        {
            self.players
                .iter()
                .filter(|minor| {
                    minor.alive
                        && minor.is_city_state()
                        && (amani_minor == Some(minor.id)
                            || emissary == Some(minor.id)
                            || self.raw_envoys_at(pid, minor.id) >= 3)
                        && self.suzerain_of(minor.id) == Some(pid)
                })
                .map(|minor| f64::from(self.connected_resources(minor.id).of(resource)) * base)
                .sum::<f64>()
        } else {
            0.0
        };
        let amani = if base > 0.0 && amani_minor.is_some() {
            self.amani_city_state_for_effect(pid, "city_state_resource_access")
                .map(|(_, minor)| {
                    let mut sources = 0usize;
                    self.cities.with_ids_for_owner(minor, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            for &position in &city.owned_tiles {
                                let tile = match self.map.tiles.index_of(position) {
                                    Some(index) => &map_tiles[index],
                                    None => &self.map.tiles[&position],
                                };
                                if self.tile_connects_resource(tile, resource, position == city.pos)
                                {
                                    sources += 1;
                                }
                            }
                        }
                    });
                    // Foreign Investor supplies the assigned state's resources
                    // without Suzerainty. If Amani also makes us Suzerain, this
                    // becomes the second copy; the ordinary Suzerain copy is
                    // accounted for above.
                    sources as f64 * base
                })
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let great_person = self.great_person_extraction(pid, resource, names);
        if sources {
            return improved * base + suzerain_city_states + amani + great_person;
        }
        // `PLAYER_HAS_NO_IMPROVED_*`: any improvement that is not pillaged ends
        // the bonus, a farm on the resource too. A source under a district or a
        // City Center has none. BBG needs only visibility, already checked
        // above. Keep this in sync with the batched rate below.
        let hattusa = if (!any_improvement || self.base_ruleset.uses_bbg())
            && can_have_cs_bonus
            && (!player.alliances.is_empty()
                || (!player.is_minor
                    && player.alive
                    && (represented || player.envoys.iter().any(|&(_, n)| n >= 3))))
            && self.grants_city_state_unique_bonus(pid, "Hattusa")
        {
            2.0
        } else {
            0.0
        };
        let government_bonus = if improved > 0.0 {
            improved * self.gov_effects(pid).improved_strategic_resource_rate
        } else {
            0.0
        };
        let (per_source, per_turn) = self.dedication_resource(pid, resource, names);
        improved
            * (base
                + extra
                + self.england_source_bonus(pid, resource, names)
                + self.attached_source_bonus(pid, resource, names)
                + per_source)
            + government_bonus
            + governor_accumulation
            + if amani_minor.is_some() {
                self.amani_strategics(pid)
            } else {
                0.0
            }
            + improved * self.pantheon_effect(pid, accumulation_effect)
            + spaceport
            + wonder
            + building
            + suzerain_city_states
            + amani
            + hattusa
            + great_person
            + per_turn
            + self.card_resource_income(pid, resource, names)
            + self.building_resource_income(pid, resource, true)
    }

    /// Compute [`Self::modeled_strategic_resource_rate`] for several unlocked
    /// strategic resources in a single pass over `pid`'s cities and owned tiles.
    pub(super) fn modeled_strategic_resource_rates_batch(
        &self,
        pid: usize,
        resources: &[Name],
    ) -> Vec<(Name, f64)> {
        self.modeled_strategic_resource_rates_batch_uncached(pid, resources)
    }

    fn modeled_strategic_resource_rates_batch_uncached(
        &self,
        pid: usize,
        resources: &[Name],
    ) -> Vec<(Name, f64)> {
        if resources.is_empty() {
            return Vec::new();
        }
        if resources.len() == 1 || resources.len() > 8 {
            return resources
                .iter()
                .map(|&r| (r, self.modeled_strategic_resource_rate(pid, r.as_str())))
                .collect();
        }
        let mut totals = [0.0f64; 8];
        self.modeled_strategic_resource_rates_into(pid, resources, &mut totals[..resources.len()]);
        resources
            .iter()
            .enumerate()
            .map(|(i, &r)| (r, totals[i]))
            .collect()
    }

    fn modeled_strategic_resource_rates_into(
        &self,
        pid: usize,
        resources: &[Name],
        out: &mut [f64],
    ) {
        let n = resources.len();
        let names = StrategicNames::get();
        let mut unlocked = [false; 8];
        let mut req_imp = [None; 8];
        let mut base = [0.0f64; 8];
        let mut any_unlocked = false;
        let mut check_spaceport = false;
        let sources = self.rules.parameters.strategic_resources_are_sources;
        for (i, &res) in resources.iter().enumerate() {
            let Some(spec) = self.rules.resources.get_interned(res) else {
                continue;
            };
            if !self.resource_visible_to(pid, res) {
                continue;
            }
            unlocked[i] = true;
            any_unlocked = true;
            req_imp[i] = (!spec.improvement.is_empty()).then(|| Name::new(&spec.improvement));
            base[i] = if res == names.horses
                || res == names.iron
                || res == names.niter
                || res == names.aluminum
            {
                2.0
            } else if res == names.coal || res == names.oil || res == names.uranium {
                3.0
            } else {
                0.0
            };
            if sources {
                base[i] = base[i].min(1.0);
            }
            if res == names.aluminum {
                check_spaceport = true;
            }
        }
        if !any_unlocked {
            for (v, &resource) in out.iter_mut().zip(resources) {
                *v = self.building_resource_income(pid, resource, false);
            }
            return;
        }
        let player = &self.players[pid];
        let is_major = player.is_major();
        let can_have_cs_bonus = !player.is_minor || !player.alliances.is_empty();
        let has_governors = !player.governor_roster.is_empty();
        let accumulation_effect = names.strategic_resource_accumulation;
        let spaceport_family = names.spaceport;
        let mut spaceport_cities = 0.0;
        let mut improved = [0.0f64; 8];
        let mut any_improvement = [false; 8];
        let cold_pays_double = !sources && self.has_last_best_west(pid);
        let mut governor_accumulation = [0.0f64; 8];
        let mut building = [0.0f64; 8];
        let map_tiles = self.map.tiles.values().as_slice();
        let grid = &self.map.tiles;
        let dense = grid.is_complete_dense();
        let slots = grid.slot_slice();
        let width = self.map.width;
        let height = self.map.height;
        let industry = names.industry;
        let corporation = names.corporation;
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let c = &self.cities[&cid];
                if check_spaceport
                    && !c.districts.is_empty()
                    && self.city_has_active_district_family(c, spaceport_family)
                {
                    spaceport_cities += 1.0;
                }
                let mut city_sources = [0.0f64; 8];
                let mut city_gov_accum: Option<f64> = None;
                for &pos in &c.owned_tiles {
                    let tile = if dense {
                        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
                        if col >= 0 && col < width && row >= 0 && row < height {
                            &map_tiles[slots[(row * width + col) as usize] as usize]
                        } else {
                            &grid[&pos]
                        }
                    } else {
                        match grid.index_of(pos) {
                            Some(index) => &map_tiles[index],
                            None => &grid[&pos],
                        }
                    };
                    let Some(tres) = tile.resource else {
                        continue;
                    };
                    let mut slot_idx = usize::MAX;
                    for (i, &res) in resources.iter().enumerate() {
                        if unlocked[i] && tres == res {
                            slot_idx = i;
                            break;
                        }
                    }
                    if slot_idx == usize::MAX {
                        continue;
                    }
                    any_improvement[slot_idx] |= !is_unimproved(tile) && !tile.pillaged;
                    if tile.pillaged {
                        continue;
                    }
                    let resource = resources[slot_idx];
                    let imp_connects = tile.improvement.is_some_and(|improvement| {
                        req_imp[slot_idx] == Some(improvement)
                            || improvement == industry
                            || improvement == corporation
                            || self
                                .rules
                                .improvements
                                .get_interned(improvement)
                                .is_some_and(|imp_spec| imp_spec.resources.contains(&resource))
                    });
                    if imp_connects || pos == c.pos || Self::under_a_district(tile) {
                        let counts = Self::source_counts(cold_pays_double, tile);
                        city_sources[slot_idx] += counts;
                        improved[slot_idx] += counts;
                        if has_governors {
                            governor_accumulation[slot_idx] += counts
                                * *city_gov_accum.get_or_insert_with(|| {
                                    self.governor_effect(pid, c.id, accumulation_effect)
                                });
                        }
                    }
                }
                if city_sources.iter().any(|sources| *sources > 0.0) && !c.buildings.is_empty() {
                    let bonus = self.bazaar_source_bonus(c, accumulation_effect);
                    for (paid, sources) in building.iter_mut().zip(city_sources) {
                        *paid += sources * bonus;
                    }
                }
            }
        });

        let any_positive_base = (0..n).any(|i| unlocked[i] && base[i] > 0.0);
        let amani_minor = if any_positive_base && has_governors {
            self.established_governor_city(pid, names.amani)
                .and_then(|cid| self.cities.get(&cid).map(|city| city.owner))
        } else {
            None
        };
        let emissary = self.emissary_minor(pid);
        let represented = amani_minor.is_some() || emissary.is_some();
        let has_3_envoys = player.envoys.iter().any(|&(_, count)| count >= 3);
        // Single-pass scan over suzerained minors and Amani's minor, eliminating
        // up to 7x redundant tile walks per batch miss and avoiding heap allocs.
        let mut suzerain_rates = [0.0f64; 8];
        if any_positive_base && is_major && (represented || has_3_envoys) {
            for minor in &self.players {
                if minor.alive
                    && minor.is_city_state()
                    && (amani_minor == Some(minor.id)
                        || emissary == Some(minor.id)
                        || self.raw_envoys_at(pid, minor.id) >= 3)
                    && self.suzerain_of(minor.id) == Some(pid)
                {
                    let mut minor_counts = [0i32; 8];
                    self.cities.with_ids_for_owner(minor.id, |cids| {
                        for &cid in cids {
                            let city = &self.cities[&cid];
                            for &position in &city.owned_tiles {
                                let tile = if dense {
                                    let (col, row) =
                                        crate::hex::axial_to_offset(position.0, position.1);
                                    if col >= 0 && col < width && row >= 0 && row < height {
                                        &map_tiles[slots[(row * width + col) as usize] as usize]
                                    } else {
                                        &grid[&position]
                                    }
                                } else {
                                    match grid.index_of(position) {
                                        Some(index) => &map_tiles[index],
                                        None => &grid[&position],
                                    }
                                };
                                let Some(tres) = tile.resource else {
                                    continue;
                                };
                                if tile.pillaged {
                                    continue;
                                }
                                for (i, &res) in resources.iter().enumerate() {
                                    if unlocked[i] && base[i] > 0.0 && tres == res {
                                        let connects = position == city.pos
                                            || tile.improvement.is_some_and(|improvement| {
                                                req_imp[i] == Some(improvement)
                                                    || improvement == industry
                                                    || improvement == corporation
                                                    || self
                                                        .rules
                                                        .improvements
                                                        .get_interned(improvement)
                                                        .is_some_and(|imp_spec| {
                                                            imp_spec.resources.contains(&res)
                                                        })
                                            });
                                        if connects {
                                            minor_counts[i] += 1;
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                    });
                    for i in 0..n {
                        if minor_counts[i] > 0 {
                            suzerain_rates[i] += minor_counts[i] as f64 * base[i];
                        }
                    }
                }
            }
        }
        let mut amani_counts = [0usize; 8];
        if any_positive_base && amani_minor.is_some() {
            if let Some((_, minor)) =
                self.amani_city_state_for_effect(pid, "city_state_resource_access")
            {
                self.cities.with_ids_for_owner(minor, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        for &position in &city.owned_tiles {
                            let tile = if dense {
                                let (col, row) =
                                    crate::hex::axial_to_offset(position.0, position.1);
                                if col >= 0 && col < width && row >= 0 && row < height {
                                    &map_tiles[slots[(row * width + col) as usize] as usize]
                                } else {
                                    &grid[&position]
                                }
                            } else {
                                match grid.index_of(position) {
                                    Some(index) => &map_tiles[index],
                                    None => &grid[&position],
                                }
                            };
                            let Some(tres) = tile.resource else {
                                continue;
                            };
                            if tile.pillaged {
                                continue;
                            }
                            for (i, &res) in resources.iter().enumerate() {
                                if unlocked[i] && base[i] > 0.0 && tres == res {
                                    if self.tile_connects_resource(tile, res, position == city.pos)
                                    {
                                        amani_counts[i] += 1;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        }
        let mut hattusa_cached: Option<bool> = None;
        let may_have_hattusa = can_have_cs_bonus
            && (!player.alliances.is_empty()
                || (!player.is_minor && player.alive && (represented || has_3_envoys)));
        let mut gov_rate: Option<f64> = None;
        let affluence = if amani_minor.is_some() {
            self.amani_strategics(pid)
        } else {
            0.0
        };
        for (i, &resource) in resources.iter().enumerate() {
            if !unlocked[i] {
                out[i] = self.building_resource_income(pid, resource, false);
                continue;
            }
            let great_person = self.great_person_extraction(pid, resource, names);
            if sources {
                out[i] = (improved[i] + amani_counts[i] as f64) * base[i]
                    + suzerain_rates[i]
                    + great_person;
                continue;
            }
            let extra = if improved[i] > 0.0 {
                if resource == names.horses || resource == names.iron {
                    self.policy_effect(pid, names.early_strategic_resource_rate)
                } else if resource == names.niter || resource == names.coal {
                    self.policy_effect(pid, names.industrial_strategic_resource_rate)
                } else if resource == names.oil || resource == names.aluminum {
                    self.policy_effect(pid, names.modern_strategic_resource_rate)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            let spaceport = if resource == names.aluminum && spaceport_cities > 0.0 {
                spaceport_cities * self.policy_effect(pid, names.spaceport_aluminum)
            } else {
                0.0
            };
            let wonder = if resource == names.iron && self.cities.player_has_any_wonder(pid) {
                self.empire_wonder_effect(pid, names.iron_per_turn)
            } else {
                0.0
            };
            let suzerain_city_states = suzerain_rates[i];
            let amani = amani_counts[i] as f64 * base[i];
            let hattusa = if (!any_improvement[i] || self.base_ruleset.uses_bbg())
                && may_have_hattusa
                && *hattusa_cached
                    .get_or_insert_with(|| self.grants_city_state_unique_bonus(pid, "Hattusa"))
            {
                2.0
            } else {
                0.0
            };
            let government_bonus = if improved[i] > 0.0 {
                improved[i]
                    * *gov_rate.get_or_insert_with(|| {
                        self.gov_effects(pid).improved_strategic_resource_rate
                    })
            } else {
                0.0
            };
            let (per_source, per_turn) = self.dedication_resource(pid, resource, names);
            out[i] = improved[i]
                * (base[i]
                    + extra
                    + self.england_source_bonus(pid, resource, names)
                    + self.attached_source_bonus(pid, resource, names)
                    + per_source)
                + government_bonus
                + governor_accumulation[i]
                + if base[i] > 0.0 { affluence } else { 0.0 }
                + improved[i] * self.pantheon_effect(pid, accumulation_effect)
                + spaceport
                + wonder
                + building[i]
                + suzerain_city_states
                + amani
                + hattusa
                + great_person
                + per_turn
                + self.card_resource_income(pid, resource, names)
                + self.building_resource_income(pid, resource, true);
        }
    }

    /// What a policy card pays each turn of a resource its owner can see,
    /// with or without a source of it. Only the league's rules have such cards.
    fn card_resource_income(&self, pid: usize, resource: Name, names: &StrategicNames) -> f64 {
        let fuel = if resource == names.oil
            || resource == names.aluminum
            || resource == crate::name!("uranium")
        {
            self.government_sum(pid, |effects| effects.fuel_per_turn)
        } else {
            0.0
        };
        let card = if resource == names.horses || resource == names.iron {
            names.early_strategic_resource_income
        } else if resource == names.niter || resource == names.coal {
            names.industrial_strategic_resource_income
        } else if resource == names.oil || resource == names.aluminum {
            names.modern_strategic_resource_income
        } else {
            return fuel;
        };
        fuel + self.policy_effect(pid, card)
    }

    /// Gathering Storm Resource_Consumption.StockpileCap is 50 for every
    /// accumulating resource. The host scales both this and the building
    /// grants. On Online speed civvis-t11-20261207T003440Z went from 33
    /// Niter at +8 to 40 with three grants, and England in
    /// civvis-t11-20261213T130646Z held 30 Horses with one Lighthouse.
    pub fn strategic_stockpile_capacity(&self, pid: usize) -> f64 {
        let capacity = || self.count_stockpile_capacity(pid);
        // A trace of what the policy cards are asked has to see every question.
        if self.query_memo.policy_reads_on.get() {
            return capacity();
        }
        self.memo.stockpile_capacity.remembered(pid, capacity)
    }

    fn count_stockpile_capacity(&self, pid: usize) -> f64 {
        let english = self.players[pid].civ == "England";
        let mut capacity = 50.0;
        let stockpile_eff = crate::name!("strategic_stockpile");
        let eng_buildings = [
            crate::name!("lighthouse"),
            crate::name!("shipyard"),
            crate::name!("seaport"),
        ];
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                if !city.buildings.is_empty() {
                    capacity += self.city_building_effect(city, stockpile_eff);
                    if english {
                        // TRAIT_CIVILIZATION_INDUSTRIAL_REVOLUTION grants
                        // TRAIT_ADJUST_{LIGHTHOUSE,SHIPYARD,SEAPORT}_STOCKPILE_CAP.
                        for building in eng_buildings {
                            if self.city_has_active_building_family(city, building) {
                                capacity += 10.0;
                            }
                        }
                    }
                }
            }
        });
        // `MODIFIER_PLAYER_ADJUST_RESOURCE_STOCKPILE_CAP` on a runtime
        // attachment: the modifier the buildings above grant theirs by.
        if !self.players[pid].attached_modifiers.is_empty() {
            capacity += self.policy_effect(pid, crate::name!("strategic_stockpile_cap"));
        }
        self.game_speed.scale(capacity).floor()
    }

    pub fn strategic_stockpile(&self, pid: usize, resource: impl AsName) -> f64 {
        self.players[pid]
            .strategic_resources
            .get(&resource.as_name())
            .copied()
            .unwrap_or(0.0)
    }

    /// Take what a unit or a project costs out of the stock. Where a resource is
    /// its sources ([`Parameters::strategic_resources_are_sources`]) there is
    /// none to take it from, and the next unit may ask for the same source.
    ///
    /// [`Parameters::strategic_resources_are_sources`]: crate::rules::Parameters
    pub(super) fn spend_strategic_resource(&mut self, pid: usize, resource: Name, amount: f64) {
        if self.rules.parameters.strategic_resources_are_sources {
            return;
        }
        let left = self.strategic_stockpile(pid, resource) - amount;
        self.players[pid].strategic_resources.insert(resource, left);
    }

    /// Accumulate improved strategic resources, then pay fuel maintenance.
    /// Every unit using an under-supplied fuel loses the same Strength, the
    /// unpaid share of 20 (`game/fuel_shortage.rs`).
    ///
    /// The cap comes last, after what the units and the Power Plants burn: a
    /// full stock whose income covers its fuel stays full. `docs/FIDELITY.md`,
    /// "A full stockpile stays full while its income covers the fuel".
    pub(super) fn process_strategic_resources(&mut self, pid: usize) {
        if self.players[pid].is_barbarian {
            self.players[pid].strategic_resource_shortages.clear();
            return;
        }
        let mut resources = SmallList::<Name, 16>::new(StrategicNames::get().horses);
        for (&resource, spec) in self.rules.resources.iter() {
            if spec.class == "strategic" {
                resources.push(resource);
            }
        }
        let capacity = self.strategic_stockpile_capacity(pid);
        let mut demands = SmallList::<f64, 16>::filled(0.0, resources.len());
        self.units.with_owner_ids(pid, |uids| {
            for &uid in uids {
                let unit = &self.units[&uid];
                if unit.free_upkeep || self.units_need_no_resource(pid) {
                    continue;
                }
                let spec = &self.rules.units[unit.kind];
                if let Some(req) = spec.requires_resource.as_deref() {
                    if spec.resource_maintenance != 0.0 {
                        for (i, &res) in resources.iter().enumerate() {
                            if res.as_str() == req {
                                demands[i] += spec.resource_maintenance;
                                break;
                            }
                        }
                    }
                }
            }
        });
        let sources = self.rules.parameters.strategic_resources_are_sources;
        let mut accumulated = SmallList::<f64, 16>::filled(0.0, resources.len());
        for (i, &resource) in resources.iter().enumerate() {
            let held = if sources {
                0.0
            } else {
                self.strategic_stockpile(pid, resource)
            };
            accumulated[i] = held + self.strategic_resource_rate(pid, resource.as_str());
        }
        self.players[pid].strategic_resource_shortages.clear();
        for (i, &resource) in resources.iter().enumerate() {
            let acc = accumulated[i];
            let demand = demands[i];
            let paid = acc.min(demand);
            self.give_off_carbon(pid, resource, paid, Burner::Unit);
            let player = &mut self.players[pid];
            player.strategic_resources.insert(resource, acc - paid);
            let penalty = fuel_shortage::unpaid_fuel_penalty(paid, demand);
            if penalty > 0 {
                player
                    .strategic_resource_shortages
                    .insert(resource, penalty);
            }
        }
        self.process_power(pid);
        let stocks = &mut self.players[pid].strategic_resources;
        for resource in resources.iter() {
            if let Some(stock) = stocks.get_mut(resource) {
                *stock = stock.min(capacity);
            }
        }
    }
}
