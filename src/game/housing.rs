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

use super::amenities::{
    amenity_rule_tables, BLDG_META_ANY_HOUSING, BLDG_META_CITY_CENTER, BLDG_META_SHRINE_FAMILY,
    BLDG_META_TEMPLE_FAMILY, BLDG_META_WALL,
};
use super::*;

#[cfg(test)]
#[inline]
fn mix_housing_f64(sig: u64, value: f64) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut z = value.to_bits().wrapping_add(MUL);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (sig ^ z).wrapping_mul(MUL)
}

#[cold]
#[inline(never)]
fn stored_city_matches_fields(stored: &City, city: &City) -> bool {
    stored.owner == city.owner
        && stored.pos == city.pos
        && stored.is_capital == city.is_capital
        && stored.encampment_pillaged == city.encampment_pillaged
        && stored.buildings == city.buildings
        && stored.pillaged_buildings == city.pillaged_buildings
        && stored.districts.0 == city.districts.0
        && stored.wonders == city.wonders
        && stored.owned_tiles == city.owned_tiles
        && stored.pressure == city.pressure
        && stored.products == city.products
}

struct HousingNames {
    oasis: Name,
    lake: Name,
    coast: Name,
    ocean: Name,
    aqueduct: Name,
    neighborhood: Name,
    neighborhood_aqueduct_housing: Name,
    river_holy_site_housing: Name,
    colonialism: Name,
    cultural_heritage: Name,
    civil_service: Name,
    civil_engineering: Name,
    mound: Name,
    mekewap: Name,
    kampung: Name,
    shrine_housing: Name,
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
            river_holy_site_housing: crate::name!("river_holy_site_housing"),
            colonialism: crate::name!("colonialism"),
            cultural_heritage: crate::name!("cultural_heritage"),
            civil_service: crate::name!("civil_service"),
            civil_engineering: crate::name!("civil_engineering"),
            mound: crate::name!("mound"),
            mekewap: crate::name!("mekewap"),
            kampung: crate::name!("kampung"),
            shrine_housing: crate::name!("shrine_housing"),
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
        self.player_can_have_cs_bonus(pid)
            && self.grants_city_state_unique_bonus(pid, "Mohenjo-Daro")
    }

    #[inline]
    pub(crate) fn city_site_water_indexed(
        &self,
        pos: Pos,
        index: usize,
        mohenjo_daro: bool,
    ) -> (bool, bool) {
        let tiles = self.map.tiles.values().as_slice();
        let center = &tiles[index];
        let observed_fresh = if self.observed_fresh_water.is_empty() {
            None
        } else {
            self.observed_fresh_water.get(&pos).copied()
        };
        let mut fresh = observed_fresh.unwrap_or_else(|| center.has_river() || mohenjo_daro);
        let need_fresh_nbr = observed_fresh.is_none() && !fresh;
        let mut coastal = false;
        let names = HousingNames::get();
        let oasis = names.oasis;
        let lake = names.lake;
        let coast = names.coast;
        let ocean = names.ocean;
        let fallback_nbrs;
        let nbrs = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        for &n in nbrs {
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

    pub(crate) fn city_site_water(&self, pid: usize, pos: Pos) -> (bool, bool) {
        let index = self
            .map
            .tiles
            .index_of(pos)
            .expect("tile position outside the world map");
        let (mut fresh, coastal) = self.city_site_water_indexed(pos, index, false);
        if !fresh
            && (self.observed_fresh_water.is_empty()
                || !self.observed_fresh_water.contains_key(&pos))
            && self.mohenjo_daro_waters_every_city(pid)
        {
            fresh = true;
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
        // price the same city. Only the stored city can use its id as a key
        // in `query_memo.housing` / `kept_housing_sources`, since a projected
        // city may carry that id with a different set of plots or buildings.
        // A policy trace needs every original lookup.
        if self.query_memo.policy_reads_on.get() {
            return self.city_housing_sources_uncached(city);
        }
        let is_stored_city = self.cities.get(&city.id).is_some_and(|stored| {
            std::ptr::eq(stored, city) || stored_city_matches_fields(stored, city)
        });
        if is_stored_city {
            if let Some(memo) = self.query_memo.housing.borrow().as_ref() {
                if let Some(&cached) = memo.get(&city.id) {
                    return cached;
                }
            }
            if let Some(kept) = self.kept_housing_sources(city) {
                if let Some(memo) = self.query_memo.housing.borrow_mut().as_mut() {
                    memo.insert(city.id, kept);
                }
                return kept;
            }
        }
        let sources = self.city_housing_sources_uncached(city);
        if is_stored_city {
            if let Some(memo) = self.query_memo.housing.borrow_mut().as_mut() {
                memo.insert(city.id, sources);
            }
            self.keep_housing_sources(city, sources);
        }
        sources
    }

    pub(super) fn city_housing_sources_uncached(&self, city: &City) -> HousingSources {
        let names = HousingNames::get();
        let tables = amenity_rule_tables(&self.rules);
        let mut s = HousingSources::default();
        let (fresh, coastal) = self.city_water(city);
        let owner = city.owner;
        let player = &self.players[owner];
        let mut has_city_governor = false;
        let mut has_enabled_city_governor = false;
        if !player.governor_roster.is_empty() {
            for state in player.governor_roster.values() {
                if state.city == Some(city.id) {
                    has_city_governor = true;
                    if self.turn >= state.disabled_until {
                        has_enabled_city_governor = true;
                        break;
                    }
                }
            }
        }
        // The specialty requirements for Classical Republic and the Housing
        // cards use functioning districts. Count them, detect an active
        // Aqueduct, and accumulate district Housing in one pass.
        let mut has_aqueduct = false;
        let mut specialty_districts = 0;
        let has_pillaged = !city.pillaged_buildings.is_empty();
        let governor_active = has_enabled_city_governor && player.governors.contains(&city.id);
        let government = self.gov_effects(owner);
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
        let tiles = self.map.tiles.values().as_slice();
        let mut active_fam_mask = 0u64;
        let mut active_fams = [tables.encampment; 16];
        let mut active_fams_len = 0usize;
        let mut active_fams_overflow = false;
        if !city.districts.0.is_empty() {
            for &(district, ref positions) in &city.districts.0 {
                if positions.is_empty() {
                    continue;
                }
                let drow = tables.district_entry(district);
                let family = drow
                    .map(|d| d.family)
                    .unwrap_or_else(|| self.district_family(district));
                if city.encampment_pillaged && family == tables.encampment {
                    continue;
                }
                let is_specialty = drow
                    .map(|d| d.specialty)
                    .unwrap_or_else(|| self.rules.districts[district].specialty);
                let is_aqueduct = family == names.aqueduct;
                let is_holy_site = family == tables.holy_site;
                let is_gov_housing_fam =
                    has_city_governor && (family == names.neighborhood || is_aqueduct);
                let simple_base = drow
                    .filter(|d| !d.has_appeal_housing)
                    .map(|d| d.base_housing);
                let mut any_active = false;
                for &position in positions {
                    let tile = if dense_flat && position.1 >= 0 && position.1 < map_height {
                        let mut col = position.0 + (position.1 >> 1);
                        if flat_cylinder_width.is_some() {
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
                            &tiles[slot_slice[(position.1 * map_width + col) as usize] as usize]
                        } else if col >= 0 && col < map_width {
                            &tiles[slot_slice[(position.1 * map_width + col) as usize] as usize]
                        } else {
                            &self.map.tiles[&position]
                        }
                    } else {
                        &self.map.tiles[&position]
                    };
                    if tile.pillaged {
                        continue;
                    }
                    any_active = true;
                    specialty_districts += usize::from(is_specialty);
                    if let Some(base_housing) = simple_base {
                        let river_goddess = if is_holy_site && tile.has_river() {
                            self.pantheon_river_holy_site_by_family(
                                family,
                                position,
                                names.river_holy_site_housing,
                            )
                        } else {
                            0.0
                        };
                        s.districts += base_housing + river_goddess;
                    } else {
                        s.districts += self.district_housing_for_family(district, family, position);
                    }
                    if is_gov_housing_fam {
                        s.districts += self.governor_effect(
                            owner,
                            city.id,
                            names.neighborhood_aqueduct_housing,
                        );
                    }
                }
                if any_active {
                    active_fam_mask |= 1u64 << (family.id() & 63);
                    if active_fams_len < active_fams.len() {
                        if !active_fams[..active_fams_len].contains(&family) {
                            active_fams[active_fams_len] = family;
                            active_fams_len += 1;
                        }
                    } else if !active_fams.contains(&family) {
                        active_fams_overflow = true;
                    }
                    if is_aqueduct {
                        has_aqueduct = true;
                    }
                }
            }
        }
        s.water = Self::city_housing_floor(fresh, coastal, has_aqueduct);
        if self.city_has_palace(city) {
            s.buildings += tables.palace_housing;
        }
        // Single pass over owned tiles: skip zero-housing improvements before
        // computing distance, and lazily load the 4 improvement housing civics
        // only when an improvement in range actually has civic-gated housing.
        if dense_flat && flat_cylinder_width.is_some() {
            s.improvements += self.city_improvement_housing_cylinder_dense(
                city, owner, tables, names, slot_slice, tiles,
            );
        } else {
            s.improvements += self.city_improvement_housing_slow(city, owner, tables, names);
        }
        let mut active_wall_levels = 0.0;
        let count_walls = government.wall_level_housing != 0.0;
        if !city.buildings.is_empty() {
            let mut has_active_shrine = false;
            let mut has_active_temple = false;
            let check_religious = !city.pressure.is_empty();
            for b in &city.buildings {
                let (mflags, entry_opt) = tables.building_housing_meta(*b);
                let need_housing = (mflags & BLDG_META_ANY_HOUSING) != 0;
                let need_wall = count_walls && (mflags & BLDG_META_WALL) != 0;
                let need_shrine = check_religious
                    && !has_active_shrine
                    && (mflags & BLDG_META_SHRINE_FAMILY) != 0;
                let need_temple = check_religious
                    && !has_active_temple
                    && (mflags & BLDG_META_TEMPLE_FAMILY) != 0;
                if !need_housing && !need_wall && !need_shrine && !need_temple {
                    continue;
                }
                if has_pillaged && city.pillaged_buildings.contains(b) {
                    continue;
                }
                let district_active = if (mflags & BLDG_META_CITY_CENTER) != 0 {
                    true
                } else if let Some(fam) = entry_opt.and_then(|e| e.district_family) {
                    if (active_fam_mask & (1u64 << (fam.id() & 63))) == 0 {
                        false
                    } else if !active_fams_overflow {
                        active_fams[..active_fams_len].contains(&fam)
                    } else {
                        self.building_district_is_active(city, b)
                    }
                } else {
                    self.building_district_is_active(city, b)
                };
                if !district_active {
                    continue;
                }
                if need_housing {
                    if let Some(row) = entry_opt {
                        s.buildings += row.base;
                        if coastal {
                            s.buildings += row.coastal;
                        }
                        if governor_active {
                            s.buildings += row.governor;
                        }
                    }
                }
                if need_wall {
                    active_wall_levels += 1.0;
                }
                if need_shrine {
                    has_active_shrine = true;
                }
                if need_temple {
                    has_active_temple = true;
                }
            }
            if has_active_shrine || has_active_temple {
                if let Some(religion) = self.city_religion(city) {
                    if has_active_shrine {
                        s.buildings += self.religion_belief_effect(religion, names.shrine_housing);
                    }
                    if has_active_temple {
                        s.buildings += self.religion_belief_effect(religion, names.temple_housing);
                    }
                }
            }
        }
        if !city.wonders.is_empty() {
            for wonder in city.wonders.keys() {
                s.buildings += tables.wonder_housing(*wonder);
            }
        }
        if self.cities.player_has_any_wonder(owner) {
            s.buildings += self.empire_wonder_effect(owner, names.empire_housing);
        }
        if player.attached_modifiers.is_empty() && !self.query_memo.policy_reads_on.get() {
            if !player.policies.is_empty() && player.anarchy_turns == 0 {
                let p_sums = tables.sum_policy_housing(&player.policies);
                s.civics += p_sums[0];
                if specialty_districts >= 2 {
                    s.civics += p_sums[1];
                }
                if specialty_districts >= 3 {
                    s.civics += p_sums[2];
                }
                if p_sums[3] != 0.0 && specialty_districts >= 1 {
                    s.civics += p_sums[3];
                }
                if governor_active {
                    s.civics += p_sums[4];
                }
            }
        } else if !player.policies.is_empty()
            || !player.attached_modifiers.is_empty()
            || self.query_memo.policy_reads_on.get()
        {
            s.civics +=
                self.city_policy_housing_slow(owner, specialty_districts, governor_active, names);
        }
        if !city.products.is_empty() || !self.game_modes.is_empty() {
            s.other += self.city_resource_industry_effects(city).housing;
        }
        s.civics += government.housing;
        if specialty_districts >= 1 {
            s.civics += government.district_city_housing;
        }
        if count_walls {
            s.other += government.wall_level_housing * active_wall_levels;
        }
        s
    }

    fn city_improvement_housing_cylinder_dense(
        &self,
        city: &City,
        owner: usize,
        tables: &AmenityRuleTables,
        names: &HousingNames,
        slot_slice: &[u32],
        tiles: &[Tile],
    ) -> f64 {
        let map_width = self.map.width;
        let map_height = self.map.height;
        let mut total = 0.0;
        let mut civic_flags: Option<(bool, bool, bool, bool)> = None;
        for &pos in &city.owned_tiles {
            if (pos.1 as u32) >= (map_height as u32) {
                continue;
            }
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
            let tile = &tiles[slot_slice[(pos.1 * map_width + col) as usize] as usize];
            let Some(improvement) = tile.improvement.filter(|_| !tile.pillaged) else {
                continue;
            };
            let imp_lookup = tables.imp_housing(improvement);
            if matches!(imp_lookup, Some(None)) {
                continue;
            }
            if crate::hex::wdistance(city.pos, pos, map_width) > 3 {
                continue;
            }
            match imp_lookup {
                Some(Some(entry)) => {
                    total += entry.base;
                    if entry.has_civic {
                        let (colonialism, cultural_heritage, civil_service, civil_engineering) =
                            *civic_flags.get_or_insert_with(|| {
                                let bits = self.player_tech_civic_bits(owner);
                                (
                                    self.has_civic_with_bits(owner, bits, names.colonialism),
                                    self.has_civic_with_bits(owner, bits, names.cultural_heritage),
                                    self.has_civic_with_bits(owner, bits, names.civil_service),
                                    self.has_civic_with_bits(owner, bits, names.civil_engineering),
                                )
                            });
                        if colonialism {
                            total += entry.civic[0];
                        }
                        if cultural_heritage {
                            total += entry.civic[1];
                        }
                        if civil_service {
                            total += entry.civic[2];
                        }
                        if civil_engineering {
                            total += entry.civic[3];
                        }
                    }
                }
                Some(None) => unreachable!(),
                None => {
                    total += self.city_improvement_housing_uncached_entry(
                        owner,
                        improvement,
                        names,
                        &mut civic_flags,
                    );
                }
            }
        }
        total
    }

    #[cold]
    #[inline(never)]
    fn city_improvement_housing_uncached_entry(
        &self,
        owner: usize,
        improvement: Name,
        names: &HousingNames,
        civic_flags: &mut Option<(bool, bool, bool, bool)>,
    ) -> f64 {
        let spec = self
            .rules
            .improvements
            .get_interned(improvement)
            .expect("a placed improvement is in the ruleset");
        let mut total = spec.housing;
        if !spec.effects.is_empty() {
            let (colonialism, cultural_heritage, civil_service, civil_engineering) = *civic_flags
                .get_or_insert_with(|| {
                    let bits = self.player_tech_civic_bits(owner);
                    (
                        self.has_civic_with_bits(owner, bits, names.colonialism),
                        self.has_civic_with_bits(owner, bits, names.cultural_heritage),
                        self.has_civic_with_bits(owner, bits, names.civil_service),
                        self.has_civic_with_bits(owner, bits, names.civil_engineering),
                    )
                });
            if colonialism {
                total += spec
                    .effects
                    .get("housing_after_colonialism")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == names.mound && cultural_heritage {
                total += spec
                    .effects
                    .get("housing_after_cultural_heritage")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == names.mekewap && civil_service {
                total += spec
                    .effects
                    .get("housing_after_civil_service")
                    .copied()
                    .unwrap_or(0.0);
            }
            if improvement == names.kampung && civil_engineering {
                total += spec
                    .effects
                    .get("housing_after_civil_engineering")
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        total
    }

    #[cold]
    #[inline(never)]
    fn city_improvement_housing_slow(
        &self,
        city: &City,
        owner: usize,
        tables: &AmenityRuleTables,
        names: &HousingNames,
    ) -> f64 {
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let flat_rectangle =
            self.map.sphere().is_none() && self.map.topology == crate::world::Topology::Rectangle;
        let tiles = self.map.tiles.values().as_slice();
        let mut total = 0.0;
        let mut civic_flags: Option<(bool, bool, bool, bool)> = None;
        for &pos in &city.owned_tiles {
            let Some(index) = self.map.tiles.index_of(pos) else {
                continue;
            };
            let tile = &tiles[index];
            let Some(improvement) = tile.improvement.filter(|_| !tile.pillaged) else {
                continue;
            };
            let imp_lookup = tables.imp_housing(improvement);
            if matches!(imp_lookup, Some(None)) {
                continue;
            }
            let dist = if let Some(width) = flat_cylinder_width {
                crate::hex::wdistance(city.pos, pos, width)
            } else if flat_rectangle {
                crate::hex::distance(city.pos, pos)
            } else {
                self.wdist_capped(city.pos, pos, 3)
            };
            if dist > 3 {
                continue;
            }
            match imp_lookup {
                Some(Some(entry)) => {
                    total += entry.base;
                    if entry.has_civic {
                        let (colonialism, cultural_heritage, civil_service, civil_engineering) =
                            *civic_flags.get_or_insert_with(|| {
                                let bits = self.player_tech_civic_bits(owner);
                                (
                                    self.has_civic_with_bits(owner, bits, names.colonialism),
                                    self.has_civic_with_bits(owner, bits, names.cultural_heritage),
                                    self.has_civic_with_bits(owner, bits, names.civil_service),
                                    self.has_civic_with_bits(owner, bits, names.civil_engineering),
                                )
                            });
                        if colonialism {
                            total += entry.civic[0];
                        }
                        if cultural_heritage {
                            total += entry.civic[1];
                        }
                        if civil_service {
                            total += entry.civic[2];
                        }
                        if civil_engineering {
                            total += entry.civic[3];
                        }
                    }
                }
                Some(None) => unreachable!(),
                None => {
                    total += self.city_improvement_housing_uncached_entry(
                        owner,
                        improvement,
                        names,
                        &mut civic_flags,
                    );
                }
            }
        }
        total
    }

    #[cold]
    #[inline(never)]
    fn city_policy_housing_slow(
        &self,
        owner: usize,
        specialty_districts: usize,
        governor_active: bool,
        names: &HousingNames,
    ) -> f64 {
        let mut civics = self.policy_effect(owner, names.city_housing);
        if specialty_districts >= 2 {
            civics += self.policy_effect(owner, names.housing_at_2_districts);
        }
        if specialty_districts >= 3 {
            civics += self.policy_effect(owner, names.housing_at_3_districts);
        }
        let legacy = self.policy_effect(owner, names.housing_at_1_district);
        if legacy != 0.0 && specialty_districts >= 1 {
            civics += legacy;
        }
        if governor_active {
            civics += self.policy_effect(owner, names.governor_housing);
        }
        civics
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

#[cfg(test)]
mod belief_housing_key_tests {
    use super::*;

    /// Two equal readings in a row once cancelled: 2.0 is bit 62 alone, a
    /// multiply leaves a bit-62 difference where it is, and the second XOR
    /// removed it again.
    #[test]
    fn equal_belief_readings_never_cancel_out_of_the_signature() {
        for seed in 0..4096u64 {
            let sig = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed << 7);
            let without = mix_housing_f64(mix_housing_f64(sig, 0.0), 0.0);
            let fed = mix_housing_f64(mix_housing_f64(sig, 2.0), 2.0);
            assert_ne!(without, fed, "signature {sig:#x}");
        }
    }

    fn capital_of_seat_zero(seed: u64) -> (Game, u32) {
        let mut game = Game::new_full(2, 24, 16, seed, 200, 0, false);
        let mut cities = Vec::new();
        for pid in 0..2 {
            let settler = game
                .player_unit_ids(pid)
                .into_iter()
                .find(|unit| game.units[unit].kind == "settler")
                .unwrap();
            let city = game.found_city_for(pid, game.units[&settler].pos, None);
            game.remove_unit(settler);
            cities.push(city);
        }
        (game, cities[0])
    }

    /// The proxy game that found it: a rival city with a Shrine whose
    /// majority faith flipped to one with Feed the World inside a turn, no
    /// tile written in between, kept reading the old faith's housing.
    #[test]
    fn a_city_whose_faith_changes_reads_the_new_faiths_belief_housing() {
        let plain = "Plain Faith".to_string();
        let fed = "Fed Faith".to_string();
        for seed in 91_760..91_776u64 {
            let (mut game, city) = capital_of_seat_zero(seed);
            game.players[0].religion = Some(plain.clone());
            game.players[0].religion_beliefs = Vec::new();
            game.players[1].religion = Some(fed.clone());
            game.players[1].religion_beliefs = vec![crate::name!("feed_the_world")];
            let center = game.cities[&city].pos;
            let site = game.cities[&city]
                .owned_tiles
                .iter()
                .copied()
                .find(|pos| {
                    *pos != center
                        && game.map.tiles[pos].district.is_none()
                        && game.map.tiles[pos].wonder.is_none()
                })
                .unwrap();
            let tile = game.map.tiles.get_mut(&site).unwrap();
            tile.district = Some(crate::name!("holy_site"));
            tile.improvement = None;
            tile.pillaged = false;
            let stored = game.cities.get_mut(&city).unwrap();
            stored.districts.insert(crate::name!("holy_site"), site);
            stored
                .buildings
                .extend([crate::name!("shrine"), crate::name!("temple")]);
            stored.pressure.insert(plain.clone(), 145.0);
            stored.pressure.insert(fed.clone(), 7.0);
            let before = game.city_housing_sources(&game.cities[&city]);
            assert_eq!(
                before,
                game.city_housing_sources_uncached(&game.cities[&city]),
                "seed {seed}"
            );

            let stored = game.cities.get_mut(&city).unwrap();
            stored.pressure.insert(plain.clone(), 108.0);
            stored.pressure.insert(fed.clone(), 227.0);
            let after = game.city_housing_sources(&game.cities[&city]);
            assert_eq!(
                after,
                game.city_housing_sources_uncached(&game.cities[&city]),
                "seed {seed}: the cache kept the old faith's housing"
            );
            assert_eq!(after.buildings, before.buildings + 4.0, "seed {seed}");
        }
    }
}
