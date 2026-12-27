//! A prepared air surge can prove a breach to the land-only war gate.

use super::*;
use crate::ai::advanced::{
    assault_forecast::AirVolley, declaration_needs_a_capture::WALLED_WINDOW,
    duel_lead_keeps_the_offensive::two_major_world, CITY_MAX_HP,
};
use std::collections::BTreeMap;

#[allow(non_snake_case)]
#[inline(always)]
fn MAX_AIR_BREACH_TURNS() -> usize { crate::ai::knobs::z(964, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn MAX_PROOF_BOMBERS() -> usize { crate::ai::knobs::z(990, 4) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_SORTIE_HP() -> i32 { crate::ai::knobs::i(1044, 75) }
#[allow(non_snake_case)]
#[inline(always)]
fn MIN_RETURN_HP() -> i32 { crate::ai::knobs::i(1039, 60) }
#[allow(non_snake_case)]
#[inline(always)]
fn TAKER_REACH() -> i32 { crate::ai::knobs::i(1729, 8) }
#[allow(non_snake_case)]
#[inline(always)]
fn TAKER_TRAVEL_TURNS() -> f64 { crate::ai::knobs::f(1730, 3.0) }

impl AdvancedAi {
    /// Gran Colombia's wing entered Strike on turn 159 against Sumeria.
    /// The land-only forecast still read zero on turn 193. Once the ground
    /// forecast finally passed, four Jet Bombers hit Adab on the declaration
    /// turn and the army took it three turns later. A prepared wing may show
    /// its own city can fall, but cannot waive the declaration's cash runway
    /// or substitute distant planes and a distant army for an actual force.
    ///
    /// Outside the Domination lane only a duel's wing may show it. In six of nine
    /// real duels whose two Bombers stood at peace for 15 turns or more, the seat
    /// was in the Score lane and the land forecast read 0% on walls of 400.
    pub(super) fn air_surge_proves_capture(
        &self,
        g: &Game,
        pid: usize,
        plan: &AirSurge,
        opening: &Action,
    ) -> bool {
        let decline = |detail: &str| {
            think!(self.journal(), Military, Detail,
                   "The combined air and land forecast holds";
                   "{detail}"; plan.objective_pos);
            false
        };
        if !self.air_surge_2
            || !(self.active_victory_target(g) == Some(VictoryTarget::Domination)
                || two_major_world(g, pid))
            || plan.phase != AirSurgePhase::Strike
            || !Self::air_surge_fronts(g, pid).is_empty()
            || !matches!(
                opening,
                Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
            )
        {
            return decline("the prepared front is not an available declaration");
        }
        if self
            .declaration_capture_runway_shortfall(g, pid, plan.target_player, WALLED_WINDOW)
            .is_some()
        {
            return decline("the war does not pay through its capture window");
        }
        let Some(city) = g.cities.get(&plan.objective_city).filter(|city| {
            city.owner == plan.target_player
                && city.pos == plan.objective_pos
                && city.wall_hp > 0
                && g.player_visibility(pid).contains(&city.pos)
        }) else {
            return decline("the appointed walled city is not visible");
        };
        let (cid, target, walls) = (
            city.id,
            city.pos,
            g.city_max_wall_hp(city).max(city.wall_hp),
        );
        let mut wing: Vec<_> = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                Self::air_surge_is_bomber(g, unit.kind)
                    && unit.hp >= MIN_SORTIE_HP()
                    && unit.moves_left > 0.0
                    && unit.attacks_left > 0
                    && !unit.acted
                    && !g.strike_blocked(*uid, target)
                    && g.wdist(g.air_operation_origin(*uid), target) <= g.unit_attack_range(*uid)
            })
            .collect();
        if wing.len() < AIR_SURGE_LAUNCH_BOMBERS {
            return decline("fewer than two healthy aircraft can strike this turn");
        }
        wing.sort_by_shared(|left, right| {
            let strength = |uid: &u32| {
                let unit = &g.units[uid];
                g.unit_ranged_attack_strength(unit) * f64::from(unit.hp)
            };
            strength(right)
                .total_cmp(&strength(left))
                .then(left.cmp(right))
        });
        wing.truncate(MAX_PROOF_BOMBERS());

        let mut board = g.speculative_clone();
        if board.apply(pid, opening).is_err()
            || !board.is_at_war(pid, plan.target_player)
            || Self::native_revolt_retaking_would_not_hold(&board, pid, cid)
        {
            return decline("the declaration is refused or the objective would not hold");
        }
        if !board.player_unit_ids(pid).into_iter().any(|uid| {
            let unit = &board.units[&uid];
            let spec = &board.rules.units[unit.kind];
            unit.hp >= MIN_SORTIE_HP()
                && spec.class == "military"
                && spec.is_melee_capable()
                && !matches!(spec.domain.as_deref(), Some("air" | "sea"))
                && !board.is_embarked(unit)
                && unit.linked_to.is_none()
                && board.wdist(unit.pos, target) <= TAKER_REACH()
                && board.route_distance(uid, target, 1).is_some_and(|steps| {
                    steps as f64 <= TAKER_TRAVEL_TURNS() * board.unit_max_moves(uid).max(1.0)
                })
        }) {
            return decline("no healthy taker has a short road after the border opens");
        }
        let mut fuels: BTreeMap<Name, (f64, f64, f64)> = BTreeMap::new();
        for &uid in &wing {
            let spec = &board.rules.units[board.units[&uid].kind];
            if let Some(fuel) = spec
                .requires_resource
                .filter(|_| spec.resource_maintenance > 0.0)
            {
                fuels.entry(fuel).or_insert_with(|| {
                    let demand = board
                        .units
                        .values()
                        .filter(|unit| unit.owner == pid && !unit.free_upkeep)
                        .map(|unit| &board.rules.units[unit.kind])
                        .filter(|unit| unit.requires_resource == Some(fuel))
                        .map(|unit| unit.resource_maintenance)
                        .sum();
                    (
                        board.strategic_stockpile(pid, fuel),
                        board.strategic_resource_rate(pid, fuel.as_str()),
                        demand,
                    )
                });
            }
        }
        let ground = board.speculative_clone();
        let mut air_volleys = Vec::with_capacity(MAX_AIR_BREACH_TURNS());
        for rounds in 1..=MAX_AIR_BREACH_TURNS() {
            if rounds > 1 {
                // The present turn's aircraft already paid their upkeep.
                // A later sortie needs fuel after all our other consumers.
                for (bank, income, demand) in fuels.values_mut() {
                    // The cap comes after the fuel (`process_strategic_resources`).
                    *bank =
                        (*bank + *income - *demand).min(board.strategic_stockpile_capacity(pid));
                    if *bank < 0.0 {
                        return decline(&format!(
                            "the wing runs short of fuel for volley {rounds}"
                        ));
                    }
                }
                // Charge a turn for each volley, assume the city gets its
                // usual heal, and keep the defenders and their interception.
                // Do not conjure reinforcements, moves on the real board, or
                // fresh health for the squadron.
                let city = board.cities.get_mut(&cid).unwrap();
                city.hp = (city.hp + 20).min(CITY_MAX_HP());
                for uid in &wing {
                    let unit = board.units.get_mut(uid).unwrap();
                    unit.moves_left = 1.0;
                    unit.attacks_left = 1;
                    unit.acted = false;
                }
            }
            let before = (board.cities[&cid].wall_hp, board.cities[&cid].hp);
            for &unit in &wing {
                if board
                    .apply(pid, &Action::AirStrike { unit, target })
                    .is_err()
                    || board
                        .units
                        .get(&unit)
                        .is_none_or(|plane| plane.hp < MIN_RETURN_HP())
                {
                    return decline(&format!("a sortie was refused or the aircraft could not return fit on volley {rounds}"));
                }
            }
            think!(self.journal(), Military, Detail,
                   "The combined forecast prices a bomber volley";
                   "{rounds}: {} to {} wall strength and {} city health", before.0,
                   board.cities[&cid].wall_hp, board.cities[&cid].hp; target);
            let after = &board.cities[&cid];
            if after.wall_hp >= before.0 {
                return decline("the sorties did not damage the walls");
            }
            // Only credit losses actually observed on the air-only board.
            // Do not transfer unused damage from the wall to the city when
            // the ground force gets there earlier in a rollout.
            air_volleys.push(AirVolley {
                walls: (before.0 - after.wall_hp) as i16,
                health: (before.1 - after.hp).max(0) as i16,
            });
            if after.wall_hp == 0 {
                if !self.declaration_land_and_air_take_city(&ground, pid, cid, walls, &air_volleys)
                {
                    return decline("the army and wing cannot take the city in the shared window");
                }
                think!(self.journal(), Military, Decision,
                       "The prepared wing proves the capture of {}", city.name;
                       "{} bombers breach in {rounds} modeled turns; the army advances during those volleys and passes the {WALLED_WINDOW}-turn capture window and war budget",
                       wing.len();
                       target);
                return true;
            }
        }
        decline("the walls still stand at the end of the air window")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::Ai;
    use crate::game::{ObservedWarTypes, TradeRoute};
    use crate::rules::Yields;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    const TARGET: Pos = (18, 8);

    fn front() -> (Game, AdvancedAi, u32, Vec<u32>, Vec<u32>) {
        front_of(2, VictoryTarget::Domination)
    }

    /// The front with `majors` of them, any third one unmet and without a city,
    /// and our seat in `lane`.
    fn front_of(majors: usize, lane: VictoryTarget) -> (Game, AdvancedAi, u32, Vec<u32>, Vec<u32>) {
        let mut g = Game::new_full(majors, 36, 22, 4176, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        g.barb_camps.clear();
        g.barb_naval_camps.clear();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
            tile.hills = false;
        }
        let base = (10, 8);
        g.found_city_for(0, base, None);
        let cid = g.found_city_for(1, TARGET, None);
        g.cities.get_mut(&cid).unwrap().wall_hp = 400;
        Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 400);
        Arc::make_mut(&mut g.observed_city_strength).insert(cid, 100.0);
        g.record_contact(0, 1);
        g.current = 0;
        g.turn = 170;
        g.players[0].gold = 1000.0;
        g.players[0]
            .strategic_resources
            .insert(crate::name!("aluminum"), 100.0);
        g.players[0].techs.insert(crate::name!("advanced_flight"));
        let turn = g.turn;
        Arc::make_mut(&mut g.host_war_type_permissions).insert(
            (0, 1),
            ObservedWarTypes {
                turn,
                permissions: BTreeMap::from([
                    ("DECLARE_FORMAL_WAR".to_string(), true),
                    ("DECLARE_SURPRISE_WAR".to_string(), true),
                ]),
            },
        );
        let wing = (0..4)
            .map(|_| g.spawn_test_unit("jet_bomber", 0, base))
            .collect();
        let bodies = [(16, 8), (16, 9), (16, 10), (17, 6), (17, 7), (18, 6)]
            .into_iter()
            .map(|pos| g.spawn_test_unit("modern_armor", 0, pos))
            .collect();
        let mut ai = AdvancedAi::targeting(lane);
        ai.enable_air_surge_2();
        ai.enable_declaration_needs_a_capture();
        ai.air_surge_plan = Some(AirSurge {
            target_player: 1,
            objective_city: cid,
            objective_pos: TARGET,
            body_unit: crate::name!("modern_armor"),
            body_is_cavalry: true,
            opened_at_war: false,
            phase: AirSurgePhase::Strike,
            appointed_turn: 140,
            tech_turn: Some(150),
            declared_turn: None,
            last_reviewed_turn: 170,
            recovery_assessments: 0,
        });
        (g, ai, cid, wing, bodies)
    }

    fn proves(g: &Game, ai: &AdvancedAi) -> bool {
        let opening = ai.preferred_war_opening_ungated(g, 0, 1).unwrap();
        ai.air_surge_proves_capture(g, 0, ai.air_surge_plan.as_ref().unwrap(), &opening)
    }

    #[test]
    fn a_strike_phase_wing_can_prove_its_own_declaration() {
        let (mut g, mut ai, cid, wing, _) = front();
        assert!(ai.declaration_lacks_a_capture(&g, 0, 1));
        assert!(proves(&g, &ai));
        assert!(!g.is_at_war(0, 1));
        assert_eq!(g.cities[&cid].wall_hp, 400);
        assert!(wing.iter().all(|uid| g.units[uid].attacks_left > 0));
        assert!(ai.air_surge_opening(&mut g, 0, 1));
        assert!(g.is_at_war(0, 1));
        assert_eq!(
            g.cities[&cid].wall_hp, 400,
            "only the actual declaration is emitted"
        );
    }

    /// A Score seat's wing shows its capture in a duel, and only there.
    #[test]
    fn outside_the_domination_lane_only_a_duels_wing_proves_its_declaration() {
        let (mut g, mut ai, cid, _, _) = front_of(2, VictoryTarget::Score);
        assert_ne!(
            ai.active_victory_target(&g),
            Some(VictoryTarget::Domination)
        );
        assert!(
            ai.declaration_lacks_a_capture(&g, 0, 1),
            "land alone cannot"
        );
        assert!(proves(&g, &ai));
        assert!(ai.air_surge_opening(&mut g, 0, 1));
        assert!(g.is_at_war(0, 1));
        assert_eq!(g.cities[&cid].wall_hp, 400);
        let (g, ai, ..) = front_of(3, VictoryTarget::Score);
        assert!(!proves(&g, &ai), "three civilizations");
        let (g, ai, ..) = front_of(3, VictoryTarget::Domination);
        assert!(proves(&g, &ai), "the Domination lane needs no duel");
    }

    #[test]
    fn a_wing_without_routed_takers_or_ready_sorties_still_holds() {
        let (g, ai, _, wing, bodies) = front();
        let mut no_body = g.clone();
        no_body.spawn_test_unit("scout", 0, (15, 8));
        for uid in bodies {
            no_body.remove_unit(uid);
        }
        assert!(!proves(&no_body, &ai));
        let mut spent = g.clone();
        for uid in wing.iter().take(3) {
            spent.units.get_mut(uid).unwrap().attacks_left = 0;
        }
        assert!(!proves(&spent, &ai));
        let mut blocked = g.clone();
        Arc::make_mut(&mut blocked.blocked_strikes)
            .extend(wing.into_iter().take(3).map(|uid| (uid, TARGET)));
        assert!(!proves(&blocked, &ai));
    }

    #[test]
    fn a_wing_still_needs_a_fundable_and_survivable_war() {
        let (g, ai, cid, _, _) = front();
        let mut broke = g.clone();
        let origin = broke.player_city_ids(0)[0];
        Arc::make_mut(&mut broke.host_observed).insert(TARGET);
        broke.routes.push(TradeRoute {
            origin,
            dest: cid,
            owner: 0,
            ends: 200,
        });
        Arc::make_mut(&mut broke.observed_route_yields).insert(
            (origin, cid),
            Yields {
                gold: 110.0,
                ..Yields::default()
            },
        );
        broke.players[0].gold = 1.0;
        broke.players[0].gold_per_turn = 10.0;
        assert!(!proves(&broke, &ai));
        let mut dry = g.clone();
        dry.players[0].strategic_resources.clear();
        assert!(!proves(&dry, &ai));
        let mut covered = g.clone();
        let interceptor = covered.spawn_test_unit("mobile_sam", 1, TARGET);
        assert!(covered.rules.units[covered.units[&interceptor].kind].anti_air_strength > 0.0);
        assert!(!proves(&covered, &ai));
    }

    #[test]
    fn two_volley_schedules_do_not_share_a_ground_forecast() {
        let (mut g, ai, cid, _, _) = front();
        g.at_war.insert((0, 1));
        let early = AirVolley {
            walls: 201,
            health: 50,
        };
        let late = AirVolley {
            walls: 199,
            health: 20,
        };
        let _ = ai.declaration_land_and_air_take_city(&g, 0, cid, 400, &[early, late]);
        assert_eq!(ai.assault_forecasts_computed(&g), 1);
        let _ = ai.declaration_land_and_air_take_city(&g, 0, cid, 400, &[late, early]);
        assert_eq!(ai.assault_forecasts_computed(&g), 2);
        let _ = ai.declaration_land_and_air_take_city(&g, 0, cid, 400, &[early, late]);
        assert_eq!(ai.assault_forecasts_computed(&g), 2);
    }

    #[test]
    #[ignore = "read an archived native decision frame and its known surge objective"]
    fn native_opening_proof_replay() {
        use crate::mirror::{snapshot_from_events_at, state_from_events, LiveMirror};
        let directory = std::env::var("CIVVIS_WING_REPLAY").expect("native event-log path");
        let events = std::path::Path::new(&directory);
        let turn = std::env::var("CIVVIS_WING_REPLAY_TURN")
            .expect("native replay turn")
            .parse()
            .unwrap();
        let name = std::env::var("CIVVIS_WING_REPLAY_CITY").expect("native objective name");
        let snapshot = snapshot_from_events_at(events, Some(turn)).unwrap();
        let state = state_from_events(events, Some(turn)).unwrap();
        let board = LiveMirror::new(&snapshot, &state, 3, 1, 250, 4);
        let g = &board.game;
        let city = g.cities.values().find(|city| city.name == name).unwrap();
        let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
        let journal = crate::reasoning::Journal::recording();
        ai.attach_journal(journal.handle());
        ai.enable_air_surge_2();
        ai.enable_declaration_needs_a_capture();
        let (body_unit, body_is_cavalry) = AdvancedAi::air_surge_body(g, 0).unwrap();
        let plan = AirSurge {
            target_player: city.owner,
            objective_city: city.id,
            objective_pos: city.pos,
            body_unit,
            body_is_cavalry,
            opened_at_war: false,
            phase: AirSurgePhase::Strike,
            appointed_turn: turn,
            tech_turn: None,
            declared_turn: None,
            last_reviewed_turn: turn,
            recovery_assessments: 0,
        };
        let stock = ai.capture_verdict(g, 0, city.owner);
        let status = ai.air_surge_status(g, 0, &plan);
        let opening = ai.preferred_war_opening_ungated(g, 0, city.owner);
        let proof = opening
            .as_ref()
            .is_some_and(|action| ai.air_surge_proves_capture(g, 0, &plan, action));
        let mut planned = g.speculative_clone();
        ai.air_surge_plan = Some(plan);
        ai.air_surge_opening(&mut planned, 0, city.owner);
        let declared = planned.is_at_war(0, city.owner);
        eprintln!(
            "t{turn} {name}: proof {proof}; stock {stock:?}; status {status:?}; legal {opening:?}; visible {}; declares {declared}",
            g.player_visibility(0).contains(&city.pos)
        );
        for thought in journal.since(0).thoughts {
            eprintln!("{} | {}", thought.headline, thought.detail);
        }
    }
}
