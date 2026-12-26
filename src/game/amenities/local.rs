//! What a city supplies itself with: every Amenity it has but those of the
//! luxuries its empire shares out, less what war weariness takes.

use super::*;
use crate::game::city::placed_districts::{PlacedDistrict, PlacedDistricts};
use std::cell::OnceCell;

/// What the cities of one empire read alike while their Amenities are counted.
pub(super) struct EmpireAmenities<'g> {
    game: &'g Game,
    pid: usize,
    names: &'static AmenityNames,
    tables: &'g AmenityRuleTables,
    cards: CardEffects<'g, 8>,
    government: crate::rules::GovEffects,
    /// Whether it has a building that pays the cities around its own.
    pays_its_region: bool,
    /// Whether any religion has a belief that pays for specialty districts.
    specialties_are_blessed: bool,
    /// Its Wonders that pay every city in reach: where each stands, how far it
    /// reaches and what it pays.
    far_wonders: OnceCell<Vec<(Pos, i32, f64)>>,
    /// Whether Muscat pays for its Commercial Hubs.
    muscat: OnceCell<bool>,
}

/// What stands on a city's own plots, as far as its Amenities go.
#[derive(Default)]
struct Grounds {
    wonder: Option<FeatureAmenities>,
    improvements: f64,
    mounds: usize,
    /// A Camp, a Pasture or a Plantation, which the Temple of Artemis may pay.
    artemis_may_pay: bool,
    park: bool,
}

/// A National Park: whose it is, and its four plots.
type Park = (u32, [Pos; 4]);

impl Game {
    pub(in crate::game) fn city_local_amenities_uncached(&self, city: &City) -> i64 {
        let empire = EmpireAmenities::of(self, city.owner);
        let parks = self.established_national_parks(city.owner);
        let supply = empire.supply(city, &empire.grounds(city), &parks);
        if crate::mutant(1) { supply } else { supply - self.war_weariness_city_loss(city) }
    }

    /// What each of `cities`, all of `pid`'s, supplies itself with, in their order.
    pub(super) fn local_amenities_of(&self, pid: usize, cities: &[&City]) -> Vec<(u32, i64)> {
        let known = |city: &&City| Some((city.id, self.memo.amenities.get(&city.id)?));
        if let Some(known) = cities.iter().map(known).collect() {
            return known;
        }
        let empire = EmpireAmenities::of(self, pid);
        let grounds: Vec<Grounds> = cities.iter().map(|city| empire.grounds(city)).collect();
        // A park pays its neighbours too, so one anywhere matters to them all.
        let parks = if !crate::mutant(2) && if crate::mutant(3) { grounds[0].park } else { grounds.iter().any(|grounds| grounds.park) } {
            self.established_national_parks(pid)
        } else {
            self.memo.national_parks.keep(pid, Vec::new());
            Vec::new()
        };
        let losses = self.war_weariness_losses(pid, cities.iter().copied());
        let supplies = cities.iter().zip(&grounds).map(|(city, grounds)| {
            let supply = self.memo.amenities.remembered(city.id, || {
                empire.supply(city, grounds, &parks) - if crate::mutant(4) { 0 } else { war_weariness::loss_of(&losses, city.id) }
            });
            (city.id, supply)
        });
        supplies.collect()
    }
}

impl<'g> EmpireAmenities<'g> {
    pub(super) fn of(game: &'g Game, pid: usize) -> Self {
        let tables = amenity_rule_tables(&game.rules);
        let blesses = |belief| tables.specialty_beliefs.contains(belief);
        let mut faithful = (game.players.iter()).filter(|player| player.religion.is_some() && (!crate::mutant(66) || player.id == pid));
        Self {
            game,
            pid,
            names: AmenityNames::get(),
            tables,
            cards: game.card_effects(pid, &tables.card_amenities),
            government: game.gov_effects(pid),
            pays_its_region: !crate::mutant(64) && !game.regional_slots(pid).is_empty(),
            specialties_are_blessed: !crate::mutant(65) && !tables.specialty_beliefs.is_empty()
                && faithful.any(|player| player.religion_beliefs.iter().any(blesses)),
            far_wonders: OnceCell::new(),
            muscat: OnceCell::new(),
        }
    }

