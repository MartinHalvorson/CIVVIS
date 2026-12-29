//! Retain an observed MOVE_TO endpoint even when the final board has lost it.
//!
//! A native state is a positive postcondition, not an operation acknowledgement
//! or proof of which queued request caused it. This extends the verifier's
//! existing final-position evidence to intermediate frames and local native
//! movement callbacks from the same turn.

use super::{own_unit, IssuedOrder, OrderCheck, PendingOrders, Verdict};
use civvis::mirror::{Seat, StateSnapshot};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[path = "host_move_postconditions/owned_walk.rs"]
mod owned_walk;

pub(super) fn same_seat(a: &Seat, b: &Seat) -> bool {
    a.local_player == b.local_player
        && a.players == b.players
        && a.civ == b.civ
        && a.leader == b.leader
}

pub(super) fn observed_endpoint(
    pending: &PendingOrders,
    order: &IssuedOrder,
    states: &[StateSnapshot],
) -> bool {
    if order.kind != "unit" || !matches!(order.verb.as_deref(), Some("MOVE_TO" | "CAPTURE")) {
        return false;
    }
    let (Some(id), Some(want)) = (order.subject, order.pos) else {
        return false;
    };
    if own_unit(&pending.before, id).is_none() {
        return false;
    }
    let seat = &pending.before.seat;
    states.iter().any(|state| {
        state.turn == pending.turn
            && state.frame > pending.frame
            // Native unit ids are player-local. Readers attach each state's
            // preceding seat event; never borrow a matching id from a new seat.
            && same_seat(&state.seat, seat)
            && own_unit(state, id).is_some_and(|unit| (unit.x, unit.y) == want)
    })
}

pub(super) const ARRIVAL_KINDS: &[&str] = &["orders_peek_wake", "orders_dispatch", "host_move"];

type Endpoint = (u32, i64, (i32, i32));
type RaidTile = (usize, u32, (i32, i32));

struct Wake {
    seat: Seat,
    generation: usize,
    line: usize,
}

struct Arrival {
    kind: String,
    generation: usize,
    line: usize,
}

/// A small index of native callbacks, shared by live settlement and audit.
/// Positions can disappear before either path sees another complete board.
#[derive(Default)]
pub(super) struct ArrivalLog {
    run: Option<String>,
    generation: usize,
    line: usize,
    wakes: BTreeMap<(u32, u32), Wake>,
    /// A reply may arrive before the first orders poll.
    state_frames: BTreeMap<(u32, u32), Wake>,
    owned: owned_walk::Steps,
    arrivals: BTreeMap<Endpoint, Vec<Arrival>>,
    /// Same locally-visible `host_move` steps indexed by `(turn, unit, from)`
    /// so lateral progress still verifies when a later step crosses a callback gap.
    departures: BTreeMap<Endpoint, Vec<Arrival>>,
    refusals: BTreeMap<Endpoint, Vec<(usize, usize)>>,
    /// First reported pillage on a tile in this seat generation and turn,
    /// with its frame and log position for a visible delta. A repeat cannot
    /// turn damage that predated the move into evidence of our raid.
    pillaged: BTreeMap<RaidTile, (u32, usize)>,
    refused_raids: BTreeSet<(usize, u32, i64)>,
}

impl ArrivalLog {
    pub(super) fn note_seat(&mut self, event: &Value) {
        self.generation += 1;
        self.run = agent_run(event).map(str::to_owned);
    }

