use super::*;
use crate::ai::advanced::StrategicPlan;
use std::sync::Arc;

/// A Domination seat beside a walled culture rival at match point, with no
/// aircraft and no army staged on its city.
fn fixture(armies: usize) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 370_001, 400, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (2, 8), None);
    g.found_city_for(0, (2, 14), None);
    let city = g.found_city_for(1, (9, 8), None);
    g.cities.get_mut(&city).unwrap().wall_hp = 400;
    g.record_contact(0, 1);
    g.at_war.clear();
    g.current = 0;
    g.turn = 170;
    // A treasury counts toward military power (`MILITARY_TREASURY_SHARE`):
    // both seats hold the war reserve, so the armies decide the ratio.
    g.players[0].gold = 300.0;
    g.players[1].gold = 300.0;
    for y in 0..armies {
        g.spawn_test_unit("musketman", 0, (1, 2 + y as i32));
    }
    g.spawn_test_unit("musketman", 1, (12, 8));
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats);
    observed.entry(0).or_default().domestic_tourists = Some(100);
    observed.entry(1).or_default().foreign_tourists = Some(85);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.coalition_before_war_2 = false;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(city),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g.turn,
    };
    assert!(ai.urgent_victory_threat(&g, 1));
    assert_eq!(
        ai.rival_victory_pressure(&g, 1).strategy,
        GrandStrategy::Culture
    );
    assert!(!ai.campaign_staged_for_war(&g, 0, 1, g.cities[&city].pos, true));
    (g, ai, plan)
}

/// See `culture_counter_due`: with the gene (or default victory planning),
/// an urgent culture rival is declared on without a staged siege once we
/// hold the ratio over it; legacy without the gene stays off.
#[test]
fn an_urgent_culture_rival_is_declared_on_without_a_staged_siege() {
    for gene in [false, true] {
        let (mut g, mut ai, plan) = fixture(4);
        assert!(g.military_power(0) >= CULTURE_COUNTER_RATIO * g.military_power(1));
        if gene {
            ai.enable_culture_counter_declares();
        } else {
            ai.victory_planning = false;
        }
        ai.advanced_diplomacy(&mut g, 0, &plan);
        assert_eq!(g.is_at_war(0, 1), gene, "gene {gene}");
    }
}

/// Under the ratio the declaration still waits for the army.
#[test]
fn the_culture_counter_needs_the_ratio() {
    let (mut g, mut ai, plan) = fixture(1);
    assert!(g.military_power(0) < CULTURE_COUNTER_RATIO * g.military_power(1));
    ai.enable_culture_counter_declares();
    assert!(!ai.culture_counter_due(&g, 0, 1));
    ai.advanced_diplomacy(&mut g, 0, &plan);
    assert!(!g.is_at_war(0, 1));
}

/// See `culture_lane_threat`: a culture race behind a rival's higher
/// Diplomacy lane still makes it a counter target under the gene, so the
/// Recovery plan does not offer it peace (Norway, game 61).
#[test]
fn a_culture_race_behind_another_lane_is_still_countered() {
    let (mut g, mut ai, _) = fixture(4);
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats);
    observed.entry(1).or_default().foreign_tourists = Some(77);
    g.players[1].dvp = 16;
    let (lane, _) = ai.rival_pressure(&g, 1);
    assert_ne!(lane, GrandStrategy::Culture, "fixture: another lane leads");
    assert_eq!(ai.rival_culture_progress(&g, 1), 77);
    ai.victory_planning = false;
    assert!(
        !ai.domination_counter_target(&g, 0, 1),
        "masked on legacy without the gene"
    );
    ai.enable_culture_counter_declares();
    assert!(ai.culture_lane_threat(&g, 1));
    assert!(ai.domination_counter_target(&g, 0, 1));
}

/// See `culture_embargo_target`: with the gene (or default victory planning),
/// a culture rival at match point whose cities we have not found is declared
/// on anyway; legacy without the gene does not (Maya, game 64).
#[test]
fn an_unlocated_culture_rival_is_declared_on_under_the_gene() {
    for gene in [false, true] {
        let (mut g, mut ai, plan) = fixture(4);
        for city in g.player_city_ids(1) {
            g.cities.remove(&city);
        }
        assert!(g.player_city_ids(1).is_empty() && g.players[1].alive);
        if gene {
            ai.enable_culture_counter_declares();
        } else {
            ai.victory_planning = false;
        }
        assert_eq!(ai.culture_embargo_target(&g, 0).is_some(), gene);
        ai.advanced_diplomacy(&mut g, 0, &plan);
        assert_eq!(g.is_at_war(0, 1), gene, "gene {gene}");
    }
}

