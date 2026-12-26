//! Amenities: what a city needs, where its amenities come from, and what
//! they do.
//!
//! Luxuries (`empire_luxuries`, `shared_luxuries`, `luxury_access_count`,
//! the per-city luxury allocation), a city's required and local amenities,
//! `city_amenities` and the surplus, war weariness, and the yield and growth
//! multipliers amenities apply.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use crate::small_list::SmallList;
use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

use super::key_mix::KeyMix;
use super::modifiers::CardEffects;
use super::*;
use crate::shared_sort::SharedSort;
use local::EmpireAmenities;

mod abroad;
mod local;
pub(super) mod tables;
use tables::{amenity_rule_tables, AmenityRuleTables, FeatureAmenities, ResourceClass};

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

    /// `Resources.Happiness` is 6 on these three rows and 4 on every other
    /// luxury.
    fn serves_six_cities(&self, luxury: Name) -> bool {
        luxury == self.cinnamon || luxury == self.cloves || luxury == self.perfume
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LuxuryAllocBoardKey {
    rules_ptr: usize,
    pid: usize,
    tiles_state_id: u64,
    player_sig: u64,
    other_sig: u64,
    war_deals_pol_sig: u64,
    owner_cities_sig: u64,
    garrison_sig: u64,
}

struct LuxuryAllocBoardSlot {
    key: LuxuryAllocBoardKey,
    rules_weak: Weak<crate::rules::Rules>,
    secondary_tiles_state_id: u64,
    alloc: Arc<BTreeMap<u32, i64>>,
    local_amenities: Arc<Vec<(u32, i64)>>,
    no_national_parks: bool,
    last_use: u32,
}

fn hash_bytes_fast(bytes: &[u8]) -> u64 {
    const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ (bytes.len() as u64);
    let (chunks, rem) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        h = (h ^ word).wrapping_mul(MUL);
    }
    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= u64::from(b) << (i * 8);
        }
        h = (h ^ tail).wrapping_mul(MUL);
    }
    h
}

struct LuxuryAllocBoardSet {
    ways: [Option<LuxuryAllocBoardSlot>; 4],
    clock: u32,
}

impl LuxuryAllocBoardSet {
    const EMPTY: Self = Self {
        ways: [const { None }; 4],
        clock: 0,
    };

    #[inline]
    fn tick(&mut self) -> u32 {
        if self.clock == u32::MAX {
            for (i, slot) in self.ways.iter_mut().enumerate() {
                if let Some(s) = slot.as_mut() {
                    s.last_use = (i as u32) + 1;
                }
            }
            self.clock = 5;
        }
        self.clock += 1;
        self.clock
    }
}

#[inline]
fn luxury_alloc_set_index(key: &LuxuryAllocBoardKey) -> usize {
    (key.pid.wrapping_mul(0x9E37_79B9) ^ (key.other_sig as usize) ^ (key.owner_cities_sig as usize))
        & 31
}

thread_local! {
    static LUXURY_ALLOC_BOARD_CACHE: RefCell<Box<[LuxuryAllocBoardSet]>> =
        RefCell::new(
            (0..32)
                .map(|_| LuxuryAllocBoardSet::EMPTY)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        );
}

#[inline]
fn amenity_cache_audit_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_AMENITY_CACHE_AUDIT").is_some())
}

/// A city's place in the queue for luxuries: its id, its surplus so far and
/// the luxuries it has been given.
type LuxuryTurn = (u32, i64, i64);

type ResourceCensus = crate::fast_map::FastMap<Name, i32>;

#[derive(PartialEq, Eq)]
struct CensusKey {
    rules: usize,
    tiles: u64,
    cities: u64,
    pid: usize,
}