    pub(super) fn note(&mut self, event: &Value, kind: &str, seat: Option<&Seat>) {
        if !matches!(
            kind,
            "state"
                | "orders_peek_wake"
                | "orders_dispatch"
                | "host_move"
                | "move_capped"
                | "spreader_escaped"
                | "move_refused"
                | "order_refused"
                | "tiles"
                | "strike"
        ) {
            return;
        }
        let Some(seat) = seat.filter(|seat| seat.local_player >= 0 && seat.players >= 2) else {
            return;
        };
        if !agent_run(event).is_some_and(|run| Some(run) == self.run.as_deref()) {
            return;
        }
        let Some(turn) = value_u32(event, "turn") else {
            return;
        };
        self.line += 1;
        if kind == "tiles" {
            let frame = value_u32(event, "frame").unwrap_or(0);
            for plot in event["plots"].as_array().into_iter().flatten() {
                if plot["p"] == true {
                    if let Some(at) = xy(plot, "x", "y") {
                        let visible_change = plot["vis"] == true && event["delta"] == true;
                        self.pillaged
                            .entry((self.generation, turn, at))
                            .or_insert((if visible_change { frame } else { 0 }, self.line));
                    }
                }
            }
            return;
        }
        if kind == "order_refused" && event["verb"] == "PILLAGE" {
            if let Some(unit) = event["unit"].as_i64().or_else(|| event["subject"].as_i64()) {
                self.refused_raids.insert((self.generation, turn, unit));
            }
            return;
        }
        if kind == "state" {
            let frame = value_u32(event, "frame").unwrap_or(0);
            self.state_frames
                .entry((turn, frame))
                .or_insert_with(|| Wake {
                    seat: seat.clone(),
                    generation: self.generation,
                    line: self.line,
                });
            return;
        }
        if matches!(kind, "orders_peek_wake" | "orders_dispatch") {
            if let Some(frame) = value_u32(event, "frame") {
                // A scheduled Solo poll can deliver a plan without a peek.
                // This dates the response, not the arrival. Require a fresh
                // answer for the same computer seat and observed board.
                if kind == "orders_dispatch"
                    && (!seat.computer
                        || value_u32(event, "seen").unwrap_or(0) == 0
                        || !self.state_frames.get(&(turn, frame)).is_some_and(|board| {
                            board.generation == self.generation && same_seat(&board.seat, seat)
                        }))
                {
                    return;
                }
                self.wakes.entry((turn, frame)).or_insert_with(|| Wake {
                    seat: seat.clone(),
                    generation: self.generation,
                    line: self.line,
                });
            }
            return;
        }
        let has_turn_boundary = self
            .wakes
            .range((turn, 0)..=(turn, u32::MAX))
            .next()
            .is_some()
            || self
                .state_frames
                .range((turn, 0)..=(turn, u32::MAX))
                .next()
                .is_some();
        if !has_turn_boundary {
            return;
        }
        if seat.computer {
            self.owned.note(event, kind, turn, self.line);
        }
        if kind == "strike" {
            return;
        }
        let (Some(unit), Some(dest)) = (
            event.get("unit").and_then(Value::as_i64),
            xy(event, "x", "y"),
        ) else {
            return;
        };
        let key = (turn, unit, dest);
        if kind == "host_move" {
            // The native ledger only emits a local unit's callback. Require a
            // visible change of tile, not a repeated or incomplete position.
            let Some(unit_kind) = event.get("unit_kind").and_then(Value::as_str) else {
                return;
            };
            let Some(from) = xy(event, "from_x", "from_y").filter(|&from| from != dest) else {
                return;
            };
            if event.get("locally_visible").and_then(Value::as_bool) != Some(true)
                || !recordable_unit(unit_kind)
            {
                return;
            }
            self.arrivals.entry(key).or_default().push(Arrival {
                kind: unit_kind.to_owned(),
                generation: self.generation,
                line: self.line,
            });
            self.departures
                .entry((turn, unit, from))
                .or_default()
                .push(Arrival {
                    kind: unit_kind.to_owned(),
                    generation: self.generation,
                    line: self.line,
                });
        } else if kind == "move_refused"
            || matches!(
                event.get("verb").and_then(Value::as_str),
                Some("MOVE_TO" | "CAPTURE")
            )
        {
            self.refusals
                .entry(key)
                .or_default()
                .push((self.generation, self.line));
        }
    }

    pub(super) fn reached(
        &self,
        pending: &PendingOrders,
        order: &IssuedOrder,
        same_turn_orders: &[IssuedOrder],
    ) -> bool {
        self.reached_before(pending, order, same_turn_orders, None)
    }

