use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::Ai;
use crate::game::{CongressResolution, CongressSession, Item, PlanningRole};
use crate::name;

fn flat_board(seed: u64) -> Game {
    let mut g = Game::new_full(2, 30, 20, seed, 250, 0, false);
    g.barb_pid = None;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    g.map.clear_rivers();
    let all_pos: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(all_pos.iter().copied());
    g.players[1].explored.extend(all_pos);
    g.found_city_for(0, (4, 10), None);
    g.found_city_for(1, (22, 10), None);
    g.record_contact(0, 1);
    g.board_written();
    g
}

fn replay_with_cap(g: &mut Game, pid: usize, orders: &[(usize, Action)], cap: usize) {
    for &(seat, ref action) in orders.iter().take(cap) {
        if g.current != pid || g.is_finished() {
            break;
        }
        if seat == pid && !matches!(action, Action::EndTurn) {
            g.apply(pid, action).expect("scheduled action must apply");
        }
    }
}

#[test]
fn off_by_default_and_exact_no_op_when_disabled() {
    opt_in_off_in_both_controllers("timed-turn-orders", |ai| ai.timed_turn_orders);

    let mut deployed = AdvancedAi::new();
    deployed.enable_engine_repairs();
    assert!(!deployed.timed_turn_orders);

    let mut g_default = Game::new_full(2, 28, 18, 81_401, 250, 0, false);
    assert!(!deployed.timed_turn_orders_on(&g_default));
    g_default.turn_structure = crate::setup::TurnStructure::Simultaneous;
    assert!(!deployed.timed_turn_orders_on(&g_default));
    let mut g_off = g_default.clone();
    let mut ai_default = AdvancedAi::new();
    ai_default.enable_engine_repairs();
    ai_default.disable_timed_turn_orders();
    let mut ai_explicit_off = AdvancedAi::new();
    ai_explicit_off.enable_engine_repairs();
    ai_explicit_off.enable_timed_turn_orders();
    ai_explicit_off.disable_timed_turn_orders();

    ai_default.take_turn(&mut g_default, 0);
    ai_explicit_off.take_turn(&mut g_off, 0);
    assert_eq!(
        g_default.log.since(0).collect::<Vec<_>>(),
        g_off.log.since(0).collect::<Vec<_>>(),
        "disabled gene must leave the turn log byte-for-byte identical"
    );
}

