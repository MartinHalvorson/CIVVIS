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

/// The same table with people in every seat but the first.
fn alone(players: usize) -> Game {
    let mut g = opening(players);
    g.human_seats = (1..players).collect();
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
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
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
    let mut g = alone(4);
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
fn culture_opens_beside_science_at_any_size_and_level() {
    for players in [2, 3, 4, 6, 8] {
        let mut g = opening(players);
        lobby(&mut g, "science,culture,domination,score");
        // Eight on level terms build first (`big_table_opening.rs`).
        let culture = (players < 8).then_some(VictoryTarget::Culture);
        assert_eq!(choice(&g), culture);
        for rung in ["king", "emperor", "immortal", "deity"] {
            g.difficulty = rung.to_string();
            assert_eq!(
                choice(&g),
                Some(VictoryTarget::Culture),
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
        for open in ["science", "science,domination", "science,score"] {
            lobby(&mut g, open);
            for rung in ["prince", "immortal"] {
                g.difficulty = rung.to_string();
                let read = choice(&g);
                assert_eq!(read, Some(VictoryTarget::Science), "{open}, {rung}");
            }
        }
        // Beside the host's players and from a late start it waits, as before.
        let mut live = g.clone();
        Arc::make_mut(&mut live.host_observed).insert((4, 8));
        let before = (players >= 4).then_some(VictoryTarget::Science);
        assert_eq!(choice(&live), before);
        let mut late = g.clone();
        late.world_era = INDUSTRIAL;
        assert_eq!(choice(&late), None);
        g.difficulty = "prince".to_string();
        g.max_turns = 120;
        assert_eq!(choice(&g), None);
        g.max_turns = 250;
        g.turn = 26;
        assert_eq!(choice(&g), None);
    }
}

/// What each seat of the table opens on, in seat order.
fn openings(g: &Game, players: usize) -> Vec<Option<VictoryTarget>> {
    (0..players).map(|pid| choice_of(g, pid)).collect()
}

#[test]
fn computer_seats_split_the_scarce_races_and_the_rest_play_for_culture() {
    use VictoryTarget::{Culture, Diplomacy, Religion};
    for players in [3, 4, 5, 6, 8] {
        for rung in ["prince", "king", "emperor", "deity"] {
            for era in 0..=7 {
                let mut g = opening(players);
                for player in g.players.iter_mut().take(players) {
                    player.civ = "Rome".into();
                }
                g.difficulty = rung.to_string();
                g.world_era = era;
                let plan = openings(&g, players);
                let count = |lane| plan.iter().filter(|&&seat| seat == Some(lane)).count();
                let early = era < MEDIEVAL
                    && match players {
                        3 => ["emperor", "deity"].contains(&rung),
                        4 => rung == "deity",
                        _ => false,
                    };
                let congress = usize::from(!early) + usize::from(era >= MEDIEVAL);
                let table = format!("{players} at {rung}, era {era}");
                assert_eq!(count(Diplomacy), congress, "{table}");
                assert_eq!(count(Religion), 1, "{table}");
                assert_eq!(count(Culture), players - congress - 1, "{table}");
                // A person at the first seat takes no race from the others.
                g.human_seats = [0].into();
                assert_eq!(openings(&g, players)[1..], plan[1..]);
            }
        }
    }
}

#[test]
fn a_bench_seat_that_plays_as_a_live_one_opens_as_the_live_seat_does() {
    for rung in ["prince", "deity"] {
        let mut g = opening(6);
        for player in g.players.iter_mut().take(6) {
            player.civ = "Rome".into();
        }
        g.difficulty = rung.to_string();
        assert_eq!(openings(&g, 6)[5], Some(VictoryTarget::Diplomacy));
        let mut live = g.clone();
        Arc::make_mut(&mut live.host_observed).insert((4, 8));
        let filmed = choice(&live);
        for pid in 0..6 {
            let mut ai = adaptive();
            ai.set_keeps_its_assignment();
            ai.choose_early_victory(&g, pid);
            assert_eq!(ai.victory_target(), filmed, "seat {pid} at {rung}");
        }
    }
}

#[test]
fn a_small_table_far_above_level_terms_leaves_the_congress_alone() {
    use VictoryTarget::{Culture, Diplomacy, Religion, Science};
    let mut g = opening(4);
    for player in g.players.iter_mut().take(4) {
        player.civ = "Rome".into();
    }
    g.difficulty = "immortal".to_string();
    let [c, d, r, s] = [Culture, Diplomacy, Religion, Science].map(Some);
    assert_eq!(openings(&g, 4), [c, c, c, r]);
    lobby(&mut g, "science,culture,diplomatic,domination,score");
    assert_eq!(openings(&g, 4), [c; 4]);
    // With Culture closed the Congress is a race again.
    lobby(&mut g, "science,religious,diplomatic,domination,score");
    assert_eq!(openings(&g, 4), [s, s, d, r]);
}

#[test]
fn a_table_from_a_late_start_without_diplomacy_opens_on_nothing() {
    let mut g = opening(6);
    g.victory_conditions.diplomatic = false;
    for era in 0..=7 {
        g.world_era = era;
        let expected = (era <= MEDIEVAL).then_some(VictoryTarget::Culture);
        assert_eq!(choice(&g), expected, "era {era}");
    }
}

#[test]
fn a_closed_race_leaves_no_gap_and_kongo_founds_nothing() {
    use VictoryTarget::{Culture, Diplomacy, Religion};
    let mut g = opening(6);
    lobby(&mut g, "science,culture,religious,domination,score");
    let mut plan = vec![Some(Culture); 5];
    plan.push(Some(Religion));
    assert_eq!(openings(&g, 6), plan);
    lobby(&mut g, "science,culture,diplomatic,domination,score");
    plan[5] = Some(Diplomacy);
    assert_eq!(openings(&g, 6), plan);
    lobby(
        &mut g,
        "science,culture,diplomatic,religious,domination,score",
    );
    g.players[4].civ = "Kongo".into();
    assert_eq!(openings(&g, 6), plan);
}

#[test]
fn a_lone_computer_seat_takes_the_race_its_table_is_won_by() {
    use VictoryTarget::{Diplomacy, Religion};
    for (players, race) in [
        (2, Diplomacy),
        (3, Religion),
        (4, Religion),
        (5, Diplomacy),
        (6, Diplomacy),
    ] {
        for rung in ["prince", "deity"] {
            let mut g = alone(players);
            g.difficulty = rung.to_string();
            assert_eq!(choice(&g), Some(race), "{players} at {rung}");
            lobby(&mut g, "domination,score,religious");
            assert_eq!(choice(&g), Some(Religion));
        }
    }
}

#[test]
fn three_players_race_for_a_prophet_with_conquest_or_the_tally_beside_it() {
    let mut g = opening(3);
    lobby(&mut g, "religious,domination");
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
    lobby(&mut g, "religious,score");
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn a_lobby_that_only_religion_wins_is_played_for_religion() {
    for players in [2, 3, 4, 6, 8] {
        for rung in ["prince", "immortal"] {
            let mut g = opening(players);
            for player in g.players.iter_mut().take(players) {
                player.civ = "Rome".into();
            }
            g.difficulty = rung.to_string();
            lobby(&mut g, "religious");
            let plan = vec![Some(VictoryTarget::Religion); players];
            assert_eq!(openings(&g, players), plan, "{players} at {rung}");
            g.players[0].civ = "Kongo".into();
            assert_eq!(choice(&g), None);
        }
    }
}

#[test]
fn a_lost_prophet_race_is_left_on_its_second_reading_and_stays_lost() {
    let mut g = alone(4);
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
    let mut g = alone(4);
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
fn a_contested_live_duel_is_left_for_culture_at_any_difficulty() {
    for rung in ["prince", "deity"] {
        let mut g = opening(2);
        g.difficulty = rung.to_string();
        Arc::make_mut(&mut g.host_observed).insert((4, 8));
        let mut ai = adaptive();
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
        founds(&mut g, 0, "ours");
        founds(&mut g, 1, "theirs");
        g.turn = 60;
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture), "{rung}");
    }
}

#[test]
fn an_assigned_crusade_is_left_when_lost_or_contested_among_few() {
    let table = |players: usize, difficulty: &str| {
        let mut g = opening(players);
        g.difficulty = difficulty.to_string();
        founds(&mut g, 0, "ours");
        founds(&mut g, 1, "theirs");
        g.turn = 60;
        g
    };
    let after = |g: &Game| {
        let mut ai = adaptive();
        ai.retarget(VictoryTarget::Religion);
        ai.choose_early_victory(g, 0);
        ai.victory_target().unwrap()
    };
    // Among four or more a seat with a religion plays a contested race out. One
    // that can no longer found any leaves, once that has read so on two turns.
    let no_prophet_left = |players: usize, rung: &str| {
        let mut g = table(players, rung);
        g.players[0].religion = None;
        g.players[0].live_great_person_exhausted =
            Some(["prophet".to_string()].into_iter().collect());
        g
    };
    let two_turns_on = |g: &Game, mut ai: AdvancedAi| {
        let mut g = g.clone();
        ai.retarget(VictoryTarget::Religion);
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
        g.turn += 1;
        ai.choose_early_victory(&g, 0);
        ai.victory_target().unwrap()
    };
    for players in [3, 4, 5, 6, 8] {
        let mut contested = table(players, "prince");
        let lane = if players == 3 {
            VictoryTarget::Culture
        } else {
            VictoryTarget::Religion
        };
        assert_eq!(after(&contested), lane, "contested by {players}");
        contested.turn = 49;
        assert_eq!(after(&contested), VictoryTarget::Religion, "too early");
        let mut g = no_prophet_left(players, "prince");
        let left = two_turns_on(&g, adaptive());
        assert_eq!(left, VictoryTarget::Culture, "{players} players");
        let mut kept = adaptive();
        kept.set_keeps_its_assignment();
        assert_eq!(two_turns_on(&g, kept), VictoryTarget::Religion);
        for rung in ["king", "deity"] {
            let g = no_prophet_left(players, rung);
            let stays = two_turns_on(&g, adaptive());
            assert_eq!(stays, VictoryTarget::Religion, "{players} at {rung}");
        }
        // Never a second seat in the race for Diplomatic points.
        g.victory_conditions.culture = false;
        let stays = two_turns_on(&g, adaptive());
        assert_eq!(stays, VictoryTarget::Religion, "Culture is closed");
        g.victory_conditions.culture = true;
        g.host_observed = Arc::new([(0, 0)].into());
        let stays = two_turns_on(&g, adaptive());
        assert_eq!(stays, VictoryTarget::Religion, "a live board");
    }
    // A duel is left for Diplomacy, on level terms and with that open.
    let mut g = table(2, "prince");
    assert_eq!(after(&g), VictoryTarget::Diplomacy);
    g.turn = 49;
    assert_eq!(after(&g), VictoryTarget::Religion, "too early");
    g.turn = 60;
    g.victory_conditions.diplomatic = false;
    assert_eq!(after(&g), VictoryTarget::Religion, "Diplomacy is closed");
    for rung in ["king", "deity"] {
        let g = table(2, rung);
        assert_eq!(after(&g), VictoryTarget::Religion, "a duel at {rung}");
    }
    let mut g = table(2, "prince");
    g.host_observed = Arc::new([(0, 0)].into());
    assert_eq!(after(&g), VictoryTarget::Religion, "a live duel");
}

#[test]
fn kongo_requires_evidence_it_can_found() {
    let mut g = alone(3);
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
        assert_eq!(choice(&g), Some(VictoryTarget::Culture));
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
fn a_lobby_that_only_conquest_wins_is_played_for_conquest() {
    for players in [2, 3, 4, 6, 8] {
        for rung in ["prince", "immortal"] {
            let mut g = opening(players);
            g.difficulty = rung.to_string();
            lobby(&mut g, "domination");
            let plan = vec![Some(VictoryTarget::Domination); players];
            assert_eq!(openings(&g, players), plan, "{players} at {rung}");
            lobby(&mut g, "domination,score");
            assert_eq!(choice(&g), Some(VictoryTarget::Score));
        }
    }
}

#[test]
fn points_opening_needs_score_a_full_clock_and_no_other_peaceful_lane() {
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
    let mut g = opening(2);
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
    let mut g = alone(3);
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
fn a_team_of_one_opens_like_a_seat_without_one() {
    let mut g = alone(4);
    g.players[0].team = Some(5);
    assert_eq!(choice(&g), Some(VictoryTarget::Religion));
}

#[test]
fn a_duel_opens_on_diplomacy_and_a_live_one_only_once_its_congress_is_near() {
    use VictoryTarget::{Diplomacy, Religion};
    for rung in ["prince", "deity"] {
        let mut g = opening(2);
        g.difficulty = rung.to_string();
        let mut live = g.clone();
        Arc::make_mut(&mut live.host_observed).insert((4, 8));
        for era in 0..=7 {
            for board in [&mut g, &mut live] {
                board.world_era = era;
                board.victory_conditions.diplomatic = true;
            }
            assert_eq!(choice(&g), Some(Diplomacy), "era {era}, {rung}");
            let race = if era >= INDUSTRIAL {
                Diplomacy
            } else {
                Religion
            };
            assert_eq!(choice(&live), Some(race), "era {era}, {rung}, live");
            g.victory_conditions.diplomatic = false;
            assert_eq!(choice(&g), Some(Religion), "era {era}, {rung}");
        }
    }
}

#[test]
fn a_duel_without_religion_opens_on_culture_and_a_live_one_on_level_terms_only() {
    use VictoryTarget::{Culture, Diplomacy};
    let mut g = opening(2);
    let mut live = g.clone();
    Arc::make_mut(&mut live.host_observed).insert((4, 8));
    for (rung, open_to_us, beside_us) in [
        ("prince", Culture, Culture),
        ("king", Culture, Diplomacy),
        ("deity", Culture, Diplomacy),
    ] {
        for board in [&mut g, &mut live] {
            board.difficulty = rung.to_string();
            lobby(board, "science,culture,diplomatic,domination,score");
        }
        assert_eq!(choice(&g), Some(open_to_us), "{rung}");
        assert_eq!(choice(&live), Some(beside_us), "{rung}, live");
        lobby(&mut g, "science,culture,domination,score");
        assert_eq!(choice(&g), Some(Culture), "{rung}, no Diplomacy");
        lobby(&mut g, "science,diplomatic,domination,score");
        assert_eq!(choice(&g), Some(Diplomacy), "{rung}, no Culture");
    }
}

/// `sides` equal teams, seats dealt round the table.
fn teams(players: usize, sides: usize) -> Game {
    let mut g = opening(players);
    for pid in 0..players {
        g.players[pid].team = Some(pid % sides);
        if g.players[pid].civ == "Kongo" {
            g.players[pid].civ = "Rome".to_string();
        }
    }
    g
}

fn choice_of(g: &Game, pid: usize) -> Option<VictoryTarget> {
    let mut ai = adaptive();
    ai.choose_early_victory(g, pid);
    ai.victory_target()
}

#[test]
fn one_member_of_a_team_founds_and_the_others_build_for_another_victory() {
    for (players, sides, rest) in [
        (6, 2, VictoryTarget::Science),
        (8, 2, VictoryTarget::Science),
        (4, 2, VictoryTarget::Culture),
        (6, 3, VictoryTarget::Culture),
    ] {
        let g = teams(players, sides);
        for pid in 0..players {
            let expected = if pid < sides {
                VictoryTarget::Religion
            } else {
                rest
            };
            assert_eq!(
                choice_of(&g, pid),
                Some(expected),
                "{players} in {sides}: {pid}"
            );
        }
        let mut closed = g.clone();
        lobby(&mut closed, "science,culture,domination,score");
        assert_eq!(choice_of(&closed, 0), Some(rest));
        assert_eq!(choice_of(&closed, sides), Some(rest));
    }
}

#[test]
fn a_team_in_a_later_start_plays_for_diplomacy_together() {
    for (players, sides, rest) in [
        (6, 2, VictoryTarget::Science),
        (4, 2, VictoryTarget::Culture),
    ] {
        let mut g = teams(players, sides);
        g.world_era = MEDIEVAL;
        assert_eq!(choice_of(&g, 0), Some(VictoryTarget::Religion));
        assert_eq!(choice_of(&g, sides), Some(rest));
        for era in MEDIEVAL + 1..=7 {
            g.world_era = era;
            g.victory_conditions.diplomatic = true;
            assert_eq!(choice_of(&g, 0), Some(VictoryTarget::Diplomacy));
            assert_eq!(choice_of(&g, sides), Some(VictoryTarget::Diplomacy));
            g.victory_conditions.diplomatic = false;
            assert_eq!(choice_of(&g, 0), Some(VictoryTarget::Religion));
            assert_eq!(choice_of(&g, sides), Some(rest));
        }
    }
}

#[test]
fn a_teams_founder_is_neither_a_person_nor_kongo() {
    let mut g = teams(6, 2);
    g.human_seats.insert(0);
    assert_eq!(choice_of(&g, 2), Some(VictoryTarget::Religion));
    assert_eq!(choice_of(&g, 4), Some(VictoryTarget::Science));
    g.players[2].civ = "Kongo".to_string();
    assert_eq!(choice_of(&g, 2), Some(VictoryTarget::Science));
    assert_eq!(choice_of(&g, 4), Some(VictoryTarget::Religion));
    // The member that already holds a Prophet is the founder.
    g.players[2].prophet_pending = true;
    assert_eq!(choice_of(&g, 2), Some(VictoryTarget::Religion));
    assert_eq!(choice_of(&g, 4), Some(VictoryTarget::Science));
}

#[test]
fn a_teams_founder_stays_in_a_contested_race_and_leaves_a_lost_one() {
    let mut g = teams(6, 2);
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    founds(&mut g, 1, "theirs");
    g.turn = 60;
    for _ in 0..2 {
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
        g.turn += 1;
    }
    for rival in 1..=g.max_religions().min(5) {
        g.players[rival].religion = Some(format!("faith_{rival}"));
    }
    g.players[0].live_great_person_exhausted = Some(["prophet".to_string()].into_iter().collect());
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    g.turn += 1;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
}

fn banks(g: &mut Game, pid: usize, lane: VictoryTarget) {
    g.victories_won
        .entry(pid)
        .or_default()
        .insert(lane.as_str().to_string());
}

#[test]
fn a_banked_victory_moves_the_seat_on_to_the_next_open_one() {
    use VictoryTarget::{Culture, Diplomacy, Science, Score};
    let mut g = opening(6);
    g.victory_conditions.score = true;
    g.required_victory_types = 4;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(Culture));
    // Long after the opening, and a rival's bank is not ours.
    g.turn = 160;
    banks(&mut g, 1, Culture);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(Culture));
    for (done, next) in [(Culture, Diplomacy), (Diplomacy, Science), (Science, Score)] {
        banks(&mut g, 0, done);
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(next));
    }
}

#[test]
fn an_assigned_seat_moves_on_only_when_the_game_takes_several_victories() {
    let mut g = opening(6);
    lobby(&mut g, "science,culture,domination");
    g.turn = 160;
    banks(&mut g, 0, VictoryTarget::Science);
    let mut ai = adaptive();
    ai.retarget(VictoryTarget::Science);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Science));
    g.required_victory_types = 2;
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    // Nothing else is open: stay.
    banks(&mut g, 0, VictoryTarget::Culture);
    ai.choose_early_victory(&g, 0);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
}

