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
//! Over the 125 computer seats logged on 2026-12-24, 1,497 attacks were graded
//! `attacker_unproven`. All of them fell on a turn the same seat's own moves
//! were reported out of view, 1,487 had been sent to the host (`strike`), and
//! 120 later shots were held back for it. The seat a person watches never
//! reports one of its own moves out of view: 0 of 43,204 over 20 games.

use super::{own_unit, Readback};
use serde_json::Value;

fn says(event: &Value, key: &str, want: i64) -> bool {
    event.get(key).and_then(Value::as_i64) == Some(want)
}

/// One of this seat's own moves that the host did not show
/// (`Events.UnitMoved`'s `locallyVisible`, on the ledger's `host_move`).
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

/// The attack went to the host on a turn whose fights this seat could not
/// see. A missing `combat` record then says nothing about it.
pub(super) fn could_have_landed(check: &Readback<'_>, unit: i64, harmed: bool) -> bool {
    let Some((x, y)) = check.order.pos else {
        return false;
    };
    let (turn, verb, evidence) = (check.turn, check.verb(), check.evidence);
    if !harmed && verb != "ATTACK" {
        return false;
    }
    let this_turn = |event: &&Value| says(event, "turn", i64::from(turn));
    evidence.iter().filter(this_turn).any(is_unseen_move)
        && evidence.iter().filter(this_turn).any(|event| {
            event.get("kind").and_then(Value::as_str) == Some("strike")
                && event.get("verb").and_then(Value::as_str) == Some(verb)
                && says(event, "unit", unit)
                && says(event, "x", i64::from(x))
                && says(event, "y", i64::from(y))
        })
        && (harmed || traded_damage(check, unit, (x, y)))
}

/// Island Plates, turn 52. A Guru went from 100 HP to 68 and back to
/// 100 before the next turn. The Apostle spent its attack and lost 20 HP.
/// The next frame of the same turn saw both losses. Without a combat
/// event the blow remains unproven, so leave it out of the refusal count.
fn traded_damage(check: &Readback<'_>, unit: i64, pos: (i32, i32)) -> bool {
    let before = check.before;
    let Some(next) = check.later.states.iter().find(|s| {
        s.turn == check.turn
            && s.frame.saturating_sub(before.frame) == 1
            && s.seat.local_player == before.seat.local_player
    }) else {
        return false;
    };
    let (Some(was), Some(now)) = (own_unit(before, unit), own_unit(next, unit)) else {
        return false;
    };
    if was.kind != now.kind
        || was.attacks_remaining != Some(1)
        || now.attacks_remaining != Some(0)
        || !(now.hp > 0.0 && now.hp < was.hp)
    {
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
