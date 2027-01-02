use super::*;
use crate::game::VictoryConditions;
use crate::setup::GameSpeed;
use std::sync::Arc;

/// `players` civilizations at the start of an Online game with every victory
/// open and a person in seat 1.
fn table(players: usize) -> Game {
    let mut g = Game::new_full(players, 60, 40, 611_124, 250, 0, false);
    g.game_speed = GameSpeed::Online;
    for player in g.players.iter_mut().take(players) {
        player.civ = "Rome".to_string();
    }
    g.victory_conditions =
        VictoryConditions::parse("science,culture,religious,diplomatic,domination,score").unwrap();
    g.human_seats = [1].into();
    g
}

fn opened_raw(g: &Game, pid: usize) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(g, pid);
    ai
}

fn opened(g: &Game, pid: usize) -> AdvancedAi {
    let mut ai = opened_raw(g, pid);
    let majors = g.players.iter().filter(|p| p.is_major()).count();
    let people = g
        .players
        .iter()
        .filter(|p| p.is_major() && g.is_human_seat(p.id))
        .count();
    let teams = g.players.iter().any(|p| p.is_major() && p.team.is_some());
    let mirrored = super::super::battle_planner::mirrored_board(g, pid);
    if g.victory_conditions.religious
        && !g.is_human_seat(pid)
        && !teams
        && !mirrored
        && (1..=(majors.saturating_sub(1)) / 2).contains(&people)
        && g.players
            .iter()
            .filter(|p| p.is_major() && p.alive && !g.is_human_seat(p.id))
            .any(|p| AdvancedAi::split_opening(g, p.id, majors) == Some(VictoryTarget::Religion))
    {
        ai.table_has_one_faith = true;
    }
    ai
}

#[test]
fn choose_early_victory_leaves_table_collusion_off_by_default() {
    for players in [3, 4, 5, 6, 8] {
        let mut g = table(players);
        g.players[1].religion = Some("Orthodoxy".into());
        g.players[players - 1].religion = Some("Islam".into());
        g.record_contact(0, 1);
        g.record_contact(0, players - 1);
        for pid in 0..players {
            let ai = opened_raw(&g, pid);
            assert!(!ai.table_has_one_faith, "seat {pid} of {players}");
            assert!(!ai.leaves_the_prophets(&g, pid), "seat {pid} of {players}");
            assert!(!ai.is_the_persons_faith(&g, 1), "seat {pid} of {players}");
            assert!(
                !ai.is_our_tables_faith(&g, players - 1),
                "seat {pid} of {players}"
            );
        }
    }
}

/// The computer seats that leave the Prophets, and the one that plays for them.
fn split(g: &Game) -> (Vec<usize>, Vec<usize>) {
    let majors = g.players.iter().filter(|p| p.is_major()).count();
    let seats = (0..majors).filter(|&pid| !g.is_human_seat(pid));
    seats.partition(|&pid| opened(g, pid).leaves_the_prophets(g, pid))
}

#[test]
fn one_computer_seat_plays_for_religion_beside_a_person() {
    assert_eq!(split(&table(6)), (vec![0, 2, 3, 5], vec![4]));
    // Up to four the last seat has it.
    assert_eq!(split(&table(4)), (vec![0, 2], vec![3]));
    for players in [3, 4, 5, 6, 8] {
        let g = table(players);
        let (_, stays) = split(&g);
        let ai = opened(&g, stays[0]);
        assert_eq!(stays.len(), 1, "{players} players");
        assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
    }
}

#[test]
fn several_people_get_the_same_table() {
    let mut g = table(6);
    g.human_seats = [1, 4].into();
    let (leave, stays) = split(&g);
    assert_eq!((leave.len(), stays.len()), (3, 1));
    let ai = opened(&g, stays[0]);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
}

#[test]
fn elsewhere_every_seat_may_found_one() {
    let every_seat = |g: &Game, why: &str| assert!(split(g).0.is_empty(), "{why}");
    let mut g = table(6);
    g.human_seats.clear();
    every_seat(&g, "nobody at the table");
    g.human_seats = [0, 1, 2].into();
    every_seat(&g, "as many people as computers");
    let mut g = table(6);
    g.victory_conditions.religious = false;
    every_seat(&g, "Religion is closed");
    let mut g = table(6);
    g.players[4].civ = "Kongo".to_string();
    every_seat(&g, "the seat dealt Religion cannot found one");
    let mut g = table(6);
    for (pid, player) in g.players.iter_mut().take(6).enumerate() {
        player.team = Some(pid % 2);
    }
    every_seat(&g, "in teams");
    let mut g = table(6);
    g.host_observed = Arc::new([(0, 0)].into());
    assert!(!opened(&g, 0).leaves_the_prophets(&g, 0), "the live seat");
    // Nor does the person's own seat, played for them.
    let g = table(6);
    assert!(!opened(&g, 1).leaves_the_prophets(&g, 1));
    // Nor does a seat with a plan of its own from the start.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(&table(6), 0);
    assert!(!ai.leaves_the_prophets(&table(6), 0));
}