#[test]
fn sequential_turns_remain_untouched_even_when_armed() {
    let mut g_seq = flat_board(81_415);
    assert_eq!(
        g_seq.turn_structure,
        crate::setup::TurnStructure::Sequential
    );
    g_seq.turn = 150;
    g_seq.players[0].research = Some("mining".into());
    g_seq.players[0].civic = Some("early_empire".into());
    g_seq.players[0].civics.extend([
        name!("code_of_laws"),
        name!("craftsmanship"),
        name!("foreign_trade"),
    ]);
    g_seq.players[0].government = Some("chiefdom".into());
    g_seq.players[0].gold = 300.0;
    g_seq.players[0].diplomatic_favor = 200.0;
    g_seq.players[1].diplomatic_favor = 200.0;
    g_seq.players[0].explored.retain(|&(x, _)| x < 16);
    let mut first_scout = 0;
    for idx in 0..6 {
        let uid = g_seq.spawn_unit("scout", 0, (13, 4 + idx * 2));
        if idx == 0 {
            first_scout = uid;
        }
    }
    g_seq.congress = Some(CongressSession {
        convened: 150,
        closes: 155,
        resolutions: vec![CongressResolution {
            id: "world_leader".into(),
            title: "World Leader".into(),
            choices: vec!["A:0".into(), "B:0".into(), "A:1".into(), "B:1".into()],
            ballots: Default::default(),
        }],
    });
    g_seq.board_written();

    let mut ai_armed = AdvancedAi::targeting(VictoryTarget::Science);
    ai_armed.set_fog_honest(true);
    ai_armed.enable_tournament_ballots();
    ai_armed.set_rival_votes_host_world_leader(95_315);
    ai_armed.enable_timed_turn_orders();
    assert!(ai_armed.timed_turn_orders);
    assert!(!ai_armed.timed_turn_orders_on(&g_seq));

    // Direct `prepare_timed_turn_orders` refuses sequential boards even on a valid 2-step visible walk.
    let mut seq_before = g_seq.player_decision_view(0);
    seq_before.set_planning_role(PlanningRole::Seat);
    let walk = [
        (
            0,
            Action::Move {
                unit: first_scout,
                to: (12, 4),
            },
        ),
        (
            0,
            Action::Move {
                unit: first_scout,
                to: (11, 4),
            },
        ),
    ];
    let mut seq_after = seq_before.clone();
    for (_, action) in &walk {
        seq_after.apply(0, action).unwrap();
    }
    let walk_refs: Vec<&(usize, Action)> = walk.iter().collect();
    assert!(
        ai_armed
            .prepare_timed_turn_orders(&seq_before, &seq_after, 0, &walk_refs, true)
            .is_none(),
        "sequential board must short-circuit prepare_timed_turn_orders"
    );
    let mut sim_before = seq_before.clone();
    sim_before.turn_structure = crate::setup::TurnStructure::Simultaneous;
    let mut sim_after = seq_after.clone();
    sim_after.turn_structure = crate::setup::TurnStructure::Simultaneous;
    assert!(
        ai_armed
            .prepare_timed_turn_orders(&sim_before, &sim_after, 0, &walk_refs, true)
            .is_some(),
        "identical walk compresses once TurnStructure::Simultaneous is active"
    );

    // Full sequential `take_turn` leaves `finish_tournament_ballots` and the entire order stream untouched.
    let mut g_seq_off = g_seq.clone();
    let mut ai_off = AdvancedAi::targeting(VictoryTarget::Science);
    ai_off.set_fog_honest(true);
    ai_off.enable_tournament_ballots();
    ai_off.set_rival_votes_host_world_leader(95_315);
    ai_off.disable_timed_turn_orders();
    let mark_off = g_seq_off.log.len();
    ai_off.take_turn(&mut g_seq_off, 0);
    let seq_off_log: Vec<(usize, Action)> = g_seq_off.log.since(mark_off).cloned().collect();

    let mut g_seq_on = g_seq.clone();
    let mark_on = g_seq_on.log.len();
    ai_armed.take_turn(&mut g_seq_on, 0);
    let seq_on_log: Vec<(usize, Action)> = g_seq_on.log.since(mark_on).cloned().collect();
    assert_eq!(
        seq_on_log, seq_off_log,
        "armed timed-turn-orders must be a byte-identical no-op on TurnStructure::Sequential"
    );
    let seq_vote_pos = seq_on_log
        .iter()
        .position(|(_, a)| matches!(a, Action::CongressVote { .. }))
        .expect("sequential turn still casts deferred tournament ballot at turn tail");
    assert!(
        seq_vote_pos > 0,
        "sequential turn keeps finish_tournament_ballots at the post-frame tail"
    );
    assert!(
        !seq_on_log
            .iter()
            .any(|(_, a)| matches!(a, Action::MoveTo { .. })),
        "sequential turn does not rewrite step moves into Action::MoveTo"
    );

    // Switching the exact same board to Simultaneous activates scheduling and walk compression.
    let mut g_sim_on = g_seq;
    g_sim_on.turn_structure = crate::setup::TurnStructure::Simultaneous;
    assert!(ai_armed.timed_turn_orders_on(&g_sim_on));
    let mut ai_sim = AdvancedAi::targeting(VictoryTarget::Science);
    ai_sim.set_fog_honest(true);
    ai_sim.enable_tournament_ballots();
    ai_sim.set_rival_votes_host_world_leader(95_315);
    ai_sim.enable_timed_turn_orders();
    let mark_sim = g_sim_on.log.len();
    ai_sim.take_turn(&mut g_sim_on, 0);
    let sim_actions: Vec<Action> = g_sim_on
        .log
        .since(mark_sim)
        .map(|(_, a)| a.clone())
        .collect();
    assert!(matches!(sim_actions[0], Action::CongressVote { .. }));
    assert!(sim_actions
        .iter()
        .any(|a| matches!(a, Action::MoveTo { .. })));
}