/// Default victory-planning seats on non-Domination lanes counter a Culture
/// threat only at military parity, and a leading Culture seat does not
/// sabotage its own Open Borders / Trade Route Tourism. `AdvancedAi::legacy()`
/// stays completely off.
#[test]
fn non_domination_victory_planning_counters_culture_threat_at_parity_only() {
    let (mut g, _, _) = fixture(4);
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats);
    observed.entry(1).or_default().foreign_tourists = Some(92);
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(g.military_power(0) >= g.military_power(1));
    assert!(
        science.culture_lane_threat(&g, 1),
        "science seat at military parity counters a Culture threat"
    );
    assert!(science.culture_counter_due(&g, 0, 1));

    // Legacy remains completely off.
    let legacy = AdvancedAi::legacy();
    assert!(!legacy.culture_lane_threat(&g, 1));
    assert!(!legacy.culture_counter_due(&g, 0, 1));

    // A Culture seat behind the rival counters it; once ahead in Culture
    // progress, it does not cancel its own winning Tourism multipliers.
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(
        culture.culture_lane_threat(&g, 1),
        "trailing Culture seat counters the Culture leader"
    );
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats);
    observed.entry(1).or_default().domestic_tourists = Some(100);
    observed.entry(0).or_default().foreign_tourists = Some(95);
    assert!(
        !culture.culture_lane_threat(&g, 1),
        "leading Culture seat keeps its own Tourism multipliers"
    );

    // Without military parity, a non-Domination seat stays out of a losing war.
    let (mut weak, _, _) = fixture(0);
    Arc::make_mut(&mut weak.observed_public_empire_stats)
        .entry(1)
        .or_default()
        .foreign_tourists = Some(92);
    weak.spawn_test_unit("musketman", 1, (12, 9));
    assert!(weak.military_power(0) < weak.military_power(1));
    assert!(!science.culture_lane_threat(&weak, 1));
    assert!(!science.culture_counter_due(&weak, 0, 1));
}

/// See `declaration_has_production_parity`: under
/// `declaration-needs-production-parity` the urgent culture counter holds
/// against a rival whose public Production is more than 1/0.8 of ours, and
/// opens as shipped at parity or when the board has no reading of the
/// rival's Production (public figures without a Production term, as the
/// mirror leaves them when the host does not report it).
#[test]
fn the_culture_counter_needs_production_parity_under_the_gene() {
    let correction = |g: &Game, factor: f64| {
        let ours = crate::ai::BasicAi::seat_production_per_turn(g, 0);
        let derived = crate::ai::BasicAi::seat_production_per_turn(g, 1);
        let wanted = factor * ours - derived;
        if wanted == 0.0 {
            0.25
        } else {
            wanted
        }
    };
    // (their Production over ours, or None for no reading; gene; declares)
    for (factor, gene, declares) in [
        (Some(2.0), false, true),
        (Some(2.0), true, false),
        (Some(1.0), true, true),
        (None, true, true),
    ] {
        let (mut g, mut ai, plan) = fixture(4);
        ai.enable_culture_counter_declares();
        if gene {
            ai.enable_declaration_needs_production_parity();
        }
        assert!(
            AdvancedAi::rival_production_reading(&g, 1).is_none(),
            "fixture: public figures, no Production term"
        );
        if let Some(factor) = factor {
            let production = correction(&g, factor);
            Arc::make_mut(&mut g.observed_yield_adjustments).insert(
                1,
                crate::rules::Yields {
                    production,
                    ..Default::default()
                },
            );
            let theirs = AdvancedAi::rival_production_reading(&g, 1).expect("a reading");
            let ours = crate::ai::BasicAi::seat_production_per_turn(&g, 0);
            assert!(
                (theirs - factor * ours).abs() < 0.5,
                "fixture: theirs {theirs} against ours {ours} at {factor}"
            );
        }
        assert!(
            ai.culture_counter_due(&g, 0, 1),
            "fixture: the counter is due"
        );
        assert_eq!(
            ai.declaration_has_production_parity(&g, 0, 1, None),
            declares,
            "factor {factor:?} gene {gene}"
        );
        ai.advanced_diplomacy(&mut g, 0, &plan);
        assert_eq!(g.is_at_war(0, 1), declares, "factor {factor:?} gene {gene}");
    }
}

