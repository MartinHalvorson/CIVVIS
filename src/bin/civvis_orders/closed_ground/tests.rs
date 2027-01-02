use super::*;
use civvis::mirror::{LiveMirror, Plot, Snapshot, StateCity, StateSnapshot, TilesChunk};

/// An 8x8 patch of revealed grass on a 20x20 map with one city: the ring
/// beyond it is the unrevealed frontier the mirror assumes is open.
fn board(turn: u32) -> (Snapshot, StateSnapshot) {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 20,
        height: 20,
        chunk: 1,
        plots: (0..8)
            .flat_map(|x| (0..8).map(move |y| (x, y)))
            .map(|(x, y)| {
                serde_json::from_value::<Plot>(serde_json::json!({
                    "x": x, "y": y, "t": "TERRAIN_GRASS"
                }))
                .expect("a plot with serde defaults deserializes")
            })
            .collect(),
    }]);
    let state = StateSnapshot {
        turn,
        cities: vec![StateCity {
            id: 7,
            name: "Athens".to_string(),
            x: 4,
            y: 4,
            pop: 4,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    };
    (snapshot, state)
}

fn log(name: &str, lines: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("civvis-closed-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join("events.jsonl");
    std::fs::write(&path, lines.join("\n") + "\n").expect("write events");
    path
}

/// The event as the control mod writes it (`CivvisLedger.refuseWarStarter`)
/// and the relay re-encodes it.
fn refused(turn: u32, verb: &str, x: i32, y: i32) -> String {
    format!(
        r#"{{"ctx": "agent", "kind": "war_refused", "players": [5], "target_owner": 5, "turn": {turn}, "unit": 196608, "verb": "{verb}", "x": {x}, "y": {y}}}"#
    )
}

#[test]
fn a_move_refused_as_a_war_starter_closes_its_fog_plot_for_ten_turns() {
    // (8,5) is the first unrevealed column past the revealed patch.
    let path = log("closes", &[&refused(65, "MOVE_TO", 8, 5)]);
    let mut ledger = Ledger::default();
    ledger.refresh(&path);
    assert_eq!(
        ledger.refused[&(8, 5)].iter().copied().collect::<Vec<_>>(),
        vec![65]
    );

    let pos = civvis::hex::offset_to_axial(8, 5);
    let (snapshot, state) = board(66);
    let mut mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 2);
    assert_eq!(mirror.game.map.tiles[&pos].terrain.as_str(), "unknown");
    assert!(
        mirror.game.map.tiles[&pos].assumed_traversable,
        "fixture precondition: the frontier plot starts out assumed open"
    );
    ledger.apply(&mut mirror, 66);
    assert!(!mirror.game.map.tiles[&pos].assumed_traversable);
    assert!(!mirror.game.map.tiles[&pos].assumed_navigable);
    assert!(
        !mirror.game.rules.is_passable(&mirror.game.map.tiles[&pos]),
        "the planner's paths route around it"
    );
    assert_eq!(ledger.closed_on(66), 1);

    // Still closed on the ninth turn after the refusal, open again on the tenth.
    assert_eq!(ledger.closed_on(74), 1);
    assert_eq!(ledger.closed_on(75), 0);
    let (snapshot, state) = board(75);
    let mut later = LiveMirror::new(&snapshot, &state, 4, 1, 250, 2);
    ledger.apply(&mut later, 75);
    assert!(
        later.game.map.tiles[&pos].assumed_traversable,
        "a border that may have opened is tried again"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("scratch dir"));
}

#[test]
fn revealed_ground_keeps_its_own_truth() {
    // (6,5) is revealed grass: its owner and the border rules answer for it.
    let path = log("revealed", &[&refused(65, "MOVE_TO", 6, 5)]);
    let mut ledger = Ledger::default();
    ledger.refresh(&path);
    let pos = civvis::hex::offset_to_axial(6, 5);
    let (snapshot, state) = board(66);
    let mut mirror = LiveMirror::new(&snapshot, &state, 4, 1, 250, 2);
    let before = mirror.game.map.tiles[&pos].assumed_traversable;
    ledger.apply(&mut mirror, 66);
    assert_eq!(mirror.game.map.tiles[&pos].terrain.as_str(), "grassland");
    assert_eq!(mirror.game.map.tiles[&pos].assumed_traversable, before);
    assert!(mirror.game.rules.is_passable(&mirror.game.map.tiles[&pos]));
    let _ = std::fs::remove_dir_all(path.parent().expect("scratch dir"));
}

#[test]
fn only_a_plain_move_refused_as_a_war_starter_is_read() {
    let path = log(
        "kinds",
        &[
            // A refused strike blocks the strike, not the ground under it.
            &refused(65, "ATTACK", 8, 5),
            &refused(65, "RANGE_ATTACK", 8, 6),
            // A declaration's refusal names a target and no plot.
            r#"{"kind": "war_refused", "turn": 65, "target": 5, "why": "MOVE_TO never appears here"}"#,
            // Another event that happens to carry the same words.
            r#"{"kind": "move_refused", "turn": 65, "unit": 9, "verb": "MOVE_TO", "x": 8, "y": 7, "note": "war_refused"}"#,
            "not json at all war_refused MOVE_TO",
            &refused(66, "MOVE_TO", 9, 4),
        ],
    );
    let mut ledger = Ledger::default();
    ledger.refresh(&path);
    assert_eq!(
        ledger.refused.keys().copied().collect::<Vec<_>>(),
        vec![(9, 4)],
        "only the plain move's plot is kept"
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("scratch dir"));
}

#[test]
fn the_log_is_read_from_where_it_stopped_and_a_new_run_starts_over() {
    let path = log("grows", &[&refused(65, "MOVE_TO", 8, 5)]);
    let mut ledger = Ledger::default();
    ledger.refresh(&path);
    assert_eq!(ledger.refused.len(), 1);

    // The run appends: a second refusal of the same plot moves its turn on,
    // a half-written last line waits for its newline.
    let mut text = std::fs::read_to_string(&path).expect("read events");
    text.push_str(&refused(70, "MOVE_TO", 8, 5));
    text.push('\n');
    text.push_str(&refused(71, "MOVE_TO", 9, 9)[..40]);
    std::fs::write(&path, &text).expect("append events");
    ledger.refresh(&path);
    assert_eq!(
        ledger.refused[&(8, 5)].iter().copied().collect::<Vec<_>>(),
        vec![65, 70]
    );
    assert_eq!(ledger.refused.len(), 1, "a torn line is not read");
    assert_eq!(
        ledger.closed_on(79),
        1,
        "the later refusal sets the ten turns"
    );
    assert_eq!(ledger.closed_on(80), 0);

    // A replay reading a log that runs past its turn answers as the live
    // game did on that turn: the first refusal counts, the later one does not.
    assert_eq!(ledger.closed_on(64), 0);
    assert_eq!(ledger.closed_on(69), 1);

    // A shorter file is another run.
    std::fs::write(&path, refused(3, "MOVE_TO", 1, 1) + "\n").expect("new run");
    ledger.refresh(&path);
    assert_eq!(
        ledger.refused.keys().copied().collect::<Vec<_>>(),
        vec![(1, 1)]
    );
    let _ = std::fs::remove_dir_all(path.parent().expect("scratch dir"));
}

const SHIP_STOP: &str = r#"{"kind":"order_refused","turn":82,"unit":1966080,"verb":"MOVE_TO","why":"would_declare_war:5","issued_frame":0,"frame":0,"at":[7,5],"issued_want":[10,5]}"#;

fn coast(name: &str) -> (Ledger, Snapshot, StateSnapshot, LiveMirror) {
    let path = log(name, &[SHIP_STOP]);
    let mut ledger = Ledger::default();
    ledger.refresh(&path);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let (mut map, mut state) = board(82);
    let game = LiveMirror::new(&map, &state, 4, 1, 250, 2);
    map.merge_sweep(&TilesChunk {
        turn: 82,
        width: 20,
        height: 20,
        chunk: 1,
        plots: (7..=9)
            .map(|x| {
                serde_json::from_value(serde_json::json!({
                    "x":x,"y":5,"t":"TERRAIN_COAST","vis":true,"w":true,"o":-1
                }))
                .unwrap()
            })
            .collect(),
    });
    state.frame = 1;
    map.merge_sweep(&TilesChunk {
        turn: 82,
        width: 20,
        height: 20,
        chunk: 1,
        plots: vec![serde_json::from_value(serde_json::json!({
            "x":10,"y":6,"o":5,"t":"TERRAIN_GRASS"
        }))
        .unwrap()],
    });
    state.rivals.push(civvis::mirror::StateRival {
        player: 5,
        open_borders: Some(false),
        ..Default::default()
    });
    state.units.push(civvis::mirror::StateUnit {
        id: 1966080,
        kind: "UNIT_PHOENICIA_BIREME".into(),
        class: Some("PROMOTION_CLASS_NAVAL_MELEE".into()),
        x: 7,
        y: 5,
        hp: 90.0,
        moves: 5.0,
        formation_count: 1,
        ..Default::default()
    });
    (ledger, map, state, game)
}

fn sail() -> Vec<super::super::Order> {
    (8..=11)
        .map(|x| super::super::Order {
            kind: "unit",
            subject: Some(1966080),
            verb: Some("MOVE_TO".into()),
            pos: Some((x, 5)),
        })
        .collect()
}

#[test]
fn a_second_blind_sailing_order_stops_at_the_last_charted_step() {
    let (ledger, map, state, mirror) = coast("ship_walking");
    let mut walk = sail();
    assert_eq!(ledger.closed_on(82), 0);
    assert_eq!(
        ledger.charted_approaches(&mut walk, &state, &map, &mirror.game),
        1
    );
    assert_eq!(walk.len(), 2);
    assert!(super::super::first_unknown_coalesced_steps(&walk, &map).is_empty());
    let (sent, _, _) = super::super::coalesce_unit_paths(walk, true);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].pos, Some((9, 5)));
}

