//! An attack whose fight nobody could see is not a failed attack.
//!
//! The host reports a fight (`Events.CombatVisBegin`/`CombatVisEnd`, the
//! ledger's `combat`) only when it draws it for the person at the screen. The
//! seat of a computer player in Single Player fights out of that person's
//! sight, so its attacks land and leave no `combat` record, and each one was
//! graded `attacker_unproven`. Three of those in a row and the refusal memory
//! (`HostOrderRefusals`) held the same attack back for ten turns, which is
//! what a siege is: one unit, one target plot, turn after turn.
//!
//! A Single Player rival marks the strike itself. It knows what it sent
//! even in a stationary siege and has no need to read the person's screen.
//! For older journals keep the original clue from movement callbacks.
//!
//! Over the 125 computer seats logged on 2026-12-24, 1,497 attacks were graded
//! `attacker_unproven`. All of them fell on a turn the same seat's own moves
//! were reported out of view, 1,487 had been sent to the host (`strike`), and
//! 120 later shots were held back for it. The seat a person watches never
//! reports one of its own moves out of view: 0 of 43,204 over 20 games.

use super::{
    at_war_with, foreign_city_at, foreign_units_by_owner, host_move_postconditions::same_seat,
    own_unit, Readback,
};
use civvis::mirror::{StateSnapshot, StateUnit};
use serde_json::Value;

fn says(event: &Value, key: &str, want: i64) -> bool {
    event.get(key).and_then(Value::as_i64) == Some(want)
}

/// A move without a positive sight report. In older journals the host
/// supplied the flag from the view of the person at the screen.
pub(super) fn is_unseen_move(event: &Value) -> bool {
    event.get("kind").and_then(Value::as_str) == Some("host_move")
        && event.get("locally_visible").and_then(Value::as_bool) == Some(false)
}

/// Whether `event` is the first sign that this seat plays its turn out of
/// view. One a turn is all `could_have_landed` reads; a turn has dozens.
pub(super) fn first_sign(evidence: &[Value], event: &Value) -> bool {
    is_unseen_move(event)
        && !evidence
            .iter()
            .any(|kept| is_unseen_move(kept) && kept.get("turn") == event.get("turn"))
}

/// An issued strike with evidence of damage may have landed without
/// a combat animation. This excuses a missing report, never a refusal.
pub(super) fn could_have_landed(check: &Readback<'_>, unit: i64, harmed: bool) -> bool {
    let Some((x, y)) = check.order.pos else {
        return false;
    };
    let (turn, verb, evidence) = (check.turn, check.verb(), check.evidence);
    if !harmed && !matches!(verb, "ATTACK" | "RANGE_ATTACK") {
        return false;
    }
    let this_turn = |event: &&Value| says(event, "turn", i64::from(turn));
    let unseen = evidence.iter().filter(this_turn).any(is_unseen_move);
    evidence.iter().filter(this_turn).any(|event| {
        event.get("kind").and_then(Value::as_str) == Some("strike")
            && event.get("verb").and_then(Value::as_str) == Some(verb)
            && says(event, "unit", unit)
            && says(event, "x", i64::from(x))
            && says(event, "y", i64::from(y))
            && (unseen || event.get("solo_rival").and_then(Value::as_bool) == Some(true))
    }) && (harmed || intermediate_damage(check, unit, (x, y)))
}

/// Island Plates, turn 52. A Guru went from 100 HP to 68 and back to
/// 100 before the next turn. The Apostle spent its attack and lost 20 HP.
/// The next frame of the same turn saw both losses. Without a combat
/// event the blow remains unproven, so leave it out of the refusal count.
fn intermediate_damage(check: &Readback<'_>, unit: i64, pos: (i32, i32)) -> bool {
    let before = check.before;
    let mut frames = check.later.states.iter().filter(|s| {
        s.turn == check.turn
            && s.frame.saturating_sub(before.frame) == 1
            && s.seat.local_player == before.seat.local_player
    });
    let Some(next) = frames.next() else {
        return false;
    };
    let (Some(was), Some(now)) = (own_unit(before, unit), own_unit(next, unit)) else {
        return false;
    };
    if was.kind != now.kind || was.attacks_remaining != Some(1) || now.attacks_remaining != Some(0)
    {
        return false;
    }
    if check.verb() == "RANGE_ATTACK" {
        return frames.next().is_none()
            && before.turn == check.turn
            && check.after.turn.checked_sub(1) == Some(check.turn)
            && check.after.frame == 0
            && same_seat(&before.seat, &next.seat)
            && same_seat(&before.seat, &check.after.seat)
            && before.seat.local_player >= 0
            && unit > 0
            && !was.kind.is_empty()
            && (was.x, was.y) == (now.x, now.y)
            && was.hp > 0.0
            && now.hp == was.hp
            && lone_shot(check, unit, pos)
            && recovered_target(check, next, pos);
    }
    if !(now.hp > 0.0 && now.hp < was.hp) {
        return false;
    }
    // Rival unit ids are local to their owner. Losing sight of a unit,
    // or seeing a different unit on its tile, says nothing about damage.
    for rival in &before.rivals {
        for target in rival.units.iter().filter(|u| (u.x, u.y) == pos) {
            let Some(owner) = next.rivals.iter().find(|r| r.player == rival.player) else {
                continue;
            };
            if owner.units.iter().any(|u| {
                u.id == target.id
                    && u.kind == target.kind
                    && (u.x, u.y) == pos
                    && u.hp > 0.0
                    && u.hp < target.hp
            }) {
                return true;
            }
        }
    }
    false
}

/// Ranged shots leave the shooter unharmed. Require a single matching
/// request and no competing order for this shooter or this target.
pub(super) fn lone_shot(check: &Readback<'_>, unit: i64, pos: (i32, i32)) -> bool {
    let mut orders = check
        .later
        .same_turn_orders
        .iter()
        .filter(|o| match o.kind.as_str() {
            "unit" => o.subject == Some(unit) || o.pos == Some(pos),
            "city_strike" | "district_strike" | "encampment_strike" | "wmd_strike" => {
                o.pos == Some(pos)
            }
            _ => false,
        });
    orders.next() == Some(check.order)
        && orders.next().is_none()
        && !check.events("order_refused").any(|e| e["unit"] == unit)
        && check
            .events("strike")
            .filter(|e| e["unit"] == unit || (e["x"] == pos.0 && e["y"] == pos.1))
            .count()
            == 1
}

fn sole_defender(state: &StateSnapshot, pos: (i32, i32)) -> Option<(i64, &StateUnit)> {
    let mut present = foreign_units_by_owner(state).filter(|(_, u)| (u.x, u.y) == pos);
    let (owner, unit) = present.next()?;
    (present.next().is_none()
        && owner != i64::from(state.seat.local_player)
        && at_war_with(state, owner) == Some(true)
        && foreign_city_at(state, pos).is_none())
    .then_some((owner, unit))
}

/// A Crossbowman hit Rome's Heavy Chariot at (13, 11) for 42 HP on
/// turn 70. Rome promoted it before the next board, masking the loss.
fn recovered_target(check: &Readback<'_>, next: &StateSnapshot, pos: (i32, i32)) -> bool {
    let Some((owner, target)) = sole_defender(check.before, pos) else {
        return false;
    };
    let hp = |s| {
        let (player, u) = sole_defender(s, pos)?;
        (player == owner && u.id == target.id && u.kind == target.kind).then_some(u.hp)
    };
    target.id > 0
        && !target.kind.is_empty()
        && hp(next).is_some_and(|health| health > 0.0 && health < target.hp)
        && hp(check.after).is_some_and(|health| health >= target.hp)
}
