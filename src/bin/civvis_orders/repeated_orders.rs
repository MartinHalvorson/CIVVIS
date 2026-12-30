//! What a later frame of one host turn does not send again.
//!
//! These come last of all, after every writer and every other filter, so each
//! memory holds exactly what the reply carries. With its gene off a filter
//! reads nothing and keeps nothing. The rules and the records behind them are
//! in `asks_once_a_turn`, `attack_once_a_turn`,
//! `purchases_and_founds_once_a_turn` and `advanced/fortify_waits_a_turn.rs`.

use super::*;

/// Drop from `orders` what the host has had this turn or cannot take, and say
/// in `note` what went.
pub(super) fn drop_repeated_orders(
    ai: &civvis::ai::AdvancedAi,
    state: &mirror::StateSnapshot,
    refusals: &mut HostMoveRefusals,
    orders: &mut Vec<Order>,
    note: &mut Vec<String>,
) {
    let mut dropped = |label: &str, what: Vec<String>, separator: &str| {
        if !what.is_empty() {
            note.push(format!("{label}={} [{}]", what.len(), what.join(separator)));
        }
    };
    if ai.asks_go_once_a_turn_enabled() {
        let asks = refusals.asks.keep_once(orders, state.turn);
        dropped("asks_sent_this_turn", asks, "; ");
    }
    let fortify_waits_opening_short = ai.fortify_waits_a_turn_enabled();
    let units = drop_fortify_after_a_move(
        state,
        &refusals.same_turn_moved_units,
        fortify_waits_opening_short,
        orders,
    );
    dropped("fortify_after_move_dropped", units, ", ");
    if ai.attack_goes_once_a_turn_enabled() {
        let mut targets = Vec::new();
        if state.frame > 0 && state.seat.no_barbarians == Some(true) && !state.hostiles.is_empty() {
            for order in orders.iter() {
                if order.kind == "unit" && order.verb.as_deref() == Some("ATTACK") {
                    if let Some(pos) = order.pos {
                        targets.push(pos);
                    }
                }
            }
        }
        let attacks = refusals
            .attacks
            .keep_once(orders, state.turn, state.frame, |unit| {
                state
                    .units
                    .iter()
                    .find(|own| own.id == unit)
                    .and_then(|own| own.attacks_remaining)
            });
        if !attacks.is_empty() && !targets.is_empty() {
            let held = hold_civilians_behind_missing_attacks(state, targets, orders);
            dropped("civilian_waits_for_clear", held, ", ");
        }
        dropped("attack_sent_this_turn", attacks, "; ");
    }
    if ai.purchases_and_founds_go_once_a_turn_enabled() {
        let spent = refusals
            .purchases_and_founds
            .drop_spent_settlers(orders, state);
        dropped("settler_already_founded", spent, "; ");
        let (purchases, founds) = refusals.purchases_and_founds.keep(orders, state);
        dropped("purchase_on_unpaid_board", purchases, "; ");
        dropped("found_sent_this_turn", founds, "; ");
    }
}

/// The plan can kill a raider with a repeat of an attack already sent.
/// If that attack was removed and the raider still stands there, wait for
/// the next observation before walking a civilian onto its tile or doing
/// work that depends on arriving. Keep another soldier's actual attack.
fn hold_civilians_behind_missing_attacks(
    state: &mirror::StateSnapshot,
    mut targets: Vec<(i32, i32)>,
    orders: &mut Vec<Order>,
) -> Vec<String> {
    targets.retain(|&at| {
        state
            .hostiles
            .iter()
            .any(|u| !u.free && (u.combat > 0.0 || u.ranged > 0.0) && (u.x, u.y) == at)
    });
    if targets.is_empty() {
        return Vec::new();
    }
    let mut held = std::collections::BTreeSet::new();
    orders.retain(|order| {
        if order.kind != "unit" {
            return true;
        }
        let Some(id) = order.subject else {
            return true;
        };
        if held.contains(&id) {
            return false;
        }
        if order.verb.as_deref() == Some("ATTACK") {
            targets.retain(|&pos| Some(pos) != order.pos);
        }
        if order.verb.as_deref() == Some("MOVE_TO")
            && order.pos.is_some_and(|pos| targets.contains(&pos))
            && own_unit(state, id)
                .is_some_and(|u| matches!(u.kind.as_str(), "UNIT_BUILDER" | "UNIT_SETTLER"))
        {
            held.insert(id);
            return false;
        }
        true
    });
    held.into_iter().map(|id| id.to_string()).collect()
}

/// Drop every FORTIFY for a unit that has moved or fought this turn, and return
/// those units. Always checks same-frame moves/attacks, earlier-frame moves
/// recorded in `same_turn_moved_units` (handling intermediate frames where
/// `moves` still reads full while `activity` is `operation`), and replan-frame
/// (`frame > 0`) partial movement (`moves < max_moves`). When
/// `fortify_waits_opening_short` (`fortify-waits-a-turn`) is enabled, also
/// drops `frame == 0` units whose `moves` are already short under
/// `moves_at_turn_start`.
fn drop_fortify_after_a_move(
    state: &mirror::StateSnapshot,
    same_turn_moved_units: &std::collections::BTreeMap<i64, u32>,
    fortify_waits_opening_short: bool,
    orders: &mut Vec<Order>,
) -> Vec<String> {
    let trust_short_moves =
        state.frame > 0 || (fortify_waits_opening_short && state.seat.moves_at_turn_start);
    let mut short_of_moves: std::collections::BTreeSet<i64> = state
        .units
        .iter()
        .filter(|_| trust_short_moves)
        .filter(|unit| unit.max_moves.is_some_and(|full| unit.moves + 1e-9 < full))
        .map(|unit| unit.id)
        .collect();
    short_of_moves.extend(
        same_turn_moved_units
            .iter()
            .filter_map(|(&unit, &first_frame)| (first_frame < state.frame).then_some(unit)),
    );
    let (places, rows): (Vec<usize>, Vec<(i64, &str)>) = orders
        .iter()
        .enumerate()
        .filter(|(_, order)| order.kind == "unit")
        .filter_map(|(place, order)| Some((place, (order.subject?, order.verb.as_deref()?))))
        .unzip();
    let mut dropped: std::collections::BTreeSet<usize> =
        civvis::ai::AdvancedAi::fortify_after_a_move(&rows, &short_of_moves)
            .into_iter()
            .map(|row| places[row])
            .collect();
    let mut acted_same_frame: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for (row, &(unit, verb)) in rows.iter().enumerate() {
        if spends_unit_action(verb) {
            acted_same_frame.insert(unit);
        } else if verb == "FORTIFY" && acted_same_frame.contains(&unit) {
            dropped.insert(places[row]);
        }
    }
    let units = dropped
        .iter()
        .filter_map(|place| orders[*place].subject.map(|unit| unit.to_string()))
        .collect();
    let mut place = 0;
    orders.retain(|_| {
        let keep = !dropped.contains(&place);
        place += 1;
        keep
    });
    units
}

#[cfg(test)]
#[path = "repeated_orders/tests.rs"]
mod tests;
