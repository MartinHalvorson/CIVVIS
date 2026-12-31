use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::GameOptions;
use crate::setup::MapTopology;

/// Two majors who have met, each with one city on open land, every unit
/// removed, at turn 60 of 250. Returns the board, our city and theirs.
fn board(distance: i32) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 40, 26, 79_311, 250, 0, false);
    g.current = 0;
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.turn = 60;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    let open = |g: &Game, pos: Pos| {
        g.map
            .get(pos)
            .is_some_and(|tile| g.rules.is_passable(tile) && !g.rules.is_water(tile))
    };
    let land: Vec<Pos> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|pos| g.wdisk(*pos, 2).into_iter().all(|at| open(&g, at)))
        .collect();
    let (ours, theirs) = land
        .iter()
        .flat_map(|a| land.iter().map(move |b| (*a, *b)))
        .find(|(a, b)| g.wdist(*a, *b) == distance)
        .expect("two open sites at that distance");
    let ours = g.found_city_for(0, ours, None);
    let theirs = g.found_city_for(1, theirs, None);
    (g, ours, theirs)
}

fn plan(threatened: Option<u32>, target: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: target.map(|_| 1),
        target_city: target,
        threatened_city: threatened,
        desired_cities: 4,
        assessed_turn: 60,
    }
}

fn with(enable: fn(&mut AdvancedAi)) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    enable(&mut ai);
    ai
}

fn peace() -> CampaignRead {
    CampaignRead {
        cities: 4,
        power: 100.0,
        turn: 60,
        max_turns: 250,
        ..CampaignRead::default()
    }
}

fn war() -> CampaignRead {
    CampaignRead {
        enemies: 1,
        enemy_power: 100.0,
        ..peace()
    }
}

fn lent(enable: fn(&mut AdvancedAi), read: &CampaignRead) -> Weights {
    let mut weights = Weights::default();
    with(enable).napoleon_lent(read, &mut weights);
    weights
}

#[test]
fn every_campaign_maxim_is_an_opt_in_gene_off_by_default() {
    opt_in_off_in_both_controllers("napoleon-a-well-organised-system", |ai| {
        ai.napoleon_a_well_organised_system
    });
    opt_in_off_in_both_controllers("napoleon-studies-the-great-captains", |ai| {
        ai.napoleon_studies_the_great_captains
    });
    opt_in_off_in_both_controllers("napoleon-arms-support-each-other", |ai| {
        ai.napoleon_arms_support_each_other
    });
    opt_in_off_in_both_controllers("napoleon-camps-away-from-the-enemy", |ai| {
        ai.napoleon_camps_away_from_the_enemy
    });
    opt_in_off_in_both_controllers("napoleon-camps-protect-each-other", |ai| {
        ai.napoleon_camps_protect_each_other
    });
    opt_in_off_in_both_controllers("napoleon-carries-the-entrenching-tool", |ai| {
        ai.napoleon_carries_the_entrenching_tool
    });
    opt_in_off_in_both_controllers("napoleon-collects-when-surrounded", |ai| {
        ai.napoleon_collects_when_surrounded
    });
    opt_in_off_in_both_controllers("napoleon-establishments-before-the-army", |ai| {
        ai.napoleon_establishments_before_the_army
    });
    opt_in_off_in_both_controllers("napoleon-fortresses-spare-the-army", |ai| {
        ai.napoleon_fortresses_spare_the_army
    });
    opt_in_off_in_both_controllers("napoleon-frontier-rests-on-nature", |ai| {
        ai.napoleon_frontier_rests_on_nature
    });
    opt_in_off_in_both_controllers("napoleon-inferior-avoids-the-battle", |ai| {
        ai.napoleon_inferior_avoids_the_battle
    });
    opt_in_off_in_both_controllers("napoleon-keeps-one-line", |ai| ai.napoleon_keeps_one_line);
    opt_in_off_in_both_controllers("napoleon-leaves-no-intervals", |ai| {
        ai.napoleon_leaves_no_intervals
    });
    opt_in_off_in_both_controllers("napoleon-makes-no-flank-march", |ai| {
        ai.napoleon_makes_no_flank_march
    });
    opt_in_off_in_both_controllers("napoleon-marches-to-meet-it", |ai| {
        ai.napoleon_marches_to_meet_it
    });
    opt_in_off_in_both_controllers("napoleon-rallies-in-the-rear", |ai| {
        ai.napoleon_rallies_in_the_rear
    });
    opt_in_off_in_both_controllers("napoleon-reserves-every-chance", |ai| {
        ai.napoleon_reserves_every_chance
    });
    opt_in_off_in_both_controllers("napoleon-sallies-from-the-lines", |ai| {
        ai.napoleon_sallies_from_the_lines
    });
    opt_in_off_in_both_controllers("napoleon-sustains-the-offensive", |ai| {
        ai.napoleon_sustains_the_offensive
    });
    opt_in_off_in_both_controllers("napoleon-turns-to-the-attack-with-care", |ai| {
        ai.napoleon_turns_to_the_attack_with_care
    });
}

