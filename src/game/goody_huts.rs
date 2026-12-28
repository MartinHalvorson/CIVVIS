//! Goody huts: tribal villages and meteor sites, and what a unit finds in
//! one.
//!
//! Entering a hut (`maybe_goody_hut`), rolling the reward category and the
//! reward within it (`roll_goody_reward`, `roll_category_reward`), and
//! granting it (`grant_goody_reward`). A Meteor Shower (`meteor_falls`) leaves
//! a site of its own for the first unit in.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

/// Technologies and civics with no row in the shipped `Boosts` table: nothing
/// in the game can give a Eureka or an Inspiration for them.
const NEVER_BOOSTED: [&str; 12] = [
    "animal_husbandry",
    "code_of_laws",
    "cultural_hegemony",
    "exodus_imperative",
    "future_civic",
    "future_tech",
    "global_warming_mitigation",
    "ideology",
    "information_warfare",
    "mining",
    "pottery",
    "smart_power_doctrine",
];

/// What each kind of village reward weighs until the player has had one: the
/// game's first villages are rolled out of 5,600 for the seven kinds.
const VILLAGE_KIND_WEIGHT: i64 = 800;

/// What a kind weighs that the player has `had` so many times: half as much
/// each time, kept in 256ths and never below 1, and rounded at the end.
fn weight_of_a_kind(had: i64) -> i64 {
    let halved = (VILLAGE_KIND_WEIGHT * 256) >> had.clamp(0, 62);
    (halved.max(256) + 128) / 256
}

impl Game {
    /// Tribal village rewards on entering a goody-hut tile: the shipped
    /// seven-category table (data/goody_huts.json), rolled the way the game
    /// rolls it: a kind of reward, then a weighted reward of that kind among
    /// the ones currently eligible (`roll_goody_reward`).
    pub(super) fn maybe_goody_hut(&mut self, uid: u32) {
        if let Some(pos) = self.units.get(&uid).map(|unit| unit.pos) {
            self.claim_village(uid, pos);
        }
    }

    /// `uid` takes the village or the meteor at `pos`: where it stands, or where a ship
    /// has gone ashore on a Coastal Raid.
    pub(super) fn claim_village(&mut self, uid: u32, pos: Pos) {
        let owner = self.units[&uid].owner;
        if self.players[owner].is_barbarian {
            return;
        }
        let hut = self.map.get(pos).and_then(|t| t.improvement);
        match hut.as_deref() {
            Some("goody_hut") => {
                self.map.tiles.get_mut(&pos).unwrap().improvement = None;
                // The historic-moment counter cannot serve as the claim
                // tally: the Moment is era-gated to the Ancient world era,
                // so a village popped later would vanish from any census.
                *self.players[owner]
                    .counters
                    .entry("goody_huts_claimed".to_string())
                    .or_insert(0) += 1;
                self.leave_in_the_ground(pos, owner, None);
                self.award_village_xp(uid);
                self.roll_goody_reward(owner, Some(uid), pos);
                self.add_historic_moment(owner, "MOMENT_GOODY_HUT_TRIGGERED");
            }
            Some("meteor_goody") => {
                // Existing sites can still be claimed under BBG. Its
                // METEOR_GOODIES table delays cavalry and adds two Eurekas.
                self.map.tiles.get_mut(&pos).unwrap().improvement = None;
                *self.players[owner]
                    .counters
                    .entry("meteor_goodies_claimed".to_string())
                    .or_insert(0) += 1;
                self.roll_category_reward(owner, Some(uid), pos, "meteor_goodies");
            }
            _ => {}
        }
    }

    /// `finder` is the unit that walked in, or `None` when borders took the
    /// village (see `swallowed_sites`).
    ///
    /// The game logs both rolls ("Choosing a Goody Hut Type", then "Choosing a
    /// Sub Type"). A kind of reward weighs half as much each time this player
    /// has had it before, and a kind with nothing to give today is left out.
    pub(super) fn roll_goody_reward(&mut self, owner: usize, finder: Option<u32>, pos: Pos) {
        let kinds = self.village_kinds(owner, finder);
        let total: i64 = kinds.iter().map(|(_, weight)| weight).sum();
        if total == 0 {
            return;
        }
        let mut roll = self.rng.below(total as usize) as i64;
        for (kind, weight) in kinds {
            roll -= weight;
            if roll < 0 {
                if self.roll_category_reward(owner, finder, pos, &kind) {
                    *self.players[owner]
                        .counters
                        .entry(format!("village:{kind}"))
                        .or_insert(0) += 1;
                }
                return;
            }
        }
    }

