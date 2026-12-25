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
    NOTES.lock().ok().and_then(|mut notes| notes.remove(&seed)).unwrap_or_default()
}

/// `CIVVIS_FAVOR=from:until:reserve:lot`: our seat sells Favor to a rival at peace.
pub fn favor() -> Option<(u32, u32, f64, f64)> {
    static SET: std::sync::OnceLock<Option<(u32, u32, f64, f64)>> = std::sync::OnceLock::new();
    *SET.get_or_init(|| {
        let set = std::env::var("CIVVIS_FAVOR").ok()?;
        let v: Vec<f64> = set.split(':').map(|x| x.parse().expect("CIVVIS_FAVOR")).collect();
        Some((v[0] as u32, v[1] as u32, v[2], v[3]))
    })
}