#[test]
fn visible_multi_step_moves_compress_to_move_to_and_refuse_unsafe_joins() {
    let mut g = flat_board(81_402);
    // Spotter keeps (9, 10) visible before the horseman sets out.
    let _spotter = g.spawn_unit("scout", 0, (10, 11));
    let scout = g.spawn_unit("horseman", 0, (6, 10));
    let mut view = g.player_decision_view(0);
    view.set_planning_role(PlanningRole::Seat);

    let three_steps = [
        Action::Move {
            unit: scout,
            to: (7, 10),
        },
        Action::Move {
            unit: scout,
            to: (8, 10),
        },
        Action::Move {
            unit: scout,
            to: (9, 10),
        },
    ];
    let (joined, count) =
        join_visible_moves(&view, 0, &three_steps).expect("three visible grassland steps join");
    assert_eq!(count, 3);
    assert_eq!(
        joined,
        Action::MoveTo {
            unit: scout,
            to: (9, 10),
        }
    );

    let mut step_by_step = view.clone();
    for step in &three_steps {
        step_by_step.apply(0, step).unwrap();
    }
    let mut single_order = view.clone();
    single_order.apply(0, &joined).unwrap();
    assert_eq!(
        single_order.units[&scout].pos,
        step_by_step.units[&scout].pos
    );
    assert_eq!(
        single_order.units[&scout].moves_left,
        step_by_step.units[&scout].moves_left
    );
    assert_eq!(single_order.log.len() + 2, step_by_step.log.len());

    // Direction reversal cannot compress into a single MoveTo.
    let reversal = [
        Action::Move {
            unit: scout,
            to: (7, 10),
        },
        Action::Move {
            unit: scout,
            to: (6, 10),
        },
    ];
    assert!(join_visible_moves(&view, 0, &reversal).is_none());

    // Different units cannot join.
    let other_scout = g.spawn_unit("scout", 0, (6, 11));
    let v_other = g.player_decision_view(0);
    let mixed_units = [
        Action::Move {
            unit: scout,
            to: (7, 10),
        },
        Action::Move {
            unit: other_scout,
            to: (7, 11),
        },
    ];
    assert!(join_visible_moves(&v_other, 0, &mixed_units).is_none());

    // Occupied destination tile refuses compression across the standing unit.
    let mut g_occ = flat_board(81_403);
    let walker = g_occ.spawn_unit("scout", 0, (6, 10));
    g_occ.units.get_mut(&walker).unwrap().moves_left = 3.0;
    let _blocker = g_occ.spawn_unit("warrior", 0, (7, 10));
    let v_occ = g_occ.player_decision_view(0);
    assert!(join_visible_moves(
        &v_occ,
        0,
        &[
            Action::Move {
                unit: walker,
                to: (7, 10),
            },
            Action::Move {
                unit: walker,
                to: (8, 10),
            },
        ]
    )
    .is_none());

    // City tile on the path refuses compression.
    let mut g_city = flat_board(81_404);
    let near_city = g_city.spawn_unit("scout", 0, (2, 10));
    g_city.units.get_mut(&near_city).unwrap().moves_left = 3.0;
    let v_city = g_city.player_decision_view(0);
    assert!(join_visible_moves(
        &v_city,
        0,
        &[
            Action::Move {
                unit: near_city,
                to: (3, 10),
            },
            Action::Move {
                unit: near_city,
                to: (4, 10),
            },
        ]
    )
    .is_none());

    // Unseen fog tile refuses compression past the sight horizon.
    let mut g_fog = flat_board(81_405);
    let explorer = g_fog.spawn_unit("warrior", 0, (10, 10));
    g_fog.units.get_mut(&explorer).unwrap().moves_left = 3.0;
    let v_fog = g_fog.player_decision_view(0);
    assert!(v_fog.player_can_see(0, (12, 10)));
    assert!(!v_fog.player_can_see(0, (13, 10)));
    let into_fog = [
        Action::Move {
            unit: explorer,
            to: (11, 10),
        },
        Action::Move {
            unit: explorer,
            to: (12, 10),
        },
        Action::Move {
            unit: explorer,
            to: (13, 10),
        },
    ];
    let (partial, n) = join_visible_moves(&v_fog, 0, &into_fog).unwrap();
    assert_eq!(n, 2);
    assert_eq!(
        partial,
        Action::MoveTo {
            unit: explorer,
            to: (12, 10),
        }
    );

    // Linked escort pair refuses compression.
    let mut g_link = flat_board(81_406);
    let guard = g_link.spawn_unit("scout", 0, (6, 10));
    let settler = g_link.spawn_unit("settler", 0, (6, 10));
    g_link.units.get_mut(&guard).unwrap().moves_left = 3.0;
    g_link.units.get_mut(&settler).unwrap().moves_left = 3.0;
    g_link.units.get_mut(&guard).unwrap().linked_to = Some(settler);
    g_link.units.get_mut(&settler).unwrap().linked_to = Some(guard);
    let v_link = g_link.player_decision_view(0);
    assert!(join_visible_moves(
        &v_link,
        0,
        &[
            Action::Move {
                unit: guard,
                to: (7, 10),
            },
            Action::Move {
                unit: guard,
                to: (8, 10),
            },
        ]
    )
    .is_none());
}