#[test]
fn a_border_report_does_not_reach_back_in_time_or_follow_a_different_ship() {
    let (ledger, map, mut state, mirror) = coast("ship_frame");
    let same = |state: &StateSnapshot| {
        let mut walk = sail();
        assert_eq!(
            ledger.charted_approaches(&mut walk, state, &map, &mirror.game),
            0
        );
        assert_eq!(walk.len(), 4);
    };
    state.frame = 0;
    same(&state);
    state.frame = 1;
    state.turn = 83;
    same(&state);
    state.turn = 82;
    state.rivals[0].open_borders = Some(true);
    same(&state);
    state.rivals[0].open_borders = Some(false);
    state.rivals[0].at_war = true;
    same(&state);
    state.rivals[0].at_war = false;
    state.rivals[0].player = 4;
    same(&state);
    state.rivals[0].player = 5;
    state.units[0].x = 6;
    same(&state);
    state.units[0].x = 7;
    state.units[0].formation_count = 2;
    same(&state);
    state.units[0].formation_count = 1;
    state.units[0].class = Some("PROMOTION_CLASS_RECON".into());
    same(&state);
    state.units[0].class = Some("PROMOTION_CLASS_NAVAL_RANGED".into());
    state.units[0].id += 1;
    same(&state);
    assert!(approach::stop(SHIP_STOP.replace("MOVE_TO", "ATTACK").as_bytes()).is_none());
    assert!(approach::stop(
        SHIP_STOP
            .replace("would_declare_war:5", "move_unit_spent")
            .as_bytes()
    )
    .is_none());
    assert!(approach::stop(SHIP_STOP.replace("issued_frame", "legacy").as_bytes()).is_none());
}

