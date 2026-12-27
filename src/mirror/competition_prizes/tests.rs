use super::super::*;
use super::through;
use std::path::Path;

const RUN: &str = "runs/civvis-t12-20261213T141326Z/events.jsonl";

/// A state row on `turn` with a Campus at (2, 1), and the World Games with these
/// scores, ours first.
fn row(turn: u32, left: i64, success: bool, scores: &[f64]) -> String {
    let scores: Vec<String> = scores
        .iter()
        .enumerate()
        .map(|(player, score)| format!(r#"{{"player":{player},"score":{score},"tier":0}}"#))
        .collect();
    let games = match scores.is_empty() {
        true => String::new(),
        false => format!(
            r#"{{"type":"EMERGENCY_WORLD_GAMES","begun":true,"turns_left":{left},"success":{success},"members":[0,1],"scores":[{}]}}"#,
            scores.join(",")
        ),
    };
    format!(
        r#"{{"kind":"state","turn":{turn},"emergencies":[{games}],"cities":[{{"id":65536,"name":"Kerma","x":1,"y":1,"pop":2,"original_owner":0,
        "districts":[{{"type":"DISTRICT_CITY_CENTER","x":1,"y":1,"complete":true}},
          {{"type":"DISTRICT_CAMPUS","x":2,"y":1,"complete":true}}]}}]}}"#
    )
    .replace('\n', " ")
}

fn ground(turn: u32) -> Snapshot {
    let plots = (0..10)
        .flat_map(|x| (0..10).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }])
}

/// The game of the log named above won on turns 153 and 233.
#[cfg(any())]
fn a_live_board_remembers_every_world_games_we_won() {
    let rows = [
        row(152, 0, false, &[100., 0.]),
        row(153, -2, true, &[100., 0.]),
        row(154, -2, true, &[100., 0.]),
        row(155, 0, false, &[]),
        row(233, -2, true, &[350., 17.]),
        row(234, 0, false, &[]),
        // Not ours: nothing for us.
        row(300, -2, true, &[0., 20.]),
        row(301, 0, false, &[]),
    ];
    let raw = rows.join("\n");
    let mut reader = CompetitionResults::before(Path::new(RUN));
    let mut start = 0;
    let mut campus = Vec::new();
    for line in &rows {
        reader.observe(line);
        let mut by_row = state_from_json(line).unwrap();
        let mut by_search = by_row.clone();
        reader.record_on(&mut by_row);
        through(Path::new(RUN), &raw, start).record_on(&mut by_search);
        assert_eq!(by_row.competition_results, by_search.competition_results);
        let mirror = LiveMirror::new(&ground(by_row.turn), &by_row, 2, 0, 350, 0);
        campus.push(mirror.game.tourism_per_turn_model(0));
        start += line.len() + 1;
    }
    assert_eq!(campus, [0., 2., 2., 2., 4., 4., 4., 4.]);
}

/// The game broke off on turn 160 and went on from turn 150 in a new run.
#[cfg(any())]
fn a_resumed_game_keeps_what_the_earlier_run_won() {
    let runs = std::env::temp_dir().join(format!("civvis-prizes-{}", std::process::id()));
    let log = runs.join("game").join("events.jsonl");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let first = [
        row(90, -2, true, &[50., 0.]),
        row(153, -2, true, &[60., 0.]),
        row(160, 0, false, &[]),
    ];
    std::fs::write(&log, first.join("\n")).unwrap();
    let second = [
        row(150, 3, false, &[60., 0.]),
        row(153, -2, true, &[60., 70.]),
    ];
    let raw = second.join("\n");
    let resumed = runs.join("game-cont1").join("events.jsonl");
    let won = |line: &str| {
        let mut state = state_from_json(line).unwrap();
        through(&resumed, &raw, raw.find(line).unwrap()).record_on(&mut state);
        let results = state.competition_results.iter();
        results
            .map(|one| (one.turn, one.scores[&0] > one.scores[&1]))
            .collect::<Vec<_>>()
    };
    assert_eq!(won(&second[0]), [(90, true)]);
    assert_eq!(won(&second[1]), [(90, true), (153, false)]);
    std::fs::remove_dir_all(&runs).unwrap();
}
