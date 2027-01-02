//! A finished item goes on the board: one method for each kind of [`Item`].

use super::*;

/// The three plants of which a city holds one at a time.
const POWER_PLANTS: [&str; 3] = ["coal_power_plant", "oil_power_plant", "nuclear_power_plant"];

/// Take every building that `gone` names out of `city`.
fn remove_buildings(city: &mut City, gone: impl Fn(&Name) -> bool) {
    city.buildings.retain(|building| !gone(building));
    city.pillaged_buildings.retain(|building| !gone(building));
    city.building_eras.retain(|building, _| !gone(building));
}

impl Game {
    /// Put the finished `item` on the board. `false` when it cannot stand there now.
    pub(in crate::game) fn complete_item(&mut self, pid: usize, cid: u32, item: &Item) -> bool {
        match item {
            Item::Unit { unit } => self.complete_unit(pid, cid, item, *unit, 0),
            Item::Formation { unit, formation } => {
                self.complete_unit(pid, cid, item, *unit, *formation)
            }
            Item::Building { building } => {
                if !self.cities[&cid].buildings.contains(building) {
                    self.pay_ramses_for_a_building(pid, item);
                }
                self.complete_building(pid, cid, *building);
                true
            }
            Item::District { district, pos } => self.complete_district(pid, cid, *district, *pos),
            Item::Wonder { wonder, pos } => {
                let finished = self.complete_wonder(pid, cid, *wonder, *pos);
                if finished {
                    self.pay_ramses_for_a_building(pid, item);
                }
                finished
            }
            Item::Repair { repair, pos } => self.complete_repair(cid, *repair, *pos),
            Item::Project { project } => self.complete_project(pid, cid, item, *project),
            Item::Product { product } => self.complete_product(pid, cid, *product),
        }
    }

    // ---- units

    /// `formation` is 0 for a single unit, 1 for a Corps or Fleet and 2 for an Army or
    /// Armada.
    fn complete_unit(
        &mut self,
        pid: usize,
        cid: u32,
        item: &Item,
        unit: Name,
        formation: u8,
    ) -> bool {
        if !self.commit_unit_resource(pid, cid, item) {
            return false;
        }
        if unit == "spy" {
            self.grant_spy(pid, cid);
            return true;
        }
        let Some(placed) = self.place_city_unit(cid, unit) else {
            return false;
        };
        self.settle_resource_commitment(cid, item);
        self.finish_new_unit(pid, cid, placed, formation);
        let class = self.rules.units[unit].class.as_str();
        let pays = matches!(class, "military" | "support");
        if pays {
            self.pay_for_a_trained_unit(pid, cid, unit);
        }
        // A copy is a Corps or an Army where the first is one, and pays as much again.
        if self.has_scythian_training_copy(pid, unit) || self.arsenal_copies(pid, unit) {
            if let Some(copy) = self.place_city_unit(cid, unit) {
                self.set_unit_formation(copy, formation);
                self.apply_training_district_effects(cid, copy);
            }
            if pays {
                self.pay_for_a_trained_unit(pid, cid, unit);
            }
        }
        true
    }

    /// What a unit that `cid` has just trained or sold gets from the city, what it takes
    /// along, and where it is counted.
    pub(in crate::game) fn finish_new_unit(
        &mut self,
        pid: usize,
        cid: u32,
        uid: u32,
        formation: u8,
    ) {
        self.set_unit_formation(uid, formation);
        self.apply_training_district_effects(cid, uid);
        let unit = self.units[&uid].kind;
        if unit == "builder" {
            let charges = self.governor_effect(pid, cid, crate::name!("builder_charges")) as i32;
            self.units.get_mut(&uid).unwrap().charges += charges;
        }
        if unit == "settler" && self.settler_consumes_population(pid, cid) {
            self.cities.get_mut(&cid).unwrap().pop -= 1;
        }
        self.janissary_takes_a_citizen(pid, cid, &unit);
        if self.base_ruleset == BaseRuleset::CplPractice && unit == "gadrauht" {
            self.gadrauht_takes_a_citizen(pid, cid);
        }
        bump(&mut self.players[pid], &format!("trained:{unit}"));
        if formation == 1 {
            bump(&mut self.players[pid], "corps");
        }
        self.note_formation_moment(pid, uid);
    }

