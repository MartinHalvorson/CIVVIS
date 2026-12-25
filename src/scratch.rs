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
        .map(|mut notes| {
            // Lines a player's view wrote: it hides the seed.
            let mut lines = notes.remove(&seed).unwrap_or_default();
            lines.extend(notes.remove(&0).unwrap_or_default());
            let on: String = gifts(seed).iter().map(|&g| if g { '1' } else { '0' }).collect();
            let paid = GIVEN.lock().ok().and_then(|mut all| all.remove(&seed)).unwrap_or_default();
            lines.push(format!("GIFTS {on} {paid:?}"));
            lines
        })
        .unwrap_or_default()
}

/// A dial that re-rolls draws: 0 where it is not set.
pub fn salt(name: &str) -> u64 {
    let set: u64 = std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    set.wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

/// The gifts of the growth test, each in a quarter of the games.
pub const GIFTS: [&str; 10] = [
    "housing", "amenity", "improve", "food", "settler", "soldier", "district", "building", "walls", "all",
];
static GIVEN: Mutex<BTreeMap<u64, [f64; 10]>> = Mutex::new(BTreeMap::new());

/// Which gifts the game on `seed` pays: none unless `CIVVIS_GIFTS` is set.
pub fn gifts(seed: u64) -> [bool; 10] {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let mut out = [false; 10];
    if *ON.get_or_init(|| std::env::var_os("CIVVIS_GIFTS").is_some()) {
        for (i, on) in out.iter_mut().enumerate() {
            let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93);
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *on = (x ^ (x >> 31)) % 4 == 0;
        }
    }
    out
}

/// Count what a gift paid.
pub fn given(seed: u64, gift: usize, amount: f64) {
    if let Ok(mut all) = GIVEN.lock() {
        all.entry(seed).or_default()[gift] += amount;
    }
}
