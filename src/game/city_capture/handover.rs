//! A city passes to another player: taken by force, given up in a deal, lost to its Loyalty
//! or won over by a Great Person. What it was, who stands in it, and what goes with it.
//!
//! A city given back by whoever has just taken it goes another way (`give_city_back`).

use super::*;

/// The districts and buildings of a city as its new owner will have them.
struct Estate {
    districts: Vec<(Name, Pos)>,
    /// Where a district stood that nobody inherits.
    cleared: Vec<Pos>,
    buildings: BTreeMap<Name, InheritedBuilding>,
}

struct InheritedBuilding {
    era: usize,
    pillaged: bool,
}

impl Game {
    pub(in crate::game) fn transfer_city(&mut self, cid: u32, new_owner: usize, conquest: bool) {
        let old = self.cities[&cid].owner;
        debug_assert_ne!(old, new_owner, "a city passes to somebody else");
        self.settle_yields_of(old);
        self.settle_yields_of(new_owner);
        self.compare_district_families_for_a_new_city(new_owner);
        let had_palace = self.palace_before_handover(cid, new_owner);
        self.tell_of_handover(cid, new_owner, conquest);
        let works = self.housed_great_works(old).get(&cid).cloned();
        let garrisoned = self.garrisoned_plots(cid);
        let old_walls = self.city_max_wall_hp(&self.cities[&cid]);
        let rebels = (self.players[new_owner].is_free_city).then(|| Box::new(self.rebels_of(cid)));
        let estate = self.estate_for(cid, new_owner, conquest);
        let taken_from = self.cities[&cid].occupied_from;

        self.pass_to(cid, new_owner);
        // Who takes a city they once refused has thought better of it.
        let city = self.cities.get_mut(&cid).unwrap();
        city.refused_by.remove(&new_owner);
        if let Some(disbanded) = std::mem::replace(&mut city.rebels, rebels) {
            self.disband_rebels(old, &disbanded);
        }
        if conquest {
            self.occupy(cid, old, taken_from);
        }
        self.enter_estate(cid, estate);
        self.palace_after_handover(cid, old, had_palace);
        self.show_the_new_owner(cid);
        self.restore_other_defending_districts(cid);
        self.hand_over_outer_defenses(cid, old_walls);
        self.put_beliefs_to_sleep(cid);
        self.forget_the_cards_in_place(cid);
        self.conquistadors_convert(cid, new_owner);
        self.invalidate_routing_paths();
        self.hand_over_great_works(works, old, new_owner);
        if conquest {
            self.learn_from_conquest(new_owner, old, cid);
        }
        self.remove_second_industry(cid);
        // A city that changes hands without a conquest lets its units go. What
        // becomes of those a Free City trained itself is not measured.
        if conquest || self.players[old].is_free_city {
            self.fall_upon_the_garrison(new_owner, old, &garrisoned, conquest);
        }
        // Out of a conquest walks whoever the conqueror is not at war with: a soldier
        // levied from the city-state that lost it. The conqueror marches in next.
        self.turn_out_the_garrison(cid, &garrisoned);
        if conquest {
            self.pay_caesar_for_a_city(new_owner, cid);
        }
        self.recall_governors_and_routes(cid);
        self.spies_leave(cid, None);
        // The Alhambra, the Big Ben, the Potala Palace and the Forbidden City
        // each hold a policy slot, and the card in it goes with the city.
        if !self.cities[&cid].wonders.is_empty() {
            self.trim_policies_to_slots(old);
            let held: Vec<Name> = self.cities[&cid].wonders.keys().copied().collect();
            for wonder in held {
                self.note_wonder_slots(new_owner, wonder);
            }
        }
        // Its districts are new ones to the game, set complete in the new owner's
        // hands (`321830` in the installed library).
        let families: BTreeSet<Name> = (self.cities[&cid].districts.keys())
            .map(|district| self.district_family(*district))
            .collect();
        for family in families {
            self.quest_is_met(new_owner, "zone_district_type", family.as_str());
        }
        if !conquest {
            self.players[new_owner].alive = true;
            self.check_last_city(old);
            self.check_domination();
        }
    }