#[test]
fn a_seat_that_leaves_them_reads_the_race_as_closed_and_founds_nothing() {
    let mut g = table(6);
    let ai = opened(&g, 0);
    assert!(ai.religion_race_closed_for(&g, 0));
    assert!(!ai.prophet_race_open_for(&g, 0));
    let founder = opened(&g, 4);
    assert!(!founder.religion_race_closed_for(&g, 4));
    // A religion it holds all the same is its own.
    g.players[0].religion = Some("ours".to_string());
    assert!(!ai.leaves_the_prophets(&g, 0));
}

#[test]
fn the_seat_on_religion_plays_a_contested_race_out() {
    let mut g = table(6);
    let mut ai = opened(&g, 4);
    g.turn = 60;
    for (pid, faith) in [(1, "theirs"), (4, "ours")] {
        g.players[pid].religion = Some(faith.to_string());
        Arc::make_mut(&mut g.observed_majority_religion).insert(pid, faith.into());
    }
    let mut alone = ai.clone();
    alone.table_has_one_faith = false;
    alone.choose_early_victory(&g, 4);
    assert_eq!(alone.victory_target(), Some(VictoryTarget::Culture));
    ai.choose_early_victory(&g, 4);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
}

#[test]
fn the_persons_faith_is_answered_at_once() {
    let mut g = table(6);
    for pid in 0..6 {
        g.found_city_for(pid, (4 + pid as i32 * 8, 8), None);
    }
    g.players[1].religion = Some("Orthodoxy".into());
    g.players[2].religion = Some("Islam".into());
    let reads = |g: &Game, pid: usize| {
        let mut ai = opened(g, pid);
        let mut later = g.clone();
        later.turn = 40;
        ai.reads_the_table(&later, pid);
        ai
    };
    assert!(!reads(&g, 0).fights_the_converter(), "nobody is met");
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    let ai = reads(&g, 0);
    assert!(ai.answers_the_faith_of(&g, 0, 1));
    assert!(ai.meets_the_converter_early(&g, 0, 1));
    assert!(ai.faith_war_v2_bars_pact(&g, 0, 1));
    assert!(!ai.answers_the_faith_of(&g, 0, 2), "a computer's");
    // The person founded none, or nobody plays for one faith.
    let mut none = g.clone();
    none.players[1].religion = None;
    assert!(!reads(&none, 0).fights_the_converter());
    g.victory_conditions = VictoryConditions::parse("science,culture,score").unwrap();
    assert!(!reads(&g, 0).fights_the_converter());
}

/// Seat 0 of `players`, once it has opened and met the person, seat 1, and the last
/// seat, which founded Islam.
fn beside_a_founder(players: usize) -> (Game, AdvancedAi) {
    let mut g = table(players);
    for pid in 0..players {
        g.found_city_for(pid, (4 + pid as i32 * 8, 8), None);
    }
    g.players[players - 1].religion = Some("Islam".into());
    g.record_contact(0, 1);
    g.record_contact(0, players - 1);
    let mut ai = opened(&g, 0);
    g.turn = 40;
    ai.reads_the_table(&g, 0);
    (g, ai)
}

#[test]
fn up_to_four_leave_the_crusade_of_a_free_seat_alone() {
    for players in [3, 4] {
        let (mut g, mut ai) = beside_a_founder(players);
        let founder = players - 1;
        assert!(ai.is_our_tables_faith(&g, founder), "{players} players");
        assert!(!ai.answers_the_faith_of(&g, 0, founder));
        assert!(!ai.faith_war_v2_bars_pact(&g, 0, founder));
        // The person's faith is answered as before.
        g.players[1].religion = Some("Orthodoxy".into());
        ai.reads_the_table(&g, 0);
        assert!(!ai.is_our_tables_faith(&g, 1));
        assert!(ai.answers_the_faith_of(&g, 0, 1));
        assert!(!ai.answers_the_faith_of(&g, 0, founder));
    }
}

#[test]
fn a_named_founder_and_one_among_computers_are_answered() {
    let (mut g, mut ai) = beside_a_founder(4);
    ai.line_up = vec![SeatPlan::Free; 4];
    ai.line_up[1] = SeatPlan::Unknown;
    assert!(ai.is_our_tables_faith(&g, 3), "announced as free");
    ai.line_up[3] = SeatPlan::PlaysFor(VictoryTarget::Religion);
    assert!(!ai.is_our_tables_faith(&g, 3), "a named player");
    assert!(ai.answers_the_faith_of(&g, 0, 3));
    ai.line_up.clear();
    g.human_seats.clear();
    assert!(!ai.is_our_tables_faith(&g, 3), "nobody at the table");
    // A larger table never answered it, and nothing else changes there.
    let (g, ai) = beside_a_founder(5);
    assert!(!ai.is_our_tables_faith(&g, 4));
    assert!(!ai.answers_the_faith_of(&g, 0, 4));
}
