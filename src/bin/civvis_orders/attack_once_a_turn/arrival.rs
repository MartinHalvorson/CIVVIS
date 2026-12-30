//! The host can cancel a queued city assault before the walk finishes.
//! At Bogotá on turn 87 the Courser arrived with two moves and an attack
//! after `CivvisQueue.refuseRest` had already discarded the ATTACK. The
//! planner chose the same blow again but the first frame had spent its key.

use super::*;
use mirror::StateSnapshot;

type Plot = (i32, i32);

fn enemy_city(state: &StateSnapshot, at: Plot) -> Option<(usize, i64)> {
    state.rivals.iter().filter(|r| r.at_war).find_map(|r| {
        let city = r.cities.iter().find(|c| (c.x, c.y) == at)?;
        Some((r.player, city.id))
    })
}

/// The receipt names the unit and walk, not the strike plot. Require
/// exactly these two orders for this unit, in order.
fn approach(previous: &PendingOrders, (unit, target): StrikeKey, verb: &str) -> Option<Plot> {
    let mut sequence = previous
        .orders
        .iter()
        .filter(|o| o.kind == "unit" && o.subject == Some(unit));
    let walk = sequence.next()?;
    let attack = sequence.next()?;
    let want = walk.pos?;
    if sequence.next().is_some()
        || walk.verb.as_deref() != Some("MOVE_TO")
        || attack.verb.as_deref() != Some(verb)
        || attack.pos != Some(target)
    {
        return None;
    }
    Some(want)
}

fn arrived(
    previous: &PendingOrders,
    now: &StateSnapshot,
    (unit, target): StrikeKey,
) -> Option<(Plot, Plot)> {
    let want = approach(previous, (unit, target), "ATTACK")?;
    if offset_distance(want, target) != 1 {
        return None;
    }
    let was = own_unit(&previous.before, unit)?;
    let origin = (was.x, was.y);
    let here = own_unit(now, unit)?;
    (origin != want
        && (here.x, here.y) == want
        && here.kind == was.kind
        && here.activity.as_deref() == Some("awake")
        && here.queued_dest.is_none()
        && here.moves > 0.0
        && here.attacks_remaining == Some(1)
        && enemy_city(now, target)? == enemy_city(&previous.before, target)?)
    .then_some((origin, want))
}

/// `CivvisControlAgent.lua` emits this immediately before refusing the
/// remaining queue. A move_noop, late arrival or lack of damage alone
/// proves nothing. Bound the receipt to the two consecutive host boards.
fn discarded(
    raw: &str,
    turn: u32,
    unit: i64,
    origin: Plot,
    want: Plot,
    verb: &str,
) -> Option<serde_json::Value> {
    let boards = mirror::line_ranges_containing(raw, "\"state\"");
    let [.., (_, lo), (hi, _)] = boards.as_slice() else {
        return None;
    };
    let mut found = None;
    for line in raw[*lo..*hi].lines().filter(|line| {
        line.contains("\"queue_follow_up_unlanded\"")
            || line.contains("\"strike\"")
            || line.contains("\"combat\"")
    }) {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            return None;
        };
        if event["turn"] != turn {
            continue;
        }
        match event["kind"].as_str() {
            Some("strike") if event["unit"] == unit => return None,
            Some("combat") if event["attacker"]["id"] == unit => return None,
            Some("queue_follow_up_unlanded") if event["unit"] == unit => {
                if found.is_some()
                    || event["next_verb"] != verb
                    || event["origin"] != serde_json::json!(origin)
                    || event["want"] != serde_json::json!(want)
                {
                    return None;
                }
                found = Some(event);
            }
            _ => {}
        }
    }
    found
}

impl Attacks {
    /// Permit the planner to choose again. Never generate a strike here.
    pub(crate) fn release_discarded(
        &mut self,
        previous: &mut PendingOrders,
        now: &StateSnapshot,
        events: &Path,
        canceled: &mut DiscardedOrders,
    ) {
        if self.turn != Some(now.turn)
            || previous.turn != now.turn
            || previous.frame.checked_add(1) != Some(now.frame)
            || previous.before.seat.local_player != now.seat.local_player
        {
            return;
        }
        self.sent.retain(|&key, &mut frame| {
            if frame != previous.frame {
                return true;
            }
            let Some((origin, want)) = arrived(previous, now, key) else {
                return true;
            };
            let (unit, target) = key;
            let Ok(raw) = mirror::read_events(events) else {
                return true;
            };
            if discarded(&raw, now.turn, unit, origin, want, "ATTACK").is_none() {
                return true;
            }
            // Combat proves an attacker and plot for the whole turn. Keep
            // the walk but do not credit a later fight to the canceled tail.
            let Some(i) = previous.orders.iter().position(|o| {
                o.kind == "unit"
                    && o.subject == Some(unit)
                    && o.verb.as_deref() == Some("ATTACK")
                    && o.pos == Some(target)
            }) else {
                return true;
            };
            canceled.record(previous, i);
            false
        });
    }
}