#[test]
fn a_teammates_bank_counts_as_ours() {
    let mut g = teams(4, 2);
    g.required_victory_types = 2;
    let mut ai = adaptive();
    ai.choose_early_victory(&g, 2);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Culture));
    banks(&mut g, 0, VictoryTarget::Culture);
    ai.choose_early_victory(&g, 2);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Diplomacy));
}

#[test]
fn a_live_seat_opens_on_the_race_for_one_seat_and_splits_nothing() {
    use VictoryTarget::{Culture, Diplomacy, Religion, Science};
    let all = "science,culture,religious,diplomatic,domination,score";
    let no_diplomacy = "science,culture,religious,domination,score";
    let neither = "science,culture,domination,score";
    for (players, rung, enabled, expected) in [
        (6, "deity", all, Religion),
        (
            6,
            "deity",
            "science,culture,diplomatic,domination,score",
            Diplomacy,
        ),
        (6, "deity", no_diplomacy, Religion),
        (6, "king", no_diplomacy, Religion),
        (4, "emperor", no_diplomacy, Religion),
        (6, "deity", neither, Science),
        (6, "emperor", neither, Science),
        (6, "deity", "culture,domination,score", Culture),
        (4, "king", neither, Science),
        (6, "deity", "science,domination,score", Science),
        (4, "deity", all, Religion),
        (3, "deity", all, Religion),
        (6, "prince", all, Culture),
        (6, "prince", no_diplomacy, Religion),
        (6, "prince", neither, Science),
        (4, "prince", all, Religion),
    ] {
        let mut g = opening(players);
        lobby(&mut g, enabled);
        g.difficulty = rung.to_string();
        g.host_observed = Arc::new([(0, 0)].into());
        assert_eq!(choice(&g), Some(expected), "{players} at {rung}, {enabled}");
        // A closed assignment is released into the same order.
        if enabled == neither {
            let mut ai = adaptive();
            ai.retarget(Diplomacy);
            ai.release_disabled_target(&g);
            ai.choose_early_victory(&g, 0);
            assert_eq!(ai.victory_target(), Some(expected), "released at {rung}");
        }
    }
}

