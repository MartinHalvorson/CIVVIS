//! What a named Great Person hands over when they retire: units, buildings
//! and one-off yields. What stays for good with the empire is
//! `LASTING_EFFECTS`, and with one city `CityKeepsakes`.
//!
//! The amounts are `ModifierArguments` rows of
//! `GreatPersonIndividualActionModifiers`. Those marked `ScaleByGameSpeed`
//! follow the game's speed: on Online, Adam Smith's 500 Gold paid 250 in
//! eight of eight logged games and Imhotep's 175 Production paid 87.5.

use super::*;
use crate::rules::{
    CityKeepsakes, GreatPersonBuildingYields, GreatPersonGifts, GreatPersonSpec,
    GreatPersonUnitSite,
};

#[cfg(test)]
mod late_cities_tests;
#[cfg(test)]
mod league_tests;
#[cfg(test)]
mod retirements_tests;
#[cfg(test)]
pub(in crate::game) mod tests;

impl Game {
    /// A lasting bonus Great People left this empire, or 0.
    pub(in crate::game) fn great_person_bonus(&self, pid: usize, counter: &str) -> f64 {
        let counters = self.players[pid].counters.rules();
        if counters.is_empty() {
            return 0.0;
        }
        counters.get(counter).copied().unwrap_or(0) as f64
    }

    /// What every Library, University, Research Lab, Workshop and Factory of
    /// this player gets from the people they have used.
    pub(in crate::game) fn great_person_building_yields(
        &self,
        pid: usize,
    ) -> GreatPersonBuildingYields {
        let given = |counter| self.great_person_bonus(pid, counter) as i16;
        GreatPersonBuildingYields {
            library_science: given("great_person:library_science"),
            university_science: given("great_person:university_science"),
            research_lab_science: given("great_person:research_lab_science"),
            workshop_culture: given("great_person:workshop_culture"),
            factory_production: given("great_person:factory_production"),
        }
    }

