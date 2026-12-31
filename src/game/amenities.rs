//! Amenities: what a city needs, what it has, and what they do.
//!
//! `local.rs` counts what a city supplies itself with. Here an empire's
//! luxuries (`game/holdings.rs`) are shared out among its cities; the two make
//! `city_amenities` and its surplus, which set the city's yields and growth.

use crate::small_list::SmallList;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

use super::city::parks::is_unimproved;
use super::modifiers::CardEffects;
use super::*;
use crate::shared_sort::SharedSort;
use local::EmpireAmenities;

mod abroad;
mod local;
mod regional_reach;
pub(super) mod tables;
pub(super) use regional_reach::{KeptRegionalReaches, RegionalSlots};
use tables::{amenity_rule_tables, AmenityRuleTables, FeatureAmenities};

#[cfg(test)]
mod tests;

struct AmenityNames {
    city_amenities: Name,
    palace: Name,
    canal: Name,
    dam: Name,
    canal_dam_amenity: Name,
    commercial_hub: Name,
    stadium: Name,
    stadium_amenity: Name,
    powered_amenity: Name,
    governor_city_amenity: Name,
    geothermal_fissure: Name,
    entertainment_complex: Name,
    mound: Name,
    ski_resort: Name,
    city_park: Name,
    geothermal_fissure_amenity: Name,
    city_luxury_amenity: Name,
    adjacent_lake_amenity: Name,
    natural_history: Name,
    amenity_two_specialty: Name,
    amenity_one_specialty: Name,
    national_park: Name,
    large_city_amenity: Name,
    amenity_at_1_district: Name,
    garrison_amenity: Name,
    amenity_at_2_districts: Name,
    amenity_at_3_districts: Name,
    governor_amenity: Name,
    regional_industry_all: Name,
    power_plant_production: Name,
    power_plants: [Name; 3],
    industrial_zone: Name,
    factory: Name,
    water_park: Name,
    regional_faith: Name,
    regional_faith_range: Name,
    cinnamon: Name,
    cloves: Name,
    perfume: Name,
    lake: Name,
    camp: Name,
    pasture: Name,
    plantation: Name,
}

impl AmenityNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<AmenityNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            city_amenities: Name::new("city_amenities"),
            palace: Name::new("palace"),
            canal: Name::new("canal"),
            dam: Name::new("dam"),
            canal_dam_amenity: Name::new("canal_dam_amenity"),
            commercial_hub: Name::new("commercial_hub"),
            stadium: Name::new("stadium"),
            stadium_amenity: Name::new("stadium_amenity"),
            powered_amenity: Name::new("powered_amenity"),
            governor_city_amenity: Name::new("governor_city_amenity"),
            geothermal_fissure: Name::new("geothermal_fissure"),
            entertainment_complex: Name::new("entertainment_complex"),
            mound: Name::new("mound"),
            ski_resort: Name::new("ski_resort"),
            city_park: Name::new("city_park"),
            geothermal_fissure_amenity: Name::new("geothermal_fissure_amenity"),
            city_luxury_amenity: Name::new("city_luxury_amenity"),
            adjacent_lake_amenity: Name::new("adjacent_lake_amenity"),
            natural_history: Name::new("natural_history"),
            amenity_two_specialty: Name::new("amenity_two_specialty"),
            amenity_one_specialty: Name::new("amenity_one_specialty"),
            national_park: Name::new("national_park"),
            large_city_amenity: Name::new("large_city_amenity"),
            amenity_at_1_district: Name::new("amenity_at_1_district"),
            garrison_amenity: Name::new("garrison_amenity"),
            amenity_at_2_districts: Name::new("amenity_at_2_districts"),
            amenity_at_3_districts: Name::new("amenity_at_3_districts"),
            governor_amenity: Name::new("governor_amenity"),
            regional_industry_all: Name::new("regional_industry_all"),
            power_plant_production: Name::new("power_plant_production"),
            power_plants: ["coal_power_plant", "oil_power_plant", "nuclear_power_plant"]
                .map(Name::new),
            industrial_zone: Name::new("industrial_zone"),
            factory: Name::new("factory"),
            water_park: Name::new("water_park"),
            regional_faith: Name::new("regional_faith"),
            regional_faith_range: Name::new("regional_faith_range"),
            cinnamon: crate::name!("cinnamon"),
            cloves: crate::name!("cloves"),
            perfume: crate::name!("perfume"),
            lake: Name::new("lake"),
            camp: Name::new("camp"),
            pasture: Name::new("pasture"),
            plantation: Name::new("plantation"),
        })
    }

    /// The effects by which a policy card pays Amenities.
    fn paid_by_cards(&self) -> [Name; 8] {
        [
            self.city_amenities,
            self.stadium_amenity,
            self.large_city_amenity,
            self.amenity_at_1_district,
            self.garrison_amenity,
            self.amenity_at_2_districts,
            self.amenity_at_3_districts,
            self.governor_amenity,
        ]
    }

    /// `Resources.Happiness` is 6 on these three rows and 4 on every other
    /// luxury.
    fn serves_six_cities(&self, luxury: Name) -> bool {
        luxury == self.cinnamon || luxury == self.cloves || luxury == self.perfume
    }
}

/// A city's place in the queue for luxuries: its id, its surplus so far and
/// the luxuries it has been given.
type LuxuryTurn = (u32, i64, i64);

/// One kind of luxury as it goes down the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Helping {
    /// The Amenities it has to give, one to a city.
    cities: usize,
    /// It starts at the head of the queue again when it has been down all of
    /// it. Only the copies the World Congress makes count do.
    again: bool,
}

impl Helping {
    fn once(cities: usize) -> Self {
        Self {
            cities,
            again: false,
        }
    }
}

