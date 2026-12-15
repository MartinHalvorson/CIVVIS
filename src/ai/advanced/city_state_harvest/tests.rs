use super::super::*;
use super::{
    HARVEST_CITY_STATE_FROM_TURN, HARVEST_DECLARE_PATIENCE, HARVEST_FROM_TURN,
    HARVEST_MUSTER_BODIES,
};

/// Seat 0 with two cities and a Warrior; major 1 far away; city-state 2 with
/// one population-6 city four tiles from our capital, met and explored.
fn fixture() -> (Game, u32) {
    let mut g = Game::new_full(3, 40, 20, 4_354_001, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.found_city_for(0, (4, 8), None);
    g.found_city_for(0, (4, 14), None);
    g.found_city_for(1, (34, 8), None);
    let city = g.found_city_for(2, (8, 8), None);
    g.players[2].is_minor = true;
    g.cities.get_mut(&city).unwrap().pop = 6;
    for pid in 0..3 {
        for other in pid + 1..3 {
            g.record_contact(pid, other);
        }
    }
    g.players[0].explored.insert((8, 8));
    for _ in 0..4 {
        g.spawn_test_unit("warrior", 0, (4, 8));
    }
    g.current = 0;
    // The floors were read on Online games; the fixture plays at that speed.
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = HARVEST_CITY_STATE_FROM_TURN + 5;
    (g, city)
}

fn harvest_ai() -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_city_state_harvest();
    ai
}

#[cfg(any())]
fn off_names_nothing() {
    let (mut g, _) = fixture();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None);
    assert!(!g.players[0]
        .counters
        .contains_key("city_state_harvest:named"));
}

#[cfg(any())]
fn a_soft_city_state_city_beside_us_is_named() {
    let (mut g, city) = fixture();
    let mut ai = harvest_ai();
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), Some((2, city)));
    ai.maintain_city_state_harvest(&mut g, 0);
    let target = ai.city_state_harvest_target.clone().expect("named");
    assert_eq!((target.player, target.city), (2, city));
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:named"),
        Some(&1)
    );
}

#[cfg(any())]
fn not_before_the_turn_floor_or_when_unexplored() {
    let (mut g, _) = fixture();
    let ai = harvest_ai();
    g.players[0].explored.remove(&(8, 8));
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), None, "fog-honest");
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    g.turn = HARVEST_FROM_TURN - 1;
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None);
}

#[cfg(any())]
fn an_invested_or_foreign_suzerainty_is_kept() {
    let (mut g, _) = fixture();
    let ai = harvest_ai();
    g.players[1].envoys = vec![(2, 3)];
    assert_eq!(g.suzerain_of(2), Some(1));
    assert_eq!(
        ai.city_state_harvest_candidate(&g, 0),
        None,
        "a major's city-state"
    );
    let (mut g, _) = fixture();
    g.players[0].envoys = vec![(2, 2)];
    assert_eq!(
        ai.city_state_harvest_candidate(&g, 0),
        None,
        "our own investment"
    );
}

#[cfg(any())]
fn a_far_or_small_or_strong_city_state_is_skipped() {
    let ai = harvest_ai();
    let (mut g, city) = fixture();
    g.cities.get_mut(&city).unwrap().pop = 3;
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), None, "small");
    let (mut g, _) = fixture();
    for _ in 0..8 {
        g.spawn_test_unit("warrior", 2, (9, 8));
    }
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), None, "strong");
}

#[cfg(any())]
fn the_overlay_points_the_war_at_the_city_under_the_lane() {
    let (mut g, city) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    let science = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    let mut before = science.clone();
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut before);
    assert_eq!(
        before, science,
        "named, not yet at war: the plan is untouched"
    );
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(g.is_at_war(0, 2), "the muster declared");
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut plan);
    assert_eq!(
        plan.strategy,
        GrandStrategy::Science,
        "the lane keeps its strategy"
    );
    assert_eq!(plan.target_player, Some(2));
    assert_eq!(plan.target_city, Some(city));

    let mut threatened = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        threatened_city: Some(city),
        ..plan.clone()
    };
    threatened.target_player = None;
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut threatened);
    assert_eq!(
        threatened.strategy,
        GrandStrategy::Recovery,
        "a threatened city first"
    );
    assert_eq!(threatened.target_player, None);

    let mut gap_only = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        threatened_city: None,
        ..plan.clone()
    };
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut gap_only);
    assert_eq!(
        gap_only.strategy,
        GrandStrategy::Culture,
        "a power gap to a major we are not fighting is not the harvest's Recovery"
    );
}