    /// The strategic resource held back for `item` is spent.
    fn settle_resource_commitment(&mut self, cid: u32, item: &Item) {
        let city = self.cities.get_mut(&cid).unwrap();
        city.strategic_resource_commitments
            .remove(&Self::item_progress_key(item));
    }

    /// The Terracotta Army's promotions, and the league's Torre de Belém's.
    pub(in crate::game) fn promote_for_wonder(
        &mut self,
        pid: usize,
        spec: &crate::rules::WonderSpec,
    ) {
        for (effect, domain) in [
            ("promote_all_current_units", None),
            ("promote_current_land_units", Some("land")),
            ("promote_current_ships", Some("sea")),
        ] {
            if spec.effects.get(effect).copied().unwrap_or(0.0) > 0.0 {
                self.promote_all_soldiers(pid, domain);
            }
        }
    }

    /// Every soldier of `pid` has the experience for its next promotion.
    /// Those of one `domain`, where the Wonder names it.
    fn promote_all_soldiers(&mut self, pid: usize, domain: Option<&str>) {
        for uid in self.player_unit_ids(pid) {
            let spec = &self.rules.units[self.units[&uid].kind];
            let of_the_domain =
                domain.is_none_or(|domain| spec.domain.as_deref().unwrap_or("land") == domain);
            if spec.class == "military" && of_the_domain {
                let unit = self.units.get_mut(&uid).unwrap();
                unit.xp = unit.xp.max(Self::promotion_threshold(unit.level));
            }
        }
    }

    // ---- buildings

    /// `building` of `city` pays, or pays no more. A Stadium pays the Ice Hockey Rinks beside
    /// it, whoever holds them, and what is kept of a city's yields goes when a plot near it is
    /// written: so the Stadium's plot is.
    pub(in crate::game) fn tell_the_rinks_beside(&mut self, city: u32, building: Name) {
        if !self.building_is_family(building, crate::name!("stadium")) {
            return;
        }
        let complex = crate::name!("entertainment_complex");
        let sites: Vec<Pos> = (self.cities[&city].districts.0.iter())
            .filter(|(district, _)| self.district_is_family(*district, complex))
            .flat_map(|(_, sites)| sites.iter().copied())
            .filter(|&site| self.is_beside_a_rink(site))
            .collect();
        for site in sites {
            self.map.tiles.get_mut(&site);
        }
    }

    /// Whether a write to `tile` that changes nothing there may be a Stadium's word to the
    /// Rinks beside it ([`Self::tell_the_rinks_beside`]).
    pub(in crate::game) fn tells_a_rink(&self, tile: &Tile) -> bool {
        let complex = crate::name!("entertainment_complex");
        let is_one = |district| self.district_is_family(district, complex);
        tile.district.is_some_and(is_one) && self.is_beside_a_rink(tile.pos)
    }

    pub(in crate::game) fn is_beside_a_rink(&self, pos: Pos) -> bool {
        let rink = Some(crate::name!("ice_hockey_rink"));
        (self.nbrs(pos).iter()).any(|beside| self.map.tiles[beside].improvement == rink)
    }

