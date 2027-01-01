//! The tile and typed-state readers can share only an exact requested log.

use super::*;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_LOG: AtomicUsize = AtomicUsize::new(0);

struct Log(PathBuf);

impl Log {
    fn new(lines: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "civvis-requested-state-decode-{}-{}.jsonl",
            std::process::id(),
            NEXT_LOG.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&path, lines).unwrap();
        Self(path)
    }

    fn append(&self, rows: &str) {
        fs::OpenOptions::new()
            .append(true)
            .open(&self.0)
            .unwrap()
            .write_all(rows.as_bytes())
            .unwrap();
    }

    fn cached(&self, turn: Option<u32>) -> bool {
        EVENTS_READ.with(|cell| {
            let read = cell.borrow();
            read.as_ref().is_some_and(|read| {
                read.path == self.0 && read.has_requested_state(&read.text, turn)
            })
        })
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn a_deal_session_cannot_replace_the_earlier_board() {
    // In a completed recording, turn 76 of civvis-t12-20261221T010720Z
    // ends with a withdrawal check after the second replan.
    let log = Log::new(concat!(
        "{\"kind\":\"state\",\"turn\":76,\"frame\":2,\"gold\":81}\n",
        "{\"kind\":\"deal_session\",\"turn\":76,\"state\":{\"incoming\":2}}\n",
        "{\"kind\":\"note\",\"turn\":77,\"nested\":{\"kind\":\"state\"}}\n",
        "{\"turn\":78,\"why\":\"state\"}\n",
    ));
    for turn in [Some(76), None] {
        let raw = read_events(&log.0).unwrap();
        assert_eq!(latest_state_range(&raw, turn).unwrap().1, (76, 2));
        assert_eq!(latest_state_range_scan(&raw, turn).unwrap().1, (76, 2));
        let board = state_from_events(&log.0, turn).unwrap();
        assert_eq!((board.turn, board.frame, board.gold), (76, 2, 81));
        assert_eq!(state_value_from_events(&log.0, turn).unwrap()["gold"], 81);
    }
    for turn in [77, 78] {
        assert!(state_from_events(&log.0, Some(turn)).is_none());
    }
    // The top-level key follows the decoder's last-key-wins rule.
    log.append(concat!(
        "{\"kind\":\"note\",\"kind\":\"state\",\"turn\":79,\"gold\":44}\n",
        "{\"kind\":\"state\",\"kind\":\"note\",\"turn\":79,\"gold\":45}\n",
    ));
    assert_eq!(state_from_events(&log.0, Some(79)).unwrap().gold, 44);
    assert_eq!(state_from_events(&log.0, None).unwrap().gold, 44);
}

#[test]
fn the_tile_reader_leaves_the_last_valid_typed_board_for_the_state_reader() {
    let log = Log::new(concat!(
        "{\"kind\":\"state\",\"turn\":6,\"gold\":6}\n",
        "{\"kind\":\"state\",\"turn\":7,\"frame\":4,\"gold\":16}\n",
        "{\"kind\":\"state\",\"turn\":8,\"gold\":80}\n",
        "{\"kind\":\"state\",\"turn\":8,\"turn\":7,\"frame\":1,\"gold\":17}\n",
        "{\"kind\":\"state\",\"turn\":7,\"frame\":2,\"units\":\"broken\"}\n",
        "{\"kind\":\"seat\",\"civ\":\"CIVILIZATION_MAYA\"}\n",
    ));
    snapshot_from_events_at(&log.0, Some(7)).unwrap();
    assert!(log.cached(Some(7)));
    let older = state_from_events(&log.0, Some(6)).unwrap();
    assert_eq!((older.turn, older.gold), (6, 6));
    assert!(
        log.cached(Some(7)),
        "a different turn does not consume the selection"
    );
    let decoded = state_from_events(&log.0, Some(7)).unwrap();
    assert!(
        !log.cached(Some(7)),
        "the full board is moved out, not cloned"
    );
    assert_eq!((decoded.turn, decoded.frame, decoded.gold), (7, 1, 17));
    assert_eq!(decoded.seat.civ, "CIVILIZATION_MAYA");
    let newest = state_from_events(&log.0, None).unwrap();
    assert_eq!((newest.turn, newest.gold), (8, 80));
}

#[test]
fn the_latest_board_is_shared_only_between_matching_requests() {
    let log = Log::new(concat!(
        "{\"kind\":\"state\",\"turn\":8,\"gold\":80}\n",
        "{\"kind\":\"state\",\"turn\":8,\"frame\":1,\"gold\":81}\n",
        "{\"kind\":\"state\",\"turn\":7,\"gold\":70}\n",
    ));
    snapshot_from_events_at(&log.0, None).unwrap();
    assert!(log.cached(None));
    assert!(!log.cached(Some(8)));
    assert_eq!(state_from_events(&log.0, Some(7)).unwrap().gold, 70);
    assert!(log.cached(None));
    let latest = state_from_events(&log.0, None).unwrap();
    assert_eq!((latest.turn, latest.frame, latest.gold), (8, 1, 81));
    assert!(!log.cached(None));

    snapshot_from_events_at(&log.0, Some(7)).unwrap();
    assert_eq!(state_from_events(&log.0, None).unwrap().gold, 81);
    assert!(log.cached(Some(7)));
}

#[test]
fn an_append_or_file_replacement_after_tile_read_cannot_reuse_the_old_board() {
    for turn in [Some(7), None] {
        let log = Log::new("{\"kind\":\"state\",\"turn\":7,\"frame\":0,\"gold\":10}\n");
        snapshot_from_events_at(&log.0, turn).unwrap();
        assert!(log.cached(turn));
        log.append("{\"kind\":\"state\",\"turn\":7,\"frame\":1,\"gold\":20}\n");
        let appended = state_from_events(&log.0, turn).unwrap();
        assert_eq!((appended.frame, appended.gold), (1, 20));
        assert!(!log.cached(turn));

        snapshot_from_events_at(&log.0, turn).unwrap();
        assert!(log.cached(turn));
        let text = fs::read_to_string(&log.0).unwrap();
        let replaced = text.replace("\"gold\":20", "\"gold\":90");
        assert_eq!(replaced.len(), text.len());
        fs::write(&log.0, replaced).unwrap();
        let same_size = state_from_events(&log.0, turn).unwrap();
        assert_eq!((same_size.frame, same_size.gold), (1, 90));
    }
}

#[test]
fn the_raw_viewer_can_share_a_proven_winner_without_consuming_the_board() {
    let log = Log::new(concat!(
        "{\"kind\":\"state\",\"turn\":6,\"extra\":true}\n",
        "{\"kind\":\"state\",\"turn\":6,\"extra\":42}\n",
        "{\"kind\":\"state\",\"turn\":5}\n",
        "{\"kind\":\"seat\",\"local_player\":2}\n",
    ));
    snapshot_from_events_at(&log.0, None).unwrap();
    let raw = read_events(&log.0).unwrap();
    assert_eq!(proven_state_value(&raw).unwrap()["extra"], 42);
    let value = state_value_from_events(&log.0, None).unwrap();
    assert_eq!(value["extra"], 42);
    assert_eq!(value["seat"]["local_player"], 2);
    assert!(log.cached(None));
    assert_eq!(state_from_events(&log.0, None).unwrap().turn, 6);
    assert!(proven_state_value(&raw).is_none());

    snapshot_from_events_at(&log.0, None).unwrap();
    log.append("{\"kind\":\"state\",\"turn\":7,\"extra\":43}\n");
    let next = read_events(&log.0).unwrap();
    assert!(proven_state_value(&next).is_none());
    assert_eq!(state_value_from_events(&log.0, None).unwrap()["extra"], 43);
}

#[test]
fn raw_selection_can_disagree_with_the_latest_playable_board() {
    for row in [
        r#"{"kind":"state","turn":7,"units":3}"#,
        r#"{"kind":"state","turn":4,"inner":{"turn":99}}"#,
        r#"{"kind":"state","turn":4294967297}"#,
        r#"{"kind":"state","turn":7,"cities":false}"#,
        r#"{"kind":"state","tur\u006e":7}"#,
    ] {
        let text = format!("{{\"kind\":\"state\",\"turn\":6}}\n{row}\n");
        let log = Log::new(&text);
        snapshot_from_events_at(&log.0, None).unwrap();
        assert!(log.cached(None));
        let raw = read_events(&log.0).unwrap();
        assert!(proven_state_value(&raw).is_none(), "{row}");
        assert_eq!(
            state_value_from_events(&log.0, None),
            state_value_scan(&text, None),
            "{row}"
        );
        assert_eq!(
            state_from_events(&log.0, None).unwrap().turn,
            latest_state_range_scan(&text, None).unwrap().1 .0
        );
    }
}
