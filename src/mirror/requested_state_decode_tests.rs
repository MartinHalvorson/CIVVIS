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

    fn cached(&self, turn: u32) -> bool {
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
#[cfg(not(target_arch = "wasm32"))]
fn a_deal_after_a_cached_opening_is_neither_a_board_nor_a_receipt_for_it() {
    // Frame zero alone cannot distinguish the opening from a non-board.
    let opening = r#"{"kind":"state","turn":9,"frame":0,"gold":38}"#;
    let log = Log::new(&format!("{opening}\n"));
    let raw = read_events(&log.0).unwrap();
    assert!(cached_ledger_state(&raw, 0, opening.len()).is_none());
    assert_eq!(state_from_events(&log.0, Some(9)).unwrap().gold, 38);
    let (_, cached) = cached_ledger_state(&raw, 0, opening.len()).unwrap();
    assert_eq!(cached.gold, 38);

    log.append("{\"kind\":\"deal_session\",\"turn\":9,\"state\":\"open\"}\n");
    let grown = read_events(&log.0).unwrap();
    let (range, board) = requested_state(&grown, 9).unwrap();
    assert_eq!(range, (0, opening.len()));
    assert_eq!(board.gold, 38);
    assert!(cached_ledger_state(&grown, raw.len(), grown.len() - 1).is_none());
    assert_eq!(
        cached_ledger_state(&grown, 0, opening.len())
            .unwrap()
            .1
            .gold,
        38
    );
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
    assert!(log.cached(7));
    let older = state_from_events(&log.0, Some(6)).unwrap();
    assert_eq!((older.turn, older.gold), (6, 6));
    assert!(
        log.cached(7),
        "a different turn does not consume the selection"
    );
    let decoded = state_from_events(&log.0, Some(7)).unwrap();
    assert!(!log.cached(7), "the full board is moved out, not cloned");
    assert_eq!((decoded.turn, decoded.frame, decoded.gold), (7, 1, 17));
    assert_eq!(decoded.seat.civ, "CIVILIZATION_MAYA");
    let newest = state_from_events(&log.0, None).unwrap();
    assert_eq!((newest.turn, newest.gold), (8, 80));
}

#[test]
fn an_append_or_file_replacement_after_tile_read_cannot_reuse_the_old_board() {
    let log = Log::new("{\"kind\":\"state\",\"turn\":7,\"frame\":0,\"gold\":10}\n");
    snapshot_from_events_at(&log.0, Some(7)).unwrap();
    assert!(log.cached(7));
    log.append("{\"kind\":\"state\",\"turn\":7,\"frame\":1,\"gold\":20}\n");
    let appended = state_from_events(&log.0, Some(7)).unwrap();
    assert_eq!((appended.frame, appended.gold), (1, 20));
    assert!(!log.cached(7));

    snapshot_from_events_at(&log.0, Some(7)).unwrap();
    assert!(log.cached(7));
    let text = fs::read_to_string(&log.0).unwrap();
    let replaced = text.replace("\"gold\":20", "\"gold\":90");
    assert_eq!(replaced.len(), text.len());
    fs::write(&log.0, replaced).unwrap();
    let same_size = state_from_events(&log.0, Some(7)).unwrap();
    assert_eq!((same_size.frame, same_size.gold), (1, 90));
}
