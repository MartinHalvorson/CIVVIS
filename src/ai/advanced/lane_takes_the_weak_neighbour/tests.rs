//! Focused tests for `lane-takes-the-weak-neighbour`.

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::ai::advanced::GrandStrategy;
use std::sync::Arc;

/// Three majors at peace on the rule's first turn. Player 1 has a city six
/// tiles from our capital; we have 300 power against its 100 and player 2's 400.
fn board(lane: VictoryTarget) -> (Game, AdvancedAi) {
    let mut g = Game::new_full(3, 60, 40, 936_511, 650, 0, false);
    for pid in 0..3 {
        let settler = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| g.units[unit].kind == "settler")
            .unwrap();
        let pos = g.units[&settler].pos;
        g.found_city_for(pid, pos, None);
    }
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let home = g.cities[&g.player_city_ids(0)[0]].pos;
    let near = g
        .map
        .tiles
        .iter()
        .map(|(pos, _)| *pos)
        .find(|pos| g.wdist(home, *pos) == 6 && g.city_at(*pos).is_none())
        .unwrap();
    g.found_city_for(1, near, None);
    g.turn = g.standard_duration(WEAK_NEIGHBOUR_MIN_TURN);
    power(&mut g, [300.0, 100.0, 400.0]);
    let mut ai = AdvancedAi::targeting(lane);
    ai.enable_lane_takes_the_weak_neighbour();
    (g, ai)
}

fn power(g: &mut Game, of: [f64; 3]) {
    Arc::make_mut(&mut g.observed_military_power).extend(of.into_iter().enumerate());
}

fn aim(ai: &AdvancedAi) -> (Option<VictoryTarget>, Option<usize>) {
    (ai.victory_target, ai.forced_target_player)
}

const CAMPAIGN: (Option<VictoryTarget>, Option<usize>) = (Some(VictoryTarget::Domination), Some(1));

#[test]
fn it_is_opt_in() {
    opt_in_off_in_both_controllers("lane-takes-the-weak-neighbour", |ai| {
        ai.lane_takes_the_weak_neighbour
    });
}

#[test]
fn a_culture_or_science_seat_turns_on_a_weaker_neighbour() {
    for lane in [VictoryTarget::Culture, VictoryTarget::Science] {
        let (mut g, mut ai) = board(lane);
        ai.take_the_weak_neighbour(&g, 0);
        assert_eq!(aim(&ai), CAMPAIGN);
        g.turn += g.standard_duration(WEAK_NEIGHBOUR_PATIENCE);
        ai.take_the_weak_neighbour(&g, 0);
        assert_eq!(aim(&ai), (Some(lane), None), "and back to its own");
    }
    let (g, mut ai) = board(VictoryTarget::Culture);
    ai.disable_lane_takes_the_weak_neighbour();
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None), "gene off");
}

#[test]
fn every_other_seat_keeps_its_lane() {
    let stays = |what: &str, lane: VictoryTarget, change: fn(&mut Game)| {
        let (mut g, mut ai) = board(lane);
        change(&mut g);
        ai.take_the_weak_neighbour(&g, 0);
        assert_eq!(aim(&ai), (Some(lane), None), "{what}");
    };
    stays("a Religion seat", VictoryTarget::Religion, |_| {});
    stays("too early", VictoryTarget::Culture, |g| g.turn -= 1);
    stays("too even a match", VictoryTarget::Culture, |g| {
        power(g, [149.0, 100.0, 400.0]);
    });
    stays("a friend", VictoryTarget::Culture, |g| {
        let until = g.turn + 30;
        g.players[0].friends_until.insert(1, until);
        g.players[1].friends_until.insert(0, until);
    });
    stays("a war elsewhere", VictoryTarget::Culture, |g| {
        g.at_war.insert((0, 2));
    });
}

#[test]
fn it_goes_back_to_its_lane_when_the_war_is_over_and_rests() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.take_the_weak_neighbour(&g, 0);
    g.at_war.insert((0, 1));
    g.turn += 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    g.at_war.remove(&(0, 1));
    g.turn += 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None), "it rests");
    g.turn += g.standard_duration(WEAK_NEIGHBOUR_REST);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN, "and may leave again");
}