    fn complete_building(&mut self, pid: usize, cid: u32, building: Name) {
        // An old save can hold a bought building in the queue as well. That entry is
        // finished, and its one-time effects have been paid.
        if self.cities[&cid].buildings.contains(&building) {
            return;
        }
        let spec = self.rules.buildings[building].clone();
        let effect = |name: &str| spec.effects.get(name).copied().unwrap_or(0.0);
        let stands_in = |g: &Game, family: Name| {
            spec.district
                .is_some_and(|district| g.district_is_family(district, family))
        };
        let city = self.cities.get_mut(&cid).unwrap();
        city.buildings.push(building);
        city.building_eras.insert(building, self.world_era);
        if effect("reactor_accident_risk") > 0.0 {
            city.reactor_age = 0;
        }
        if effect("coastal_city_housing") > 0.0 {
            city.keepsakes.lighthouse_came_first = 0;
        }
        self.tell_the_rinks_beside(cid, building);
        self.drop_work_excluded_by(cid, building);
        self.note_dedicated_building(pid, &building, &spec);
        self.note_building_completed_moments(pid, &building);
        // `GOV_ADD_SPY_UNIT`: once, in this city, beside the capacity of `GOV_GRANT_SPY`.
        if building == "intelligence_agency" {
            self.grant_spy(pid, cid);
        }
        // The league's Foreign Ministry: `FOREIGN_MINISTRY_ENVOYS`.
        self.players[pid].envoys_free += effect("envoys") as i64;
        for _ in 0..effect("missionaries") as usize {
            self.place_new_unit("missionary", pid, self.cities[&cid].pos);
        }
        if stands_in(self, crate::name!("government_plaza")) {
            self.earn_government_legacy(pid, spec.government_tier);
            bump(&mut self.players[pid], "district_governor_titles");
            self.grant_plaza_reward(pid, cid, building);
        }
        if spec.is_wall() {
            self.raise_walls(cid, spec.outer_defense);
        }
        if let Some(district) = spec.district {
            self.emancipation_raises_a_unit(pid, cid, district);
        }
        if stands_in(self, crate::name!("entertainment_complex"))
            && self.city_district_effect(&self.cities[&cid], "free_heavy_cavalry") > 0.0
        {
            self.grant_heavy_cavalry(pid, cid);
        }
        if effect("protect_coastal_lowlands") > 0.0 {
            self.reclaim_coastal_lowlands(cid);
        }
        let faith_pct =
            self.governor_effect(pid, cid, crate::name!("building_completion_faith_pct"));
        self.players[pid].faith += spec.cost * faith_pct / 100.0;
        self.library_eureka(pid, building);
        self.expanded_completion(cid, building);
    }

    /// Add a new tier of walls to the City Center and to every district that defends itself.
    ///
    /// The pool counts the new tier already, and it is the limit: Urban Defenses hold it at
    /// 400 whatever is built.
    fn raise_walls(&mut self, cid: u32, tier: i32) {
        let city = &self.cities[&cid];
        let has_encampment = self.city_has_district_family(city, crate::name!("encampment"));
        let pool = self.city_max_wall_hp(city);
        let city = self.cities.get_mut(&cid).unwrap();
        let raised = |wall_hp: i32| (wall_hp + tier).min(pool);
        city.wall_hp = raised(city.wall_hp);
        for district in &mut city.defending_districts {
            if !district.pillaged {
                district.wall_hp = raised(district.wall_hp);
            }
        }
        if has_encampment && !city.encampment_pillaged {
            city.encampment_wall_hp = raised(city.encampment_wall_hp);
        }
    }

    /// The Flood Barrier dries the city's lowlands and repairs all that stands on them.
    fn reclaim_coastal_lowlands(&mut self, cid: u32) {
        let mut dried = Vec::new();
        for position in self.coastal_lowland_tiles(&self.cities[&cid]) {
            let tile = self.map.tiles.get_mut(&position).unwrap();
            tile.flooded = false;
            tile.pillaged = false;
            dried.extend(tile.district);
        }
        let repaired: Vec<Name> = self.cities[&cid]
            .pillaged_buildings
            .iter()
            .filter(|building| self.cities[&cid].buildings.contains(building))
            .filter(|building| {
                let home = self.rules.buildings[**building].district;
                home.is_some_and(|family| dried.iter().any(|d| self.district_is_family(*d, family)))
            })
            .copied()
            .collect();
        let city = self.cities.get_mut(&cid).unwrap();
        city.pillaged_buildings
            .retain(|building| !repaired.contains(building));
    }

    // ---- districts