#[test]
fn with_every_gene_off_nothing_is_lent_and_nothing_waits() {
    let (mut g, ours, theirs) = board(8);
    g.at_war.insert((0, 1));
    let mut ai = AdvancedAi::new();
    let own = ai.base.w.clone();
    for read in [peace(), war()] {
        let mut weights = own.clone();
        assert!(ai.napoleon_lent(&read, &mut weights).is_empty());
        assert_eq!(weights, own);
    }
    ai.napoleon_lend_weights(&g, 0, &plan(Some(ours), Some(theirs)));
    assert_eq!(ai.base.w, own);
    let site = g.cities[&ours].pos;
    assert_eq!(ai.napoleon_site_credit(&g, 0, site), 0.0);
    assert!(!ai.napoleon_waits_to_declare(&g, 0, 1));
    assert!(!ai.napoleon_meets_the_threat(&g, 0, ours));
}

#[test]
fn the_peacetime_army_floor_follows_the_neighbour_the_walls_and_the_frontier() {
    let floor = Weights::default().mil_per_city;
    let lvii = AdvancedAi::enable_napoleon_establishments_before_the_army;
    assert!((lent(lvii, &peace()).mil_per_city - 0.6 * floor).abs() < 1e-9);
    let strong = CampaignRead {
        neighbour_power: 151.0,
        ..peace()
    };
    assert_eq!(lent(lvii, &strong).mil_per_city, floor);
    let threatened = CampaignRead {
        threatened: true,
        ..peace()
    };
    assert_eq!(lent(lvii, &threatened).mil_per_city, floor);
    assert_eq!(lent(lvii, &war()).mil_per_city, floor);

    let xl = AdvancedAi::enable_napoleon_fortresses_spare_the_army;
    assert_eq!(lent(xl, &peace()).mil_per_city, floor);
    let half = CampaignRead {
        walled: 2,
        ..peace()
    };
    assert!((lent(xl, &half).mil_per_city - (floor - 0.2)).abs() < 1e-9);

    let i = AdvancedAi::enable_napoleon_frontier_rests_on_nature;
    assert_eq!(lent(i, &peace()).mil_per_city, floor);
    let natural = CampaignRead {
        natural_frontier: true,
        ..peace()
    };
    assert!((lent(i, &natural).mil_per_city - 0.5 * floor).abs() < 1e-9);
    let late = CampaignRead {
        turn: 160,
        ..natural
    };
    assert_eq!(lent(i, &late).mil_per_city, floor);
}

#[test]
fn every_city_gets_its_builder_in_the_opening() {
    let tool = AdvancedAi::enable_napoleon_carries_the_entrenching_tool;
    let own = Weights::default().builder_per_city;
    assert!(own < BUILDERS_PER_CITY);
    assert_eq!(lent(tool, &peace()).builder_per_city, BUILDERS_PER_CITY);
    assert_eq!(lent(tool, &war()).builder_per_city, own);
    let late = CampaignRead {
        turn: 160,
        ..peace()
    };
    assert_eq!(lent(tool, &late).builder_per_city, own);
}

