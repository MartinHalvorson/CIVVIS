use super::*;
use crate::game::Game;

fn board(turn: u32, total: f64, ours: f64) -> String {
    serde_json::json!({
        "kind": "state",
        "turn": turn,
        "climate": {"level": 0, "co2_total": total, "co2_ours": ours},
    })
    .to_string()
}

/// The board whose record is line `at` of a log, as `state_from_events` reads
/// it.
fn read(log: &[String], at: usize) -> StateSnapshot {
    let raw = log.join("\n");
    let start = log[..at].iter().map(|line| line.len() + 1).sum();
    let mut state = super::super::state_from_json(&log[at]).unwrap();
    note_rivals(&raw, start, &mut state);
    state
}

#[cfg(any())]
fn rivals_emit_what_the_world_total_grew_by_without_us() {
    let log = [
        board(200, 1_000.0, 400.0),
        board(201, 1_160.0, 440.0),
        // The same turn read again after an order.
        board(201, 1_160.0, 440.0),
        board(203, 1_360.0, 520.0),
        // Rivals recaptured more than they burned.
        board(204, 1_100.0, 560.0),
        "{\"kind\":\"state\",\"turn\":205}".to_string(),
    ];
    let rate = |at: usize| {
        read(&log, at)
            .climate
            .and_then(|climate| climate.co2_rivals_per_turn)
    };
    assert_eq!(rate(0), None);
    assert_eq!(rate(1), Some(120.0));
    assert_eq!(rate(2), Some(120.0));
    assert_eq!(rate(3), Some(60.0));
    assert_eq!(rate(4), Some(0.0));
    assert_eq!(rate(5), None);
}

#[cfg(any())]
fn the_favor_charge_is_against_the_average_that_rivals_raise() {
    let charge = |rivals: Option<f64>| {
        let mut state = super::super::state_from_json(&board(201, 1_160.0, 440.0)).unwrap();
        state.climate.as_mut().unwrap().co2_rivals_per_turn = rivals;
        let mut game = Game::new_full(6, 60, 38, 880_145, 250, 0, false);
        super::super::apply_host_climate(&mut game, &state);
        game.players[0].co2_this_turn = 40.0 * Game::CO2_PER_POINT;
        game.carbon_favor_penalty(0)
    };
    // (40 - 40 / 6) / 3 and (40 - 160 / 6) / 3.
    assert_eq!(charge(None), 11.0);
    assert_eq!(charge(Some(120.0)), 4.0);
}
