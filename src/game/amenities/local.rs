//! What a city supplies itself with: every Amenity it has but those of the
//! luxuries its empire shares out, less what war weariness takes.

use super::*;
use crate::game::city::placed_districts::Seat;
use crate::game::notes::PaidBy;
use std::borrow::Cow;
use std::cell::OnceCell;

/// What the cities of one empire read alike while their Amenities are counted.
pub(super) struct EmpireAmenities<'g> {
    game: &'g Game,
    pid: usize,
    names: &'static AmenityNames,
    tables: &'g AmenityRuleTables,
    cards: CardEffects<'g, 8>,
    government: Cow<'g, crate::rules::GovEffects>,
    /// Only empires with a source of regional Amenities need a distance check.
    region: Option<Arc<RegionalSlots>>,
    /// Whether any religion has a belief that pays for specialty districts.
    specialties_are_blessed: bool,
    /// Its Wonders that pay every city in reach: where each stands, how far it
    /// reaches and what it pays.
    far_wonders: OnceCell<Vec<(Pos, i32, f64)>>,
    /// Whether Muscat pays for its Commercial Hubs.
    muscat: OnceCell<bool>,
}

/// What stands on a city's own plots, as far as its Amenities go.
#[derive(Debug, Default, PartialEq)]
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
    #[cfg(test)]
    pub(in crate::game) fn regional_amenity_for_a_city_at(&self, pid: usize, at: Pos) -> f64 {
        EmpireAmenities::of(self, pid).regional_amenities_at(at)
    }

    pub(in crate::game) fn city_local_amenities_uncached(&self, city: &City) -> i64 {
        let empire = EmpireAmenities::of(self, city.owner);
        let parks = self.established_national_parks(city.owner);
        let supply = empire.supply(city, &empire.all_grounds(city), &parks);
        supply - self.war_weariness_city_loss(city)
    }

    /// Where `city`'s Amenities come from and what takes from them, in the
    /// terms of [`Game::city_amenity_surplus`], which their sum is.
    pub(in crate::game) fn city_amenity_sources(&self, city: &City) -> Vec<(PaidBy, f64)> {
        let empire = EmpireAmenities::of(self, city.owner);
        let parks = self.established_national_parks(city.owner);
        let supply = empire.supply_by_source(city, &empire.all_grounds(city), &parks);
        let mut lines = supply.to_vec();
        let host = self.observed_city_amenity_adjustments.get(&city.id);
        lines.extend([
            (PaidBy::Luxuries, self.city_luxury_amenities(city) as f64),
            (
                PaidBy::WarWeariness,
                -(self.war_weariness_city_loss(city) as f64),
            ),
            (PaidBy::Host, host.copied().unwrap_or(0) as f64),
            (
                PaidBy::Bankruptcy,
                -(self.players[city.owner].bankruptcy_amenity_penalty as f64),
            ),
            (
                PaidBy::Population,
                -(Self::city_amenities_required(city) as f64),
            ),
        ]);
        // The city's own supply is rounded once, over all of it.
        let told: f64 = lines.iter().map(|(_, paid)| paid).sum();
        let left = self.city_amenity_surplus(city) as f64 - told;
        lines.push((PaidBy::Other, left));
        lines.retain(|(_, paid)| paid.abs() > 1e-7);
        lines
    }

    /// What each of `cities`, all of `pid`'s, supplies itself with, in their order.
    pub(super) fn local_amenities_of(&self, pid: usize, cities: &[&City]) -> Vec<(u32, i64)> {
        let known = |city: &&City| Some((city.id, self.memo.amenities.get(&city.id)?));
        if let Some(known) = cities.iter().map(known).collect() {
            return known;
        }
        let empire = EmpireAmenities::of(self, pid);
        let plots = self.plots_that_may_pay(pid);
        let tiles = self.map.tiles.values().as_slice();
        let grounds = cities.iter().map(|city| {
            let plots = plots.iter().filter(|(owner, _)| *owner == city.id);
            let grounds = empire.grounds(city, plots.map(|&(_, at)| &tiles[at]));
            debug_assert_eq!(grounds, empire.all_grounds(city), "city {}", city.id);
            grounds
        });
        let grounds: Vec<Grounds> = grounds.collect();
        // A park pays its neighbours too, so one anywhere matters to them all.
        let parks = if grounds.iter().any(|grounds| grounds.park) {
            self.established_national_parks(pid)
        } else {
            self.memo.national_parks.keep(pid, Vec::new());
            Vec::new()
        };
        let losses = self.war_weariness_losses(pid, cities.iter().copied());
        let supplies = cities.iter().zip(&grounds).map(|(city, grounds)| {
            let supply = self.memo.amenities.remembered(city.id, || {
                empire.supply(city, grounds, &parks) - war_weariness::loss_of(&losses, city.id)
            });
            (city.id, supply)
        });
        supplies.collect()
    }
}