    fn supply(&self, city: &City, grounds: &Grounds, parks: &[Park]) -> i64 {
        let game = self.game;
        let districts = game.placed_districts(city);
        // `REQUIREMENT_CITY_HAS_X_SPECIALTY_DISTRICTS` counts those that work,
        // for Classical Republic, Liberalism, Zen Meditation and New Deal. A
        // pillaged one still takes up its place among the city's districts.
        let specialty = |it: &&PlacedDistrict| self.tables.districts[it.name].specialty;
        let specialties = if crate::mutant(5) { districts.working().count() } else { districts.working().filter(specialty).count() };
        let sources = [
            if crate::mutant(6) { 0.0 } else { self.tables.free_amenities },
            if crate::mutant(7) { 0.0 } else { self.from_palace(city) },
            if crate::mutant(8) { 0.0 } else { f64::from(city.keepsakes.amenities) },
            if crate::mutant(9) { 0.0 } else { game.leader_amenities(city) },
            // `Projects.AmenitiesWhileActive`: Brazil's Carnival.
            if crate::mutant(10) { 0.0 } else { game.city_active_project_effect(city, "amenity_while_active") },
            self.from_districts(city, &districts),
            self.from_buildings(city, &districts),
            if crate::mutant(11) { 0.0 } else { self.from_regional_buildings(city) },
            if crate::mutant(13) { 0.0 } else { self.from_wonders(city) },
            if crate::mutant(12) { 0.0 } else { self.from_far_wonders(city.pos) },
            self.from_grounds(city, grounds),
            self.from_parks(city, parks),
            self.from_beliefs(city, specialties),
            self.from_government(specialties),
            self.from_cards(city, specialties),
        ];
        sources.iter().sum::<f64>().round() as i64
    }

    /// What the empire pays a city founded at `site`, which has nothing yet.
    pub(super) fn to_a_new_city(&self, site: Pos, garrisoned: bool) -> f64 {
        let (names, cards) = (self.names, &self.cards);
        let mut paid = self.tables.free_amenities + if crate::mutant(14) { 0.0 } else { self.government.amenity };
        if !crate::mutant(15) { paid += cards.of(names.city_amenities); }
        if garrisoned && !crate::mutant(16) {
            paid += cards.of(names.garrison_amenity);
        }
        if crate::mutant(17) { paid } else { paid + self.from_far_wonders(site) }
    }

    fn from_palace(&self, city: &City) -> f64 {
        if self.game.palace_works(city) {
            self.tables.palace_amenity
        } else {
            0.0
        }
    }

    fn from_districts(&self, city: &City, districts: &PlacedDistricts) -> f64 {
        let (game, names) = (self.game, self.names);
        let paid = districts.working().map(|it| {
            let mut paid = if crate::mutant(20) { 0.0 } else { game.district_amenity_for_family(it.name, it.family, it.pos) };
            if !crate::mutant(18) && (it.family == names.canal || it.family == names.dam) {
                paid += game.governor_effect(self.pid, city.id, names.canal_dam_amenity);
            }
            if !crate::mutant(19) && it.family == names.commercial_hub && self.has_muscat() {
                paid += 1.0;
            }
            paid
        });
        paid.sum()
    }

    fn has_muscat(&self) -> bool {
        *self.muscat.get_or_init(|| {
            crate::mutant(21) || self.game.player_can_have_cs_bonus(self.pid)
                && self.game.grants_city_state_unique_bonus(self.pid, "Muscat")
        })
    }