#[test]
fn the_war_maxims_speak_only_in_their_war() {
    let own = Weights::default();
    let offensive = CampaignRead {
        target_power: Some(70.0),
        ..war()
    };
    let vi = AdvancedAi::enable_napoleon_sustains_the_offensive;
    assert!(lent(vi, &offensive).muster_readiness < own.muster_readiness);
    assert_eq!(lent(vi, &war()), own);

    let weaker = CampaignRead {
        enemy_power: 130.0,
        ..war()
    };
    let pressing = CampaignRead {
        field_hostile: 20.0,
        field_ours: 30.0,
        ..peace()
    };
    assert!(lent(vi, &pressing).objective_progress > own.objective_progress);
    let xxxi = AdvancedAi::enable_napoleon_reserves_every_chance;
    let even = CampaignRead {
        field_hostile: 20.0,
        field_ours: 20.0,
        ..peace()
    };
    assert!(lent(xxxi, &even).mv_support > own.mv_support);
    assert_eq!(lent(xxxi, &pressing), own, "VI's odds");
    let x = AdvancedAi::enable_napoleon_inferior_avoids_the_battle;
    assert!(lent(x, &weaker).trade_caution > own.trade_caution);
    assert_eq!(lent(x, &war()), own);
    let xxvii = AdvancedAi::enable_napoleon_rallies_in_the_rear;
    assert_eq!(lent(xxvii, &weaker).withdraw_hp, 60.0);
    assert_eq!(lent(xxvii, &war()), own);

    let surrounded = CampaignRead {
        enemies: 2,
        ..war()
    };
    let xxiii = AdvancedAi::enable_napoleon_collects_when_surrounded;
    assert_eq!(lent(xxiii, &surrounded).muster_readiness, 0.9);
    assert_eq!(lent(xxiii, &war()), own);

    let besieged = CampaignRead {
        threatened: true,
        ..war()
    };
    let xix = AdvancedAi::enable_napoleon_turns_to_the_attack_with_care;
    let relieved = CampaignRead {
        lately_threatened: true,
        ..peace()
    };
    assert_eq!(lent(xix, &relieved).muster_readiness, 0.9);
    assert_eq!(lent(xix, &relieved).rejoin_hp, 90.0);
    assert_eq!(lent(xix, &besieged), own, "still on the defensive");
    let xlii = AdvancedAi::enable_napoleon_sallies_from_the_lines;
    assert!(lent(xlii, &besieged).local_superiority < own.local_superiority);
    assert_eq!(lent(xlii, &war()), own);

    let raiders = CampaignRead {
        field_hostile: 30.0,
        field_ours: 20.0,
        ..peace()
    };
    assert!(lent(x, &raiders).trade_caution > own.trade_caution);
    assert_eq!(lent(xxvii, &raiders).rejoin_hp, 90.0);
    for (enable, name) in [
        (
            AdvancedAi::enable_napoleon_makes_no_flank_march as fn(&mut AdvancedAi),
            "XXX",
        ),
        (AdvancedAi::enable_napoleon_leaves_no_intervals, "XXXIV"),
        (AdvancedAi::enable_napoleon_arms_support_each_other, "XLVII"),
    ] {
        assert_ne!(lent(enable, &raiders), own, "{name} in the field");
        assert_eq!(lent(enable, &peace()), own, "{name} with nobody in sight");
    }
}

#[test]
fn lent_weights_are_returned_when_the_turn_closes() {
    let (g, ours, _) = board(14);
    let mut ai = with(AdvancedAi::enable_napoleon_establishments_before_the_army);
    let own = ai.base.w.clone();
    ai.napoleon_lend_weights(&g, 0, &plan(None, None));
    assert!(ai.base.w.mil_per_city < own.mil_per_city);
    // A second call in the same turn does not lend on top of the loan.
    let once = ai.base.w.clone();
    ai.napoleon_lend_weights(&g, 0, &plan(None, None));
    assert_eq!(ai.base.w, once);
    ai.napoleon_return_weights();
    assert_eq!(ai.base.w, own);
    ai.napoleon_lend_weights(&g, 0, &plan(Some(ours), None));
    assert_eq!(ai.base.w, own, "a threatened city keeps the floor");
}

#[test]
fn the_reading_sees_the_neighbour_the_war_and_the_walls() {
    let (mut g, ours, theirs) = board(8);
    let at = g.cities[&theirs].pos;
    g.spawn_unit("swordsman", 1, at);
    let read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert_eq!((read.cities, read.enemies), (1, 0));
    assert_eq!(read.field_hostile, 0.0, "nobody is hostile yet");
    assert!(read.neighbour_power > 0.0);
    g.at_war.insert((0, 1));
    g.cities.get_mut(&ours).unwrap().wall_hp = 100;
    let read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(Some(ours), Some(theirs)));
    assert_eq!((read.enemies, read.walled), (1, 1));
    assert!(read.target_power.is_some() && read.threatened && read.enemy_power > 0.0);
    assert_eq!(
        read.neighbour_power, 0.0,
        "an enemy is not a neighbour at peace"
    );
    let (far, _, _) = board(14);
    assert!(AdvancedAi::napoleon_campaign_read(&far, 0, &plan(None, None)).natural_frontier);
}

