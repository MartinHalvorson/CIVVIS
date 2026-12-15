//! Housing: a city's housing, where it comes from, and what it does to
//! growth.
//!
//! `city_housing` and `city_housing_sources`, the housing floor and
//! headroom, the Aqueduct's gain, and `housing_growth_mult`.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::sync::OnceLock;

use super::*;

struct HousingNames {
    oasis: Name,
    lake: Name,
    coast: Name,
    ocean: Name,
    aqueduct: Name,
    neighborhood: Name,
    neighborhood_aqueduct_housing: Name,
    palace: Name,
    colonialism: Name,
    cultural_heritage: Name,
    civil_service: Name,
    civil_engineering: Name,
    mound: Name,
    mekewap: Name,
    kampung: Name,
    coastal_city_housing: Name,
    governor_city_housing: Name,
    shrine: Name,
    shrine_housing: Name,
    temple: Name,
    temple_housing: Name,
    empire_housing: Name,
    city_housing: Name,
    housing_at_2_districts: Name,
    housing_at_3_districts: Name,
    housing_at_1_district: Name,
    governor_housing: Name,
}

impl HousingNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<HousingNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            oasis: crate::name!("oasis"),
            lake: crate::name!("lake"),
            coast: crate::name!("coast"),
            ocean: crate::name!("ocean"),
            aqueduct: crate::name!("aqueduct"),
            neighborhood: crate::name!("neighborhood"),
            neighborhood_aqueduct_housing: crate::name!("neighborhood_aqueduct_housing"),
            palace: crate::name!("palace"),
            colonialism: crate::name!("colonialism"),
            cultural_heritage: crate::name!("cultural_heritage"),
            civil_service: crate::name!("civil_service"),
            civil_engineering: crate::name!("civil_engineering"),
            mound: crate::name!("mound"),
            mekewap: crate::name!("mekewap"),
            kampung: crate::name!("kampung"),
            coastal_city_housing: crate::name!("coastal_city_housing"),
            governor_city_housing: crate::name!("governor_city_housing"),
            shrine: crate::name!("shrine"),
            shrine_housing: crate::name!("shrine_housing"),
            temple: crate::name!("temple"),
            temple_housing: crate::name!("temple_housing"),
            empire_housing: crate::name!("empire_housing"),
            city_housing: crate::name!("city_housing"),
            housing_at_2_districts: crate::name!("housing_at_2_districts"),
            housing_at_3_districts: crate::name!("housing_at_3_districts"),
            housing_at_1_district: crate::name!("housing_at_1_district"),
            governor_housing: crate::name!("governor_housing"),
        })
    }
}

impl Game {
    /// Whether an existing or prospective city centre stands on fresh water,
    /// and whether it is coastal.
    ///
    /// Both decide the housing floor. Keeping this at a position instead of
    /// only on [`City`] lets settlement scoring ask the same question before
    /// founding, including the host's observed `Plot:IsFreshWater()` result.
    /// Mohenjo-Daro's Suzerain bonus: every city of `pid` has fresh water.
    /// The one thing [`Self::city_site_water`] reads that is not the site's
    /// own ground.
    pub(crate) fn mohenjo_daro_waters_every_city(&self, pid: usize) -> bool {
        self.grants_city_state_unique_bonus(pid, "Mohenjo-Daro")
    }

    pub(crate) fn city_site_water(&self, pid: usize, pos: Pos) -> (bool, bool) {
        let index = self
            .map
            .tiles
            .index_of(pos)
            .expect("tile position outside the world map");
        let tiles = self.map.tiles.values().as_slice();
        let center = &tiles[index];
        let observed_fresh = if self.observed_fresh_water.is_empty() {
            None
        } else {
            self.observed_fresh_water.get(&pos).copied()
        };
        let mut fresh = observed_fresh
            .unwrap_or_else(|| center.has_river() || self.mohenjo_daro_waters_every_city(pid));
        let need_fresh_nbr = observed_fresh.is_none() && !fresh;
        let mut coastal = false;
        let names = HousingNames::get();
        let oasis = names.oasis;
        let lake = names.lake;
        let coast = names.coast;
        let ocean = names.ocean;
        for &n in self.map.neighbor_indices(index).as_slice() {
            let t = &tiles[n as usize];
            if need_fresh_nbr && !fresh && (t.terrain == lake || t.feature == Some(oasis)) {
                fresh = true;
            }
            if !coastal && (t.terrain == coast || t.terrain == ocean) {
                coastal = true;
            }
            if coastal && (!need_fresh_nbr || fresh) {
                break;
            }
        }
        (fresh, coastal)
    }