#[test]
fn policy_edit_reduction_collapses_churn_and_preserves_intervening_purchases_and_clock() {
    let col = Action::SlotPolicy {
        policy: name!("colonization"),
    };
    let un_col = Action::UnslotPolicy {
        policy: name!("colonization"),
    };
    let serf = Action::SlotPolicy {
        policy: name!("serfdom"),
    };
    let un_serf = Action::UnslotPolicy {
        policy: name!("serfdom"),
    };
    let ilkum = Action::SlotPolicy {
        policy: name!("ilkum"),
    };
    let un_ilkum = Action::UnslotPolicy {
        policy: name!("ilkum"),
    };
    let buy = Action::Buy {
        city: 1,
        unit: name!("builder"),
        formation: 0,
        currency: "gold".into(),
    };
    let mut churn = vec![
        col.clone(),
        un_col.clone(),
        ilkum.clone(),
        un_ilkum,
        serf.clone(),
        buy.clone(),
        un_serf.clone(),
        col.clone(),
    ];
    reduce_policy_edits(&mut churn);
    assert_eq!(churn, vec![serf, buy, un_serf, col]);

    // Exhaustive 4-card toggle check: minimal net unslot-then-slot count.
    let cards = [
        name!("serfdom"),
        name!("conscription"),
        name!("colonization"),
        name!("insulae"),
    ];
    for start in 0u8..16 {
        for edits in 0u32..256 {
            let mut expected = start;
            let mut orders = Vec::new();
            for index in 0..4 {
                let card = (edits >> (index * 2)) & 3;
                let policy = cards[card as usize];
                expected ^= 1 << card;
                orders.push(if expected & (1 << card) == 0 {
                    Action::UnslotPolicy { policy }
                } else {
                    Action::SlotPolicy { policy }
                });
            }
            reduce_policy_edits(&mut orders);
            let mut actual = start;
            for action in &orders {
                let (key, put) = policy_edit(action).unwrap();
                let bit = 1u8 << cards.iter().position(|&c| c == key).unwrap();
                assert_eq!(actual & bit == 0, put);
                actual ^= bit;
            }
            assert_eq!(expected, actual);
            assert_eq!(orders.len(), (start ^ expected).count_ones() as usize);
        }
    }

    // Paid policy clock safety: replay validation refuses any sequence whose
    // policy_clock.civic disagrees with the post-ordinary planning board.
    let mut g = flat_board(81_407);
    g.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g.turn = 40;
    g.players[0].civics.extend([
        name!("code_of_laws"),
        name!("craftsmanship"),
        name!("early_empire"),
        name!("feudalism"),
    ]);
    g.players[0].government = Some("chiefdom".into());
    g.players[0]
        .policies
        .extend([name!("discipline"), name!("god_king")]);
    g.players[0].policy_clock.civic = Some(38);
    g.players[0].policy_clock.opened = Some(38);
    g.players[0].policy_clock.changed = Some(38);
    g.players[0].gold = 500.0;
    assert!(g.policy_change_cost(0) > 0.0);

    let mut before = g.player_decision_view(0);
    before.set_planning_role(PlanningRole::Seat);
    let mut forged_after = before.clone();
    forged_after.players[0].policies.remove(&name!("god_king"));
    forged_after.players[0].policies.insert(name!("serfdom"));
    let raw_entries = [
        (
            0,
            Action::UnslotPolicy {
                policy: name!("god_king"),
            },
        ),
        (
            0,
            Action::SlotPolicy {
                policy: name!("serfdom"),
            },
        ),
    ];
    let refs: Vec<&(usize, Action)> = raw_entries.iter().collect();
    let mut ai = AdvancedAi::new();
    ai.enable_timed_turn_orders();
    assert!(
        ai.prepare_timed_turn_orders(&before, &forged_after, 0, &refs, true)
            .is_none(),
        "must reject any replay that turns a free policy draft into a paid civic unlock"
    );
}