#[test]
fn a_site_is_worth_its_support_and_its_distance_from_the_enemy() {
    let (mut g, ours, theirs) = board(8);
    let at = |g: &Game, from: Pos, d: i32| {
        g.wdisk(from, d)
            .into_iter()
            .find(|pos| g.wdist(*pos, from) == d)
            .unwrap()
    };
    let home = g.cities[&ours].pos;
    let camps = with(AdvancedAi::enable_napoleon_camps_protect_each_other);
    assert_eq!(camps.napoleon_site_credit(&g, 0, at(&g, home, 4)), 12.0);
    assert_eq!(camps.napoleon_site_credit(&g, 0, at(&g, home, 6)), 0.0);
    assert_eq!(camps.napoleon_site_credit(&g, 0, at(&g, home, 9)), -18.0);
    let away = with(AdvancedAi::enable_napoleon_camps_away_from_the_enemy);
    let near_them = at(&g, g.cities[&theirs].pos, 4);
    assert_eq!(away.napoleon_site_credit(&g, 0, near_them), -16.0, "peace");
    g.at_war.insert((0, 1));
    assert_eq!(away.napoleon_site_credit(&g, 0, near_them), -32.0);
    g.at_war.clear();
    let far = at(&g, g.cities[&theirs].pos, 8);
    assert_eq!(away.napoleon_site_credit(&g, 0, far), 0.0);
}

#[test]
fn a_declaration_waits_for_the_odds_and_for_the_last_blow_to_pass() {
    let (mut g, ours, theirs) = board(8);
    let (home, away) = (g.cities[&ours].pos, g.cities[&theirs].pos);
    g.spawn_unit("swordsman", 0, home);
    g.spawn_unit("swordsman", 1, away);
    let odds = with(AdvancedAi::enable_napoleon_reserves_every_chance);
    assert!(odds.napoleon_waits_to_declare(&g, 0, 1), "even odds");
    for pos in g.nbrs(home).into_iter().take(2) {
        g.spawn_unit("swordsman", 0, pos);
    }
    assert!(!odds.napoleon_waits_to_declare(&g, 0, 1), "three to one");

    let care = with(AdvancedAi::enable_napoleon_turns_to_the_attack_with_care);
    assert!(!care.napoleon_waits_to_declare(&g, 0, 1));
    g.cities.get_mut(&ours).unwrap().last_attacked = g.turn - 2;
    assert!(care.napoleon_waits_to_declare(&g, 0, 1));
}

#[test]
fn one_line_holds_against_another_peaceful_one_but_not_against_need() {
    let (mut g, _, _) = board(8);
    let mut ai = with(AdvancedAi::enable_napoleon_keeps_one_line);
    let mut next = plan(None, None);
    ai.napoleon_keep_the_line(&g, &mut next);
    g.turn += 2;
    next.strategy = GrandStrategy::Culture;
    ai.napoleon_keep_the_line(&g, &mut next);
    assert_eq!(next.strategy, GrandStrategy::Science, "too soon");
    next.strategy = GrandStrategy::Recovery;
    ai.napoleon_keep_the_line(&g, &mut next);
    assert_eq!(next.strategy, GrandStrategy::Recovery);
    next.strategy = GrandStrategy::Culture;
    ai.napoleon_keep_the_line(&g, &mut next);
    assert_eq!(
        next.strategy,
        GrandStrategy::Culture,
        "Recovery ends at once"
    );
    g.turn += g.standard_duration(LINE_TURNS);
    next.strategy = GrandStrategy::Science;
    ai.napoleon_keep_the_line(&g, &mut next);
    assert_eq!(
        next.strategy,
        GrandStrategy::Science,
        "it has had its turns"
    );
}

