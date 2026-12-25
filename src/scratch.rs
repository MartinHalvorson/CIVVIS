//! SCRATCH: log lines of a test, kept by game and written on its rows, and the
//! dials a test sets. Never for `main`.
use std::collections::BTreeMap;
use std::sync::Mutex;

static NOTES: Mutex<BTreeMap<u64, Vec<String>>> = Mutex::new(BTreeMap::new());

/// Keep a line for the game on `seed`.
pub fn note(seed: u64, line: String) {
    if let Ok(mut notes) = NOTES.lock() {
        notes.entry(seed).or_default().push(line);
    }
}

/// The lines of the game on `seed`, once.
pub fn take(seed: u64) -> Vec<String> {
    NOTES
        .lock()
        .ok()
        .and_then(|mut notes| notes.remove(&seed))
        .unwrap_or_default()
}
