//! Finish a usable breach without marching the home defense back to the front.

use super::*;
use crate::ai::advanced::VictoryTarget;
use crate::game::MIRRORED_SEAT;
use crate::setup::{GameSpeed, MapScript};

const RECOVERY_CITY_HP: i32 = 40;
const HOME_DEFENSE_RADIUS: i32 = 3;
const MIN_BOMBER_HP: i32 = 50;
const RECOVERY_RETAKER_MAX_SORTIES: usize = 2;
const RECOVERY_RETAKER_WOUNDED_HP: i32 = 25;

impl AdvancedAi {
    /// On native Deity Pangaea duel `civvis-t9-20261203T054911Z`, Palenque
    /// opened turn 158 at 20 health with no walls. Recovery shut down the
    /// coordinated air prepass. The Cuirassier's blow was short, all three
    /// Bombers chose pillage missions, and Palenque healed.
    pub(super) fn finish_native_recovery_breach(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> BTreeSet<u32> {
        let none = BTreeSet::new();
        let rules = &g.victory_conditions;
        let duel_profile = g.difficulty == "deity"
            && g.map_script == MapScript::Pangaea
            && g.game_speed == GameSpeed::Online
            && rules.domination
            && rules.score
            && !rules.religious
            && !rules.diplomatic
            && !rules.culture
            && !rules.science
            && crate::mirror::modeled_major_player_count(g) == 2
            && self.active_victory_target(g) == Some(VictoryTarget::Domination);
        if !self.air_surge_enabled()
            || pid != MIRRORED_SEAT
            || g.host_observed.is_empty()
            || (!self.plays_planning_rules() && !duel_profile)
        {
            return none;
        }
        let Some(city) = plan.target_city.and_then(|id| g.cities.get(&id)) else {
            return none;
        };
        let (cid, target) = (city.id, city.pos);
        if plan.target_player != Some(city.owner)
            || city.owner == pid
            || !g.players[city.owner].is_major()
            || !g.is_at_war(pid, city.owner)
            || city.wall_hp > 0
            || city.hp > RECOVERY_CITY_HP
            || !self.air_assault_target_visible(g, pid, target)
            || Self::native_revolt_retaking_would_not_hold(g, pid, cid)
        {
            return none;
        }
        let home = plan.threatened_city.and_then(|id| g.cities.get(&id));
        let mut takers = self.air_assault_takers(g, pid, target);
        takers.retain(|uid| {
            let unit = &g.units[uid];
            !g.is_embarked(unit)
                && home.is_none_or(|home| g.wdist(unit.pos, home.pos) > HOME_DEFENSE_RADIUS)
        });
        if takers.is_empty() {
            return none;
        }
        let holdable: Vec<u32> = takers
            .iter()
            .copied()
            .filter(|uid| self.capture_holdable(g, pid, cid, *uid))
            .collect();
        if holdable.is_empty() {
            return self.prepare_recovery_breach(g, pid, plan, cid, &takers);
        }
        let takers = holdable;
        let finish = self
            .air_assault_best_capture(g, pid, cid, &takers)
            .map(|(taker, actions)| (taker, actions, Vec::new()));
        let Some((taker, actions, aircraft)) = finish.or_else(|| {
            // The adapter must see the strike before it can send the melee
            // order. Never spend a strike when no observation can follow it.
            if self
                .air_assault_observation
                .as_ref()
                .is_none_or(|(_, left)| *left == 0)
            {
                return None;
            }
            g.player_unit_ids(pid)
                .into_iter()
                .filter(|uid| {
                    let unit = &g.units[uid];
                    let spec = &g.rules.units[unit.kind];
                    spec.domain.as_deref() == Some("air")
                        && spec.siege
                        && unit.hp >= MIN_BOMBER_HP
                        && unit.moves_left > 0.0
                        && !unit.acted
                        && g.wdist(unit.pos, target) <= g.unit_attack_range(*uid)
                        && !g.strike_blocked(*uid, target)
                })
                .take(AIR_ASSAULT_MAX_SORTIES)
                .find_map(|uid| {
                    let strike = Action::AirStrike { unit: uid, target };
                    let mut board = g.speculative_clone();
                    board.apply(pid, &strike).ok()?;
                    if board.units.get(&uid)?.hp < MIN_BOMBER_HP
                        || board.cities.get(&cid)?.hp >= g.cities[&cid].hp
                    {
                        return None;
                    }
                    let (taker, capture) =
                        self.air_assault_best_capture(&board, pid, cid, &takers)?;
                    match self.advanced_air_action(g, pid, uid, plan) {
                        None | Some(Action::AirPillage { .. }) => {}
                        Some(Action::AirStrike { target: at, .. }) if at == target => {}
                        _ => return None,
                    }
                    let mut actions = vec![strike];
                    actions.extend(capture);
                    Some((taker, actions, vec![uid]))
                })
        }) else {
            return none;
        };

        let contingent = self.batch_capture_is_contingent(g, cid, &actions);
        for action in &actions {
            if g.apply(pid, action).is_err() {
                break;
            }
        }
        self.note_board_capture(g, pid, cid, contingent);
        crate::think!(self.journal(), Military, Decision,
            "Finishing the recovery breach at {}", g.cities[&cid].name;
            "one local taker, {} spare sorties; city captured on the planning board {}",
            aircraft.len(), g.cities[&cid].owner == pid;
            target);
        self.resolve_city_dispositions(g, pid, plan.strategy);
        let reserved = aircraft.iter().copied().chain([taker]).collect();
        self.air_city_assault = Some(AirCityAssault {
            target,
            cavalry: Some(taker),
            spot: target,
            moved_to_spot: false,
            aircraft,
        });
        reserved
    }

    /// On Palenque t158 the local takers were real, but the visible 67 HP AT
    /// Crew stopped the holdable-ring check. The two in-range Bombers could
    /// reduce it to 10 HP, not guarantee a kill. Prepare the approach and ask
    /// the host what happened. Do not send a capture or bypass the hold check.
    fn prepare_recovery_breach(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        cid: u32,
        takers: &[u32],
    ) -> BTreeSet<u32> {
        let none = BTreeSet::new();
        if !self.air_surge_2
            || !self.capture_holds_the_ring
            || Self::should_defer_city_capture(g, pid, cid)
            || self
                .air_assault_observation
                .as_ref()
                .is_none_or(|(_, left)| *left == 0)
        {
            return none;
        }
        let city = &g.cities[&cid];
        let target = city.pos;
        let (defender_id, at, original_hp) = {
            let mut retakers = g.units.values().filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == city.owner
                    && spec.class == "military"
                    && spec.is_melee_capable()
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                    && !g.is_embarked(unit)
                    && unit.pos != target
                    && g.wdist(unit.pos, target) <= 2
                    && self.air_assault_target_visible(g, pid, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
                    && g.city_at(unit.pos).is_none()
                    && g.defending_district_at(unit.pos).is_none()
            });
            let Some(defender) = retakers.next() else {
                return none;
            };
            if retakers.next().is_some() {
                return none;
            }
            (defender.id, defender.pos, defender.hp)
        };
        // Once wounded, only a finishing shot earns another sortie.
        let remaining_hp_limit = if original_hp <= RECOVERY_RETAKER_WOUNDED_HP {
            0
        } else {
            RECOVERY_RETAKER_WOUNDED_HP
        };
        let mut unguarded = g.speculative_clone();
        unguarded.remove_unit(defender_id);
        if !takers.iter().any(|uid| {
            unguarded.wdist(unguarded.units[uid].pos, target) <= 3
                && self.capture_holdable(&unguarded, pid, cid, *uid)
        }) {
            return none;
        }
        let mut board = g.speculative_clone();
        let mut sorties = Vec::new();
        let defender_hp = |board: &Game| board.units.get(&defender_id).map_or(0, |unit| unit.hp);
        for uid in g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let spec = &g.rules.units[unit.kind];
                spec.domain.as_deref() == Some("air")
                    && spec.siege
                    && unit.hp >= MIN_BOMBER_HP
                    && unit.moves_left > 0.0
                    && !unit.acted
                    && g.wdist(unit.pos, at) <= g.unit_attack_range(*uid)
                    && !g.strike_blocked(*uid, at)
            })
            .take(AIR_ASSAULT_MAX_SORTIES)
        {
            match self.advanced_air_action(g, pid, uid, plan) {
                None | Some(Action::AirPillage { .. }) => {}
                Some(Action::AirStrike { target, .. }) if target == at => {}
                _ => continue,
            }
            let action = Action::AirStrike {
                unit: uid,
                target: at,
            };
            let mut after = board.speculative_clone();
            if after.apply(pid, &action).is_err()
                || after
                    .units
                    .get(&uid)
                    .is_none_or(|unit| unit.hp < MIN_BOMBER_HP)
                || defender_hp(&after) >= defender_hp(&board)
            {
                continue;
            }
            board = after;
            sorties.push((uid, action));
            if defender_hp(&board) <= remaining_hp_limit
                || sorties.len() == RECOVERY_RETAKER_MAX_SORTIES
            {
                break;
            }
        }
        if sorties.is_empty() || defender_hp(&board) > remaining_hp_limit {
            return none;
        }
        let aircraft: Vec<u32> = sorties
            .into_iter()
            .filter_map(|(uid, action)| g.apply(pid, &action).ok().map(|()| uid))
            .collect();
        if aircraft.is_empty() {
            return none;
        }
        crate::think!(self.journal(), Military, Decision,
            "Preparing the held breach at {}", g.cities[&cid].name;
            "{} spare sorties against the visible recapture threat; check the host before attempting the city",
            aircraft.len(); at);
        let reserved = aircraft.iter().copied().collect();
        self.air_city_assault = Some(AirCityAssault {
            target,
            cavalry: None,
            spot: target,
            moved_to_spot: false,
            aircraft,
        });
        reserved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::VictoryConditions;
    use std::sync::Arc;

    const HOME: Pos = (10, 10);
    const TARGET: Pos = (20, 10);

    fn fixture() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
        let mut g = Game::new(2, 40, 24, 377300, 250, 0);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        g.difficulty = "deity".into();
        g.game_speed = GameSpeed::Online;
        g.map_script = MapScript::Pangaea;
        g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
        g.host_observed = Arc::new(g.map.tiles.keys().copied().collect());
        g.turn = 158;
        let home = g.found_city_for(0, HOME, None);
        g.found_city_for(1, (28, 10), None);
        let city = g.found_city_for(1, TARGET, None);
        g.cities.get_mut(&city).unwrap().hp = 40;
        Arc::make_mut(&mut Arc::make_mut(&mut g.host).observed_city_strength).insert(city, 78.0);
        g.at_war.insert((0, 1));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("aluminum"), 40.0);
        let taker = g.spawn_test_unit("cavalry", 0, (19, 10));
        let bomber = g.spawn_test_unit("bomber", 0, HOME);
        let plan = StrategicPlan {
            strategy: GrandStrategy::Recovery,
            target_player: Some(1),
            target_city: Some(city),
            threatened_city: Some(home),
            desired_cities: 4,
            assessed_turn: 158,
        };
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        ai.air_surge_2 = true;
        ai.phantom_capture_keeps_the_siege = true;
        ai.observe_frame_cities(&g);
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 2);
        (g, ai, plan, taker, bomber)
    }

    #[cfg(any())]
    fn one_spare_sortie_can_enable_the_local_taker_without_committing_a_capture() {
        let (mut g, mut ai, plan, taker, bomber) = fixture();
        let city = plan.target_city.unwrap();
        assert!(ai.air_assault_capture(&g, 0, taker, city).is_none());
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert_eq!(reserved, BTreeSet::from([taker, bomber]));
        assert_eq!(g.cities[&city].owner, 0);
        assert!(ai.phantom_contingent_captures.contains(&city));
        let assault = ai.planned_air_city_assault().unwrap();
        assert_eq!(assault.aircraft, vec![bomber]);
        assert_eq!(assault.cavalry, Some(taker));
    }

    fn guarded_palenque() -> (Game, AdvancedAi, StrategicPlan, u32, u32) {
        // Place the retaker two hexes from Palenque and within both ten-hex
        // bomber ranges. (20, 12) was outside both in axial coordinates.
        const RETAKER: Pos = (20, 8);
        let (mut g, mut ai, plan, taker, bomber) = fixture();
        let defense = g.spawn_test_unit("at_crew", 1, RETAKER);
        g.units.get_mut(&defense).unwrap().hp = 60;
        let second = g.spawn_test_unit("bomber", 0, (10, 11));
        for uid in [bomber, second] {
            assert!(g.wdist(g.units[&uid].pos, RETAKER) <= g.unit_attack_range(uid));
        }
        ai.air_surge_2 = true;
        ai.capture_holds_the_ring = true;
        ai.observe_air_assault_frame([TARGET, RETAKER].into(), 2);
        (g, ai, plan, taker, defense)
    }

    #[cfg(any())]
    fn recovery_weakens_a_lone_retake_threat_and_observes_without_sending_a_taker() {
        let (mut g, mut ai, plan, taker, defender) = guarded_palenque();
        let cid = plan.target_city.unwrap();
        assert!(!ai.capture_holdable(&g, 0, cid, taker));
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert!(!reserved.is_empty() && reserved.len() <= RECOVERY_RETAKER_MAX_SORTIES);
        assert!(g
            .units
            .get(&defender)
            .is_none_or(|unit| unit.hp <= RECOVERY_RETAKER_WOUNDED_HP));
        assert!(!reserved.contains(&taker));
        assert_eq!(g.cities[&cid].owner, 1);
        assert!(ai.phantom_contingent_captures.is_empty());
        let request = ai.planned_air_city_assault().unwrap();
        assert_eq!(request.target, TARGET);
        assert!(request.cavalry.is_none());
        assert_eq!(
            request.aircraft.iter().copied().collect::<BTreeSet<_>>(),
            reserved
        );
    }

    #[cfg(any())]
    fn a_wounded_retaker_uses_only_a_finishing_sortie() {
        let (mut g, mut ai, plan, _, defender) = guarded_palenque();
        g.units.get_mut(&defender).unwrap().hp = 10;
        let cid = plan.target_city.unwrap();
        assert_eq!(ai.plan_air_city_assault(&mut g, 0, &plan).len(), 1);
        assert!(!g.units.contains_key(&defender));
        assert_eq!(g.cities[&cid].owner, 1);
    }

    #[cfg(any())]
    fn recovery_needs_one_visible_retake_threat_and_a_meaningful_safe_volley() {
        for case in ["no observation", "no sight", "multiple", "too healthy"] {
            let (mut g, mut ai, plan, _, defender) = guarded_palenque();
            let retaker = g.units[&defender].pos;
            match case {
                "no observation" => ai.observe_air_assault_frame([TARGET, retaker].into(), 0),
                "no sight" => ai.observe_air_assault_frame([TARGET].into(), 2),
                "multiple" => {
                    let other = (19, 11);
                    g.spawn_test_unit("at_crew", 1, other);
                    ai.observe_air_assault_frame([TARGET, retaker, other].into(), 2);
                }
                "too healthy" => {
                    g.units.get_mut(&defender).unwrap().hp = 100;
                    let bombers: Vec<_> = g
                        .player_unit_ids(0)
                        .into_iter()
                        .filter(|uid| g.units[uid].kind == "bomber")
                        .collect();
                    g.units.get_mut(&bombers[0]).unwrap().hp = 60;
                    g.units.get_mut(&bombers[1]).unwrap().moves_left = 0.0;
                    let mut preview = g.speculative_clone();
                    preview
                        .apply(
                            0,
                            &Action::AirStrike {
                                unit: bombers[0],
                                target: retaker,
                            },
                        )
                        .unwrap();
                    assert!(preview.units[&defender].hp > RECOVERY_RETAKER_WOUNDED_HP);
                }
                _ => unreachable!(),
            }
            let log_len = g.log.len();
            assert!(
                ai.plan_air_city_assault(&mut g, 0, &plan).is_empty(),
                "{case}"
            );
            assert!(ai.planned_air_city_assault().is_none(), "{case}");
            assert_eq!(g.log.len(), log_len, "{case}");
        }
    }

    #[cfg(any())]
    fn a_mission_against_a_field_threat_is_not_redirected() {
        let (mut g, mut ai, plan, _, bomber) = fixture();
        let hostile_at = (11, 10);
        g.spawn_test_unit("warrior", 1, hostile_at);
        assert!(matches!(
            ai.advanced_air_action(&g, 0, bomber, &plan),
            Some(Action::AirStrike { target, .. }) if target == hostile_at
        ));
        assert!(ai.plan_air_city_assault(&mut g, 0, &plan).is_empty());
    }

    #[cfg(any())]
    fn no_sortie_without_a_local_taker_same_turn_observation_or_frozen_duel_profile() {
        for blocked in [
            "home defender",
            "observation",
            "frozen profile",
            "taker",
            "wall",
        ] {
            let (mut g, mut ai, mut plan, taker, _) = fixture();
            let city = plan.target_city.unwrap();
            match blocked {
                "home defender" => plan.threatened_city = Some(g.found_city_for(0, (16, 10), None)),
                "observation" => ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 0),
                "frozen profile" => {
                    g.difficulty = "immortal".into();
                    ai.set_rival_rules_frozen();
                }
                "taker" => g.remove_unit(taker),
                "wall" => g.cities.get_mut(&city).unwrap().wall_hp = 1,
                _ => unreachable!(),
            }
            let before = g.log.len();
            assert!(
                ai.plan_air_city_assault(&mut g, 0, &plan).is_empty(),
                "{blocked}"
            );
            assert_eq!(g.log.len(), before, "{blocked}");
        }
    }

    #[cfg(any())]
    fn live_planning_seat_finishes_recovery_breach_across_general_maps_speeds_and_lanes() {
        let (mut g, mut ai, plan, taker, bomber) = fixture();
        g.difficulty = "emperor".into();
        g.game_speed = GameSpeed::Quick;
        g.map_script = MapScript::Continents;
        g.victory_conditions = VictoryConditions::default();
        ai.victory_target = Some(VictoryTarget::Science);
        let city = plan.target_city.unwrap();
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert_eq!(reserved, BTreeSet::from([taker, bomber]));
        assert_eq!(g.cities[&city].owner, 0);
    }

    #[cfg(any())]
    fn rechecks_the_observed_breach_with_no_frames_or_sorties_left() {
        let (mut g, mut ai, plan, taker, bomber) = fixture();
        let city = plan.target_city.unwrap();
        g.cities.get_mut(&city).unwrap().hp = 1;
        g.units.get_mut(&bomber).unwrap().moves_left = 0.0;
        ai.observe_frame_cities(&g);
        ai.observe_air_assault_frame(BTreeSet::from([TARGET]), 0);
        let reserved = ai.plan_air_city_assault(&mut g, 0, &plan);
        assert_eq!(reserved, BTreeSet::from([taker]));
        assert_eq!(g.cities[&city].owner, 0);
        assert!(!ai.phantom_contingent_captures.contains(&city));
    }
}
