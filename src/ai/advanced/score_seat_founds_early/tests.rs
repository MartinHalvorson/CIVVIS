use super::*;

#[test]
fn score_seat_founds_early_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers("score-seat-founds-early", |ai| {
        ai.score_seat_founds_early
    });
}

/// Two majors, every unit removed: our capital, turn 30, and a Settler on a
/// land tile five to seven tiles out on which a city may be founded. No
/// hostile is on the board. Returns the game, the Settler and its tile.
fn walking_settler() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 32, 20, 936_431, 200, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|uid| game.units[uid].kind == "settler")
        .expect("fixture: a settler");
    game.apply(0, &Action::FoundCity { unit: settler })
        .expect("fixture: the capital founds");
    for pid in 0..2 {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    let capital = game.player_city_ids(0)[0];
    let home = game.cities[&capital].pos;
    let mut sites: Vec<Pos> = game
        .map
        .tiles
        .iter()
        .filter(|(pos, tile)| {
            (5..=7).contains(&game.wdist(**pos, home)) && !game.rules.is_water(tile)
        })
        .map(|(pos, _)| *pos)
        .collect();
    sites.sort();
    game.turn = 30;
    game.current = 0;
    for site in sites {
        let uid = game.spawn_unit("settler", 0, site);
        if game.can_found_city(uid) {
            return (game, uid, site);
        }
        game.remove_unit(uid);
    }
    panic!("fixture: a foundable tile five to seven tiles out");
}

fn seat(target: VictoryTarget, gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(target);
    if gene {
        ai.enable_score_seat_founds_early();
    }
    ai
}

/// The Settler set out `turns` turns ago.
fn set_out(ai: &mut AdvancedAi, game: &Game, uid: u32, turns: u32) {
    ai.settler_walk_started
        .insert(uid, game.turn.saturating_sub(turns));
}

/// Off, on another target, or inside its patience, the gene leaves the
/// Settler to the ordinary step.
#[test]
fn the_ordinary_step_runs_off_elsewhere_and_inside_the_patience() {
    let (game, uid, _) = walking_settler();
    let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
    for (mut ai, walked, why) in [
        (seat(VictoryTarget::Score, false), patience + 5, "off"),
        (
            seat(VictoryTarget::Domination, true),
            patience + 5,
            "another target",
        ),
        (
            seat(VictoryTarget::Score, true),
            patience - 1,
            "inside its patience",
        ),
    ] {
        set_out(&mut ai, &game, uid, walked);
        let mut board = game.clone();
        assert_eq!(
            ai.score_seat_founds_early_step(&mut board, 0, uid),
            None,
            "{why}"
        );
        assert_eq!(board.player_city_ids(0).len(), 1, "{why}");
        assert!(board.units.contains_key(&uid), "{why}");
    }
}

/// Past its patience on a Score seat, with no hostile in sight, the Settler
/// founds on the best site in reach: underfoot it founds at once, otherwise
/// it takes that site within four tiles and steps toward it.
#[test]
fn a_settler_past_its_patience_takes_the_best_safe_site_in_reach() {
    let (mut game, uid, here) = walking_settler();
    let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
    let mut ai = seat(VictoryTarget::Score, true);
    set_out(&mut ai, &game, uid, patience);
    let acted = ai.score_seat_founds_early_step(&mut game, 0, uid);
    assert_eq!(acted, Some(true), "the Settler acts for the score");
    let founded_here = game
        .player_city_ids(0)
        .iter()
        .any(|cid| game.cities[cid].pos == here);
    let retargeted = ai
        .settler_targets
        .get(&uid)
        .is_some_and(|site| game.wdist(*site, here) <= 4);
    assert!(
        founded_here || retargeted,
        "it founds underfoot or takes a site within four tiles"
    );
}

