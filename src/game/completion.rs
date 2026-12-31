//! Completion: what happens when a city finishes what it was building.
//!
//! `complete_item`, one method for each kind of item, is in
//! `completion/items.rs`, and `complete_item_and_collect_upkeep` goes
//! around it. Here are a wonder's completion effects
//! (`apply_wonder_completion_effects`); the effects a training district
//! has on a unit it trains, the heavy cavalry a completion can grant, and
//! placing a new unit on the map (`place_new_unit`).
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;
use crate::shared_sort::SharedSort;

mod foreseen;
mod items;
pub(super) mod training;

#[cfg(test)]
mod excluded_work_tests;
#[cfg(test)]
mod foreseen_tests;
#[cfg(test)]
mod training_tests;
#[cfg(test)]
mod unit_class_tests;

/// Whom the training buildings teach: the unit classes that carry
/// `ABILITY_BARRACKS_TRAINED_UNIT_XP`, or `ABILITY_STABLE_TRAINED_UNIT_XP` and
/// the Ordu's. The Armory's and the Military Academy's carry both lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrainingClass {
    /// Melee, anti-cavalry and ranged.
    Foot,
    /// Light and heavy cavalry, and siege.
    HorseOrSiege,
}

impl TrainingClass {
    fn of(kind: Name, spec: &crate::rules::UnitSpec) -> Option<Self> {
        if spec.class != "military" || spec.domain.is_some() {
            return None;
        }
        match kind.as_str() {
            // `CLASS_RANGED` or `CLASS_MELEE` beside the class they promote in.
            "ranger" | "warakaq" | "nihang" => return Some(Self::Foot),
            // `CLASS_MONGOLIAN_KESHIG` is on the Ordu's list alone.
            "keshig" => return Some(Self::HorseOrSiege),
            // It carries no class that is taught.
            "war_cart" => return None,
            _ => {}
        }
        match spec.promotion_class.as_str() {
            // `CLASS_RANGED_CAVALRY` is on none of the lists.
            "ranged" if spec.cavalry => None,
            "melee" | "anti_cavalry" | "ranged" => Some(Self::Foot),
            "light_cavalry" | "heavy_cavalry" | "siege" => Some(Self::HorseOrSiege),
            _ => None,
        }
    }
}

/// `WONDER_FREE_TILES_UPON_COMPLETION`.
pub(in crate::game) const WONDER_FREE_TILES: usize = 2;

