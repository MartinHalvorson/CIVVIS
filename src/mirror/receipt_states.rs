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
/// boards. Key by the exact row of the current log, including across appends.
pub fn cached_ledger_state(raw: &str, start: usize, end: usize) -> Option<(Value, StateSnapshot)> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let read = slot.as_mut().filter(|r| r.is_current_text(raw))?;
        let rows = &mut read.receipt_states.get_or_insert_default().rows;
        let i = rows.iter().position(|row| row.range == (start, end))?;
        if i + 1 == rows.len() {
            // This opening will also be evidence when the next turn starts.
            let row = &rows[i];
            return Some((row.receipt.clone(), (*row.state).clone()));
        }
        let row = rows.remove(i)?;
        Some((row.receipt, *row.state))
    })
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
        let Some(receipt) = receipt else { return };
        EVENTS_READ.with_borrow_mut(|slot| {
            let Some(recent) = slot
                .as_mut()
                .filter(|r| r.is_current_text(raw))
                .and_then(|r| r.receipt_states.as_mut())
            else {
                return;
            };
            if recent.rows.iter().any(|row| row.range == range) {
                return;
            }
            if recent.rows.len() == LIMIT {
                recent.rows.pop_front();
            }
            recent.rows.push_back(Board {
                range,
                receipt,
                state: Box::new(state.clone()),
            });
        });
    })
    .ok()
    .filter(|s| s.turn == turn)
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