/// A Science or a Diplomatic seat acts as the Score seat does: the Settler
/// past its patience founds underfoot or takes a site within four tiles.
#[test]
fn every_peaceful_target_acts() {
    for target in [VictoryTarget::Science, VictoryTarget::Diplomacy] {
        let (mut game, uid, here) = walking_settler();
        let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
        let mut ai = seat(target, true);
        assert!(ai.score_seat_founds_early_on(&game));
        set_out(&mut ai, &game, uid, patience);
        let acted = ai.score_seat_founds_early_step(&mut game, 0, uid);
        assert_eq!(acted, Some(true), "{target:?} acts");
        let founded_here = game
            .player_city_ids(0)
            .iter()
            .any(|cid| game.cities[cid].pos == here);
        let retargeted = ai
            .settler_targets
            .get(&uid)
            .is_some_and(|site| game.wdist(*site, here) <= 4);
        assert!(founded_here || retargeted, "{target:?}");
    }
    let game = walking_settler().0;
    assert!(!seat(VictoryTarget::Domination, true).score_seat_founds_early_on(&game));
    assert!(!seat(VictoryTarget::Science, false).score_seat_founds_early_on(&game));
}

#[test]
fn early_walk_keeps_the_escort_while_a_fresh_sighting_covers_the_step() {
    let (mut game, uid, _) = walking_settler();
    game.remove_unit(uid);
    let here = game.cities[&game.player_city_ids(0)[0]].pos;
    let uid = game.spawn_test_unit("settler", 0, here);
    let guard = game.spawn_test_unit("archer", 0, here);
    game.units.get_mut(&guard).unwrap().moves_left = 0.0;
    game.at_war.insert((0, 1));
    game.at_war.insert((1, 0));
    let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
    let deadline = AdvancedAi::settler_walk_deadline_turns(&game);
    for (live, host, age, walked, waits) in [
        (true, true, 1, patience, true),
        (true, true, 2, deadline - 1, true),
        (true, true, 1, deadline, false),
        (true, true, 3, patience, false),
        (false, true, 1, patience, false),
        (true, false, 1, patience, false),
    ] {
        let mut board = game.clone();
        if host {
            board.host_observed = std::sync::Arc::new(board.map.tiles.keys().copied().collect());
        }
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_formationless_settler_shadow();
        if live {
            ai.enable_live_settler_capture_lessons();
        }
        set_out(&mut ai, &board, uid, walked);
        ai.bind_settler_guard(&board, uid, guard);
        let (site, _) = ai.stalled_settler_site(&board, 0, uid).unwrap();
        let step = board.route_step(uid, site, 0).unwrap();
        ai.hostile_last_seen.insert(
            91,
            RememberedHostile {
                pos: step,
                when: board.turn - age,
                owner: 1,
                kind: crate::name!("horseman"),
            },
        );
        assert_eq!(
            ai.score_seat_founds_early_step(&mut board, 0, uid),
            Some(!waits),
            "live={live} host={host} age={age} walked={walked}"
        );
        assert_eq!(board.units[&uid].pos, if waits { here } else { step });
        assert_eq!(ai.settler_targets.get(&uid), Some(&site));
    }
}

/// After the early window the gene stands aside.
#[test]
fn the_gene_stands_aside_after_the_early_window() {
    let (mut game, uid, _) = walking_settler();
    game.turn = game.standard_duration(SCORE_FOUNDS_EARLY_UNTIL_STANDARD) + 1;
    let patience = game.standard_duration(SCORE_FOUNDS_EARLY_PATIENCE_STANDARD);
    let mut ai = seat(VictoryTarget::Score, true);
    set_out(&mut ai, &game, uid, patience + 5);
    assert_eq!(ai.score_seat_founds_early_step(&mut game, 0, uid), None);
    assert_eq!(game.player_city_ids(0).len(), 1);
}

/// Flat approach from the capital, then rich wooded hills to the east.
fn early_sites(sites: &[Pos]) -> Game {
    let mut game = Game::new_full(2, 30, 18, 7926, 250, 0, true);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = tile.pos.0 >= 14;
        tile.feature = tile.hills.then(|| crate::name!("forest"));
        tile.resource = None;
    }
    game.current = 0;
    game.turn = 70;
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.found_city_for(0, (7, 8), None);
    game.barb_camps.clear();
    game.blocked_city_sites = std::sync::Arc::new(
        game.map
            .tiles
            .keys()
            .copied()
            .filter(|pos| !sites.contains(pos))
            .collect(),
    );
    game
}