    /// Whether the city centre stands on fresh water, and whether it is
    /// coastal. Both decide the housing floor, and an Aqueduct's whole worth
    /// is the gap between the two floors — so the test lives in one place and
    /// `city_housing` and `aqueduct_housing_gain` read it from here.
    pub(super) fn city_water(&self, city: &City) -> (bool, bool) {
        self.city_site_water(city.owner, city.pos)
    }

    /// The housing a city centre carries before any building, improvement or
    /// district adds to it: fresh water 5, coastal 3, otherwise 2, and an
    /// Aqueduct raises the floor to 7 on fresh water or 6 without it (Civ 6).
    ///
    /// ⚠ Stated ONCE. `aqueduct_housing_gain` is this function's difference
    /// across `has_aqueduct`, so a governor deciding whether an Aqueduct is
    /// worth building cannot disagree with the model that pays for it.
    pub(crate) fn city_housing_floor(fresh: bool, coastal: bool, has_aqueduct: bool) -> f64 {
        if has_aqueduct {
            if fresh {
                7.0
            } else {
                6.0
            }
        } else if fresh {
            5.0
        } else if coastal {
            3.0
        } else {
            2.0
        }
    }

    /// What an Aqueduct this city does not yet have would add to its housing:
    /// **+2** on fresh water, **+3** coastal, **+4** on a dry inland centre.
    /// Zero once one is standing.
    ///
    /// This is the largest single housing step available to an early city and
    /// the district that supplies it is the cheapest in the ruleset (36), which
    /// is why the chooser is given the number rather than a flat weight — the
    /// dry city that needs it most gains twice what a river city does.
    pub fn aqueduct_housing_gain(&self, city: &City) -> f64 {
        if self.city_has_active_district_family(city, HousingNames::get().aqueduct) {
            return 0.0;
        }
        let (fresh, coastal) = self.city_water(city);
        Self::city_housing_floor(fresh, coastal, true)
            - Self::city_housing_floor(fresh, coastal, false)
    }

    /// Housing headroom: what the city may still grow into before
    /// `housing_growth_mult` starts throttling it. Negative once population
    /// has overrun the ceiling.
    pub fn city_housing_headroom(&self, city: &City) -> f64 {
        self.city_housing(city) - city.pop as f64
    }

    pub fn city_housing(&self, city: &City) -> f64 {
        // A mirrored board reads the host's ceiling: the mirror stores
        // `host - model` here, so the number beside population is the one the
        // host grows against, while a planned building still moves it by its
        // modeled amount. Empty on a native game.
        let adj = if self.observed_city_housing_adjustments.is_empty() {
            0.0
        } else {
            self.observed_city_housing_adjustments
                .get(&city.id)
                .copied()
                .unwrap_or(0.0)
        };
        self.city_housing_sources(city).total() + adj
    }

    /// Where this city's housing comes from, in the categories the host reports.
    ///
    /// ⚠⚠ THE HOST HAS ALWAYS EXPORTED ITS OWN BREAKDOWN AND WE COMPARED ONLY
    /// THE TOTAL. Every `state` record carries `housing_from_water`,
    /// `_buildings`, `_districts`, `_improvements`, `_civics`, `_great_people`,
    /// `_great_works` and `_starting_era`, and they sum exactly to `housing`.
    /// `civ6_yield_drift.py` compared one number against one number, so a
    /// persistent ±2 in Rome was a mystery for as long as it stood rather than a
    /// named category, and the live bridge's per-turn correction hid it
    /// everywhere except the instrument nobody could act on.
    ///
    /// The arithmetic here is exactly `city_housing`'s former body with each
    /// term written to a named field instead of one accumulator, so the total
    /// cannot drift from the parts — `city_housing` now derives from this.
    ///
    /// Two mappings are worth stating because they are not one-to-one:
    ///
    /// * **The Aqueduct counts as WATER to the host, not as a district.** An
    ///   Aqueduct grants its city fresh water, so Civilization VI folds its
    ///   lift into `housing_from_water` and leaves `housing_from_districts` to
    ///   the Neighborhoods and the rest. This was written the other way round
    ///   first, and the per-source comparison found it within one run: every
    ///   aqueduct city reported `districts` and `water` wrong by exactly equal
    ///   and opposite amounts, and those amounts were exactly the aqueduct
    ///   lifts this ruleset gives — +2 fresh, +3 coastal, +4 dry. A total-only
    ///   comparison could not have seen it at all, because the total was right.
    /// * **`other` has no host counterpart.** Resource industries and the
    ///   government's wall-level housing are CIVVIS terms with nowhere to go in
    ///   the host's list. They are reported separately rather than hidden
    ///   inside a category the host also fills, because a category that mixes
    ///   comparable and incomparable terms cannot be compared at all.
    pub fn city_housing_sources(&self, city: &City) -> HousingSources {
        // The citizen plan and the growth and production forecasts often
        // price the same city. Only the stored city can use its id as a key.
        // A projected city may carry that id with a different set of plots
        // or buildings. A policy trace also needs every original lookup.
        if self.query_memo.housing.borrow().is_none()
            || self.query_memo.policy_reads_on.get()
            || !self
                .cities
                .get(&city.id)
                .is_some_and(|stored| std::ptr::eq(stored, city))
        {
            return self.city_housing_sources_uncached(city);
        }
        crate::game::remembered(&self.query_memo.housing, city.id, || {
            self.city_housing_sources_uncached(city)
        })
    }

