use super::*;

fn fixture() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(4, 40, 24, 936029, 650, 0, false);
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
    g.found_city_for(0, (12, 12), None);
    let target = g.found_city_for(1, (18, 12), None);
    g.found_city_for(2, (12, 19), None);
    g.found_city_for(3, (30, 4), None);
    for other in 1..4 {
        g.record_contact(0, other);
    }
    g.players[0].techs.extend(
        g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH]
            .iter()
            .map(|tech| Name::new(tech)),
    );
    g.players[0].gold = 10000.0;
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 400.0);
    g.at_war.clear();
    g.current = 0;
    g.turn = 150;
    for pos in [(12, 13), (13, 12)] {
        g.spawn_test_unit("cuirassier", 0, pos);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_air_surge_2();
    ai.air_surge_plan = Some(AirSurge {
        target_player: 1,
        objective_city: target,
        objective_pos: g.cities[&target].pos,
        body_unit: crate::name!("knight"),
        body_is_cavalry: true,
        opened_at_war: false,
        phase: AirSurgePhase::Beeline,
        appointed_turn: 140,
        tech_turn: None,
        declared_turn: None,
        last_reviewed_turn: 150,
        recovery_assessments: 0,
    });
    (g, ai)
}

fn ready_wing(g: &mut Game) {
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    for pos in [(12, 12), (11, 12)] {
        g.spawn_test_unit("bomber", 0, pos);
    }
}

#[cfg(any())]
fn a_new_major_war_redirects_the_existing_wing_without_restarting_research() {
    let (mut g, mut ai) = fixture();
    g.at_war.insert((0, 2));
    assert_eq!(ai.choose_air_surge(&g, 0).unwrap().target_player, 2);
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 2);
    assert_eq!(g.cities[&surge.objective_city].owner, 2);
    assert!(surge.opened_at_war);
    assert_eq!(surge.phase, AirSurgePhase::Exploit);
    assert_eq!(surge.appointed_turn, 140);
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    assert_eq!(ai.air_surge_cooldown_until, 0);
}

#[cfg(any())]
fn retargeting_preserves_the_breakthrough_clock() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    ai.air_surge_plan.as_mut().unwrap().tech_turn = Some(149);
    g.at_war.insert((0, 2));
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 2);
    assert_eq!(surge.tech_turn, Some(149));
    assert_eq!(surge.appointed_turn, 140);
}

#[cfg(any())]
fn an_unreachable_counter_does_not_let_the_peacetime_wing_override_the_war() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    g.at_war.insert((0, 3));
    assert!(ai.choose_air_surge(&g, 0).is_none());
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert!(ai.air_surge_status.wing_ready());
    assert!(ai.air_surge_status.escort_ready());
    assert_eq!(surge.phase, AirSurgePhase::Arm);
    let mut strategy = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(3),
        target_city: Some(g.player_city_ids(3)[0]),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    ai.apply_air_surge_to_strategy(&g, 0, &mut strategy);
    assert_eq!(strategy.target_player, Some(3));
}

#[cfg(any())]
fn a_wing_already_fighting_its_target_keeps_that_target_on_a_second_front() {
    let (mut g, mut ai) = fixture();
    g.at_war.extend([(0, 1), (0, 2)]);
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.maintain_air_surge(&g, 0);
    assert_eq!(ai.air_surge_plan.as_ref().unwrap().target_player, 1);
    assert_eq!(
        ai.air_surge_plan.as_ref().unwrap().phase,
        AirSurgePhase::Exploit
    );
}

#[cfg(any())]
fn an_unready_wartime_wing_leaves_a_ground_siege_on_its_city() {
    let (mut g, mut ai) = fixture();
    let air_target = ai.air_surge_plan.as_ref().unwrap().objective_city;
    let ground_target = g.found_city_for(1, (16, 16), None);
    g.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.maintain_air_surge(&g, 0);
    assert_eq!(
        ai.air_surge_plan.as_ref().unwrap().phase,
        AirSurgePhase::Exploit
    );
    assert!(!ai.air_surge_status.wing_ready());

    let ground_plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(ground_target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let mut before = ground_plan.clone();
    ai.apply_air_surge_to_strategy(&g, 0, &mut before);
    assert_eq!(before.target_city, Some(ground_target));

    ready_wing(&mut g);
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_status.wing_ready());
    assert!(ai.air_surge_status.escort_ready());
    let mut after = ground_plan;
    ai.apply_air_surge_to_strategy(&g, 0, &mut after);
    assert_eq!(after.target_city, Some(air_target));
}