#[cfg(any())]
fn a_major_war_or_spent_patience_releases_the_name() {
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(ai.city_state_harvest_target.is_some());
    g.at_war.insert((0, 1));
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None, "a major war");
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:released"),
        Some(&1)
    );

    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    for uid in g.player_unit_ids(0) {
        g.remove_unit(uid);
    }
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(!g.is_at_war(0, 2), "no muster, no declaration");
    g.turn += HARVEST_DECLARE_PATIENCE;
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None, "no declaration in time");
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None, "cooldown");
}

#[cfg(any())]
fn the_capture_is_counted() {
    let (mut g, city) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    g.at_war.insert((0, 2));
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:declared"),
        Some(&1)
    );
    g.cities.get_mut(&city).unwrap().owner = 0;
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None);
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:captured"),
        Some(&1)
    );
}

#[cfg(any())]
fn a_rebel_free_city_beside_us_is_named() {
    let (mut g, city) = fixture();
    g.players[2].is_barbarian = true;
    g.players[2].is_free_city = true;
    let mut ai = harvest_ai();
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), Some((2, city)));
    ai.maintain_city_state_harvest(&mut g, 0);
    let target = ai.city_state_harvest_target.clone().expect("named");
    assert_eq!(
        target.declared_turn,
        Some(g.turn),
        "a Free City is always at war"
    );
}

#[cfg(any())]
fn a_muster_beside_the_city_declares_and_a_thin_one_does_not() {
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(g.is_at_war(0, 2));
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:declared"),
        Some(&1)
    );

    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    let ours = g.player_unit_ids(0);
    for uid in ours.iter().skip(HARVEST_MUSTER_BODIES - 1) {
        g.remove_unit(*uid);
    }
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(!g.is_at_war(0, 2), "two bodies are not a muster");
}

#[cfg(any())]
fn a_city_state_waits_for_the_expansion_window_and_skips_a_science_seat() {
    let (mut g, city) = fixture();
    let ai = harvest_ai();
    g.turn = HARVEST_CITY_STATE_FROM_TURN - 1;
    assert_eq!(
        ai.city_state_harvest_candidate(&g, 0),
        None,
        "inside the window"
    );
    g.turn = HARVEST_CITY_STATE_FROM_TURN;
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), Some((2, city)));

    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_city_state_harvest();
    assert_eq!(
        science.city_state_harvest_candidate(&g, 0),
        None,
        "a Science seat"
    );

    g.players[2].is_barbarian = true;
    g.players[2].is_free_city = true;
    g.turn = HARVEST_FROM_TURN + 1;
    assert_eq!(
        science.city_state_harvest_candidate(&g, 0),
        Some((2, city)),
        "our rebel Free City is retaken early and on any lane"
    );
}

#[cfg(any())]
fn a_released_harvest_war_still_lifts_a_power_gap_recovery() {
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(g.is_at_war(0, 2), "declared");
    ai.city_state_harvest_target = None;
    let mut plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut plan);
    assert_eq!(plan.strategy, GrandStrategy::Culture);
    assert_eq!(plan.target_player, None, "no name, no target");

    g.at_war.insert((0, 1));
    let mut major = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        ..plan.clone()
    };
    ai.apply_city_state_harvest_to_strategy(&g, 0, &mut major);
    assert_eq!(
        major.strategy,
        GrandStrategy::Recovery,
        "a major war keeps Recovery"
    );
}

