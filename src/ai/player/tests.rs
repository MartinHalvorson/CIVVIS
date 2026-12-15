use super::*;
use crate::ai::{run_game, Ai};

#[cfg(any())]
fn a_clean_opening_volley_leaves_a_refusal_only_seat_its_ordinary_orders() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    let found = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::FoundCity { .. }))
        .unwrap();
    game.apply(0, &found).unwrap();
    let city = game.player_city_ids(0)[0];
    game.cities.get_mut(&city).unwrap().queue.clear();
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    let target = game.spawn_unit("warrior", 1, (8, 6));
    game.units.get_mut(&target).unwrap().hp = 1;
    let archer = game.spawn_unit("archer", 0, (7, 6));
    game.set_fog_memory(true);
    let mut ai = AdvancedAi::new();
    ai.enable_refusals_alone_reopen_the_turn();
    let mut view = game.player_decision_view(0);
    let mapped = view.units.keys().map(|id| (*id, i64::from(*id))).collect();
    let opening = begin_player_turn(&mut ai.clone(), &mut view, 0, &mapped);
    assert!(opening.execution.iter().any(|(id, _)| *id == target));

    let start = game.log.len();
    take_turn(&mut ai, &mut game, 0);
    let orders: Vec<_> = game.log.since(start).map(|(_, a)| a).collect();
    let shot = orders
        .iter()
        .position(|a| matches!(a, Action::Ranged { unit, .. } if *unit == archer))
        .unwrap();
    assert!(!game.units.contains_key(&target));
    assert!(orders[shot + 1..]
        .iter()
        .any(|a| matches!(a, Action::Produce { city: id, .. } if *id == city)));
    assert!(!game.cities[&city].queue.is_empty());
    assert_eq!(refusal_count(&game, 0), 0);
    assert!(!game.players[0].counters.contains_key("player:replans"));
}

#[cfg(any())]
fn a_finishing_batch_can_fire_more_shots_than_the_replan_budget() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.at_war.insert((0, 1));
    let pos = (8, 6);
    let target = game.spawn_unit("warrior", 1, pos);
    game.units.get_mut(&target).unwrap().hp = 1000;
    let attackers: Vec<_> = crate::hex::neighbors(pos)
        .into_iter()
        .take(REPLAN_FRAMES + 2)
        .map(|pos| game.spawn_unit("archer", 0, pos))
        .collect();
    let finishing = super::super::finishing::WarFinishingVolley {
        execution: attackers
            .iter()
            .map(|unit| {
                (
                    target,
                    vec![Action::Ranged {
                        unit: *unit,
                        target: pos,
                    }],
                )
            })
            .collect(),
        ..Default::default()
    };
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .unwrap();
    let prior_research = game.players[0].research.clone();
    assert!(execute_frame(
        &mut game,
        0,
        &finishing,
        [(0, research)].iter()
    ));
    for unit in attackers {
        assert_eq!(game.units[&unit].attacks_left, 0);
    }
    assert_eq!(
        game.players[0].research, prior_research,
        "observe the full volley before ordinary planning"
    );
    assert!(!game.players[0].counters.contains_key("player:refused"));
}

#[cfg(any())]
fn ordinary_batches_keep_their_throughput_before_refreshing() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let founding = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::FoundCity { .. }))
        .unwrap();
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .unwrap();
    let prior_research = game.players[0].research.clone();
    assert!(execute_frame(
        &mut game,
        0,
        &Default::default(),
        [(0, founding), (0, research)].iter()
    ));
    assert_eq!(game.player_city_ids(0).len(), 1);
    assert_ne!(game.players[0].research, prior_research);
}