    pub(super) fn grant_great_person_gifts(
        &mut self,
        pid: usize,
        spec: &GreatPersonSpec,
        at: Option<Pos>,
    ) {
        let effect = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);
        for (key, kind) in [
            ("faith", None),
            ("science", Some(true)),
            ("culture", Some(false)),
        ] {
            let amount = self.game_speed.scale(effect(key));
            match kind {
                None => self.players[pid].faith += amount,
                Some(true) => self.players[pid].research_overflow += amount,
                Some(false) => self.players[pid].civic_overflow += amount,
            }
        }
        // Few people are paid for what stands anywhere, and a view is a search of the whole map.
        let counts: [(&str, fn(&Self, usize) -> usize); 4] = [
            ("science_per_adjacent_mountain", Self::best_mountain_view),
            ("science_per_rainforest", Self::best_rainforest_view),
            ("science_per_natural_wonder", Self::best_natural_wonder_view),
            ("science_per_artifact", Self::artifacts_held),
        ];
        let paid = counts.into_iter().filter(|(key, _)| effect(key) != 0.0);
        let sites = paid.fold(0.0, |sum, (key, count)| {
            sum + effect(key) * count(self, pid) as f64
        });
        self.players[pid].research_overflow += self.game_speed.scale(sites);
        for _ in 0..effect("relics") as usize {
            self.grant_great_work(pid, "relic", spec.era, &spec.name);
        }
        let points = effect("diplomatic_victory_points") as i64;
        if points != 0 {
            self.players[pid].dvp += points;
            self.tally_dvp(pid, "great_person", points);
        }
        let titles = effect("governor_titles") as i64;
        if titles != 0 {
            *self.players[pid]
                .counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += titles;
        }
        self.complete_random_nodes(pid, effect("free_technologies") as usize, true);
        self.promote_for_a_great_person(pid, spec, true, at);
        if effect("space_race_production") > 0.0 {
            if let Some(city) = self.space_race_city(pid) {
                self.hurry_production(pid, city, effect("space_race_production"));
            }
        }
        // One who had to go somewhere has left there what they give.
        if let Some(gifts) = spec.gifts.as_deref().filter(|gifts| gifts.errand.is_none()) {
            self.grant_named_gifts(pid, &spec.kind, gifts, at);
        }
    }

    fn grant_named_gifts(
        &mut self,
        pid: usize,
        kind: &str,
        gifts: &GreatPersonGifts,
        at: Option<Pos>,
    ) {
        let mut raised = None;
        if !gifts.buildings.is_empty() {
            raised = self.city_for_buildings(pid, gifts);
            if let Some(city) = raised {
                for &family in &gifts.buildings {
                    if self.city_has_building_family(&self.cities[&city], family) {
                        continue;
                    }
                    let building = self.player_building_of_family(pid, family);
                    self.complete_item(pid, city, &Item::Building { building });
                }
            }
        }
        if !gifts.keeps.is_empty() {
            // Medici's Bank is the one that keeps his Great Works.
            let city = raised.or_else(|| self.city_for_keepsakes(pid, gifts, at));
            if let Some(city) = city {
                self.leave_keepsakes(city, gifts);
            }
        }
        if !gifts.every_city.is_empty() {
            for city in self.player_city_ids(pid) {
                let city = self.cities.get_mut(&city).unwrap();
                city.keepsakes.add(&gifts.every_city);
            }
        }
        let unit = gifts
            .unit
            .or_else(|| self.newest_unit_of_class(pid, gifts.unit_class.as_deref()?));
        if let Some(unit) = unit {
            let unit = self.player_unit_replacement(pid, unit);
            let placed = match (gifts.unit_site, at) {
                (Some(GreatPersonUnitSite::Capital), _) => self
                    .home_capital(pid)
                    .map(|city| city.pos)
                    .and_then(|pos| self.place_new_unit(&unit, pid, pos)),
                (Some(GreatPersonUnitSite::NearestCity), Some(at)) => self
                    .player_city_ids(pid)
                    .into_iter()
                    .min_by_key(|id| (self.wdist(at, self.cities[id].pos), *id))
                    .and_then(|id| self.place_new_unit(&unit, pid, self.cities[&id].pos)),
                // A fighter needs a free air slot, even when a city is named.
                (_, Some(at)) if self.rules.units[unit].domain.as_deref() == Some("air") => {
                    self.place_new_unit(&unit, pid, at)
                }
                (_, Some(at)) => self.start_near(Name::new(&unit), pid, &[at]),
                (_, None) => self
                    .cities_to_muster_in(pid, kind)
                    .into_iter()
                    .find_map(|city| self.place_new_unit(&unit, pid, self.cities[&city].pos)),
            };
            if let Some(placed) = placed.filter(|_| gifts.unit_promoted) {
                self.earn_next_promotion(placed);
            }
            if let Some(placed) = placed.filter(|_| gifts.unit_movement > 0.0) {
                self.units.get_mut(&placed).unwrap().bonus_moves += gifts.unit_movement;
            }
        }
    }

    pub(super) fn leave_keepsakes(&mut self, city: u32, gifts: &GreatPersonGifts) {
        let city = self.cities.get_mut(&city).unwrap();
        let more = gifts.keeps.adjacency_tourism;
        if more != 0 {
            city.tourist_districts = std::iter::once(city.pos)
                .chain(city.districts.iter().map(|(_, &plot)| plot))
                .map(|plot| (plot, city.tourism_charges_at(plot) + more))
                .collect();
        }
        city.keepsakes.add(&gifts.keeps);
    }

    /// `Experience` -1: exactly enough for the next promotion.
    pub(in crate::game) fn earn_next_promotion(&mut self, unit: u32) {
        let unit = self.units.get_mut(&unit).unwrap();
        unit.xp = Self::promotion_threshold(unit.level).max(unit.xp);
    }

    /// Put a person's Production into whatever the city is building.
    /// `KeepOverflow` is 0 on every shipped row, so what the item does not
    /// need is lost.
    pub(super) fn hurry_production(&mut self, pid: usize, city: u32, amount: f64) {
        let Some(item) = self.cities[&city].queue.first().cloned() else {
            return;
        };
        let left = self.item_cost_for_city(pid, city, &item) - self.cities[&city].production;
        let amount = self.game_speed.scale(amount).min(left.max(0.0));
        self.cities.get_mut(&city).unwrap().production += amount;
    }

    /// The city `ActionRequiresIncompleteSpaceRaceProject` accepts.
    pub(super) fn space_race_city(&self, pid: usize) -> Option<u32> {
        self.player_city_ids(pid)
            .into_iter()
            .filter(|city| {
                matches!(
                    self.cities[city].queue.first(),
                    Some(Item::Project { project }) if Self::is_space_race_project(project.as_str())
                )
            })
            .max_by_key(|city| (self.cities[city].pop, Reverse(*city)))
    }

    /// The city with the district and the most of the buildings still to give.
    fn city_for_buildings(&self, pid: usize, gifts: &GreatPersonGifts) -> Option<u32> {
        self.player_city_ids(pid)
            .into_iter()
            .filter(|city| {
                gifts.district.is_none_or(|district| {
                    self.city_has_active_district_family(&self.cities[city], district)
                })
            })
            .max_by_key(|city| {
                let missing = gifts
                    .buildings
                    .iter()
                    .filter(|family| !self.city_has_building_family(&self.cities[city], **family))
                    .count();
                (missing, self.cities[city].pop, Reverse(*city))
            })
    }

    /// Where a person whose gift stays in one city retires: the city shortest
    /// of it, then the largest. For a bonus on regional buildings that is the
    /// district with the most of the empire's cities in reach.
    pub(in crate::game) fn city_for_keepsakes(
        &self,
        pid: usize,
        gifts: &GreatPersonGifts,
        at: Option<Pos>,
    ) -> Option<u32> {
        if let Some(at) = at {
            return self.own_city_of_tile(pid, at);
        }
        let keeps = &gifts.keeps;
        let cities = self.player_city_ids(pid);
        let need = |id: u32| -> i64 {
            let city = &self.cities[&id];
            if keeps.industry_production != 0 || keeps.entertainment_amenities != 0 {
                let Some(at) = gifts
                    .district
                    .and_then(|district| self.city_district_family_position(city, district))
                else {
                    return 0;
                };
                let sends = city.buildings.iter().any(|building| {
                    let spec = &self.rules.buildings[building];
                    spec.regional_range > 0
                        && spec.district.is_some_and(|district| {
                            gifts
                                .district
                                .is_some_and(|family| self.district_is_family(district, family))
                        })
                });
                let reached = cities
                    .iter()
                    .filter(|other| self.wdist(at, self.cities[other].pos) <= 9)
                    .count() as i64;
                return reached + if sends { 1_000 } else { 0 };
            }
            if keeps.holy_site_science != 0 {
                return self.holy_site_faith_adjacency(city).round() as i64;
            }
            if keeps.adjacency_tourism != 0 {
                return self.city_adjacency_tourism(city).round() as i64;
            }
            if keeps.loyalty != 0 {
                return -(city.loyalty.round() as i64);
            }
            if keeps.housing != 0 {
                return -(self.city_housing_headroom(city).floor() as i64);
            }
            if keeps.district_slots != 0 {
                let built = city
                    .districts
                    .keys()
                    .filter(|district| self.rules.districts[**district].specialty)
                    .count();
                return i64::from(built >= self.city_specialty_district_capacity(city));
            }
            0
        };
        cities
            .iter()
            .copied()
            .filter(|city| {
                gifts.district.is_none_or(|district| {
                    self.city_has_active_district_family(&self.cities[city], district)
                })
            })
            .max_by_key(|&city| (need(city), self.cities[&city].pop, Reverse(city)))
    }

    /// The luxuries Great Merchants left in this player's cities, city by city.
    pub(in crate::game) fn merchant_luxuries(&self, pid: usize) -> Vec<(Name, i32)> {
        self.cities.with_ids_for_owner(pid, |cities| {
            cities
                .iter()
                .map(|city| &self.cities[city].keepsakes)
                .filter(|kept| !kept.is_empty())
                .flat_map(CityKeepsakes::luxuries)
                .collect()
        })
    }

    /// The luxury Colaeus or Magellan retires on: one the empire lacks, and of
    /// those the nearest to its Capital. `ActionRequiresVisibleLuxury` asks
    /// only that they stand on it, in anybody's land or none.
    pub(in crate::game) fn luxury_to_send_home(&self, pid: usize) -> Option<Name> {
        let home = self.home_capital(pid)?.pos;
        let held = self.amenity_kinds(pid);
        let explored = &self.players[pid].explored;
        (self.map.tiles.values())
            .filter(|tile| explored.contains(&tile.pos))
            .filter_map(|tile| {
                let luxury = tile.resource.filter(|resource| {
                    self.rules.resources[resource].class == "luxury"
                        && self.resource_visible_to(pid, *resource)
                })?;
                let away = self.wdist(home, tile.pos);
                Some((held.contains(&luxury), away, tile.pos, luxury))
            })
            .min_by_key(|&(held, away, pos, _)| (held, away, pos))
            .map(|(_, _, _, luxury)| luxury)
    }

    /// `ActionRequiresVisibleLuxury`.
    pub(in crate::game) fn luxury_seen_on(&self, pid: usize, at: Pos) -> Option<Name> {
        let resource = self.map.get(at)?.resource?;
        (self.rules.resources[resource].class == "luxury"
            && self.resource_visible_to(pid, resource))
        .then_some(resource)
    }

    pub(in crate::game) fn keep_luxury_at_the_capital(&mut self, pid: usize, luxury: Name) {
        if let Some(home) = self.home_capital(pid).map(|city| city.id) {
            let capital = self.cities.get_mut(&home).unwrap();
            capital.keepsakes.send_home(luxury);
        }
    }

    /// Give a live seat's cities what the people used in them left there. Set,
    /// not added: a board is told about everybody again on every turn. It is
    /// not told which cities we had when somebody gave to all of them, so the
    /// ones we got since have it here too.
    ///
    /// Zhang Qian's and Marco Polo's 2 Gold on every foreign Trade Route to
    /// the city is one of them. He retired in Cairo on turn 71 of
    /// `civvis-t12-20261220T220542Z`, and this board had its ledger 8 Gold
    /// short with four routes coming in, 6 with three and 4 with two.
    pub(crate) fn set_city_keepsakes(&mut self, pid: usize, used: &[(String, Pos)]) {
        let mut kept: BTreeMap<u32, CityKeepsakes> = BTreeMap::new();
        let mut route_gold: BTreeMap<u32, f64> = BTreeMap::new();
        let mut everywhere = CityKeepsakes::default();
        let home = self.home_capital(pid).map(|city| city.id);
        for (name, position) in used {
            let sends_luxury = (self.rules.great_people.get(name.as_str()))
                .is_some_and(|person| person.effects.contains_key("plot_luxury"));
            if let Some(home) = home.filter(|_| sends_luxury) {
                let luxury = (self.map.get(*position))
                    .and_then(|tile| tile.resource)
                    .filter(|resource| self.rules.resources[resource].class == "luxury");
                if let Some(luxury) = luxury {
                    kept.entry(home).or_default().send_home(luxury);
                }
            }
            let Some(person) = self.rules.great_people.get(name.as_str()) else {
                continue;
            };
            let city = || {
                (self.map.get(*position))
                    .and_then(|tile| tile.owner_city)
                    .or_else(|| self.city_at(*position))
            };
            if let Some(gold) = person.effects.get("destination_foreign_trade_gold") {
                if let Some(city) = city() {
                    *route_gold.entry(city).or_default() += *gold;
                }
            }
            let Some(gifts) = person.gifts.as_deref() else {
                continue;
            };
            everywhere.add(&gifts.every_city);
            if gifts.keeps.is_empty() {
                continue;
            }
            if let Some(city) = city() {
                kept.entry(city).or_default().add(&gifts.keeps);
            }
        }
        for city in self.player_city_ids(pid) {
            let mut keeps = kept.get(&city).copied().unwrap_or_default();
            keeps.add(&everywhere);
            keeps.missed = self.cities[&city].keepsakes.missed;
            keeps.royal_tomb_science = self.cities[&city].keepsakes.royal_tomb_science;
            let gold = route_gold.get(&city).copied().unwrap_or_default();
            let known = &self.cities[&city];
            if known.keepsakes != keeps || known.great_person_foreign_route_gold != gold {
                let city = self.cities.get_mut(&city).unwrap();
                city.keepsakes = keeps;
                city.great_person_foreign_route_gold = gold;
            }
        }
    }

    /// Tell a live board which districts were finished each time Kenzo Tange
    /// acted, and where he did. A log that names none says nothing of them, and
    /// that charge counts for every district.
    pub(crate) fn set_tourist_districts(&mut self, pid: usize, told: &[(Pos, BTreeSet<Pos>)]) {
        for id in self.player_city_ids(pid) {
            let city = &self.cities[&id];
            let here = |at: Pos| {
                (self.map.get(at))
                    .and_then(|tile| tile.owner_city)
                    .or_else(|| self.city_at(at))
                    == Some(id)
            };
            let charges: Vec<_> = told.iter().filter(|(at, _)| here(*at)).collect();
            let reached = |plot: Pos| {
                let counts = charges
                    .iter()
                    .filter(|(_, stood)| stood.is_empty() || stood.contains(&plot));
                (plot, i16::try_from(counts.count()).unwrap_or(i16::MAX))
            };
            let known: Vec<(Pos, i16)> = std::iter::once(city.pos)
                .chain(city.districts.iter().map(|(_, &plot)| plot))
                .filter(|_| !charges.is_empty())
                .map(reached)
                .collect();
            if city.tourist_districts != known {
                self.cities.get_mut(&id).unwrap().tourist_districts = known;
            }
        }
    }

    /// Tell a live board which of its cities came too late for whom. A city
    /// that is not named missed nobody.
    pub(crate) fn set_missed_great_people(
        &mut self,
        pid: usize,
        missed: &[(Pos, BTreeSet<String>)],
    ) {
        for city in self.player_city_ids(pid) {
            let names = (missed.iter())
                .filter(|(at, _)| *at == self.cities[&city].pos)
                .flat_map(|(_, names)| names);
            let people: Vec<&GreatPersonSpec> = names
                .filter_map(|name| self.rules.great_people.get(name.as_str()))
                .collect();
            let missed = super::lasting::given_to_buildings(&people);
            if self.cities[&city].keepsakes.missed != missed {
                self.cities.get_mut(&city).unwrap().keepsakes.missed = missed;
            }
        }
    }

    /// Largest first; an Admiral's ship needs water beside the city, or a Harbor.
    pub(in crate::game) fn cities_to_muster_in(&self, pid: usize, kind: &str) -> Vec<u32> {
        let mut cities = self.player_city_ids(pid);
        if kind == "admiral" {
            cities.retain(|city| {
                let city = &self.cities[city];
                self.city_center_is_a_port(city)
                    || self.city_has_active_district_family(city, crate::name!("harbor"))
            });
        }
        cities.sort_by_key_shared(|city| (Reverse(self.cities[city].pop), *city));
        cities
    }

    fn newest_unit_of_class(&self, pid: usize, class: &str) -> Option<Name> {
        self.rules
            .units
            .iter()
            // The host calls support a promotion class. Our support units
            // have no promotion tree, so they are tagged by unit class.
            .filter(|(_, spec)| {
                spec.unique_to.is_none()
                    && (spec.promotion_class == class
                        || (class == "support" && spec.class == "support"))
            })
            .filter(|(_, spec)| self.unlocked(pid, &spec.tech, &spec.civic))
            .max_by(|a, b| a.1.cost.total_cmp(&b.1.cost).then(b.0.cmp(a.0)))
            .map(|(name, _)| *name)
    }

    /// Mountains around the best tile this player has seen to stand on.
    fn best_mountain_view(&self, pid: usize) -> usize {
        self.best_site(pid, |tile| tile.terrain == crate::name!("mountain"), false)
    }

    /// Rainforest on and around the best tile this player has seen.
    fn best_rainforest_view(&self, pid: usize) -> usize {
        self.best_site(
            pid,
            |tile| tile.feature == Some(crate::name!("jungle")),
            true,
        )
    }

    /// Natural Wonder tiles on and around the best tile this player has seen.
    fn best_natural_wonder_view(&self, pid: usize) -> usize {
        self.best_site(pid, |tile| self.tile_is_natural_wonder(tile), true)
    }

    fn best_site(&self, pid: usize, counts: impl Fn(&Tile) -> bool, here: bool) -> usize {
        let explored = &self.players[pid].explored;
        self.map
            .tiles
            .values()
            .filter(|tile| {
                explored.contains(&tile.pos)
                    && self.rules.is_passable(tile)
                    && !self.rules.is_water(tile)
            })
            .map(|tile| {
                let around = self
                    .nbrs(tile.pos)
                    .into_iter()
                    .filter(|pos| explored.contains(pos))
                    .filter(|pos| self.map.get(*pos).is_some_and(&counts))
                    .count();
                around + usize::from(here && counts(tile))
            })
            .max()
            .unwrap_or(0)
    }

    /// Artifacts in the city that holds the most of them.
    pub(super) fn artifacts_held(&self, pid: usize) -> usize {
        self.housed_great_work_pieces(pid)
            .values()
            .map(|pieces| {
                pieces
                    .iter()
                    .filter(|piece| piece.kind == "artifact")
                    .count()
            })
            .max()
            .unwrap_or(0)
    }
}