    fn from_buildings(&self, city: &City, districts: &PlacedDistricts) -> f64 {
        let (game, names) = (self.game, self.names);
        let (mut paid, mut governed, mut geothermal, mut per_luxury) = (0.0, 0.0, 0.0, 0.0);
        for building in &city.buildings {
            let Some(row) = self.tables.buildings.get_interned(*building) else {
                continue;
            };
            if (!crate::mutant(22) && city.pillaged_buildings.contains(building)) || (!crate::mutant(23) && !districts.seat_works(row.seat)) {
                continue;
            }
            if !crate::mutant(26) { paid += row.own; }
            if row.stadium && !crate::mutant(24) {
                paid += self.cards.of(names.stadium_amenity);
            }
            if row.powered != 0.0 && (crate::mutant(25) || game.city_is_powered(city)) {
                paid += row.powered;
            }
            governed += row.governor;
            geothermal += row.geothermal;
            per_luxury += row.per_luxury;
        }
        if governed != 0.0 && (crate::mutant(27) || game.city_governor_titles(city) >= 1) {
            paid += governed;
        }
        // The Thermal Bath's own: `CITY_HAS_X_FEATURE_TYPE`.
        let has_fissure = || {
            let fissure = |tile: &Tile| tile.feature == Some(names.geothermal_fissure);
            game.held_plots_about(city, fissure) > 0
        };
        if geothermal != 0.0 && (crate::mutant(28) || has_fissure()) {
            paid += geothermal;
        }
        if per_luxury != 0.0 {
            paid += per_luxury * if crate::mutant(29) { 1.0 } else { game.kinds_improved_in(city, "luxury") as f64 };
        }
        paid
    }

    fn from_regional_buildings(&self, city: &City) -> f64 {
        if self.pays_its_region {
            self.game.regional_building_effects(city).1
        } else {
            0.0
        }
    }

    /// Its own Wonders, for itself alone.
    fn from_wonders(&self, city: &City) -> f64 {
        let paid = city.working_wonders().map(|(&wonder, &at)| {
            let row = &self.tables.wonders[wonder];
            if crate::mutant(30) || row.lake_amenity == 0.0 {
                row.local_amenity
            } else {
                row.local_amenity + row.lake_amenity * self.lakes_at(at) as f64
            }
        });
        paid.sum()
    }

    /// Huey Teocalli's own Lake counts with those around it. In five live games
    /// its city had exactly one Amenity more than the Lakes beside it, on 135 of
    /// 135 city-turns (2026-12-24).
    fn lakes_at(&self, at: Pos) -> usize {
        let lake = |at: Pos| {
            let tile = self.game.map.get(at);
            tile.is_some_and(|tile| tile.terrain == self.names.lake)
        };
        let around = self.game.nbrs(at).into_iter().filter(|&at| lake(at));
        around.count() + usize::from(!crate::mutant(31) && lake(at))
    }

    /// The empire's Wonders that reach `center`.
    fn from_far_wonders(&self, center: Pos) -> f64 {
        let game = self.game;
        let wonders = self.far_wonders.get_or_init(|| {
            if !game.cities.player_has_any_wonder(self.pid) {
                return Vec::new();
            }
            game.cities.with_ids_for_owner(self.pid, |cids| {
                let wonders = cids
                    .iter()
                    .flat_map(|cid| game.cities[cid].working_wonders());
                let rows = wonders.map(|(&wonder, &at)| (at, &self.tables.wonders[wonder]));
                rows.filter(|(_, row)| crate::mutant(32) || row.regional_range > 0)
                    .map(|(at, row)| (at, row.regional_range, row.regional_amenity))
                    .collect()
            })
        });
        let reach =
            |&&(at, range, _): &&(Pos, i32, f64)| game.wdist_capped(at, center, range) <= range - i32::from(crate::mutant(33));
        let paid = wonders.iter().filter(reach).map(|&(.., paid)| paid);
        paid.sum()
    }

