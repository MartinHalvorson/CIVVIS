//! Opening assignment, compatibility with the other planners and lost races.

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;

fn opening(players: usize) -> Game {
    let mut g = Game::new_full(players, 60, 40, 396_818, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    g.players[0].civ = "Rome".to_string();
    g.victory_conditions = VictoryConditions::default();
    g.victory_conditions.diplomatic = true;
    g.victory_conditions.religious = true;
    g.victory_conditions.science = true;
    g
}

fn adaptive() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.enable_religion_lane_hands_over();
    ai
}

fn choice(g: &Game) -> Option<VictoryTarget> {
    let mut ai = adaptive();
    ai.choose_early_victory(g, 0);
    ai.victory_target()
}

#[test]
fn opt_in_only_and_wired_before_planning() {
    opt_in_off_in_both_controllers("adaptive-early-victory", |ai| ai.adaptive_early_victory);
    let mut g = opening(6);
    let mut off = AdvancedAi::new();
    off.choose_early_victory(&g, 0);
    assert_eq!(off.victory_target(), None);
    let mut ai = adaptive();
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Diplomacy));
}

#[test]
fn enabled_assignments_portfolio_and_counter_campaigns_take_precedence() {
    let mut g = opening(6);
    let mut ai = adaptive();
    for lane in VictoryTarget::ALL {
        ai.retarget(lane);
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(lane));
    }
    g.victory_conditions.science = false;
    ai.retarget_against(VictoryTarget::Science, 2);
    ai.release_disabled_target(&g);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    assert_eq!(ai.forced_target_player(), Some(2));

    let mut portfolio = adaptive();
    portfolio.enable_victory_portfolio();
    portfolio.choose_early_victory(&g, 0);
    assert_eq!(portfolio.victory_target(), None);
}

#[test]
fn disabled_assignment_yields_to_a_live_race_and_neither_disabled_race_is_chosen() {
    let mut g = opening(6);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.retarget(VictoryTarget::Diplomacy);
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.victory_conditions.religious = false;
    g.victory_conditions.score = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Science));
    g.victory_conditions.science = false;
    assert_eq!(choice(&g), Some(VictoryTarget::Score));
    g.victory_conditions.score = false;
    assert_eq!(choice(&g), None);
}

#[test]
fn large_tables_can_start_the_space_race_after_releasing_a_disabled_assignment() {
    let mut g = opening(6);
    g.victory_conditions = VictoryConditions::parse("science,culture,domination,score").unwrap();
    for assigned in [VictoryTarget::Diplomacy, VictoryTarget::Religion] {
        let mut ai = adaptive();
        ai.retarget(assigned);
        ai.plan_observed_turn(&mut g.clone(), 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    }
    for assigned in [
        VictoryTarget::Culture,
        VictoryTarget::Domination,
        VictoryTarget::Score,
    ] {
        let mut ai = adaptive();
        ai.retarget(assigned);
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(assigned));
    }
}

#[test]
fn the_space_opening_stays_inside_the_adaptive_lobby_and_clock() {
    for players in [2, 3, 4, 6, 8] {
        let mut g = opening(players);
        g.victory_conditions = VictoryConditions::parse("science,score").unwrap();
        assert_eq!(choice(&g), (players >= 4).then_some(VictoryTarget::Science));
        g.victory_conditions.score = false;
        assert_eq!(choice(&g), None);
        g.victory_conditions.score = true;
        g.max_turns = 120;
        assert_eq!(choice(&g), None);
        g.max_turns = 250;
        g.turn = 26;
        assert_eq!(choice(&g), None);
    }
}

#[test]
fn a_contested_prophet_requires_a_usable_exit() {
    let mut g = opening(6);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.disable_religion_lane_hands_over();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), None);
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    g.victory_conditions.science = false;
    g.victory_conditions.culture = false;
    g.victory_conditions.domination = false;
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    g.victory_conditions.score = false;
    assert_eq!(choice(&g), None);
    g.players[0].prophet_pending = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn a_lost_prophet_race_stays_lost_after_the_handover() {
    let mut g = opening(6);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    for rival in 1..=g.max_religions() {
        g.players[rival].religion = Some(format!("faith_{rival}"));
    }
    assert_eq!(choice(&g), None);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}

#[test]
fn kongo_requires_evidence_it_can_found() {
    let mut g = opening(4);
    g.victory_conditions.diplomatic = false;
    g.players[0].civ = "Kongo".to_string();
    assert_eq!(choice(&g), None);
    g.players[0].religion = Some("founded".to_string());
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn the_opening_window_and_minimum_clock_scale_with_speed() {
    for (speed, last, minimum) in [
        (GameSpeed::Online, 25, 200),
        (GameSpeed::Quick, 33, 264),
        (GameSpeed::Standard, 50, 400),
        (GameSpeed::Epic, 75, 600),
        (GameSpeed::Marathon, 150, 1200),
    ] {
        let mut g = opening(4);
        g.game_speed = speed;
        g.turn = last;
        g.max_turns = minimum;
        assert_eq!(choice(&g), Some(VictoryTarget::Diplomacy));
        g.max_turns -= 1;
        assert_eq!(choice(&g), None);
        g.max_turns += 1;
        g.turn += 1;
        assert_eq!(choice(&g), None);
    }
}

#[test]
fn unassigned_capital_or_score_duel_opens_for_points() {
    let mut g = opening(2);
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    assert_eq!(choice(&g), Some(VictoryTarget::Score));
    let mut ai = adaptive();
    ai.retarget(VictoryTarget::Science);
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Score));

    ai.retarget(VictoryTarget::Domination);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Domination));
    let mut off = AdvancedAi::new();
    off.choose_early_victory(&g, 0);
    assert_eq!(off.victory_target(), None);
}