#[test]
fn a_live_seat_keeps_a_contested_religion_and_leaves_a_lost_one_for_science() {
    for rung in ["prince", "deity"] {
        let mut g = opening(6);
        lobby(&mut g, "science,culture,religious,domination,score");
        g.difficulty = rung.to_string();
        g.host_observed = Arc::new([(0, 0)].into());

        // Kongo founds nothing and races to space.
        let mut kongo = g.clone();
        kongo.players[0].civ = "Kongo".into();
        assert_eq!(choice(&kongo), Some(VictoryTarget::Science), "{rung}");

        let mut ai = adaptive();
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion), "{rung}");
        // So does a seat for which no Prophet is left.
        let mut lost = g.clone();
        lost.players[0].live_great_person_exhausted =
            Some(["prophet".to_string()].into_iter().collect());
        let mut late = adaptive();
        late.choose_early_victory(&g, 0);
        for turn in [30, 31] {
            lost.turn = turn;
            late.choose_early_victory(&lost, 0);
        }
        assert_eq!(
            late.victory_target(),
            Some(VictoryTarget::Science),
            "{rung}"
        );

        // A rival holds to its own faith and nobody follows ours.
        founds(&mut g, 0, "ours");
        founds(&mut g, 2, "theirs");
        follows(&mut g, 2, "theirs");
        g.turn = 60;
        ai.choose_early_victory(&g, 0);
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion), "{rung}");
    }

    // A table of three with both closed opens on nothing, as before.
    let mut g = opening(3);
    lobby(&mut g, "science,culture,domination,score");
    g.difficulty = "deity".to_string();
    g.host_observed = Arc::new([(0, 0)].into());
    assert_eq!(choice(&g), None);
}

