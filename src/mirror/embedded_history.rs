//! Retire board payloads only after the Workshop has settled their orders.
//!
//! A full board is needed for planning and as evidence on the next turn.
//! Older boards supply a much smaller set of historical observations. Keep
//! those observations in their original order alongside all non-board events.
//! The tile reader already holds an exact merged prefix, including deltas.

use super::{EventsRead, EVENTS_READ, SNAPSHOT_PREFIX};
use crate::shared_sort::SharedSort;
use serde_json::Value;
mod record;
use record::Record;

#[derive(Default)]
pub(super) struct History {
    pending: Vec<Board>,
    through: usize,
    decoded: std::collections::VecDeque<Decoded>,
}

struct Decoded {
    range: (usize, usize),
    state: Box<super::StateSnapshot>,
    // The current opening is evidence on two consecutive turns.
    receipt: Option<Value>,
}

/// Keep the exported frame before seat identity, memory and menu carry-over
/// are attached. Receipt checks need this raw board, not the planning board.
pub(super) fn remember(raw: &str, range: (usize, usize), state: &super::StateSnapshot) {
    EVENTS_READ.with_borrow_mut(|slot| {
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        let recent = &mut read.history.decoded;
        if recent.back().is_some_and(|last| last.range == range) {
            return;
        }
        if recent.len() == 8 {
            recent.pop_front();
        }
        recent.push_back(Decoded {
            range,
            state: Box::new(state.clone()),
            receipt: None,
        });
    });
}

/// A replan can revisit several boards of the current turn. The climate
/// reader needs an earlier turn. Both decoders require the same u32 turn,
/// so a cached turn can rule a row out, never establish that it is valid.
#[cfg(any(test, feature = "embedded-orders"))]
pub(super) fn could_precede(raw: &str, range: (usize, usize), turn: u32) -> bool {
    EVENTS_READ.with_borrow(|slot| {
        let Some(read) = slot.as_ref().filter(|r| r.is_current_text(raw)) else {
            return true;
        };
        !read
            .history
            .decoded
            .iter()
            .any(|row| row.range == range && row.state.turn >= turn)
    })
}

/// Reuse a recently decoded state when settling a turn. Missing or unusual
/// rows use the existing general-purpose decoder unchanged.
pub fn embedded_cached_state(
    raw: &str,
    start: usize,
    end: usize,
) -> Option<(Value, super::StateSnapshot)> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let read = slot.as_mut().filter(|r| r.is_current_text(raw))?;
        let history = &mut read.history;
        let i = history
            .decoded
            .iter()
            .position(|s| s.range == (start, end))?;
        let turn = history.decoded[i].state.turn;
        let receipt = if let Some(receipt) = &history.decoded[i].receipt {
            receipt.clone()
        } else {
            let line = &raw[start..end];
            let record = serde_json::from_str::<Record>(line).ok()?;
            let (receipt, text) = record.evidence(line, turn)?;
            history.queue(start, end, turn, text);
            receipt
        };
        // Older boards leave the cache on their way into the receipt list.
        // Today's opening frame must still be available tomorrow.
        let state = if i + 1 == history.decoded.len() {
            history.decoded[i].receipt = Some(receipt.clone());
            (*history.decoded[i].state).clone()
        } else {
            *history.decoded.remove(i)?.state
        };
        Some((receipt, state))
    })
}

impl History {
    fn queue(&mut self, start: usize, end: usize, turn: u32, text: String) {
        if start >= self.through
            && self.pending.last().is_none_or(|last| last.start < start)
            && text.len() < end - start
        {
            self.pending.push(Board {
                start,
                end,
                turn,
                text,
            });
        }
    }
}

struct Board {
    start: usize,
    end: usize,
    turn: u32,
    text: String,
}

/// Reuse the value the receipt reader has already parsed. Save a projection
/// only when the full board has decoded successfully. The host still settles
/// orders against that full board and keeps it until its turn has passed.
pub fn embedded_ledger_state(
    raw: &str,
    start: usize,
    end: usize,
    value: Value,
) -> serde_json::Result<super::StateSnapshot> {
    let record = <Record as serde::Deserialize>::deserialize(&value).ok();
    let state = serde_json::from_value::<super::StateSnapshot>(value)?;
    let turn = state.turn;
    // A row with an unusual shape can always keep its original bytes.
    let Some((_, text)) = record.and_then(|r| r.evidence(&raw[start..end], turn)) else {
        return Ok(state);
    };
    EVENTS_READ.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        read.history.queue(start, end, turn, text);
    });
    Ok(state)
}