impl Game {
    pub(super) fn apply_wonder_completion_effects(
        &mut self,
        pid: usize,
        cid: u32,
        wonder: &str,
        position: Pos,
        spec: &crate::rules::WonderSpec,
    ) {
        self.note_wonder_slots(pid, Name::new(wonder));
        let effect = |name: &str| spec.effects.get(name).copied().unwrap_or(0.0);
        self.players[pid].envoys_free += effect("envoys") as i64;
        self.players[pid].dvp += effect("diplomatic_victory_points") as i64;
        self.tally_dvp(pid, "wonder", effect("diplomatic_victory_points") as i64);
        *self.players[pid]
            .counters
            .entry("district_governor_titles".to_string())
            .or_insert(0) += effect("governor_titles") as i64;

        // Apadana includes itself and triggers for each later wonder in the
        // same city, so evaluate it after the new wonder has been inserted.
        if self.cities[&cid]
            .wonders
            .contains_key(&crate::name!("apadana"))
        {
            self.players[pid].envoys_free += self.rules.wonders["apadana"]
                .effects
                .get("envoys_per_wonder")
                .copied()
                .unwrap_or(0.0) as i64;
        }

        let population = effect("empire_population") as i32;
        if population > 0 {
            for city_id in self.player_city_ids(pid) {
                self.increase_city_population(city_id, population);
            }
        }
        let treasury_pct = effect("treasury_gold_pct");
        if treasury_pct != 0.0 {
            self.players[pid].gold *= 1.0 + treasury_pct / 100.0;
        }
        if effect("free_great_prophet") > 0.0 {
            if self.great_person_class_earnable(pid, "prophet") {
                self.grant_great_prophet(pid);
            }
            // `STONEHENGE_ALTERNATE_GRANT_APOSTLE`, for whoever can earn no
            // Prophet any more, the one just received included.
            let has_a_religion = self.players[pid].religion.is_some()
                || self.city_religion(&self.cities[&cid]).is_some();
            if has_a_religion && !self.great_person_class_earnable(pid, "prophet") {
                let center = self.cities[&cid].pos;
                self.place_new_unit("apostle", pid, center);
            }
        }
        if effect("ancient_classical_tech_boosts") > 0.0 {
            let boosts: Vec<Name> = self
                .rules
                .techs
                .iter()
                .filter(|(node, tech)| {
                    tech.era <= 1
                        && !self.players[pid].techs.contains(*node)
                        && !self.players[pid].boosted_techs.contains(*node)
                })
                .map(|(node, _)| *node)
                .collect();
            for node in boosts {
                self.grant_eureka(pid, node);
            }
        }
        self.complete_random_nodes(pid, effect("free_random_techs") as usize, true);
        self.complete_random_nodes(pid, effect("free_random_civics") as usize, false);
        if effect("free_atomic_civic_boosts") > 0.0 {
            let candidates: Vec<Name> = self
                .rules
                .civics
                .iter()
                .filter(|(node, civic)| {
                    civic.era == 6
                        && !self.players[pid].civics.contains(*node)
                        && !self.players[pid].boosted_civics.contains(*node)
                })
                .map(|(node, _)| *node)
                .collect();
            if !candidates.is_empty() {
                let node = candidates[self.rng.below(candidates.len())];
                self.grant_civic_inspiration(pid, node);
            }
        }

        let city_pos = self.cities[&cid].pos;
        for (unit, key) in [
            ("builder", "free_builder"),
            ("trader", "free_trader"),
            ("apostle", "apostles"),
            ("guru", "gurus"),
            ("archer", "free_archers"),
            ("spearman", "free_spearmen"),
            ("battering_ram", "free_battering_rams"),
            ("warrior_monk", "free_warrior_monks"),
            ("rock_band", "free_rock_bands"),
        ] {
            // "Warrior Monks can only be received if player has founded a religion
            // or if there is a majority religion for this player or city."
            if unit == "warrior_monk" && self.faith_of_new_monks(pid, city_pos).is_none() {
                continue;
            }
            for _ in 0..effect(key) as usize {
                self.place_new_unit(unit, pid, city_pos);
            }
        }
        self.apply_wonder_granted_promotions(pid, spec);
        for _ in 0..effect("relics") as usize {
            self.grant_great_work(pid, "relic", self.world_era, wonder);
        }

        if effect("free_adjacent_canals") > 0.0 {
            self.open_canals_beside(position);
        }

        if effect("bridge_passage") > 0.0 {
            self.map.tiles.get_mut(&position).unwrap().build_road(4);
            let neighbors = self.nbrs(position);
            let land_sides: Vec<usize> = neighbors
                .iter()
                .enumerate()
                .filter(|(_, neighbor)| {
                    self.map
                        .get(**neighbor)
                        .is_some_and(|tile| !self.rules.is_water(tile))
                })
                .map(|(index, _)| index)
                .collect();
            if let Some((left, right)) = land_sides.iter().find_map(|left| {
                land_sides
                    .iter()
                    .find(|right| (*left as i32 - **right as i32).abs() == 3)
                    .map(|right| (*left, *right))
            }) {
                self.map
                    .tiles
                    .get_mut(&neighbors[left])
                    .unwrap()
                    .build_road(4);
                self.map
                    .tiles
                    .get_mut(&neighbors[right])
                    .unwrap()
                    .build_road(4);
            }
        }

        if effect("free_foreign_continent_city_center_building") > 0.0 {
            let targets: Vec<u32> = self
                .player_city_ids(pid)
                .into_iter()
                .filter(|city_id| self.on_foreign_continent(pid, self.cities[city_id].pos))
                .collect();
            for city_id in targets {
                let mut candidates: Vec<Name> = self
                    .rules
                    .buildings
                    .iter()
                    .filter(|(_, building)| {
                        building.buildable
                            && building.district.is_some_and(|district| {
                                self.district_is_family(district, crate::name!("city_center"))
                            })
                    })
                    .filter(|(building, _)| {
                        self.can_produce(
                            pid,
                            city_id,
                            &Item::Building {
                                building: **building,
                            },
                        )
                    })
                    .map(|(building, _)| *building)
                    .collect();
                candidates.sort_by_shared(|a, b| {
                    self.rules.buildings[a]
                        .cost
                        .partial_cmp(&self.rules.buildings[b].cost)
                        .unwrap()
                        .then(a.cmp(b))
                });
                if let Some(building) = candidates.first() {
                    let city = self.cities.get_mut(&city_id).unwrap();
                    city.buildings.push(Name::new(building));
                    city.building_eras
                        .insert(Name::new(building), self.world_era);
                    self.note_building_completed_moments(pid, building);
                }
            }
        }
        if self.players[pid].dvp >= DIPLOMATIC_VICTORY_POINTS {
            self.set_winner(pid, "diplomatic");
        }
    }