#[cfg(any())]
fn finishing_refusal_stops_other_lines_and_ordinary_orders() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let target = game.player_unit_ids(1)[0];
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .unwrap();
    let prior_research = game.players[0].research.clone();
    let finishing = super::super::finishing::WarFinishingVolley {
        execution: vec![
            (target, vec![Action::FoundCity { unit: u32::MAX }]),
            (target, vec![research.clone()]),
        ],
        ..Default::default()
    };
    assert!(execute_frame(
        &mut game,
        0,
        &finishing,
        [(0, research)].iter()
    ));
    assert_eq!(game.players[0].research, prior_research);
    assert_eq!(game.players[0].counters["player:refused"], 1);
}

#[cfg(any())]
fn refused_action_invalidates_batch_without_mutating_authoritative_assets() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let units = game.units.clone();
    let gold = game.players[0].gold;
    assert!(execute_observed_action(&mut game, 0, &Action::FoundCity { unit: u32::MAX }).is_none());
    assert_eq!(game.players[0].counters["player:refused"], 1);
    assert_eq!(game.players[0].gold, gold);
    assert_eq!(
        serde_json::to_value(game.units.values().collect::<Vec<_>>()).unwrap(),
        serde_json::to_value(units.values().collect::<Vec<_>>()).unwrap()
    );
}

#[cfg(any())]
fn successful_allocation_requires_new_observation_but_research_does_not() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    let research = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::Research { .. }))
        .unwrap();
    assert_eq!(
        execute_observed_action(&mut game, 0, &research),
        Some(false)
    );
    let founding = game
        .legal_actions(0)
        .into_iter()
        .find(|a| matches!(a, Action::FoundCity { .. }))
        .unwrap();
    assert_eq!(execute_observed_action(&mut game, 0, &founding), Some(true));
    assert_eq!(game.player_city_ids(0).len(), 1);
}

#[cfg(any())]
fn an_executor_never_applies_another_seats_plan_after_turn_changes() {
    let mut game = Game::new_full(2, 24, 16, 41, 20, 0, false);
    game.current = 1;
    let before = serde_json::to_value(&game).unwrap();
    assert!(execute_observed_action(&mut game, 0, &Action::EndTurn).is_none());
    assert_eq!(serde_json::to_value(&game).unwrap(), before);
}

#[cfg(any())]
fn targets_are_seeded_per_seat_without_consuming_genome_randomness() {
    let targets = parse_targets(TRAINING_TARGETS).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..100 {
        for seat in 0..6 {
            let target = target_for(seed, seat, &targets);
            assert_eq!(target, target_for(seed, seat, &targets));
            seen.insert(target.map_or("civvis", |t| t.as_str()));
        }
    }
    assert_eq!(seen.len(), targets.len());
    assert!(parse_targets("").is_err());
    assert!(parse_targets("science,typo").is_err());
}

#[cfg(any())]
fn production_adapters_plan_the_same_actions_from_the_same_observation() {
    for seed in [41, 73, 191] {
        let game = Game::new_full(2, 24, 16, seed, 20, 0, false);
        let mut native = AdvancedAi::new();
        native.enable_engine_repairs();
        let mut external = AdvancedAi::new();
        external.enable_live_bridge();
        assert!(native.uses_player_observation());
        assert!(external.uses_player_observation());
        let mut first = game.player_decision_view(0);
        let mut second = first.clone();
        let mapped = first.units.keys().map(|id| (*id, i64::from(*id))).collect();
        let (a, a_begin) = plan_frame(&mut native, &mut first, 0, &mapped);
        let (b, b_begin) = plan_frame(&mut external, &mut second, 0, &mapped);
        assert_eq!(a_begin, b_begin);
        assert_eq!(
            serde_json::to_value(a.actions).unwrap(),
            serde_json::to_value(b.actions).unwrap()
        );
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            serde_json::to_value(&second).unwrap()
        );
    }
}