    pub(in crate::game) fn complete_district(
        &mut self,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
    ) -> bool {
        // The menu leaves out a begun one that lies on flooded ground, but a city at
        // work on it when the flood came goes on and finishes it there.
        let tile = &self.map.tiles[&pos];
        let is_begun =
            (tile.district_foundation.as_ref()).is_some_and(|it| it.district == district);
        if !(tile.flooded && is_begun) && !self.district_sites(cid, district).contains(&pos) {
            return false;
        }
        let spec = self.rules.districts[district].clone();
        let effect = |name: &str| spec.effects.get(name).copied().unwrap_or(0.0);
        let kept = self.players[pid].civ == "Vietnam" && spec.specialty;
        // Its foundation's price, or today's where it never had one.
        let item = Item::District { district, pos };
        let price = self.item_cost_for_city(pid, cid, &item);
        if !self.clear_for_district(pid, district, pos, kept) {
            return false;
        }
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.district = Some(district);
        tile.district_foundation = None;
        let city = self.cities.get_mut(&cid).unwrap();
        city.districts.insert(district, pos);
        city.district_prices.retain(|(name, _)| *name != district);
        city.district_prices.push((district, price));
        if self.district_is_family(district, crate::name!("dam")) {
            self.clear_dams_that_lost_the_river(pos);
        }
        // `PER_DISTRICT_CONSTRUCTED` counts every district, not the specialty ones alone. The
        // City Center comes with the founding and never passes here.
        self.dedication_trigger(pid, "district", 1);
        if spec.specialty {
            let family = self.district_family(district);
            self.players[pid]
                .district_families_finished_now
                .push(family);
            self.compare_district_family(pid, family);
        }
        self.note_district_completed_moments(pid, &district, pos);
        let family = self.district_family(district);
        self.quest_is_met(pid, "zone_district_type", family.as_str());
        if family == crate::name!("holy_site") {
            let kept = &mut self.cities.get_mut(&cid).unwrap().keepsakes;
            kept.holy_site_came_later = i16::from(kept.came_following.is_some());
        }
        self.launch_from_dockyard(pid, &district, pos);
        if self.district_has_defenses(district) {
            let max_wall = self.city_max_wall_hp(&self.cities[&cid]);
            let walls = DefendingDistrict::healthy(district, pos, max_wall);
            self.set_defending_district_state(cid, walls);
        }
        if let Some(titles) = spec.effects.get("governor_titles") {
            let titles = *titles as i64;
            let counters = &mut self.players[pid].counters;
            *counters
                .entry("district_governor_titles".to_string())
                .or_insert(0) += titles;
        }
        self.players[pid].envoys_free += effect("envoys") as i64;
        if self.nbrs(pos).contains(&self.cities[&cid].pos) {
            self.players[pid].envoys_free += effect("envoy_if_adjacent_city_center") as i64;
        }
        if effect("unlock_apprenticeship") > 0.0 {
            self.teach_apprenticeship(pid);
        }
        self.expanded_completion(cid, district);
        self.send_convert_apostle(pid, cid, district);
        self.emancipation_raises_a_unit(pid, cid, district);
        // `MAJOR_PLAYERS_ACTIVATE_PRESERVE_CULTURE_BOMB`, `CaptureOwnedTerritory` False.
        if effect("culture_bomb") > 0.0 && self.players[pid].is_major() {
            self.culture_bomb(cid, pos, false);
        }
        if self.district_claims_land(pid, district) {
            self.culture_bomb(cid, pos, true);
        }
        let treaty = self.congress_side_on("border_control_treaty", pid);
        if treaty.is_some_and(|side| side.culture_bombs) {
            self.culture_bomb(cid, pos, true);
        }
        if effect("free_heavy_cavalry") > 0.0 {
            self.grant_heavy_cavalry(pid, cid);
        }
        self.first_district_gift(pid, cid, district, spec.specialty);
        self.put_up_start_buildings(cid, self.district_family(district));
        true
    }

    /// Whether a belief, a Great Person or a leader has this district claim the land around.
    fn district_claims_land(&self, pid: usize, district: Name) -> bool {
        let believes = |religion: &str| {
            let bomb = crate::name!("holy_site_culture_bomb");
            self.religion_belief_effect(religion, bomb) > 0.0
        };
        let warrior_monks = self.district_is_family(district, crate::name!("holy_site"))
            && self.players[pid].religion.as_deref().is_some_and(believes);
        // Mimar Sinan, for as long as the game lasts.
        let sinan = self.district_is_family(district, crate::name!("industrial_zone"))
            && self.great_person_bonus(pid, "great_person:industrial_zone_culture_bomb") > 0.0;
        warrior_monks || sinan || self.leader_claims_land_around(pid, &district)
    }

    fn teach_apprenticeship(&mut self, pid: usize) {
        let player = &mut self.players[pid];
        let learned = player.techs.insert(crate::name!("apprenticeship"));
        if player.research.as_deref() == Some("apprenticeship") {
            player.research = None;
            player.research_progress = 0.0;
        }
        if learned {
            self.apply_tree_completion(pid, true, "apprenticeship", true);
            self.share_team_technology_boost(pid, "apprenticeship");
        }
    }