    /// Take out of `cid`'s queue every building that `built`, which now stands
    /// there, rules out: a Barracks once a Stable is bought, or one religion's
    /// worship building once another's is. What was spent on it is lost, and
    /// the next item goes on from its own banked Production.
    fn drop_work_excluded_by(&mut self, cid: u32, built: Name) {
        let houses_worship = self.is_worship_house(built);
        let excluded: Vec<Item> = self.cities[&cid]
            .queue
            .iter()
            .filter(|item| match item {
                Item::Building { building } => {
                    self.rules.buildings.get(building).is_some_and(|spec| {
                        (houses_worship && spec.worship_belief.is_some() && *building != built)
                            || spec
                                .excludes
                                .iter()
                                .any(|other| self.building_is_family(built, *other))
                    })
                }
                _ => false,
            })
            .cloned()
            .collect();
        if excluded.is_empty() {
            return;
        }
        let city = self.cities.get_mut(&cid).unwrap();
        let active = city
            .queue
            .first()
            .is_some_and(|item| excluded.contains(item));
        city.queue.retain(|item| !excluded.contains(item));
        for item in &excluded {
            city.production_progress
                .remove(&Self::item_progress_key(item));
        }
        if active {
            city.production = match city.queue.first().cloned() {
                Some(next) => Self::take_saved_item_progress(city, &next),
                None => 0.0,
            };
        }
    }