    /// The moments it is in the history of the new owner, the news to both, and the entry in
    /// the log of their war.
    fn tell_of_handover(&mut self, cid: u32, new_owner: usize, conquest: bool) {
        let city = &self.cities[&cid];
        let (old, founder) = (city.owner, city.original_owner);
        let capital = city.is_capital && founder == old;
        let (name, pos, pop) = (city.name.clone(), city.pos, city.pop);
        if self.players[new_owner].is_major() {
            // A Free City that joins its founder asks first: `welcome_city`.
            if founder == new_owner && (conquest || !self.players[old].is_free_city) {
                self.mark_homecoming(cid);
            }
            if self.players[old].is_major() {
                if self.player_city_ids(old).len() == 1 {
                    self.add_historic_moment(new_owner, "MOMENT_CITY_TRANSFERRED_PLAYER_DEFEATED");
                } else if capital {
                    self.add_historic_moment(new_owner, "MOMENT_CITY_TRANSFERRED_FOREIGN_CAPITAL");
                }
            }
        }
        let verb = if conquest { "captured" } else { "took over" };
        let (taker, loser) = (self.civ_name(new_owner), self.civ_name(old));
        // Nobody takes a city that rebels, and a city-state shares its city's name.
        let message = if self.players[new_owner].is_free_city {
            format!("{loser} lost {name} to the Free Cities")
        } else if self.players[old].is_city_state() && loser == name {
            format!("{taker} {verb} the city-state {name}")
        } else if self.players[old].is_free_city {
            format!("{taker} {verb} {name} from the Free Cities")
        } else {
            format!("{taker} {verb} {name} from {loser}")
        };
        self.note(new_owner, "War", message.clone(), Some(pos));
        self.note(old, "War", message, Some(pos));
        if conquest {
            self.record_war_city_loss(new_owner, old, &name, capital, pop, pos);
        }
    }

    /// The city is `owner`'s, and nothing is left of how its last owner came by it or of what
    /// they were doing with it.
    pub(super) fn pass_to(&mut self, cid: u32, owner: usize) {
        // What the new owner's Great People have given their Universities and
        // the like never comes to this one.
        let old = self.cities[&cid].owner;
        let losing_slot = self.caesar_wildcard(old);
        let held_slot = self.caesar_wildcard(owner);
        let missed = self.great_person_building_yields(owner);
        self.move_to_the_list_of(cid, owner);
        self.ground_the_ship_of(cid);
        let city = self.cities.get_mut(&cid).unwrap();
        city.owner = owner;
        // What Great People left here was for the old city and its districts,
        // and the new owner's coastal bonuses are handed out anew.
        city.keepsakes = crate::rules::CityKeepsakes {
            missed,
            ..Default::default()
        };
        city.sunk_land = Default::default();
        city.tourist_districts.clear();
        city.great_person_foreign_route_gold = 0.0;
        let mut mahavihara = None;
        for held in &city.owned_tiles {
            let tile = self.map.tiles.get_mut(held).unwrap();
            tile.still_walked = false;
            // An improvement is whoever has the land's.
            tile.improvement_owner = tile.improvement.map(|_| owner);
            if self.base_ruleset.uses_bbg() && tile.improvement == Some(crate::name!("mahavihara"))
            {
                mahavihara = Some(*held);
            }
        }
        for player in self.players.iter_mut() {
            player
                .artemis_outlived
                .retain(|kept| !city.owned_tiles.contains(kept));
        }
        Self::empty_the_stores_of(city);
        for state in &mut city.defending_districts {
            state.struck = false;
            state.extra_strikes_used = 0;
        }
        city.captured_from = None;
        city.held_before = None;
        city.occupied_from = None;
        // A later peace cannot cede a war that is already resolved.
        city.occupation_charges.clear();
        city.won_in_war = false;
        city.freed_by = None;
        city.asks_to_join = false;
        if losing_slot && !self.caesar_wildcard(old) {
            self.trim_policies_to_slots(old);
        }
        if !held_slot && self.caesar_wildcard(owner) {
            self.note_policy_slots_changed(owner);
        }
        if let Some(pos) = mahavihara {
            self.first_mahavihara_technology(owner, pos);
        }
    }

    /// A city that changes hands is a new one to the game. Its Food box, the work it had
    /// begun, and the tiles its Culture had taken and was saving for all start from nothing
    /// (`docs/FIDELITY.md`, "A city starts afresh with each owner").
    fn empty_the_stores_of(city: &mut City) {
        city.food = 0.0;
        city.queue.clear();
        city.production = 0.0;
        city.leftover_production = 0.0;
        city.production_progress.clear();
        // In the new city every pillaged building is three quarters repaired again.
        city.repaid_buildings.clear();
        city.strategic_resource_commitments.clear();
        city.border_culture = 0.0;
        city.border_tiles_grown = 0;
    }