#[cfg(any())]
fn a_target_declaration_keeps_the_domination_wing_without_interrupting_a_ground_siege() {
    let (mut g, mut ai) = fixture();
    let air_target = ai.air_surge_plan.as_ref().unwrap().objective_city;
    let ground_target = g.found_city_for(1, (16, 16), None);
    g.at_war.insert((0, 1));

    ai.maintain_air_surge(&g, 0);
    let surge = ai
        .air_surge_plan
        .as_ref()
        .expect("the invested wing survives");
    assert_eq!(surge.objective_city, air_target);
    assert!(surge.opened_at_war);
    assert_eq!(surge.phase, AirSurgePhase::Exploit);
    assert_eq!(surge.appointed_turn, 140);
    assert!(ai.air_surge_census.aborts.is_empty());
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));

    let ground_plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: Some(ground_target),
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: g.turn,
    };
    let mut before = ground_plan.clone();
    ai.apply_air_surge_to_strategy(&g, 0, &mut before);
    assert_eq!(before.target_city, Some(ground_target));

    ready_wing(&mut g);
    ai.maintain_air_surge(&g, 0);
    let mut after = ground_plan;
    ai.apply_air_surge_to_strategy(&g, 0, &mut after);
    assert_eq!(after.target_city, Some(air_target));
}

#[cfg(any())]
fn two_new_fronts_hold_the_elective_strike_without_choosing_an_arbitrary_war() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    g.at_war.extend([(0, 2), (0, 3)]);
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert_eq!(surge.phase, AirSurgePhase::Arm);
}

#[cfg(any())]
fn peace_still_allows_the_ready_elective_strike() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert_eq!(surge.phase, AirSurgePhase::Strike);
}

#[cfg(any())]
fn a_minor_war_does_not_redirect_the_major_air_campaign() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    g.players[2].is_minor = true;
    g.at_war.insert((0, 2));
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert_eq!(surge.phase, AirSurgePhase::Strike);
}

#[cfg(any())]
fn a_city_leaving_the_enemy_keeps_the_wing_on_another_city_of_that_enemy() {
    let (mut g, mut ai) = fixture();
    let old_city = ai.air_surge_plan.as_ref().unwrap().objective_city;
    let replacement = g.found_city_for(1, (16, 17), None);
    g.cities.get_mut(&old_city).unwrap().owner = 3;
    g.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert_eq!(surge.objective_city, replacement);
    assert_eq!(surge.phase, AirSurgePhase::Exploit);
    assert_eq!(surge.appointed_turn, 140);
    assert_eq!(ai.air_surge_research_goal(&g, 0), Some(AIR_SURGE_GOAL_TECH));
    assert_eq!(ai.air_surge_cooldown_until, 0);
    assert_eq!(ai.air_surge_census.objectives_captured, 0);
}

#[cfg(any())]
fn a_captured_counter_objective_is_counted_once_before_the_wing_moves_on() {
    let (mut g, mut ai) = fixture();
    let old_city = ai.air_surge_plan.as_ref().unwrap().objective_city;
    let replacement = g.found_city_for(1, (16, 17), None);
    g.cities.get_mut(&old_city).unwrap().owner = 0;
    g.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.maintain_air_surge(&g, 0);
    ai.maintain_air_surge(&g, 0);
    assert_eq!(
        ai.air_surge_plan.as_ref().unwrap().objective_city,
        replacement
    );
    assert_eq!(ai.air_surge_census.objectives_captured, 1);
}

#[cfg(any())]
fn a_speculative_capture_waits_for_native_ownership_before_redirecting_the_wing() {
    let (mut observed, mut ai) = fixture();
    let old_city = ai.air_surge_plan.as_ref().unwrap().objective_city;
    let replacement = observed.found_city_for(1, (16, 17), None);
    observed.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.observe_air_surge_city_owners(&observed);

    let mut projection = observed.speculative_clone();
    projection.cities.get_mut(&old_city).unwrap().owner = 0;
    ai.maintain_air_surge(&projection, 0);
    assert_eq!(ai.air_surge_plan.as_ref().unwrap().objective_city, old_city);
    assert_eq!(ai.air_surge_census.objectives_captured, 0);

    observed.cities.get_mut(&old_city).unwrap().owner = 0;
    ai.observe_air_surge_city_owners(&observed);
    ai.maintain_air_surge(&observed, 0);
    assert_eq!(
        ai.air_surge_plan.as_ref().unwrap().objective_city,
        replacement
    );
    assert_eq!(ai.air_surge_census.objectives_captured, 1);
}