impl<'g> EmpireAmenities<'g> {
    pub(super) fn of(game: &'g Game, pid: usize) -> Self {
        let tables = amenity_rule_tables(&game.rules);
        let slots = game.regional_slots(pid);
        // A Factory alone pays Production. Count both power states and
        // any Great Person bonus before ruling out regional Amenities.
        let pays = slots.iter().any(|slot| {
            let row = &tables.regional_buildings[slot.building];
            slot.amenity + row.amenity > 0.0
                || (row.uses_power && slot.amenity + row.powered_amenity > 0.0)
        });
        let blesses = |belief| tables.specialty_beliefs.contains(belief);
        let mut faithful = (game.players.iter()).filter(|player| player.religion.is_some());
        Self {
            game,
            pid,
            names: AmenityNames::get(),
            tables,
            cards: game.card_effects(pid, &tables.card_amenities),
            government: game.gov_effects(pid),
            region: pays.then_some(slots),
            specialties_are_blessed: !tables.specialty_beliefs.is_empty()
                && faithful.any(|player| player.religion_beliefs.iter().any(blesses)),
            far_wonders: OnceCell::new(),
            muscat: OnceCell::new(),
        }
    }

    fn supply(&self, city: &City, grounds: &Grounds, parks: &[Park]) -> i64 {
        let sources = self.supply_by_source(city, grounds, parks);
        sources.iter().map(|(_, paid)| paid).sum::<f64>().round() as i64
    }

    /// What each source pays `city`, but the Luxuries.
    fn supply_by_source(
        &self,
        city: &City,
        grounds: &Grounds,
        parks: &[Park],
    ) -> [(PaidBy, f64); 18] {
        let game = self.game;
        let (districts, specialties) = self.paid_by_districts(city);
        [
            (PaidBy::Base, self.tables.free_amenities),
            (PaidBy::Palace, self.paid_by_palace(city)),
            (PaidBy::GreatPeople, f64::from(city.keepsakes.amenities)),
            (PaidBy::Base, game.start_amenities(city) as f64),
            (PaidBy::Civilization, game.leader_amenities(city)),
            // `Projects.AmenitiesWhileActive`: Brazil's Carnival.
            (
                PaidBy::Project,
                game.city_active_project_effect(city, "amenity_while_active"),
            ),
            (PaidBy::Districts, districts),
            (PaidBy::Buildings, self.paid_by_buildings(city)),
            (PaidBy::FarBuildings, self.paid_by_regional_buildings(city)),
            (PaidBy::Wonders, self.paid_by_wonders(city)),
            (PaidBy::FarWonders, self.paid_by_far_wonders(city.pos)),
            (PaidBy::Improvements, self.paid_by_grounds(city, grounds)),
            (PaidBy::NationalParks, self.paid_by_parks(city, parks)),
            (PaidBy::Beliefs, self.paid_by_beliefs(city, specialties)),
            (PaidBy::Government, self.paid_by_government(specialties)),
            (PaidBy::Policies, self.paid_by_cards(city, specialties)),
            // Amani's Promoter, in Rise and Fall.
            (
                PaidBy::Governors,
                game.governor_effect(self.pid, city.id, self.names.city_amenities),
            ),
            (
                PaidBy::Civilization,
                game.housing_boom(city, crate::name!("district_amenity")),
            ),
        ]
    }