    /// Complete an item and report any already-processed cities whose
    /// infrastructure upkeep changed as an empire-wide side effect. Ordinary
    /// items are local; only a wonder needs the defensive before/after census.
    pub(super) fn complete_item_and_collect_upkeep(
        &mut self,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> (bool, Vec<(u32, f64)>) {
        let before = matches!(item, Item::Wonder { .. }).then(|| self.city_upkeep_snapshot(pid));
        let completed = self.complete_item(pid, cid, item);
        let Some(before) = before else {
            return (completed, Vec::new());
        };
        if !completed {
            return (false, Vec::new());
        }
        let after = self.city_upkeep_snapshot(pid);
        let changed = after
            .into_iter()
            .filter_map(|(city_id, upkeep)| {
                (before.get(&city_id).copied() != Some(upkeep)).then_some((city_id, upkeep))
            })
            .collect();
        (true, changed)
    }

    /// People of the Steppe grants one extra trained light cavalry or Saka, a
    /// Corps or an Army of them too. The Saka uses the ranged class. Call only
    /// for ordinary training, not for purchases, upgrades or a unit already in
    /// the field.
    pub(crate) fn has_scythian_training_copy(&self, pid: usize, unit: Name) -> bool {
        self.owns_civ_unique(pid, "Scythia")
            && (unit == "saka_horse_archer"
                || self.rules.units[&unit].promotion_class == "light_cavalry")
    }

    /// A loss frees a slot but does not reset the production price. On an
    /// older save or a board without a lifetime count, surviving agents
    /// give a lower bound. An exported city price still takes precedence.
    pub(super) fn previous_spies(&self, pid: usize) -> i64 {
        self.players[pid]
            .counters
            .get("trained:spy")
            .copied()
            .unwrap_or_else(|| {
                if self.host_observed.is_empty() {
                    self.spies.values().filter(|spy| spy.owner == pid).count() as i64
                } else {
                    self.spy_agents(pid) as i64
                }
            })
    }

    pub(super) fn grant_spy(&mut self, pid: usize, cid: u32) {
        // Catherine's "start as Agents with a free promotion".
        let level = i64::from(self.has_flying_squadron(pid));
        let copies = self.previous_spies(pid) + 1;
        self.players[pid]
            .counters
            .insert("trained:spy".into(), copies);
        let id = self.next_id;
        self.next_id += 1;
        self.spies.insert(
            id,
            Spy {
                id,
                owner: pid,
                level,
                promotions: BTreeSet::new(),
                city: Some(cid),
                ready_turn: self.turn,
                mission: None,
                sources_city: None,
                sources_until: 0,
                captured_by: None,
            },
        );
    }

    /// The Venetian Arsenal's second ship. `VENETIAN_ARSENAL_EXTRANAVALMELEE`,
    /// `_EXTRANAVALRANGED` and `_EXTRANAVALCARRIER` name class tags, and a raider
    /// carries `CLASS_NAVAL_RANGED` with its own: that is every ship.
    pub(in crate::game) fn arsenal_copies(&self, pid: usize, unit: Name) -> bool {
        self.rules.units[unit].domain.as_deref() == Some("sea")
            && self.empire_wonder_effect(pid, crate::name!("duplicate_naval_units")) > 0.0
    }

    /// `EFFECT_GRANT_YIELD_PER_UNIT_COST`: a share of what a unit that is not a
    /// civilian cost. The Basilikoi Paides pays 25% as Science in its city, and
    /// Ambiorix (`TRAIT_GRANT_CULTURE_UNIT_TRAINED`) 20% as Culture in all of
    /// his, in the league with Bronze Working. The cost is a single unit's at this game
    /// speed, for a Corps or an Army as well.
    fn pay_for_a_trained_unit(&mut self, pid: usize, cid: u32, unit: Name) {
        let science_pct = self.city_building_effect(
            &self.cities[&cid],
            crate::name!("science_per_unit_cost_pct"),
        );
        let waits = self
            .rules
            .abilities
            .trait_grant_culture_unit_trained_bronze_working
            > 0.0
            && !self.players[pid]
                .techs
                .contains(&crate::name!("bronze_working"));
        let culture_pct = if !waits && self.led_by_default(pid, "Gaul", "LEADER_AMBIORIX") {
            20.0
        } else {
            0.0
        };
        // `BBG_INITIATION_RITES_FAITH_YIELD_MODIFIER`, a pantheon of the league's.
        let faith_pct = self.pantheon_effect(pid, crate::name!("unit_production_faith_pct"));
        if science_pct > 0.0 || culture_pct > 0.0 || faith_pct > 0.0 {
            let cost = self.item_cost(&Item::Unit { unit });
            let player = &mut self.players[pid];
            player.faith += cost * faith_pct / 100.0;
            player.research_overflow += cost * science_pct / 100.0;
            player.civic_overflow += cost * culture_pct / 100.0;
        }
    }

    pub(super) fn apply_training_district_effects(&mut self, cid: u32, uid: u32) {
        let spec = self.rules.units[self.units[&uid].kind].clone();
        if spec.domain.as_deref() == Some("sea") {
            let movement = self.city_district_effect(&self.cities[&cid], "naval_movement");
            self.units.get_mut(&uid).unwrap().bonus_moves += movement;
        }
        let city = &self.cities[&cid];
        let schooling = TrainingClass::of(self.units[&uid].kind, &spec);
        let mut xp_pct = match schooling {
            Some(TrainingClass::Foot) => {
                self.city_building_effect(city, crate::name!("melee_anti_cavalry_ranged_xp_pct"))
            }
            Some(TrainingClass::HorseOrSiege) => {
                self.city_building_effect(city, crate::name!("cavalry_siege_xp_pct"))
            }
            None => 0.0,
        };
        if spec.domain.as_deref() == Some("air") {
            xp_pct += self.city_building_effect(city, crate::name!("air_unit_xp_pct"));
        }
        if spec.domain.as_deref() == Some("sea") && spec.class == "military" {
            xp_pct += self.city_building_effect(city, crate::name!("naval_unit_xp_pct"));
        }
        // `CLASS_SIEGE` and `CLASS_HETAIROI` are on the Basilikoi Paides' list
        // beside the Barracks' three.
        if spec.siege || self.units[&uid].kind == "hetairoi" {
            xp_pct += self.city_building_effect(city, crate::name!("hetairoi_siege_xp_pct"));
        }
        // The Armory and the Military Academy teach both classes and nobody else.
        if schooling.is_some() {
            xp_pct += self.city_building_effect(city, crate::name!("all_land_unit_xp_pct"));
        }
        xp_pct += self.toqui_experience_pct(city, &spec);
        let cavalry_movement = if spec.cavalry {
            self.city_building_effect(city, crate::name!("cavalry_movement"))
        } else {
            0.0
        };
        let patron_saint = matches!(self.units[&uid].kind.as_str(), "apostle" | "warrior_monk")
            && self.governor_effect(city.owner, cid, crate::name!("apostle_extra_promotion")) > 0.0;
        let embrasure_promotion = spec.class == "military"
            && !spec.promotion_class.is_empty()
            && self.governor_effect(city.owner, cid, crate::name!("military_free_promotion")) > 0.0;
        // ALLIANCE_FREE_UNIT_UPGRADE is named for something it does not do. Its
        // collection is COLLECTION_ALLIANCE_TRAINED_UNITS and its effect is
        // ADJUST_UNIT_GRANT_EXPERIENCE at -1 -- the same amount every row named
        // FREE_PROMOTION carries, and the same one the Terracotta Army uses. A
        // Level 3 Military Alliance trains its units already promoted.
        let allied_promotion = spec.class == "military"
            && !spec.promotion_class.is_empty()
            && self.alliance_partner(city.owner, "military", 3).is_some();
        let dzong_promotion =
            matches!(spec.domain.as_deref(), None | Some("land")) && self.trains_at_dzong(city);
        let unit = self.units.get_mut(&uid).unwrap();
        if spec.earns_xp {
            unit.xp_bonus_pct += xp_pct;
        }
        if spec.earns_xp && (embrasure_promotion || allied_promotion || dzong_promotion) {
            // A free promotion is represented by exactly enough XP to expose
            // the first promotion choice. max() prevents free-promotion
            // effects from stacking with one another.
            unit.xp = unit.xp.max(Self::promotion_threshold(unit.level));
        }
        unit.bonus_moves += cavalry_movement;
        unit.extra_first_promotion |= patron_saint;
    }

    /// Hammurabi's Ninu Ilu Sirum. The first district of each specialty brings
    /// the cheapest building it can hold now; the Government Plaza and every
    /// other kind bring an Envoy the first time
    /// (`TRAIT_FREE_BUILDING_WHEN_DISTRICT_MADE` and its three siblings).
    fn first_district_gift(&mut self, pid: usize, cid: u32, district: Name, specialty: bool) {
        if !self.has_ability(pid, "enuma_anu_enlil") {
            return;
        }
        let family = self.district_family(district);
        let given = &mut self.players[pid].counters;
        if given
            .insert(format!("first_district:{family}"), 1)
            .is_some()
        {
            return;
        }
        // A board rebuilt from the host has no record of the ones before it.
        let held = self.cities.with_ids_for_owner(pid, |cities| {
            cities
                .iter()
                .flat_map(|city| self.cities[city].districts.keys())
                .filter(|&&built| self.district_family(built) == family)
                .count()
        });
        if held > 1 {
            return;
        }
        if !specialty || family == crate::name!("government_plaza") {
            // BBG removed `TRAIT_FREE_ENVOY_WHEN_DISTRICT_MADE`.
            if !self.base_ruleset.uses_bbg() {
                self.players[pid].envoys_free += 1;
            }
            return;
        }
        if let Some(item) = self.cheapest_building_in(pid, cid, family) {
            self.complete_item(pid, cid, &item);
        }
    }

    /// Use the city's production menu so a grant respects prerequisites,
    /// civilization replacements and buildings that already stand.
    pub(super) fn cheapest_building_in(&self, pid: usize, cid: u32, family: Name) -> Option<Item> {
        let mut choices: Vec<(f64, Name)> = self
            .rules
            .buildings
            .iter()
            .filter(|(_, spec)| {
                spec.district
                    .is_some_and(|host| self.district_family(host) == family)
            })
            .map(|(name, spec)| (spec.cost, Name::new(name)))
            .collect();
        choices.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        choices.into_iter().find_map(|(_, building)| {
            let item = Item::Building { building };
            self.can_produce(pid, cid, &item).then_some(item)
        })
    }

    /// `BBG_BABYLON_FREE_EUREKA_LIBRARY`: a random Eureka from each Library.
    pub(super) fn library_eureka(&mut self, pid: usize, building: Name) {
        if self.base_ruleset.uses_bbg()
            && building == crate::name!("library")
            && self.has_ability(pid, "enuma_anu_enlil")
        {
            self.grant_random_boosts(pid, 1, true);
        }
    }

    /// The unit a Hippodrome or a building in one brings. It needs no strategic
    /// resource to maintain (`ABILITY_FREE_RESOURCE_MAITENANCE_HIPPODROME`).
    pub(super) fn grant_heavy_cavalry(&mut self, pid: usize, cid: u32) {
        let mut candidates: Vec<Name> = self
            .rules
            .units
            .iter()
            .filter(|(_, spec)| spec.promotion_class == "heavy_cavalry")
            .filter(|(_, spec)| self.unlocked(pid, &spec.tech, &spec.civic))
            .filter(|(name, _)| self.player_unit_replacement(pid, name) == **name)
            .filter(|(_, spec)| {
                spec.unique_to
                    .as_deref()
                    .is_none_or(|civilization| self.owns_civ_unique(pid, civilization))
            })
            .map(|(name, _)| *name)
            .collect();
        candidates.sort_by_shared(|a, b| {
            self.rules.units[b]
                .cost
                .partial_cmp(&self.rules.units[a].cost)
                .unwrap()
                .then(a.cmp(b))
        });
        if let Some(kind) = candidates.first() {
            if let Some(unit) = self.place_new_unit(kind, pid, self.cities[&cid].pos) {
                self.apply_training_district_effects(cid, unit);
                if let Some(unit) = self.units.get_mut(&unit) {
                    unit.free_upkeep = true;
                }
            }
        }
    }

    /// The base a new aircraft of `owner`'s takes at `pos`: the city's Aerodrome, a tile beside
    /// it that takes aircraft, and the City Center last.
    pub(in crate::game) fn new_aircraft_base(&self, owner: usize, pos: Pos) -> Option<Pos> {
        let mut bases = Vec::new();
        if let Some(city_id) = self.city_at(pos) {
            let city = &self.cities[&city_id];
            bases.extend(city.districts.iter().filter_map(|(district, position)| {
                (self.district_is_family(district, crate::name!("aerodrome"))
                    && self.district_is_active(city, district, *position))
                .then_some(*position)
            }));
        }
        bases.push(pos);
        bases.extend(self.nbrs(pos));
        bases.sort();
        bases.dedup();
        bases.sort_by_key_shared(|base| usize::from(*base == pos));
        bases
            .into_iter()
            .find(|base| self.can_air_base_at(owner, *base, None))
    }

    /// Put a new unit at `pos`, or beside it if somebody is in its way. A ship given to a
    /// coastal or a Harbor city lies where that city launches its own. A preacher given to a
    /// city is of its religion, though he had to stand beside it.
    pub(super) fn place_new_unit(&mut self, kind: &str, owner: usize, pos: Pos) -> Option<u32> {
        let spec = self.rules.units[kind].clone();
        if spec.domain.as_deref() == Some("air") {
            let base = self.new_aircraft_base(owner, pos)?;
            return Some(self.spawn_unit(kind, owner, base));
        }
        if spec.domain.as_deref() == Some("sea") {
            if let Some(city) = self
                .city_at(pos)
                .filter(|city| self.cities[city].owner == owner)
            {
                return self.place_city_unit(city, Name::new(kind));
            }
        }
        let given = self.start_near(Name::new(kind), owner, &[pos])?;
        self.count_a_unit_given_to_a_city(kind, owner, pos);
        if spec.class == "religious" {
            let city = self.city_at(pos).map(|city| &self.cities[&city]);
            if let Some(city) = city.filter(|city| city.owner == owner) {
                let cid = city.id;
                if let Some(faith) = self.city_religion(city).map(str::to_owned) {
                    self.units.get_mut(&given).unwrap().religion = Some(faith);
                }
                // League Mosque and Meenakshi grants can arrive beside an
                // occupied center. The source city still supplies the charges.
                if self.base_ruleset.uses_bbg() && self.units[&given].pos != pos {
                    self.give_spread_charges_of(cid, given);
                }
            }
        }
        Some(given)
    }

    /// A unit that appears in its owner's city makes the next of its kind
    /// dearer, though nobody trained it. One captured in the field does not.
    fn count_a_unit_given_to_a_city(&mut self, kind: &str, owner: usize, pos: Pos) {
        let in_a_city = self
            .city_at(pos)
            .is_some_and(|city| self.cities[&city].owner == owner);
        if in_a_city && self.rules.units[kind].cost_per_copy > 0.0 {
            bump(&mut self.players[owner], &format!("given:{kind}"));
        }
    }
}