#[test]
fn peaceful_scheduling_runs_founding_decisions_congress_victory_and_work_ahead_of_fifteen_scout_walks(
) {
    let mut g = flat_board(81_408);
    g.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g.turn = 80;
    g.players[0].research = None;
    g.players[0]
        .techs
        .extend([name!("mining"), name!("irrigation")]);
    g.players[0].religion = Some("buddhism".into());
    g.congress = Some(CongressSession {
        convened: 80,
        closes: 85,
        resolutions: vec![CongressResolution {
            id: "world_leader".into(),
            title: "World Leader".into(),
            choices: vec!["A:0".into(), "B:0".into()],
            ballots: Default::default(),
        }],
    });
    let home_city = g.player_city_ids(0)[0];
    g.cities.get_mut(&home_city).unwrap().queue.clear();

    // Fifteen routine scout walks placed ahead of every critical action.
    let mut routine_orders = Vec::new();
    for idx in 0..15 {
        let x = 2 + (idx % 10) * 2;
        let y = if idx < 10 { 3 } else { 5 };
        let scout = g.spawn_unit("scout", 0, (x, y));
        routine_orders.push((
            0,
            Action::Move {
                unit: scout,
                to: (x + 1, y),
            },
        ));
    }

    let _settler_spotter = g.spawn_unit("scout", 0, (14, 12));
    let settler = g.spawn_unit("settler", 0, (11, 10));
    g.units.get_mut(&settler).unwrap().moves_left = 3.0;
    let missionary = g.spawn_unit("missionary", 0, (21, 10));
    g.units.get_mut(&missionary).unwrap().religion = Some("buddhism".into());
    let farm_tile = (5, 10);
    if !g.cities[&home_city].owned_tiles.contains(&farm_tile) {
        g.cities
            .get_mut(&home_city)
            .unwrap()
            .owned_tiles
            .push(farm_tile);
    }
    g.map.tiles.get_mut(&farm_tile).unwrap().owner_city = Some(home_city);
    let builder = g.spawn_unit("builder", 0, (4, 11));
    g.board_written();

    let mut before = g.player_decision_view(0);
    before.set_planning_role(PlanningRole::Seat);

    let mut raw = routine_orders;
    raw.extend([
        (
            0,
            Action::Move {
                unit: settler,
                to: (12, 10),
            },
        ),
        (
            0,
            Action::Move {
                unit: settler,
                to: (13, 10),
            },
        ),
        (0, Action::FoundCity { unit: settler }),
        (
            0,
            Action::Research {
                tech: name!("pottery"),
            },
        ),
        (
            0,
            Action::CongressVote {
                resolution: name!("world_leader"),
                choice: "A:0".into(),
                votes: 1,
            },
        ),
        (0, Action::Spread { unit: missionary }),
        (
            0,
            Action::Move {
                unit: builder,
                to: farm_tile,
            },
        ),
        (
            0,
            Action::Improve {
                unit: builder,
                improvement: name!("farm"),
            },
        ),
        (
            0,
            Action::Produce {
                city: home_city,
                item: Item::Unit {
                    unit: name!("scout"),
                },
            },
        ),
    ]);

    let mut after = before.clone();
    for (_, action) in &raw {
        after.apply(0, action).unwrap();
    }

    let refs: Vec<&(usize, Action)> = raw.iter().collect();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_timed_turn_orders();
    let scheduled = ai
        .prepare_timed_turn_orders(&before, &after, 0, &refs, true)
        .expect("peaceful turn schedules and validates");

    // Settler's two steps compressed to one MoveTo + FoundCity + Research + CongressVote = 4 orders!
    assert_eq!(
        scheduled[0].1,
        Action::MoveTo {
            unit: settler,
            to: (13, 10),
        }
    );
    assert_eq!(scheduled[1].1, Action::FoundCity { unit: settler });
    assert_eq!(
        scheduled[2].1,
        Action::Research {
            tech: name!("pottery"),
        }
    );
    assert!(matches!(scheduled[3].1, Action::CongressVote { .. }));
    assert_eq!(scheduled[4].1, Action::Spread { unit: missionary });

    // Under a tight cap of 4 orders, the city is founded, research is picked,
    // and the World Congress vote is cast instead of being lost behind 15 scout walks.
    let mut capped = before.clone();
    replay_with_cap(&mut capped, 0, &scheduled, 4);
    assert!(capped.city_at((13, 10)).is_some(), "city founded in cap 4");
    assert_eq!(capped.players[0].research.as_deref(), Some("pottery"));
    assert!(
        capped.congress.as_ref().unwrap().resolutions[0]
            .ballots
            .contains_key(&0),
        "Congress ballot cast in cap 4"
    );

    // Extending cap to 8 also executes the Missionary spread, Builder approach + farm, and empty-queue Produce,
    // all still ahead of the 15 routine scout moves!
    let mut capped_work = before.clone();
    replay_with_cap(&mut capped_work, 0, &scheduled, 8);
    assert_eq!(
        capped_work.map.tiles[&farm_tile].improvement,
        Some(name!("farm"))
    );
    assert!(!capped_work.cities[&home_city].queue.is_empty());
}