/// On turn 183 a Submarine stopped at (6,33) on the way to (7,31).
/// The host canceled the queued shot. The next plan still called for
/// both rows, but suppressing the repeated walk left a range-two shot
/// from four tiles away. Only reopen a walk the host says has stopped.
fn stopped_short(
    previous: &PendingOrders,
    now: &StateSnapshot,
    unit: i64,
    target: Plot,
    events: &Path,
) -> Option<Plot> {
    let want = approach(previous, (unit, target), "RANGE_ATTACK")?;
    let was = own_unit(&previous.before, unit)?;
    let here = own_unit(now, unit)?;
    let origin = (was.x, was.y);
    let at = (here.x, here.y);
    let range = here.range?;
    if here.kind != was.kind
        || here.activity.as_deref() != Some("awake")
        || here.queued_dest.is_some()
        || here.attacks_remaining != Some(1)
        || here.moves <= 0.0
        || here.moves >= was.moves
        || at == origin
        || at == want
        || offset_distance(at, want) >= offset_distance(origin, want)
        || offset_distance(want, target) > range
        || offset_distance(at, target) <= range
    {
        return None;
    }
    let raw = mirror::read_events(events).ok()?;
    let event = discarded(&raw, now.turn, unit, origin, want, "RANGE_ATTACK")?;
    (event["stalled"] == true
        && event["cannot_land"] == false
        && event["unit_kind"] == here.kind
        && event["activity"] == "awake"
        && event["moves"].as_f64() == Some(here.moves)
        && event["at"] == serde_json::json!(at))
    .then_some(want)
}

impl HostMoveRefusals {
    /// Release the movement key once. The planner must still choose the
    /// approach on the new board. Never send a walk or a shot from here.
    pub(in super::super) fn resume_firing_move(
        &mut self,
        pending: &mut [PendingOrders],
        now: &StateSnapshot,
        events: &Path,
        canceled: &mut DiscardedOrders,
    ) {
        self.stalled_shots.retain(|shot| shot.turn == now.turn);
        let Some((previous, earlier)) = pending.split_last_mut() else {
            return;
        };
        if self.same_turn != Some(now.turn)
            || previous.turn != now.turn
            || previous.frame.checked_add(1) != Some(now.frame)
            || !now.seat.order_queue
            || !host_move_postconditions::same_seat(&previous.before.seat, &now.seat)
        {
            return;
        }
        for i in (0..previous.orders.len()).rev() {
            let shot = &previous.orders[i];
            if shot.kind != "unit" || shot.verb.as_deref() != Some("RANGE_ATTACK") {
                continue;
            }
            let (Some(unit), Some(target)) = (shot.subject, shot.pos) else {
                continue;
            };
            let Some(sent) = self.same_turn_orders.get_mut(&unit) else {
                continue;
            };
            let Some(want) = stopped_short(previous, now, unit, target, events) else {
                continue;
            };
            if earlier.iter().any(|frame| {
                frame.turn == now.turn
                    && frame.orders.iter().any(|o| {
                        o.kind == "unit"
                            && o.subject == Some(unit)
                            && o.verb.as_deref() == Some("MOVE_TO")
                            && o.pos == Some(want)
                    })
            }) {
                continue;
            }
            if sent.remove(&HostUnitOrderKey {
                verb: "MOVE_TO".into(),
                pos: Some(want),
                builder_charges: None,
            }) {
                // A later hit cannot prove the discarded attack fired too.
                canceled.record(previous, i);
                if let Some(ship) = own_unit(now, unit).filter(|u| {
                    u.class
                        .as_deref()
                        .is_some_and(|c| c.starts_with("PROMOTION_CLASS_NAVAL_"))
                }) {
                    self.stalled_shots.push(StalledShot {
                        turn: now.turn,
                        unit,
                        at: (ship.x, ship.y),
                        want,
                        target,
                    });
                }
            }
        }
    }
}
