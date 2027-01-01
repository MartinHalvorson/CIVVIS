//! What the rest of the world emitted between two boards, and how high the sea
//! has stood.
//!
//! The climate export carries lifetime totals: the world's CO2 and our own.
//! The host's Favor charge is for a turn's emissions above the average
//! civilization's, so the rivals' share of a turn takes the board before too.
//! Boards are rebuilt from scratch, so it is read back from the event log.
//!
//! The world's total also carries a surcharge for the forest the world has
//! lost, from -20% to +50% (`DeforestationEffects`). It is nobody's emission,
//! so it is taken off before our own share is.
//!
//! The climate's level follows the world's total down when carbon is
//! recaptured. The sea stays where it was and so does the price of a Flood
//! Barrier: 1,600 in `civvis-t12-20261220T220542Z` from turn 197 to 251, while
//! the level fell from 30 to -39. So the board needs the highest level so far.
use super::{line_ranges_containing_rc, StateClimate, StateSnapshot, EVENTS_READ};

#[derive(serde::Deserialize)]
struct Board {
    kind: String,
    turn: u32,
    climate: Option<StateClimate>,
}

/// What the rivals emitted between two climates. The surcharge is on the whole
/// total, so each total is freed of its own: when it goes from 30% to 50% the
/// total leaps, and nobody burned a thing for it.
fn rivals_since(then: &StateClimate, now: &StateClimate) -> Option<f64> {
    let emitted = |climate: &StateClimate| {
        let surcharge = climate.co2_surcharge_pct.or(now.co2_surcharge_pct);
        Some(climate.co2_total? / (1.0 + surcharge.unwrap_or(0.0) / 100.0))
    };
    let world = emitted(now)? - emitted(then)?;
    let ours = now.co2_ours? - then.co2_ours?;
    // Carbon Recapture takes from the total, and a rival that recaptures still
    // emits no less than nothing.
    Some((world - ours).max(0.0)).filter(|value| value.is_finite())
}

/// The highest level that `climate` knows of.
fn peak(climate: &StateClimate) -> i64 {
    climate.level.max(climate.peak_level.unwrap_or(-1))
}

/// Give `state` the rivals' rate since the board of `turn` that read `before`,
/// and the highest level the two know of.
pub fn note_rivals_since(state: &mut StateSnapshot, turn: u32, before: &StateClimate) {
    let Some(turns) = state.turn.checked_sub(turn).filter(|turns| *turns > 0) else {
        return;
    };
    if let Some(climate) = state.climate.as_mut() {
        climate.co2_rivals_per_turn =
            rivals_since(before, climate).map(|emitted| emitted / f64::from(turns));
        climate.peak_level = Some(peak(climate).max(peak(before)));
    }
}

/// The same from an event log, for the board whose record starts at `start`:
/// the last board of an earlier turn that carries a climate.
pub(super) fn note_rivals(raw: &str, start: usize, state: &mut StateSnapshot) {
    if state.climate.is_none() {
        return;
    }
    let ranges = line_ranges_containing_rc(raw, "\"state\"");
    let before = ranges
        .iter()
        .rev()
        .filter(|(at, _)| *at < start)
        .filter_map(|&(at, end)| {
            #[cfg(any(test, all(target_arch = "wasm32", feature = "embedded-orders")))]
            if !super::embedded_history::could_precede(raw, (at, end), state.turn) {
                return None;
            }
            serde_json::from_str::<Board>(&raw[at..end]).ok()
        })
        .find(|board| board.kind == "state" && board.turn < state.turn);
    if let Some((turn, climate)) = before.and_then(|board| Some((board.turn, board.climate?))) {
        note_rivals_since(state, turn, &climate);
    }
    let Some(climate) = state.climate.as_mut() else {
        return;
    };
    // Nothing is above the last rise, and nobody has burned a thing in most
    // games' first hundred turns.
    if peak(climate) >= HIGHEST_RISE || climate.co2_total == Some(0.0) {
        return;
    }
    climate.peak_level = Some(peak(climate)).max(highest_before(raw, start, &ranges));
}

/// The highest level on the boards of a prefix of the kept log.
#[derive(Clone, Default)]
pub(super) struct Kept {
    highest: Option<i64>,
    /// Every board that starts before this byte has been looked at.
    pub(super) seen: usize,
}

/// The highest level on the boards before the one that starts at `start`.
fn highest_before(raw: &str, start: usize, boards: &[(usize, usize)]) -> Option<i64> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let mut fresh = Kept::default();
        let kept = match slot.as_mut().filter(|read| read.is_current_text(raw)) {
            Some(read) => &mut read.climate,
            None => &mut fresh,
        };
        if kept.seen > start {
            *kept = Kept::default();
        }
        let new = boards.partition_point(|&(at, _)| at < kept.seen);
        for &(at, end) in boards[new..].iter().take_while(|board| board.0 < start) {
            kept.highest = kept.highest.max(level_of(&raw[at..end]));
        }
        kept.seen = start;
        kept.highest
    })
}

/// The level of the last sea-level rise: `RANDOM_EVENT_SEA_LEVEL_RISE7` takes
/// 8 climate points.
const HIGHEST_RISE: i64 = 8;

/// The climate level on a board's line, without reading the rest of it: a
/// board is a few hundred kilobytes and a game has some two thousand.
fn level_of(line: &str) -> Option<i64> {
    let climate = &line[memchr::memmem::find(line.as_bytes(), b"\"climate\"")?..];
    let level = &climate[climate.find("\"level\"")? + "\"level\"".len()..];
    let level = level.trim_start_matches([' ', ':']);
    let digits = level
        .find(|sign: char| sign != '-' && !sign.is_ascii_digit())
        .unwrap_or(level.len());
    level[..digits].parse().ok()
}

#[cfg(test)]
mod tests;
