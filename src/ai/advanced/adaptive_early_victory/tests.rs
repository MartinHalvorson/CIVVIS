//! Opening assignment, compatibility with the other planners and lost races.

use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use std::sync::Arc;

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
    ai
}

fn choice(g: &Game) -> Option<VictoryTarget> {
    let mut ai = adaptive();
    ai.choose_early_victory(g, 0);
    ai.victory_target()
}

fn lobby(g: &mut Game, enabled: &str) {
    g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
}

/// `pid` founds `faith` and most of its cities follow it.
fn founds(g: &mut Game, pid: usize, faith: &str) {
    g.players[pid].religion = Some(faith.to_string());
    follows(g, pid, faith);
}

fn follows(g: &mut Game, pid: usize, faith: &str) {
    Arc::make_mut(&mut g.observed_majority_religion).insert(pid, faith.into());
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
fn enabled_assignments_and_counter_campaigns_take_precedence() {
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
}

#[test]
fn disabled_assignment_yields_to_a_live_race_and_no_disabled_race_is_chosen() {
    let mut g = opening(4);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.retarget(VictoryTarget::Diplomacy);
    ai.plan_observed_turn(&mut g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.victory_conditions.religious = false;
    g.victory_conditions.score = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Culture));
    g.victory_conditions.culture = false;
    assert_eq!(choice(&g), Some(VictoryTarget::Science));
    g.victory_conditions.science = false;
    assert_eq!(choice(&g), Some(VictoryTarget::Score));
}

#[test]
fn culture_beside_science_needs_level_terms() {
    for players in [2, 3, 4, 6, 8] {
        let mut g = opening(players);
        lobby(&mut g, "science,culture,domination,score");
        assert_eq!(choice(&g), Some(VictoryTarget::Culture));
        for rung in ["king", "emperor", "immortal", "deity"] {
            g.difficulty = rung.to_string();
            assert_eq!(
                choice(&g),
                (players >= 4).then_some(VictoryTarget::Science),
                "{rung}, {players} players"
            );
        }
        lobby(&mut g, "culture,domination,score");
        assert_eq!(choice(&g), Some(VictoryTarget::Culture));
    }
}

