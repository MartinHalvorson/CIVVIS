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
