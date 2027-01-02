//! Espionage: spies, their missions, and the counterspies that stop them.
//!
//! A spy's capacity, agents and promotions (`spy_capacity`, `spy_agents`,
//! `available_spy_promotions`, `level_up_spy`); the missions and their odds
//! (`spy_mission_spec`, `spy_success_chance`, `spy_escape_chance`, the
//! stealable-tech and stealable-work checks); the legal actions; and the
//! orders that assign, send and promote spies (`do_assign_spy`,
//! `do_spy_mission`, `do_promote_spy`), down to resolving a mission and
//! rewarding the defender.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

mod aftermath;
mod operation_odds;
pub(super) mod siphon;
mod way_out;
use operation_odds::Outcome;

const GAIN_SOURCES_TURNS: u32 = 8;

/// `UnitOperations.Turns` of `UNITOPERATION_SPY_TRAVEL_NEW_CITY`.
const SETTLING_IN: f64 = 3.0;

impl Game {
    /// Production, offensive duration, offensive level, defensive level, stolen-boost
    /// bonus, and unrestricted-promotion flag for the espionage layer.
    pub fn spy_modifiers(&self, pid: usize) -> (f64, f64, i64, i64, i64, bool) {
        (
            1.0 + self.policy_effect(pid, crate::name!("spy_production_pct")) / 100.0,
            1.0 + self.offensive_spy_time_pct(pid) / 100.0,
            (self.policy_effect(pid, crate::name!("offensive_spy_level"))
                + self.empire_building_sum(pid, |building| {
                    building
                        .effects
                        .get("offensive_spy_level")
                        .copied()
                        .unwrap_or(0.0)
                })) as i64,
            self.policy_effect(pid, crate::name!("enemy_spy_level")) as i64,
            self.policy_effect(pid, crate::name!("spy_tech_boost_bonus")) as i64,
            self.policy_effect(pid, crate::name!("spy_any_promotion")) > 0.0,
        )
    }

