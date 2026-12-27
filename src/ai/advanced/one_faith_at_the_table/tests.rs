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

fn opened(g: &Game, pid: usize) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_adaptive_early_victory();
    ai.choose_early_victory(g, pid);
    ai
}

/// The computer seats that leave the Prophets, and the one that plays for them.
fn split(g: &Game) -> (Vec<usize>, Vec<usize>) {
    let majors = g.players.iter().filter(|p| p.is_major()).count();
    let seats = (0..majors).filter(|&pid| !g.is_human_seat(pid));
    seats.partition(|&pid| opened(g, pid).leaves_the_prophets(g, pid))
}

#[cfg(any())]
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

#[cfg(any())]
fn several_people_get_the_same_table() {
    let mut g = table(6);
    g.human_seats = [1, 4].into();
    let (leave, stays) = split(&g);
    assert_eq!((leave.len(), stays.len()), (3, 1));
    let ai = opened(&g, stays[0]);
    assert_eq!(ai.victory_target(), Some(VictoryTarget::Religion));
}

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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

#[cfg(any())]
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