#[test]
fn large_no_diplo_bonus_table_opens_on_science_instead_of_religion() {
    let mut g = opening(10);
    lobby(&mut g, "science,culture,religious,domination,score");
    g.difficulty = "immortal".to_string();
    g.host_observed = Arc::new([(0, 0)].into());

    assert_eq!(choice(&g), Some(VictoryTarget::Science));

    // If Science is also closed, fall back to Culture before a 10-civ crusade.
    let mut no_sci = g.clone();
    lobby(&mut no_sci, "culture,religious,domination,score");
    assert_eq!(choice(&no_sci), Some(VictoryTarget::Culture));

    // Frozen rival chairs keep the pre-existing opening.
    let mut frozen = adaptive();
    frozen.set_rival_rules_frozen();
    frozen.choose_early_victory(&g, 0);
    assert_eq!(frozen.victory_target(), Some(VictoryTarget::Religion));
}

#[test]
fn a_seat_with_a_bonus_of_its_own_races_to_space_with_diplomacy_closed() {
    let seated = |majors: usize, victories: &str, bonus: Option<usize>| {
        let mut g = opening(majors);
        lobby(&mut g, victories);
        g.difficulty = "deity".to_string();
        g.host_observed = Arc::new([(0, 0)].into());
        g.seat_cheat_levels = bonus.map(|level| (0, level)).into_iter().collect();
        g
    };
    let table = |victories: &str, bonus| seated(6, victories, bonus);
    let no_diplomacy = "science,culture,religious,domination,score";
    for (bonus, race) in [
        (None, VictoryTarget::Religion),
        (Some(0), VictoryTarget::Religion),
        (Some(1), VictoryTarget::Religion),
        (Some(2), VictoryTarget::Science),
        (Some(4), VictoryTarget::Science),
    ] {
        assert_eq!(choice(&table(no_diplomacy, bonus)), Some(race), "{bonus:?}");
    }
    // Three rivals are converted before the ship lands. Where nobody can be,
    // Science is the race there too.
    let four = |victories: &str| choice(&seated(4, victories, Some(2)));
    assert_eq!(four(no_diplomacy), Some(VictoryTarget::Religion));
    let no_faith = "science,culture,domination,score";
    assert_eq!(four(no_faith), Some(VictoryTarget::Science));
    // With Diplomacy open every race is won about as often, and without Science
    // there is no launch.
    let every = "science,culture,religious,diplomatic,domination,score";
    assert_eq!(
        choice(&table(every, Some(2))),
        Some(VictoryTarget::Religion)
    );
    let no_launch = "culture,religious,domination,score";
    assert_eq!(
        choice(&table(no_launch, Some(2))),
        Some(VictoryTarget::Religion)
    );
    // A rival's bonus is not ours.
    let mut theirs = table(no_diplomacy, None);
    theirs.seat_cheat_levels.insert(1, 4);
    assert_eq!(choice(&theirs), Some(VictoryTarget::Religion));
}
