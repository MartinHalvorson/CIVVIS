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

#[cfg(any())]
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

#[cfg(any())]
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
