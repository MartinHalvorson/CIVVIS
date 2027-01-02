//! A replay must see the same terrain as reading each board stamp afresh.

use super::*;
use std::path::Path;

fn check_selections(raw: &str) {
    let rows = line_ranges_containing(raw, "\"tiles\"");
    // Start partway through the log, then seek both ways. Chunks need not be
    // in turn or frame order, and a malformed stamp must stay out.
    for split in [2, 3, 0, 2, rows.len(), 1] {
        for board in [None, Some((3, 0)), Some((3, 2)), Some((4, 1))] {
            let direct: Vec<_> = rows[split..]
                .iter()
                .copied()
                .filter(|&(start, end)| {
                    board.is_some_and(|(turn, frame)| {
                        serde_json::from_str::<TilesBoardStamp>(&raw[start..end])
                            .is_ok_and(|s| s.turn == turn && s.frame <= frame)
                    })
                })
                .collect();
            assert_eq!(post_state_tiles(raw, &rows, split, board), direct);
        }
    }
}

#[test]
fn later_chunks_keep_log_order_across_seeks_growth_and_replacement() {
    let path = Path::new("/seat/terrain-stamps.jsonl");
    let rows = [
        r#"{"kind":"tiles","turn":3}"#,
        r#"{"kind":"tiles","turn":4,"frame":1}"#,
        r#"{"kind":"tiles","turn":3,"frame":2}"#,
        r#"{"kind":"tiles","turn":4,"turn":3}"#,
        r#"{"kind":"tiles","turn":3,"frame":"0"}"#,
        r#"{"kind":"tiles","plot":{"turn":4},"\u0074urn":3}"#,
        r#"{"kind":"tiles","turn":3,"frame":1}"#,
    ];
    append_embedded_events(path, &rows[..4].join("\r\n"), true);
    let first = read_events(path).unwrap();
    check_selections(&first);
    append_embedded_events(path, &rows[4..].join("\n"), false);
    let grown = read_events(path).unwrap();
    check_selections(&grown);
    check_selections(&first);
    append_embedded_events(path, &rows.join("\n").replace('3', "4"), true);
    check_selections(&read_events(path).unwrap());
    check_selections(&grown);
}

#[test]
fn removing_old_embedded_terrain_renumbers_the_remaining_rows() {
    let path = Path::new("/seat/retired-terrain.jsonl");
    let raw = [
        r#"{"kind":"tiles","turn":6,"width":8,"height":8,"plots":[{"x":1,"y":1}]}"#,
        r#"{"kind":"state","turn":6,"run":"one","gold":88}"#,
        r#"{"kind":"tiles","turn":6,"width":8,"height":8,"plots":[{"x":2,"y":2}]}"#,
        r#"{"kind":"state","turn":7,"run":"one","gold":100}"#,
        r#"{"kind":"tiles","turn":7,"width":8,"height":8,"plots":[{"x":3,"y":3}]}"#,
    ]
    .join("\n");
    append_embedded_events(path, &raw, true);
    let board = |turn| snapshot_from_events_at(path, Some(turn)).unwrap();
    assert_eq!(board(6).revealed_count(), 2);
    let before = board(7);
    assert!(before.is_revealed((3, 3)));
    // Settlement queues the boards that the embedded host may now retire.
    let log = read_events(path).unwrap();
    for (start, end) in line_ranges_containing(&log, "\"state\"") {
        let event = serde_json::from_str(&log[start..end]).unwrap();
        embedded_history::embedded_ledger_state(&log, start, end, event).unwrap();
    }
    embedded_history::compact_embedded_history(7, &mut []);
    let kept = read_events(path).unwrap();
    assert_eq!(line_ranges_containing(&kept, "\"tiles\"").len(), 2);
    assert_eq!(format!("{:?}", board(7)), format!("{before:?}"));
}

#[test]
fn tiles_after_a_skipped_sweep_apply_only_to_this_board() {
    let path = Path::new("/seat/tiles-after-reload.jsonl");
    let raw = [
        r#"{"kind":"tiles","turn":2,"width":8,"height":8,"plots":[{"x":1,"y":1,"o":2}]}"#,
        r#"{"kind":"state","turn":2}"#,
        r#"{"kind":"tiles","turn":3,"width":8,"height":8,"plots":[{"x":2,"y":2}]}"#,
        r#"{"kind":"tiles","turn":6,"width":8,"height":8,"plots":[{"x":6,"y":6}]}"#,
        r#"{"kind":"tiles","turn":4,"frame":1,"delta":true,"width":8,"height":8,"plots":[{"x":1,"y":1,"o":4}]}"#,
        r#"{"kind":"state","turn":4,"frame":1}"#,
        r#"{"kind":"state","turn":6}"#,
    ];
    let board = |turn| snapshot_from_events_at(path, Some(turn)).unwrap();
    append_embedded_events(path, &raw[..2].join("\n"), true);
    let first = board(2);
    append_embedded_events(path, &raw[2..].join("\n"), false);
    let reloaded = board(4);
    assert_eq!(reloaded.turn, 3, "the delta is not a sweep");
    assert_eq!(reloaded.plot((1, 1)).unwrap().o, 4);
    assert!(reloaded.is_revealed((2, 2)));
    assert!(!reloaded.is_revealed((6, 6)));
    let later = board(6);
    assert!(later.is_revealed((6, 6)));
    assert_eq!(later.plot((1, 1)).unwrap().o, 4);
    assert_eq!(first.plot((1, 1)).unwrap().o, 2);
    assert!(!first.is_revealed((2, 2)));
    assert_eq!(format!("{:?}", board(2)), format!("{first:?}"));
    assert_eq!(format!("{:?}", board(4)), format!("{reloaded:?}"));
}

#[test]
fn reading_the_stamp_together_with_the_tiles_keeps_the_two_independent() {
    let line = |stamp: &str| {
        format!(
            r#"{{"kind":"tiles","turn":4,"width":8,"height":8,"plots":[{{"x":1,"y":2,"t":"TERRAIN_GRASS"}}],{stamp}}}"#
        )
    };
    for (stamp, sweep, frame) in [
        (r#""delta":true,"frame":3"#, 0, 3),
        (r#""delta":true,"frame":"3""#, 0, 0),
        (r#""delta":true,"frame":4294967296"#, 0, 0),
        (r#""delta":true,"frame":3,"frame":5"#, 4, 0),
        (r#""delta":"yes","frame":2"#, 4, 0),
        (r#""other":{"delta":true},"fr\u0061me":8"#, 4, 8),
        (r#""delta":true,"frame":6,"chunk":-1"#, 0, 6),
    ] {
        let mut map = Snapshot::default();
        TileUpdate::read(&line(stamp)).unwrap().merge(&mut map);
        let plot = map.revealed.known(&(1, 2)).unwrap();
        assert_eq!(map.turn, sweep, "{stamp}");
        assert_eq!(plot.written(), (4, frame), "{stamp}");
        assert_eq!(plot.plot().t.as_deref(), Some("TERRAIN_GRASS"));
    }
    // A sequence can decode as a struct too. The original five fields
    // remain the only accepted layout for positional input.
    let extra = r#"[4,8,8,0,[{"x":1,"y":2,"t":"tiles"}],true,2]"#;
    assert!(TileUpdate::read(extra).is_none());
}