struct KeptCensus {
    key: CensusKey,
    /// Keeps the address in `key` from being given to other rules.
    _rules: Weak<crate::rules::Rules>,
    census: Arc<ResourceCensus>,
}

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
        let out = crate::logged(|| self.shared_luxuries_inner(observer, subject));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} shared_luxuries {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&observer), crate::Show::show(&subject)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub(super) fn shared_luxuries_inner(&self, observer: usize, subject: usize) -> f64 {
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
        self.players[pid].governors.contains(&cid)
            && self.players[pid]
                .governor_roster
                .values()
                .any(|state| state.city == Some(cid) && self.turn >= state.disabled_until)
    }

    /// Non-stacking regional building yields and Amenities reaching a city.
    pub(super) fn regional_building_effects(&self, city: &City) -> (Yields, f64) {
        self.memo
            .regional
            .remembered(city.id, || self.regional_building_effects_uncached(city))
    }

    pub(super) fn regional_slots(&self, pid: usize) -> Arc<Vec<RegionalSlot>> {
        self.memo
            .regional_slots
            .remembered(pid, || Arc::new(self.regional_slots_uncached(pid)))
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
        let mut mexico_city_regional_range: Option<bool> = None;
        // A city with its own Factory takes the better of that one, with
        // Watt's 2, and the best other in reach, without them. Khmer's
        // cities in civvis-20261223T060358Z were paid 6 with no Power of
        // their own, max(3 + 2, 6), and 5 when no powered one was in reach.
        let watt = self.great_person_bonus(pid, "great_person:factory_production");
        let mut slots = Vec::new();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let source = &self.cities[&cid];
                if source.buildings.is_empty() {
                    continue;
                }
                let mexico = *mexico_city_regional_range
                    .get_or_insert_with(|| self.grants_city_state_unique_bonus(pid, "Mexico City"));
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
        let slots = self.regional_slots(city.owner);
        if slots.is_empty() {
            return (Yields::default(), 0.0);
        }
        let names = AmenityNames::get();
        let tables = amenity_rule_tables(&self.rules);
        let flat_cylinder_width = (self.map.sphere().is_none()
            && self.map.topology == crate::world::Topology::Cylinder)
            .then_some(self.map.width);
        let mut groups = SmallList::<(usize, Yields, f64), 8>::new((0, Yields::default(), 0.0));
        let mut integrate_industry: Option<bool> = None;
        let mut own_plant: Option<f64> = None;
        for slot in slots.iter() {
            if flat_cylinder_width.is_some() && (slot.origin.1 - city.pos.1).abs() > slot.range {
                continue;
            }
            let dist = match flat_cylinder_width {
                Some(w) => crate::hex::wdistance(slot.origin, city.pos, w),
                None => self.wdist_capped(slot.origin, city.pos, slot.range),
            };
            if dist > slot.range {
                continue;
            }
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
                .position(|&(group, _, _)| group == reg.group)
                .unwrap_or_else(|| {
                    groups.push((reg.group, Yields::default(), 0.0));
                    groups.len() - 1
                });
            let entry = &mut groups[at];
            entry.1.food = entry.1.food.max(source_yields.food);
            if integrate_this_group {
                entry.1.production += source_yields.production;
            } else {
                entry.1.production = entry.1.production.max(source_yields.production);
            }
            entry.1.gold = entry.1.gold.max(source_yields.gold);
            entry.1.science = entry.1.science.max(source_yields.science);
            entry.1.culture = entry.1.culture.max(source_yields.culture);
            entry.1.faith = entry.1.faith.max(source_yields.faith);
            entry.2 = entry.2.max(source_amenity);
        }
        groups.sort_by_key_shared(|&(group, _, _)| group);
        let mut yields = Yields::default();
        let mut amenities = 0.0;
        for &(_, group_yields, group_amenities) in groups.iter() {
            yields.add(group_yields);
            amenities += group_amenities;
        }
        (yields, amenities)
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
        let out = crate::logged(|| self.empire_luxuries_inner(pid));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} empire_luxuries {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn empire_luxuries_inner(&self, pid: usize) -> usize {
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
        let out = crate::logged(|| self.amenity_kinds_inner(pid));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} amenity_kinds {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub(super) fn amenity_kinds_inner(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        self.memo.lux_names.remembered(pid, || {
            self.kept_luxury_names(pid).unwrap_or_else(|| {
                let kinds = self.empire_luxury_names_arc(pid);
                self.keep_luxury_names(pid, &kinds);
                kinds
            })
        })
    }

    pub(super) fn is_bonus(&self, resource: Name) -> bool {
        let spec = self.rules.resources.get_interned(resource);
        spec.is_some_and(|spec| spec.class == "bonus")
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

    /// What `kind` brings to the queue. Every copy counts while the World
    /// Congress says so (`copies`); the two cities Montezuma's own luxuries
    /// serve beyond the rest are added once.
    fn helping(
        &self,
        names: &AmenityNames,
        kind: Name,
        copies: usize,
        tlatoani: Option<&BTreeMap<Name, i32>>,
    ) -> Helping {
        let his = tlatoani.is_some_and(|own| own.contains_key(&kind));
        let more = if his { 2 } else { 0 };
        Helping {
            cities: self.cities_served(names, kind) * copies + more,
            again: copies > 1,
        }
    }

    /// Gifts for the Tlatoani: "Luxury resources in his territory provide an
    /// Amenity to 2 extra cities". `None` for anybody but Montezuma.
    fn luxuries_for_the_tlatoani(&self, pid: usize) -> Option<BTreeMap<Name, i32>> {
        self.has_ability(pid, "gifts_for_the_tlatoani")
            .then(|| self.luxuries_of_their_own(pid))
    }

    /// The luxuries `pid` holds on land of their own or from a Great Merchant,
    /// each with its copies less those traded away. What a city-state or a
    /// deal brings is not among them.
    pub(super) fn luxuries_of_their_own(&self, pid: usize) -> BTreeMap<Name, i32> {
        let out = crate::logged(|| self.luxuries_of_their_own_inner(pid));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} luxuries_of_their_own {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub(super) fn luxuries_of_their_own_inner(&self, pid: usize) -> BTreeMap<Name, i32> {
        let census = self.kept_resource_census(pid);
        let luxury = |name: &Name| {
            let spec = self.rules.resources.get_interned(*name);
            spec.is_some_and(|spec| spec.class == "luxury")
        };
        let mut own: BTreeMap<Name, i32> = census
            .iter()
            .filter(|(name, _)| luxury(name))
            .map(|(name, copies)| (*name, *copies))
            .collect();
        for (name, copies) in self.merchant_luxuries(pid) {
            *own.entry(name).or_insert(0) += copies;
        }
        for deal in &self.active_trade_deals {
            let given = if deal.ends <= self.turn {
                continue;
            } else if deal.from == pid {
                &deal.offer.resources
            } else if deal.to == pid {
                &deal.request.resources
            } else {
                continue;
            };
            for (resource, copies) in given {
                if let Some(held) = own.get_mut(&Name::new(resource)) {
                    *held -= copies;
                }
            }
        }
        own.retain(|_, copies| *copies > 0);
        own
    }

    /// [`Self::connected_resource_census`], kept while the tiles and `pid`'s
    /// cities are as they were: every attack of Montezuma's asks for it.
    fn kept_resource_census(&self, pid: usize) -> Arc<ResourceCensus> {
        thread_local! {
            static KEPT: RefCell<Vec<KeptCensus>> = const { RefCell::new(Vec::new()) };
        }
        let key = CensusKey {
            rules: Arc::as_ptr(&self.rules) as usize,
            tiles: self.map.tiles.state_id(),
            cities: self.cities.vision_stamps().owned(pid),
            pid,
        };
        if key.tiles == 0 {
            return Arc::new(self.connected_resource_census(pid));
        }
        KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if let Some(found) = kept.iter().find(|entry| entry.key == key) {
                return Arc::clone(&found.census);
            }
            let census = Arc::new(self.connected_resource_census(pid));
            if kept.len() == 4 {
                kept.remove(0);
            }
            kept.push(KeptCensus {
                key,
                _rules: Arc::downgrade(&self.rules),
                census: Arc::clone(&census),
            });
            census
        })
    }

    /// What each of `cities` cities gets when every kind reaches them all.
    fn amenities_for_every_city(&self, pid: usize, cities: usize) -> Option<i64> {
        let kinds = self.amenity_kinds(pid);
        let all_go_round = || !kinds.iter().any(|kind| self.is_bonus(*kind));
        (cities <= 1 || cities <= 4 && all_go_round()).then_some(kinds.len() as i64)
    }

    pub(super) fn empire_luxury_names_uncached(&self, pid: usize) -> BTreeSet<Name> {
        let shared = self.empire_luxury_names_arc(pid);
        Arc::try_unwrap(shared).unwrap_or_else(|arc| (*arc).clone())
    }

    fn empire_luxury_names_arc(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        let mut on_board = self.empire_luxury_names_on_board(pid);
        // Outside the kept answer, whose key is the tiles and the deals.
        for (luxury, _) in self.merchant_luxuries(pid) {
            if !on_board.contains(&luxury)
                && self.resource_access_count(pid, luxury.as_str()) > 0
            {
                Arc::make_mut(&mut on_board).insert(luxury);
            }
        }
        // What a live board is told of its own Luxuries (deals, mostly).
        for &(_, luxury) in self
            .observed_luxury_adjustments
            .keys()
            .filter(|(seat, _)| *seat == pid)
        {
            let held = self.resource_access_count(pid, luxury.as_str()) > 0;
            if held && !on_board.contains(&luxury) {
                Arc::make_mut(&mut on_board).insert(luxury);
            } else if !held && on_board.contains(&luxury) {
                Arc::make_mut(&mut on_board).remove(&luxury);
            }
        }
        match &self.client_luxuries {
            Some((seat, names)) if *seat == pid && !names.is_subset(&on_board) => {
                Arc::new(on_board.union(names).copied().collect())
            }
            _ => on_board,
        }
    }

    /// The same names from the tiles, clients and deals this board carries.
    pub(super) fn empire_luxury_names_on_board(&self, pid: usize) -> Arc<BTreeSet<Name>> {
        // Which city-states this player is suzerain of, and whether an Amani
        // is sharing their luxuries, are the same for every luxury in the
        // ruleset; deciding them per resource meant re-deriving every
        // city-state's patron twenty-odd times over.
        let can_cs = self.player_can_have_cs_bonus(pid);
        let owner_player = &self.players[pid];
        let mut clients = SmallList::<usize, 16>::new(0);
        if can_cs && (!owner_player.envoys.is_empty() || !owner_player.governor_roster.is_empty()) {
            for player in self.players.iter() {
                if player.is_city_state() && self.suzerain_of(player.id) == Some(pid) {
                    clients.push(player.id);
                }
            }
        }
        let clients: &[usize] = &clients;
        let amani_minor = if self.players[pid].governor_roster.is_empty() {
            None
        } else {
            self.amani_city_state_for_effect(pid, "luxury_resources")
                .map(|(_, minor)| minor)
        };
        let bonuses = can_cs && self.grants_city_state_unique_bonus(pid, "Buenos Aires");
        let has_resource_trade = !self.active_trade_deals.is_empty()
            && self.active_trade_deals.iter().any(|deal| {
                deal.ends > self.turn
                    && (deal.from == pid || deal.to == pid)
                    && (!deal.offer.resources.is_empty() || !deal.request.resources.is_empty())
            });
        let zanzibar = can_cs && self.grants_city_state_unique_bonus(pid, "Zanzibar");
        let tiles_state_id = self.map.tiles.state_id();
        let knowledge = self.knowledge_key(pid);
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct EmpireLuxKey {
            rules_ptr: usize,
            tiles_state_id: u64,
            knowledge: u64,
            owned_sig: u64,
            trade_deals_sig: u64,
            flags: u8,
        }
        struct EmpireLuxSlot {
            key: EmpireLuxKey,
            rules_weak: Weak<crate::rules::Rules>,
            secondary_tiles_state_id: u64,
            local_tiles_hash: u64,
            luxuries: Arc<BTreeSet<Name>>,
            last_use: u32,
        }
        struct EmpireLuxSet {
            ways: [Option<EmpireLuxSlot>; 4],
            clock: u32,
        }
        impl EmpireLuxSet {
            const EMPTY: Self = Self {
                ways: [const { None }; 4],
                clock: 0,
            };
            #[inline]
            fn tick(&mut self) -> u32 {
                if self.clock == u32::MAX {
                    for (i, slot) in self.ways.iter_mut().enumerate() {
                        if let Some(s) = slot.as_mut() {
                            s.last_use = (i as u32) + 1;
                        }
                    }
                    self.clock = 5;
                }
                self.clock += 1;
                self.clock
            }
        }
        thread_local! {
            static EMPIRE_LUXURY_NAMES_TLS: RefCell<Box<[EmpireLuxSet]>> = RefCell::new(
                (0..32)
                    .map(|_| EmpireLuxSet::EMPTY)
                    .collect::<Vec<_>>()
                    .into_boxed_slice(),
            );
        }
        let compute_lux_local_hash = || -> u64 {
            const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
            let tiles = self.map.tiles.values().as_slice();
            let dense_cyl = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && self.map.topology == crate::world::Topology::Cylinder;
            let map_width = self.map.width;
            let map_height = self.map.height;
            let slot_slice = self.map.tiles.slot_slice();
            let mut h = 0xcbf2_9ce4_8422_2325u64;
            let mut hash_owner = |owner: usize| {
                self.cities.with_ids_for_owner(owner, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        h = (h ^ u64::from(cid)).wrapping_mul(MUL);
                        if dense_cyl {
                            for &pos in &city.owned_tiles {
                                let tile = if pos.1 >= 0 && pos.1 < map_height {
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
                                    &tiles[slot_slice[(pos.1 * map_width + col) as usize] as usize]
                                } else {
                                    &self.map.tiles[&pos]
                                };
                                let Some(resource) = tile.resource else {
                                    continue;
                                };
                                let w0 = u64::from(resource.id())
                                    | (u64::from(tile.improvement.map_or(u32::MAX, |i| i.id()))
                                        << 32);
                                let w1 = u64::from(tile.district.map_or(u32::MAX, |d| d.id()))
                                    | (u64::from(tile.pillaged) << 32)
                                    | (u64::from(pos == city.pos) << 33);
                                h = (h ^ w0).wrapping_mul(MUL);
                                h = (h ^ w1).wrapping_mul(MUL);
                            }
                        } else {
                            for &pos in &city.owned_tiles {
                                let tile = match self.map.tiles.index_of(pos) {
                                    Some(index) => &tiles[index],
                                    None => &self.map.tiles[&pos],
                                };
                                let Some(resource) = tile.resource else {
                                    continue;
                                };
                                let w0 = u64::from(resource.id())
                                    | (u64::from(tile.improvement.map_or(u32::MAX, |i| i.id()))
                                        << 32);
                                let w1 = u64::from(tile.district.map_or(u32::MAX, |d| d.id()))
                                    | (u64::from(tile.pillaged) << 32)
                                    | (u64::from(pos == city.pos) << 33);
                                h = (h ^ w0).wrapping_mul(MUL);
                                h = (h ^ w1).wrapping_mul(MUL);
                            }
                        }
                    }
                });
            };
            hash_owner(pid);
            for &minor in clients {
                hash_owner(minor);
            }
            if let Some(minor) = amani_minor {
                if !clients.contains(&minor) {
                    hash_owner(minor);
                }
            }
            h ^ (h >> 29)
        };
        let cache_key = (tiles_state_id != 0).then(|| {
            const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
            let city_stamps = self.cities.vision_stamps();
            let mut owned_sig = city_stamps.owned(pid).wrapping_mul(MUL);
            for &minor in clients {
                owned_sig = (owned_sig
                    ^ (minor as u64).wrapping_mul(0x517c_c1b7_2722_0a95)
                    ^ city_stamps.owned(minor))
                .wrapping_mul(MUL);
            }
            if let Some(minor) = amani_minor {
                if !clients.contains(&minor) {
                    owned_sig = (owned_sig
                        ^ (minor as u64).wrapping_mul(0x94d0_49bb_1331_11eb)
                        ^ city_stamps.owned(minor))
                    .wrapping_mul(MUL);
                }
            }
            owned_sig ^= owned_sig >> 29;
            let trade_deals_sig = if has_resource_trade {
                let mut sig = 1u64;
                for deal in &self.active_trade_deals {
                    if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                        let dir = u64::from(deal.from == pid) | 2;
                        sig = (sig ^ dir).wrapping_mul(MUL);
                        for (res, &amt) in &deal.offer.resources {
                            let rh = hash_bytes_fast(res.as_bytes());
                            sig = (sig ^ rh ^ (amt as u64)).wrapping_mul(MUL);
                        }
                        sig = (sig ^ 0xA5A5_5A5A).wrapping_mul(MUL);
                        for (res, &amt) in &deal.request.resources {
                            let rh = hash_bytes_fast(res.as_bytes());
                            sig = (sig ^ rh ^ ((amt as u64).rotate_left(17))).wrapping_mul(MUL);
                        }
                    }
                }
                sig ^ (sig >> 29)
            } else {
                0
            };
            EmpireLuxKey {
                rules_ptr: Arc::as_ptr(&self.rules) as usize,
                tiles_state_id,
                knowledge,
                owned_sig,
                trade_deals_sig,
                flags: u8::from(bonuses) | (u8::from(zanzibar) << 1),
            }
        });
        let mut computed_local_hash: Option<u64> = None;
        if let Some(key) = cache_key {
            let set_idx = (pid.wrapping_mul(0x9E37_79B9)
                ^ (key.owned_sig as usize)
                ^ (key.trade_deals_sig as usize))
                & 31;
            let hit = EMPIRE_LUXURY_NAMES_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut has_key_match = false;
                let key_core_eq = |s: &EmpireLuxSlot| {
                    // `s.rules_weak` pins the `ArcInner<Rules>` address, so matching
                    // live `key.rules_ptr` guarantees `strong_count >= 1` with no atomic load.
                    s.key.rules_ptr == key.rules_ptr
                        && s.key.knowledge == key.knowledge
                        && s.key.owned_sig == key.owned_sig
                        && s.key.trade_deals_sig == key.trade_deals_sig
                        && s.key.flags == key.flags
                };
                // Pass 1: exact primary or cross-board secondary `tiles_state_id` hit.
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if key_core_eq(s) {
                            has_key_match = true;
                            if s.key.tiles_state_id == key.tiles_state_id
                                || s.secondary_tiles_state_id == key.tiles_state_id
                            {
                                let lux = Arc::clone(&s.luxuries);
                                let stamp = set.tick();
                                if let Some(slot) = set.ways[w].as_mut() {
                                    slot.last_use = stamp;
                                }
                                return Some(lux);
                            }
                        }
                    }
                }
                if !has_key_match {
                    return None;
                }
                // Pass 2: newest matching way whose write log connects to `self.map.tiles`.
                let mut best_cand: Option<(usize, u32, u64, bool)> = None;
                for (w, slot_opt) in set.ways.iter().enumerate() {
                    let Some(s) = slot_opt.as_ref() else {
                        continue;
                    };
                    if !key_core_eq(s) {
                        continue;
                    }
                    if best_cand.is_some_and(|(_, lu, _, _)| s.last_use <= lu) {
                        continue;
                    }
                    if self
                        .map
                        .tiles
                        .single_writes_since_state(s.key.tiles_state_id)
                        .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.key.tiles_state_id, false));
                    } else if s.secondary_tiles_state_id != 0
                        && self
                            .map
                            .tiles
                            .single_writes_since_state(s.secondary_tiles_state_id)
                            .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.secondary_tiles_state_id, true));
                    }
                }
                if let Some((w, _, prev_state_id, is_secondary)) = best_cand {
                    if let Some(writes) = self.map.tiles.single_writes_since_state(prev_state_id) {
                        let tiles_slice = self.map.tiles.values().as_slice();
                        let untouched = writes.iter().all(|&(_, _, pos_opt)| {
                            let Some(pos) = pos_opt else {
                                return false;
                            };
                            let Some(idx) = self.map.tiles.index_of(pos) else {
                                return false;
                            };
                            let Some(cid) = tiles_slice[idx].owner_city else {
                                return true;
                            };
                            let Some(owner) = self.cities.owner_of(cid) else {
                                return true;
                            };
                            owner != pid && !clients.contains(&owner) && amani_minor != Some(owner)
                        });
                        if untouched {
                            let stamp = set.tick();
                            let slot = set.ways[w].as_mut().expect("matched luxury names slot");
                            if is_secondary {
                                slot.secondary_tiles_state_id = key.tiles_state_id;
                            } else {
                                slot.key.tiles_state_id = key.tiles_state_id;
                            }
                            slot.last_use = stamp;
                            return Some(Arc::clone(&slot.luxuries));
                        }
                    }
                }
                // Pass 3: Cross-board resource-tile hash match (`Game` <-> `player_decision_view`).
                let local_hash = compute_lux_local_hash();
                computed_local_hash = Some(local_hash);
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if key_core_eq(s) && s.local_tiles_hash == local_hash {
                            let lux = Arc::clone(&s.luxuries);
                            let stamp = set.tick();
                            if let Some(slot) = set.ways[w].as_mut() {
                                if slot.key.tiles_state_id != key.tiles_state_id {
                                    slot.secondary_tiles_state_id = key.tiles_state_id;
                                }
                                slot.last_use = stamp;
                            }
                            return Some(lux);
                        }
                    }
                }
                None
            });
            if let Some(cached) = hit {
                if !amenity_cache_audit_enabled() {
                    return cached;
                }
                let fresh = self.empire_luxury_names_compute(
                    pid,
                    clients,
                    amani_minor,
                    bonuses,
                    zanzibar,
                    has_resource_trade,
                );
                assert_eq!(
                    *cached, fresh,
                    "CIVVIS_AMENITY_CACHE_AUDIT: stale empire_luxury_names for seat {pid} on turn {}",
                    self.turn
                );
                return cached;
            }
        }
        let luxuries = Arc::new(self.empire_luxury_names_compute(
            pid,
            clients,
            amani_minor,
            bonuses,
            zanzibar,
            has_resource_trade,
        ));
        if let Some(key) = cache_key {
            let local_tiles_hash = computed_local_hash.unwrap_or_else(compute_lux_local_hash);
            let set_idx = (pid.wrapping_mul(0x9E37_79B9)
                ^ (key.owned_sig as usize)
                ^ (key.trade_deals_sig as usize))
                & 31;
            EMPIRE_LUXURY_NAMES_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut victim = 0usize;
                let mut lru = u32::MAX;
                for (w, slot) in set.ways.iter().enumerate() {
                    match slot {
                        None => {
                            victim = w;
                            break;
                        }
                        Some(s) if s.rules_weak.strong_count() == 0 => {
                            victim = w;
                            break;
                        }
                        Some(s) if s.last_use < lru => {
                            lru = s.last_use;
                            victim = w;
                        }
                        _ => {}
                    }
                }
                let stamp = set.tick();
                set.ways[victim] = Some(EmpireLuxSlot {
                    key,
                    rules_weak: Arc::downgrade(&self.rules),
                    secondary_tiles_state_id: 0,
                    local_tiles_hash,
                    luxuries: Arc::clone(&luxuries),
                    last_use: stamp,
                });
            });
        }
        luxuries
    }

    #[allow(clippy::too_many_arguments)]
    fn empire_luxury_names_compute(
        &self,
        pid: usize,
        clients: &[usize],
        amani_minor: Option<usize>,
        bonuses: bool,
        zanzibar: bool,
        has_resource_trade: bool,
    ) -> BTreeSet<Name> {
        let mut luxuries: BTreeSet<Name> = if !has_resource_trade {
            // Fast path: with no active resource trades for `pid`, every
            // connected copy held by `pid`, a suzerained city-state, or Amani's
            // city-state yields a positive net count iff `pid` has unlocked the
            // resource. Scanning directly avoids allocating per-owner census
            // maps and skips non-luxury resources and already-seen luxuries.
            let mut found = BTreeSet::new();
            let mut seen_bits = [0u64; 8];
            let industry = crate::name!("industry");
            let corporation = crate::name!("corporation");
            let dense_flat = self.map.sphere().is_none()
                && self.map.tiles.is_complete_dense()
                && matches!(
                    self.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                );
            let map_width = self.map.width;
            let map_height = self.map.height;
            let wraps = self.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = self.map.tiles.slot_slice();
            let tables = amenity_rule_tables(&self.rules);
            let map_tiles = self.map.tiles.values().as_slice();
            let mut collect_owner = |owner: usize, bonuses: bool| {
                self.cities.with_ids_for_owner(owner, |cids| {
                    for &cid in cids {
                        let city = &self.cities[&cid];
                        for &position in &city.owned_tiles {
                            let tile = if dense_flat && position.1 >= 0 && position.1 < map_height {
                                let mut col = position.0 + (position.1 >> 1);
                                if wraps {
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
                                    &map_tiles[slot_slice[(position.1 * map_width + col) as usize]
                                        as usize]
                                } else if col >= 0 && col < map_width {
                                    &map_tiles[slot_slice[(position.1 * map_width + col) as usize]
                                        as usize]
                                } else {
                                    &self.map.tiles[&position]
                                }
                            } else {
                                match self.map.tiles.index_of(position) {
                                    Some(index) => &map_tiles[index],
                                    None => &self.map.tiles[&position],
                                }
                            };
                            let Some(resource) = tile.resource else {
                                continue;
                            };
                            if tile.pillaged {
                                continue;
                            }
                            let Some(rentry) = tables.resources.get_interned(resource) else {
                                continue;
                            };
                            if rentry.class != ResourceClass::Luxury
                                && !(bonuses && rentry.class == ResourceClass::Bonus)
                            {
                                continue;
                            }
                            let rid = resource.id() as usize;
                            if rid < 512 {
                                if (seen_bits[rid >> 6] & (1u64 << (rid & 63))) != 0 {
                                    continue;
                                }
                            } else if found.contains(&resource) {
                                continue;
                            }
                            let connects = position == city.pos
                                || tile.improvement.is_some_and(|improvement| {
                                    improvement == industry
                                        || improvement == corporation
                                        || rentry.connected_by.contains(&improvement)
                                });
                            if !connects {
                                continue;
                            }
                            let unlocked = if !rentry.needs_unlock {
                                true
                            } else if let Some(spec) = self.rules.resources.get_interned(resource) {
                                self.unlocked(pid, &spec.tech, &spec.civic)
                            } else {
                                false
                            };
                            if unlocked {
                                if rid < 512 {
                                    seen_bits[rid >> 6] |= 1u64 << (rid & 63);
                                }
                                found.insert(resource);
                            }
                        }
                    }
                });
            };
            // Buenos Aires counts the bonus resources its Suzerain owns.
            collect_owner(pid, bonuses);
            for &minor in clients {
                collect_owner(minor, false);
            }
            if let Some(minor) = amani_minor {
                if !clients.contains(&minor) {
                    collect_owner(minor, false);
                }
            }
            found
        } else {
            let held = LuxuryHoldings {
                own: self.connected_resource_census(pid),
                clients: clients
                    .iter()
                    .map(|minor| self.connected_resource_census(*minor))
                    .collect(),
                amani: amani_minor.map(|minor| self.connected_resource_census(minor)),
            };
            // Single pass over active deals involving `pid` to accumulate net
            // traded copies per interned resource Name — avoiding repeated
            // O(deals) `BTreeMap<String, i32>` scans + `memcmp` per candidate.
            let mut trade_net: crate::fast_map::FastMap<Name, i32> =
                crate::fast_map::FastMap::default();
            for deal in &self.active_trade_deals {
                if deal.ends <= self.turn {
                    continue;
                }
                let sign = if deal.from == pid {
                    -1
                } else if deal.to == pid {
                    1
                } else {
                    continue;
                };
                for (key, &amt) in &deal.offer.resources {
                    if let Some((&name, _)) = self.rules.resources.get_key_value(key) {
                        *trade_net.entry(name).or_insert(0) += sign * amt;
                    }
                }
                for (key, &amt) in &deal.request.resources {
                    if let Some((&name, _)) = self.rules.resources.get_key_value(key) {
                        *trade_net.entry(name).or_insert(0) -= sign * amt;
                    }
                }
            }
            let mut found = BTreeSet::new();
            let mut seen_bits = [0u64; 8];
            let mut eval_cand = |name: Name| {
                let rid = name.id() as usize;
                if rid < 512 {
                    let word = &mut seen_bits[rid >> 6];
                    let bit = 1u64 << (rid & 63);
                    if (*word & bit) != 0 {
                        return;
                    }
                    *word |= bit;
                } else if found.contains(&name) {
                    return;
                }
                let Some(spec) = self.rules.resources.get_interned(name) else {
                    return;
                };
                let bonus = spec.class == "bonus";
                if spec.class != "luxury" && !(bonuses && bonus) {
                    return;
                }
                let visible = self.unlocked(pid, &spec.tech, &spec.civic);
                let ordinary = if visible {
                    held.own.get(&name).copied().unwrap_or(0)
                        + held
                            .clients
                            .iter()
                            .filter(|_| !bonus)
                            .map(|c| c.get(&name).copied().unwrap_or(0))
                            .sum::<i32>()
                } else {
                    0
                } + trade_net.get(&name).copied().unwrap_or(0);
                let shared = held
                    .amani
                    .as_ref()
                    .filter(|c| !bonus && visible && c.get(&name).copied().unwrap_or(0) > 0)
                    .map(|_| 1)
                    .unwrap_or(0);
                if ordinary.max(shared) > 0 {
                    found.insert(name);
                }
            };
            for &name in held.own.keys() {
                eval_cand(name);
            }
            for census in &held.clients {
                for &name in census.keys() {
                    eval_cand(name);
                }
            }
            if let Some(census) = &held.amani {
                for &name in census.keys() {
                    eval_cand(name);
                }
            }
            for &name in trade_net.keys() {
                eval_cand(name);
            }
            found
        };
        if zanzibar {
            let names = AmenityNames::get();
            luxuries.insert(names.cinnamon);
            luxuries.insert(names.cloves);
        }
        luxuries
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
        let out = crate::logged(|| self.city_local_amenities_inner(city));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} city_local_amenities {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&city)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn city_local_amenities_inner(&self, city: &City) -> i64 {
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
            if tile.improvement.is_none()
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
        // The split is the empire's, not the city's: every city of `pid`
        // asks for the same one. It is kept beside the yields from one
        // read-only pass to the next (`KeptDerivations`), so a caller with no
        // query scope open across the cities no longer splits the empire's
        // luxuries once per city.
        let (amenities, owned_for_memo) = match self.kept_luxury_split(pid) {
            Some(kept) => {
                let amenities = kept.get(&city.id).copied().unwrap_or(0);
                (amenities, Some(kept))
            }
            None => {
                let shared = self.luxury_amenity_allocations_shared(pid);
                self.keep_luxury_split(pid, &shared);
                let amenities = shared.get(&city.id).copied().unwrap_or(0);
                let owned = if splits.is_open() {
                    Some(Arc::try_unwrap(shared).unwrap_or_else(|arc| (*arc).clone()))
                } else {
                    None
                };
                (amenities, owned)
            }
        };
        if let Some(value) = owned_for_memo {
            splits.keep(pid, value);
        }
        amenities
    }

    fn luxury_alloc_board_key(
        &self,
        pid: usize,
        cities: &[&City],
        tables: &AmenityRuleTables,
    ) -> Option<LuxuryAllocBoardKey> {
        let player = &self.players[pid];
        let mix_str = |acc: &mut u64, s: &str| {
            *acc = (*acc ^ hash_bytes_fast(s.as_bytes())).key_mix();
        };
        let mut player_sig = (self.knowledge_key(pid)
            ^ u64::from(player.is_minor)
            ^ (u64::from(player.is_barbarian) << 1)
            ^ (u64::from(player.is_free_city) << 2))
            .key_mix();
        mix_str(&mut player_sig, player.civ.as_str());
        if let Some(gov) = player.government.as_deref() {
            mix_str(&mut player_sig, gov);
        }
        if let Some(pan) = player.pantheon.as_deref() {
            mix_str(&mut player_sig, pan);
        }
        if let Some(rel) = player.religion.as_deref() {
            mix_str(&mut player_sig, rel);
        }
        player_sig = (player_sig ^ (player.governors.len() as u64)).key_mix();
        for &gcid in &player.governors {
            player_sig = (player_sig ^ u64::from(gcid)).key_mix();
        }
        player_sig = (player_sig ^ (player.governor_roster.len() as u64)).key_mix();
        for (gname, gstate) in &player.governor_roster {
            let established = self
                .established_roster_governor(pid, *gname, gstate)
                .unwrap_or(u32::MAX);
            let active = self.turn >= gstate.disabled_until;
            player_sig = (player_sig ^ u64::from(gname.id())).key_mix();
            player_sig = (player_sig
                ^ ((u64::from(gstate.city.unwrap_or(u32::MAX)) << 32)
                    | u64::from(established)
                    | (u64::from(active) << 63)))
                .key_mix();
            for promo in &gstate.promotions {
                mix_str(&mut player_sig, promo.as_str());
            }
        }
        if !player.improved_abroad.is_empty() {
            let (mounds, resorts) = self.amenity_works_abroad(pid);
            player_sig = (player_sig ^ ((mounds as u64) << 32) ^ resorts as u64).key_mix();
        }
        for kept in &player.artemis_outlived {
            player_sig =
                (player_sig ^ ((kept.0 as u64) << 32) ^ u64::from(kept.1 as u32)).key_mix();
        }
        player_sig = (player_sig ^ (player.city_power.len() as u64)).key_mix();
        for (&pcid, &pwr) in &player.city_power {
            player_sig = (player_sig ^ ((u64::from(pcid) << 32) ^ pwr.to_bits())).key_mix();
        }
        if let Some((_, names)) = self
            .client_luxuries
            .as_ref()
            .filter(|(seat, _)| *seat == pid)
        {
            for name in names.iter() {
                player_sig = (player_sig ^ u64::from(name.id())).key_mix();
            }
        }
        for (&(seat, luxury), &copies) in self.observed_luxury_adjustments.iter() {
            if seat == pid {
                let entry = (u64::from(luxury.id()) << 32) | u64::from(copies as u32);
                player_sig = (player_sig ^ entry).key_mix();
            }
        }
        player_sig ^= player_sig >> 29;
        let mut wdp = (self.wars.len() as u64)
            .key_mix()
            .wrapping_add(self.at_war.len() as u64);
        for &(a, b) in &self.at_war {
            wdp = (wdp ^ (((a as u64) << 32) | (b as u64))).key_mix();
        }
        let mut active_deals = 0u64;
        for deal in &self.active_trade_deals {
            if deal.ends > self.turn && (deal.from == pid || deal.to == pid) {
                active_deals += 1;
                let mut d = ((deal.from as u64) << 16) ^ (deal.to as u64);
                for (res, &amt) in &deal.offer.resources {
                    let rh = hash_bytes_fast(res.as_bytes());
                    d = (d ^ rh ^ (amt as u64)).key_mix();
                }
                for (res, &amt) in &deal.request.resources {
                    let rh = hash_bytes_fast(res.as_bytes());
                    d = (d ^ rh ^ ((amt as u64).rotate_left(17))).key_mix();
                }
                wdp = (wdp ^ d).key_mix();
            }
        }
        wdp = (wdp ^ active_deals ^ (u64::from(player.anarchy_turns > 0) << 63)).key_mix();
        wdp = (wdp ^ (self.war_weariness_amenity_loss(pid) as u64)).key_mix();
        wdp = (wdp ^ (player.policies.len() as u64)).key_mix();
        let garrison_amenity = AmenityNames::get().garrison_amenity;
        let mut has_garrison_policy = false;
        for &p in &player.policies {
            let pid_u = p.id() as usize;
            wdp = (wdp ^ (pid_u as u64)).key_mix();
            if player.anarchy_turns == 0 && tables.card_amenities.worth(p, garrison_amenity) != 0.0
            {
                has_garrison_policy = true;
            }
        }
        if !self.active_congress_effects.is_empty() {
            for eff in &self.active_congress_effects {
                if eff.expires > self.turn {
                    mix_str(&mut wdp, eff.resolution.as_str());
                    mix_str(&mut wdp, eff.outcome.as_str());
                    mix_str(&mut wdp, eff.target.as_str());
                }
            }
        }
        wdp ^= wdp >> 29;

        let city_stamps = self.cities.vision_stamps();
        let has_roster = !player.governor_roster.is_empty();
        let mut other_sig = self.game_speed.scale(100.0).to_bits().key_mix()
            ^ city_stamps.owned(pid).rotate_left(13);
        mix_str(&mut other_sig, self.base_ruleset.id());
        let check_amenity_rel = !tables.specialty_beliefs.is_empty();
        let mut any_amenity_religion = false;
        let has_alliances = !player.alliances.is_empty();
        let mut cs_candidate_mask = 0u8;
        for p in &self.players {
            if p.is_city_state() {
                let suz = self.suzerain_of(p.id);
                let suz_u = suz.unwrap_or(usize::MAX) as u64;
                other_sig = (other_sig
                    ^ ((p.id as u64) << 48)
                    ^ (u64::from(p.alive) << 40)
                    ^ (suz_u << 16))
                    .key_mix();
                if suz == Some(pid) || (has_roster && p.alive) {
                    other_sig = (other_sig ^ city_stamps.owned(p.id)).key_mix();
                    mix_str(&mut other_sig, p.civ.as_str());
                }
                if p.alive && (suz == Some(pid) || (has_alliances && suz.is_some())) {
                    let civ_bytes = p.civ.as_bytes();
                    if crate::specmap::same_bytes(civ_bytes, b"Mexico City") {
                        cs_candidate_mask |= 1;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Buenos Aires") {
                        cs_candidate_mask |= 2;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Zanzibar") {
                        cs_candidate_mask |= 4;
                    } else if crate::specmap::same_bytes(civ_bytes, b"Muscat") {
                        cs_candidate_mask |= 8;
                    }
                }
            }
            if let Some(rel) = p.religion.as_deref() {
                other_sig = (other_sig
                    ^ ((p.id as u64) << 16)
                    ^ (p.religion_beliefs.len() as u64)
                    ^ 0x5555_0001)
                    .key_mix();
                mix_str(&mut other_sig, rel);
                for &belief in &p.religion_beliefs {
                    let bid = belief.id() as usize;
                    other_sig = (other_sig ^ (bid as u64)).key_mix();
                    if check_amenity_rel
                        && !any_amenity_religion
                        && tables.specialty_beliefs.contains(&belief)
                    {
                        any_amenity_religion = true;
                    }
                }
            }
        }
        if cs_candidate_mask != 0 && self.player_can_have_cs_bonus(pid) {
            let mut cs_bits = 0u64;
            if (cs_candidate_mask & 1) != 0
                && self.grants_city_state_unique_bonus(pid, "Mexico City")
            {
                cs_bits |= 1;
            }
            if (cs_candidate_mask & 2) != 0
                && self.grants_city_state_unique_bonus(pid, "Buenos Aires")
            {
                cs_bits |= 2;
            }
            if (cs_candidate_mask & 4) != 0 && self.grants_city_state_unique_bonus(pid, "Zanzibar")
            {
                cs_bits |= 4;
            }
            if (cs_candidate_mask & 8) != 0 && self.grants_city_state_unique_bonus(pid, "Muscat") {
                cs_bits |= 8;
            }
            other_sig = (other_sig ^ (cs_bits << 56)).key_mix();
        }
        other_sig ^= other_sig >> 29;

        let leader_amenities = self.has_leader_amenities(pid);
        let minority_amenity = any_amenity_religion && self.gains_every_follower_belief(pid);
        let mut oc = cities.len() as u64;
        for &c in cities {
            if leader_amenities {
                // India's follow the followers, which nothing else here does.
                oc = (oc ^ self.leader_amenities(c).to_bits()).key_mix();
            }
            oc = (oc
                ^ ((u64::from(c.id) << 32)
                    | (u64::from(c.pop as u32) << 16)
                    | u64::from(c.roster_place)
                    | (u64::from(c.is_capital) << 62)))
                .key_mix();
            oc = (oc
                ^ (((c.pos.0 as i64 as u64) << 32)
                    | (c.pos.1 as u32 as u64)
                    | (u64::from(c.encampment_pillaged) << 63)))
                .key_mix();
            oc = (oc ^ (c.original_owner as u64) ^ (c.palace_key() << 32)).key_mix();
            let proj_id = match c.queue.first() {
                Some(Item::Project { project }) => project.id(),
                _ => u32::MAX,
            };
            oc = (oc ^ u64::from(proj_id)).key_mix();
            let mut dist_count = 0u64;
            for &(d, ref positions) in &c.districts.0 {
                let did = u64::from(d.id());
                dist_count += positions.len() as u64;
                for &p in positions {
                    oc = (oc ^ (did ^ ((p.0 as u64) << 16) ^ (p.1 as u64))).key_mix();
                }
            }
            oc = (oc ^ dist_count).key_mix();
            let mut bldg_count = 0u64;
            if !c.buildings.is_empty() {
                for &b in &c.buildings {
                    if tables.luxury_buildings.contains_name(b) {
                        bldg_count += 1;
                        oc = (oc ^ u64::from(b.id())).key_mix();
                    }
                }
            }
            oc = (oc ^ bldg_count).key_mix();
            let mut pillaged_count = 0u64;
            if !c.pillaged_buildings.is_empty() {
                for &b in &c.pillaged_buildings {
                    if tables.luxury_buildings.contains_name(b) {
                        pillaged_count += 1;
                        oc = (oc ^ u64::from(b.id())).key_mix();
                    }
                }
            }
            oc = (oc ^ pillaged_count).key_mix();
            oc = (oc ^ (c.wonders.len() as u64)).key_mix();
            if !c.wonders.is_empty() {
                for (&w, p) in &c.wonders {
                    oc = (oc ^ (u64::from(w.id()) ^ ((p.0 as u64) << 16) ^ (p.1 as u64))).key_mix();
                }
            }
            for ruin in &c.ruined {
                oc = (oc ^ (1u64 << 63) ^ u64::from(ruin.id())).key_mix();
            }
            // What Great People left here for good: Amenities, luxuries, and
            // the reach of this city's entertainment buildings.
            if !c.keepsakes.is_empty() {
                oc = (oc ^ c.keepsakes.stamp()).key_mix();
            }
            if any_amenity_religion && !c.pressure.is_empty() {
                if let Some(rel) = self.city_religion(c) {
                    mix_str(&mut oc, rel);
                } else {
                    oc = oc.key_mix();
                }
                if minority_amenity {
                    let names = AmenityNames::get();
                    for effect in [names.amenity_two_specialty, names.amenity_one_specialty] {
                        let gained = self.minority_follower_belief_effect(c, effect);
                        oc = (oc ^ gained.to_bits()).key_mix();
                    }
                }
            }
        }
        oc ^= oc >> 29;

        let garrison_sig = if has_garrison_policy {
            let mut gsig = 1u64;
            for &c in cities {
                let garrison = self.garrison_formation(c).is_some();
                gsig = (gsig ^ ((u64::from(c.id) << 1) | u64::from(garrison))).key_mix();
            }
            gsig
        } else {
            0
        };

        Some(LuxuryAllocBoardKey {
            rules_ptr: Arc::as_ptr(&self.rules) as usize,
            pid,
            tiles_state_id: self.map.tiles.state_id(),
            player_sig,
            other_sig,
            war_deals_pol_sig: wdp,
            owner_cities_sig: oc,
            garrison_sig,
        })
    }

    pub(in crate::game) fn luxury_amenity_allocations_uncached(
        &self,
        pid: usize,
    ) -> BTreeMap<u32, i64> {
        let arc = self.luxury_amenity_allocations_uncached_arc(pid);
        Arc::try_unwrap(arc).unwrap_or_else(|shared| (*shared).clone())
    }

    pub(in crate::game) fn luxury_amenity_allocations_shared(
        &self,
        pid: usize,
    ) -> Arc<BTreeMap<u32, i64>> {
        self.luxury_amenity_allocations_uncached_arc(pid)
    }

    fn luxury_amenity_allocations_uncached_arc(&self, pid: usize) -> Arc<BTreeMap<u32, i64>> {
        let cities = self.cities.with_ids_for_owner(pid, |cids| {
            let first = &self.cities[cids.first()?];
            let mut cities = SmallList::<&City, 32>::new(first);
            cities.extend(cids.iter().map(|cid| &self.cities[cid]));
            Some(cities)
        });
        let Some(cities) = cities else {
            return Arc::new(BTreeMap::new());
        };
        let cities: &[&City] = &cities;
        let has_luxury_congress = self
            .active_congress_effects
            .iter()
            .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
        // Every ordinary luxury reaches at least 4 cities; without a World
        // Congress luxury resolution, an empire of 4 or fewer cities always
        // gives every city every luxury.
        if !has_luxury_congress {
            if let Some(count) = self.amenities_for_every_city(pid, cities.len()) {
                return Arc::new(cities.iter().map(|city| (city.id, count)).collect());
            }
        }
        let can_board_cache = !self.query_memo.policy_reads_on.get()
            && self.players[pid].attached_modifiers.is_empty()
            && self.observed_city_palaces.is_empty()
            && self.map.tiles.state_id() != 0;
        let board_key = if can_board_cache {
            let tables = amenity_rule_tables(&self.rules);
            self.luxury_alloc_board_key(pid, cities, tables)
        } else {
            None
        };
        if let Some(key) = board_key {
            let set_idx = luxury_alloc_set_index(&key);
            let cached = LUXURY_ALLOC_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let core_eq = |s: &LuxuryAllocBoardSlot| {
                    s.key.rules_ptr == key.rules_ptr
                        && s.key.pid == key.pid
                        && s.key.player_sig == key.player_sig
                        && s.key.other_sig == key.other_sig
                        && s.key.war_deals_pol_sig == key.war_deals_pol_sig
                        && s.key.owner_cities_sig == key.owner_cities_sig
                        && s.key.garrison_sig == key.garrison_sig
                };
                for w in 0..set.ways.len() {
                    if let Some(s) = set.ways[w].as_ref() {
                        if core_eq(s)
                            && (s.key.tiles_state_id == key.tiles_state_id
                                || s.secondary_tiles_state_id == key.tiles_state_id)
                        {
                            let res = (
                                Arc::clone(&s.alloc),
                                Arc::clone(&s.local_amenities),
                                s.no_national_parks,
                            );
                            let stamp = set.tick();
                            if let Some(slot) = set.ways[w].as_mut() {
                                slot.last_use = stamp;
                            }
                            if w != 0 {
                                set.ways.swap(0, w);
                            }
                            return Some(res);
                        }
                    }
                }
                let mut best_cand: Option<(usize, u32, u64, bool)> = None;
                for (w, slot_opt) in set.ways.iter().enumerate() {
                    let Some(s) = slot_opt.as_ref() else {
                        continue;
                    };
                    if !core_eq(s) {
                        continue;
                    }
                    if best_cand.is_some_and(|(_, lu, _, _)| s.last_use <= lu) {
                        continue;
                    }
                    if self
                        .map
                        .tiles
                        .single_writes_since_state(s.key.tiles_state_id)
                        .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.key.tiles_state_id, false));
                    } else if s.secondary_tiles_state_id != 0
                        && self
                            .map
                            .tiles
                            .single_writes_since_state(s.secondary_tiles_state_id)
                            .is_some_and(|ws| ws.len() <= 256)
                    {
                        best_cand = Some((w, s.last_use, s.secondary_tiles_state_id, true));
                    }
                }
                if let Some((w, _, prev_state_id, is_secondary)) = best_cand {
                    if let Some(writes) = self.map.tiles.single_writes_since_state(prev_state_id) {
                        let tiles_slice = self.map.tiles.values().as_slice();
                        let has_roster = !self.players[pid].governor_roster.is_empty();
                        let max_dist = if self.cities.player_has_any_wonder(pid) {
                            9
                        } else {
                            6
                        };
                        let owners_mask = if self.players.len() <= 64 {
                            let mut m = 1u64 << pid;
                            for op in &self.players {
                                if op.is_city_state()
                                    && (self.suzerain_of(op.id) == Some(pid)
                                        || (has_roster && op.alive))
                                {
                                    m |= 1u64 << op.id;
                                }
                            }
                            Some(m)
                        } else {
                            None
                        };
                        let untouched = writes.iter().all(|&(_, _, pos_opt)| {
                            let Some(pos) = pos_opt else {
                                return false;
                            };
                            let Some(idx) = self.map.tiles.index_of(pos) else {
                                return false;
                            };
                            if let Some(owner) = tiles_slice[idx]
                                .owner_city
                                .and_then(|cid| self.cities.owner_of(cid))
                            {
                                if let Some(mask) = owners_mask {
                                    if (mask & (1u64 << owner)) != 0 {
                                        return false;
                                    }
                                } else {
                                    if owner == pid {
                                        return false;
                                    }
                                    let op = &self.players[owner];
                                    if op.is_city_state()
                                        && (self.suzerain_of(owner) == Some(pid)
                                            || (has_roster && op.alive))
                                    {
                                        return false;
                                    }
                                }
                            }
                            cities
                                .iter()
                                .all(|c| self.wdist_capped(c.pos, pos, max_dist) > max_dist)
                        });
                        if untouched {
                            let stamp = set.tick();
                            let slot = set.ways[w].as_mut().expect("matched luxury slot");
                            if is_secondary {
                                slot.secondary_tiles_state_id = key.tiles_state_id;
                            } else {
                                slot.key.tiles_state_id = key.tiles_state_id;
                            }
                            slot.last_use = stamp;
                            return Some((
                                Arc::clone(&slot.alloc),
                                Arc::clone(&slot.local_amenities),
                                slot.no_national_parks,
                            ));
                        }
                    }
                }
                None
            });
            if let Some((alloc_arc, local_arc, no_national_parks)) = cached {
                if amenity_cache_audit_enabled() {
                    let _audit_memo = self.city_yields_query_memo();
                    let (fresh, _, _) =
                        self.luxury_amenity_allocations_compute(pid, cities, has_luxury_congress);
                    assert_eq!(
                        *alloc_arc, fresh,
                        "CIVVIS_AMENITY_CACHE_AUDIT: stale luxury allocation for seat {pid} on turn {}",
                        self.turn
                    );
                }
                if no_national_parks {
                    if let Some(mut parks) = self.memo.national_parks.entries() {
                        parks.entry(pid).or_default();
                    }
                }
                if !local_arc.is_empty() {
                    let amenities = &self.memo.amenities;
                    amenities.keep_all(local_arc.iter().copied());
                    self.keep_local_amenities_batch(pid, &local_arc);
                }
                return alloc_arc;
            }
        }
        // ★ One memo scope over the whole split (opened only after a board-cache
        // miss so hits avoid QueryMemo setup/teardown).
        let _memo = self.city_yields_query_memo();
        let (alloc, local_amenities, no_national_parks) =
            self.luxury_amenity_allocations_compute(pid, cities, has_luxury_congress);
        let alloc_arc = Arc::new(alloc);
        if let Some(key) = board_key {
            let local_arc = Arc::new(local_amenities);
            let set_idx = luxury_alloc_set_index(&key);
            LUXURY_ALLOC_BOARD_CACHE.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                let mut target_way = None;
                let mut same_chain_way = None;
                let mut lru_way = 0usize;
                let mut lru_use = u32::MAX;
                for (w, s) in set.ways.iter().enumerate() {
                    match s {
                        None => {
                            target_way = Some(w);
                            break;
                        }
                        Some(e) if e.rules_weak.strong_count() == 0 => {
                            target_way = Some(w);
                            break;
                        }
                        Some(e) => {
                            if same_chain_way.is_none()
                                && e.key.pid == key.pid
                                && e.key.rules_ptr == key.rules_ptr
                                && e.key.tiles_state_id != key.tiles_state_id
                                && self
                                    .map
                                    .tiles
                                    .single_writes_since_state(e.key.tiles_state_id)
                                    .is_some()
                            {
                                same_chain_way = Some(w);
                            }
                            if e.last_use < lru_use {
                                lru_use = e.last_use;
                                lru_way = w;
                            }
                        }
                    }
                }
                let victim = target_way.or(same_chain_way).unwrap_or(lru_way);
                let stamp = set.tick();
                set.ways[victim] = Some(LuxuryAllocBoardSlot {
                    key,
                    rules_weak: Arc::downgrade(&self.rules),
                    secondary_tiles_state_id: 0,
                    alloc: Arc::clone(&alloc_arc),
                    local_amenities: local_arc,
                    no_national_parks,
                    last_use: stamp,
                });
            });
        }
        alloc_arc
    }

    fn luxury_amenity_allocations_compute(
        &self,
        pid: usize,
        cities: &[&City],
        has_congress: bool,
    ) -> (BTreeMap<u32, i64>, Vec<(u32, i64)>, bool) {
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
            helpings.push(self.helping(names, luxury, copies, tlatoani.as_ref()));
        }
        let helpings: &[Helping] = &helpings;
        // If every luxury reaches every city (including no luxuries at all),
        // need cannot affect the answer. Avoid valuing the whole empire just
        // to discover that every city receives the same supply.
        if helpings
            .iter()
            .all(|helping| !helping.again && helping.cities >= cities.len())
        {
            return (
                cities
                    .iter()
                    .map(|city| (city.id, helpings.len() as i64))
                    .collect(),
                Vec::new(),
                false,
            );
        }
        let locals = self.local_amenities_of(pid, cities);
        self.keep_local_amenities_batch(pid, &locals);
        let parks = self.memo.national_parks.get(&pid);
        let no_national_parks = parks.is_some_and(|parks| parks.is_empty());
        // The queue starts in the order of the empire's own list of cities.
        let surpluses = locals.iter().zip(cities).map(|(&(cid, local), city)| {
            let surplus = local - Self::city_amenities_required(city);
            (city.roster_place, (cid, surplus))
        });
        let mut queue: Vec<_> = surpluses.collect();
        queue.sort_by_key_shared(|&(place, _)| place);
        (
            split_luxuries(queue.into_iter().map(|(_, city)| city), helpings),
            locals,
            no_national_parks,
        )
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
        let out = crate::logged(|| self.city_amenities_inner(city));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} city_amenities {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&city)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn city_amenities_inner(&self, city: &City) -> i64 {
        let adj = if self.observed_city_amenity_adjustments.is_empty() {
            0
        } else {
            self.observed_city_amenity_adjustments
                .get(&city.id)
                .copied()
                .unwrap_or(0)
        };
        // When no outer memo scope is active and the luxury split is not yet
        // cached, check the fast board-state cache first for stored cities so
        // repeated queries read both luxury and local amenities with zero
        // QueryMemo allocation, zero BTreeMap clone, and zero key rehashing.
        let luxury = if self.memo.lux_alloc.is_open() {
            self.city_luxury_amenities(city)
        } else if let Some(amenities) = self.kept_luxury_for_city(city.owner, city.id) {
            amenities
        } else {
            let is_stored = self
                .cities
                .get(&city.id)
                .is_some_and(|stored| std::ptr::eq(stored, city));
            if is_stored {
                let has_luxury_congress = !self.active_congress_effects.is_empty()
                    && self
                        .active_congress_effects
                        .iter()
                        .any(|e| e.expires > self.turn && e.resolution == "luxury_policy");
                if !has_luxury_congress {
                    let cities = self
                        .cities
                        .with_ids_for_owner(city.owner, |cids| cids.len());
                    if let Some(count) = self.amenities_for_every_city(city.owner, cities) {
                        return self.city_local_amenities(city) + count + adj;
                    }
                }
            }
            let value = self.luxury_amenity_allocations_uncached_arc(city.owner);
            self.keep_luxury_split(city.owner, &value);
            value.get(&city.id).copied().unwrap_or(0)
        };
        self.city_local_amenities(city) + luxury + adj
    }

    pub fn city_amenity_surplus(&self, city: &City) -> i64 {
        let out = crate::logged(|| self.city_amenity_surplus_inner(city));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} city_amenity_surplus {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&city)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn city_amenity_surplus_inner(&self, city: &City) -> i64 {
        self.city_amenities(city)
            - Self::city_amenities_required(city)
            - self.players[city.owner].bankruptcy_amenity_penalty
    }

    /// Exact clone-free [`Game::city_amenity_surplus`] for a hypothetical
    /// freshly founded `pop == 1` city at `site` (`cid = next_id`), returning
    /// `None` on rare edge cases so the caller can fall back to
    /// `speculative_clone`.
    pub(super) fn speculative_new_city_amenity_surplus(&self, pid: usize,
        site: Pos,
        is_capital: bool,
        has_trajan_monument: bool,
        next_id: u32,) -> Option<i64> {
        let out = crate::logged(|| self.speculative_new_city_amenity_surplus_inner(pid, site, is_capital, has_trajan_monument, next_id));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} speculative_new_city_amenity_surplus {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid), crate::Show::show(&site), crate::Show::show(&is_capital), crate::Show::show(&has_trajan_monument), crate::Show::show(&next_id)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub(super) fn speculative_new_city_amenity_surplus_inner(
        &self,
        pid: usize,
        site: Pos,
        is_capital: bool,
        has_trajan_monument: bool,
        next_id: u32,
    ) -> Option<i64> {
        if self
            .active_congress_effects
            .iter()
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

        // Check whether founding here changes `empire_luxury_names(pid)`.
        let mut has_resource_trade: Option<bool> = None;
        let check_trade = |cache: &mut Option<bool>| -> bool {
            *cache.get_or_insert_with(|| {
                !self.active_trade_deals.is_empty()
                    && self.active_trade_deals.iter().any(|deal| {
                        deal.ends > self.turn
                            && (deal.from == pid || deal.to == pid)
                            && (!deal.offer.resources.is_empty()
                                || !deal.request.resources.is_empty())
                    })
            })
        };
        if let Some(res) = site_tile.resource {
            if !site_tile.pillaged {
                let class = (tables.resources.get_interned(res)).map(|row| row.class);
                if class == Some(ResourceClass::Luxury)
                    || (class == Some(ResourceClass::Bonus)
                        && self.grants_city_state_unique_bonus(pid, "Buenos Aires"))
                {
                    if check_trade(&mut has_resource_trade) {
                        return None;
                    }
                    if !self.amenity_kinds(pid).contains(&res) {
                        return None;
                    }
                }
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
            + self.regional_amenity_at(site, &self.regional_slots(pid))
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
            let helping = |&luxury| self.helping(names, luxury, 1, tlatoani.as_ref());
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
                    .map(|(&(cid, local), city)| (cid, local - Self::city_amenities_required(city)))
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

    pub(in crate::game) fn regional_amenity_at(&self, pos: Pos, slots: &[RegionalSlot]) -> f64 {
        let regional = &amenity_rule_tables(&self.rules).regional_buildings;
        let mut groups = SmallList::<(usize, f64), 8>::new((0, 0.0));
        for slot in slots {
            if self.wdist_capped(slot.origin, pos, slot.range) > slot.range {
                continue;
            }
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

    pub(super) fn amenity_yield_mult(&self, city: &City) -> f64 {
        self.happiness_band(city).yield_multiplier()
    }

    /// How many connected copies of every resource a player holds, in one
    /// pass over their cities.
    ///
    /// [`Self::connected_resource_count_unchecked`] walks every tile of every
    /// city the player owns to count one resource. Anything that sweeps the
    /// whole luxury or strategic table was doing that walk twenty-odd times
    /// over for a set of answers one walk produces.
    ///
    /// Keyed by interned name. Readers use point queries or collect the
    /// eligible keys into a sorted set before distributing any resources.
    pub(super) fn connected_resource_census(
        &self,
        pid: usize,
    ) -> crate::fast_map::FastMap<Name, i32> {
        let mut counts = crate::fast_map::FastMap::default();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                for position in &city.owned_tiles {
                    let tile = &self.map.tiles[position];
                    let Some(resource) = tile.resource else {
                        continue;
                    };
                    if self.tile_connects_resource(tile, resource, *position == city.pos) {
                        *counts.entry(resource).or_insert(0) += 1;
                    }
                }
            }
        });
        counts
    }

    fn resource_trade_balance(&self, pid: usize, res: &str) -> i32 {
        if self.active_trade_deals.is_empty() {
            return 0;
        }
        self.active_trade_deals
            .iter()
            .filter(|deal| deal.ends > self.turn)
            .map(|deal| {
                let offered = deal.offer.resources.get(res).copied().unwrap_or(0);
                let requested = deal.request.resources.get(res).copied().unwrap_or(0);
                if deal.from == pid {
                    requested - offered
                } else if deal.to == pid {
                    offered - requested
                } else {
                    0
                }
            })
            .sum()
    }

    /// Copies of a Luxury the host counts for `pid` beyond this board's own.
    fn luxury_adjustment(&self, pid: usize, luxury: Name) -> i32 {
        if self.observed_luxury_adjustments.is_empty() {
            return 0;
        }
        self.observed_luxury_adjustments
            .get(&(pid, luxury))
            .copied()
            .unwrap_or(0)
    }

    /// Take the host's count of `pid`'s Luxuries: every kind not in `copies`
    /// is one it holds none of. Kept as the difference from this board's own
    /// count, so call it once the tiles, city-states and Great People stand.
    pub(crate) fn observe_luxuries(&mut self, pid: usize, copies: &BTreeMap<Name, i32>) {
        Arc::make_mut(&mut self.observed_luxury_adjustments).retain(|(seat, _), _| *seat != pid);
        let kinds: Vec<Name> = self
            .rules
            .resources
            .iter()
            .filter(|(_, spec)| spec.class == "luxury")
            .map(|(name, _)| *name)
            .collect();
        for luxury in kinds {
            let told = copies.get(&luxury).copied().unwrap_or(0);
            let ours = self.resource_access_count(pid, luxury.as_str());
            if told != ours {
                Arc::make_mut(&mut self.observed_luxury_adjustments)
                    .insert((pid, luxury), told - ours);
            }
        }
    }

    /// Luxuries use connected and temporarily traded copies. Gathering Storm
    /// strategic resources instead expose the integer amount in their stockpile.
    /// [`Self::resource_access_count`] for a luxury, with the two answers
    /// that do not depend on which luxury it is passed in.
    /// `spec` is `res`'s own ruleset entry, so its visibility is read off it
    /// rather than looked up by name again.
    fn luxury_access_count(
        &self,
        pid: usize,
        res: Name,
        spec: &crate::rules::ResourceSpec,
        held: &LuxuryHoldings,
    ) -> i32 {
        let visible = self.unlocked(pid, &spec.tech, &spec.civic);
        let count =
            |census: &crate::fast_map::FastMap<Name, i32>| census.get(&res).copied().unwrap_or(0);
        let ordinary = if visible {
            count(&held.own) + held.clients.iter().map(count).sum::<i32>()
        } else {
            0
        } + self.resource_trade_balance(pid, res.as_str());
        let shared = held
            .amani
            .as_ref()
            .filter(|census| visible && count(census) > 0)
            .map(|_| 1)
            .unwrap_or(0);
        (ordinary.max(shared) + self.luxury_adjustment(pid, res)).max(0)
    }

    pub(in crate::game) fn luxury_holdings(&self, pid: usize) -> LuxuryHoldings {
        let clients = self.suzerained_minors(pid);
        let amani_minor = if self.players[pid].governor_roster.is_empty() {
            None
        } else {
            self.amani_city_state_for_effect(pid, "luxury_resources")
                .map(|(_, minor)| minor)
        };
        let mut own = self.connected_resource_census(pid);
        for (luxury, copies) in self.merchant_luxuries(pid) {
            *own.entry(luxury).or_insert(0) += copies;
        }
        LuxuryHoldings {
            own,
            clients: clients
                .iter()
                .map(|minor| self.connected_resource_census(*minor))
                .collect(),
            amani: amani_minor.map(|minor| self.connected_resource_census(minor)),
        }
    }

    pub(in crate::game) fn resource_access_count_with_holdings(
        &self,
        pid: usize,
        res: Name,
        spec: &crate::rules::ResourceSpec,
        held: &LuxuryHoldings,
    ) -> i32 {
        if spec.class == "strategic" {
            self.strategic_stockpile(pid, res).floor().max(0.0) as i32
        } else {
            self.luxury_access_count(pid, res, spec, held)
        }
    }

    pub fn resource_access_count(&self, pid: usize, res: &str) -> i32 {
        let out = crate::logged(|| self.resource_access_count_inner(pid, res));
        if (47..=49).contains(&self.turn) && crate::loud() { eprintln!("LOG t{} resource_access_count {} {}", self.turn, { let v: Vec<String> = vec![crate::Show::show(&pid), crate::Show::show(&res)]; v.join(",") }, crate::Show::show(&out)); }
        out
    }

    pub fn resource_access_count_inner(&self, pid: usize, res: &str) -> i32 {
        match self
            .rules
            .resources
            .get(res)
            .map(|spec| spec.class.as_str())
        {
            Some("strategic") => self
                .strategic_stockpile(pid, Name::new(res))
                .floor()
                .max(0.0) as i32,
            _ => {
                let merchants: i32 = self
                    .merchant_luxuries(pid)
                    .into_iter()
                    .filter(|(luxury, _)| luxury.as_str() == res)
                    .map(|(_, copies)| copies)
                    .sum();
                let ordinary = self.controlled_resource_count(pid, res)
                    + merchants
                    + self.resource_trade_balance(pid, res);
                let amani = self
                    .amani_city_state_for_effect(pid, "luxury_resources")
                    .filter(|(_, minor)| {
                        self.resource_visible_to(pid, res)
                            && self.connected_resource_count_unchecked(*minor, res) > 0
                    })
                    .map(|_| 1)
                    .unwrap_or(0);
                (ordinary.max(amani) + self.luxury_adjustment(pid, Name::new(res))).max(0)
            }
        }
    }

    // -------------------------------------------------------- unit helpers
}