#[test]
fn points_opening_covers_any_table_left_to_the_tally() {
    for players in [2, 3, 4, 6, 8] {
        for enabled in ["score", "domination,score"] {
            let mut g = opening(players);
            g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
            assert_eq!(choice(&g), Some(VictoryTarget::Score));
        }
    }
    let mut g = opening(6);
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    for (assigned, expected) in [
        (VictoryTarget::Science, VictoryTarget::Score),
        (VictoryTarget::Domination, VictoryTarget::Domination),
    ] {
        let mut ai = adaptive();
        ai.retarget(assigned);
        ai.plan_observed_turn(&mut g.clone(), 0);
        assert_eq!(ai.victory_target(), Some(expected));
    }
}

#[test]
fn points_opening_needs_score_a_full_clock_and_no_earlier_race() {
    let mut g = opening(2);
    for enabled in [
        "domination",
        "domination,score,science",
        "domination,score,culture",
        "domination,score,diplomatic",
    ] {
        g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
        assert_eq!(choice(&g), None, "{enabled}");
    }
    for players in [3, 4, 6] {
        let mut g = opening(players);
        g.victory_conditions = VictoryConditions::parse("domination,score,culture").unwrap();
        assert_eq!(choice(&g), (players >= 4).then_some(VictoryTarget::Score));
        g.victory_conditions = VictoryConditions::parse("score").unwrap();
        g.max_turns = 199;
        assert_eq!(choice(&g), None);
        g.max_turns = 250;
        g.players[0].team = Some(5);
        g.players[players - 1].team = Some(5);
        assert_eq!(choice(&g), None);
    }
    g.victory_conditions = VictoryConditions::parse("domination,score").unwrap();
    g.turn = 26;
    assert_eq!(choice(&g), None);
    g.turn = 1;
    g.players[0].team = Some(5);
    g.players[1].team = Some(5);
    assert_eq!(choice(&g), None);
}

#[test]
fn a_large_field_can_plan_for_the_tally_alongside_tourism() {
    for players in [2, 3, 4, 6, 8] {
        let mut g = opening(players);
        for enabled in ["culture,score", "domination,culture,score"] {
            g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
            let expected = (players >= 4).then_some(VictoryTarget::Score);
            assert_eq!(choice(&g), expected, "{players} players with {enabled}");
            g.victory_conditions.score = false;
            assert_eq!(choice(&g), None);
        }
    }
    let mut g = opening(6);
    g.victory_conditions = VictoryConditions::parse("culture,score").unwrap();
    let mut assigned = adaptive();
    assigned.retarget(VictoryTarget::Culture);
    assigned.choose_early_victory(&g, 0);
    assert_eq!(assigned.victory_target, Some(VictoryTarget::Culture));
    g.max_turns = 199;
    assert_eq!(choice(&g), None);
    g.max_turns = 250;
    g.players[0].team = Some(2);
    g.players[1].team = Some(2);
    assert_eq!(choice(&g), None);
}

#[test]
fn small_tables_choose_religion_even_with_diplomacy_enabled() {
    for players in [2, 3] {
        let mut g = opening(players);
        assert_eq!(choice(&g), Some(VictoryTarget::Religion));
        g.victory_conditions.diplomatic = false;
        assert_eq!(choice(&g), Some(VictoryTarget::Religion));
        g.victory_conditions = VictoryConditions::parse("domination,score,religious").unwrap();
        assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    }
}

#[test]
fn a_duel_leaves_the_forced_and_unarmed_players_alone() {
    let mut g = opening(2);
    g.victory_conditions = VictoryConditions::parse("science,religious").unwrap();
    let mut assigned = adaptive();
    assigned.retarget(VictoryTarget::Science);
    assigned.choose_early_victory(&g, 0);
    assert_eq!(assigned.victory_target(), Some(VictoryTarget::Science));
    let mut off = AdvancedAi::new();
    off.choose_early_victory(&g, 0);
    assert_eq!(off.victory_target(), None);
}

#[test]
fn a_duel_needs_a_legal_race_and_a_way_out_before_committing() {
    let mut g = opening(2);
    g.victory_conditions.religious = false;
    assert_eq!(choice(&g), None);
    g.victory_conditions = VictoryConditions::parse("religious,score").unwrap();
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    g.victory_conditions.score = false;
    assert_eq!(choice(&g), None);
    g.victory_conditions.science = true;
    let mut stranded = adaptive();
    stranded.disable_religion_lane_hands_over();
    stranded.choose_early_victory(&g, 0);
    assert_eq!(stranded.victory_target(), None);
    g.players[0].civ = "Kongo".into();
    assert_eq!(choice(&g), None);
    g.players[0].prophet_pending = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn three_player_opening_respects_prophet_exhaustion_and_hands_over_a_lost_race() {
    let mut g = opening(3);
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    assert_eq!(choice(&g), None);
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}

#[test]
fn a_duel_keeps_a_prophet_that_arrives_after_the_exhaustion_report() {
    let mut g = opening(2);
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    ai.hand_over_a_lost_religion_lane(&g, 0);
    g.turn += 1;
    g.players[0].prophet_pending = true;
    ai.hand_over_a_lost_religion_lane(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
}

#[test]
fn teams_and_advanced_starts_keep_their_own_openings() {
    let mut g = opening(4);
    g.players[0].team = Some(5);
    g.players[2].team = Some(5);
    assert_eq!(choice(&g), None);
    g.players[2].team = None;
    assert_eq!(choice(&g), Some(VictoryTarget::Diplomacy));
    g.world_era = 2;
    assert_eq!(choice(&g), None);
}
