//! SCRATCH: log lines of a test, kept by game and written on its rows, and the
//! dials a test sets. Never for `main`.
use std::collections::BTreeMap;
use std::sync::Mutex;

static NOTES: Mutex<BTreeMap<u64, Vec<String>>> = Mutex::new(BTreeMap::new());

thread_local! {
    static MINE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keep a line for the game on `seed`.
pub fn note(seed: u64, line: String) {
    // A player's view hides the seed; its game plays on this thread.
    if seed == 0 {
        MINE.with(|mine| mine.borrow_mut().push(line));
        return;
    }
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
            lines.extend(MINE.with(|mine| std::mem::take(&mut *mine.borrow_mut())));
            let on: String = gifts(seed).iter().map(|&g| if g { '1' } else { '0' }).collect();
            let paid = GIVEN.lock().ok().and_then(|mut all| all.remove(&seed)).unwrap_or_default();
            lines.push(format!("GIFTS {on} {paid:?}"));
            for (key, (turns, wars)) in TALLY.lock().ok().and_then(|mut all| all.remove(&seed)).unwrap_or_default() {
                lines.push(format!("WARDIST {key} {turns} {wars}"));
            }
            lines
        })
        .unwrap_or_default()
}

/// A dial that re-rolls draws: 0 where it is not set.
pub fn salt(name: &str) -> u64 {
    let set: u64 = std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    set.wrapping_mul(0xD6E8_FEB8_6659_FD93)
}

static TALLY: Mutex<BTreeMap<u64, BTreeMap<String, (u32, u32)>>> = Mutex::new(BTreeMap::new());

/// Count one rival-turn at peace in band `key`, and whether a war opened on it.
pub fn tally(seed: u64, key: String, war: bool) {
    if let Ok(mut all) = TALLY.lock() {
        let row = all.entry(seed).or_default().entry(key).or_default();
        row.0 += 1;
        row.1 += u32::from(war);
    }
}

/// The gifts of the growth test, each in a quarter of the games.
pub const GIFTS: [&str; 10] = [
    "housing", "amenity", "improve", "food", "settler", "soldier", "district", "building", "walls", "all",
];
static GIVEN: Mutex<BTreeMap<u64, [f64; 10]>> = Mutex::new(BTreeMap::new());

/// Which gifts the game on `seed` pays: none unless `CIVVIS_GIFTS` is set.
pub fn gifts(seed: u64) -> [bool; 10] {
    static ON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let mut out = [false; 10];
    let set = ON.get_or_init(|| std::env::var("CIVVIS_GIFTS").unwrap_or_default());
    // Named gifts are paid in every game.
    if !set.is_empty() && set != "1" {
        for (on, name) in out.iter_mut().zip(GIFTS) {
            *on = set.split('+').any(|named| named == name);
        }
    } else if set == "1" {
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

/// What gift `gift` has paid so far in the game on `seed`.
pub fn paid(seed: u64, gift: usize) -> f64 {
    GIVEN.lock().ok().and_then(|all| all.get(&seed).map(|row| row[gift])).unwrap_or(0.0)
}

/// `CIVVIS_WAVE`: f = Feudalism as soon as it opens, s = Serfdom while Builders are wanted.
pub fn wave(part: char) -> bool {
    static ON: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ON.get_or_init(|| std::env::var("CIVVIS_WAVE").unwrap_or_default()).contains(part)
}

/// `CIVVIS_LUX=spare:gold:percent`: twice in six turns our seat asks for a Luxury it lacks
/// while a city holds fewer than `spare` Amenities over its need.
pub fn lux() -> Option<(i64, f64, u64)> {
    static ON: std::sync::OnceLock<Option<(i64, f64, u64)>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_LUX").ok()?;
        let mut bits = word.split(':');
        Some((bits.next()?.parse().ok()?, bits.next()?.parse().ok()?, bits.next()?.parse().ok()?))
    })
}

/// `CIVVIS_HIDE=turn[:tiles]`: no major meets the measured seat before that raw
/// turn; with `tiles`, save where one of its units or cities stands that near
/// one of ours: the meetings we did not cause.
pub fn hide() -> (u32, i32) {
    static ON: std::sync::OnceLock<(u32, i32)> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let word = std::env::var("CIVVIS_HIDE").unwrap_or_default();
        let mut bits = word.split(':');
        let mut next = || bits.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        (next(), next() as i32)
    })
}

/// `CIVVIS_WARSET=tiles`: a war stops only the Settlers of the cities with an
/// enemy soldier in sight that near, not the empire's.
pub fn warset() -> Option<i32> {
    static ON: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("CIVVIS_WARSET").ok().and_then(|v| v.parse().ok()).filter(|&v| v > 0))
}

/// `CIVVIS_PAY=1`: the city pays for its improvements what a Builder's charge costs.
pub fn pays() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("CIVVIS_PAY").is_some())
}