#[test]
fn past_deadline_an_exposed_step_respects_a_barbarian_seen_last_turn() {
    let site = (11, 8);
    let game = early_sites(&[site]);
    let barbarian = game.barb_pid.unwrap();
    for (x, age, distance, live, mirror, should_avoid) in [
        (9, 1, 3, true, true, true),
        (9, 2, 3, true, true, false),
        (9, 1, 4, true, true, false),
        (9, 1, 3, false, true, false),
        (9, 1, 3, true, false, false),
        // Last leg: preserve the opportunity to found.
        (10, 1, 3, true, true, false),
    ] {
        let mut g = game.clone();
        let uid = g.spawn_test_unit("settler", 0, (x, 8));
        if mirror {
            g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
        }
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_formationless_settler_shadow();
        if live {
            ai.enable_live_settler_capture_lessons();
        }
        set_out(
            &mut ai,
            &g,
            uid,
            AdvancedAi::settler_walk_deadline_turns(&g) + 1,
        );
        let step = (x + 1, 8);
        let pos = (x + distance, 8);
        ai.hostile_last_seen.insert(
            91,
            RememberedHostile {
                pos,
                when: g.turn - age,
                owner: barbarian,
                kind: crate::name!("man_at_arms"),
            },
        );
        let fallback = (3, 8);
        ai.enable_settler_founds_close_to_home();
        ai.settler_home_sites.insert(uid, fallback);
        let acted = ai.score_seat_founds_early_step(&mut g, 0, uid);
        assert!(acted.is_some());
        assert_eq!(ai.settler_targets.get(&uid), Some(&site));
        assert_eq!(
            g.units[&uid].pos != step,
            should_avoid,
            "x={x} age={age} distance={distance} live={live} mirror={mirror}"
        );
        if should_avoid {
            // The starting tile is still inside the projected reach. This
            // board offers open ground a step back.
            assert!(g.wdist(g.units[&uid].pos, pos) > 3);
            assert_eq!(ai.settler_home_sites.get(&uid), Some(&fallback));
            // The guard must not retire a legal destination. Play the
            // rest of the walk on this board once the danger clears.
            ai.hostile_last_seen.clear();
            for _ in 0..5 {
                g.turn += 1;
                let Some(unit) = g.units.get_mut(&uid) else {
                    break;
                };
                unit.moves_left = 2.0;
                assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
            }
            assert!(!g.units.contains_key(&uid));
            assert!(g.city_at(site).is_some());
        }
    }
}

#[test]
fn finish_an_accepted_early_site_only_while_it_still_passes_the_guards() {
    let here = (12, 8);
    let richer = (15, 8);
    let mut game = early_sites(&[here, richer]);
    game.host_observed = std::sync::Arc::new(game.map.tiles.keys().copied().collect());
    let uid = game.spawn_test_unit("settler", 0, here);
    for case in 0..6 {
        let mut g = game.clone();
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_settler_capture_lessons();
        set_out(&mut ai, &g, uid, 12);
        ai.settler_targets.insert(uid, here);
        ai.settler_relaxed_targets.insert(uid, here);
        assert_eq!(ai.stalled_settler_site(&g, 0, uid).unwrap().0, richer);
        match case {
            0 => {}
            1 => {
                std::sync::Arc::make_mut(&mut g.blocked_city_sites).insert(here);
            }
            2 => {
                ai.settler_relaxed_targets.remove(&uid);
            }
            3 => ai.disable_live_settler_capture_lessons(),
            4 => {
                let floor = ai.settle_value(&g, 0, here) + 1.0;
                ai.stalled_settler_floor.insert(uid, Some(floor));
            }
            5 => ai.enable_settler_walks_to_the_better_site(),
            _ => unreachable!(),
        }
        assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
        assert_eq!(g.city_at(here).is_some(), case == 0, "case {case}");
    }
}