/// Share out an empire's luxuries as Civ VI does. Each serves the cities with
/// the lowest surplus, and the next one sees what it gave.
///
/// The queue starts in the order of the empire's list of cities
/// ([`City::roster_place`]) and is put in order of surplus again for each
/// luxury, so cities level with each other stay as the last luxury left them.
/// The luxuries with the most to give go first. (Read off 330 recorded games
/// and in the installed game; see FIDELITY.md.)
fn deal_luxuries(
    ranked: &mut Vec<LuxuryTurn>,
    scratch: &mut Vec<LuxuryTurn>,
    helpings: &[Helping],
) {
    let n = ranked.len();
    if helpings.is_empty() || n == 0 {
        return;
    }
    ranked.sort_by_key_shared(|&(_, surplus, _)| surplus);
    let mut last = usize::MAX;
    while let Some(cities) = helpings
        .iter()
        .map(|helping| helping.cities)
        .filter(|cities| *cities < last)
        .max()
    {
        last = cities;
        for helping in helpings.iter().filter(|helping| helping.cities == cities) {
            let (rounds, take) = if helping.again {
                (cities / n, cities % n)
            } else {
                (0, cities.min(n))
            };
            serve(ranked, scratch, rounds, take);
        }
    }
}

/// Every city in the queue has `rounds`, and the first `take` one more.
fn serve(ranked: &mut Vec<LuxuryTurn>, scratch: &mut Vec<LuxuryTurn>, rounds: usize, take: usize) {
    let n = ranked.len();
    for (at, (_, surplus, given)) in ranked.iter_mut().enumerate() {
        let share = (rounds + usize::from(at < take)) as i64;
        *surplus += share;
        *given += share;
    }
    if take == 0 || take == n || ranked[take - 1].1 <= ranked[take].1 {
        return;
    }
    // The served and the rest are each still in order of surplus: merge
    // them in O(n), the served first where they are level.
    scratch.clear();
    scratch.reserve(n);
    let (mut i, mut j) = (0, take);
    while i < take && j < n {
        if ranked[i].1 <= ranked[j].1 {
            scratch.push(ranked[i]);
            i += 1;
        } else {
            scratch.push(ranked[j]);
            j += 1;
        }
    }
    scratch.extend_from_slice(&ranked[i..take]);
    scratch.extend_from_slice(&ranked[j..n]);
    std::mem::swap(ranked, scratch);
}

/// Run [`deal_luxuries`] over `cities`, which are in the order of the empire's
/// list, and read the answer off the queue.
fn with_luxuries_dealt<R>(
    cities: impl Iterator<Item = (u32, i64)>,
    helpings: &[Helping],
    read: impl FnOnce(&[LuxuryTurn]) -> R,
) -> R {
    thread_local! {
        static SPLIT_BUFS: RefCell<(Vec<LuxuryTurn>, Vec<LuxuryTurn>)> =
            const { RefCell::new((Vec::new(), Vec::new())) };
    }
    SPLIT_BUFS.with(|cell| {
        let (ranked, scratch) = &mut *cell.borrow_mut();
        ranked.clear();
        ranked.extend(cities.map(|(id, surplus)| (id, surplus, 0)));
        deal_luxuries(ranked, scratch, helpings);
        read(ranked)
    })
}

/// Every city's share of the luxuries.
fn split_luxuries(
    cities: impl Iterator<Item = (u32, i64)>,
    helpings: &[Helping],
) -> BTreeMap<u32, i64> {
    with_luxuries_dealt(cities, helpings, |ranked| {
        ranked.iter().map(|&(id, _, given)| (id, given)).collect()
    })
}

/// Same distribution as [`split_luxuries`], returning only `target`'s share
/// without allocating a `BTreeMap`.
fn split_luxuries_for(
    cities: impl Iterator<Item = (u32, i64)>,
    helpings: &[Helping],
    target: u32,
) -> i64 {
    with_luxuries_dealt(cities, helpings, |ranked| {
        ranked
            .iter()
            .find_map(|&(id, _, given)| (id == target).then_some(given))
            .unwrap_or(0)
    })
}

impl Game {
    /// Montezuma: he approves of luxuries he already enjoys, and covets the
    /// ones he does not.
    pub(super) fn shared_luxuries(&self, observer: usize, subject: usize) -> f64 {
        let mine = self.empire_luxury_names(observer);
        let theirs = self.empire_luxury_names(subject);
        if theirs.is_empty() {
            return 0.0;
        }
        let shared = theirs.iter().filter(|name| mine.contains(*name)).count() as f64;
        // Half the range rewards overlap, half punishes what he is missing.
        (2.0 * shared / theirs.len() as f64) - 1.0
    }

    pub(super) fn city_governor_active(&self, pid: usize, cid: u32) -> bool {
        self.active_city_governor(pid, cid).is_some()
    }

    /// An assignment takes effect for loyalty immediately, even while the
    /// governor is still moving. A governor disabled by a spy does not count.
    pub(super) fn active_city_governor(&self, pid: usize, cid: u32) -> Option<Name> {
        let player = &self.players[pid];
        if !player.governors.contains(&cid) {
            return None;
        }
        player.governor_roster.iter().find_map(|(&name, state)| {
            (state.city == Some(cid) && self.turn >= state.disabled_until).then_some(name)
        })
    }

    /// What the empire's buildings pay `city` for the Governor established there.
    ///
    /// The Audience Chamber: `GOV_TALL_HOUSING_BUFF` and `GOV_TALL_AMENITY_BUFF` go to
    /// all of the player's cities (`COLLECTION_PLAYER_CITIES`) that have a Governor
    /// (`CITY_HAS_GOVERNOR_REQUIREMENTS`), not only to the one with the Plaza.
    pub(super) fn paid_to_a_governed_city(&self, city: &City, effect: Name) -> f64 {
        if self.city_governor_titles(city) == 0 {
            return 0.0;
        }
        self.cities.with_ids_for_owner(city.owner, |ids| {
            ids.iter()
                // A projected city may hold a building the stored one does not.
                .map(|id| {
                    if *id == city.id {
                        city
                    } else {
                        &self.cities[id]
                    }
                })
                .filter(|source| !source.buildings.is_empty())
                .map(|source| self.city_building_effect(source, effect))
                .fold(0.0, |all, one| all + one)
        })
    }