#[test]
fn a_threat_the_garrison_outweighs_is_met_not_fled() {
    let (mut g, ours, _) = board(14);
    g.at_war.insert((0, 1));
    let home = g.cities[&ours].pos;
    let ring: Vec<Pos> = g.nbrs(home).into_iter().collect();
    g.spawn_unit("swordsman", 0, home);
    let ai = with(AdvancedAi::enable_napoleon_marches_to_meet_it);
    assert!(
        !ai.napoleon_meets_the_threat(&g, 0, ours),
        "no hostile seen"
    );
    g.spawn_unit("swordsman", 1, ring[0]);
    assert!(!ai.napoleon_meets_the_threat(&g, 0, ours), "even");
    g.spawn_unit("swordsman", 0, ring[1]);
    assert!(ai.napoleon_meets_the_threat(&g, 0, ours), "two to one");
}

#[test]
fn a_front_we_can_hold_does_not_hide_another_city_in_danger() {
    let (mut g, guarded, exposed) = board(14);
    g.mirror_set_city_owner(exposed, 0);
    g.at_war.insert((0, 1));
    // The hit to the first city puts it at the top of the raw assessment.
    // Its relief force already outmatches the attackers, unlike the second.
    let home = g.cities[&guarded].pos;
    let ring: Vec<_> = g.nbrs(home).into_iter().collect();
    for &at in &ring[..2] {
        g.spawn_unit("knight", 0, at);
    }
    for &at in &ring[2..4] {
        g.spawn_unit("swordsman", 1, at);
    }
    g.cities.get_mut(&guarded).unwrap().hp = 30;
    g.cities.get_mut(&guarded).unwrap().last_attacked = g.turn;
    let at = g.nbrs(g.cities[&exposed].pos).into_iter().next().unwrap();
    let raider = g.spawn_unit("warrior", 1, at);
    std::sync::Arc::make_mut(&mut g.observed_city_strength)
        .extend([(guarded, 15.0), (exposed, 18.0)]);

    let mut ai = with(AdvancedAi::enable_napoleon_marches_to_meet_it);
    assert!(ai.napoleon_meets_the_threat(&g, 0, guarded));
    assert!(!ai.napoleon_meets_the_threat(&g, 0, exposed));
    assert_eq!(ai.threatened_city(&g, 0), Some(guarded));
    assert_eq!(
        AdvancedAi::new().planned_threatened_city(&g, 0),
        Some(guarded)
    );
    assert_eq!(ai.planned_threatened_city(&g, 0), Some(exposed));

    ai.enable_napoleon_cool_head();
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.planned_threatened_city(&g, 0), Some(exposed));
    g.remove_unit(raider);
    g.turn += 1;
    ai.napoleon_read_the_threat(&g, 0);
    assert_eq!(ai.planned_threatened_city(&g, 0), None);
}

#[test]
fn the_field_is_what_is_in_sight_and_near() {
    let (mut g, ours, _) = board(14);
    let home = g.cities[&ours].pos;
    assert_eq!(AdvancedAi::napoleon_field(&g, 0), (0.0, 0.0, vec![]));
    let ring: Vec<Pos> = g.nbrs(home).into_iter().collect();
    g.spawn_unit("swordsman", 0, home);
    g.spawn_unit("warrior", 1, ring[0]);
    assert_eq!(AdvancedAi::napoleon_field(&g, 0).0, 0.0, "at peace");
    g.at_war.insert((0, 1));
    let (hostile, near, posts) = AdvancedAi::napoleon_field(&g, 0);
    assert!(hostile > 0.0 && near > hostile, "{hostile} {near}");
    assert_eq!(posts, vec![ring[0]]);
    // XXIV reads those posts once the turn has looked at the field.
    let mut away = with(AdvancedAi::enable_napoleon_camps_away_from_the_enemy);
    assert_eq!(away.napoleon_site_credit(&g, 0, ring[0]), 0.0);
    away.napoleon_lend_weights(&g, 0, &plan(None, None));
    assert_eq!(away.napoleon_site_credit(&g, 0, ring[0]), -30.0);
}

#[test]
fn the_cards_are_priced_by_the_system_and_the_study() {
    let own = Weights::default();
    let lvi = lent(
        AdvancedAi::enable_napoleon_a_well_organised_system,
        &peace(),
    );
    assert_eq!(lvi.pol_production, own.pol_production * ESTABLISHMENT_SHARE);
    let lxxviii = lent(
        AdvancedAi::enable_napoleon_studies_the_great_captains,
        &peace(),
    );
    assert_eq!(lxxviii.pol_science, own.pol_science * ESTABLISHMENT_SHARE);
}