/// See `rival_production_reading`: a native board's cities are the whole
/// reading; public figures without a Production term are none; a Production
/// term is the host's total.
#[test]
fn a_rival_production_reading_needs_the_host_figure_on_a_partial_board() {
    let (mut g, _, _) = fixture(4);
    Arc::make_mut(&mut g.observed_public_empire_stats).remove(&1);
    let native = crate::ai::BasicAi::seat_production_per_turn(&g, 1);
    assert_eq!(AdvancedAi::rival_production_reading(&g, 1), Some(native));
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(1)
        .or_default();
    assert_eq!(AdvancedAi::rival_production_reading(&g, 1), None);
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        crate::rules::Yields {
            science: 3.0,
            ..Default::default()
        },
    );
    assert_eq!(
        AdvancedAi::rival_production_reading(&g, 1),
        None,
        "a correction without a Production term"
    );
    Arc::make_mut(&mut g.observed_yield_adjustments).insert(
        1,
        crate::rules::Yields {
            production: 40.0,
            ..Default::default()
        },
    );
    assert_eq!(
        AdvancedAi::rival_production_reading(&g, 1),
        Some(native + 40.0)
    );
}

#[test]
fn distant_or_blocked_culture_runaway_declares_no_front_embargo_even_under_capture_gates() {
    let mut g = Game::new_full(3, 48, 24, 370_109, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    // Player 0 on the west, player 1 blocking the corridor in the middle,
    // player 2 (Culture runaway) far to the east (> 18 tiles away).
    let home = g.found_city_for(0, (4, 10), None);
    let _mid = g.found_city_for(1, (16, 10), None);
    let _far = g.found_city_for(2, (28, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.at_war.clear();
    g.current = 0;
    g.turn = 128;
    // Rival 2 has much stronger military power, yet sits far away across the map.
    g.spawn_test_unit("musketman", 0, (4, 10));
    for dy in 0..4 {
        g.spawn_test_unit("musketman", 2, (28, 8 + dy));
    }
    let observed = Arc::make_mut(&mut g.observed_public_empire_stats);
    observed.entry(0).or_default().domestic_tourists = Some(100);
    observed.entry(1).or_default().domestic_tourists = Some(100);
    observed.entry(2).or_default().foreign_tourists = Some(92);

    // Enable both capture/objective gates that previously vetoed embargo wars.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_declaration_needs_a_capture();
    ai.enable_napoleon_war_needs_its_objective();
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(2));
    assert!(ai.culture_embargo_war(&mut g, 0));
    assert!(
        g.is_at_war(0, 2),
        "ungated embargo war should open immediately"
    );
    assert!(
        ai.no_front_rivals(&g, 0).contains(&2),
        "embargo war must stay no-front so no army marches across the map"
    );
    assert!(
        ai.culture_leader_war_is_kept(&g, 0, 2),
        "embargo war must hold peace while rival culture race stays high"
    );

    // A threatened home city suppresses the distant embargo war, and legacy stays quiet.
    let mut g_threat = Game::new_full(3, 48, 24, 370_109, 250, 0, false);
    for uid in g_threat.units.keys().copied().collect::<Vec<_>>() {
        g_threat.remove_unit(uid);
    }
    for tile in g_threat.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    let home2 = g_threat.found_city_for(0, (4, 10), None);
    let _mid2 = g_threat.found_city_for(1, (16, 10), None);
    let _far2 = g_threat.found_city_for(2, (28, 10), None);
    g_threat.record_contact(0, 1);
    g_threat.record_contact(0, 2);
    g_threat.at_war.insert((0, 1));
    g_threat.spawn_test_unit("musketman", 1, (5, 10));
    g_threat.cities.get_mut(&home2).unwrap().hp = 120;
    let obs = Arc::make_mut(&mut g_threat.observed_public_empire_stats);
    obs.entry(0).or_default().domestic_tourists = Some(100);
    obs.entry(2).or_default().foreign_tourists = Some(92);
    let ai2 = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai2.culture_embargo_target(&g_threat, 0),
        None,
        "threatened home city suppresses distant embargo war"
    );
    let _ = home;
    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.culture_embargo_target(&g_threat, 0), None);
}