    /// What the empire pays a city founded at `site`, which has nothing yet.
    pub(super) fn to_a_new_city(&self, site: Pos, garrisoned: bool) -> f64 {
        let (names, cards) = (self.names, &self.cards);
        let mut paid = self.tables.free_amenities + self.government.amenity;
        paid += cards.of(names.city_amenities);
        if garrisoned {
            paid += cards.of(names.garrison_amenity);
        }
        paid + self.paid_by_far_wonders(site)
    }

    fn paid_by_palace(&self, city: &City) -> f64 {
        if self.game.palace_works(city) {
            self.tables.palace_amenity
        } else {
            0.0
        }
    }

    /// Count working specialty districts for governments, policies and
    /// beliefs on the same pass that pays each active district.
    fn paid_by_districts(&self, city: &City) -> (f64, usize) {
        let (game, names) = (self.game, self.names);
        let mut specialties = 0;
        let paid = city.districts.iter().filter_map(|(&name, &pos)| {
            if !game.district_is_active(city, name, pos) {
                return None;
            }
            specialties += usize::from(game.rules.districts[name].specialty);
            let family = game.rules.district_family_of(name);
            let mut paid = game.district_amenity(name, pos);
            if family == names.canal || family == names.dam {
                paid += game.governor_effect(self.pid, city.id, names.canal_dam_amenity);
            }
            if game.base_ruleset.uses_bbg()
                && family == crate::name!("aqueduct")
                && game.player_can_have_cs_bonus(self.pid)
                && game.grants_city_state_unique_bonus(self.pid, "Mexico City")
            {
                paid += 1.0;
            }
            if family == names.commercial_hub && self.has_muscat() {
                paid += 1.0;
            }
            Some(paid)
        });
        (paid.sum(), specialties)
    }

    fn has_muscat(&self) -> bool {
        *self.muscat.get_or_init(|| {
            self.game.player_can_have_cs_bonus(self.pid)
                && self.game.grants_city_state_unique_bonus(self.pid, "Muscat")
        })
    }

    fn paid_by_buildings(&self, city: &City) -> f64 {
        let (game, names) = (self.game, self.names);
        let (mut paid, mut geothermal) = (0.0, 0.0);
        for building in &city.buildings {
            let Some(row) = self.tables.buildings.get_interned(*building) else {
                continue;
            };
            // Its own mark alone stops it, whatever its district looks like.
            if city.pillaged_buildings.contains(building)
                || matches!(row.seat, Seat::District(family)
                    if !game.city_has_district_family(city, family))
            {
                continue;
            }
            paid += row.own;
            if row.stadium {
                paid += self.cards.of(names.stadium_amenity);
            }
            if row.powered != 0.0 && game.city_is_powered(city) {
                paid += row.powered;
            }
            geothermal += row.geothermal;
        }
        paid += game.paid_to_a_governed_city(city, names.governor_city_amenity);
        // The Thermal Bath's own: `CITY_HAS_X_FEATURE_TYPE`.
        let has_fissure = || {
            let fissure = |tile: &Tile| tile.feature == Some(names.geothermal_fissure);
            game.held_plots_about(city, fissure) > 0
        };
        if geothermal != 0.0 && has_fissure() {
            paid += geothermal;
        }
        paid + game.amenities_of_a_bazaar(city) as f64
    }

    fn paid_by_regional_buildings(&self, city: &City) -> f64 {
        let Some(slots) = &self.region else {
            return 0.0;
        };
        if let Some((_, paid)) = self.game.memo.regional.get(&city.id) {
            return paid;
        }
        let near = slots.reaching(self.game, city);
        self.game.regional_amenity_of(near)
    }

    /// What they would pay a city founded at `pos`.
    pub(super) fn regional_amenities_at(&self, pos: Pos) -> f64 {
        self.region.as_ref().map_or(0.0, |slots| {
            let near = slots.iter().filter(|slot| slot.reaches(self.game, pos));
            self.game.regional_amenity_of(near)
        })
    }

