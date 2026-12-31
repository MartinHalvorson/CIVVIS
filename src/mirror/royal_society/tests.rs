//! Later boards of a native turn must see the once-per-city contribution limit.
use crate::game::MIRRORED_SEAT;
use crate::hex::offset_to_axial;
use crate::mirror::{
    append_embedded_board, snapshot_from_events_at, state_from_events, LiveMirror,
};
use std::io::Write;
use std::path::Path;

const TILES: &str = r#"{"kind":"tiles","turn":143,"width":12,"height":8,"chunk":1,"plots":[{"x":2,"y":3,"t":"TERRAIN_GRASS"},{"x":3,"y":3,"t":"TERRAIN_GRASS"},{"x":7,"y":3,"t":"TERRAIN_GRASS"},{"x":8,"y":3,"t":"TERRAIN_GRASS"}]}"#;
const SPENT: &str = r#"{"kind":"project_contribution_requested","ctx":"agent","run":"ours","turn":143,"unit":17,"x":3,"y":3}"#;
const WORKER: &str = r#"{"id":17,"kind":"UNIT_BUILDER","x":3,"y":3,"moves":2,"build_charges":3}"#;

fn board(turn: u32, frame: u32, unit: &str) -> String {
    format!(
        r#"{{"kind":"state","ctx":"agent","run":"ours","turn":{turn},"frame":{frame},"units":[{unit}],"cities":[
        {{"id":41,"name":"Xanadu","x":2,"y":3,"pop":10,"buildings":["BUILDING_GOV_SCIENCE"],"districts":[{{"type":"DISTRICT_SPACEPORT","x":3,"y":3}}],"producing":"PROJECT_LAUNCH_MARS_BASE"}},
        {{"id":42,"name":"Aksu","x":7,"y":3,"pop":7,"districts":[{{"type":"DISTRICT_SPACEPORT","x":8,"y":3}}],"producing":"PROJECT_LAUNCH_MARS_BASE"}}]}}"#
    ).replace('\n', "")
}

fn used(live: &LiveMirror, x: i32) -> bool {
    let game = &live.game;
    let city = game.city_at(offset_to_axial(x, 3)).unwrap();
    game.players[MIRRORED_SEAT]
        .counters
        .get(&format!("royal_society_city:{city}"))
        == Some(&i64::from(game.turn))
}

#[test]
fn the_second_builder_keeps_its_charges_on_replan_and_rebuild() {
    let dir = std::env::temp_dir().join(format!("civvis-contributed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    let mut log = std::fs::File::create(&path).unwrap();
    let read = |turn| {
        (
            snapshot_from_events_at(&path, Some(turn)).unwrap(),
            state_from_events(&path, Some(turn)).unwrap(),
        )
    };
    writeln!(log, "{TILES}\n{}\n{SPENT}", board(143, 0, WORKER)).unwrap();
    let (view, state) = read(143);
    let mut live = LiveMirror::new(&view, &state, 2, 1, 250, 0);
    assert!(
        !used(&live, 2),
        "a later command cannot affect this decision"
    );
    for (turn, frame, units, expected) in [
        (143, 1, WORKER, false),
        (143, 2, "", true),
        (144, 0, "", false),
    ] {
        writeln!(log, "{}", board(turn, frame, units)).unwrap();
        let (view, state) = read(turn);
        let fresh = LiveMirror::new(&view, &state, 2, 1, 250, 0);
        live.sync(&view, &state, 0);
        for m in [&fresh, &live] {
            assert!(!used(m, 7));
            assert_eq!(used(m, 2), expected, "turn {turn}, frame {frame}");
        }
    }
    drop(log);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn embedded_replans_only_consume_confirmed_local_requests() {
    let path = Path::new("/royal-society/seat/events.jsonl");
    let read = || {
        (
            snapshot_from_events_at(path, Some(143)).unwrap(),
            state_from_events(path, Some(143)).unwrap(),
        )
    };
    let mut log = format!("{TILES}\n{}\n", board(143, 0, WORKER));
    for unrelated in [
        SPENT.replace("ours", "theirs"),
        SPENT.replace("agent", "spectator"),
        SPENT.replace("143", "142"),
        SPENT.replace("143", "144"),
        SPENT.replace("requested", "refused"),
        SPENT.replace("\"x\":3", "\"x\":2"),
    ] {
        log.push_str(&unrelated);
        log.push('\n');
    }
    log.push_str(&format!("{}\n", board(143, 1, "")));
    append_embedded_board(path, &log, true, 143);
    let (view, state) = read();
    let mut live = LiveMirror::new(&view, &state, 2, 1, 250, 0);
    assert!(!used(&live, 2));
    // A speculative contribution for the other city never reached the host.
    let other = live.game.city_at(offset_to_axial(7, 3)).unwrap();
    live.game.players[MIRRORED_SEAT].counters.insert(
        format!("royal_society_city:{other}"),
        i64::from(live.game.turn),
    );
    assert!(used(&live, 7));
    append_embedded_board(
        path,
        &format!("{SPENT}\n{}\n", board(143, 2, "")),
        false,
        143,
    );
    let (view, state) = read();
    live.sync(&view, &state, 0);
    assert!(used(&live, 2));
    assert!(!used(&live, 7));
}