#[test]
fn large_nobarb_embargoes_unlocated_runaway_despite_unrelated_war_and_reachable_tourism_feeder() {
    let make_board = || {
        let mut g = Game::new_full(8, 84, 54, 370_209, 250, 0, false);
        for uid in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(uid);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.resource = None;
        }
        let home = g.found_city_for(0, (6, 10), None);
        let _neighbor = g.found_city_for(1, (15, 10), None);
        for pid in 2..8 {
            if pid != 2 {
                g.found_city_for(pid, (12 + pid as i32 * 8, 30), None);
            }
        }
        for other in 1..8 {
            g.record_contact(0, other);
        }
        g.at_war.clear();
        g.current = 0;
        g.turn = 112;
        (g, home)
    };

    // Case 1: Rival 2 has no located cities at 75% Culture while we are outgunned
    // and threatened in an unrelated war against Rival 1 (Game 4 p2 vs Mapuche).
    let (mut g, home) = make_board();
    g.at_war.insert((0, 1));
    g.spawn_test_unit("musketman", 0, (6, 10));
    for dy in 0..4 {
        g.spawn_test_unit("musketman", 1, (7, 9 + dy));
    }
    g.cities.get_mut(&home).unwrap().hp = 120;
    let obs = Arc::make_mut(&mut g.observed_public_empire_stats);
    obs.entry(0).or_default().domestic_tourists = Some(100);
    obs.entry(2).or_default().foreign_tourists = Some(75);
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(
        ai.culture_embargo_target(&g, 0),
        Some(2),
        "large No-Barbarians seat still embargoes an unlocated >=70% Culture runaway despite unrelated war"
    );
    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(8);
    assert_eq!(
        ai.culture_embargo_target(&with_barbs, 0),
        None,
        "Barbarian-active board preserves threatened-city embargo veto"
    );

    // Case 2: Rival 2 is reachable by land 9 tiles away with stronger military,
    // no army on our border, and active Open Borders feeding them Tourism at 68%.
    let (mut g2, _home2) = make_board();
    let _rival_city = g2.found_city_for(2, (15, 18), None);
    g2.players[0].civics.insert(crate::name!("early_empire"));
    g2.players[2].civics.insert(crate::name!("early_empire"));
    g2.spawn_test_unit("musketman", 0, (6, 10));
    for dy in 0..4 {
        g2.spawn_test_unit("musketman", 2, (15, 18 + dy));
    }
    let obs2 = Arc::make_mut(&mut g2.observed_public_empire_stats);
    obs2.entry(0).or_default().domestic_tourists = Some(100);
    obs2.entry(2).or_default().foreign_tourists = Some(68);
    g2.board_written();

    assert_eq!(
        ai.culture_embargo_target(&g2, 0),
        None,
        "reachable 68% Culture rival without active Tourism ties does not trigger early embargo"
    );

    g2.players[0].open_borders_until.insert(2, g2.turn + 20);
    g2.board_written();

    assert_eq!(
        ai.culture_embargo_target(&g2, 0),
        Some(2),
        "reachable >=65% Culture runaway with active Open Borders and no border army gets embargoed"
    );

    // If Rival 2 has a visible military unit right on our border, hold off.
    let mut border_threat = g2.clone();
    border_threat.spawn_test_unit("musketman", 2, (8, 10));
    border_threat.board_written();
    assert_eq!(
        ai.culture_embargo_target(&border_threat, 0),
        None,
        "visible rival army on our border suppresses reachable Culture embargo"
    );

    // Frozen rival stays off.
    let mut frozen = ai;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.culture_embargo_target(&g2, 0),
        None,
        "frozen rival preserves pre-fix embargo gate"
    );
}