    /// Its own Wonders, for itself alone.
    fn paid_by_wonders(&self, city: &City) -> f64 {
        let paid = city.working_wonders().map(|(&wonder, &at)| {
            let row = &self.tables.wonders[wonder];
            if row.lake_amenity == 0.0 {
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
        around.count() + usize::from(lake(at))
    }

    /// The empire's Wonders that reach `center`.
    fn paid_by_far_wonders(&self, center: Pos) -> f64 {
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
                rows.filter(|(_, row)| row.regional_range > 0)
                    .map(|(at, row)| (at, row.regional_range, row.regional_amenity))
                    .collect()
            })
        });
        let reach =
            |&&(at, range, _): &&(Pos, i32, f64)| game.wdist_capped(at, center, range) <= range;
        let paid = wonders.iter().filter(reach).map(|&(.., paid)| paid);
        paid.sum()
    }

    fn all_grounds(&self, city: &City) -> Grounds {
        let plots = city.owned_tiles.iter();
        self.grounds(city, plots.filter_map(|&at| self.game.map.get(at)))
    }

    /// `plots` are the city's, at least those of [`AmenityRuleTables::may_pay`].
    fn grounds<'t>(&self, city: &City, plots: impl Iterator<Item = &'t Tile>) -> Grounds {
        let map = &self.game.map;
        let mut grounds = Grounds::default();
        for tile in plots {
            let (at, feature) = (tile.pos, tile.feature);
            if let Some(row) = feature.and_then(|it| self.tables.features.get_interned(it)) {
                // Pamukkale covers two tiles and pays the city that has it once.
                grounds.wonder = Some(*row);
            }
            let improvement = tile.improvement;
            let Some(row) = improvement.and_then(|it| self.tables.improvements.get_interned(it))
            else {
                continue;
            };
            grounds.park |= row.national_park;
            if tile.pillaged {
                continue;
            }
            grounds.artemis_may_pay |= row.near_artemis;
            if row.to_owners_city && self.game.pays_its_builder_abroad(tile) {
                continue;
            }
            grounds.mounds += usize::from(row.mound);
            grounds.improvements += row.own;
            if row.after_guilds != 0.0
                && self.game.players[self.pid]
                    .civics
                    .contains(&crate::name!("guilds"))
            {
                grounds.improvements += row.after_guilds;
            }
            // The BBG Golf Course condition asks whether any Entertainment
            // Complex is adjacent. Its Culture, in contrast, counts each one.
            if row.beside_entertainment != 0.0
                && self.game.nbrs(at).into_iter().any(|pos| {
                    map.tiles[&pos].working_district().is_some_and(|district| {
                        self.game
                            .district_is_family(district, crate::name!("entertainment_complex"))
                    })
                })
            {
                grounds.improvements += row.beside_entertainment;
            }
            if row.beside_water != 0.0 && (tile.has_river() || self.beside_water(at)) {
                grounds.improvements += row.beside_water;
            }
        }
        let abroad = !self.game.players[self.pid].improved_abroad.is_empty();
        if abroad && self.game.city_has_palace(city) {
            let (mounds, resorts) = self.game.amenity_works_abroad(self.pid);
            grounds.mounds += mounds;
            grounds.improvements += resorts as f64 * self.tables.ski_resort_amenity;
        }
        grounds
    }

    fn beside_water(&self, at: Pos) -> bool {
        let game = self.game;
        let mut around = game.nbrs(at).into_iter();
        around.any(|at| (game.map.get(at)).is_some_and(|tile| game.rules.is_water(tile)))
    }

    fn paid_by_grounds(&self, city: &City, grounds: &Grounds) -> f64 {
        let mut paid = grounds.improvements + self.paid_by_mounds(grounds.mounds);
        if let Some(wonder) = grounds.wonder {
            paid += self.game.natural_wonder_amenities(city.pos, wonder);
        }
        if grounds.artemis_may_pay {
            paid += self.paid_by_artemis(city);
        }
        paid
    }

    fn paid_by_mounds(&self, mounds: usize) -> f64 {
        if mounds == 0 {
            return 0.0;
        }
        let effects = &self.game.rules.improvements[self.names.mound].effects;
        let worth = |effect: &str| effects.get(effect).copied().unwrap_or(0.0);
        let limit = if (self.game.players[self.pid].civics).contains(&self.names.natural_history) {
            worth("city_amenity_limit_after_natural_history")
        } else {
            worth("city_amenity_limit")
        };
        (mounds as f64).min(limit) * worth("city_amenity")
    }

    /// An Amenity for each of the city's own Camps, Pastures and Plantations
    /// within reach of the Temple of Artemis, whoever built it. The rows sit
    /// on the improvement and name `SINGLE_CITY`: the city that owns it.
    fn paid_by_artemis(&self, city: &City) -> f64 {
        let game = self.game;
        let temple = game.cities.temple_of_artemis();
        let outlived = &game.players[self.pid].artemis_outlived;
        if temple.is_none() && outlived.is_empty() {
            return 0.0;
        }
        let near = |at: Pos| {
            temple.is_some_and(|temple| game.wdist(at, temple) <= self.tables.artemis_range)
        };
        let paid = city.owned_tiles.iter().filter(|&&at| {
            let tile = game.map.get(at).filter(|tile| !tile.pillaged);
            let improvement = tile.and_then(|tile| tile.improvement);
            let row = improvement.and_then(|it| self.tables.improvements.get_interned(it));
            row.is_some_and(|row| row.near_artemis) && (near(at) || outlived.contains(&at))
        });
        paid.count() as f64
    }

    /// A National Park pays its own city, and the few others nearest to it. The
    /// game measures from the first of its four tiles (`63d090`), the one that
    /// lies farthest south: so on all 66 boards of the logs with one park.
    fn paid_by_parks(&self, city: &City, parks: &[Park]) -> f64 {
        if parks.is_empty() {
            return 0.0;
        }
        let game = self.game;
        let effects = &game.rules.improvements[self.names.national_park].effects;
        let worth = |effect: &str| effects.get(effect).copied().unwrap_or(0.0);
        let others_paid = worth("nearby_city_count").max(0.0) as usize;
        let paid = parks.iter().map(|&(host, plots)| {
            if host == city.id {
                return worth("host_city_amenity");
            }
            let distance = |it: &City| (game.wdist(it.pos, plots[0]), it.roster_place);
            let own = distance(city);
            let others = game.cities.values();
            let others = others.filter(|it| it.owner == self.pid && it.id != host);
            if others.filter(|it| distance(it) < own).count() < others_paid {
                worth("nearby_city_amenity")
            } else {
                0.0
            }
        });
        paid.sum()
    }

    fn paid_by_beliefs(&self, city: &City, specialties: usize) -> f64 {
        let (game, names) = (self.game, self.names);
        if !self.specialties_are_blessed {
            return 0.0;
        }
        let mut paid = 0.0;
        if specialties >= 2 {
            paid += game.city_religion_belief_effect(city, names.amenity_two_specialty);
        }
        if specialties >= 1 && self.tables.one_specialty_pays {
            paid += game.city_religion_belief_effect(city, names.amenity_one_specialty);
        }
        paid
    }

    fn paid_by_government(&self, specialties: usize) -> f64 {
        let mut paid = self.government.amenity;
        if specialties >= 1 {
            paid += self.government.district_city_amenity;
        }
        paid
    }

    fn paid_by_cards(&self, city: &City, specialties: usize) -> f64 {
        let (game, names, cards) = (self.game, self.names, &self.cards);
        let mut paid = cards.of(names.city_amenities);
        for (least, card) in [
            (1, names.amenity_at_1_district),
            (2, names.amenity_at_2_districts),
            (3, names.amenity_at_3_districts),
        ] {
            if specialties >= least {
                paid += cards.of(card);
            }
        }
        if city.pop >= 10 {
            paid += cards.of(names.large_city_amenity);
        }
        let garrison = cards.of(names.garrison_amenity);
        if garrison != 0.0 && game.garrison_formation(city).is_some() {
            paid += garrison;
        }
        // Two titles for Civil Prestige: see `housing/sources.rs`.
        let governor = cards.of(names.governor_amenity);
        if governor != 0.0 && game.city_governor_titles(city) >= 2 {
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
                let district = tile.district.filter(|_| !tile.pillaged);
                district.is_some_and(|it| {
                    self.district_is_family(it, crate::name!("entertainment_complex"))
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