#[cfg(any())]
fn a_shifted_city_id_or_owner_seat_is_re_read_from_the_tile() {
    let (mut g, city) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(ai.city_state_harvest_target.is_some(), "named");
    // Live, the next decision frame's mirror can number the same city and
    // the same city-state differently.
    {
        let target = ai.city_state_harvest_target.as_mut().unwrap();
        target.city = 424_242;
        target.player = 1;
    }
    ai.maintain_city_state_harvest(&mut g, 0);
    let target = ai
        .city_state_harvest_target
        .clone()
        .expect("kept: the city on the tile is still the city-state's");
    assert_eq!((target.player, target.city), (2, city));
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:released"),
        None
    );
}

#[cfg(any())]
fn a_war_the_host_refused_releases_the_name() {
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(
        g.is_at_war(0, 2),
        "the model holds the declaration for the frame"
    );
    // Live, the next frame's mirror reads the host, which refused it.
    g.at_war.retain(|pair| *pair != (0, 2) && *pair != (2, 0));
    assert!(!g.is_at_war(0, 2));
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None);
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:refused"),
        Some(&1)
    );
    assert_eq!(ai.city_state_harvest_war, None, "no war to remember");
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None, "the cooldown holds");
}

#[cfg(any())]
fn the_floors_follow_the_game_speed() {
    let (mut g, city) = fixture();
    let ai = harvest_ai();
    g.game_speed = crate::setup::GameSpeed::Standard;
    g.turn = HARVEST_CITY_STATE_FROM_TURN + 5;
    assert_eq!(
        ai.city_state_harvest_candidate(&g, 0),
        None,
        "t105 on Standard is t52 on Online, inside the expansion window"
    );
    g.turn = 2 * HARVEST_CITY_STATE_FROM_TURN;
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), Some((2, city)));
    assert_eq!(
        super::harvest_floor(&g, HARVEST_FROM_TURN),
        2 * HARVEST_FROM_TURN
    );
}

/// Twelve Warriors of ours (the power-share filter passes) beside a
/// city-state whose one Line Infantry, seen by the Warrior at (7, 8),
/// one-shots every one of them.
fn outclassing_garrison(g: &mut Game) {
    for _ in 0..8 {
        g.spawn_test_unit("warrior", 0, (4, 8));
    }
    g.spawn_test_unit("warrior", 0, (7, 8));
    g.spawn_test_unit("line_infantry", 2, (9, 8));
    assert!(g.military_power(2) <= super::HARVEST_MAX_POWER_SHARE * g.military_power(0));
}

#[cfg(any())]
fn an_outclassed_army_names_no_target() {
    let (mut g, city) = fixture();
    let ai = harvest_ai();
    assert_eq!(ai.city_state_harvest_candidate(&g, 0), Some((2, city)));
    outclassing_garrison(&mut g);
    assert!(crate::ai::advanced::outclassed_siege::field_outclasses(
        &g,
        0,
        2,
        (8, 8)
    ));
    assert_eq!(
        ai.city_state_harvest_candidate(&g, 0),
        None,
        "the field outclasses us"
    );
}

#[cfg(any())]
fn a_named_target_outclassed_four_turns_running_is_released() {
    let (mut g, _) = fixture();
    let mut ai = harvest_ai();
    ai.maintain_city_state_harvest(&mut g, 0);
    assert!(ai.city_state_harvest_target.is_some(), "named");
    outclassing_garrison(&mut g);
    for turn in 0..super::STREAK_TURNS - 1 {
        g.turn += 1;
        ai.maintain_city_state_harvest(&mut g, 0);
        assert!(
            ai.city_state_harvest_target.is_some(),
            "turn {turn}: a streak, not one reading"
        );
        assert!(!g.is_at_war(0, 2), "no declaration while outclassed");
    }
    g.turn += 1;
    ai.maintain_city_state_harvest(&mut g, 0);
    assert_eq!(ai.city_state_harvest_target, None);
    assert_eq!(
        g.players[0].counters.get("city_state_harvest:outclassed"),
        Some(&1)
    );
}
