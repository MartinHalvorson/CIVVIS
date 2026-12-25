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
    let mut lines = NOTES.lock().ok().and_then(|mut notes| notes.remove(&seed)).unwrap_or_default();
    let paid = PAID.lock().ok().and_then(|mut all| all.remove(&seed));
    let owed = OWED.lock().ok().and_then(|mut all| all.remove(&seed));
    if let Some(paid) = paid.filter(|_| owed.is_some()) {
        lines.push(format!("FVP {paid:.0}"));
    }
    lines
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

type Debt = (usize, f64, u32);
static OWED: Mutex<BTreeMap<u64, Vec<Debt>>> = Mutex::new(BTreeMap::new());
static PAID: Mutex<BTreeMap<u64, f64>> = Mutex::new(BTreeMap::new());

/// What buyers of the game on `seed` owe our seat a turn, and until when.
pub fn debts(seed: u64) -> Vec<Debt> {
    OWED.lock().ok().and_then(|all| all.get(&seed).cloned()).unwrap_or_default()
}

pub fn owe(seed: u64, debt: Debt) {
    if let Ok(mut all) = OWED.lock() {
        all.entry(seed).or_default().push(debt);
    }
}

pub fn paid(seed: u64, gold: f64) {
    if let Ok(mut all) = PAID.lock() {
        *all.entry(seed).or_default() += gold;
    }
}