#[test]
fn it_goes_back_when_the_campaign_goes_nowhere() {
    let back = |what: &str, change: fn(&mut Game)| {
        let (mut g, mut ai) = board(VictoryTarget::Culture);
        ai.take_the_weak_neighbour(&g, 0);
        change(&mut g);
        ai.take_the_weak_neighbour(&g, 0);
        assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None), "{what}");
    };
    back("no war in time", |g| {
        g.turn += g.standard_duration(WEAK_NEIGHBOUR_PATIENCE);
    });
    back("another major at war with us", |g| {
        g.at_war.insert((0, 2));
    });
    back("its army caught up", |g| power(g, [300.0, 301.0, 400.0]));
}

#[test]
fn a_science_seat_with_rocketry_does_not_leave_and_goes_back() {
    let rocketry = |g: &mut Game| {
        g.players[0].techs.insert(crate::name!("rocketry"));
    };
    let (mut g, mut ai) = board(VictoryTarget::Science);
    rocketry(&mut g);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Science), None), "it stays");

    let (mut g, mut ai) = board(VictoryTarget::Science);
    ai.take_the_weak_neighbour(&g, 0);
    g.at_war.insert((0, 1));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    rocketry(&mut g);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Science), None), "it is back");

    let (mut g, mut ai) = board(VictoryTarget::Culture);
    rocketry(&mut g);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN, "a Culture seat still leaves");
}

#[test]
fn a_culture_seat_in_its_tourism_endgame_does_not_leave_and_goes_back() {
    let cold_war = |g: &mut Game| {
        g.players[0].civics.insert(crate::name!("cold_war"));
    };
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    cold_war(&mut g);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&ai),
        (Some(VictoryTarget::Culture), None),
        "Culture seat with Cold War stays on Culture"
    );

    // A Culture seat already away returns home once Cold War or Computers lands.
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.take_the_weak_neighbour(&g, 0);
    g.at_war.insert((0, 1));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    g.players[0].techs.insert(crate::name!("computers"));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&ai),
        (Some(VictoryTarget::Culture), None),
        "Computers brings Culture seat back from a neighbour war"
    );

    // Conservation alone holds Culture on lane once tourism is established (>= 40).
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    g.players[0].civics.insert(crate::name!("conservation"));
    Arc::make_mut(&mut g.observed_tourism_per_turn).insert(0, 45.0);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&ai),
        (Some(VictoryTarget::Culture), None),
        "Conservation with active tourism keeps Culture on lane"
    );

    // Frozen rivals keep pre-fix behavior.
    let (mut g, mut frozen) = board(VictoryTarget::Culture);
    cold_war(&mut g);
    frozen.set_rival_rules_frozen();
    frozen.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&frozen),
        CAMPAIGN,
        "frozen rival chair preserves pre-fix Culture neighbour campaign"
    );
}

#[test]
fn a_city_taken_restarts_the_clock() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.take_the_weak_neighbour(&g, 0);
    g.at_war.insert((0, 1));
    let patience = g.standard_duration(WEAK_NEIGHBOUR_PATIENCE);
    g.turn += patience - 1;
    let taken = g.player_city_ids(1)[1];
    g.cities.get_mut(&taken).unwrap().owner = 0;
    ai.take_the_weak_neighbour(&g, 0);
    g.turn += patience - 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    g.turn += 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None));
}

/// Game 10 on film: the neighbour's cities fell to others while we marched.
#[test]
fn a_city_somebody_else_took_before_our_war_does_not() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.take_the_weak_neighbour(&g, 0);
    let patience = g.standard_duration(WEAK_NEIGHBOUR_PATIENCE);
    g.turn += patience - 1;
    let taken = g.player_city_ids(1)[1];
    g.cities.get_mut(&taken).unwrap().owner = 2;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    g.turn += 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None));
}