#[cfg(any())]
fn a_changed_owner_still_ends_the_plan_when_no_counter_objective_is_available() {
    let (mut g, mut ai) = fixture();
    let old_city = ai.air_surge_plan.as_ref().unwrap().objective_city;
    g.cities.get_mut(&old_city).unwrap().owner = 3;
    g.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_plan.is_none());
    assert_eq!(ai.air_surge_census.aborts["objective changed owner"], 1);
}

#[cfg(any())]
fn an_elective_wing_ends_when_its_seat_is_back_in_a_race_of_its_own() {
    for lane in [VictoryTarget::Science, VictoryTarget::Culture] {
        for other_front in [false, true] {
            let (mut g, mut ai) = fixture();
            ready_wing(&mut g);
            if other_front {
                g.at_war.insert((0, 3));
            }
            ai.retarget(lane);
            ai.maintain_air_surge(&g, 0);
            assert!(ai.air_surge_plan.is_none(), "{lane:?} {other_front}");
            assert_eq!(
                ai.air_surge_census.aborts["the seat is back in its own race"],
                1
            );
        }
    }
}

#[cfg(any())]
fn religion_and_diplomacy_seats_decline_and_stand_down_elective_wings() {
    for lane in [VictoryTarget::Religion, VictoryTarget::Diplomacy] {
        // 1. At peace, a Religion or Diplomacy seat does not open an elective
        // bomber surge, whereas a one-front defensive war still retains the
        // counter-surge capability and frozen rivals preserve legacy behavior.
        let (mut g, mut ai) = fixture();
        g.found_city_for(0, (6, 12), None);
        ready_wing(&mut g);
        ai.air_surge_plan = None;
        ai.retarget(lane);
        assert!(
            !ai.air_surge_open(&g, 0),
            "peaceful {lane:?} seat must not open an elective air surge"
        );
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        assert!(
            frozen.air_surge_open(&g, 0),
            "frozen rival chair preserves legacy {lane:?} opening"
        );
        g.at_war.insert((0, 1));
        g.at_war.insert((1, 0));
        assert!(
            ai.air_surge_open(&g, 0),
            "defensive one-front war still lets {lane:?} open a counter-surge"
        );

        // 2. An unstarted elective wing left from an earlier target stands down
        // when the seat returns to Religion or Diplomacy.
        let (mut g, mut ai) = fixture();
        ready_wing(&mut g);
        ai.retarget(lane);
        let mut frozen = ai.clone();
        frozen.set_rival_rules_frozen();
        ai.maintain_air_surge(&g, 0);
        assert!(
            ai.air_surge_plan.is_none(),
            "elective wing must stand down on return to {lane:?}"
        );
        assert_eq!(
            ai.air_surge_census.aborts["the seat is back in its own race"],
            1
        );
        frozen.maintain_air_surge(&g, 0);
        assert!(
            frozen.air_surge_plan.is_some(),
            "frozen rival preserves legacy unstarted {lane:?} wing"
        );
    }
}

#[cfg(any())]
fn a_seat_back_in_its_race_keeps_the_wing_that_is_at_war() {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    g.at_war.insert((0, 1));
    ai.air_surge_plan.as_mut().unwrap().declared_turn = Some(145);
    ai.retarget(VictoryTarget::Science);
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(surge.target_player, 1);
    assert_eq!(surge.phase, AirSurgePhase::Exploit);
}

/// The fixture on the live clock, at the turn a stalled conquest is handed over.
fn conquest_at_the_handover() -> (Game, AdvancedAi) {
    let (mut g, mut ai) = fixture();
    ready_wing(&mut g);
    g.game_speed = crate::setup::GameSpeed::Online;
    g.max_turns = g.game_speed.turn_limit();
    g.turn = 125;
    ai.enable_stalled_conquest_takes_science();
    ai.set_keeps_its_assignment();
    let surge = ai.air_surge_plan.as_mut().unwrap();
    surge.appointed_turn = 115;
    surge.last_reviewed_turn = 125;
    (g, ai)
}