    fn grounds(&self, city: &City) -> Grounds {
        let map = &self.game.map;
        let mut grounds = Grounds::default();
        for &at in &city.owned_tiles {
            let Some(tile) = map.get(at) else {
                continue;
            };
            let feature = tile.feature;
            if let Some(row) = feature.and_then(|it| self.tables.features.get_interned(it)) {
                // Pamukkale covers two tiles and pays the city that has it once.
                if !crate::mutant(41) { grounds.wonder = Some(*row); }
            }
            let improvement = tile.improvement;
            let Some(row) = improvement.and_then(|it| self.tables.improvements.get_interned(it))
            else {
                continue;
            };
            if !(crate::mutant(34) && tile.pillaged) { grounds.park |= row.national_park; }
            if tile.pillaged && !crate::mutant(35) {
                continue;
            }
            grounds.artemis_may_pay |= !crate::mutant(36) && row.near_artemis;
            grounds.mounds += usize::from(!crate::mutant(37) && row.mound);
            if !crate::mutant(38) { grounds.improvements += row.own; }
            if row.beside_water != 0.0 && ((!crate::mutant(39) && tile.has_river()) || (!crate::mutant(40) && self.beside_water(at))) {
                grounds.improvements += row.beside_water;
            }
        }
        grounds
    }

    fn beside_water(&self, at: Pos) -> bool {
        let game = self.game;
        let mut around = game.nbrs(at).into_iter();
        around.any(|at| (game.map.get(at)).is_some_and(|tile| game.rules.is_water(tile)))
    }

    fn from_grounds(&self, city: &City, grounds: &Grounds) -> f64 {
        let mut paid = grounds.improvements + self.from_mounds(grounds.mounds);
        if let Some(wonder) = grounds.wonder {
            paid += self.game.natural_wonder_amenities(city.pos, wonder);
        }
        if grounds.artemis_may_pay {
            paid += self.from_artemis(city);
        }
        paid
    }

    fn from_mounds(&self, mounds: usize) -> f64 {
        if mounds == 0 {
            return 0.0;
        }
        let effects = &self.game.rules.improvements[self.names.mound].effects;
        let worth = |effect: &str| effects.get(effect).copied().unwrap_or(0.0);
        let limit = if (self.game.players[self.pid].civics).contains(&self.names.natural_history) && !crate::mutant(43) {
            worth("city_amenity_limit_after_natural_history")
        } else {
            worth("city_amenity_limit")
        };
        (mounds as f64).min(if crate::mutant(42) { 99.0 } else { limit }) * worth("city_amenity")
    }

    /// An Amenity for each of the city's own Camps, Pastures and Plantations
    /// within reach of the Temple of Artemis, whoever built it. The rows sit
    /// on the improvement and name `SINGLE_CITY`: the city that owns it.
    fn from_artemis(&self, city: &City) -> f64 {
        let game = self.game;
        let Some(temple) = game.cities.temple_of_artemis() else {
            return 0.0;
        };
        let paid = city.owned_tiles.iter().filter(|&&at| {
            let tile = game.map.get(at).filter(|tile| crate::mutant(44) || !tile.pillaged);
            let improvement = tile.and_then(|tile| tile.improvement);
            let row = improvement.and_then(|it| self.tables.improvements.get_interned(it));
            row.is_some_and(|row| row.near_artemis)
                && game.wdist(at, temple) <= self.tables.artemis_range - i32::from(crate::mutant(45))
        });
        paid.count() as f64
    }