#[test]
fn a_better_site_still_wins_when_the_settler_can_found_this_turn() {
    let here = (12, 8);
    let richer = (13, 8);
    let mut game = early_sites(&[here, richer]);
    for tile in game.map.tiles.values_mut() {
        // Leave only the hills so the upgrade is below the margin
        // for walking another turn to a substantially better site.
        tile.feature = None;
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    game.host_observed = std::sync::Arc::new(game.map.tiles.keys().copied().collect());
    let uid = game.spawn_test_unit("settler", 0, here);
    assert_eq!(game.step_cost_for(uid, here, richer), 1.0);
    for moves in [1.0, 2.0] {
        let mut g = game.clone();
        g.units.get_mut(&uid).unwrap().moves_left = moves;
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_settler_capture_lessons();
        ai.enable_settler_walks_to_the_better_site();
        set_out(&mut ai, &g, uid, 12);
        ai.settler_targets.insert(uid, here);
        ai.settler_relaxed_targets.insert(uid, here);
        let (best, worth) = ai.stalled_settler_site(&g, 0, uid).unwrap();
        assert_eq!(best, richer);
        let now = ai.settle_value(&g, 0, here);
        assert!(
            worth > now && worth <= now + super::super::far_settle_site::FAR_SITE_MARGIN,
            "here={now} best={worth}"
        );
        assert!(g.can_found_city(uid));
        assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
        if moves == 2.0 {
            assert_eq!(g.units[&uid].pos, richer);
            assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
            assert!(g.city_at(richer).is_some());
        } else {
            assert!(g.city_at(here).is_some());
        }
    }
}

#[test]
fn past_deadline_take_an_open_land_escape_before_embarking_into_a_host_hold() {
    let here = (9, 8);
    let coast = (10, 7);
    let site = (11, 8);
    let mut game = early_sites(&[site]);
    let barbarian = game.barb_pid.unwrap();
    game.players[0].techs.insert(crate::name!("shipbuilding"));
    game.map.tiles.get_mut(&coast).unwrap().terrain = crate::name!("coast");
    game.host_observed = std::sync::Arc::new(game.map.tiles.keys().copied().collect());
    let uid = game.spawn_test_unit("settler", 0, here);
    let warrior = game.spawn_test_unit("warrior", barbarian, (10, 5));
    assert_eq!(game.wdist(game.units[&warrior].pos, coast), 2);
    assert!(game.can_move(uid, coast));
    for urgent in [false, true] {
        let mut g = game.clone();
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_formationless_settler_shadow();
        ai.enable_live_settler_capture_lessons();
        ai.settler_targets.insert(uid, site);
        ai.hostile_last_seen.insert(
            91,
            RememberedHostile {
                pos: (12, 8),
                when: g.turn - 1,
                owner: barbarian,
                kind: crate::name!("man_at_arms"),
            },
        );
        let reach = ai.barbarian_reach(
            &g,
            0,
            here,
            super::super::civilian_safety::REACH_SCAN_RADIUS,
        );
        assert!(reach.covers_from_fog(&g, here));
        let result = if urgent {
            let deadline = AdvancedAi::settler_walk_deadline_turns(&g);
            ai.score_walk_guarded_step(&mut g, 0, uid, site, deadline)
        } else {
            ai.civilian_flee_step(&mut g, 0, uid)
        };
        assert_eq!(result, Some(true));
        let to = g.units[&uid].pos;
        assert!(!reach.covers(&g, to));
        assert_eq!(to == coast, !urgent, "urgent={urgent}, to={to:?}");
        assert_eq!(ai.settler_targets.get(&uid), Some(&site));
    }
}

#[test]
fn the_post_deadline_escape_keeps_a_guard_it_just_summoned() {
    let here = (9, 8);
    let site = (11, 8);
    let mut g = early_sites(&[site]);
    for tile in g.map.tiles.values_mut() {
        tile.river_edges = [false; 6];
        tile.riverside = false;
    }
    g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
    let uid = g.spawn_test_unit("settler", 0, here);
    let guard = g.spawn_test_unit("warrior", 0, (8, 8));
    let mut ai = seat(VictoryTarget::Science, true);
    ai.enable_live_formationless_settler_shadow();
    ai.enable_live_settler_capture_lessons();
    ai.settler_targets.insert(uid, site);
    ai.hostile_last_seen.insert(
        91,
        RememberedHostile {
            pos: (12, 8),
            when: g.turn - 1,
            owner: g.barb_pid.unwrap(),
            kind: crate::name!("man_at_arms"),
        },
    );
    let deadline = AdvancedAi::settler_walk_deadline_turns(&g);
    assert_eq!(
        ai.score_walk_guarded_step(&mut g, 0, uid, site, deadline),
        Some(false)
    );
    assert_eq!(g.units[&uid].pos, here);
    assert_eq!(g.units[&guard].pos, here);
    assert_eq!(ai.summoned_guard_turn.get(&uid), Some(&g.turn));
    assert_eq!(ai.settler_targets.get(&uid), Some(&site));
}

#[test]
fn a_home_walk_resuming_mid_turn_keeps_the_early_steps_progress() {
    for home_site in [(3, 8), (14, 8)] {
        let site = (13, 8);
        let start = (9, 8);
        let mut g = early_sites(&[home_site, site]);
        for tile in g.map.tiles.values_mut() {
            tile.river_edges = [false; 6];
            tile.riverside = false;
        }
        g.host_observed = std::sync::Arc::new(g.map.tiles.keys().copied().collect());
        let uid = g.spawn_test_unit("settler", 0, start);
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_live_settler_capture_lessons();
        ai.enable_settler_founds_close_to_home();
        set_out(&mut ai, &g, uid, 18);
        ai.settler_walk_clock.insert(uid, (g.turn - 18, g.turn, 18));
        ai.settler_home_sites.insert(uid, home_site);
        ai.settler_targets.insert(uid, home_site);

        assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
        assert_eq!(ai.settler_targets[&uid], site);
        assert_eq!(g.units[&uid].pos, (10, 8));
        // When the early rule yields, the ordinary walk spends the second
        // movement point. A return to the origin cancels both steps in Civ VI.
        assert_eq!(
            ai.settler_founds_close_to_home_step(&mut g, 0, uid),
            Some(true)
        );
        assert_eq!(g.units[&uid].pos, (11, 8));
        // The site to the east would have kept us moving forward. Only
        // the one to the west would have undone the first step.
        let expected = if home_site == (3, 8) { site } else { home_site };
        assert_eq!(ai.settler_targets[&uid], expected);
    }
}

/// Reaching a detour is no help if the seat cannot yet read its Loyalty.
/// The unknown plot has rich neighbours. Its value alone must not decide.
#[test]
fn a_legal_near_site_on_seen_ground_precedes_a_richer_guess() {
    let start = (11, 8);
    let seen = (12, 8);
    let fog = (15, 8);
    let mut world = early_sites(&[seen, fog]);
    world.edit_rules().enable_unknown_terrain();
    let tile = world.map.tiles.get_mut(&fog).unwrap();
    tile.terrain = crate::name!("unknown");
    tile.assumed_traversable = true;
    tile.feature = None;
    tile.hills = false;
    world.host_observed = std::sync::Arc::new([start, seen].into_iter().collect());
    let uid = world.spawn_test_unit("settler", 0, start);
    for case in 0..5 {
        let mut g = world.clone();
        let mut ai = seat(VictoryTarget::Science, true);
        ai.enable_settler_fallback_takes_seen_ground();
        set_out(&mut ai, &g, uid, 12);
        assert_eq!(ai.stalled_settler_site(&g, 0, uid).unwrap().0, fog);
        match case {
            1 => ai.disable_settler_fallback_takes_seen_ground(),
            2 => {
                std::sync::Arc::make_mut(&mut g.blocked_city_sites).insert(seen);
            }
            3 => {
                g.host_observed = Default::default();
            }
            4 => {
                ai.settler_capture_scars.insert(seen, g.turn);
            }
            _ => {}
        }
        assert_eq!(ai.score_seat_founds_early_step(&mut g, 0, uid), Some(true));
        let wanted = if case == 0 { seen } else { fog };
        assert_eq!(ai.settler_targets[&uid], wanted, "case {case}");
        assert_eq!(ai.settler_relaxed_targets[&uid], wanted);
    }
}
