//! Compare the two belligerents with the rest of a private practice
//! table after simultaneous resolution. The players never see this record.
use super::{record, Game, N};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct History {
    pub events: Vec<Value>,
    since: BTreeMap<usize, u32>,
}

impl History {
    pub fn after(&mut self, g: &Game, turn: u32, seat: usize) {
        // Keep a single standings snapshot if several wars change at once.
        let mut changes = Vec::new();
        for other in 0..N {
            if other == seat {
                continue;
            }
            let alive = g.players[seat].alive && g.players[other].alive;
            let (started, event) = if alive && g.is_at_war(seat, other) {
                let began = *self.since.entry(other).or_insert(turn);
                let event = match turn - began {
                    0 => "started",
                    5 | 10 => "review",
                    _ => continue,
                };
                (began, event)
            } else if let Some(began) = self.since.remove(&other) {
                (began, if alive { "ended" } else { "eliminated" })
            } else {
                continue;
            };
            let losses = g.units_lost_to_seat(seat, other);
            let kills = g.units_lost_to_seat(other, seat);
            changes.push(json!({"rival":other,"event":event,"started":started,
                "elapsed":turn-started,"losses_total":losses,"kills_total":kills}));
        }
        if !changes.is_empty() {
            self.events
                .push(json!({"changes":changes,"after":record::field(g,turn)}));
        }
    }
}
