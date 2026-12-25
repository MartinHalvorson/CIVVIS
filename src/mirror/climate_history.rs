//! What the rest of the world emitted between two boards.
//!
//! The climate export carries lifetime totals: the world's CO2 and our own.
//! The host's Favor charge is for a turn's emissions above the average
//! civilization's, so the rivals' share of a turn takes the board before too.
//! Boards are rebuilt from scratch, so it is read back from the event log.
//!
//! The world's total also carries a surcharge for the forest the world has
//! lost, from -20% to +50% (`DeforestationEffects`). It is nobody's emission,
//! so it is taken off before our own share is.
use super::{line_ranges_containing_rc, StateClimate, StateSnapshot};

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

/// Give `state` the rivals' rate since the board of `turn` that read `before`.
pub fn note_rivals_since(state: &mut StateSnapshot, turn: u32, before: &StateClimate) {
    let Some(turns) = state.turn.checked_sub(turn).filter(|turns| *turns > 0) else {
        return;
    };
    if let Some(climate) = state.climate.as_mut() {
        climate.co2_rivals_per_turn =
            rivals_since(before, climate).map(|emitted| emitted / f64::from(turns));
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
        .filter_map(|&(at, end)| serde_json::from_str::<Board>(&raw[at..end]).ok())
        .find(|board| board.kind == "state" && board.turn < state.turn);
    if let Some((turn, climate)) = before.and_then(|board| Some((board.turn, board.climate?))) {
        note_rivals_since(state, turn, &climate);
    }
}

#[cfg(test)]
mod tests;