    fn reached_before(
        &self,
        pending: &PendingOrders,
        order: &IssuedOrder,
        same_turn_orders: &[IssuedOrder],
        pillage_line: Option<usize>,
    ) -> bool {
        if order.kind != "unit" || !matches!(order.verb.as_deref(), Some("MOVE_TO" | "CAPTURE")) {
            return false;
        }
        let (Some(id), Some(want)) = (order.subject, order.pos) else {
            return false;
        };
        let key = (pending.turn, id, want);
        let (Some(arrivals), Some(wake), Some(unit)) = (
            self.arrivals.get(&key),
            self.wakes.get(&(pending.turn, pending.frame)),
            own_unit(&pending.before, id),
        ) else {
            return false;
        };
        if !same_seat(&wake.seat, &pending.before.seat) || (unit.x, unit.y) == want {
            return false;
        }
        if !eligible_unit(&unit.kind)
            && !eligible_civilian_with_work(&unit.kind, id, same_turn_orders)
        {
            return false;
        }
        // Do not let one callback account for multiple requests of the same
        // verb for this unit. Only a witnessed raid identifies a particular
        // stop on a longer route. Even then the stop must be unique.
        if same_turn_orders
            .iter()
            .filter(|other| {
                other.subject == Some(id)
                    && other.kind == "unit"
                    && other.verb == order.verb
                    && (pillage_line.is_none() || other.pos == order.pos)
            })
            .take(2)
            .count()
            != 1
        {
            return false;
        }
        arrivals.iter().any(|arrival| {
            arrival.generation == wake.generation
                && arrival.line > wake.line
                && pillage_line.is_none_or(|line| arrival.line < line)
                && arrival.kind == unit.kind
                && !self.refusals.get(&key).is_some_and(|refusals| {
                    refusals.iter().any(|&(generation, line)| {
                        generation == wake.generation && wake.line < line && line < arrival.line
                    })
                })
        })
    }

    /// The two Ironclads on t146 of civvis-t12-20261224T191127Z moved
    /// onto Fishing Boats, pillaged and sailed on before the next board.
    /// Only credit the move immediately preceding this unit's one raid.
    /// Require its own arrival after the wake and a later visible change
    /// at that stop. A different ship, the final port or a stale tile
    /// cannot supply this evidence.
    pub(super) fn credit_raids(
        &self,
        pending: &PendingOrders,
        same_turn_orders: &[IssuedOrder],
        checks: &mut [OrderCheck],
    ) {
        if self.pillaged.is_empty() {
            return;
        }
        let Some(wake) = self.wakes.get(&(pending.turn, pending.frame)) else {
            return;
        };
        for (i, raid) in pending.orders.iter().enumerate() {
            if raid.kind != "unit" || raid.verb.as_deref() != Some("PILLAGE") {
                continue;
            }
            let Some(id) = raid.subject else { continue };
            if self
                .refused_raids
                .contains(&(wake.generation, pending.turn, id))
                || same_turn_orders
                    .iter()
                    .filter(|order| {
                        order.kind == "unit" && order.subject == Some(id) && order.verb == raid.verb
                    })
                    .take(2)
                    .count()
                    != 1
            {
                continue;
            }
            let Some(j) = pending.orders[..i]
                .iter()
                .rposition(|order| order.kind == "unit" && order.subject == Some(id))
            else {
                continue;
            };
            let step = &pending.orders[j];
            let Some(at) = step.pos.filter(|_| step.verb.as_deref() == Some("MOVE_TO")) else {
                continue;
            };
            let Some(&(frame, line)) = self.pillaged.get(&(wake.generation, pending.turn, at))
            else {
                continue;
            };
            // One change cannot verify two ships' raids at the same stop.
            if same_turn_orders.iter().any(|other| {
                other.kind == "unit"
                    && other.subject != Some(id)
                    && other.verb == step.verb
                    && other.pos == Some(at)
            }) {
                continue;
            }
            if frame > pending.frame
                && self.reached_before(pending, step, same_turn_orders, Some(line))
            {
                checks[j].verdict = Verdict::Verified;
                checks[i].verdict = Verdict::Verified;
            }
        }
    }