#[test]
fn culture_concert_and_tournament_ballots_land_inside_frame_budget() {
    // Part 1: Culture target promotes Rock Band PerformConcert ahead of 15 scout walks.
    let mut g = flat_board(81_409);
    let rival_city = g.player_city_ids(1)[0];
    let campus_pos = (21, 10);
    if !g.cities[&rival_city].owned_tiles.contains(&campus_pos) {
        g.cities
            .get_mut(&rival_city)
            .unwrap()
            .owned_tiles
            .push(campus_pos);
    }
    {
        let tile = g.map.tiles.get_mut(&campus_pos).unwrap();
        tile.owner_city = Some(rival_city);
        tile.district = Some(name!("campus"));
    }
    g.cities
        .get_mut(&rival_city)
        .unwrap()
        .districts
        .insert(name!("campus"), campus_pos);
    g.cities
        .get_mut(&rival_city)
        .unwrap()
        .buildings
        .push(name!("university"));
    let band = g.spawn_unit("rock_band", 0, campus_pos);
    g.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(name!("indie"));

    let mut orders = Vec::new();
    for idx in 0..15 {
        let x = 2 + (idx % 10) * 2;
        let y = if idx < 10 { 3 } else { 5 };
        let scout = g.spawn_unit("scout", 0, (x, y));
        orders.push(Action::Move {
            unit: scout,
            to: (x + 1, y),
        });
    }
    orders.push(Action::PerformConcert { unit: band });
    g.board_written();
    let v = g.player_decision_view(0);
    schedule_orders(&v, 0, &mut orders, Some(VictoryTarget::Culture));
    assert_eq!(orders[0], Action::PerformConcert { unit: band });

    // Part 2: Full `take_turn` with `tournament_ballots` and a deferred
    // `world_leader` ballot logs `CongressVote` inside the frame and prioritizes
    // it ahead of routine walks when `timed-turn-orders` is on.
    let mut g_turn = flat_board(81_410);
    g_turn.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g_turn.turn = 150;
    g_turn.players[0].research = Some("mining".into());
    g_turn.players[0].civic = Some("early_empire".into());
    g_turn.players[0].civics.extend([
        name!("code_of_laws"),
        name!("craftsmanship"),
        name!("foreign_trade"),
    ]);
    g_turn.players[0].government = Some("chiefdom".into());
    g_turn.players[0].gold = 300.0;
    g_turn.players[0].diplomatic_favor = 200.0;
    g_turn.players[1].diplomatic_favor = 200.0;
    g_turn.players[0].explored.retain(|&(x, _)| x < 16);
    for idx in 0..6 {
        g_turn.spawn_unit("scout", 0, (13, 4 + idx * 2));
    }
    g_turn.congress = Some(CongressSession {
        convened: 150,
        closes: 155,
        resolutions: vec![CongressResolution {
            id: "world_leader".into(),
            title: "World Leader".into(),
            choices: vec!["A:0".into(), "B:0".into(), "A:1".into(), "B:1".into()],
            ballots: Default::default(),
        }],
    });
    g_turn.board_written();

    let mut g_off = g_turn.clone();
    let mut ai_off = AdvancedAi::targeting(VictoryTarget::Science);
    ai_off.set_fog_honest(true);
    ai_off.enable_tournament_ballots();
    ai_off.set_rival_votes_host_world_leader(95_310);
    ai_off.disable_timed_turn_orders();
    let mark_off = g_off.log.len();
    ai_off.take_turn(&mut g_off, 0);
    let off_actions: Vec<Action> = g_off.log.since(mark_off).map(|(_, a)| a.clone()).collect();
    let pos_off = off_actions
        .iter()
        .position(|a| matches!(a, Action::CongressVote { .. }))
        .expect("off arm votes");
    assert!(
        pos_off > 0,
        "off arm logs policy/diplomatic actions ahead of CongressVote: {off_actions:?}"
    );

    let mut g_on = g_turn;
    let mut ai_on = AdvancedAi::targeting(VictoryTarget::Science);
    ai_on.set_fog_honest(true);
    ai_on.enable_tournament_ballots();
    ai_on.set_rival_votes_host_world_leader(95_310);
    ai_on.enable_timed_turn_orders();
    let mark_on = g_on.log.len();
    ai_on.take_turn(&mut g_on, 0);
    let on_actions: Vec<Action> = g_on.log.since(mark_on).map(|(_, a)| a.clone()).collect();
    let pos_on = on_actions
        .iter()
        .position(|a| matches!(a, Action::CongressVote { .. }))
        .expect("on arm votes inside scheduled frame");
    assert!(
        pos_on < pos_off,
        "timed-turn-orders must move CongressVote ahead of routine orders ({pos_on} vs {pos_off}); off={off_actions:?} on={on_actions:?}"
    );
    assert_eq!(
        pos_on, 0,
        "CongressVote scheduled first when research/civic are set"
    );
    assert!(
        on_actions.iter().any(|a| matches!(a, Action::MoveTo { .. })),
        "visible multi-step scout walks compress into Action::MoveTo inside take_turn: {on_actions:?}"
    );
}

#[test]
fn peaceful_reordering_remaps_provisional_ids_when_founding_moves_ahead_of_purchase() {
    let mut g = flat_board(81_411);
    g.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g.players[0].gold = 1_000.0;
    let capital = g.player_city_ids(0)[0];
    let settler = g.spawn_unit("settler", 0, (12, 10));
    g.board_written();

    let mut before = g.player_decision_view(0);
    before.set_planning_role(PlanningRole::Seat);

    // Original order: Buy builder (gets next_id), then FoundCity (gets next_id + 1),
    // then Produce in the newly founded city (next_id + 1).
    let mut after = before.clone();
    let buy = Action::Buy {
        city: capital,
        unit: name!("builder"),
        formation: 0,
        currency: "gold".into(),
    };
    after.apply(0, &buy).unwrap();
    let found = Action::FoundCity { unit: settler };
    let expected_new_city_id = after.next_id;
    after.apply(0, &found).unwrap();
    assert!(after.cities.contains_key(&expected_new_city_id));
    let produce_new = Action::Produce {
        city: expected_new_city_id,
        item: Item::Unit {
            unit: name!("scout"),
        },
    };
    after.apply(0, &produce_new).unwrap();

    let raw = [(0, buy), (0, found), (0, produce_new)];
    let refs: Vec<&(usize, Action)> = raw.iter().collect();
    let mut ai = AdvancedAi::new();
    ai.enable_timed_turn_orders();
    let scheduled = ai
        .prepare_timed_turn_orders(&before, &after, 0, &refs, true)
        .expect("FoundCity moves ahead of Buy and remaps newly created city id");
    assert_eq!(scheduled[0].1, Action::FoundCity { unit: settler });

    let mut exec = before.clone();
    for &(seat, ref action) in &scheduled {
        exec.apply(seat, action).unwrap();
    }
    let planted = exec.city_at((12, 10)).expect("new city exists");
    assert_eq!(
        exec.cities[&planted].queue,
        vec![Item::Unit {
            unit: name!("scout"),
        }]
    );
}

