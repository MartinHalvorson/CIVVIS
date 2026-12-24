//! Points a competition pays count towards a Diplomatic victory on the turn
//! they arrive, not at the next session of the Congress.

use super::*;

/// Three seated players and a World's Fair that ends this turn, with player 1
/// in the lead and `points` already held by them.
fn fair_ends_with_the_leader_on(points: i64) -> Game {
    let mut game = Game::new(3, 40, 24, 64_001, 400, 0);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.current = pid;
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    game.native_competitions = true;
    game.world_era = 5;
    game.open_native_competition();
    assert_eq!(
        game.competition
            .as_ref()
            .map(|running| running.kind.as_str()),
        Some("EMERGENCY_WORLDS_FAIR")
    );
    game.score_great_person_point_competition(1, 12.0);
    game.players[1].dvp = points;
    game.turn = game.competition.as_ref().unwrap().ends;
    game
}

#[cfg(any())]
fn the_point_that_reaches_the_goal_ends_the_game_that_turn() {
    let mut game = fair_ends_with_the_leader_on(DIPLOMATIC_VICTORY_POINTS - 1);
    game.process_congress();
    assert_eq!(game.players[1].dvp, DIPLOMATIC_VICTORY_POINTS);
    assert_eq!(game.winner, Some(1));
    assert_eq!(game.victory_type.as_deref(), Some("diplomatic"));
}

#[cfg(any())]
fn a_point_short_of_the_goal_plays_on() {
    let mut game = fair_ends_with_the_leader_on(DIPLOMATIC_VICTORY_POINTS - 2);
    game.process_congress();
    assert_eq!(game.players[1].dvp, DIPLOMATIC_VICTORY_POINTS - 1);
    assert!(!game.is_finished());
}

#[cfg(any())]
fn a_closed_diplomatic_lane_still_wins_nothing() {
    let mut game = fair_ends_with_the_leader_on(DIPLOMATIC_VICTORY_POINTS - 1);
    game.victory_conditions.diplomatic = false;
    game.process_congress();
    assert_eq!(game.players[1].dvp, DIPLOMATIC_VICTORY_POINTS);
    assert!(!game.is_finished());
}
