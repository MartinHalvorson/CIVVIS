use super::*;
use crate::mirror::{
    append_embedded_events, line_ranges_containing, read_events, state_from_events,
};
use serde_json::json;
use std::path::Path;

#[test]
fn verification_gets_the_export_before_planning_enrichment() {
    let path = Path::new("/seat/raw-receipt.jsonl");
    let line = r#"{"kind":"state","turn":5,"frame":0,"frame":3,"run":"a","ctx":null,"techs":["MINING"],"novel":1}"#;
    let seat = r#"{"kind":"seat","local_player":2,"players":6,"civ":"ROME"}"#;
    append_embedded_events(path, &format!("{line}\n{seat}"), true);
    let raw = read_events(path).unwrap();
    let plan = || state_from_events(path, Some(5)).unwrap();
    let get = || cached_ledger_state(&raw, 0, line.len());
    assert_eq!(plan().seat.local_player, 2);
    assert!(get().is_none(), "only a verifier opts in");
    let board = plan();
    assert!(!board.schema_gaps.is_empty());
    let value = serde_json::from_str::<Value>(line).unwrap();
    let exact: StateSnapshot = serde_json::from_value(value).unwrap();
    // The same opening is used in two settlements.
    for _ in 0..2 {
        let (header, state) = get().unwrap();
        assert_eq!(
            header,
            json!({"kind":"state","turn":5,"frame":3,"run":"a","ctx":null})
        );
        assert_eq!(format!("{state:?}"), format!("{exact:?}"));
    }
}

#[test]
fn a_deal_after_a_cached_opening_is_neither_a_board_nor_a_receipt_for_it() {
    // Frame zero alone cannot distinguish the opening from a non-board.
    let opening = r#"{"kind":"state","turn":9,"frame":0,"gold":38}"#;
    let path = Path::new("/seat/opening-deal.jsonl");
    append_embedded_events(path, opening, true);
    let raw = read_events(path).unwrap();
    assert!(cached_ledger_state(&raw, 0, opening.len()).is_none());
    assert_eq!(state_from_events(path, Some(9)).unwrap().gold, 38);
    let (_, cached) = cached_ledger_state(&raw, 0, opening.len()).unwrap();
    assert_eq!(cached.gold, 38);

    let deal = r#"{"kind":"deal_session","turn":9,"state":"open"}"#;
    append_embedded_events(path, deal, false);
    let grown = read_events(path).unwrap();
    let (range, board) = crate::mirror::requested_state(&grown, 9).unwrap();
    assert_eq!(range, (0, opening.len()));
    assert_eq!(board.gold, 38);
    let start = grown.find(deal).unwrap();
    assert!(cached_ledger_state(&grown, start, start + deal.len()).is_none());
    assert_eq!(
        cached_ledger_state(&grown, 0, opening.len())
            .unwrap()
            .1
            .gold,
        38
    );
}

#[test]
fn repaired_or_unrelated_rows_cannot_become_receipts() {
    let path = Path::new("/seat/repaired-receipt.jsonl");
    for line in [
        r#"{"kind":"state","turn":5,"minors":3}"#,
        r#"{"kind":"combat","turn":5,"reason":"state"}"#,
        r#"{"kind":"state","kind":"combat","turn":5}"#,
        r#"{"turn":5,"reason":"state"}"#,
    ] {
        append_embedded_events(path, line, true);
        let raw = read_events(path).unwrap();
        let get = || cached_ledger_state(&raw, 0, line.len());
        assert!(get().is_none());
        assert!(read_requested(&raw, (0, line.len()), 5).is_some(), "{line}");
        assert!(get().is_none(), "{line}");
    }
}

#[test]
fn recent_rows_survive_appends_but_never_follow_old_offsets() {
    let path = Path::new("/seat/growing-receipts.jsonl");
    let row = |frame| format!(r#"{{"kind":"state","turn":6,"frame":{frame}}}"#);
    append_embedded_events(path, &row(0), true);
    let first = read_events(path).unwrap();
    let end = row(0).len();
    assert!(cached_ledger_state(&first, 0, end).is_none());
    assert!(read_requested(&first, (0, end), 5).is_none());
    assert!(cached_ledger_state(&first, 0, end).is_none());
    let plan = || state_from_events(path, Some(6)).unwrap();
    assert_eq!(plan().frame, 0);
    append_embedded_events(path, &row(1), false);
    let grown = read_events(path).unwrap();
    assert!(cached_ledger_state(&first, 0, end).is_none());
    assert_eq!(cached_ledger_state(&grown, 0, end).unwrap().1.frame, 0);
    for frame in 1..=4 {
        if frame > 1 {
            append_embedded_events(path, &row(frame), false);
        }
        // Replanning one frame must not evict another.
        assert_eq!(plan().frame, frame);
        assert_eq!(plan().frame, frame);
    }
    let raw = read_events(path).unwrap();
    let rows = line_ranges_containing(&raw, "\"state\"");
    let get = |i: usize| cached_ledger_state(&raw, rows[i].0, rows[i].1);
    assert!(get(0).is_none());
    assert_eq!(get(1).unwrap().1.frame, 1);
    assert_eq!(get(1).unwrap().1.frame, 1);
    assert_eq!(get(4).unwrap().1.frame, 4);
    append_embedded_events(path, &raw.replace(r#""turn":6"#, r#""turn":8"#), true);
    assert!(get(4).is_none());
    let replaced = read_events(path).unwrap();
    assert_eq!(raw.len(), replaced.len());
    assert!(cached_ledger_state(&replaced, rows[4].0, rows[4].1).is_none());
}

#[test]
fn a_complete_replay_keeps_skipped_frames_until_the_next_settlement() {
    let path = Path::new("/seat/skipped-receipts.jsonl");
    let lines = [
        r#"{"kind":"state","turn":4}"#,
        r#"{"kind":"state","turn":5,"run":"x"}"#,
        r#"{"kind":"state","turn":5,"frame":1,"minors":3}"#,
        r#"{"kind":"state","turn":5,"frame":2}"#,
        r#"{"kind":"state","turn":6}"#,
    ];
    append_embedded_events(path, &lines.join("\n"), true);
    let raw = read_events(path).unwrap();
    let rows = line_ranges_containing(&raw, "\"state\"");
    let get = |i: usize| cached_ledger_state(&raw, rows[i].0, rows[i].1);
    let decode = |i: usize| {
        let event = serde_json::from_str(lines[i]).unwrap();
        ledger_state(&raw, rows[i].0, rows[i].1, event)
    };
    assert!(get(0).is_none());
    assert_eq!(state_from_events(path, Some(5)).unwrap().frame, 2);
    assert_eq!(decode(0).unwrap().turn, 4);
    assert!(get(0).is_none());
    assert_eq!(decode(1).unwrap().frame, 0);
    assert!(decode(2).is_err());
    assert!(get(2).is_none());
    assert_eq!(get(3).unwrap().1.frame, 2);
    assert_eq!(state_from_events(path, Some(6)).unwrap().turn, 6);
    assert_eq!(
        get(1).unwrap().0,
        json!({"kind":"state","turn":5,"run":"x"})
    );
    assert!(get(1).is_none());
    assert_eq!(get(3).unwrap().1.frame, 2);
    assert!(get(3).is_none());
}