    /// The city has fallen to its new owner, who took it from `old`. `taken_from` is whom
    /// `old` had it from, if they had taken it themselves.
    fn occupy(&mut self, cid: u32, old: usize, taken_from: Option<usize>) {
        let city = &self.cities[&cid];
        let people_left = self.population_after_conquest(city.owner, city.pop);
        // `LOYALTY_AFTER_TRANSFERRED_BY_COMBAT` is 50 in Gathering Storm: a
        // captured city starts at 50 Loyalty whatever it had. One its last
        // owner takes back has a rule of its own, 50 as well in the stock game.
        let loyalty = if taken_from == Some(city.owner) {
            self.rules
                .parameters
                .loyalty_after_transferred_by_combat_owner_before_occupation
        } else {
            50.0
        };
        let holder = taken_from.unwrap_or(old);
        // Nobody is there to claim back a city taken from the Free Cities (`c5d644`), or
        // one its own holder has taken back, or one of a third party the new owner is not
        // at war with (`2c27e4`, `377fdc`).
        let occupied = !self.players[old].is_free_city
            && holder != city.owner
            && (holder == old || self.is_at_war(holder, city.owner));
        let city = self.cities.get_mut(&cid).unwrap();
        city.captured_from = Some(old);
        city.held_before = Some(holder);
        city.occupied_from = occupied.then_some(holder);
        city.won_in_war = true;
        city.pop = people_left;
        city.hp = 100;
        city.loyalty = loyalty;
    }

    /// What the new owner inherits: each district and building as their own civilization has
    /// it.
    fn estate_for(&self, cid: u32, new_owner: usize, conquest: bool) -> Estate {
        let city = &self.cities[&cid];
        let mut districts = Vec::new();
        let mut cleared = Vec::new();
        let mut families = vec![crate::name!("city_center")];
        for (district, position) in city.districts.iter() {
            let family = self.district_family(*district);
            // The two districts of `CaptureRemovesDistrict` go, with their
            // buildings. Every other one stays, whether or not its new
            // owner knows how to build it.
            if matches!(family.as_str(), "government_plaza" | "diplomatic_quarter") {
                cleared.push(*position);
            } else {
                districts.push((
                    self.civ_district_variant(new_owner, family.as_str()),
                    *position,
                ));
                families.push(family);
            }
        }
        let mut buildings = BTreeMap::new();
        for building in &city.buildings {
            let spec = &self.rules.buildings[building];
            // Only a conquest brings the Walls down (`CaptureRemovesCityDefenses`).
            if conquest && spec.is_wall() {
                continue;
            }
            let family = spec.replaces.unwrap_or(*building);
            let inherited = self.player_building_of_family(new_owner, family);
            let spec = &self.rules.buildings[inherited];
            let district = spec.district.unwrap_or(crate::name!("city_center"));
            if !families.contains(&district) {
                continue;
            }
            // The game renames a building first and then copies the marks by name, so a
            // University that turns into a Madrasa loses its own.
            let marked = inherited == *building && city.pillaged_buildings.contains(building);
            // A Flood Barrier "will not be pillaged if the city is captured".
            let stormed = conquest && district == "city_center" && !spec.not_pillaged();
            let era = city.building_eras.get(building);
            buildings.insert(
                inherited,
                InheritedBuilding {
                    era: era.copied().unwrap_or(self.world_era),
                    pillaged: stormed || marked,
                },
            );
        }
        Estate {
            districts,
            cleared,
            buildings,
        }
    }