    /// The kinds of reward a village can give `owner` now, with their weights.
    /// The meteor's table is a separate goody type popped by its own site.
    fn village_kinds(&self, owner: usize, finder: Option<u32>) -> Vec<(Name, i64)> {
        self.rules
            .goody_huts
            .keys()
            .filter(|kind| kind.as_str() != "meteor_goodies")
            .filter(|kind| !self.village_rewards(owner, finder, kind).is_empty())
            .map(|kind| {
                let had = self.players[owner]
                    .counters
                    .get(&format!("village:{kind}"))
                    .copied()
                    .unwrap_or(0);
                (*kind, weight_of_a_kind(had))
            })
            .collect()
    }

    /// The rewards of one kind that `owner` can be given now, with their
    /// weights: none of a city-gated kind before the first city.
    fn village_rewards(
        &self,
        owner: usize,
        finder: Option<u32>,
        category: &str,
    ) -> Vec<(String, i64)> {
        let has_city = self.cities.values().any(|c| c.owner == owner);
        // The shipped `Turn` is for Standard speed and shrinks with the cost
        // of everything else: over 600 live Online games, 52 of these rewards
        // came before their full turn and none before half of it.
        let turn = f64::from(self.turn);
        let opened = |min_turn: u32| turn >= self.game_speed.scale(f64::from(min_turn));
        let Some(rewards) = self.rules.goody_huts.get(category) else {
            return Vec::new();
        };
        rewards
            .iter()
            .filter(|(_, reward)| {
                reward.weight > 0
                    && opened(reward.min_turn)
                    && (!reward.requires_city || has_city)
                    && (!reward.requires_unit || finder.is_some())
                    && reward
                        .reward
                        .keys()
                        .all(|gift| self.village_gift_is_of_use(owner, finder, gift))
            })
            .map(|(name, reward)| (name.clone(), reward.weight))
            .collect()
    }

    /// What the game asks before a gift is in the draw at all.
    fn village_gift_is_of_use(&self, owner: usize, finder: Option<u32>, gift: &str) -> bool {
        match gift {
            // `Heal` is 4: a quarter of its health must be gone.
            "heal" => finder
                .and_then(|finder| self.units.get(&finder))
                .is_some_and(|unit| unit.hp <= 75),
            "experience" => finder.is_some_and(|finder| self.has_a_promotion_to_earn(finder)),
            // A Trader who waits for a route takes no place.
            "unit:trader" => self.active_routes(owner) < self.trade_capacity(owner),
            "relic" => self.can_house_additional_great_work(owner, "relic"),
            // `GoodyHutSubTypes_XP2.CityState` and `.StrategicResources`.
            "envoy" => (0..self.players.len()).any(|minor| self.has_met_city_state(owner, minor)),
            "strategic_resources" => self.strategics_with_room(owner).next().is_some(),
            _ => true,
        }
    }