    // ---- wonders and repairs

    fn complete_wonder(&mut self, pid: usize, cid: u32, wonder: Name, pos: Pos) -> bool {
        if self.wonder_built(&wonder) {
            self.give_up_a_lost_wonder(cid);
            return false;
        }
        if !self.begin_wonder(cid, wonder, pos) || !self.wonder_sites(cid, &wonder).contains(&pos) {
            return false;
        }
        let spec = self.rules.wonders[wonder].clone();
        let news = format!("completed {}", pretty(&wonder));
        self.note(pid, "Cities", news, Some(pos));
        let tile = self.map.tiles.get_mut(&pos).unwrap();
        tile.wonder_foundation = None;
        tile.wonder = Some(wonder);
        self.free_ground_of_the_beaten(wonder);
        let city = self.cities.get_mut(&cid).unwrap();
        city.wonders.insert(wonder, pos);
        self.add_historic_moment(pid, self.wonder_historic_moment(&wonder));
        self.promote_for_wonder(pid, &spec);
        self.apply_wonder_completion_effects(pid, cid, &wonder, pos, &spec);
        self.wonder_teaches_china(pid, &wonder);
        for _ in 0..WONDER_FREE_TILES {
            self.expand_borders(cid);
        }
        true
    }

    fn complete_repair(&mut self, cid: u32, repair: Name, pos: Pos) -> bool {
        let city = self.cities.get_mut(&cid).unwrap();
        if repair != "district" {
            if !city.ruined.remove(&repair) {
                city.pillaged_buildings.remove(&repair);
                city.repaid_buildings.remove(&repair);
                city.building_eras.insert(repair, self.world_era);
            }
            self.tell_the_rinks_beside(cid, repair);
            return true;
        }
        if pos == city.pos {
            // A ruined Palace stays one: no menu offers its repair.
            city.center_pillaged = false;
            return true;
        }
        self.map.tiles.get_mut(&pos).unwrap().pillaged = false;
        if let Some(mut state) = self.defending_district_state(cid, pos) {
            state.hp = 100;
            state.wall_hp = self.city_max_wall_hp(&self.cities[&cid]);
            state.pillaged = false;
            self.set_defending_district_state(cid, state);
        }
        true
    }

    // ---- projects

    fn complete_project(&mut self, pid: usize, cid: u32, item: &Item, project: Name) -> bool {
        match project.as_str() {
            "repair_outer_defenses" => return true,
            "repair_encampment" => {
                self.repair_encampment(cid);
                return true;
            }
            _ => {}
        }
        let spec = self.rules.projects[project].clone();
        let effect = |name: &str| spec.effects.get(name).copied().unwrap_or(0.0);
        if spec.resource_cost > 0.0 {
            // Paid when the project was opened. The next one of a repeatable project pays again.
            self.settle_resource_commitment(cid, item);
        }
        // Counts in a competition that CIVVIS runs. The host counts its own.
        self.score_competition_project(pid, &spec);
        if spec.repeatable {
            bump(&mut self.players[pid], &format!("project:{project}"));
            // The station draws its Power from this city, and works only while it has it: see
            // `Game::terrestrial_laser_stations_in`.
            if project == "terrestrial_laser_station" {
                bump(&mut self.players[pid], &terrestrial_laser_key(cid));
            } else if project == "lagrange_laser_station" {
                bump(&mut self.players[pid], &lagrange_laser_key(cid));
            }
        } else {
            let player = &mut self.players[pid];
            if !player.science_projects.insert(project.to_string()) {
                // Another of our cities was first.
                return true;
            }
            if project == "exoplanet_expedition" {
                player
                    .counters
                    .insert(EXPEDITION_CITY.to_string(), i64::from(cid));
            }
            self.note_project_founded_moment(pid, &project);
        }
        let awards = self.project_completion_gpp_awards(pid, &project);
        self.score_great_person_point_competition(pid, awards.values().sum());
        for (kind, points) in awards {
            let player = &mut self.players[pid];
            *player.gpp.entry(kind.clone()).or_insert(0.0) += points;
            *player.project_points.entry(kind).or_insert(0.0) += points;
        }
        for (name, amount) in &spec.effects {
            let key = format!("project_effect:{name}");
            *self.players[pid].counters.entry(key).or_insert(0) += *amount as i64;
        }
        if let Some(loyalty) = spec.effects.get("completion_loyalty") {
            let city = self.cities.get_mut(&cid).unwrap();
            city.loyalty = (city.loyalty + loyalty).min(100.0);
        }
        if effect("reactor_age_reset") > 0.0 {
            self.recommission_reactor(cid);
        }
        self.consume_project_buildings(cid, &spec);
        if let Some(plant) = Self::converted_power_plant(&project) {
            self.convert_power_plant(cid, Name::new(plant));
        }
        match project.as_str() {
            "carbon_recapture" => {
                // The total is over the whole game and may fall below zero, so that one
                // civilization can make up for the others.
                let player = &mut self.players[pid];
                player.co2_emissions -= 1_000.0 * effect("co2_recaptured");
                player.diplomatic_favor += effect("diplomatic_favor");
            }
            "cothon_capital_move" => self.move_the_palace_to(cid),
            "court_festival" => self.hold_a_court_festival(pid, &spec),
            "launch_earth_satellite" => self.show_the_world(pid),
            "launch_moon_landing" => self.moon_landing_inspires(pid),
            "exoplanet_expedition" => {
                // The best planet known on the day. A later survey does not turn the ship.
                let chosen = self.exoplanet_choice(pid).to_string();
                let player = &mut self.players[pid];
                player.exoplanet_distance = 0.0;
                player.exoplanet_target = Some(chosen);
            }
            _ => {}
        }
        true
    }