#[test]
fn an_open_sea_retry_keeps_its_full_walk() {
    let (ledger, mut map, state, mirror) = coast("ship_open");
    // A fresh sweep shows neutral ground beside the new goal. The earlier
    // refusal could have been at the other end of the ship's movement range.
    map.merge_sweep(&TilesChunk {
        turn: 82,
        width: 20,
        height: 20,
        chunk: 1,
        plots: vec![serde_json::from_value(serde_json::json!({
            "x":10,"y":6,"o":-1,"t":"TERRAIN_GRASS"
        }))
        .unwrap()],
    });
    let mut walk = sail();
    assert_eq!(
        ledger.charted_approaches(&mut walk, &state, &map, &mirror.game),
        0
    );
    let (sent, _, _) = super::super::coalesce_unit_paths(walk, true);
    assert_eq!(sent[0].pos, Some((11, 5)));
}

#[test]
fn preserve_shots_and_do_not_stop_on_occupied_water_or_in_reach_of_a_raider() {
    let (ledger, map, mut state, mirror) = coast("ship_danger");
    let same = |state: &StateSnapshot, mut orders: Vec<super::super::Order>| {
        let n = orders.len();
        assert_eq!(
            ledger.charted_approaches(&mut orders, state, &map, &mirror.game),
            0
        );
        assert_eq!(orders.len(), n);
    };
    let mut orders = sail();
    orders[3].verb = Some("RANGE_ATTACK".into());
    same(&state, orders);
    let mut crossing = sail();
    crossing[1].subject = Some(13);
    same(&state, crossing);
    let mut visible = sail();
    visible.truncate(2);
    same(&state, visible);
    let mut blind = sail();
    blind.drain(..2);
    same(&state, blind);
    state.units.push(civvis::mirror::StateUnit {
        id: 42,
        x: 9,
        y: 5,
        ..Default::default()
    });
    same(&state, sail());
    state.units.pop();
    state.hostiles.push(civvis::mirror::StateUnit {
        id: 43,
        x: 10,
        y: 6,
        combat: 35.0,
        ..Default::default()
    });
    same(&state, sail());
}