#[test]
fn the_stalled_conquest_clock_leaves_it_alone() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.enable_stalled_conquest_takes_science();
    ai.take_the_weak_neighbour(&g, 0);
    g.turn = g.max_turns.min(g.game_speed.turn_limit()) - 1;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    ai.neighbour_campaign = None;
    ai.hand_over_a_stalled_conquest(&g, 0);
    assert_ne!(ai.victory_target, Some(VictoryTarget::Domination));
}

#[test]
fn the_march_does_not_use_up_the_war() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.take_the_weak_neighbour(&g, 0);
    let patience = g.standard_duration(WEAK_NEIGHBOUR_PATIENCE);
    g.turn += patience - 1;
    g.at_war.insert((0, 1));
    ai.take_the_weak_neighbour(&g, 0);
    g.turn += patience - 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN, "the clock runs from the declaration");
    g.turn += 1;
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None));
}

#[test]
fn a_war_already_running_with_that_neighbour_becomes_the_campaign() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    g.at_war.insert((0, 1));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), CAMPAIGN);
    g.at_war.remove(&(0, 1));
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None), "peace");

    let (mut g, mut ai) = board(VictoryTarget::Culture);
    g.at_war.extend([(0, 1), (0, 2)]);
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Culture), None), "two wars");
}

#[test]
fn a_war_they_declared_is_not_offered_peace_during_the_campaign() {
    let (mut g, mut ai) = board(VictoryTarget::Culture);
    ai.enable_unchosen_war_takes_the_first_peace();
    g.at_war.insert((0, 1));
    ai.unchosen_war_since.insert(1, g.turn - 20);
    let mut plan = ai.assess(&g, 0);
    plan.strategy = GrandStrategy::Culture;
    plan.desired_cities = 9;
    assert!(ai.unchosen_war_peace_since(&g, 0, 1, &plan).is_some());
    ai.take_the_weak_neighbour(&g, 0);
    plan.strategy = GrandStrategy::Conquest;
    plan.target_player = Some(1);
    assert_eq!(aim(&ai), CAMPAIGN);
    assert_eq!(ai.unchosen_war_peace_since(&g, 0, 1, &plan), None);
}

#[test]
fn it_leaves_from_one_and_a_half_times_the_neighbours_army() {
    for lane in [VictoryTarget::Culture, VictoryTarget::Science] {
        for (ours, leaves) in [(149.0, false), (150.0, true), (199.0, true)] {
            let (mut g, mut ai) = board(lane);
            power(&mut g, [ours, 100.0, 400.0]);
            ai.take_the_weak_neighbour(&g, 0);
            assert_eq!(aim(&ai) == CAMPAIGN, leaves, "{ours} against 100");
        }
    }
}

#[test]
fn trailing_or_no_diplo_science_seat_opens_early_snowball_window_with_frozen_parity() {
    let (mut g, mut ai) = board(VictoryTarget::Science);
    g.turn = g.standard_duration(EARLY_SCIENCE_SNOWBALL_MIN_TURN);
    power(&mut g, [170.0, 100.0, 400.0]);

    // With Diplomatic Victory enabled and 0 tech deficit, waits for WEAK_NEIGHBOUR_MIN_TURN.
    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(aim(&ai), (Some(VictoryTarget::Science), None));

    // With Diplomatic Victory closed, opens the early Turn-67 Online snowball window.
    g.victory_conditions.diplomatic = false;
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    frozen.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&frozen),
        (Some(VictoryTarget::Science), None),
        "frozen rival waits for standard turn 150"
    );

    ai.take_the_weak_neighbour(&g, 0);
    assert_eq!(
        aim(&ai),
        CAMPAIGN,
        "no-Diplo planning Science seat absorbs 1.7x weaker neighbor at early window"
    );

    // Culture seat still waits for standard turn 150 even when Diplomatic Victory is closed.
    let (mut c_g, mut c_ai) = board(VictoryTarget::Culture);
    c_g.turn = c_g.standard_duration(EARLY_SCIENCE_SNOWBALL_MIN_TURN);
    c_g.victory_conditions.diplomatic = false;
    power(&mut c_g, [170.0, 100.0, 400.0]);
    c_ai.take_the_weak_neighbour(&c_g, 0);
    assert_eq!(aim(&c_ai), (Some(VictoryTarget::Culture), None));
}