#[cfg(any())]
fn all_six_observed_players_finish_a_native_game() {
    let mut game = Game::new_full(6, 40, 28, 392, 12, 0, false);
    let mut ais: Vec<AdvancedAi> = (0..game.players.len())
        .map(|_| {
            let mut ai = AdvancedAi::new();
            ai.enable_engine_repairs();
            ai
        })
        .collect();
    run_game(&mut game, &mut ais);
    assert!(game.winner.is_some());
    for pid in 0..6 {
        assert!(!game.players[pid].remembered_tiles.is_empty());
        assert!(
            !game.player_city_ids(pid).is_empty(),
            "seat {pid} never founded"
        );
    }
}

/// A production seat writes its notes (raids, campaigns, commitments) on the
/// view it plans on; the board keeps them. Before the board adopted them
/// every note but the executor's own `player:*` tallies was dropped with the
/// view, and every self-play row read 0 for them.
#[cfg(any())]
fn a_seats_notes_outlive_the_view_it_planned_on() {
    let mut game = Game::new_full(4, 32, 20, 4_242, 60, 0, false);
    let mut ais: Vec<AdvancedAi> = (0..game.players.len())
        .map(|_| {
            let mut ai = AdvancedAi::new();
            ai.enable_engine_repairs();
            ai
        })
        .collect();
    assert!(ais[0].uses_player_observation());
    while game.winner.is_none() && game.turn <= 60 {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
    }
    let planned: Vec<String> = (0..4)
        .flat_map(|pid| game.players[pid].counters.notes().keys().cloned())
        .filter(|key| !key.starts_with("player:"))
        .collect();
    assert!(
        !planned.is_empty(),
        "no seat kept a note it planned in 60 turns"
    );
}

/// What a fog-honest seat leaves on an empty queue at the end of its own
/// turn is lost: the engine processes a seat's cities in its next
/// `begin_turn`, and `process_city_with_upkeep` adds Production only to a
/// queue head. So the budget is read at exactly that moment, never at the
/// start of a turn (where every just-completed queue reads as idle).
///
/// The failure this guards is a planning view that offers what the
/// authoritative board refuses. The executor re-plans up to `REPLAN_FRAMES`
/// times, the same refused order comes back every frame, and the city ends
/// its turn empty. Measured before #3748 at Emperor over 100 turns, wonders
/// already finished in unseen cities cost those seats 8.71% of their
/// Production (worst seat 17.9%); after it, 0.17%.
#[cfg(any())]
fn fog_honest_seats_lose_almost_no_production_to_refused_orders() {
    use crate::game::GameOptions;
    let mut game = Game::new_with(GameOptions {
        speed: "online".to_string(),
        ..GameOptions::new(4, 44, 28, 3_750_002, 110, 3)
    });
    let majors = 4;
    let mut ais: Vec<AdvancedAi> = (0..game.players.len())
        .map(|_| {
            let mut ai = AdvancedAi::new();
            ai.enable_engine_repairs();
            ai
        })
        .collect();
    assert!(ais[0].uses_player_observation());
    game.set_fog_memory(true);
    game.set_war_ledger(false);
    let (mut lost, mut total) = (0.0_f64, 0.0_f64);
    let mut idle_turns = Vec::new();
    while game.winner.is_none() && game.turn <= game.max_turns {
        let pid = game.current;
        let turn = game.turn;
        let owned_before = game.player_city_ids(pid);
        let refused_before = game.players[pid]
            .counters
            .get("player:refused")
            .copied()
            .unwrap_or(0);
        let log_begin = game.log.len();
        ais[pid].take_turn(&mut game, pid);
        if pid < majors {
            for city in game.cities.values().filter(|city| city.owner == pid) {
                let production = game.city_yields(city.id).production;
                total += production;
                if city.queue.is_empty() {
                    lost += production;
                    let refused = game.players[pid]
                        .counters
                        .get("player:refused")
                        .copied()
                        .unwrap_or(0)
                        - refused_before;
                    let production_orders: Vec<_> = game.log.since(log_begin).filter(|(actor, action)| {
                        *actor == pid && matches!(action, Action::Produce { city: cid, .. } if *cid == city.id)
                    }).collect();
                    idle_turns.push(format!("turn {turn}, seat {pid}, city {}, Production {production:.2}, newly owned {}, refusals {refused}, production orders {production_orders:?}", city.id, !owned_before.contains(&city.id)));
                }
            }
        }
        if game.winner.is_none() && game.current == pid {
            let _ = game.apply(pid, &Action::EndTurn);
        }
    }
    assert!(total > 0.0, "the seats produced something");
    let share = lost / total;
    assert!(
        share < 0.005,
        "fog-honest seats ended {:.2}% of their city-turns' Production on an empty queue \
         ({lost:.0} of {total:.0}); an order the view offers is being refused by the board. \
         Idle city-turns: {idle_turns:?}",
        100.0 * share
    );
}