#[test]
fn religion_keeps_access_to_a_holdout_when_an_embargo_would_cut_nothing() {
    let mut g = Game::new_full(3, 48, 24, 370_109, 250, 0, false);
    g.units.clear();
    let home = g.found_city_for(0, (4, 10), None);
    let rival = g.found_city_for(1, (28, 10), None);
    g.found_city_for(2, (16, 10), None);
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    g.at_war.clear();
    g.current = 0;
    g.turn = 112;
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(0).or_default().domestic_tourists = Some(100);
    stats.entry(1).or_default().foreign_tourists = Some(85);
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.players[1].civics.insert(crate::name!("early_empire"));
    g.victory_conditions.religious = true;
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Protestantism".into());
    let unit = g.spawn_test_unit("apostle", 0, (3, 8));
    let apostle = g.units.get_mut(&unit).unwrap();
    apostle.religion = Some("Buddhism".into());
    apostle.charges = 2;
    g.board_written();
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1), "no host tally");
    let tally = |g: &mut Game, converted| {
        Arc::make_mut(&mut g.observed_public_empire_stats)
            .entry(0)
            .or_default()
            .religious_conversion = Some([converted, 3]);
    };
    tally(&mut g, 1);
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1), "early campaign");
    tally(&mut g, 2);
    assert_eq!(ai.culture_embargo_target(&g, 0), None);
    g.players[1].open_borders_until.insert(0, g.turn + 10);
    assert_eq!(ai.culture_embargo_target(&g, 0), None, "reverse grant");
    g.players[0].open_borders_until.insert(1, g.turn + 10);
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1));
    g.players[0].open_borders_until.clear();
    for (owner, origin, dest) in [(1, rival, home), (0, home, rival)] {
        g.routes.push(crate::game::TradeRoute {
            origin,
            dest,
            owner,
            ends: g.turn + 3,
        });
        assert_eq!(ai.culture_embargo_target(&g, 0), Some(1));
        g.routes.clear();
    }
    let band = g.spawn_test_unit("rock_band", 1, (5, 10));
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1), "visible band");
    g.remove_unit(band);
    assert_eq!(ai.culture_embargo_target(&g, 0), None);
    let mut unknown = g.clone();
    Arc::make_mut(&mut unknown.observed_majority_religion).remove(&1);
    assert_eq!(ai.culture_embargo_target(&unknown, 0), Some(1));
    let mut disabled = g.clone();
    disabled.victory_conditions.religious = false;
    assert_eq!(ai.culture_embargo_target(&disabled, 0), Some(1));
    assert_eq!(
        AdvancedAi::targeting(VictoryTarget::Science).culture_embargo_target(&g, 0),
        Some(1)
    );
    g.units.get_mut(&unit).unwrap().charges = 0;
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1));
    g.units.get_mut(&unit).unwrap().charges = 2;
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, "Buddhism".into());
    assert_eq!(
        ai.culture_embargo_target(&g, 0),
        Some(1),
        "already converted, and its Culture race is nearly won"
    );
}

/// Live Deity Russia civvis-t92-20270102T050051Z, turn 147.
#[test]
fn religion_starts_no_embargo_on_a_converted_rival_or_the_last_holdout() {
    let mut g = Game::new_full(4, 60, 24, 370_109, 250, 0, false);
    g.units.clear();
    for (player, x) in [(0, 4), (1, 30), (2, 17), (3, 44)] {
        g.found_city_for(player, (x, 10), None);
    }
    for rival in 1..4 {
        g.record_contact(0, rival);
    }
    g.at_war.clear();
    g.current = 0;
    g.turn = 147;
    let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
    stats.entry(0).or_default().domestic_tourists = Some(100);
    stats.entry(0).or_default().religious_conversion = Some([2, 4]);
    stats.entry(1).or_default().foreign_tourists = Some(78);
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].civics.insert(crate::name!("early_empire"));
    g.players[1].civics.insert(crate::name!("early_empire"));
    g.victory_conditions.religious = true;
    let unit = g.spawn_test_unit("apostle", 0, (3, 8));
    let apostle = g.units.get_mut(&unit).unwrap();
    apostle.religion = Some("Buddhism".into());
    apostle.charges = 2;
    g.board_written();
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    let set = |g: &mut Game, converted, visitors, faith: &str| {
        let stats = Arc::make_mut(&mut g.observed_public_empire_stats);
        stats.entry(0).or_default().religious_conversion = Some([converted, 4]);
        stats.entry(1).or_default().foreign_tourists = Some(visitors);
        Arc::make_mut(&mut g.observed_majority_religion).insert(1, faith.into());
    };
    // The grant feeds their Tourism, which is what the embargo would end.
    g.players[0].open_borders_until.insert(1, g.turn + 10);
    set(&mut g, 1, 78, "Buddhism");
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1), "early campaign");
    set(&mut g, 2, 78, "Buddhism");
    assert_eq!(ai.culture_embargo_target(&g, 0), None, "it follows us");
    set(&mut g, 2, 78, "Protestantism");
    assert_eq!(
        ai.culture_embargo_target(&g, 0),
        Some(1),
        "a link to one of several holdouts is still cut"
    );
    set(&mut g, 3, 78, "Protestantism");
    assert_eq!(ai.culture_embargo_target(&g, 0), None, "the last holdout");
    for faith in ["Buddhism", "Protestantism"] {
        set(&mut g, 3, 90, faith);
        assert_eq!(
            ai.culture_embargo_target(&g, 0),
            Some(1),
            "a Culture race that is nearly won is countered"
        );
    }
    set(&mut g, 3, 78, "Buddhism");
    g.units.get_mut(&unit).unwrap().charges = 0;
    assert_eq!(ai.culture_embargo_target(&g, 0), Some(1), "no spreader");
}