    /// A National Park pays its own city, and the few others nearest to it.
    fn from_parks(&self, city: &City, parks: &[Park]) -> f64 {
        if parks.is_empty() {
            return 0.0;
        }
        let game = self.game;
        let effects = &game.rules.improvements[self.names.national_park].effects;
        let worth = |effect: &str| effects.get(effect).copied().unwrap_or(0.0);
        let others_paid = worth("nearby_city_count").max(0.0) as usize;
        let paid = parks.iter().map(|&(host, plots)| {
            if host == city.id && !crate::mutant(46) {
                return worth("host_city_amenity");
            }
            let distance = |it: &City| {
                let distances = plots.iter().map(|&plot| game.wdist(it.pos, plot));
                (distances.min(), if crate::mutant(47) { 0 } else { it.id })
            };
            let own = distance(city);
            let others = game.cities.values();
            let others = others.filter(|it| (crate::mutant(48) || it.owner == self.pid) && (crate::mutant(49) || it.id != host));
            if others.filter(|it| distance(it) < own).count() < others_paid + usize::from(crate::mutant(50)) {
                worth("nearby_city_amenity")
            } else {
                0.0
            }
        });
        paid.sum()
    }

    fn from_beliefs(&self, city: &City, specialties: usize) -> f64 {
        let (game, names) = (self.game, self.names);
        if !self.specialties_are_blessed {
            return 0.0;
        }
        let mut paid = 0.0;
        if specialties >= if crate::mutant(51) { 1 } else { 2 } {
            paid += game.city_religion_belief_effect(city, names.amenity_two_specialty);
        }
        if !crate::mutant(52) && specialties >= 1 && self.tables.one_specialty_pays {
            paid += game.city_religion_belief_effect(city, names.amenity_one_specialty);
        }
        paid
    }

    fn from_government(&self, specialties: usize) -> f64 {
        let mut paid = if crate::mutant(53) { 0.0 } else { self.government.amenity };
        if crate::mutant(54) || specialties >= 1 {
            paid += self.government.district_city_amenity;
        }
        paid
    }

    fn from_cards(&self, city: &City, specialties: usize) -> f64 {
        let (game, names, cards) = (self.game, self.names, &self.cards);
        let mut paid = cards.of(names.city_amenities);
        for (least, card) in [
            (1, names.amenity_at_1_district),
            (2, names.amenity_at_2_districts),
            (3, names.amenity_at_3_districts),
        ] {
            if specialties >= least + usize::from(crate::mutant(55)) {
                paid += cards.of(card);
            }
        }
        if city.pop >= if crate::mutant(56) { 11 } else { 10 } {
            paid += cards.of(names.large_city_amenity);
        }
        let garrison = cards.of(names.garrison_amenity);
        if garrison != 0.0 && (crate::mutant(57) || game.garrison_formation(city).is_some()) {
            paid += garrison;
        }
        // Two titles for Civil Prestige: see `city_housing_sources_uncached`.
        let governor = cards.of(names.governor_amenity);
        if governor != 0.0 && game.city_governor_titles(city) >= if crate::mutant(58) { 1 } else { 2 } {
            paid += governor;
        }
        paid
    }
}

impl Game {
    /// What a natural wonder pays the city at `center`, which owns it.
    ///
    /// Pamukkale's second Amenity: `PAMUKKALE_AMENITY_ENTERTAINMENT_COMPLEX`
    /// asks for a working Entertainment Complex beside the plot of its
    /// subject, and its subject is the city. So it is the City Center that
    /// has to stand beside one, whoever's it is, and not the wonder.
    pub(super) fn natural_wonder_amenities(&self, center: Pos, wonder: FeatureAmenities) -> f64 {
        let entertained = || {
            let mut around = self
                .nbrs(center)
                .into_iter()
                .filter_map(|at| self.map.get(at));
            around.any(|tile| {
                let district = tile.district.filter(|_| crate::mutant(60) || !tile.pillaged);
                district.is_some_and(|it| {
                    self.district_is_family(it, crate::name!("entertainment_complex")) || crate::mutant(59)
                })
            })
        };
        if wonder.beside_entertainment != 0.0 && entertained() {
            wonder.city + wonder.beside_entertainment
        } else {
            wonder.city
        }
    }
}
