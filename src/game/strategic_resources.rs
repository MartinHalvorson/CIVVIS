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
        self.as_observed(pid, StrategicNames::get().resource_name(res), modeled)
    }

    /// The `modeled` rate with what the host's own number was found to differ by.
    fn as_observed(&self, pid: usize, resource: Name, modeled: f64) -> f64 {
        let adjustment = self
            .observed_strategic_income_adjustments
            .get(&pid)
            .and_then(|rates| rates.get(&resource))
            .copied();
        adjustment.map_or(modeled, |delta| (modeled + delta).max(0.0))
    }

    /// [`Self::strategic_resource_rate`] of each of `resources`.
    fn strategic_resource_rates(&self, pid: usize, resources: &[Name]) -> Vec<(Name, f64)> {
        let mut rates = self.modeled_strategic_resource_rates_batch(pid, resources);
        for (resource, rate) in &mut rates {
            *rate = self.as_observed(pid, *resource, *rate);
        }
        rates
    }

    /// [`Self::strategic_resource_rate`] for one who goes on to ask about the player's other
    /// resources: all of them are worked out at the first question of a query.
    pub(super) fn strategic_income(&self, pid: usize, resource: Name) -> f64 {
        let kept = &self.memo.strategic_income;
        // A trace of what the policy cards are asked has to see every question.
        if !kept.is_open() || self.query_memo.policy_reads_on.get() {
            return self.strategic_resource_rate(pid, resource.as_str());
        }
        let of = |rates: &[(Name, f64)]| {
            let rate = rates.iter().find(|(name, _)| *name == resource);
            rate.map(|(_, rate)| *rate)
        };
        let known = kept.peek(&pid).map(|rates| of(&rates));
        let rate = known.unwrap_or_else(|| {
            let rates = self.strategic_resource_rates(pid, &self.strategic_resources());
            let rate = of(&rates);
            kept.keep(pid, rates);
            rate
        });
        rate.unwrap_or_else(|| self.strategic_resource_rate(pid, resource.as_str()))
    }

    /// The strategic resources of these rules.
    fn strategic_resources(&self) -> SmallList<Name, 16> {
        let mut resources = SmallList::new(StrategicNames::get().horses);
        for (&resource, spec) in self.rules.resources.iter() {
            if spec.class == "strategic" {
                resources.push(resource);
            }
        }
        resources
    }

    pub(super) fn modeled_strategic_resource_rate(&self, pid: usize, res: &str) -> f64 {
        let resource = StrategicNames::get().resource_name(res);
        if !self.rules.resources.contains_name(resource) {
            return 0.0;
        }
        let mut rate = [0.0];
        self.modeled_strategic_resource_rates_into(pid, &[resource], &mut rate);
        rate[0]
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

    /// Compute [`Self::modeled_strategic_resource_rate`] for several unlocked
    /// strategic resources in a single pass over the resources on `pid`'s land.
    pub(super) fn modeled_strategic_resource_rates_batch(
        &self,
        pid: usize,
        resources: &[Name],
    ) -> Vec<(Name, f64)> {
        if resources.is_empty() {
            return Vec::new();
        }
        if resources.len() > 8 {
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
        let mut base = [0.0f64; 8];
        let mut any_unlocked = false;
        let mut check_spaceport = false;
        let sources = self.rules.parameters.strategic_resources_are_sources;
        for (i, &res) in resources.iter().enumerate() {
            if !self.rules.resources.contains_name(res) || !self.resource_visible_to(pid, res) {
                continue;
            }
            unlocked[i] = true;
            any_unlocked = true;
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
        if check_spaceport {
            self.cities.with_ids_for_owner(pid, |cids| {
                for city in cids.iter().map(|cid| &self.cities[cid]) {
                    if !city.districts.is_empty()
                        && self.city_has_active_district_family(city, spaceport_family)
                    {
                        spaceport_cities += 1.0;
                    }
                }
            });
        }
        let map_tiles = self.map.tiles.values().as_slice();
        let deposits = self.deposits_on_land(pid);
        for in_city in deposits.chunk_by(|a, b| a.city == b.city) {
            let c = &self.cities[&in_city[0].city];
            let mut city_sources = [0.0f64; 8];
            let mut city_gov_accum: Option<f64> = None;
            for deposit in in_city {
                let resource = deposit.resource;
                let Some(slot) = (0..n).find(|&i| unlocked[i] && resources[i] == resource) else {
                    continue;
                };
                let tile = &map_tiles[deposit.tile];
                any_improvement[slot] |= !is_unimproved(tile) && !tile.pillaged;
                if tile.pillaged {
                    continue;
                }
                let connects = tile.improvement.is_some_and(|improvement| {
                    self.improvement_connects_resource(improvement, resource)
                });
                if connects || tile.pos == c.pos || Self::under_a_district(tile) {
                    let counts = Self::source_counts(cold_pays_double, tile);
                    city_sources[slot] += counts;
                    improved[slot] += counts;
                    if has_governors {
                        governor_accumulation[slot] += counts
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
        // The sources that a city-state has connected, each paid its base.
        let connected_by = |minor: usize, counts: &mut [f64; 8]| {
            let connected = self.connected_resources(minor);
            for i in (0..n).filter(|&i| unlocked[i] && base[i] > 0.0) {
                counts[i] += f64::from(connected.of(resources[i])) * base[i];
            }
        };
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
                    connected_by(minor.id, &mut suzerain_rates);
                }
            }
        }
        // Foreign Investor supplies the assigned state's resources without
        // Suzerainty. If Amani also makes us Suzerain, this is the second copy.
        let mut amani_rates = [0.0f64; 8];
        if any_positive_base && amani_minor.is_some() {
            if let Some((_, minor)) =
                self.amani_city_state_for_effect(pid, "city_state_resource_access")
            {
                connected_by(minor, &mut amani_rates);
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
                out[i] = improved[i] * base[i] + suzerain_rates[i] + amani_rates[i] + great_person;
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
            let amani = amani_rates[i];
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
                + self.building_resource_income(pid, resource, true)
                + self.league_base_income(pid, resource);
        }
    }

    /// What the league gives every player each turn of a resource it can see, source or
    /// not: `COAL_BASE_AMOUNT_MODIFIER` and its four siblings hang on the trait that all
    /// major leaders share. Horses and Iron have none.
    fn league_base_income(&self, pid: usize, resource: Name) -> f64 {
        let given = self.base_ruleset.uses_bbg()
            && self.players[pid].is_major()
            && matches!(
                resource.as_str(),
                "niter" | "coal" | "oil" | "aluminum" | "uranium"
            );
        f64::from(u8::from(given))
    }

    /// The player's income of `res` without the one a turn that the league gives
    /// everybody: what it has found for itself. A rule that looks for a first source
    /// asks this.
    pub fn strategic_income_of_its_own(&self, pid: usize, res: &str) -> f64 {
        let resource = StrategicNames::get().resource_name(res);
        let rate = self.strategic_resource_rate(pid, res);
        (rate - self.league_base_income(pid, resource)).max(0.0)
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
        let resources = self.strategic_resources();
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
        let rates = self.strategic_resource_rates(pid, &resources);
        for (i, (resource, rate)) in rates.into_iter().enumerate() {
            let held = if sources {
                0.0
            } else {
                self.strategic_stockpile(pid, resource)
            };
            accumulated[i] = held + rate;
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