    /// Non-stacking regional building yields and Amenities reaching a city.
    pub(super) fn regional_building_effects(&self, city: &City) -> (Yields, f64) {
        self.memo
            .regional
            .remembered(city.id, || self.regional_building_effects_uncached(city))
    }

    /// Whatever `city`'s owner's regional buildings decide in it: which ones reach it, what
    /// is special about them, and whether they have Power. Two boards that say the same here
    /// have the same [`Self::regional_building_effects`] from them.
    pub(super) fn regional_buildings_reaching(&self, city: &City, mut key: impl FnMut(u64)) {
        let slots = self.regional_slots(city.owner);
        if slots.is_empty() {
            return;
        }
        let rows = &amenity_rule_tables(&self.rules).regional_buildings;
        for slot in slots.reaching(self, city) {
            let powered =
                rows[slot.building].uses_power && self.city_is_powered(&self.cities[&slot.source]);
            key(u64::from(slot.building.id()));
            key(u64::from(slot.source == city.id) << 1 | u64::from(powered));
            for bonus in [slot.production, slot.amenity, slot.at_home] {
                key(bonus.to_bits());
            }
        }
    }

    pub(super) fn regional_slots(&self, pid: usize) -> Arc<RegionalSlots> {
        self.memo.regional_slots.remembered(pid, || {
            let slots = self.regional_slots_uncached(pid);
            Arc::new(RegionalSlots::of(self, pid, slots))
        })
    }