    fn repair_encampment(&mut self, cid: u32) {
        let max_wall = self.city_max_wall_hp(&self.cities[&cid]);
        let city = self.cities.get_mut(&cid).unwrap();
        city.encampment_hp = 100;
        city.encampment_wall_hp = max_wall;
        city.encampment_pillaged = false;
        let position =
            self.city_district_family_position(&self.cities[&cid], crate::name!("encampment"));
        if let Some(tile) = position.and_then(|pos| self.map.tiles.get_mut(&pos)) {
            tile.pillaged = false;
        }
    }

    /// Take out the buildings that the project uses up.
    fn consume_project_buildings(&mut self, cid: u32, spec: &crate::rules::ProjectSpec) {
        let used_up = |building: &Name| {
            let mut families = spec.consumes_buildings.iter();
            families.any(|family| self.building_is_family(*building, Name::new(family)))
        };
        let buildings = self.cities[&cid].buildings.iter().copied();
        let consumed: Vec<Name> = buildings.filter(used_up).collect();
        if consumed.is_empty() {
            return;
        }
        let nuclear = crate::name!("nuclear_power_plant");
        let reactor = consumed
            .iter()
            .any(|b| self.building_is_family(*b, nuclear));
        let city = self.cities.get_mut(&cid).unwrap();
        remove_buildings(city, |building| consumed.contains(building));
        if reactor {
            city.reactor_age = 0;
        }
    }

    fn convert_power_plant(&mut self, cid: u32, plant: Name) {
        let city = self.cities.get_mut(&cid).unwrap();
        remove_buildings(city, |building| POWER_PLANTS.contains(&building.as_str()));
        city.buildings.push(plant);
        city.building_eras.insert(plant, self.world_era);
        city.reactor_age = 0;
    }

    /// The Moon Landing pays the ruleset's multiple of current Science as Culture.
    fn moon_landing_inspires(&mut self, pid: usize) {
        let cities = self.player_city_ids(pid).into_iter();
        let science: f64 = cities.map(|city| self.city_yields(city).science).sum();
        self.study_with_culture(
            pid,
            self.rules.parameters.moon_landing_culture_multiplier * science,
        );
    }

    fn complete_product(&mut self, pid: usize, cid: u32, product: Name) -> bool {
        // Two cities can race for the last slot. The loser's Product waits, paid for, until a
        // Stock Exchange or a Seaport has room.
        let Some(target) = self.product_slot_city(pid, cid) else {
            return false;
        };
        if self.world_product_count(&product) >= 5 {
            return true;
        }
        let city = self.cities.get_mut(&target).unwrap();
        city.products.push(product.to_string());
        bump(&mut self.players[pid], "products");
        true
    }
}
