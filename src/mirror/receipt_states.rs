//! The native verifier settles orders against the previous turn and the
//! current opening. Reuse boards the planner has already decoded, before
//! it attaches the newest seat, observed deaths, memory or schema warnings.
//! The complete log remains authoritative on a miss.

use super::{StateSnapshot, EVENTS_READ};
use serde_json::Value;
use std::collections::VecDeque;

#[cfg(test)]
mod tests;

// An opening and a few combat frames. A long fight falls back to the log
// for its earliest boards instead of retaining a turn of unbounded size.
const LIMIT: usize = 4;

#[derive(Default)]
pub(super) struct Recent {
    rows: VecDeque<Board>,
}

struct Board {
    range: (usize, usize),
    receipt: Value,
    state: Box<StateSnapshot>,
}

/// Only a reader that asks for verification evidence opts in to retaining
/// boards. Do not keep a handle on the log that would force a copy on append.
fn with_recent<T>(raw: &str, use_rows: impl FnOnce(&mut VecDeque<Board>) -> T) -> Option<T> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let read = slot.as_mut().filter(|r| r.is_current_text(raw))?;
        Some(use_rows(
            &mut read.receipt_states.get_or_insert_default().rows,
        ))
    })
}

/// Look up the exact row of the current log, including across appends.
pub fn cached_ledger_state(raw: &str, start: usize, end: usize) -> Option<(Value, StateSnapshot)> {
    with_recent(raw, |rows| {
        let i = rows.iter().position(|row| row.range == (start, end))?;
        if rows[i].state.turn == rows.back()?.state.turn {
            // Today's exports will also be evidence tomorrow.
            let row = &rows[i];
            return Some((row.receipt.clone(), (*row.state).clone()));
        }
        let row = rows.remove(i)?;
        Some((row.receipt, *row.state))
    })?
}

/// In a complete recording the planner sees only the last frame of each
/// turn. Keep intervening frames of that turn in any spare slots when the
/// ledger decodes them. Older frames are already in their final settlement.
pub fn ledger_state(
    raw: &str,
    start: usize,
    end: usize,
    value: Value,
) -> serde_json::Result<StateSnapshot> {
    let header = with_recent(raw, |rows| {
        if rows.len() == LIMIT {
            return None;
        }
        receipt(&value, rows.back()?.state.turn)
    })
    .flatten();
    let state = serde_json::from_value(value)?;
    if let Some(header) = header {
        remember(raw, (start, end), header, &state);
    }
    Ok(state)
}

pub(super) fn read_requested(raw: &str, range: (usize, usize), turn: u32) -> Option<StateSnapshot> {
    let line = &raw[range.0..range.1];
    let retain = EVENTS_READ.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|r| r.receipt_states.is_some() && r.is_current_text(raw))
    });
    if !retain {
        return super::state_from_json(line).ok().filter(|s| s.turn == turn);
    }

    let value: Value = serde_json::from_str(line).ok()?;
    let receipt = receipt(&value, turn);
    super::state_from_value(line, value, |state| {
        if let Some(receipt) = receipt {
            remember(raw, range, receipt, state);
        }
    })
    .ok()
    .filter(|s| s.turn == turn)
}

fn remember(raw: &str, range: (usize, usize), receipt: Value, state: &StateSnapshot) {
    with_recent(raw, |rows| {
        if rows.iter().any(|row| row.range == range) {
            return;
        }
        if rows.len() == LIMIT {
            rows.pop_front();
        }
        rows.push_back(Board {
            range,
            receipt,
            state: Box::new(state.clone()),
        });
    });
}

/// A planner candidate can merely name "state". Require the ledger's
/// event kind and integer turn and keep the fields ArrivalLog reads.
fn receipt(value: &Value, turn: u32) -> Option<Value> {
    if value["kind"] != "state" || value["turn"].as_u64()? != u64::from(turn) {
        return None;
    }
    let fields = ["ctx", "kind", "run", "turn", "frame"]
        .into_iter()
        .filter_map(|key| Some((key.to_string(), value.get(key)?.clone())));
    Some(Value::Object(fields.collect()))
}
