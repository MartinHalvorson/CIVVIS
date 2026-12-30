//! Retire board payloads only after the Workshop has settled their orders.
//!
//! A full board is needed for planning and as evidence on the next turn.
//! Older boards supply a much smaller set of historical observations. Keep
//! those observations in their original order alongside the other events that
//! are still read ([`SETTLED`] ones are not).
//! The tile reader already holds an exact merged prefix, including deltas.
//!
//! ⚠ A reader of earlier boards has to live with this: the app keeps its log
//! whole, and the planner inside the game does not. Read each board once, while
//! it is new (`climate_history::Kept`), or keep the field in [`Record`].

use super::{json_may_have_value, EventsRead, EVENTS_READ, SNAPSHOT_PREFIX};
use crate::shared_sort::SharedSort;
use serde_json::Value;
mod record;
use record::Record;

/// Rows about the orders of their own turn. Once those are settled nobody reads
/// them again, and they were half of a long game's log.
const SETTLED: [&str; 10] = [
    "host_move",
    "move_noop",
    "orders_peek_wake",
    "orders_dispatch",
    "combat_policy_applied",
    "settlement_loyalty",
    "order_verified",
    "order_failed",
    "turn_verified",
    "preview",
];

/// What the barter ledgers look for in them. A ledger may not have come that far.
const BARTERED: [&str; 2] = ["barter_short", "LUXURY_ANY;"];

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
            let record = serde_json::from_str::<Record>(&raw[start..end]).ok()?;
            let receipt = (record.board() == Some(turn)).then(|| record.receipt())?;
            history.queue(start, end, turn, record);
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
    /// Forget the boards from byte `end` on: they leave the log.
    pub(super) fn forget_from(&mut self, end: usize) {
        self.pending.retain(|board| board.start < end);
        self.decoded.retain(|board| board.range.0 < end);
    }

    fn queue(&mut self, start: usize, end: usize, turn: u32, record: Record) {
        if start >= self.through && self.pending.last().is_none_or(|last| last.start < start) {
            self.pending.push(Board {
                start,
                end,
                turn,
                record,
            });
        }
    }
}

struct Board {
    start: usize,
    end: usize,
    turn: u32,
    record: Record,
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
    let Some(record) = record.filter(|record| record.board() == Some(turn)) else {
        return Ok(state);
    };
    EVENTS_READ.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        read.history.queue(start, end, turn, record);
    });
    Ok(state)
}

#[derive(serde::Deserialize)]
struct Tile<'a> {
    kind: &'a str,
    turn: u32,
}

/// A span of the log and what stands there from now on.
struct Edit {
    start: usize,
    end: usize,
    text: String,
}

/// All positions are at line boundaries except SnapshotPrefix::covered, one
/// byte past a tile line's start. If that line vanished it now ends at its start.
fn shifted(at: usize, edits: &[Edit]) -> usize {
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
    /// Take a whole line out, with its end.
    fn without(&self, (start, end): (usize, usize)) -> Edit {
        let newline = if self.text[end..].starts_with("\r\n") {
            2
        } else {
            1
        };
        Edit {
            start,
            end: end + newline,
            text: String::new(),
        }
    }

    /// Cut the boards of settled turns, up to byte `through`, down to what is
    /// still read of them. `pending` are those among them that were parsed
    /// already. Their cities and boosts are read here for the last time.
    fn cut_boards(&mut self, pending: Vec<Board>, through: usize, oldest: u32) -> Vec<Edit> {
        let boards = self.lines_with("\"state\"");
        let mut pending = pending.into_iter().peekable();
        let mut edits = Vec::new();
        let first = boards.partition_point(|line| line.0 < self.history.through);
        for &(start, end) in &boards[first..] {
            if start >= through {
                break;
            }
            let line = &self.text[start..end];
            let known = pending.next_if(|board| board.start == start);
            let record = known
                .map(|board| board.record)
                .or_else(|| serde_json::from_str::<Record>(line).ok());
            let Some(record) = record else {
                // An unusual shape. It keeps its bytes, and may still say what
                // the one other reader asks of it.
                if let Ok(observation) = serde_json::from_str(line) {
                    self.dedications.history.observe(observation);
                }
                continue;
            };
            if record.board().is_some_and(|turn| turn < oldest) {
                if let Some(text) = record.text(line) {
                    if text.len() < end - start {
                        edits.push(Edit { start, end, text });
                    }
                }
            }
            if let Some(observation) = record.observation() {
                self.dedications.history.observe(observation);
            }
        }
        edits
    }

    /// Take out what no later turn reads, up to byte `through`.
    fn drop_settled(&mut self, through: usize, edits: &mut Vec<Edit>) {
        for kind in SETTLED {
            let kind = format!("\"{kind}\"");
            let lines = self.lines_with(&kind);
            let first = lines.partition_point(|line| line.0 < self.history.through);
            for &line in lines[first..].iter().take_while(|line| line.0 < through) {
                let row = &self.text[line.0..line.1];
                if json_may_have_value(row, "\"kind\"", &kind)
                    && !BARTERED.iter().any(|mark| row.contains(mark))
                {
                    edits.push(self.without(line));
                }
            }
        }
    }

    /// Take out the tiles that the kept snapshot holds: all before `covered`.
    fn drop_merged_tiles(&self, covered: usize, oldest: u32, edits: &mut Vec<Edit>) {
        let Some(tiles) = self.hits.get("\"tiles\"") else {
            return;
        };
        let first = tiles
            .lines
            .partition_point(|line| line.0 < self.history.through);
        for &line in tiles.lines[first..]
            .iter()
            .take_while(|line| line.0 < covered)
        {
            let tile = serde_json::from_str::<Tile>(&self.text[line.0..line.1]);
            if tile.is_ok_and(|tile| tile.kind == "tiles" && tile.turn < oldest) {
                edits.push(self.without(line));
            }
        }
    }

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
        let boards: Vec<_> = self.history.pending.drain(..n).collect();
        let through = boards.last().unwrap().end;
        let mut edits = self.cut_boards(boards, through, oldest);
        self.drop_settled(through, &mut edits);
        SNAPSHOT_PREFIX.with(|cell| {
            let mut slot = cell.borrow_mut();
            let prefix = slot
                .as_mut()
                .filter(|p| p.generation == self.generation && p.path == self.path);
            if let Some(prefix) = &prefix {
                self.drop_merged_tiles(prefix.covered.min(through), oldest, &mut edits);
            }
            edits.sort_by_key_shared(|edit| edit.start);
            edits.dedup_by_key(|edit| edit.start);
            if let Some(prefix) = prefix {
                prefix.covered = shifted(prefix.covered, &edits);
            }
        });
        let Some(start) = edits.first().map(|edit| edit.start) else {
            self.history.through = through;
            self.dedications.seen = through;
            return;
        };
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
        self.dedications.seen = self.history.through;
        // The boards keep their climate, no blow is ever taken out, and the
        // previews that go have been read (`previewed_cards::Kept`).
        self.deaths.seen = shifted(self.deaths.seen, &edits);
        self.climate.seen = shifted(self.climate.seen, &edits);
        self.previews.seen = shifted(self.previews.seen, &edits);
        // Who was really used and who won a competition is known by now, and
        // the cut rows no longer say.
        if let Some(prizes) = &mut self.prizes {
            prizes.seen = shifted(prizes.seen, &edits);
        }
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