#[test]
fn uncharted_met_rival_does_not_slash_peacetime_army_floor() {
    let (mut g, _, theirs) = board(8);
    // Simulate a live board where player 1 is met but none of its cities have been charted yet.
    g.cities.remove(&theirs);
    let observed = std::sync::Arc::make_mut(&mut g.observed_military_power);
    observed.insert(0, 30.0);
    observed.insert(1, 105.0);

    // Pre-ocean contact: met rival with hidden cities is on our side of the map.
    let read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert!(!read.natural_frontier);
    assert_eq!(read.neighbour_power, 105.0);

    let mut ai = AdvancedAi::new();
    ai.enable_napoleon_establishments_before_the_army();
    ai.enable_napoleon_frontier_rests_on_nature();
    let floor = ai.base.w.mil_per_city;
    ai.napoleon_lend_weights(&g, 0, &plan(None, None));
    assert_eq!(ai.base.w.mil_per_city, floor);
    ai.napoleon_return_weights();

    // Post-ocean contact (Cartography known): a neutral uncharted rival clears natural_frontier
    // without inflating neighbour_power, while an Unfriendly one counts in neighbour_power.
    g.players[0].techs.insert(crate::name!("cartography"));
    let neutral_read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert!(!neutral_read.natural_frontier);
    assert_eq!(neutral_read.neighbour_power, 0.0);

    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_string());
    let hostile_read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert!(!hostile_read.natural_frontier);
    assert_eq!(hostile_read.neighbour_power, 105.0);

    // A declared friend with uncharted cities does not revoke natural_frontier or raise neighbour_power.
    g.players[1].observed_diplomatic_state.clear();
    g.players[0].friends_until.insert(1, g.turn + 30);
    g.players[1].friends_until.insert(0, g.turn + 30);
    let friend_read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert!(friend_read.natural_frontier);
    assert_eq!(friend_read.neighbour_power, 0.0);
}

#[test]
fn visible_rival_soldier_near_our_city_counts_as_neighbour() {
    let (mut g, ours, _) = board(14);
    let home = g.cities[&ours].pos;
    let near_tile = g
        .wdisk(home, 2)
        .into_iter()
        .find(|pos| *pos != home && !g.rules.is_water(&g.map.tiles[pos]))
        .expect("adjacent passable tile");
    g.spawn_unit("swordsman", 1, near_tile);
    let observed = std::sync::Arc::make_mut(&mut g.observed_military_power);
    observed.insert(0, 40.0);
    observed.insert(1, 120.0);

    let read = AdvancedAi::napoleon_campaign_read(&g, 0, &plan(None, None));
    assert!(!read.natural_frontier);
    assert_eq!(read.neighbour_power, 120.0);
}

#[test]
fn victory_planning_avoids_outmatched_field_battles_without_blocking_siege_sallies() {
    let own = Weights::default();
    let outmatched_field = CampaignRead {
        enemy_power: 130.0,
        ..war()
    };
    let outmatched_raiders = CampaignRead {
        field_hostile: 30.0,
        field_ours: 20.0,
        ..peace()
    };
    let outmatched_besieged = CampaignRead {
        threatened: true,
        ..outmatched_field.clone()
    };

    // Victory-planning seats activate Maxim X when outmatched and not besieged.
    let vp = AdvancedAi::new();
    for read in [&outmatched_field, &outmatched_raiders] {
        let mut w = own.clone();
        let spoke = vp.napoleon_lent(read, &mut w);
        assert_eq!(spoke, vec!["X"]);
        assert!((w.trade_caution - own.trade_caution * 1.6).abs() < 1e-9);
        assert!((w.mv_threat - own.mv_threat * 2.0).abs() < 1e-9);
    }

    // Under an active city siege, victory-planning seats stand down Maxim X so
    // Maxim XLII can still sally to break the siege.
    let mut besieged_w = own.clone();
    assert!(vp
        .napoleon_lent(&outmatched_besieged, &mut besieged_w)
        .is_empty());
    assert_eq!(besieged_w, own);

    let mut sally_vp = with(AdvancedAi::enable_napoleon_sallies_from_the_lines);
    let mut sally_w = own.clone();
    let spoke = sally_vp.napoleon_lent(&outmatched_besieged, &mut sally_w);
    assert_eq!(spoke, vec!["XLII"]);
    assert!((sally_w.mv_threat - own.mv_threat * 0.5).abs() < 1e-9);
    assert!((sally_w.trade_caution - own.trade_caution * 0.7).abs() < 1e-9);

    // Explicit `napoleon-inferior-avoids-the-battle` retains its unguarded firing
    // even when besieged.
    sally_vp.enable_napoleon_inferior_avoids_the_battle();
    let mut explicit_w = own.clone();
    let spoke = sally_vp.napoleon_lent(&outmatched_besieged, &mut explicit_w);
    assert_eq!(spoke, vec!["X", "XLII"]);

    // Legacy controller remains untouched when opt-in genes are off.
    let legacy = AdvancedAi::legacy();
    let mut legacy_w = own.clone();
    assert!(legacy
        .napoleon_lent(&outmatched_field, &mut legacy_w)
        .is_empty());
    assert_eq!(legacy_w, own);
}

