//! A computer player can see its own march even off the human's screen.
//! The script filters UnitMoved by owner before logging it. An isolated
//! callback still proves nothing. Require every ordered step in order,
//! bracketed by two boards that agree on the unit and both endpoints.

use super::{
    eligible_unit, own_unit, same_seat, xy, ArrivalLog, OrderCheck, PendingOrders, StateSnapshot,
    Verdict,
};
use serde_json::Value;
use std::collections::BTreeMap;

type Plot = (i32, i32);

struct Leg {
    kind: String,
    from: Plot,
    to: Plot,
}

impl Leg {
    fn read(event: &Value, kind: &str) -> Option<Self> {
        if kind != "host_move"
            || event["state_change"] != false
            || !event["locally_visible"].is_boolean()
        {
            return None;
        }
        Some(Self {
            kind: event["unit_kind"].as_str()?.to_owned(),
            from: xy(event, "from_x", "from_y")?,
            to: xy(event, "x", "y")?,
        })
    }
}

type Trace = Vec<(usize, Option<Leg>)>;

#[derive(Default)]
pub(super) struct Steps {
    // A refusal or incomplete callback interrupts the walk.
    by_unit: BTreeMap<(u32, i64), Trace>,
}

impl Steps {
    pub(super) fn note(&mut self, event: &Value, kind: &str, turn: u32, line: usize) {
        if let Some(id) = event["unit"].as_i64() {
            self.by_unit
                .entry((turn, id))
                .or_default()
                .push((line, Leg::read(event, kind)));
        }
    }
}

impl ArrivalLog {
    pub(in super::super) fn credit_walks(
        &self,
        frame: &PendingOrders,
        states: &[StateSnapshot],
        checks: &mut [OrderCheck],
    ) {
        if !frame.before.seat.computer || self.owned.by_unit.is_empty() {
            return;
        }
        for check in checks {
            let order = &check.order;
            if order.kind != "unit" || order.verb.as_deref() != Some("MOVE_TO") {
                continue;
            }
            let Verdict::Failed(why) = &check.verdict else {
                continue;
            };
            if matches!(
                why.as_str(),
                "did_not_move" | "moved_away" | "unit_gone" | "superseded_by_move"
            ) && order
                .subject
                .is_some_and(|id| self.followed_route(frame, states, id).is_some())
            {
                check.verdict = Verdict::Verified;
            }
        }
    }

    fn followed_route(
        &self,
        frame: &PendingOrders,
        states: &[StateSnapshot],
        id: i64,
    ) -> Option<()> {
        let start = (frame.turn, frame.frame);
        let steps = self.owned.by_unit.get(&(frame.turn, id))?;
        if steps.len() < 2 {
            return None;
        }
        let mut boards = self.state_frames.range(start..);
        let (&key, first) = boards.next()?;
        let (&end, last) = boards.next()?;
        if key != start
            || first.generation != last.generation
            || !(end == (frame.turn, frame.frame.checked_add(1)?)
                || end == (frame.turn.checked_add(1)?, 0))
        {
            return None;
        }
        let next = states.iter().find(|s| (s.turn, s.frame) == end)?;
        for seat in [&first.seat, &last.seat, &next.seat] {
            if !seat.computer || !same_seat(&frame.before.seat, seat) {
                return None;
            }
        }
        let unit = own_unit(&frame.before, id)?;
        let now = own_unit(next, id)?;
        if !eligible_unit(&unit.kind) || unit.kind != now.kind {
            return None;
        }
        let mut moves = steps
            .iter()
            .filter(|(line, _)| first.line < *line && *line < last.line);
        let mut at = (unit.x, unit.y);
        let mut visited = vec![at];
        for order in &frame.orders {
            if order.kind != "unit" || order.subject != Some(id) {
                continue;
            }
            let leg = moves.next()?.1.as_ref()?;
            if order.verb.as_deref() != Some("MOVE_TO")
                || order.pos != Some(leg.to)
                || leg.from != at
                || leg.kind != unit.kind
                || visited.contains(&leg.to)
            {
                return None;
            }
            at = leg.to;
            visited.push(at);
        }
        (visited.len() >= 3 && moves.next().is_none() && at == (now.x, now.y)).then_some(())
    }
}

#[cfg(test)]
#[path = "owned_walk/tests.rs"]
mod tests;
