//! Retire board payloads only after the Workshop has settled their orders.
//!
//! A full board is needed for planning and as evidence on the next turn.
//! Older boards supply a much smaller set of historical observations. Keep
//! those observations in their original order alongside all non-board events.
//! The tile reader already holds an exact merged prefix, including deltas.

use super::{EventsRead, EVENTS_READ, SNAPSHOT_PREFIX};
use crate::shared_sort::SharedSort;
use serde_json::Value;

#[derive(Default)]
pub(super) struct History {
    pending: Vec<Board>,
    through: usize,
}

struct Board {
    start: usize,
    end: usize,
    turn: u32,
    text: String,
}

fn fields(row: &Value, keys: &[&str]) -> Value {
    if !row.is_object() {
        return row.clone();
    }
    Value::Object(
        keys.iter()
            .filter_map(|&key| row.get(key).map(|v| (key.into(), v.clone())))
            .collect(),
    )
}

fn rows(parent: &mut Value, source: &Value, name: &str, project: impl Fn(&Value) -> Value) {
    if let Some(value) = source.get(name) {
        parent[name] = match value.as_array() {
            Some(rows) => Value::Array(rows.iter().map(project).collect()),
            None => value.clone(),
        };
    }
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
    let text = historical_state(&value, &raw[start..end]);
    let state = serde_json::from_value::<super::StateSnapshot>(value)?;
    let turn = state.turn;
    EVENTS_READ.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        if start < read.history.through
            || read
                .history
                .pending
                .last()
                .is_some_and(|last| last.start >= start)
        {
            return;
        }
        if text.len() < end - start {
            read.history.pending.push(Board {
                start,
                end,
                turn,
                text,
            });
        }
    });
    Ok(state)
}

fn historical_state(value: &Value, line: &str) -> String {
    // Era, climate and dedication histories. The declaration ledger uses
    // the turn immediately preceding unit_maintenance_discount.
    let mut kept = fields(
        value,
        &[
            "kind",
            "run",
            "turn",
            "frame",
            "unit_maintenance_discount",
            "world_era",
            "climate",
            "boosted_techs",
            "boosted_civics",
        ],
    );
    // Great Person activation ownership, and construction for dedications.
    rows(&mut kept, value, "cities", |city| {
        let mut entry = fields(city, &["id", "name", "original_owner", "buildings"]);
        rows(&mut entry, city, "districts", |d| {
            fields(d, &["type", "x", "y", "complete"])
        });
        entry
    });
    // A combat preview is interpreted against its preceding rival positions.
    rows(&mut kept, value, "rivals", |rival| {
        let mut entry = fields(rival, &["player", "government"]);
        rows(&mut entry, rival, "units", |u| {
            fields(u, &["x", "y", "class", "combat", "embarked"])
        });
        rows(&mut entry, rival, "cities", |c| fields(c, &["x", "y"]));
        entry
    });
    let mut text = kept.to_string();
    // era_history's lexical filter distinguishes compact exports from spaced
    // relays. Do not make an old relay row newly eligible by re-encoding it.
    if let Some(era) = value["world_era"].as_u64() {
        let key = "\"world_era\":";
        let literal = format!("{key}{era}");
        if !line.contains(&literal) {
            if let Some(at) = text.rfind(&literal) {
                text.insert(at + key.len(), ' ');
            }
        }
    }
    text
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
        self.history.through = shifted(through, &edits);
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