// Series 5 Game 9, Inca, turn 85. After the first refusal the next
// walk still crosses the same hill and two unseen plots near the border.
#[test]
fn a_scout_can_look_from_the_first_hill_on_a_retry() {
    let (ledger, _, mut state, mirror) = coast("scout_hill");
    let scout = &mut state.units[0];
    scout.kind = "UNIT_SCOUT".into();
    scout.class = Some("PROMOTION_CLASS_RECON".into());
    scout.embarked = Some(false);
    scout.moves = 3.0;
    state.rivals[0].enforces_borders = Some(true);

    let patch = |turn, terrain, owner, visible| {
        let (mut map, _) = board(82);
        map.merge_sweep(&TilesChunk {
            turn,
            width: 20,
            height: 20,
            chunk: 1,
            plots: serde_json::from_value(serde_json::json!([
                {"x":8,"y":5,"t":terrain,"o":owner,"vis":visible},
                {"x":10,"y":6,"t":"TERRAIN_GRASS","o":5}
            ]))
            .unwrap(),
        });
        map
    };
    let hills = "TERRAIN_PLAINS_HILLS";
    let map = patch(81, hills, -1, true);
    let plan = |state: &StateSnapshot, map: &Snapshot| {
        let mut walk = sail();
        walk.truncate(3);
        walk[2].pos = Some((10, 4));
        ledger.charted_approaches(&mut walk, state, map, &mirror.game);
        let (sent, _, _) = super::super::coalesce_unit_paths(walk, true);
        assert_eq!(sent.len(), 1);
        sent[0].pos.unwrap()
    };
    let full = (10, 4);
    assert_eq!(plan(&state, &patch(80, hills, -1, true)), full);
    assert_eq!(plan(&state, &patch(81, hills, 5, true)), full);
    assert_eq!(plan(&state, &patch(81, hills, -1, false)), full);
    assert_eq!(plan(&state, &patch(81, "TERRAIN_PLAINS", -1, true)), full);
    state.frame = 0;
    assert_eq!(plan(&state, &map), full);
    state.frame = 1;
    state.rivals[0].enforces_borders = Some(false);
    assert_eq!(plan(&state, &map), full);
    // What an export leaves out is a shut border (#13789).
    state.rivals[0].enforces_borders = None;
    state.units[0].embarked = Some(true);
    assert_eq!(plan(&state, &map), full);
    state.units[0].embarked = Some(false);
    state.units[0].kind = "UNIT_RANGER".into();
    assert_eq!(plan(&state, &map), full);
    state.units[0].kind = "UNIT_SCOUT".into();
    state.units[0].formation_count = 2;
    assert_eq!(plan(&state, &map), full);
    state.units[0].formation_count = 1;
    state.rivals[0].units.push(civvis::mirror::StateUnit {
        id: 43,
        x: 8,
        y: 6,
        combat: 46.0,
        ..Default::default()
    });
    assert_eq!(plan(&state, &map), full);
    state.rivals[0].units.clear();
    assert_eq!(plan(&state, &map), (8, 5));
}