#[test]
fn a_land_raider_cannot_disarm_the_alarm_about_a_fleet() {
    let (mut g, city, _) = board(14);
    g.at_war.insert((0, 1));
    let home = g.cities[&city].pos;
    let ring = g.nbrs(home);
    g.map.tiles.get_mut(&ring[0]).unwrap().terrain = crate::name!("coast");
    g.spawn_unit("swordsman", 0, ring[1]);
    let ai = with(AdvancedAi::enable_napoleon_marches_to_meet_it);
    let galley = g.spawn_test_unit("galley", 1, ring[0]);
    assert!(g.attack_reach(galley).contains(&home));
    assert!(!ai.napoleon_meets_the_threat(&g, 0, city));
    g.spawn_unit("scout", 1, ring[2]);
    assert!(!ai.napoleon_meets_the_threat(&g, 0, city));
    g.remove_unit(galley);
    assert!(ai.napoleon_meets_the_threat(&g, 0, city));
}

#[test]
fn the_ship_must_be_able_to_strike_this_city() {
    let (mut g, city, _) = board(14);
    g.at_war.insert((0, 1));
    let home = g.cities[&city].pos;
    let ring = g.nbrs(home);
    let lake = g
        .nbrs(ring[0])
        .into_iter()
        .find(|p| g.wdist(home, *p) == 2)
        .unwrap();
    g.map.tiles.get_mut(&lake).unwrap().terrain = crate::name!("coast");
    g.spawn_unit("swordsman", 0, ring[0]);
    g.spawn_unit("scout", 1, ring[1]);
    let ai = with(AdvancedAi::enable_napoleon_marches_to_meet_it);
    let galley = g.spawn_test_unit("galley", 1, lake);
    assert!(!g.attack_reach(galley).contains(&home));
    assert!(ai.napoleon_meets_the_threat(&g, 0, city));
    g.remove_unit(galley);
    let frigate = g.spawn_test_unit("frigate", 1, lake);
    assert!(g.attack_reach(frigate).contains(&home));
    assert!(!ai.napoleon_meets_the_threat(&g, 0, city));
    g.remove_unit(frigate);
    g.spawn_test_unit("frigate", 0, lake);
    assert!(ai.napoleon_meets_the_threat(&g, 0, city));
}