    /// How many espionage agents a player actually has.
    ///
    /// Native production adds an entry to `self.spies` and returns before
    /// `place_new_unit`. The mirror imports `UNIT_SPY` into `self.units`, then
    /// `seat_live_spies` copies each of our Spies into the agent map so it
    /// can take missions. Taking the maximum also works before seating and
    /// counts the two representations of a seated Spy only once.
    ///
    /// Before the mirror seated agents, an agent-only count missed every
    /// live Spy. Across 23 games on 2026-08-07/08 the host refused 458 of
    /// 550 Spy orders while the empire already held one to four Spies.
    pub fn spy_agents(&self, pid: usize) -> usize {
        let agents = self.spies.values().filter(|spy| spy.owner == pid).count();
        let units = self
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "spy")
            .count();
        let travelling = if pid == MIRRORED_SEAT {
            self.observed_spies_travelling.unwrap_or(0).max(0) as usize
        } else {
            0
        };
        agents.max(units) + travelling
    }

    pub fn spy_capacity(&self, pid: usize) -> i64 {
        // GetSpyCapacity already counts every source. In particular, adding
        // the civic slots again would let two cities claim the last slot.
        if pid == MIRRORED_SEAT {
            if let Some(capacity) = self.observed_spy_capacity {
                return capacity;
            }
        }
        (self.tree_effect(pid, "spy_capacity")
            + self.leader_spy_capacity(pid)
            + self.player_modifier_effect(pid, "spy_capacity")
            + self.empire_building_sum(pid, |building| {
                building.effects.get("spy_capacity").copied().unwrap_or(0.0)
            })) as i64
    }

    /// Defensive level penalty applied to an enemy operation at a specific
    /// city tile. Diplomatic Quarter protection is positional; Consulate and
    /// Chancery protection also reaches every owned city with an Encampment.
    pub fn spy_defense_level(&self, cid: u32, target: Pos) -> i64 {
        let Some(city) = self.cities.get(&cid) else {
            return 0;
        };
        let mut levels = 0.0;
        if let Some(quarter) =
            self.city_district_family_position(city, crate::name!("diplomatic_quarter"))
        {
            if !self.map.tiles[&quarter].pillaged
                && (target == quarter || self.nbrs(quarter).contains(&target))
            {
                levels += self.rules.districts["diplomatic_quarter"]
                    .effects
                    .get("spy_defense_levels")
                    .copied()
                    .unwrap_or(0.0);
            }
        }
        let protected_by_consulate = self
            .cities
            .values()
            .filter(|source| source.owner == city.owner)
            .filter(|source| {
                source.id == city.id
                    || self.city_has_active_district_family(city, crate::name!("encampment"))
            })
            .map(|source| {
                self.city_building_effect(source, crate::name!("enemy_spy_level_reduction"))
            })
            .sum::<f64>();
        levels += protected_by_consulate;
        levels as i64
    }

    /// Science granted when this civilization captures or kills an enemy
    /// Spy, parameterized by the defeated Spy's level for the espionage
    /// resolver and external agents. A Chancery's 50 for each level is an
    /// amount at Standard speed (`6c3aac` puts it through `ade784`).
    pub fn spy_capture_science(&self, pid: usize, spy_level: i64) -> f64 {
        let each = self.empire_building_sum(pid, |building| {
            building
                .effects
                .get("spy_capture_or_kill_science_per_level")
                .copied()
                .unwrap_or(0.0)
        });
        self.game_speed.scale(each) * spy_level.max(0) as f64
    }

    /// The espionage promotions the live bridge has to spell for the host.
    ///
    /// Public because the live bridge translates these to Civilization VI's own
    /// identifiers and must not keep a second copy: a spy promotion is spelled
    /// `PROMOTION_SPY_<NAME>` on the host, and `civ6_unit_promotion_name` reads
    /// this list to decide which names take that prefix. That function maps a
    /// bare `&str` with no ruleset in hand, so the list stays a constant.
    ///
    /// ⚠ IT IS NO LONGER THE ROSTER. The offer generator reads
    /// [`Self::spy_promotion_roster`] out of `data/promotions.json`, because a
    /// hardcoded roster is how added content becomes unreachable — CIVVIS has
    /// shipped that bug twice. `espionage_promotions_are_the_shipped_roster`
    /// asserts this constant still names exactly the ruleset's espionage class,
    /// so a promotion added to the data cannot silently go out misspelled.
    pub const SPY_PROMOTIONS: [&'static str; 17] = [
        "ace_driver",
        "cat_burglar",
        "con_artist",
        "covert_action",
        "demolitions",
        "disguise",
        "guerrilla_leader",
        "license_to_kill",
        "linguist",
        "polygraph",
        "quartermaster",
        "rocket_scientist",
        "satchel_charges",
        "seduction",
        "smear_campaign",
        "surveillance",
        "technologist",
    ];

    /// Every espionage promotion the ruleset declares, in name order.
    ///
    /// `SpecMap` keeps its keys sorted, so this walks the class in exactly the
    /// order the old constant listed it.
    pub(crate) fn spy_promotion_roster(&self) -> impl Iterator<Item = &str> {
        self.rules
            .promotions
            .iter()
            .filter(|(_, spec)| spec.class == "espionage")
            .map(|(name, _)| name.as_str())
    }

    /// What a Spy's own promotions add up to for one espionage effect.
    ///
    /// The magnitudes live in `data/promotions.json` beside the promotion that
    /// grants them, so a value read here is one the fidelity audit compares
    /// against the shipped game rather than a number buried in this file.
    pub(crate) fn spy_promotion_effect(&self, spy: &Spy, effect: &str) -> f64 {
        spy.promotions
            .iter()
            .filter_map(|name| self.rules.promotions.get(name.as_str()))
            .filter_map(|spec| spec.effects.get(effect))
            .sum()
    }

    pub(super) fn spy_needs_promotion(spy: &Spy) -> bool {
        spy.level.max(0) as usize > spy.promotions.len() && spy.promotions.len() < 3
    }

    /// Promotion offers are stable across saves and action enumeration. Non-
    /// State Actors exposes the complete tree; otherwise each earned level
    /// is dealt three ([`Self::deal_promotions`]).
    pub(crate) fn available_spy_promotions(&self, spy_id: u32) -> Vec<Name> {
        let Some(spy) = self.spies.get(&spy_id) else {
            return Vec::new();
        };
        if !Self::spy_needs_promotion(spy) || spy.captured_by.is_some() {
            return Vec::new();
        }
        // A live Spy's menu is the host's own (`HostUnitFacts::spy_promotions`):
        // exactly what the host offers, less what it holds or refused, so a
        // choice never goes out that the host would turn away.
        if let Some(menu) = self
            .host_unit_facts
            .get(&spy_id)
            .and_then(|facts| facts.spy_promotions.as_ref())
        {
            let refused = self.blocked_promotions.get(&spy_id);
            return menu
                .iter()
                .filter(|name| !spy.promotions.contains(name.as_str()))
                .filter(|name| !refused.is_some_and(|refused| refused.contains(*name)))
                .copied()
                .collect();
        }
        let mut available: Vec<Name> = self
            .spy_promotion_roster()
            .filter(|promotion| !spy.promotions.contains(*promotion))
            .map(Name::new)
            .collect();
        if !self.spy_modifiers(spy.owner).5 {
            self.deal_promotions(spy.owner, spy.id, spy.level as i32, &mut available);
        }
        available
    }

    /// Gathering Storm UnitOperations.(Turns, BaseProbability). Zero is
    /// the sentinel for operations with no success roll.
    fn spy_mission_spec(kind: &str) -> Option<(u32, i64)> {
        match kind {
            "gain_sources" => Some((GAIN_SOURCES_TURNS, 0)),
            "listening_post" => Some((8, 0)),
            "counterspy" => Some((16, 0)),
            "fabricate_scandal" => Some((16, 13)),
            "siphon_funds" | "foment_unrest" => Some((8, 13)),
            "steal_tech_boost" | "sabotage_production" | "neutralize_governor" => Some((8, 14)),
            "great_work_heist" | "disrupt_rocketry" | "breach_dam" => Some((8, 15)),
            "recruit_partisans" => Some((8, 16)),
            _ => None,
        }
    }

    /// The levels a Spy's promotions add to one named operation.
    ///
    /// Civ VI attaches a `MODIFIER_PLAYER_UNIT_ADJUST_SPY_OPERATION_CHANCE`
    /// naming an `OperationType` to each of the ten operation promotions, all
    /// of them worth `Amount = 2`. CIVVIS spells that pairing as an effect key
    /// `mission_level_<operation>` on the promotion itself, so the mission a
    /// promotion sharpens is data, not a match arm here: a new espionage
    /// promotion needs no edit to this file to take effect.
    ///
    /// ⚠ THE KEY IS BUILT WITH `format!` ON PURPOSE. `tools/civvis_inert.py`
    /// credits an effect key to the engine when it appears as a literal or
    /// when a `format!` template could build it, and nothing else — a
    /// `strip_prefix("mission_level_")` consumer is invisible to it, so all
    /// ten keys were reported as data the engine ignores. The allocation is
    /// on the espionage path, which runs a handful of times a turn.
    fn spy_mission_promotion_level(&self, spy: &Spy, kind: &str) -> i64 {
        if spy.promotions.is_empty() {
            return 0;
        }
        self.spy_promotion_effect(spy, &format!("mission_level_{kind}")) as i64
    }

    /// The Eurekas a Spy of `owner` can take from `target`: technologies the
    /// target has and the owner has neither learned nor boosted. The host
    /// refuses the mission without one ("No Tech Boost to steal").
    fn stealable_tech_boosts(
        &self,
        owner: usize,
        target: usize,
    ) -> impl Iterator<Item = Name> + '_ {
        let thief = &self.players[owner];
        self.players[target]
            .techs
            .iter()
            .filter(|tech| !thief.techs.contains(*tech) && !thief.boosted_techs.contains(*tech))
            .copied()
    }

    fn spy_city_has_stealable_tech(&self, owner: usize, target: usize) -> bool {
        self.stealable_tech_boosts(owner, target).next().is_some()
    }

    pub(super) fn spy_city_has_stealable_work(&self, owner: usize, cid: u32) -> bool {
        self.housed_great_works(self.cities[&cid].owner)
            .get(&cid)
            .is_some_and(|works| {
                works.iter().any(|(kind, count)| {
                    *count > 0 && self.can_house_additional_great_work(owner, kind)
                })
            })
    }

    fn active_spy_target_position(&self, city: &City, family: impl AsName) -> Option<Pos> {
        city.districts.iter().find_map(|(district, position)| {
            (self.district_is_family(district, family)
                && self.district_is_active(city, district, *position))
            .then_some(*position)
        })
    }

    pub(super) fn spy_mission_already_running(&self, owner: usize, cid: u32, kind: &str) -> bool {
        self.spies.values().any(|spy| {
            spy.owner == owner
                && spy
                    .mission
                    .as_ref()
                    .is_some_and(|mission| mission.city == cid && mission.kind == kind)
        })
    }

    /// What each idle Spy of `pid` in another player's city may start there,
    /// for the seat's decision view. Civilization VI shows a player this menu
    /// (`EspionageChooser.lua:196-213`) wherever the Spy stands, so it is
    /// nothing the seat should not know: a theft is on it when there is
    /// something to steal. A Spy that was seen has its ways out here instead.
    pub(super) fn spy_menus_abroad(&self, pid: usize) -> BTreeMap<u32, (u32, Vec<Action>)> {
        let idle = |spy: &&Spy| {
            spy.owner == pid
                && spy.captured_by.is_none()
                && (spy.mission.is_none() || !self.ways_for_the_spy(spy).is_empty())
                && spy.ready_turn <= self.turn
        };
        self.spies
            .values()
            .filter(idle)
            .filter_map(|spy| {
                let city = self.cities.get(&spy.city?)?;
                let menu = || match spy.mission {
                    Some(_) => (city.id, self.escapes_on_offer(spy)),
                    None => (city.id, self.spy_operation_actions(spy, city)),
                };
                (city.owner != pid).then(|| (spy.id, menu()))
            })
            .collect()
    }

    pub(super) fn spy_operation_actions(&self, spy: &Spy, city: &City) -> Vec<Action> {
        if let Some((stands_in, menu)) = self.spy_menus.get(&spy.id) {
            if *stands_in == city.id {
                // Another Spy may have begun one of these since the view was made.
                let begun = |action: &&Action| {
                    matches!(action, Action::SpyMission { mission, .. }
                        if self.spy_mission_already_running(spy.owner, city.id, mission))
                };
                return menu
                    .iter()
                    .filter(|action| !begun(action))
                    .cloned()
                    .collect();
            }
        }
        let mut actions = Vec::new();
        let offensive = city.owner != spy.owner;
        // The host's own menu for this Spy, when it crossed: the operations
        // `UnitManager.CanStartOperation(spy, op, cityPlot, false, true)`
        // answers yes to from the city it stands in
        // (`EspionageChooser.lua:196-213`), as CIVVIS mission kinds. A mission
        // the host would not let it start is not offered, whatever the
        // board's model of the city says.
        let host_facts = self.host_unit_facts.get(&spy.id);
        let host_menu = host_facts.and_then(|facts| facts.spy_missions.as_ref());
        let mut add = |mission: &str, target: Pos| {
            if !host_menu.is_some_and(|menu| !menu.contains(mission))
                && !self.congress_effect_active("espionage_pact", "B", mission)
                && !self.spy_mission_already_running(spy.owner, city.id, mission)
            {
                actions.push(Action::SpyMission {
                    spy: spy.id,
                    mission: mission.to_string(),
                    target,
                });
            }
        };
        if !offensive {
            add("counterspy", city.pos);
            for (_, position) in &city.districts {
                if !self.map.tiles[position].pillaged {
                    add("counterspy", *position);
                }
            }
            return actions;
        }
        if self.are_allied(spy.owner, city.owner) {
            return actions;
        }
        // Rise and Fall brought Fabricate Scandal and Foment Unrest, along with Loyalty.
        let expansion = self.rules.parameters.loyalty;
        // Every other mission is refused at a city-state and nowhere else (`f7586c` in the
        // installed library), so a Spy in a city that turned free keeps its whole menu.
        if self.players[city.owner].is_city_state() {
            // With nobody else's Envoys to lose Civ VI refuses this one too.
            if expansion && self.scandal_hits(spy.owner, city.owner).next().is_some() {
                add("fabricate_scandal", city.pos);
            }
            return actions;
        }
        if spy.sources_city != Some(city.id) || spy.sources_until <= self.turn {
            add("gain_sources", city.pos);
        }
        add("listening_post", city.pos);
        if expansion {
            add("foment_unrest", city.pos);
        }
        if self.city_governor_active(city.owner, city.id) {
            add("neutralize_governor", city.pos);
        }
        for (family, mission) in [
            ("commercial_hub", "siphon_funds"),
            ("campus", "steal_tech_boost"),
            ("theater_square", "great_work_heist"),
            ("industrial_zone", "sabotage_production"),
            ("neighborhood", "recruit_partisans"),
            ("spaceport", "disrupt_rocketry"),
            ("dam", "breach_dam"),
        ] {
            let host_target = || {
                host_facts
                    .and_then(|facts| facts.spy_targets.as_ref())
                    .and_then(|targets| targets.get(mission))
                    .map(|target| target.pos)
            };
            // Foreign districts can be filed under a neighboring city. Keep
            // this Spy's current offer paired with its own district and odds
            // when the observed board confirms a standing district of the
            // right family and owner. Older Spaceport exports lack a turn.
            let native_target = if spy.owner != MIRRORED_SEAT {
                None
            } else if mission == "disrupt_rocketry" {
                host_menu
                    .filter(|menu| menu.contains(mission))
                    .and_then(|_| host_target())
            } else {
                self.current_spy_offer(spy.id, mission)
                    .map(|offer| offer.pos)
            }
            .filter(|pos| {
                self.host_observed.contains(pos)
                    && self.map.get(*pos).is_some_and(|tile| {
                        !tile.pillaged
                            && tile.district_foundation.is_none()
                            && tile.district.is_some_and(|district| {
                                self.district_is_family(district, Name::new(family))
                            })
                            && tile.owner_city.is_some_and(|owner| {
                                self.cities
                                    .get(&owner)
                                    .is_some_and(|owner| owner.owner == city.owner)
                            })
                    })
            });
            let Some(target) = native_target
                .or_else(|| self.active_spy_target_position(city, Name::new(family)))
                .or_else(host_target)
            else {
                continue;
            };
            let useful = match mission {
                "steal_tech_boost" => self.spy_city_has_stealable_tech(spy.owner, city.owner),
                "great_work_heist" => self.spy_city_has_stealable_work(spy.owner, city.id),
                "recruit_partisans" => self.barb_pid.is_some(),
                _ => true,
            };
            // The host's own offer settles it: a live board holds neither the
            // rival's technologies nor the works its cities house.
            if useful || host_menu.is_some_and(|menu| menu.contains(mission)) {
                add(mission, target);
            }
        }
        actions
    }

    /// Agent-local action generation is also used by both built-in AIs, so
    /// espionage decisions do not require rebuilding the complete empire
    /// action space for each Spy.
    pub(crate) fn legal_spy_actions(&self, pid: usize, spy_id: u32) -> Vec<Action> {
        if self.is_finished() || self.current != pid {
            return Vec::new();
        }
        let Some(spy) = self.spies.get(&spy_id) else {
            return Vec::new();
        };
        if spy.owner != pid || spy.captured_by.is_some() {
            return Vec::new();
        }
        if spy.mission.is_some() {
            return self.escapes_on_offer(spy);
        }
        if Self::spy_needs_promotion(spy) {
            let offers = self.available_spy_promotions(spy_id);
            // A host menu that leaves nothing to choose (every pick held or
            // refused) owes nothing this turn: the Spy keeps its missions
            // rather than standing idle behind a promotion it cannot take.
            let host_menu = self
                .host_unit_facts
                .get(&spy_id)
                .is_some_and(|facts| facts.spy_promotions.is_some());
            if !offers.is_empty() || !host_menu {
                return offers
                    .into_iter()
                    .map(|promotion| Action::PromoteSpy {
                        spy: spy_id,
                        promotion: Name::new(&promotion),
                    })
                    .collect();
            }
        }
        if spy.ready_turn > self.turn {
            return Vec::new();
        }
        // A city-state is a place for a Spy since Rise and Fall, for Fabricate Scandal. The
        // base game lists the cities of civilizations alone (EspionageChooser.lua:175).
        let city_states = self.rules.parameters.loyalty;
        let mut actions = Vec::new();
        for city in self.cities.values().filter(|city| {
            self.players[city.owner].alive
                && !self.players[city.owner].is_barbarian
                && (city_states || !self.players[city.owner].is_city_state())
                && Some(city.id) != spy.city
                && (city.owner == pid || !self.are_allied(pid, city.owner))
                && (city.owner == pid || self.players[pid].explored.contains(&city.pos))
        }) {
            actions.push(Action::AssignSpy {
                spy: spy_id,
                city: city.id,
            });
        }
        if let Some(city) = spy.city.and_then(|city| self.cities.get(&city)) {
            actions.extend(self.spy_operation_actions(spy, city));
        }
        actions
    }

    fn counterspy_protects(&self, counterspy: &Spy, city: u32, target: Pos) -> bool {
        let Some(mission) = counterspy.mission.as_ref() else {
            return false;
        };
        mission.kind == "counterspy"
            && mission.city == city
            && (self.spy_promotion_effect(counterspy, "counterspy_entire_city") > 0.0
                || mission.target == target
                || self.nbrs(mission.target).contains(&target))
    }

    /// The Counterspy that answers for `target`: the first in its owner's list of units,
    /// not the best (`ae4da8`). A Spy joins the list when it arrives, so the one that came
    /// first is first, as long as no lost unit has left a place in the list to a later one.
    pub(super) fn defending_counterspy(
        &self,
        defender: usize,
        city: u32,
        target: Pos,
    ) -> Option<u32> {
        self.spies
            .values()
            .filter(|spy| {
                spy.owner == defender
                    && spy.captured_by.is_none()
                    && self.counterspy_protects(spy, city, target)
            })
            .min_by_key(|spy| (spy.ready_turn, spy.id))
            .map(|spy| spy.id)
    }

    /// The levels an active Counterspy takes off an intruder: `EnemyProbChange` 3, and
    /// `EnemyLevelProbChange` 1 for each level it has gained (`ae82ac` in the shipped
    /// library multiplies by its level less 1). Fabricate Scandal has neither in its
    /// row. Surveillance adds a level beside the post, and Seduction 2 to the six
    /// missions that its rows name.
    fn counterspy_levels(&self, guard: &Spy, mission: &SpyMission) -> i64 {
        let seduced = matches!(
            mission.kind.as_str(),
            "disrupt_rocketry"
                | "great_work_heist"
                | "recruit_partisans"
                | "sabotage_production"
                | "siphon_funds"
                | "steal_tech_boost"
        );
        let seduction = if seduced {
            self.spy_promotion_effect(guard, "counterspy_defense_level") as i64
        } else {
            0
        };
        if mission.kind == "fabricate_scandal" {
            return seduction;
        }
        let near = guard.mission.as_ref().is_some_and(|post| {
            post.target == mission.target || self.nbrs(post.target).contains(&mission.target)
        });
        let watch = self.spy_promotion_effect(guard, "counterspy_entire_city") as i64;
        3 + guard.level + seduction + if near { watch } else { 0 }
    }

    /// Net offensive level after sources, promotions, policy/building hooks,
    /// governors, Diplomatic Quarter defenses, and active Counterspies.
    pub(crate) fn spy_effective_level(&self, spy_id: u32, mission: &SpyMission) -> i64 {
        let Some(spy) = self.spies.get(&spy_id) else {
            return 0;
        };
        let Some(city) = self.cities.get(&mission.city) else {
            return spy.level;
        };
        let mut level = spy.level + self.spy_modifiers(spy.owner).2;
        if spy.sources_city == Some(city.id) && spy.sources_until > self.turn {
            level += 2;
        }
        level += self.spy_mission_promotion_level(spy, &mission.kind);
        if self.congress_effect_active("espionage_pact", "A", &mission.kind) {
            level += 2;
        }
        // Quartermaster and Polygraph are Civ VI's two BOOST_ALL_SPIES
        // promotions: one Counterspy carrying either lifts (or drops) every
        // other agent by its own magnitude. They do not stack with themselves,
        // so the strongest one on the board is what applies.
        level += self.counterspy_promotion_effect(spy.owner, "allied_spy_level") as i64;
        if city.owner == spy.owner {
            return level;
        }
        level += self.wu_zetian_spy_levels(spy.owner);
        level += self.spy_modifiers(city.owner).3;
        level += self.governor_effect(city.owner, city.id, crate::name!("enemy_spy_level")) as i64;
        level += self.foreign_governor_effect(city, crate::name!("enemy_spy_level")) as i64;
        level -= self.spy_defense_level(city.id, mission.target);
        level -= self.counterspy_promotion_effect(city.owner, "enemy_spy_level") as i64;
        if let Some(counterspy) = self.defending_counterspy(city.owner, city.id, mission.target) {
            level -= self.counterspy_levels(&self.spies[&counterspy], mission);
        }
        level
    }

    /// The levels a detected Spy brings to its escape: those it has gained,
    /// and the four of Ace Driver's `ESCAPE_BOOST`.
    fn spy_escape_levels(&self, spy: &Spy) -> i64 {
        spy.level.max(0) + self.spy_promotion_effect(spy, "escape_level") as i64
    }

    /// The odds a detected Spy gets out where the police wait at another exit.
    #[cfg(test)]
    pub(crate) fn spy_escape_chance(&self, spy: &Spy) -> f64 {
        operation_odds::escape_chance(self.spy_escape_levels(spy), false)
    }

    /// The strongest value of one effect carried by an active Counterspy of
    /// this civilization. Civ VI's `BOOST_ALL_SPIES` promotions apply from the
    /// Counterspy to every other agent, and two Counterspies with the same
    /// promotion do not stack.
    fn counterspy_promotion_effect(&self, owner: usize, effect: &str) -> f64 {
        self.spies
            .values()
            .filter(|spy| {
                spy.owner == owner
                    && spy.captured_by.is_none()
                    && spy
                        .mission
                        .as_ref()
                        .is_some_and(|active| active.kind == "counterspy")
            })
            .map(|spy| self.spy_promotion_effect(spy, effect))
            .fold(0.0, f64::max)
    }

    /// EspionageSupport.lua adds the two success outcomes for this exact
    /// operation. The menu sees sources and defenses the mirror may lack.
    /// Never reuse an idle agent's quote to resolve a mission in flight.
    fn offered_spy_success(&self, id: u32, mission: &SpyMission) -> Option<f64> {
        let offer = self.current_spy_offer(id, &mission.kind)?;
        let spy = self.spies.get(&id)?;
        if offer.pos != mission.target
            || spy.city != Some(mission.city)
            || spy.captured_by.is_some()
            || spy.mission.is_some()
            || spy.ready_turn > self.turn
            || mission.started != self.turn
        {
            return None;
        }
        offer.success.filter(|p| (0.0..=1.0).contains(p))
    }

    pub(crate) fn spy_success_chance(&self, spy_id: u32, mission: &SpyMission) -> f64 {
        match Self::spy_mission_spec(&mission.kind) {
            None => 0.0,
            Some((_, 0)) => 1.0,
            Some((_, base)) => self
                .offered_spy_success(spy_id, mission)
                .unwrap_or_else(|| {
                    operation_odds::success(base, self.spy_effective_level(spy_id, mission))
                }),
        }
    }

    /// What a mission on offer would take and risk, for the page to print
    /// beside it: its turns, and the odds it succeeds where it rolls at all.
    pub(crate) fn spy_offer_terms(
        &self,
        spy_id: u32,
        kind: &str,
        target: Pos,
    ) -> Option<(u32, Option<f64>)> {
        let spy = self.spies.get(&spy_id)?;
        let turns = self.spy_mission_duration(spy, kind)?;
        let (_, base) = Self::spy_mission_spec(kind)?;
        let mission = SpyMission {
            kind: kind.to_string(),
            city: spy.city?,
            target,
            started: self.turn,
            ends: self.turn + turns,
        };
        let odds = (base != 0).then(|| self.spy_success_chance(spy_id, &mission));
        Some((turns, odds))
    }

    fn level_up_spy(&mut self, spy_id: u32) {
        let mut mastered = None;
        if let Some(spy) = self.spies.get_mut(&spy_id) {
            if spy.level < 3 && !Self::spy_needs_promotion(spy) {
                spy.level += 1;
                if spy.level == 3 {
                    mastered = Some(spy.owner);
                }
            }
        }
        if let Some(owner) = mastered {
            let master_spies = self.players[owner]
                .counters
                .entry("master_spies".to_string())
                .or_insert(0);
            let first = *master_spies == 0;
            *master_spies += 1;
            self.add_historic_moment(
                owner,
                if first {
                    "MOMENT_SPY_MAX_LEVEL_FIRST"
                } else {
                    "MOMENT_SPY_MAX_LEVEL"
                },
            );
        }
    }

    pub(super) fn spy_home_city(&self, pid: usize) -> Option<u32> {
        self.cities
            .values()
            .filter(|city| city.owner == pid)
            .min_by_key(|city| (!self.city_has_palace(city), city.id))
            .map(|city| city.id)
    }

    /// Send a Spy to its capital, to be ready again after `turns` turns.
    fn spy_return_home(&mut self, spy_id: u32, turns: u32) {
        let Some(owner) = self.spies.get(&spy_id).map(|spy| spy.owner) else {
            return;
        };
        let home = self.spy_home_city(owner);
        let ready_turn = self.turn + turns;
        if let Some(spy) = self.spies.get_mut(&spy_id) {
            spy.city = home;
            spy.ready_turn = ready_turn;
            spy.mission = None;
            spy.sources_city = None;
            spy.sources_until = 0;
            spy.captured_by = None;
        }
    }

    /// The Spies in `cid`, or those of `of` alone, drop what they do and stand in their own
    /// capital, free to leave again the same turn. The game does it for everybody's when the
    /// city changes hands (`320840`) or is razed (`8b5538`), and for an ally's when an
    /// Alliance is signed (`92546c`). One still on its way turns back at its owner's next
    /// turn when the city has another owner (`96ecc0`). An Alliance does not stop it: the
    /// function asks whether the city's owner is allied with the city's owner, and in the
    /// logs such Spies arrive.
    pub(super) fn spies_leave(&mut self, cid: u32, of: Option<usize>) {
        if of.is_none() {
            // What Spies took from the city was the old owner's to make up.
            if let Some(city) = self.cities.get_mut(&cid) {
                city.siphoned = siphon::Siphoned::default();
            }
        }
        let leaving: Vec<(u32, u32)> = (self.spies.values())
            .filter(|spy| spy.city == Some(cid) && spy.captured_by.is_none())
            .filter_map(|spy| {
                let on_its_way = spy.ready_turn > self.turn && spy.mission.is_none();
                let leaves = of.is_none_or(|guest| spy.owner == guest && !on_its_way);
                let wait = on_its_way && spy.owner <= self.current;
                leaves.then_some((spy.id, u32::from(wait)))
            })
            .collect();
        for (spy, turns) in leaving {
            self.spy_return_home(spy, turns);
        }
    }

    /// The Spies of two new allies leave each other's cities.
    pub(super) fn allied_spies_leave(&mut self, one: usize, other: usize) {
        if self.spies.is_empty() {
            return;
        }
        for (host, guest) in [(one, other), (other, one)] {
            for cid in self.player_city_ids(host) {
                self.spies_leave(cid, Some(guest));
            }
        }
    }

    /// Turns a Spy takes to reach `city` and settle in.
    ///
    /// Distance does not matter. The destination's best way in does, by the
    /// shipped `Districts.TravelTime`: Aerodrome 1, Harbor 2, Commercial Hub 3,
    /// City Center 4. Settling in abroad is the 3 `Turns` of
    /// `UNITOPERATION_SPY_TRAVEL_NEW_CITY` more, less what
    /// `EFFECT_ADJUST_UNIT_SPY_ESTABLISH_TIME` takes off. Game speed goes over each of
    /// the two (`ae87b4`, `ae884c`). 1,246 live Online trips took 3 turns to a city with
    /// none of the three, 2 with a Commercial Hub or a Harbor, 1 with an Aerodrome.
    fn spy_travel_turns(&self, spy: &Spy, city: &City) -> u32 {
        let way_in = [
            (crate::name!("aerodrome"), 1.0),
            (crate::name!("harbor"), 2.0),
            (crate::name!("commercial_hub"), 3.0),
        ]
        .into_iter()
        .find(|(family, _)| self.city_has_active_district_family(city, *family))
        .map_or(4.0, |(_, turns)| turns);
        let journey = self.game_speed.scale(way_in) as u32;
        if city.owner == spy.owner {
            return journey.max(1);
        }
        let settling = self.game_speed.scale(self.spy_settling_turns(spy)) as u32;
        (journey + settling).max(1)
    }

    /// Turns `spy` takes to settle in abroad, before game speed.
    fn spy_settling_turns(&self, spy: &Spy) -> f64 {
        let mut less = self.spy_promotion_effect(spy, "spy_establish_time_pct");
        // `COMMEMORATION_ESPIONAGE_GA_ESTABLISH`.
        if self.dedication_active(spy.owner, "bodyguard_of_lies") {
            less -= 100.0;
        }
        (SETTLING_IN * (100.0 + less.max(-100.0)) / 100.0).trunc()
    }

    pub(super) fn do_assign_spy(
        &mut self,
        pid: usize,
        spy_id: u32,
        cid: u32,
    ) -> Result<(), String> {
        let action = Action::AssignSpy {
            spy: spy_id,
            city: cid,
        };
        if !self.legal_spy_actions(pid, spy_id).contains(&action) {
            return Err("Spy cannot be assigned to that city".into());
        }
        let spy = self.spies[&spy_id].clone();
        let ready_turn = self.turn + self.spy_travel_turns(&spy, &self.cities[&cid]);
        let spy = self.spies.get_mut(&spy_id).unwrap();
        spy.city = Some(cid);
        spy.ready_turn = ready_turn;
        spy.mission = None;
        spy.sources_city = None;
        spy.sources_until = 0;
        Ok(())
    }

    fn offensive_spy_time_pct(&self, pid: usize) -> f64 {
        // MACHIAVELLIANISM_OFFENSIVESPYTIME and COMMEMORATION_ESPIONAGE_GA_REDUCTION
        // both use ADJUST_SPY_OFFENSIVE_OPERATION_TIME (ReductionPercent 25).
        let policy = self.policy_effect(pid, crate::name!("spy_time_pct"));
        if self.dedication_active(pid, "bodyguard_of_lies") {
            policy - 25.0
        } else {
            policy
        }
    }

    fn spy_target_culturally_dominated(&self, spy: &Spy) -> bool {
        spy.city
            .and_then(|id| self.cities.get(&id))
            .is_some_and(|city| self.culturally_dominates(spy.owner, city.owner))
    }

    /// Read only an offer from this Spy's current operation menu. A future
    /// turn of a rollout can retain facts from an older board.
    pub(crate) fn current_spy_offer(&self, id: u32, kind: &str) -> Option<&HostSpyTarget> {
        let facts = self.host_unit_facts.get(&id)?;
        if !facts.spy_missions.as_ref()?.contains(kind) {
            return None;
        }
        let offer = facts.spy_targets.as_ref()?.get(kind)?;
        (offer.observed_turn == Some(self.turn)).then_some(offer)
    }

    /// Quote the operation once at dispatch, using the same clock for the
    /// victory planners and the simulator. UnitOperations.Turns scales with
    /// GameSpeeds.CostMultiplier. On Online the host's GetSpyOperationEndTurn
    /// gives 4 turns for an 8-turn mission and 8 for a 16-turn Counterspy.
    pub(crate) fn spy_mission_duration(&self, spy: &Spy, kind: &str) -> Option<u32> {
        let (base_duration, _) = Self::spy_mission_spec(kind)?;
        let base = self.game_speed.scale(f64::from(base_duration));
        // Counterspy is a fixed posting. GetTimeToComplete can quote six
        // turns for a Linguist on Online, but GetSpyOperationEndTurn still
        // schedules eight. The seven SPY_LINGUIST modifiers each name an
        // operation, and none names UNITOPERATION_SPY_COUNTERSPY.
        if kind == "counterspy" {
            return Some(base as u32);
        }
        // EspionagePopup.lua:72 shows the already discounted duration for
        // operations abroad. Only trust this Spy's current offer. After a turn in a
        // rollout, or with an older export, fall through to the rules.
        if let Some(turns) = self
            .current_spy_offer(spy.id, kind)
            .and_then(|offer| offer.turns)
            .filter(|t| (1..=u32::from(u16::MAX)).contains(t))
        {
            return Some(turns);
        }
        Some(self.discounted_mission_turns(spy, base).max(1))
    }

    /// What the reductions leave of `base` turns, before the one-turn floor.
    /// The host also shortens Listening Post, despite Offensive=0 in
    /// UnitOperations. The reductions add up, so nothing may be left.
    fn discounted_mission_turns(&self, spy: &Spy, base: f64) -> u32 {
        let mut pct = 100.0
            + self.offensive_spy_time_pct(spy.owner)
            + self.spy_promotion_effect(spy, "mission_time_pct");
        if self.spy_target_culturally_dominated(spy) {
            // Expansion2_GlobalParameters: ESPIONAGE_MISSION_LENGTH_REDUCTION_CULTURAL_DOMINANCE.
            pct -= 50.0;
        }
        (base * pct / 100.0) as u32
    }

    pub(super) fn do_spy_mission(
        &mut self,
        pid: usize,
        spy_id: u32,
        kind: &str,
        target: Pos,
    ) -> Result<(), String> {
        let action = Action::SpyMission {
            spy: spy_id,
            mission: kind.to_string(),
            target,
        };
        if !self.legal_spy_actions(pid, spy_id).contains(&action) {
            return Err("Spy mission is unavailable at that target".into());
        }
        let spy = &self.spies[&spy_id];
        let duration = self
            .spy_mission_duration(spy, kind)
            .ok_or_else(|| "unknown Spy mission".to_string())?;
        let city = spy.city.ok_or_else(|| "Spy is not in a city".to_string())?;
        self.spies.get_mut(&spy_id).unwrap().mission = Some(SpyMission {
            kind: kind.to_string(),
            city,
            target,
            started: self.turn,
            ends: self.turn + duration,
        });
        if let Some(city) = self.cities.get_mut(&city) {
            city.siphoned.hauls.remove(&spy_id);
        }
        Ok(())
    }

    pub(super) fn do_promote_spy(
        &mut self,
        pid: usize,
        spy_id: u32,
        promotion: &str,
    ) -> Result<(), String> {
        if self.spies.get(&spy_id).is_none_or(|spy| spy.owner != pid)
            || !self
                .available_spy_promotions(spy_id)
                .iter()
                .any(|available| available == promotion)
        {
            return Err("Spy promotion is unavailable".into());
        }
        self.spies
            .get_mut(&spy_id)
            .unwrap()
            .promotions
            .insert(promotion.to_string());
        self.players[pid]
            .promotions_taken
            .insert(Name::new(promotion));
        Ok(())
    }

    fn steal_tech_boosts(&mut self, attacker: usize, defender: usize, count: usize) {
        let candidates: Vec<Name> = self
            .stealable_tech_boosts(attacker, defender)
            .take(count)
            .collect();
        for tech in candidates {
            self.grant_eureka(attacker, tech);
        }
    }

    pub(super) fn steal_great_work(&mut self, attacker: usize, defender: usize, cid: u32) {
        let works = self
            .housed_great_works(defender)
            .get(&cid)
            .cloned()
            .unwrap_or_default();
        let kind = ["writing", "art", "religious_art", "artifact", "music"]
            .into_iter()
            .find(|kind| {
                works.get(*kind).copied().unwrap_or(0) > 0
                    && self.can_house_additional_great_work(attacker, kind)
            });
        let Some(kind) = kind else {
            return;
        };
        // The work taken is one this city houses, by its own artist and of its
        // own era, and not whichever the defender made last.
        let housed = self
            .housed_great_work_pieces(defender)
            .get(&cid)
            .and_then(|pieces| pieces.iter().find(|piece| piece.kind == kind))
            .and_then(|taken| {
                self.players[defender]
                    .great_work_pieces
                    .iter()
                    .position(|piece| piece == taken)
            });
        self.move_great_work(defender, attacker, kind, housed);
    }

    pub(super) fn apply_spy_mission_effect(
        &mut self,
        spy_id: u32,
        mission: &SpyMission,
        undetected: bool,
    ) {
        let Some(spy) = self.spies.get(&spy_id).cloned() else {
            return;
        };
        let Some(city) = self.cities.get(&mission.city).cloned() else {
            return;
        };
        let defender = city.owner;
        match mission.kind.as_str() {
            "gain_sources" => {
                // ESPIONAGE_GAIN_SOURCES_DURATION_MULTIPLIER is 3. The
                // benefit lasts three unmodified operations, even when
                // earning it took fewer turns (12 on Online, 24 on Standard).
                let base = self.game_speed.scale(f64::from(GAIN_SOURCES_TURNS)) as u32;
                let sources_until = self.turn + 3 * base;
                let spy = self.spies.get_mut(&spy_id).unwrap();
                spy.sources_city = Some(city.id);
                spy.sources_until = sources_until;
            }
            "siphon_funds" => {
                let haul = self.siphoned_haul(spy_id, mission);
                self.siphon_pays(spy.owner, city.id, haul);
            }
            "steal_tech_boost" => {
                let bonus = if undetected {
                    self.spy_modifiers(spy.owner).4.max(0) as usize
                } else {
                    0
                };
                self.steal_tech_boosts(spy.owner, defender, 1 + bonus);
            }
            "great_work_heist" => self.steal_great_work(spy.owner, defender, city.id),
            "sabotage_production" => {
                let buildings: Vec<Name> = city
                    .buildings
                    .iter()
                    .filter(|building| {
                        self.rules.buildings[building]
                            .district
                            .is_some_and(|family| {
                                self.district_is_family(
                                    Name::new(&family),
                                    crate::name!("industrial_zone"),
                                )
                            })
                    })
                    .cloned()
                    .collect();
                self.pillage_buildings(city.id, buildings);
            }
            "recruit_partisans" => self.raise_partisans(city.id, mission.target),
            "foment_unrest" => {
                // Shipped ESPIONAGE_FOMENT_UNREST_BASE_LOYALTY_CHANGE -15 plus
                // ESPIONAGE_FOMENT_UNREST_LEVEL_LOYALTY_CHANGE -5 per level.
                let level = spy.level_shown() as f64;
                let incited = self.cities.get_mut(&city.id).unwrap();
                incited.loyalty = (city.loyalty - 15.0 - 5.0 * level).max(0.0);
                // A Free City also leans to the Spy's owner (`f768c8`, `2ce5b0`):
                // ESPIONAGE_FOMENT_UNREST_BASE_IDENTITY_CHANGE 75 and 25 per level.
                if self.players[defender].is_free_city {
                    *incited.free_city_pressure.entry(spy.owner).or_insert(0.0) +=
                        75.0 + 25.0 * level;
                }
            }
            "neutralize_governor" => {
                // ESPIONAGE_NEUTRALIZE_GOVERNOR_BASE_TURNS 6 and the Spy's level,
                // on the cost scale (`f7864c` in the library; the level has no
                // parameter of its own): 7 turns for a fresh Spy, 3 at Online.
                // He loses his seat with it: recorded Governors read `city` -1
                // while they are out, and have to be sent back and establish all
                // over again.
                let turns = 6.0 + spy.level_shown() as f64;
                let turns = self.game_speed.scale(turns).floor() as u32;
                let until = self.turn + turns;
                for state in self.players[defender]
                    .governor_roster
                    .values_mut()
                    .filter(|state| state.city == Some(city.id))
                {
                    state.disabled_until = state.disabled_until.max(until);
                }
                self.governors_leave(defender, city.id);
                self.sync_governor_cities(defender);
            }
            // "Pillaging of the enemy Spaceport district", and nothing else: a
            // project stops with the district and keeps its Production, as it
            // does after an ordinary pillage.
            "disrupt_rocketry" => {
                self.map.tiles.get_mut(&mission.target).unwrap().pillaged = true;
            }
            "breach_dam" => self.break_the_dam(city.id, mission.target),
            "fabricate_scandal" => {
                // ESPIONAGE_FABRICATE_SCANDAL_BASE_ENVOYS_REMOVED 2 and
                // _LEVEL_ENVOYS_REMOVED 1 per level: 3 for a fresh Spy.
                self.spread_a_scandal(spy.owner, defender, 2 + spy.level_shown());
            }
            _ => {}
        }
    }

    /// Whether a Spy that has to run has the prize of `mission` on it. Gold, a technology
    /// and a Great Work are only theirs once they are out (`ae7fa8`); what the other
    /// missions break is broken by then.
    fn spy_runs_with_a_prize(&self, spy: &Spy, mission: &SpyMission) -> Option<bool> {
        let defender = self.cities[&mission.city].owner;
        match mission.kind.as_str() {
            "siphon_funds" => Some(self.siphoned_haul(spy.id, mission) > 0),
            "steal_tech_boost" => Some(self.spy_city_has_stealable_tech(spy.owner, defender)),
            "great_work_heist" => Some(self.spy_city_has_stealable_work(spy.owner, mission.city)),
            _ => None,
        }
    }

    /// `mission` has brought its owner what it was for.
    fn spy_mission_pays(&mut self, spy_id: u32, mission: &SpyMission, undetected: bool) {
        let owner = self.spies[&spy_id].owner;
        self.apply_spy_mission_effect(spy_id, mission, undetected);
        self.level_up_spy(spy_id);
        // Bodyguard of Lies pays for offensive work only — a counterspy
        // succeeding at home is not a Historic Moment.
        self.dedication_trigger(owner, "spy_success", 1);
        self.pay_wu_zetian_for_a_success(owner, mission.city);
    }

    /// The Counterspy that caught a Spy at its mission gains a level, walks back to the
    /// City Center and waits there for a new order (`ae7244`).
    fn counterspy_made_a_catch(&mut self, guard: u32) {
        self.level_up_spy(guard);
        if let Some(guard) = self.spies.get_mut(&guard) {
            guard.mission = None;
        }
    }

    pub(super) fn resolve_spy_mission(&mut self, spy_id: u32) {
        let Some(spy) = self.spies.get(&spy_id).cloned() else {
            return;
        };
        let Some(mission) = spy.mission.clone() else {
            return;
        };
        let Some(defender) = self.cities.get(&mission.city).map(|city| city.owner) else {
            self.spy_return_home(spy_id, 1);
            return;
        };
        if matches!(mission.kind.as_str(), "counterspy" | "listening_post") {
            self.spies.get_mut(&spy_id).unwrap().mission = None;
            return;
        }
        if mission.kind == "gain_sources" {
            self.apply_spy_mission_effect(spy_id, &mission, true);
            self.spies.get_mut(&spy_id).unwrap().mission = None;
            return;
        }
        // An operation outlives the border it was launched across: the target
        // city can change hands while the operative is still inside it. When
        // it is the spy's own civilization that took the city there is nobody
        // left to steal from, and being "captured" by your own side would pin
        // that capacity slot shut for the rest of the game — the exchange that
        // frees a captive needs a counterparty, and no civilization is its
        // own. Counterspy and listening posts have already returned above;
        // they belong in friendly cities.
        if defender == spy.owner || self.same_team(defender, spy.owner) {
            self.spy_return_home(spy_id, 1);
            return;
        }
        let base = Self::spy_mission_spec(&mission.kind).map_or(i64::MAX, |(_, base)| base);
        let level = self.spy_effective_level(spy_id, &mission);
        let outcome = operation_odds::outcome(base, level, self.roll_three_dice());
        // Trial only: what the trial seat's operatives try and what succeeds, by mission.
        if self.trial_seat() == Some(spy.owner) {
            let ok = matches!(outcome, Outcome::SuccessUndetected | Outcome::SuccessMustEscape);
            let counters = &mut self.players[spy.owner].counters;
            *counters.entry(format!("trial_spy_try:{}", mission.kind)).or_insert(0) += 1;
            if ok {
                *counters.entry(format!("trial_spy_ok:{}", mission.kind)).or_insert(0) += 1;
            }
        }
        let prize = match outcome {
            Outcome::SuccessMustEscape => self.spy_runs_with_a_prize(&spy, &mission),
            _ => None,
        };
        match outcome {
            Outcome::SuccessUndetected => self.spy_mission_pays(spy_id, &mission, true),
            Outcome::SuccessMustEscape if prize.is_none() => {
                self.spy_mission_pays(spy_id, &mission, false);
            }
            _ => {}
        }
        match outcome {
            Outcome::SuccessUndetected | Outcome::FailUndetected => {
                if let Some(spy) = self.spies.get_mut(&spy_id) {
                    spy.mission = None;
                }
            }
            Outcome::SuccessMustEscape | Outcome::FailMustEscape => {
                // A paid mission may have promoted it.
                let spy = self.spies[&spy_id].clone();
                self.spy_must_run(&spy, &mission, prize == Some(true));
            }
            Outcome::Captured => self.spy_is_caught(&spy, &mission, true, true),
            Outcome::Killed => self.spy_is_caught(&spy, &mission, false, true),
        }
    }

    /// `spy` is lost over `mission`, to a cell or for good: at the mission itself, or on
    /// its way out.
    fn spy_is_caught(&mut self, spy: &Spy, mission: &SpyMission, captured: bool, at_it: bool) {
        let Some(defender) = self.cities.get(&mission.city).map(|city| city.owner) else {
            return;
        };
        // A city-state takes no prisoners: the game turns either capture into a kill.
        let host = &self.players[defender];
        let captured = captured && (!host.is_city_state() || host.is_free_city);
        self.break_promises_on_spying(spy.owner, defender);
        // The police take whoever is caught on the way out, and no Counterspy gains by it
        // (`ae7810`).
        if at_it {
            let guard = self.defending_counterspy(defender, mission.city, mission.target);
            if let Some(guard) = guard {
                self.counterspy_made_a_catch(guard);
            }
        }
        self.players[defender].research_overflow +=
            self.spy_capture_science(defender, spy.level + 1);
        if captured {
            if let Some(spy) = self.spies.get_mut(&spy.id) {
                spy.mission = None;
                spy.sources_city = None;
                spy.sources_until = 0;
                spy.captured_by = Some(defender);
                spy.city = Some(mission.city);
                spy.ready_turn = u32::MAX;
            }
        } else {
            self.spies.remove(&spy.id);
        }
    }

    fn roll_three_dice(&mut self) -> i64 {
        (0..3).map(|_| i64::from(self.rng.randint(1, 6))).sum()
    }

    pub(crate) fn can_house_additional_great_work(&self, pid: usize, kind: &str) -> bool {
        self.can_house_great_works(pid, kind, 1)
    }

    /// Move one work of a kind between players (spy theft, trade deals),
    /// newest piece first, counters and pieces in lockstep.
    /// Hand a work of `kind` from one player to another: the piece at `which`
    /// among the giver's, or else the last of its kind they made.
    pub(super) fn move_great_work(
        &mut self,
        from: usize,
        to: usize,
        kind: &str,
        which: Option<usize>,
    ) {
        let key = format!("great_work:{kind}");
        *self.players[from].counters.entry(key.clone()).or_insert(0) -= 1;
        *self.players[to].counters.entry(key).or_insert(0) += 1;
        let pieces = &self.players[from].great_work_pieces;
        if let Some(index) = which.or_else(|| pieces.iter().rposition(|piece| piece.kind == kind)) {
            let mut piece = self.players[from].great_work_pieces.remove(index);
            piece.kept_in = None;
            self.players[to].great_work_pieces.push(piece);
        }
    }
}

#[cfg(test)]
mod native_rocket_target_tests;
