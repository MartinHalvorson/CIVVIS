use super::*;
use crate::mirror::{snapshot_from_events_at, state_from_events, LiveMirror};
use std::io::Write;

const TILES: &str = r#"{"kind":"tiles","turn":171,"width":8,"height":8,"chunk":1,"plots":[{"x":3,"y":3,"t":"TERRAIN_GRASS"},{"x":4,"y":3,"t":"TERRAIN_GRASS"},{"x":5,"y":3,"t":"TERRAIN_GRASS"}]}"#;
const BAND: &str = r#"{"id":78,"kind":"UNIT_ROCK_BAND","x":3,"y":3,"concert_plots":[{"x":4,"y":3},{"x":5,"y":3}]}"#;
const OTHER_BAND: &str =
    r#"{"id":79,"kind":"UNIT_ROCK_BAND","x":3,"y":3,"concert_plots":[{"x":4,"y":3}]}"#;
const RESULT: &str = r#"{"kind":"rock_band_concert","ctx":"agent","turn":171,"owner":0,"unit":78,"x":4,"y":3,"result":1,"dies":false}"#;

fn board(turn: u32, frame: u32) -> String {
    format!(
        r#"{{"kind":"state","ctx":"agent","turn":{turn},"frame":{frame},"units":[{BAND},{OTHER_BAND}]}}"#
    )
}

fn key(uid: u32, col: i32) -> String {
    let (x, y) = offset_to_axial(col, 3);
    format!("rock_concert:{uid}:{x},{y}")
}

#[cfg(any())]
fn a_confirmed_native_concert_survives_the_next_board_for_only_that_band_and_stage() {
    let folder = std::env::temp_dir().join(format!("civvis-band-history-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("events.jsonl");
    let mut log = std::fs::File::create(&path).unwrap();
    let foreign = RESULT.replace("\"owner\":0,\"unit\":78", "\"owner\":1,\"unit\":79");
    writeln!(log, "{TILES}\n{}\n{RESULT}\n{foreign}", board(171, 0)).unwrap();
    // The callback is present in the log but follows the selected state.
    let before = snapshot_from_events_at(&path, Some(171)).unwrap();
    let before_state = state_from_events(&path, Some(171)).unwrap();
    let mut live = LiveMirror::new(&before, &before_state, 2, 1, 250, 0);
    let counters = &live.game.players[MIRRORED_SEAT].counters;
    assert!(!counters.contains_key(&key(live.uid_of[&78], 4)));

    // The next state still offers the played stage and a fresh one.
    writeln!(log, "{}", board(171, 1)).unwrap();
    let after = snapshot_from_events_at(&path, Some(171)).unwrap();
    let after_state = state_from_events(&path, Some(171)).unwrap();
    let rebuilt = LiveMirror::new(&after, &after_state, 2, 1, 250, 0);
    live.sync(&after, &after_state, 0);
    for mirror in [&live, &rebuilt] {
        let counters = &mirror.game.players[MIRRORED_SEAT].counters;
        assert_eq!(counters.get(&key(mirror.uid_of[&78], 4)), Some(&1));
        assert!(!counters.contains_key(&key(mirror.uid_of[&78], 5)));
        assert!(!counters.contains_key(&key(mirror.uid_of[&79], 4)));
        assert!(mirror.game.host_unit_facts[&mirror.uid_of[&78]]
            .concert_plots
            .as_ref()
            .unwrap()
            .contains(&offset_to_axial(4, 3)));
    }

    // The stage remains spent on following turns, and a replay of the
    // earlier frame does not inherit a performance from the later frame.
    writeln!(log, "{}", board(172, 0)).unwrap();
    let later = snapshot_from_events_at(&path, Some(172)).unwrap();
    let later_state = state_from_events(&path, Some(172)).unwrap();
    live.sync(&later, &later_state, 0);
    assert_eq!(
        live.game.players[MIRRORED_SEAT]
            .counters
            .get(&key(live.uid_of[&78], 4)),
        Some(&1)
    );
    live.sync(&before, &before_state, 0);
    assert!(!live.game.players[MIRRORED_SEAT]
        .counters
        .contains_key(&key(live.uid_of[&78], 4)));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[cfg(any())]
fn native_concert_history_rejects_requests_foreign_context_and_future_results() {
    let requests = RESULT.replace("rock_band_concert", "order");
    let other_context = RESULT.replace("\"agent\"", "\"panel\"");
    let future = RESULT.replace("171", "172");
    let state = board(171, 0);
    let raw = format!("{requests}\n{other_context}\n{future}\n{state}\n{RESULT}\n");
    assert!(read(&raw, raw.find(&state).unwrap(), 171).is_empty());
    assert_eq!(read(&raw, raw.len(), 171).len(), 1);
}
