use super::super::{rebuild_from_state, state_from_json, Snapshot, TilesChunk};
use super::*;
use crate::game::Game;

fn board(turn: u32, era: i64, countdown: i64) -> String {
    serde_json::json!({
        "kind": "state",
        "turn": turn,
        "world_era": era,
        "era_countdown": countdown,
        "golden_age": true,
        "dedications": ["COMMEMORATION_CULTURAL"],
        "cities": [{"id": 65_536, "name": "Paris", "x": 3, "y": 3, "pop": 6, "capital": true}],
    })
    .to_string()
}

/// The board whose record is line `at` of a log, as `state_from_events` reads
/// it, and as a reader of one board after another does.
fn since(log: &[String], at: usize) -> Option<u32> {
    let start = log[..at].iter().map(|line| line.len() + 1).sum();
    let state = state_from_json(&log[at]).unwrap();
    let read = through(&log.join("\n"), start, &state);
    let mut clock = EraClock::default();
    let mut last = state;
    for line in &log[..=at] {
        last = state_from_json(line).unwrap();
        clock.record_on(&mut last);
    }
    assert_eq!(last.world_era_since, read);
    read
}

#[cfg(any())]
fn an_era_begins_on_the_first_board_that_reads_it() {
    let log = [
        board(58, 1, 0),
        board(59, 2, -1),
        board(59, 2, -1),
        board(70, 2, -1),
        board(79, 3, -1),
    ];
    assert_eq!(since(&log, 0), Some(58));
    assert_eq!(since(&log, 1), Some(59));
    assert_eq!(since(&log, 3), Some(59));
    assert_eq!(since(&log, 4), Some(79));
}

/// Online holds an era open for 20 turns at least and 30 at most, and names
/// its end ten turns ahead.
#[cfg(any())]
fn a_running_golden_age_lasts_until_the_host_can_end_it() {
    let live = |turn: u32, began: Option<u32>, countdown: i64| -> Game {
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn,
            width: 8,
            height: 8,
            chunk: 1,
            plots: vec![serde_json::from_value(
                serde_json::json!({"x": 3, "y": 3, "t": "TERRAIN_GRASS"}),
            )
            .unwrap()],
        }]);
        let mut state = state_from_json(&board(turn, 2, countdown)).unwrap();
        state.world_era_since = began;
        let mut game = rebuild_from_state(&snapshot, &state, 4, 1, 250, 0).game;
        game.game_speed = crate::setup::GameSpeed::Online;
        game
    };
    let next = |mut game: Game| {
        game.turn += 1;
        game.process_eras();
        (
            game.world_era,
            game.players[0].age.clone(),
            game.players[0].dedications.len(),
        )
    };
    let golden = (2, "golden".to_string(), 1);
    assert_eq!(next(live(60, Some(59), -1)), golden);
    assert_eq!(next(live(77, Some(59), -1)), golden);
    // With no log to read, a countdown that has not started is ten turns away.
    assert_eq!(next(live(77, None, -1)), golden);
    // The host's own countdown still ends it.
    assert_eq!(next(live(78, Some(59), 0)).0, 3);
    // The longest an era may last.
    assert_eq!(next(live(88, Some(59), -1)).0, 3);
}