#[test]
fn a_released_assignment_opens_like_a_free_seat_and_a_live_one_stays() {
    let mut g = opening(6);
    lobby(&mut g, "science,culture,domination,score");
    for assigned in [VictoryTarget::Diplomacy, VictoryTarget::Religion] {
        let mut ai = adaptive();
        ai.retarget(assigned);
        ai.plan_observed_turn(&mut g.clone(), 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    }
    for assigned in [
        VictoryTarget::Science,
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
fn religion_opens_where_diplomacy_is_closed() {
    for players in [2, 3, 4, 5, 6, 8] {
        for (rung, level) in [("prince", true), ("king", false), ("deity", false)] {
            let mut g = opening(players);
            g.difficulty = rung.to_string();
            assert_eq!(
                choice(&g),
                Some(VictoryTarget::Diplomacy),
                "{players} at {rung}"
            );
            g.victory_conditions.diplomatic = false;
            let culture_first = level && players > 4;
            assert_eq!(
                choice(&g),
                Some(if culture_first {
                    VictoryTarget::Culture
                } else {
                    VictoryTarget::Religion
                }),
                "{players} at {rung}"
            );
            g.players[0].prophet_pending = true;
            assert_eq!(
                choice(&g) == Some(VictoryTarget::Culture),
                culture_first,
                "a Prophet in hand does not change the lobby"
            );
            g.players[0].prophet_pending = false;
            lobby(&mut g, "domination,score,religious");
            assert_eq!(choice(&g), Some(VictoryTarget::Religion));
        }
    }
}

#[test]
fn the_prophet_race_requires_a_usable_exit() {
    let mut g = opening(3);
    lobby(&mut g, "religious,domination");
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    lobby(&mut g, "religious,score");
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    lobby(&mut g, "religious");
    assert_eq!(choice(&g), None);
    g.players[0].prophet_pending = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn a_lost_prophet_race_is_left_on_its_second_reading_and_stays_lost() {
    let mut g = opening(4);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    for rival in 1..=g.max_religions() {
        g.players[rival].religion = Some(format!("faith_{rival}"));
    }
    assert_eq!(choice(&g), Some(VictoryTarget::Culture));
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
}

#[test]
fn a_contested_race_is_left_inside_its_window() {
    let mut g = opening(4);
    g.victory_conditions.diplomatic = false;
    let mut start = adaptive();
    start.choose_early_victory(&g, 0);
    assert_eq!(start.victory_target(), Some(VictoryTarget::Religion));
    founds(&mut g, 0, "ours");
    let after = |g: &Game| {
        let mut ai = start.clone();
        ai.choose_early_victory(g, 0);
        ai.victory_target().unwrap()
    };
    g.turn = 50;
    assert_eq!(
        after(&g),
        VictoryTarget::Religion,
        "nobody else has a faith"
    );
    founds(&mut g, 2, "theirs");
    for (turn, expected) in [
        (49, VictoryTarget::Religion),
        (50, VictoryTarget::Culture),
        (100, VictoryTarget::Culture),
        (101, VictoryTarget::Religion),
    ] {
        g.turn = turn;
        assert_eq!(after(&g), expected, "turn {turn}");
    }
    g.turn = 60;
    g.difficulty = "deity".to_string();
    assert_eq!(after(&g), VictoryTarget::Science);
    // A founder that lost its own cities to ours is a convert, not a holdout,
    // and one convert is worth staying for beside a holdout.
    follows(&mut g, 2, "ours");
    assert_eq!(after(&g), VictoryTarget::Religion);
    follows(&mut g, 2, "theirs");
    follows(&mut g, 3, "ours");
    assert_eq!(after(&g), VictoryTarget::Religion);
}

#[test]
fn an_assigned_crusade_is_never_left() {
    let mut g = opening(4);
    founds(&mut g, 0, "ours");
    founds(&mut g, 2, "theirs");
    g.turn = 60;
    let mut ai = adaptive();
    ai.retarget(VictoryTarget::Religion);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
}

#[test]
fn kongo_requires_evidence_it_can_found() {
    let mut g = opening(3);
    g.victory_conditions.diplomatic = false;
    g.players[0].civ = "Kongo".to_string();
    assert_eq!(choice(&g), Some(VictoryTarget::Culture));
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
        let mut g = opening(6);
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
fn points_opening_needs_score_a_full_clock_and_no_other_peaceful_lane() {
    let mut g = opening(2);
    for enabled in ["domination", "domination,score,science"] {
        g.victory_conditions = VictoryConditions::parse(enabled).unwrap();
        assert_eq!(choice(&g), None, "{enabled}");
    }
    for players in [3, 4, 6] {
        let mut g = opening(players);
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
    lobby(&mut g, "science,religious");
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    g.players[0].civ = "Kongo".into();
    assert_eq!(choice(&g), None);
    g.players[0].prophet_pending = true;
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn three_player_opening_respects_prophet_exhaustion() {
    let mut g = opening(3);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    assert_eq!(choice(&g), Some(VictoryTarget::Culture));
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
}

#[test]
fn a_duel_keeps_a_prophet_that_arrives_after_the_exhaustion_report() {
    let mut g = opening(2);
    g.victory_conditions.diplomatic = false;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    ai.choose_early_victory(&g, 0);
    g.turn += 1;
    g.players[0].prophet_pending = true;
    ai.choose_early_victory(&g, 0);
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

/// Live `civvis-t12-20261222T165539Z-cont1`: dealt Religion with Religion and
/// Diplomacy off, a seat opens on Science. The decider that resumed the game
/// at turn 156 must open on it again, not play on with no victory.
#[test]
fn a_decider_restarted_after_the_opening_makes_the_same_choice() {
    let mut g = opening(6);
    lobby(&mut g, "domination,science,culture,score");
    g.difficulty = "emperor".into();
    let first = choice(&g);
    assert_eq!(first, Some(VictoryTarget::Science));

    g.turn = 156;
    g.world_era = 4;
    assert_eq!(choice(&g), None, "a seat that was there from turn one");
    let mut resumed = AdvancedAi::targeting(VictoryTarget::Religion);
    resumed.enable_adaptive_early_victory();
    resumed.skip_opening_book();
    resumed.release_disabled_target(&g);
    resumed.choose_early_victory(&g, 0);
    assert_eq!(resumed.victory_target(), first);
}

#[test]
fn a_restarted_decider_keeps_an_open_assignment() {
    let mut g = opening(6);
    g.turn = 156;
    let mut resumed = AdvancedAi::targeting(VictoryTarget::Culture);
    resumed.enable_adaptive_early_victory();
    resumed.skip_opening_book();
    resumed.release_disabled_target(&g);
    resumed.choose_early_victory(&g, 0);
    assert_eq!(resumed.victory_target(), Some(VictoryTarget::Culture));
}