#[derive(serde::Deserialize)]
struct Tile<'a> {
    kind: &'a str,
    turn: u32,
}

/// All positions are at line boundaries except SnapshotPrefix::covered, one
/// byte past a tile line's start. If that line vanished it now ends at its start.
fn shifted(at: usize, edits: &[Board]) -> usize {
    let mut removed = 0;
    for edit in edits {
        if at <= edit.start {
            break;
        }
        if at < edit.end {
            return edit.start - removed;
        }
        removed += edit.end - edit.start - edit.text.len();
    }
    at - removed
}

impl EventsRead {
    fn retire(&mut self, oldest: u32, ledgers: &mut [&mut u64]) {
        let n = self
            .history
            .pending
            .iter()
            .take_while(|b| b.turn < oldest)
            .count();
        if n == 0 {
            return;
        }
        let mut edits: Vec<_> = self.history.pending.drain(..n).collect();
        let through = edits.last().unwrap().end;
        SNAPSHOT_PREFIX.with(|cell| {
            let mut slot = cell.borrow_mut();
            let Some(prefix) = slot
                .as_mut()
                .filter(|p| p.generation == self.generation && p.path == self.path)
            else {
                return;
            };
            if let Some(tiles) = self.hits.get("\"tiles\"") {
                let first = tiles.lines.partition_point(|r| r.0 < self.history.through);
                for &(start, end) in &tiles.lines[first..] {
                    if start >= prefix.covered.min(through) {
                        break;
                    }
                    let Ok(tile) = serde_json::from_str::<Tile>(&self.text[start..end]) else {
                        continue;
                    };
                    if tile.kind == "tiles" && tile.turn < oldest {
                        let newline = if self.text[end..].starts_with("\r\n") {
                            2
                        } else {
                            1
                        };
                        edits.push(Board {
                            start,
                            end: end + newline,
                            turn: tile.turn,
                            text: String::new(),
                        });
                    }
                }
                edits.sort_by_key_shared(|edit| edit.start);
            }
            prefix.covered = shifted(prefix.covered, &edits);
        });
        let start = edits[0].start;
        let mut suffix = String::with_capacity(shifted(self.text.len(), &edits) - start);
        let mut at = start;
        for edit in &edits {
            suffix.push_str(&self.text[at..edit.start]);
            suffix.push_str(&edit.text);
            at = edit.end;
        }
        suffix.push_str(&self.text[at..]);
        let text = std::rc::Rc::make_mut(&mut self.text);
        text.truncate(start);
        text.push_str(&suffix);

        // Readers can be dormant for several turns. Translate each cursor,
        // including a cursor midway through the retired turn, independently.
        for cursor in ledgers {
            **cursor = shifted(**cursor as usize, &edits) as u64;
        }
        for board in &mut self.history.pending {
            board.start = shifted(board.start, &edits);
            board.end = shifted(board.end, &edits);
        }
        self.history.decoded.retain_mut(|cached| {
            if cached.state.turn < oldest {
                return false;
            }
            cached.range.0 = shifted(cached.range.0, &edits);
            cached.range.1 = shifted(cached.range.1, &edits);
            true
        });
        self.history.through = shifted(through, &edits);
        // The boards keep their climate, and no blow is ever taken out.
        self.deaths.seen = shifted(self.deaths.seen, &edits);
        self.climate.seen = shifted(self.climate.seen, &edits);
        // Who was really used is known by now, and the cut rows no longer say.
        if let Some(people) = &mut self.people {
            people.read.rows = shifted(people.read.rows, &edits);
            people.read.states = shifted(people.read.states, &edits);
        }
        self.requested_state = None;
        self.turn_hints.retain(|k, _| k.0 < start);
        self.combat_hints.retain(|k, _| k.0 < start);
        for hit in self.hits.values_mut() {
            if hit.scanned > start {
                hit.scanned = start;
                let keep = hit.lines.partition_point(|r| r.0 < start);
                std::rc::Rc::make_mut(&mut hit.lines).truncate(keep);
            }
        }
        self.recent.replace_suffix(text, start);
    }
}

/// Retain the current turn and every frame that could still answer a pending order.
pub fn compact_embedded_history(oldest: u32, ledgers: &mut [&mut u64]) {
    EVENTS_READ.with(|cell| {
        if let Some(read) = cell.borrow_mut().as_mut() {
            read.retire(oldest, ledgers);
        }
    });
}

#[cfg(test)]
mod tests;