    /// Every active regional building `pid` owns, in city then building
    /// order: that is the order the one additive term, integrated Industrial
    /// Zone production, is summed in.
    fn regional_slots_uncached(&self, pid: usize) -> Vec<RegionalSlot> {
        // ⭐ HOISTED. Mexico City's suzerain bonus depends on the owner and a
        // literal. `grants_city_state_unique_bonus` walks an alliance map and
        // then every player, so asking it per building was once 7.2% of
        // running samples on its own.
        let tables = amenity_rule_tables(&self.rules);
        let names = AmenityNames::get();
        // Even a Palace makes the building list nonempty. Look up both
        // empire bonuses only when the first active regional building pays.
        let mut bonuses = None;
        // A city with its own Factory takes the better of that one, with
        // Watt's 2, and the best other in reach, without them. Khmer's
        // cities in civvis-20261223T060358Z were paid 6 with no Power of
        // their own, max(3 + 2, 6), and 5 when no powered one was in reach.
        let mut slots = Vec::new();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let source = &self.cities[&cid];
                if source.buildings.is_empty() {
                    continue;
                }
                let has_pillaged = !source.pillaged_buildings.is_empty();
                let keepsakes = &source.keepsakes;
                let any_kept = !keepsakes.is_empty();
                for building in &source.buildings {
                    let Some(regional) = tables.regional_buildings.get_interned(*building) else {
                        continue;
                    };
                    if (has_pillaged && source.pillaged_buildings.contains(building))
                        || !self.building_district_is_active(source, building)
                    {
                        continue;
                    }
                    let (mexico, watt) = *bonuses.get_or_insert_with(|| {
                        (
                            self.grants_city_state_unique_bonus(pid, "Mexico City"),
                            self.great_person_bonus(pid, "great_person:factory_production"),
                        )
                    });
                    let mut range = regional.range;
                    if mexico {
                        range += regional.mexico_city_range;
                    }
                    let district = regional.district;
                    let origin = district
                        .and_then(|d| self.city_district_family_position(source, d))
                        .unwrap_or(source.pos);
                    // Tesla and Paxton: "this district's regional buildings".
                    let (reach, production, amenity) = match district.filter(|_| any_kept) {
                        Some(d) if self.district_is_family(d, names.industrial_zone) => {
                            (keepsakes.industry_reach, keepsakes.industry_production, 0)
                        }
                        Some(d) if self.district_is_family(d, names.entertainment_complex) => (
                            keepsakes.entertainment_reach,
                            0,
                            keepsakes.entertainment_amenities,
                        ),
                        _ => (0, 0, 0),
                    };
                    slots.push(RegionalSlot {
                        source: source.id,
                        building: *building,
                        origin,
                        range: range + i32::from(reach),
                        production: f64::from(production),
                        amenity: f64::from(amenity),
                        at_home: if watt != 0.0 && self.building_is_family(*building, names.factory)
                        {
                            watt - f64::from(keepsakes.missed.factory_production)
                        } else {
                            0.0
                        },
                    });
                }
            }
        });
        slots
    }

    /// What `city`'s own Power Plant makes beside its regional yield: a Coal
    /// Power Plant's adjacency and Magnus's 2.
    ///
    /// A city takes the better of its own plant, with those, and the best
    /// other in reach, never both. In 330 live games no city without Vertical
    /// Integration was paid for two, on some 6,000 turns with an Oil or
    /// Nuclear Power Plant in reach of a Coal one; all 449 with it were.
    /// Zaragoza's own Oil Power Plant paid 5 with Magnus's 2 beside a Nuclear
    /// one's 4, and Tervanna's Coal one, 0 and 2, gave way to an Oil one's 3.
    pub(in crate::game) fn own_power_plant_production(&self, city: &City) -> f64 {
        let names = AmenityNames::get();
        let Some(plant) = (city.buildings.iter())
            .copied()
            .find(|building| names.power_plants.contains(building))
        else {
            return 0.0;
        };
        if city.pillaged_buildings.contains(&plant)
            || !self.building_district_is_active(city, plant)
        {
            return 0.0;
        }
        let mut own = Yields::default();
        self.add_building_adjacency(city, &self.rules.buildings[&plant], &mut own);
        own.production + self.governor_effect(city.owner, city.id, names.power_plant_production)
    }

    /// The Production `slot` adds to `city`, of `made` at its source. `own`
    /// keeps [`Game::own_power_plant_production`] between slots.
    ///
    /// Tesla's 2 on a Coal Power Plant, which has no regional yield, goes the
    /// same way. In civvis-t12-20261222T123730Z-cont1, from the turn after he
    /// retired in Addis Ababa, that city's plant paid 4 (its 2 of adjacency
    /// and his 2), Axum's own went on paying 3, and the nine cities in reach
    /// without one were paid 2.
    fn regional_production_reaching(
        &self,
        city: &City,
        slot: &RegionalSlot,
        made: f64,
        integrated: bool,
        own: &mut Option<f64>,
    ) -> f64 {
        let made = made + slot.production;
        if slot.source == city.id {
            return made + slot.at_home;
        }
        if integrated || made <= 0.0 || !AmenityNames::get().power_plants.contains(&slot.building) {
            return made;
        }
        let own = *own.get_or_insert_with(|| self.own_power_plant_production(city));
        (made - own).max(0.0)
    }

    /// How many other cities in the supplied deficit snapshot receive new
    /// Amenities from this legal build. Use the actual district origin and
    /// active regional copies. Credit only the candidate's guaranteed,
    /// unpowered amount, even if it may be powered when it finishes.
    pub(crate) fn short_cities_reached_by_regional_amenity(
        &self,
        source: &City,
        building: Name,
        shortfalls: &[(u32, i64)],
    ) -> usize {
        let regional = &amenity_rule_tables(&self.rules).regional_buildings;
        let Some(offered) = (regional.get_interned(building)).filter(|row| row.amenity > 0.0)
        else {
            return 0;
        };
        let mut range = offered.range;
        if self.grants_city_state_unique_bonus(source.owner, "Mexico City") {
            range += offered.mexico_city_range;
        }
        let origin = (offered.district)
            .and_then(|district| self.city_district_family_position(source, district))
            .unwrap_or(source.pos);
        let slots = self.regional_slots(source.owner);
        shortfalls
            .iter()
            .filter(|&&(cid, need)| {
                if cid == source.id || need <= 0 {
                    return false;
                }
                let target = self.cities[&cid].pos;
                self.wdist(origin, target) <= range
                    && !slots.iter().any(|slot| {
                        let existing = &regional[slot.building];
                        if existing.group != offered.group
                            || self.wdist(slot.origin, target) > slot.range
                        {
                            return false;
                        }
                        let powered =
                            existing.uses_power && self.city_is_powered(&self.cities[&slot.source]);
                        let paid = if powered {
                            existing.powered_amenity
                        } else {
                            existing.amenity
                        };
                        paid >= offered.amenity
                    })
            })
            .count()
    }

    pub(super) fn regional_building_effects_uncached(&self, city: &City) -> (Yields, f64) {
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        for &(_, _, group_yields, group_amenities) in self.regional_groups(city).iter() {
            yields.add(group_yields);
            amenities += group_amenities;
        }
        (yields, amenities)
    }

    /// The same yields by the building that pays them, one row for each kind.
    pub(super) fn regional_building_sources(&self, city: &City) -> Vec<(Name, Yields)> {
        let groups = self.regional_groups(city);
        groups.iter().map(|group| (group.1, group.2)).collect()
    }

    /// What reaches `city` of each kind of regional building: the best of
    /// each kind, for they do not stack.
    fn regional_groups(&self, city: &City) -> SmallList<(usize, Name, Yields, f64), 8> {
        let none = (0, crate::name!("factory"), Yields::default(), 0.0);
        let mut groups = SmallList::<(usize, Name, Yields, f64), 8>::new(none);
        let slots = self.regional_slots(city.owner);
        if slots.is_empty() {
            return groups;
        }
        let names = AmenityNames::get();
        let tables = amenity_rule_tables(&self.rules);
        let mut integrate_industry: Option<bool> = None;
        let mut own_plant: Option<f64> = None;
        for slot in slots.reaching(self, city) {
            let reg = &tables.regional_buildings[slot.building];
            let powered = reg.uses_power && self.city_is_powered(&self.cities[&slot.source]);
            let mut source_yields = if powered {
                self.with_england_power(city.owner, reg.yields, reg.powered_yields)
            } else {
                reg.yields
            };
            let source_amenity = slot.amenity
                + if powered {
                    reg.powered_amenity
                } else {
                    reg.amenity
                };
            let integrate_this_group = reg.industrial
                && *integrate_industry.get_or_insert_with(|| {
                    self.governor_effect(city.owner, city.id, names.regional_industry_all) > 0.0
                });
            source_yields.production = self.regional_production_reaching(
                city,
                slot,
                source_yields.production,
                integrate_this_group,
                &mut own_plant,
            );
            let at = (groups.iter())
                .position(|&(group, ..)| group == reg.group)
                .unwrap_or_else(|| {
                    groups.push((reg.group, slot.building, Yields::default(), 0.0));
                    groups.len() - 1
                });
            let (_, _, paid, amenity) = &mut groups[at];
            paid.food = paid.food.max(source_yields.food);
            if integrate_this_group {
                paid.production += source_yields.production;
            } else {
                paid.production = paid.production.max(source_yields.production);
            }
            paid.gold = paid.gold.max(source_yields.gold);
            paid.science = paid.science.max(source_yields.science);
            paid.culture = paid.culture.max(source_yields.culture);
            paid.faith = paid.faith.max(source_yields.faith);
            *amenity = amenity.max(source_amenity);
        }
        groups.sort_by_key_shared(|&(group, ..)| group);
        groups
    }

    /// Workshop of the World (`TRAIT_POWERED_BUILDINGS_MORE_*`): England's
    /// powered buildings pay 4 more of every yield that Power adds to them.
    /// London's Factory read 3 without Power and 10 with it, 3 + 3 + 4.
    pub(crate) fn with_england_power(
        &self,
        owner: usize,
        unpowered: Yields,
        mut powered: Yields,
    ) -> Yields {
        if self.players[owner].civ == "England" {
            for (paid, before) in [
                (&mut powered.food, unpowered.food),
                (&mut powered.production, unpowered.production),
                (&mut powered.gold, unpowered.gold),
                (&mut powered.science, unpowered.science),
                (&mut powered.culture, unpowered.culture),
            ] {
                if *paid > before {
                    *paid += self.rules.abilities.trait_powered_buildings_more_production;
                }
            }
        }
        powered
    }

    /// World-wonder yields whose Civilopedia text names a radius are emitted
    /// from the wonder tile, not duplicated as an ordinary local yield.
    pub(super) fn regional_wonder_effects(&self, city: &City) -> (Yields, f64) {
        if !self.cities.player_has_any_wonder(city.owner) {
            return (Yields::default(), 0.0);
        }
        let tables = amenity_rule_tables(&self.rules);
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        self.cities.with_ids_for_owner(city.owner, |cids| {
            for &scid in cids {
                let source = &self.cities[&scid];
                if source.wonders.is_empty() {
                    continue;
                }
                for (&wonder, &position) in source.working_wonders() {
                    let entry = &tables.wonders[wonder];
                    let dist_within = |range: i32| -> bool {
                        if let Some(w) = flat_cylinder_width {
                            (position.1 - city.pos.1).abs() <= range
                                && crate::hex::wdistance(position, city.pos, w) <= range
                        } else {
                            self.wdist(position, city.pos) <= range
                        }
                    };
                    if entry.regional_range > 0 && dist_within(entry.regional_range) {
                        yields.add(entry.regional_yields);
                        amenities += entry.regional_amenity;
                    }
                    if entry.regional_faith != 0.0 && dist_within(entry.regional_faith_range) {
                        yields.faith += entry.regional_faith;
                    }
                }
            }
        });
        (yields, amenities)
    }

    pub fn empire_luxuries(&self, pid: usize) -> usize {
        let kinds = self.amenity_kinds(pid);
        kinds.iter().filter(|kind| !self.is_bonus(**kind)).count()
    }

    /// Distinct luxury resources that actually supply the empire. A resource
    /// must be improved (or lie under a City Center); merely owning an
    /// unimproved copy does not unlock its Amenities or Aztec combat bonus.
    /// Zanzibar's two synthetic luxuries participate in those same systems.
    /// Asked once per luxury allocation, which is itself asked once per city,
    /// so a six-city empire re-derived its own luxuries dozens of times a turn.
    pub(super) fn empire_luxury_names(&self, pid: usize) -> BTreeSet<Name> {
        let kinds = self.amenity_kinds(pid);
        let luxuries = kinds.iter().filter(|kind| !self.is_bonus(**kind));
        luxuries.copied().collect()
    }

    /// [`Self::empire_luxury_names`], and for the Suzerain of Buenos Aires the
    /// bonus resources, which give an Amenity without being Luxuries.
    pub(super) fn amenity_kinds(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        self.memo.lux_names.remembered(pid, || {
            self.kept_luxury_names(pid).unwrap_or_else(|| {
                let kinds = Arc::new(self.amenity_kinds_uncached(pid));
                self.keep_luxury_names(pid, &kinds);
                kinds
            })
        })
    }

    pub(super) fn amenity_kinds_uncached(&self, pid: usize) -> BTreeSet<Name> {
        let names = AmenityNames::get();
        let holdings = self.holdings(pid);
        let mut kinds = holdings.luxuries();
        if self.grants_city_state_unique_bonus(pid, "Zanzibar") {
            kinds.insert(names.cinnamon);
            if !self.base_ruleset.uses_bbg()
                || self.players[pid].techs.contains(&crate::name!("banking"))
            {
                kinds.insert(names.cloves);
            }
        }
        if self.grants_city_state_unique_bonus(pid, "Buenos Aires") {
            kinds.extend(holdings.bonus_resources());
        }
        if let Some((_, clients)) = (self.client_luxuries.as_ref()).filter(|(seat, _)| *seat == pid)
        {
            kinds.extend(clients.iter().copied());
        }
        kinds
    }

    /// How many cities one kind gives an Amenity. Cinnamon, Cloves and Perfume
    /// serve six and other Luxuries four. A bonus resource of Buenos Aires'
    /// Suzerain serves one (`Amount` 1): on 197 turns of four live games the
    /// cities had one Amenity more for each kind, dealt after the Luxuries.
    fn cities_served(&self, names: &AmenityNames, kind: Name) -> usize {
        if self.is_bonus(kind) {
            1
        } else if names.serves_six_cities(kind) {
            6
        } else {
            4
        }
    }

    /// How many cities one more kind of luxury gives an Amenity to.
    pub(super) fn cities_a_luxury_serves(&self, luxury: Name) -> usize {
        self.cities_served(AmenityNames::get(), luxury)
    }

    /// What `kind` brings to the queue. Every copy counts while the World
    /// Congress says so (`copies`); the two cities Montezuma's own luxuries
    /// serve beyond the rest are added once.
    fn helping(
        &self,
        names: &AmenityNames,
        kind: Name,
        copies: usize,
        tlatoani: Option<&[Name]>,
    ) -> Helping {
        let his = tlatoani.is_some_and(|own| own.contains(&kind));
        let more = if his { 2 } else { 0 };
        Helping {
            cities: self.cities_served(names, kind) * copies + more,
            again: copies > 1,
        }
    }

    /// Gifts for the Tlatoani: "Luxury resources in his territory provide an
    /// Amenity to 2 extra cities". `None` for anybody but Montezuma.
    fn luxuries_for_the_tlatoani(&self, pid: usize) -> Option<Vec<Name>> {
        self.has_ability(pid, "gifts_for_the_tlatoani")
            .then(|| self.luxuries_of_their_own(pid))
    }

    /// What each of `cities` cities gets when every kind reaches them all.
    fn amenities_for_every_city(&self, pid: usize, cities: usize) -> Option<i64> {
        let kinds = self.amenity_kinds(pid);
        let all_go_round = || !kinds.iter().any(|kind| self.is_bonus(*kind));
        (cities <= 1 || cities <= 4 && all_go_round()).then_some(kinds.len() as i64)
    }

    /// Gathering Storm removed the free population Amenity: cities require
    /// ceil(population / 2), while the final Palace supplies the capital with
    /// two Amenities.
    pub fn city_amenities_required(city: &City) -> i64 {
        (city.pop.max(1) as i64 + 1) / 2
    }

    /// `luxury_amenity_allocations_uncached` values every city in the empire, so asking
    /// each of N cities for its Amenities cost N * N of these. Under a memo
    /// scope each city is valued once.
    pub fn city_local_amenities(&self, city: &City) -> i64 {
        let is_stored = self
            .cities
            .get(&city.id)
            .is_some_and(|stored| std::ptr::eq(stored, city));
        if is_stored {
            if let Some(cached) = self.memo.amenities.get(&city.id) {
                return cached;
            }
            if let Some(kept) = self.kept_local_amenities(city) {
                self.memo.amenities.keep(city.id, kept);
                return kept;
            }
        }
        let value = self.city_local_amenities_uncached(city);
        if is_stored {
            self.memo.amenities.keep(city.id, value);
            self.keep_local_amenities(city, value);
        }
        value
    }

    /// The resources `city` has improved, and how many plots of each: within
    /// the 3 tiles it can work, under an improvement of any sort that is not
    /// pillaged, and of a kind its owner can see. One under a City Center or a
    /// district is not improved. The game asks this one count (library,
    /// `331bbc`) for the Grand Bazaar, Taruga, Johannesburg and Ethiopia.
    #[cold]
    #[inline(never)]
    pub(super) fn resources_improved_in(&self, city: &City) -> SmallList<(Name, u32), 8> {
        let mut kinds = SmallList::<(Name, u32), 8>::new((crate::name!("mine"), 0));
        for &position in &city.owned_tiles {
            let tile = &self.map.tiles[&position];
            let Some(resource) = tile.resource else {
                continue;
            };
            if is_unimproved(tile)
                || tile.pillaged
                || tile.district.is_some()
                || self.wdist(city.pos, position) > CITY_WORK_RANGE
                || !self.resource_visible_to(city.owner, resource)
            {
                continue;
            }
            match kinds.iter_mut().find(|(kind, _)| *kind == resource) {
                Some((_, plots)) => *plots += 1,
                None => kinds.push((resource, 1)),
            }
        }
        kinds
    }

    /// How many different kinds of a class of resource `city` has improved.
    pub(super) fn kinds_improved_in(&self, city: &City, class: &str) -> usize {
        let improved = self.resources_improved_in(city);
        let of_class = improved.iter().filter(|(kind, _)| {
            let spec = self.rules.resources.get_interned(*kind);
            spec.is_some_and(|spec| spec.class == class)
        });
        of_class.count()
    }

    /// What `city`'s Grand Bazaar pays for the kinds of luxury it has improved.
    /// The game adds this to the city's share once the luxuries are dealt, so it
    /// makes the city no less needy: 187 of 190 logged boards of the Ottomans.
    pub(crate) fn amenities_of_a_bazaar(&self, city: &City) -> i64 {
        let paid_by_luxury = &amenity_rule_tables(&self.rules).paid_by_luxury;
        let works = |building: &Name| {
            city.buildings.contains(building)
                && !city.pillaged_buildings.contains(building)
                && self.building_district_is_active(city, *building)
        };
        let working = paid_by_luxury
            .iter()
            .filter(|(building, _)| works(building));
        let each: f64 = working.map(|(_, each)| each).sum();
        if each == 0.0 {
            return 0;
        }
        (each * self.kinds_improved_in(city, "luxury") as f64).round() as i64
    }

    /// How needy `city`, which supplies itself with `local`, is when the
    /// luxuries are dealt.
    fn surplus_before_luxuries(&self, city: &City, local: i64) -> i64 {
        local - self.amenities_of_a_bazaar(city) - Self::city_amenities_required(city)
    }

    /// Each distinct luxury gives +1 Amenity to the four cities that need it
    /// most. Gifts for the Tlatoani raises that reach to six for the Aztecs.
    /// Allocating luxuries is an empire-wide decision, but every caller wants
    /// one city's share of it. Deriving it per city was the single largest
    /// redundancy in the city layer.
    pub(super) fn city_luxury_amenities(&self, city: &City) -> i64 {
        let pid = city.owner;
        let splits = &self.memo.lux_alloc;
        if let Some(split) = splits.peek(&pid) {
            return split.get(&city.id).copied().unwrap_or(0);
        }
        if !splits.is_open() {
            if let Some(amenities) = self.kept_luxury_for_city(pid, city.id) {
                return amenities;
            }
        }
        // The split is the empire's: every city of `pid` asks for the same one.
        let split = self.kept_luxury_split(pid).unwrap_or_else(|| {
            let split = self.luxury_amenity_allocations_uncached(pid);
            self.keep_luxury_split(pid, &split);
            split
        });
        let amenities = split.get(&city.id).copied().unwrap_or(0);
        splits.keep(pid, split);
        amenities
    }

    /// How many of its empire's luxuries each city of `pid` is given.
    pub(in crate::game) fn luxury_amenity_allocations_uncached(
        &self,
        pid: usize,
    ) -> BTreeMap<u32, i64> {
        let cities: Vec<&City> = self.cities.with_ids_for_owner(pid, |cids| {
            cids.iter().map(|cid| &self.cities[cid]).collect()
        });
        let to_each = |count: usize| cities.iter().map(|city| (city.id, count as i64)).collect();
        let mut congress = self.active_congress_effects.iter();
        let has_congress =
            congress.any(|it| it.expires > self.turn && it.resolution == "luxury_policy");
        if !has_congress {
            if let Some(count) = self.amenities_for_every_city(pid, cities.len()) {
                return to_each(count as usize);
            }
        }
        let _memo = self.city_yields_query_memo();
        let names = AmenityNames::get();
        let mut helpings = SmallList::<Helping, 32>::new(Helping::once(0));
        let tlatoani = self.luxuries_for_the_tlatoani(pid);
        for &luxury in self.amenity_kinds(pid).iter() {
            if has_congress && self.congress_effect_active("luxury_policy", "B", &luxury) {
                continue;
            }
            let copies =
                if has_congress && self.congress_effect_active("luxury_policy", "A", &luxury) {
                    self.resource_access_count(pid, &luxury).max(1) as usize
                } else {
                    1_usize
                };
            helpings.push(self.helping(names, luxury, copies, tlatoani.as_deref()));
        }
        // Where every luxury reaches every city, no city's need matters.
        let mut all = helpings.iter();
        if all.all(|helping| !helping.again && helping.cities >= cities.len()) {
            return to_each(helpings.len());
        }
        let locals = self.local_amenities_of(pid, &cities);
        self.keep_local_amenities_batch(pid, &locals);
        // The queue starts in the order of the empire's own list of cities.
        let surpluses = locals.iter().zip(&cities).map(|(&(cid, local), city)| {
            let surplus = self.surplus_before_luxuries(city, local);
            (city.roster_place, (cid, surplus))
        });
        let mut queue: Vec<_> = surpluses.collect();
        queue.sort_by_key_shared(|&(place, _)| place);
        split_luxuries(queue.into_iter().map(|(_, city)| city), &helpings)
    }

    /// Amenities supplied to this city before subtracting its population need
    /// or an empire-wide bankruptcy penalty.
    ///
    /// On a mirrored board this includes the host-to-model correction the
    /// mirror derived (`observed_city_amenity_adjustments`), so the count a
    /// viewer reads beside `amenities_required` is the host's own count and
    /// not the model's — the two disagreed by up to three on live Rome
    /// (host 3, model 6, run civvis-20260816T011314Z t151). The host shares its
    /// luxuries out before the turn's growth, and holds some we cannot see.
    /// The surplus below reads through here, so the correction is applied
    /// exactly once.
    pub fn city_amenities(&self, city: &City) -> i64 {
        let adj = if self.observed_city_amenity_adjustments.is_empty() {
            0
        } else {
            self.observed_city_amenity_adjustments
                .get(&city.id)
                .copied()
                .unwrap_or(0)
        };
        // Dealing luxuries to the neediest cities already counts their
        // local supply together. Let this city's lookup use that count.
        let shared = self.city_luxury_amenities(city);
        self.city_local_amenities(city) + shared + adj
    }

    pub fn city_amenity_surplus(&self, city: &City) -> i64 {
        self.city_amenities(city)
            - Self::city_amenities_required(city)
            - self.players[city.owner].bankruptcy_amenity_penalty
    }

    /// Exact clone-free [`Game::city_amenity_surplus`] for a hypothetical
    /// freshly founded `pop == 1` city at `site` (`cid = next_id`), returning
    /// `None` on rare edge cases so the caller can fall back to
    /// `speculative_clone`.
    pub(super) fn speculative_new_city_amenity_surplus(
        &self,
        pid: usize,
        site: Pos,
        is_capital: bool,
        has_trajan_monument: bool,
        next_id: u32,
    ) -> Option<i64> {
        if self.opens_in_a_later_era()
            || (self.active_congress_effects.iter())
                .any(|e| e.expires > self.turn && e.resolution == "luxury_policy")
            || !self.observed_city_palaces.is_empty()
            || (!self.observed_city_amenity_adjustments.is_empty()
                && self
                    .observed_city_amenity_adjustments
                    .contains_key(&next_id))
        {
            return None;
        }
        let tables = amenity_rule_tables(&self.rules);
        if has_trajan_monument && tables.buildings.contains_name(crate::name!("monument")) {
            return None;
        }
        let existing_palace = self.cities.palace_city_id(pid);
        if is_capital && existing_palace.is_some() {
            return None;
        }
        let is_palace =
            is_capital || (existing_palace.is_none() && !self.palace_passes_by_a_new_city(pid));
        let leader_amenities = self.leader_amenities_once_founded(pid, site, is_palace)?;
        let site_idx = self.map.tiles.index_of(site)?;
        let tiles = self.map.tiles.values().as_slice();
        let site_tile = &tiles[site_idx];
        if site_tile.owner_city.is_some() || self.city_at(site).is_some() {
            return None;
        }

        let _memo = self.query_memo();
        let kept_parks = self.memo.national_parks.peek(&pid);
        let no_parks = kept_parks.map(|parks| parks.is_empty());
        if !no_parks.unwrap_or_else(|| self.established_national_parks(pid).is_empty()) {
            return None;
        }

        // A new kind of luxury reaches the other cities too, and so does one
        // that becomes Montezuma's own.
        if let Some(resource) = site_tile.resource.filter(|_| !site_tile.pillaged) {
            let counts = self.is_luxury(resource)
                || self.is_bonus(resource)
                    && self.grants_city_state_unique_bonus(pid, "Buenos Aires");
            let new_kind = || !self.amenity_kinds(pid).contains(&resource);
            let own = self.luxuries_for_the_tlatoani(pid);
            let newly_his = || own.is_some_and(|own| !own.contains(&resource));
            if counts && (new_kind() || newly_his()) {
                return None;
            }
        }

        let names = AmenityNames::get();
        let mut natural_wonder = None;

        // City center tile (`prepare_city_center` clears forest/jungle/marsh and improvements).
        if let Some(feature) = site_tile.feature {
            if !matches!(feature.as_str(), "forest" | "jungle" | "marsh") {
                natural_wonder = natural_wonder.or(tables.features.get_interned(feature).copied());
            }
        }

        // First-ring unowned tiles claimed in `self.nbrs(site)` order.
        for nb in self.nbrs(site) {
            let Some(nb_idx) = self.map.tiles.index_of(nb) else {
                continue;
            };
            let nb_tile = &tiles[nb_idx];
            if nb_tile.owner_city.is_some() {
                continue;
            }
            if nb_tile.resource.is_some() && nb_tile.improvement.is_some() && !nb_tile.pillaged {
                return None;
            }
            if let Some(feature) = nb_tile.feature {
                natural_wonder = natural_wonder.or(tables.features.get_interned(feature).copied());
            }
            if let Some(improvement) = nb_tile.improvement {
                if tables.improvements.contains_name(improvement) {
                    return None;
                }
            }
        }

        // Land past its free ring can hold what lifts it, or the whole empire: Mother
        // Russia's tiles took in a luxury somebody had left improved (2026-12-27).
        if self.opens_on_more_than_its_free_ring(pid, site, |tile| {
            let left_improved = tile.owner_city.is_none()
                && tile.resource.is_some()
                && tile.improvement.is_some()
                && !tile.pillaged;
            left_improved
                || (tile.improvement).is_some_and(|it| tables.improvements.contains_name(it))
                || (tile.feature).is_some_and(|it| tables.features.get_interned(it).is_some())
        }) {
            return None;
        }

        let empire = EmpireAmenities::of(self, pid);
        let garrisoned = self.unit_ids_at(site).iter().any(|id| {
            let unit = &self.units[id];
            unit.owner == pid && self.rules.units[unit.kind].class == "military"
        });
        let palace = if is_palace {
            tables.palace_amenity
        } else {
            0.0
        };
        let supply = palace
            + leader_amenities
            + empire.regional_amenities_at(site)
            + natural_wonder.map_or(0.0, |it| self.natural_wonder_amenities(site, it))
            + empire.to_a_new_city(site, garrisoned);
        let new_local = supply.round() as i64 - self.war_weariness_new_city_loss(pid);

        let existing_count = self.cities.with_ids_for_owner(pid, |cids| cids.len());
        let new_count = existing_count + 1;
        let luxury = if let Some(count) = self.amenities_for_every_city(pid, new_count) {
            count
        } else {
            let tlatoani = self.luxuries_for_the_tlatoani(pid);
            let kinds = self.amenity_kinds(pid);
            let helping = |&luxury| self.helping(names, luxury, 1, tlatoani.as_deref());
            let helpings: Vec<_> = kinds.iter().map(helping).collect();
            if helpings.iter().all(|helping| helping.cities >= new_count) {
                helpings.len() as i64
            } else {
                let mut cities: Vec<&City> = self.cities.with_ids_for_owner(pid, |cids| {
                    cids.iter().map(|cid| &self.cities[cid]).collect()
                });
                cities.sort_by_key_shared(|city| city.roster_place);
                let locals = self.local_amenities_of(pid, &cities);
                let surpluses = locals.iter().zip(&cities);
                let mut queue: Vec<_> = surpluses
                    .map(|(&(cid, local), city)| (cid, self.surplus_before_luxuries(city, local)))
                    .collect();
                // It takes the place left empty last, or the next one.
                let place = self.players[pid].empty_roster_places.last().copied();
                let at = place.map_or(cities.len(), |place| {
                    cities.partition_point(|city| city.roster_place < place)
                });
                queue.insert(at, (next_id, new_local - 1));
                split_luxuries_for(queue.into_iter(), &helpings, next_id)
            }
        };
        Some(new_local + luxury - 1 - self.players[pid].bankruptcy_amenity_penalty)
    }

    /// What the buildings of `slots`, all in reach, pay in Amenities: the best of each kind.
    fn regional_amenity_of<'a>(&self, slots: impl Iterator<Item = &'a RegionalSlot>) -> f64 {
        let regional = &amenity_rule_tables(&self.rules).regional_buildings;
        let mut groups = SmallList::<(usize, f64), 8>::new((0, 0.0));
        for slot in slots {
            let row = &regional[slot.building];
            let powered = row.uses_power && self.city_is_powered(&self.cities[&slot.source]);
            let paid = slot.amenity
                + if powered {
                    row.powered_amenity
                } else {
                    row.amenity
                };
            match groups.iter_mut().find(|(group, _)| *group == row.group) {
                Some((_, best)) => *best = best.max(paid),
                None => groups.push((row.group, paid.max(0.0))),
            }
        }
        groups.sort_by_key_shared(|&(group, _)| group);
        let mut amenities = 0.0;
        for &(_, group_amenities) in groups.iter() {
            amenities += group_amenities;
        }
        amenities
    }

    /// The row of `Happinesses` a city stands on. The stock game's, since the
    /// December 2020 restoration: Ecstatic from 5 Amenities over the need,
    /// Happy from 3, and Displeased from -2 down to Revolt at -7 or worse.
    pub(super) fn happiness_band(&self, city: &City) -> &HappinessBand {
        self.rules
            .parameters
            .happiness_at(self.city_amenity_surplus(city))
    }

    /// The policy effects that move a city's yields only through the count of
    /// its Amenities.
    pub(crate) fn effects_on_amenities_alone() -> [Name; 8] {
        AmenityNames::get().paid_by_cards()
    }

    /// Whether a city's yields and its growth are the same at two surpluses of
    /// Amenities: on one row of `Happinesses`, and on one side of each limit
    /// that something asks about besides (growth in the citizens' plan, the
    /// Euphoric cities of a government, Anacaona's Gold).
    pub(crate) fn yields_alike_at(&self, one: i64, other: i64) -> bool {
        const LIMITS: [i64; 4] = [-2, 3, 5, super::city::EUPHORIC_AMENITIES];
        let row = |surplus| std::ptr::from_ref(self.rules.parameters.happiness_at(surplus));
        let side = |limit: &i64| (one >= *limit) == (other >= *limit);
        one == other || (row(one) == row(other) && LIMITS.iter().all(side))
    }

    pub(super) fn amenity_yield_mult(&self, city: &City) -> f64 {
        self.happiness_band(city).yield_multiplier()
    }

    // -------------------------------------------------------- unit helpers
}