/// A production seat's view is its private planning world
/// (`PlanningRole::Seat`), so the plan's closing `EndTurn` only moves the
/// cursor. Everything the frame reads back from the view — the actions it
/// logged, the seat's notes, its governor settings, the turn and seat the
/// close leaves — is written before that close, so a view closed as a played
/// world (the whole next-seat upkeep, the monopoly census and every seat's
/// sight) plans exactly the same frame.
#[cfg(any())]
fn a_planning_copy_closed_as_a_seat_plans_the_same_frame() {
    use crate::game::PlanningRole;
    for seed in [41, 73, 191] {
        let mut game = Game::new_full(3, 28, 18, seed, 60, 0, false);
        let mut ais: Vec<AdvancedAi> = (0..game.players.len())
            .map(|_| {
                let mut ai = AdvancedAi::new();
                ai.enable_engine_repairs();
                ai
            })
            .collect();
        while game.winner.is_none() && game.turn <= 30 {
            let pid = game.current;
            ais[pid].take_turn(&mut game, pid);
        }
        let pid = game.current;
        let mut played = game.player_decision_view(pid);
        let mut seat = played.clone();
        seat.set_planning_role(PlanningRole::Seat);
        let mapped = played
            .units
            .keys()
            .map(|id| (*id, i64::from(*id)))
            .collect();
        let mut first = AdvancedAi::new();
        first.enable_engine_repairs();
        let mut second = AdvancedAi::new();
        second.enable_engine_repairs();
        let (a, a_begin) = plan_frame(&mut first, &mut played, pid, &mapped);
        let (b, b_begin) = plan_frame(&mut second, &mut seat, pid, &mapped);
        assert_eq!(a_begin, b_begin, "seed {seed}");
        let logged = |view: &Game, begin: usize| {
            serde_json::to_value(view.log.since(begin).collect::<Vec<_>>()).unwrap()
        };
        assert_eq!(
            logged(&played, a_begin),
            logged(&seat, b_begin),
            "seed {seed}"
        );
        assert!(
            matches!(seat.log.since(b_begin).last(), Some((seat_id, Action::EndTurn)) if *seat_id == pid),
            "seed {seed}: the plan did not close the turn"
        );
        assert_eq!(
            serde_json::to_value(a.actions).unwrap(),
            serde_json::to_value(b.actions).unwrap(),
            "seed {seed}"
        );
        assert_eq!(
            played.players[pid].counters.notes(),
            seat.players[pid].counters.notes(),
            "seed {seed}"
        );
        assert_eq!(
            played.players[pid].citizen_food_bias.to_bits(),
            seat.players[pid].citizen_food_bias.to_bits(),
            "seed {seed}"
        );
        assert_eq!(
            played.players[pid].city_directives, seat.players[pid].city_directives,
            "seed {seed}"
        );
        assert_eq!(
            (played.current, played.turn),
            (seat.current, seat.turn),
            "seed {seed}"
        );
        // Not vacuous: the played close did run a world turn the seat's
        // close skipped, and the two copies differ for it.
        assert_ne!(
            serde_json::to_value(&played).unwrap(),
            serde_json::to_value(&seat).unwrap(),
            "seed {seed}: the two closes did the same work"
        );
    }
}