#[test]
fn war_scheduling_captures_and_keeps_city_under_four_order_cap_ahead_of_fifteen_rear_orders() {
    let mut g = flat_board(81_412);
    g.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[0].gold = 500.0;
    g.players[0].techs.extend([
        name!("mining"),
        name!("archery"),
        name!("masonry"),
        name!("bronze_working"),
        name!("iron_working"),
    ]);

    // Player 0 owns a walled front city within range 2 of the enemy screen on row 10 so
    // CityStrike + Archer Ranged + Swordsman Move + Attack capture the city cleanly.
    let front_city = g.found_city_for(0, (17, 10), None);
    {
        let fc = g.cities.get_mut(&front_city).unwrap();
        fc.buildings.push(name!("walls"));
        fc.wall_hp = 50;
    }
    let target_pos = (20, 10);
    let target_city_2 = g.found_city_for(1, target_pos, None);
    {
        let c = g.cities.get_mut(&target_city_2).unwrap();
        c.hp = 20;
        c.wall_hp = 0;
    }
    let blocker = g.spawn_unit("warrior", 1, (19, 10));
    g.units.get_mut(&blocker).unwrap().hp = 1;

    let archer = g.spawn_unit("archer", 0, (22, 10));
    let swordsman = g.spawn_unit("swordsman", 0, (18, 10));
    g.units.get_mut(&swordsman).unwrap().moves_left = 2.0;

    // Fifteen rear civilian / economic / scout orders placed BEFORE the siege volley.
    let mut raw = Vec::new();
    let home_city = g.player_city_ids(0)[0];
    g.cities
        .get_mut(&home_city)
        .unwrap()
        .queue
        .push(Item::Unit {
            unit: name!("warrior"),
        });
    for idx in 0..14 {
        let x = 2 + (idx % 7) * 2;
        let y = if idx < 7 { 3 } else { 5 };
        let scout = g.spawn_unit("scout", 0, (x, y));
        raw.push((
            0,
            Action::Move {
                unit: scout,
                to: (x + 1, y),
            },
        ));
    }
    raw.push((
        0,
        Action::Produce {
            city: home_city,
            item: Item::Unit {
                unit: name!("scout"),
            },
        },
    ));

    // Combat sequence at the tail of the turn: CityStrike clears the 1-HP screen
    // on (19, 10), Archer softens the city, Swordsman steps onto (19, 10) and captures.
    raw.extend([
        (
            0,
            Action::CityStrike {
                city: front_city,
                target: (19, 10),
            },
        ),
        (
            0,
            Action::Ranged {
                unit: archer,
                target: target_pos,
            },
        ),
        (
            0,
            Action::Move {
                unit: swordsman,
                to: (19, 10),
            },
        ),
        (
            0,
            Action::Attack {
                unit: swordsman,
                target: target_pos,
            },
        ),
        (
            0,
            Action::KeepCity {
                city: target_city_2,
            },
        ),
    ]);

    g.board_written();
    let mut before = g.player_decision_view(0);
    before.set_planning_role(PlanningRole::Seat);
    let mut after = before.clone();
    for (_, action) in &raw {
        after.apply(0, action).unwrap();
    }
    assert_eq!(after.cities[&target_city_2].owner, 0);

    let refs: Vec<&(usize, Action)> = raw.iter().collect();
    let mut ai = AdvancedAi::new();
    ai.enable_timed_turn_orders();
    let scheduled = ai
        .prepare_timed_turn_orders(&before, &after, 0, &refs, true)
        .expect("war turn schedules combat and capture first");

    assert!(matches!(scheduled[0].1, Action::CityStrike { .. }));
    assert!(matches!(scheduled[1].1, Action::Ranged { .. }));
    assert_eq!(
        scheduled[2].1,
        Action::Move {
            unit: swordsman,
            to: (19, 10),
        }
    );
    assert_eq!(
        scheduled[3].1,
        Action::Attack {
            unit: swordsman,
            target: target_pos,
        }
    );
    assert_eq!(
        scheduled[4].1,
        Action::KeepCity {
            city: target_city_2,
        }
    );

    // Under a 4-order cap (plus mandatory KeepCity disposition), the enemy city
    // is captured instead of truncated behind 15 rear orders!
    let mut capped = before.clone();
    replay_with_cap(&mut capped, 0, &scheduled, 4);
    assert_eq!(
        capped.cities[&target_city_2].owner, 0,
        "city must be captured within the first 4 orders"
    );
    capped
        .apply(
            0,
            &Action::KeepCity {
                city: target_city_2,
            },
        )
        .unwrap();
    assert!(capped.cities[&target_city_2].captured_from.is_none());
}