#[test]
fn domination_xxxi_ratio_and_no_front_wars_do_not_block_declarations() {
    let (mut g, ours, theirs) = board(8);
    let (home, away) = (g.cities[&ours].pos, g.cities[&theirs].pos);
    // Give seat 0 a 1.40x military power advantage (560 vs 400).
    let observed = std::sync::Arc::make_mut(&mut g.observed_military_power);
    observed.insert(0, 560.0);
    observed.insert(1, 400.0);
    let _ = (home, away);

    // Non-Domination planning seat still waits below 1.5x.
    let sci = with(AdvancedAi::enable_napoleon_reserves_every_chance);
    assert!(sci.napoleon_waits_to_declare(&g, 0, 1));

    // Assigned Domination planning seat declares at >= 1.35x.
    let mut dom = AdvancedAi::targeting(super::super::VictoryTarget::Domination);
    dom.enable_napoleon_reserves_every_chance();
    assert!(!dom.napoleon_waits_to_declare(&g, 0, 1));

    // Below 1.35x even Domination still holds.
    std::sync::Arc::make_mut(&mut g.observed_military_power).insert(0, 500.0);
    assert!(dom.napoleon_waits_to_declare(&g, 0, 1));

    // A no-front war (Culture Embargo war) against a third major must not hold
    // XXXI against our real campaign target, whereas a real front war does.
    let mut g3 = Game::new_full(3, 40, 26, 79_312, 250, 0, false);
    for uid in g3.units.keys().copied().collect::<Vec<_>>() {
        g3.remove_unit(uid);
    }
    for tile in g3.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    g3.found_city_for(0, (6, 8), None);
    g3.found_city_for(1, (14, 8), None);
    g3.found_city_for(2, (28, 8), None);
    g3.record_contact(0, 1);
    g3.record_contact(0, 2);
    g3.at_war.insert((0, 2));
    let obs3 = std::sync::Arc::make_mut(&mut g3.observed_military_power);
    obs3.insert(0, 800.0);
    obs3.insert(1, 400.0);
    obs3.insert(2, 400.0);
    assert!(
        dom.napoleon_waits_to_declare(&g3, 0, 1),
        "a real second-front war holds XXXI"
    );
    dom.culture_leader_war = Some(2);
    assert!(
        !dom.napoleon_waits_to_declare(&g3, 0, 1),
        "a no-front embargo war must not hold XXXI against our campaign target"
    );

    // Staged Domination army declares at >= 1.15x (e.g. 1.20x), while an
    // unstaged Domination seat still holds below 1.35x.
    let mut g_staged = Game::new_full(2, 32, 20, 79_313, 250, 0, false);
    for uid in g_staged.units.keys().copied().collect::<Vec<_>>() {
        g_staged.remove_unit(uid);
    }
    for tile in g_staged.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g_staged.found_city_for(0, (4, 8), None);
    let target_city = g_staged.found_city_for(1, (14, 8), None);
    g_staged.record_contact(0, 1);
    for pos in [(10, 8), (11, 8), (11, 9)] {
        g_staged.spawn_test_unit("man_at_arms", 0, pos);
    }
    let obs_s = std::sync::Arc::make_mut(&mut g_staged.observed_military_power);
    obs_s.insert(0, 480.0);
    obs_s.insert(1, 400.0);
    let mut dom_staged = AdvancedAi::targeting(super::super::VictoryTarget::Domination);
    dom_staged.enable_napoleon_reserves_every_chance();
    assert!(
        dom_staged.napoleon_waits_to_declare(&g_staged, 0, 1),
        "without a staged plan target city, 1.20x still waits for 1.35x"
    );
    dom_staged.plan = Some(super::super::StrategicPlan {
        strategy: super::super::GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(target_city),
        threatened_city: None,
        desired_cities: 2,
        assessed_turn: g_staged.turn,
    });
    assert!(
        !dom_staged.napoleon_waits_to_declare(&g_staged, 0, 1),
        "with a staged army on the target border, 1.20x passes DOMINATION_STAGED_CHANCE_RATIO"
    );
}

#[test]
fn the_nearest_pair_of_cities_is_the_one_measuring_every_pair_finds() {
    for map_topology in [MapTopology::Planet, MapTopology::Flat] {
        let mut g = Game::new_with(GameOptions {
            map_topology,
            barbarians: false,
            ..GameOptions::new(2, 40, 26, 79_311, 250, 0)
        });
        let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
        let mut own = Vec::new();
        let mut theirs = Vec::new();
        assert_eq!(AdvancedAi::nearest_cities(&g, 0, &own, 1), None);
        let mut dice = 7;
        for round in 0..12 {
            dice = (dice * 1_103 + 12_289) % 100_003;
            let pos = everywhere[dice % everywhere.len()];
            if g.city_at(pos).is_some() {
                continue;
            }
            g.place_city(round % 2, pos, None);
            [&mut own, &mut theirs][round % 2].push(pos);
            let mut every_pair = Vec::new();
            for &ours in &own {
                for &their in &theirs {
                    every_pair.push((g.wdist(ours, their), ours, their));
                }
            }
            let nearest = AdvancedAi::nearest_cities(&g, 0, &own, 1);
            assert_eq!(nearest, every_pair.into_iter().min());
        }
        assert!(own.len() > 3 && theirs.len() > 3);
    }
}