    fn city_housing_sources_uncached(&self, city: &City) -> HousingSources {
        let names = HousingNames::get();
        let mut s = HousingSources::default();
        let (fresh, coastal) = self.city_water(city);
        let owner = city.owner;
        let player = &self.players[owner];
        let has_governor_roster = !player.governor_roster.is_empty();
        // The specialty requirements for Classical Republic and the Housing
        // cards use functioning districts. Count them, detect an active
        // Aqueduct, and accumulate district Housing in one pass.
        let mut has_aqueduct = false;
        let mut specialty_districts = 0;
        for (district, position) in &city.districts {
            if self.district_is_active(city, district, *position) {
                let family = self.district_family(*district);
                if family == names.aqueduct {
                    has_aqueduct = true;
                }
                specialty_districts += usize::from(self.rules.districts[district].specialty);
                s.districts += self.district_housing_for_family(*district, family, *position);
                if has_governor_roster && (family == names.neighborhood || family == names.aqueduct)
                {
                    s.districts +=
                        self.governor_effect(owner, city.id, names.neighborhood_aqueduct_housing);
                }
            }
        }
        s.water = Self::city_housing_floor(fresh, coastal, has_aqueduct);
        if self.city_has_palace(city) {
            s.buildings += self.rules.buildings[names.palace].housing;
        }
        // Compute improvement-housing civics lazily on the first unpillaged
        // owned improvement within ring 3 so unimproved cities skip the
        // player_tech_civic_bits lookup altogether.
        let mut improvement_civics: Option<(bool, bool, bool, bool, bool)> = None;
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let flat_rectangle =
            self.map.sphere().is_none() && self.map.topology == crate::world::Topology::Rectangle;
        super::amenities::with_amenity_rule_tables(&self.rules, |tables| {
            let imp_housing = &tables.improvement_housing;
            let imp_civic = &tables.improvement_housing_civic;
            let tiles = self.map.tiles.values().as_slice();
            for pos in &city.owned_tiles {
                let Some(index) = self.map.tiles.index_of(*pos) else {
                    continue;
                };
                let tile = &tiles[index];
                let Some(improvement) = tile.improvement.filter(|_| !tile.pillaged) else {
                    continue;
                };
                let dist = if let Some(width) = flat_cylinder_width {
                    crate::hex::wdistance(city.pos, *pos, width)
                } else if flat_rectangle {
                    crate::hex::distance(city.pos, *pos)
                } else {
                    self.wdist_capped(city.pos, *pos, 3)
                };
                if dist > 3 {
                    continue;
                }
                let (
                    any_improvement_civic,
                    colonialism,
                    cultural_heritage,
                    civil_service,
                    civil_engineering,
                ) = *improvement_civics.get_or_insert_with(|| {
                    let tech_civic_bits = self.player_tech_civic_bits(owner);
                    let colonialism =
                        self.has_civic_with_bits(owner, tech_civic_bits, names.colonialism);
                    let cultural_heritage =
                        self.has_civic_with_bits(owner, tech_civic_bits, names.cultural_heritage);
                    let civil_service =
                        self.has_civic_with_bits(owner, tech_civic_bits, names.civil_service);
                    let civil_engineering =
                        self.has_civic_with_bits(owner, tech_civic_bits, names.civil_engineering);
                    (
                        colonialism || cultural_heritage || civil_service || civil_engineering,
                        colonialism,
                        cultural_heritage,
                        civil_service,
                        civil_engineering,
                    )
                });
                let iid = improvement.id() as usize;
                if iid < imp_housing.len() {
                    s.improvements += imp_housing[iid];
                    if any_improvement_civic {
                        let extras = imp_civic[iid];
                        if colonialism {
                            s.improvements += extras[0];
                        }
                        if cultural_heritage {
                            s.improvements += extras[1];
                        }
                        if civil_service {
                            s.improvements += extras[2];
                        }
                        if civil_engineering {
                            s.improvements += extras[3];
                        }
                    }
                } else {
                    let spec = self
                        .rules
                        .improvements
                        .get_interned(improvement)
                        .expect("a placed improvement is in the ruleset");
                    s.improvements += spec.housing;
                    if any_improvement_civic && !spec.effects.is_empty() {
                        if colonialism {
                            s.improvements += spec
                                .effects
                                .get("housing_after_colonialism")
                                .copied()
                                .unwrap_or(0.0);
                        }
                        if improvement == names.mound && cultural_heritage {
                            s.improvements += spec
                                .effects
                                .get("housing_after_cultural_heritage")
                                .copied()
                                .unwrap_or(0.0);
                        }
                        if improvement == names.mekewap && civil_service {
                            s.improvements += spec
                                .effects
                                .get("housing_after_civil_service")
                                .copied()
                                .unwrap_or(0.0);
                        }
                        if improvement == names.kampung && civil_engineering {
                            s.improvements += spec
                                .effects
                                .get("housing_after_civil_engineering")
                                .copied()
                                .unwrap_or(0.0);
                        }
                    }
                }
            }
        });
        // Whether a governor sits in this city, asked once: the building loop
        // asked it for every building.
        let governor_active = has_governor_roster && self.city_governor_active(owner, city.id);
        let has_pillaged = !city.pillaged_buildings.is_empty();
        if !city.buildings.is_empty() {
            let sources = &self.rules.effect_index.housing_buildings;
            let eff_coastal = names.coastal_city_housing;
            let eff_governor = names.governor_city_housing;
            for b in city.buildings.iter().filter(|building| {
                sources.contains_name(**building)
                    && (!has_pillaged || !city.pillaged_buildings.contains(*building))
                    && self.building_district_is_active(city, building)
            }) {
                let building = &self.rules.buildings[b];
                s.buildings += building.housing;
                if !building.effects.is_empty() {
                    if coastal {
                        s.buildings += building.effects.get_name(eff_coastal).unwrap_or(0.0);
                    }
                    if governor_active {
                        s.buildings += building.effects.get_name(eff_governor).unwrap_or(0.0);
                    }
                }
            }
            if !city.pressure.is_empty() {
                if let Some(religion) = self.city_religion(city) {
                    let shrine_housing =
                        self.religion_belief_effect(religion, names.shrine_housing);
                    if shrine_housing != 0.0
                        && self.city_has_active_building_family(city, names.shrine)
                    {
                        s.buildings += shrine_housing;
                    }
                    let temple_housing =
                        self.religion_belief_effect(religion, names.temple_housing);
                    if temple_housing != 0.0
                        && self.city_has_active_building_family(city, names.temple)
                    {
                        s.buildings += temple_housing;
                    }
                }
            }
        }
        if !city.wonders.is_empty() {
            for wonder in city.wonders.keys() {
                s.buildings += self.rules.wonders[wonder].housing;
            }
        }
        if self.cities.player_has_any_wonder(owner) {
            s.buildings += self.empire_wonder_effect(owner, names.empire_housing);
        }
        if !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            // Collectivism's COLLECTIVISM_ADD_HOUSING: +2 in every city.
            s.civics += self.policy_effect(owner, names.city_housing);
            if specialty_districts >= 2 {
                s.civics += self.policy_effect(owner, names.housing_at_2_districts);
            }
            if specialty_districts >= 3 {
                s.civics += self.policy_effect(owner, names.housing_at_3_districts);
            }
            let legacy = self.policy_effect(owner, names.housing_at_1_district);
            if legacy != 0.0 && self.city_earns_republican_legacy(city) {
                s.civics += legacy;
            }
            if governor_active {
                s.civics += self.policy_effect(owner, names.governor_housing);
            }
        }
        if !city.products.is_empty() || !self.game_modes.is_empty() {
            s.other += self.city_resource_industry_effects(city).housing;
        }
        let government = self.gov_effects(owner);
        s.civics += government.housing;
        if specialty_districts >= 1 {
            s.civics += government.district_city_housing;
        }
        if government.wall_level_housing != 0.0 {
            let active_wall_levels = city
                .buildings
                .iter()
                .filter(|building| {
                    !city.pillaged_buildings.contains(*building)
                        && self.rules.buildings[building].outer_defense > 0
                        && self.building_district_is_active(city, building)
                })
                .count() as f64;
            s.other += government.wall_level_housing * active_wall_levels;
        }
        s
    }

    /// Housing left (Housing minus Population) throttles growth at the three
    /// shipped steps: `CITY_HOUSING_LEFT_50PCT_GROWTH` 1,
    /// `CITY_HOUSING_LEFT_25PCT_GROWTH` 0 and `CITY_HOUSING_LEFT_ZERO_GROWTH`
    /// -4. GetHousingGrowthModifier still pays a quarter at -4 and stops
    /// below it (population 17, Housing 13 in civvis-t11-20261212T002226Z).
    pub(crate) fn housing_growth_mult(headroom: f64) -> f64 {
        if headroom >= 2.0 {
            1.0
        } else if headroom >= 1.0 {
            0.5
        } else if headroom >= -4.0 {
            0.25
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod sweep_tests;