    /// The strategic resources that `owner` sees and has room for.
    fn strategics_with_room(
        &self,
        owner: usize,
    ) -> impl Iterator<Item = (Name, &crate::rules::ResourceSpec)> + '_ {
        let capacity = self.strategic_stockpile_capacity(owner);
        let resources = self.rules.resources.iter();
        resources
            .filter(|(_, spec)| spec.class == "strategic")
            .filter(move |(&name, _)| {
                self.resource_visible_to(owner, name)
                    && self.strategic_stockpile(owner, name) < capacity
            })
            .map(|(&name, spec)| (name, spec))
    }

    /// One weighted roll inside a single goody category; false when
    /// nothing is currently eligible.
    fn roll_category_reward(
        &mut self,
        owner: usize,
        finder: Option<u32>,
        pos: Pos,
        category: &str,
    ) -> bool {
        let eligible = self.village_rewards(owner, finder, category);
        let total: i64 = eligible.iter().map(|(_, weight)| weight).sum();
        if total == 0 {
            return false;
        }
        let mut roll = self.rng.below(total as usize) as i64;
        for (name, weight) in eligible {
            roll -= weight;
            if roll < 0 {
                let reward = self.rules.goody_huts[category][&name].reward.clone();
                self.grant_goody_reward(owner, finder, pos, &reward);
                return true;
            }
        }
        false
    }

    /// The Eurekas (technologies) or Inspirations (civics) a village teaches.
    ///
    /// `EFFECT_ADJUST_PLAYER_RANDOM_*_BOOST_GOODY_HUT` belongs to villages and
    /// to Macedon's conquests, and the Great Library draws alike. Each one
    /// falls in the earliest era that still has a boost to give, whether or
    /// not the node can be researched yet. Over 600 live games, 358 of the 431
    /// boosts seen right after a village did; most of the rest are what
    /// ordinary play earns in the same moments.
    pub(super) fn grant_earliest_boosts(&mut self, pid: usize, n: usize, techs: bool) {
        for _ in 0..n {
            let p = &self.players[pid];
            let (tree, learned, boosted) = if techs {
                (&self.rules.techs, &p.techs, &p.boosted_techs)
            } else {
                (&self.rules.civics, &p.civics, &p.boosted_civics)
            };
            let left: Vec<(usize, Name)> = tree
                .iter()
                .filter(|(name, _)| {
                    !learned.contains(*name)
                        && !boosted.contains(*name)
                        && !NEVER_BOOSTED.contains(&name.as_str())
                })
                .map(|(name, node)| (node.era, *name))
                .collect();
            let Some(earliest) = left.iter().map(|(era, _)| *era).min() else {
                return;
            };
            let candidates: Vec<Name> = left
                .into_iter()
                .filter(|(era, _)| *era == earliest)
                .map(|(_, name)| name)
                .collect();
            let name = candidates[self.rng.below(candidates.len())];
            if techs {
                self.grant_eureka(pid, name);
            } else {
                self.grant_civic_inspiration(pid, name);
            }
        }
    }

    /// The city of `owner` nearest to `pos`, where a village's units appear.
    fn city_nearest_to(&self, owner: usize, pos: Pos) -> Option<Pos> {
        self.cities
            .values()
            .filter(|city| city.owner == owner)
            .min_by_key(|city| (self.wdist(city.pos, pos), city.id))
            .map(|city| city.pos)
    }

    pub(super) fn grant_goody_reward(
        &mut self,
        owner: usize,
        finder: Option<u32>,
        pos: Pos,
        reward: &BTreeMap<String, f64>,
    ) {
        for (kind, amount) in reward {
            match kind.as_str() {
                // `GOODY_GOLD_*` and `GOODY_FAITH_*` carry `Scale 1`, and the
                // Resources row `ScaleByGameSpeed`; the rest pay in full.
                "gold" => self.players[owner].gold += self.one_time_yield(*amount),
                "faith" => self.players[owner].faith += self.one_time_yield(*amount),
                "civic_boosts" => self.grant_earliest_boosts(owner, *amount as usize, false),
                "tech_boosts" => self.grant_earliest_boosts(owner, *amount as usize, true),
                "techs" => self.complete_random_nodes(owner, *amount as usize, true),
                "relic" => {
                    for _ in 0..*amount as usize {
                        let era = self.world_era;
                        self.grant_great_work(owner, "relic", era, "tribal_village");
                    }
                }
                "experience" => {
                    if let Some(finder) = finder {
                        self.gain_xp(finder, *amount as i64);
                    }
                }
                "heal" => {
                    if let Some(unit) = finder.and_then(|finder| self.units.get_mut(&finder)) {
                        unit.hp = (unit.hp + *amount as i32).min(100);
                    }
                }
                "population" => {
                    if let Some(city) = self
                        .cities
                        .values()
                        .filter(|c| c.owner == owner)
                        .min_by_key(|c| self.wdist(c.pos, pos))
                        .map(|c| c.id)
                    {
                        self.increase_city_population(city, 1);
                    }
                }
                "governor_title" => {
                    *self.players[owner]
                        .counters
                        .entry("district_governor_titles".to_string())
                        .or_insert(0) += *amount as i64;
                }
                "envoy" => self.players[owner].envoys_free += *amount as i64,
                "favor" => self.players[owner].diplomatic_favor += amount,
                "strategic_resources" => {
                    // The one of the latest era, of those there is room for.
                    let best = self
                        .strategics_with_room(owner)
                        .max_by_key(|(name, spec)| {
                            (
                                spec.tech
                                    .as_deref()
                                    .and_then(|t| self.rules.techs.get(t))
                                    .map(|t| t.era)
                                    .unwrap_or(0),
                                *name,
                            )
                        })
                        .map(|(name, _)| name);
                    if let Some(resource) = best {
                        let amount = self.one_time_yield(*amount);
                        // Over the cap it lasts until the turn's income.
                        *self.players[owner]
                            .strategic_resources
                            .entry(resource)
                            .or_insert(0.0) += amount;
                    }
                }
                "advanced_heavy_cavalry" => {
                    // MODIFIER_PLAYER_GRANT_ADVANCED_UNIT_OF_CLASS_IN_
                    // NEAREST_OWNER_CITY: the best Heavy Cavalry the finder
                    // can field arrives in the closest owned city, and the
                    // refund modifier keeps it free of resource upkeep.
                    let best = self
                        .rules
                        .units
                        .iter()
                        .filter(|(_, spec)| {
                            spec.promotion_class == "heavy_cavalry"
                                && spec.buildable
                                && spec.unique_to.is_none()
                                && spec.civic.is_none()
                                && spec.tech.as_deref().is_none_or(|tech| {
                                    self.players[owner].techs.contains(&Name::new(tech))
                                })
                        })
                        .max_by_key(|(name, spec)| {
                            let era = spec
                                .tech
                                .as_deref()
                                .and_then(|tech| self.rules.techs.get(tech))
                                .map(|tech| tech.era)
                                .unwrap_or(0);
                            (era, spec.cost as i64, *name)
                        })
                        .map(|(name, _)| *name);
                    if let (Some(kind), Some(home)) = (best, self.city_nearest_to(owner, pos)) {
                        for _ in 0..*amount as usize {
                            if let Some(id) = self.place_new_unit(&kind, owner, home) {
                                self.units.get_mut(&id).unwrap().free_upkeep = true;
                            }
                        }
                    }
                }
                unit if unit.starts_with("unit:") => {
                    let kind = &unit["unit:".len()..];
                    let class = self.rules.units[kind].promotion_class.clone();
                    let Some(home) = self.city_nearest_to(owner, pos) else {
                        continue;
                    };
                    for _ in 0..*amount as usize {
                        if class.is_empty() {
                            self.place_new_unit(kind, owner, home);
                        } else {
                            // The shipped row for the Scout names its class.
                            self.grant_strongest(owner, home, |of| of == class);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The Meteor Showers' `OccurrencesPerGame` on a Standard map, from
    /// `RandomEvent_Frequencies` in `GranColombia_Maya_Expansion2.xml`:
    /// Minimal 3, Light 4, Moderate 6, Heavy 10, Hyperreal 15. The Apocalypse
    /// mode installs `REALISM_SETTING_MEGADISASTERS`, whose row in
    /// `GranColombia_Maya_RandomEvents_MODE.xml` is 20.
    ///
    /// They are not a game mode. `GranColombia_Maya.modinfo` loads these rows
    /// under the `GranColombiaMaya_Expansion2` criteria, which any Gathering
    /// Storm game meets; only the `*_MODE.xml` files wait on
    /// `GAMEMODE_APOCALYPSE`. Live games with every mode verified off have
    /// Meteor Sites on the board.
    pub(super) fn meteor_showers_per_game(&self) -> u32 {
        // The older rule sets have no Meteor Site for one to leave.
        if !Self::script_disaster_allowed(self.map_script, "meteor_shower")
            || !self.rules.improvements.contains_key("meteor_goody")
        {
            return 0;
        }
        if self.game_mode("apocalypse") {
            return 20;
        }
        self.rules.parameters.meteor_showers_per_game[self.disaster_intensity() as usize]
    }

    /// The disaster wheel stopped on a Meteor Shower: one plot of its
    /// `RandomEvent_Terrains` in nobody's land gets a Meteor Site.
    ///
    /// The game asks no more of the plot than that and that a unit could walk
    /// there (library, `579f9c`): logged sites stood on every sort of feature,
    /// and took the place of four Tribal Villages and two Barbarian Outposts.
    pub(super) fn meteor_falls(&mut self, rng: &mut Rng) {
        let open: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| {
                matches!(
                    tile.terrain.as_str(),
                    "plains" | "grassland" | "snow" | "desert"
                ) && tile.owner_city.is_none()
                    && tile.district.is_none()
                    && tile.wonder.is_none()
                    && self.rules.is_passable(*tile)
            })
            .map(|(position, _)| *position)
            .collect();
        if open.is_empty() {
            return;
        }
        let position = open[rng.below(open.len())];
        if self.barb_camps.contains_key(&position) {
            self.remove_barbarian_camp(position);
        }
        let tile = self.map.tiles.get_mut(&position).unwrap();
        tile.improvement = Some(crate::name!("meteor_goody"));
        tile.pillaged = false;
        self.tally_disaster("meteor_shower");
    }
}

#[cfg(test)]
mod boost_tests;
#[cfg(test)]
mod free_unit_tests;
#[cfg(test)]
mod kind_tests;