    fn enter_estate(&mut self, cid: u32, estate: Estate) {
        let city = self.cities.get_mut(&cid).unwrap();
        let buildings = estate.buildings.iter();
        city.building_eras = buildings
            .clone()
            .map(|(name, it)| (*name, it.era))
            .collect();
        city.pillaged_buildings = buildings
            .clone()
            .filter(|(_, it)| it.pillaged)
            .map(|(name, _)| *name)
            .collect();
        city.buildings = buildings.map(|(name, _)| *name).collect();
        // Each kind keeps the price it was placed at, under its new owner's name for it.
        let paid = std::mem::take(&mut city.district_prices);
        for (old, price) in paid {
            let at = city.districts.get(old);
            let new = (estate.districts.iter()).find(|(_, position)| at == Some(position));
            if let Some((new, _)) = new {
                city.district_prices.push((*new, price));
            }
        }
        city.districts.clear();
        for (district, position) in &estate.districts {
            city.districts.insert(*district, *position);
        }
        let land = city.owned_tiles.clone();
        self.give_up_foundations(&land);
        for (district, position) in estate.districts {
            self.map.tiles.get_mut(&position).unwrap().district = Some(district);
        }
        for position in estate.cleared {
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.district = None;
            tile.pillaged = false;
        }
        if !self.city_has_district_family(&self.cities[&cid], crate::name!("encampment")) {
            let city = self.cities.get_mut(&cid).unwrap();
            (city.encampment_hp, city.encampment_wall_hp) = (0, 0);
            city.encampment_pillaged = false;
        }
    }

    /// Every district and wonder begun on the `land` is given up.
    pub(super) fn give_up_foundations(&mut self, land: &[Pos]) {
        for position in land {
            if let Some(tile) = self.map.tiles.get_mut(position) {
                tile.district_foundation = None;
            }
            self.free_wonder_ground(*position);
        }
    }

    /// The Great Works that stood in a city are counted with whoever has it now.
    fn hand_over_great_works(
        &mut self,
        works: Option<BTreeMap<String, usize>>,
        from: usize,
        to: usize,
    ) {
        for (kind, count) in works.into_iter().flatten() {
            let key = format!("great_work:{kind}");
            *self.players[from].counters.entry(key.clone()).or_insert(0) -= count as i64;
            *self.players[to].counters.entry(key).or_insert(0) += count as i64;
        }
    }

    /// An empire has only one Industry of a luxury. If the city brings its owner a second,
    /// that one is removed. (A Corporation is the only one in the world.)
    fn remove_second_industry(&mut self, cid: u32) {
        let city = &self.cities[&cid];
        let industry = city.owned_tiles.iter().find_map(|position| {
            let tile = &self.map.tiles[position];
            let resource = tile.resource?;
            (tile.improvement == Some(crate::name!("industry"))).then_some((*position, resource))
        });
        let Some((position, resource)) = industry else {
            return;
        };
        let has_one = self.cities.values().any(|other| {
            other.id != cid
                && other.owner == city.owner
                && self
                    .city_economic_improvement(other)
                    .is_some_and(|(held, _)| held == resource)
        });
        if has_one {
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.improvement = None;
            tile.pillaged = false;
        }
    }

    /// Whoever of `old`'s stands on the `plots` dies, or is taken along with the city. From a
    /// conquest some civilians get away.
    fn fall_upon_the_garrison(
        &mut self,
        new_owner: usize,
        old: usize,
        plots: &BTreeSet<Pos>,
        conquest: bool,
    ) {
        for &position in plots {
            for uid in self.units_at(position) {
                // Removing a carrier also removes the aircraft on it, which
                // may still be on this list.
                let Some(unit) = self.units.get(&uid) else {
                    continue;
                };
                // A levied unit is its Suzerain's, and falls with the city too.
                let levied = conquest
                    && unit.owner != new_owner
                    && unit.levied_from == Some(old)
                    && self.is_at_war(new_owner, unit.owner);
                if unit.owner != old && !levied {
                    continue;
                }
                if conquest {
                    if self.retreats_from_captor(uid, position) {
                        continue;
                    }
                    self.tally_combat_death(new_owner, uid);
                }
                if matches!(self.units[&uid].kind.as_str(), "builder" | "settler") {
                    self.transfer_unit_owner(uid, new_owner);
                } else {
                    self.remove_unit(uid);
                }
            }
        }
    }

    /// Nobody's Governor stays in the city, and no Trader goes on to or from it.
    fn recall_governors_and_routes(&mut self, cid: u32) {
        self.no_governor_knows(cid);
        for player in self.players.iter_mut() {
            player.governors.retain(|city| *city != cid);
            for governor in player.governor_roster.values_mut() {
                if governor.city == Some(cid) {
                    governor.city = None;
                }
            }
        }
        let recalled = self
            .routes
            .iter()
            .filter(|route| route.origin == cid || route.dest == cid)
            .cloned()
            .collect();
        self.recall_trade_routes(recalled);
    }
}
