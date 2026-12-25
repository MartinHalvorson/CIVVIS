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

/// Game `civvis-t12-20261222T181724Z`, turns 137 to 145: nobody but us burned
/// fuel, and the world's total grew by 1.5 times what we emitted. Read as
/// rivals' smoke, half our own carbon was charged to them.
#[cfg(any())]
fn the_surcharge_for_lost_forest_is_nobodys_smoke() {
    let climate = |total: f64, ours: f64, surcharge: Option<f64>| StateClimate {
        co2_total: Some(total),
        co2_ours: Some(ours),
        co2_surcharge_pct: surcharge,
        ..Default::default()
    };
    let rivals = |surcharge| {
        rivals_since(
            &climate(300.0, 200.0, surcharge),
            &climate(390.0, 260.0, surcharge),
        )
    };
    assert_eq!(rivals(Some(50.0)), Some(0.0));
    assert_eq!(rivals(Some(0.0)), Some(30.0));
    assert_eq!(rivals(None), Some(30.0), "an export from before the field");
    assert_eq!(rivals(Some(-20.0)), Some(52.5));

    let mut read = serde_json::from_str::<serde_json::Value>(&board(201, 390.0, 260.0)).unwrap();
    read["climate"]["co2_surcharge_pct"] = serde_json::json!(50);
    read["climate"]["deforestation"] = serde_json::json!(3);
    let mut state = super::super::state_from_json(&read.to_string()).unwrap();
    note_rivals_since(&mut state, 200, &climate(300.0, 200.0, Some(50.0)));
    assert_eq!(state.climate.unwrap().co2_rivals_per_turn, Some(0.0));
}

/// The surcharge went from 30% to 50% between two boards. The world's total
/// leapt by 460 for the 40 points everybody emitted together.
#[cfg(any())]
fn a_surcharge_that_rises_is_nobodys_smoke_either() {
    let climate = |total: f64, ours: f64, surcharge: Option<f64>| StateClimate {
        co2_total: Some(total),
        co2_ours: Some(ours),
        co2_surcharge_pct: surcharge,
        ..Default::default()
    };
    let now = climate(3_060.0, 540.0, Some(50.0));
    let rivals = |then: &StateClimate| rivals_since(then, &now).unwrap();
    assert!((rivals(&climate(2_600.0, 510.0, Some(30.0))) - 10.0).abs() < 1e-6);
    // A board from before the export carried the surcharge is read by ours.
    assert!((rivals(&climate(2_970.0, 510.0, None)) - 30.0).abs() < 1e-6);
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