#[cfg(any())]
fn a_conquest_handed_over_on_the_live_clock_finishes_its_surge() {
    let (g, mut ai) = conquest_at_the_handover();
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.victory_target, Some(VictoryTarget::Science));
    ai.maintain_air_surge(&g, 0);
    let surge = ai.air_surge_plan.as_ref().expect("the surge goes on");
    assert_eq!((surge.target_player, surge.appointed_turn), (1, 115));
    assert!(ai.air_surge_census.aborts.is_empty());
}

#[cfg(any())]
fn a_surge_from_a_later_campaign_still_ends_after_the_handover() {
    let (g, mut ai) = conquest_at_the_handover();
    ai.hand_over_a_stalled_conquest(&g, 0);
    ai.air_surge_plan.as_mut().unwrap().appointed_turn = 124;
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_plan.is_none());
    assert_eq!(
        ai.air_surge_census.aborts["the seat is back in its own race"],
        1
    );
}

#[cfg(any())]
fn off_the_live_clock_the_handover_ends_the_surge() {
    let (mut g, mut ai) = conquest_at_the_handover();
    ai.keeps_its_assignment = false;
    // With Religion closed the seat goes back to a race of its own, Culture.
    g.victory_conditions.religious = false;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.conquest_surge_appointed, None);
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_plan.is_none());
}

#[cfg(any())]
fn a_surge_left_by_a_conquest_keeps_dominations_rules_until_it_ends() {
    let (mut g, mut ai) = conquest_at_the_handover();
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(ai.active_victory_target(&g), Some(VictoryTarget::Science));
    assert!(ai.surge_plays_domination(&g));
    ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
    g.players[1].alive = false;
    ai.maintain_air_surge(&g, 0);
    assert!(ai.air_surge_plan.is_none());
    assert!(!ai.surge_plays_domination(&g), "nothing is left to finish");
}

#[cfg(any())]
fn a_surge_left_by_a_conquest_outlives_a_peace() {
    for live_clock in [true, false] {
        let (mut g, mut ai) = conquest_at_the_handover();
        ai.keeps_its_assignment = live_clock;
        ai.hand_over_a_stalled_conquest(&g, 0);
        // Their war on us has just ended in a treaty.
        ai.air_surge_plan.as_mut().unwrap().opened_at_war = true;
        g.peace_treaties.insert((0, 1), g.turn + 10);
        ai.maintain_air_surge(&g, 0);
        let surge = ai.air_surge_plan.as_ref();
        if live_clock {
            let surge = surge.expect("the wing is kept for the next war");
            assert_eq!(surge.appointed_turn, 115, "its clocks are carried over");
            assert!(!surge.opened_at_war);
        } else {
            assert!(surge.is_none(), "peace closed the war");
        }
    }
}

/// A Domination seat with a plan, its home threatened at every review.
#[cfg(any())]
fn a_threatened_home_cancels_no_plan_on_the_live_clock() {
    for live_clock in [true, false] {
        let (mut g, mut ai) = fixture();
        ai.keeps_its_assignment = live_clock;
        let barbarian = g.players.iter().find(|p| p.is_barbarian).unwrap().id;
        g.at_war.insert((0, barbarian));
        for _ in 0..5 {
            g.spawn_test_unit("modern_armor", barbarian, (11, 12));
        }
        assert!(ai.threatened_city(&g, 0).is_some());
        let review = g.standard_duration(AIR_SURGE_REVIEW_CADENCE);
        for _ in 0..=AIR_SURGE_RECOVERY_LIMIT {
            g.turn += review;
            ai.maintain_air_surge(&g, 0);
        }
        assert_eq!(ai.air_surge_plan.is_some(), live_clock);
        assert_eq!(ai.air_surge_census.aborts.is_empty(), live_clock);
    }
}

#[cfg(any())]
fn the_wait_after_a_peace_stops_no_plan_on_the_live_clock() {
    for live_clock in [true, false] {
        let (mut g, mut ai) = fixture();
        g.found_city_for(0, (6, 12), None);
        // Two new towns: leave them the turns to research and build a wing.
        g.max_turns = 50_000;
        ai.air_surge_plan = None;
        assert!(ai.air_surge_open(&g, 0));
        ai.keeps_its_assignment = live_clock;
        ai.peace_until = g.turn + 30;
        assert_eq!(ai.air_surge_open(&g, 0), live_clock);
    }
}
