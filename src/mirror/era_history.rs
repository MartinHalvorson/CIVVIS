//! When the world era of a board began.
//!
//! The host exports the era and, in its last ten turns, how many are left. It
//! does not say when the era began, and `Game::process_eras` needs that: an era
//! may not end before its minimum length and must end at its maximum. The event
//! log has it, as the first board that reads the era.
use super::{lines_through, StateSnapshot};

#[derive(serde::Deserialize)]
struct Board {
    kind: String,
    turn: u32,
}

/// The turn the era of `state` was first read on, in the event log `raw` whose
/// record of `state` starts at byte `start`. A log that opens inside the era
/// gives its own first turn, which is later than the era's.
pub(super) fn through(raw: &str, start: usize, state: &StateSnapshot) -> Option<u32> {
    let era = state.world_era.filter(|era| *era >= 0)?;
    // The eras are 0 to 8, so no era's number begins another's.
    lines_through(raw, &format!("\"world_era\":{era}"), start + 1)
        .filter_map(|line| serde_json::from_str::<Board>(line).ok())
        .find(|board| board.kind == "state")
        .map(|board| board.turn.min(state.turn))
}

/// The same for a reader that takes a log's boards one by one.
#[derive(Default)]
pub struct EraClock {
    read: Option<(i64, u32)>,
}

impl EraClock {
    /// Give `state` the turn its era was first read on.
    pub fn record_on(&mut self, state: &mut StateSnapshot) {
        let Some(era) = state.world_era.filter(|era| *era >= 0) else {
            return;
        };
        if self.read.is_none_or(|(read, _)| read != era) {
            self.read = Some((era, state.turn));
        }
        state.world_era_since = self.read.map(|(_, since)| since.min(state.turn));
    }
}

#[cfg(test)]
mod tests;