#[test]
fn war_fallback_preserves_dependent_tile_vacating_chains() {
    // Case 1: Melee attacker at (19, 10) kills a 5-HP enemy at (20, 10) and advances
    // onto (20, 10), vacating (19, 10) so Archer at (18, 10) can step onto (19, 10)
    // and shoot (21, 10). Split bombardment-before-melee conflicts on (19, 10), so
    // the unified-combat fallback keeps Melee -> Ranged order while still moving
    // both combat units ahead of 15 rear scout walks!
    let mut g = flat_board(81_413);
    g.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let enemy = g.spawn_unit("warrior", 1, (20, 10));
    g.units.get_mut(&enemy).unwrap().hp = 5;
    let enemy_rear = g.spawn_unit("warrior", 1, (21, 10));
    g.units.get_mut(&enemy_rear).unwrap().hp = 90;

    let melee = g.spawn_unit("swordsman", 0, (19, 10));
    let archer = g.spawn_unit("archer", 0, (18, 10));
    let mut raw = Vec::new();
    for idx in 0..15 {
        let x = 2 + (idx % 8) * 2;
        let y = if idx < 8 { 3 } else { 5 };
        let scout = g.spawn_unit("scout", 0, (x, y));
        raw.push((
            0,
            Action::Move {
                unit: scout,
                to: (x + 1, y),
            },
        ));
    }
    raw.extend([
        (
            0,
            Action::Attack {
                unit: melee,
                target: (20, 10),
            },
        ),
        (
            0,
            Action::Move {
                unit: archer,
                to: (19, 10),
            },
        ),
        (
            0,
            Action::Ranged {
                unit: archer,
                target: (21, 10),
            },
        ),
    ]);

    g.board_written();
    let mut before = g.player_decision_view(0);
    before.set_planning_role(PlanningRole::Seat);
    let mut after = before.clone();
    for (_, action) in &raw {
        after.apply(0, action).unwrap();
    }

    let refs: Vec<&(usize, Action)> = raw.iter().collect();
    let mut ai = AdvancedAi::new();
    ai.enable_timed_turn_orders();
    let scheduled = ai
        .prepare_timed_turn_orders(&before, &after, 0, &refs, true)
        .expect("unified-combat fallback resolves melee-before-ranged tile vacating");

    assert_eq!(
        scheduled[0].1,
        Action::Attack {
            unit: melee,
            target: (20, 10),
        }
    );
    assert_eq!(
        scheduled[1].1,
        Action::Move {
            unit: archer,
            to: (19, 10),
        }
    );
    assert_eq!(
        scheduled[2].1,
        Action::Ranged {
            unit: archer,
            target: (21, 10),
        }
    );

    // Case 2: Retreating military Scout on (19, 10) must vacate (19, 10) before Archer
    // can step onto (19, 10) and fire (same military stacking layer). Both war
    // schedules conflict on (19, 10), so fallback preserves the original dependent
    // order while still compressing the Scout's 2-step visible retreat into MoveTo!
    let mut g2 = flat_board(81_414);
    g2.turn_structure = crate::setup::TurnStructure::Simultaneous;
    g2.at_war.insert((0, 1));
    g2.at_war.insert((1, 0));
    let _target = g2.spawn_unit("warrior", 1, (21, 10));
    let _spotter = g2.spawn_unit("scout", 0, (19, 14));
    let retreating = g2.spawn_unit("scout", 0, (19, 10));
    g2.units.get_mut(&retreating).unwrap().moves_left = 2.0;
    let archer2 = g2.spawn_unit("archer", 0, (18, 10));
    let raw2 = [
        (
            0,
            Action::Move {
                unit: retreating,
                to: (19, 11),
            },
        ),
        (
            0,
            Action::Move {
                unit: retreating,
                to: (19, 12),
            },
        ),
        (
            0,
            Action::Move {
                unit: archer2,
                to: (19, 10),
            },
        ),
        (
            0,
            Action::Ranged {
                unit: archer2,
                target: (21, 10),
            },
        ),
    ];
    g2.board_written();
    let mut before2 = g2.player_decision_view(0);
    before2.set_planning_role(PlanningRole::Seat);
    let mut after2 = before2.clone();
    for (_, action) in &raw2 {
        after2.apply(0, action).unwrap();
    }
    let refs2: Vec<&(usize, Action)> = raw2.iter().collect();
    let fallback = ai
        .prepare_timed_turn_orders(&before2, &after2, 0, &refs2, true)
        .expect("fallback preserves military tile-vacating dependency and compresses retreat walk");
    assert_eq!(fallback.len(), 3);
    assert_eq!(
        fallback[0].1,
        Action::MoveTo {
            unit: retreating,
            to: (19, 12),
        }
    );
    assert_eq!(
        fallback[1].1,
        Action::Move {
            unit: archer2,
            to: (19, 10),
        }
    );
    assert_eq!(
        fallback[2].1,
        Action::Ranged {
            unit: archer2,
            target: (21, 10),
        }
    );
}