    /// Whether locally-visible `host_move` callbacks after this frame's wake
    /// moved the unit to a different tile `after_pos != before_pos` without an
    /// explicit refusal on this leg. Distinguishes genuine lateral-detour
    /// movement around obstacles/rivers/units (at equal hex distance to `want`)
    /// from zero-movement standstills and bounce-backs (`after_pos == before_pos`).
    pub(super) fn progressed(
        &self,
        pending: &PendingOrders,
        order: &IssuedOrder,
        after: &StateSnapshot,
        same_turn_orders: &[IssuedOrder],
    ) -> bool {
        if order.kind != "unit" || order.verb.as_deref() != Some("MOVE_TO") {
            return false;
        }
        let (Some(id), Some(want)) = (order.subject, order.pos) else {
            return false;
        };
        let (Some(was), Some(now), Some(wake)) = (
            own_unit(&pending.before, id),
            own_unit(after, id),
            self.wakes
                .get(&(pending.turn, pending.frame))
                .or_else(|| self.state_frames.get(&(pending.turn, pending.frame))),
        ) else {
            return false;
        };
        let origin = (was.x, was.y);
        let dest = (now.x, now.y);
        if !same_seat(&wake.seat, &pending.before.seat) || dest == origin {
            return false;
        }
        // Do not credit a failed MOVE_TO if another same-turn combat/swap order
        // targeted the final tile `dest` and could have moved the unit there.
        if same_turn_orders.iter().any(|other| {
            other.kind == "unit"
                && other.subject == Some(id)
                && other.pos == Some(dest)
                && matches!(other.verb.as_deref(), Some("ATTACK" | "CAPTURE" | "SWAP"))
        }) {
            return false;
        }
        let refusal_key = (pending.turn, id, want);
        let valid_step = |step: &Arrival| {
            step.generation == wake.generation
                && step.line > wake.line
                && step.kind == was.kind
                && !self.refusals.get(&refusal_key).is_some_and(|refusals| {
                    refusals.iter().any(|&(generation, line)| {
                        generation == wake.generation && wake.line < line && line < step.line
                    })
                })
        };
        let arrived_at_dest = self
            .arrivals
            .get(&(pending.turn, id, dest))
            .is_some_and(|steps| steps.iter().any(valid_step));
        let departed_origin = self
            .departures
            .get(&(pending.turn, id, origin))
            .is_some_and(|steps| steps.iter().any(valid_step));
        arrived_at_dest || departed_origin
    }
}

fn recordable_unit(kind: &str) -> bool {
    !kind.is_empty() && !matches!(kind, "UNIT_TRADER" | "UNIT_SPY")
}

fn eligible_unit(kind: &str) -> bool {
    // Autonomous trade routes and host-retargeted civilian orders need their
    // own attribution. They still use the ordinary snapshot verifier.
    recordable_unit(kind) && !matches!(kind, "UNIT_BUILDER" | "UNIT_SETTLER")
}

/// A Builder or Settler whose same-turn batch pairs its `MOVE_TO` with an
/// explicit non-automated consuming work order (`IMPROVE:*`, `REMOVE_FEATURE`,
/// `HARVEST_RESOURCE`, `PLANT_FOREST`, `CLEAR_CONTAMINATION`, `EXCAVATE`,
/// `DESIGNATE_PARK`, `FOUND_CITY`) can disappear before the next frame because
/// the work order consumed its last charge. Accept its exact locally-visible
/// `host_move` onto `want` while keeping standalone Builder/Settler moves and
/// `IMPROVE_AUTOMATED` under the stricter snapshot check.
fn eligible_civilian_with_work(kind: &str, unit_id: i64, same_turn_orders: &[IssuedOrder]) -> bool {
    if !matches!(kind, "UNIT_BUILDER" | "UNIT_SETTLER") {
        return false;
    }
    let mut has_work = false;
    for other in same_turn_orders {
        if other.subject != Some(unit_id) || other.kind != "unit" {
            continue;
        }
        let Some(verb) = other.verb.as_deref() else {
            continue;
        };
        if verb == "IMPROVE_AUTOMATED" {
            return false;
        }
        if (kind == "UNIT_BUILDER"
            && (verb.starts_with("IMPROVE:")
                || matches!(
                    verb,
                    "REMOVE_FEATURE"
                        | "HARVEST_RESOURCE"
                        | "PLANT_FOREST"
                        | "CLEAR_CONTAMINATION"
                        | "EXCAVATE"
                        | "DESIGNATE_PARK"
                )))
            || (kind == "UNIT_SETTLER" && verb == "FOUND_CITY")
        {
            has_work = true;
        }
    }
    has_work
}

fn agent_run(event: &Value) -> Option<&str> {
    if event.get("ctx")?.as_str()? != "agent" {
        return None;
    }
    event.get("run")?.as_str().filter(|run| !run.is_empty())
}

fn value_u32(event: &Value, key: &str) -> Option<u32> {
    event.get(key)?.as_u64()?.try_into().ok()
}

fn xy(event: &Value, x: &str, y: &str) -> Option<(i32, i32)> {
    let coord = |key| -> Option<i32> { value_u32(event, key)?.try_into().ok() };
    Some((coord(x)?, coord(y)?))
}

#[cfg(test)]
#[path = "host_move_postconditions/tests.rs"]
mod tests;
