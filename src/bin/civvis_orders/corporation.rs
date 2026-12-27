//! Finish the planner's Corporation purchase with the Merchant it recruited.
//! Civ VI may put that Merchant several turns away from the Industry.

use super::Order;
use civvis::mirror::{StateGreatPerson, StateSnapshot, StateUnit};

pub(super) fn enabled(state: &StateSnapshot) -> bool {
    state.seat.modes.iter().any(|m| m == "GAMEMODE_MONOPOLIES")
}

/// A rich seat can afford two Merchants in the simulation. Both requests
/// would hit the same offered individual in this host frame, and one hire
/// would count as two successes. Ask again once the next offer is visible.
pub(super) fn reserve_offer(orders: &mut Vec<Order>) {
    let merchant = |o: &Order| {
        matches!(o.kind, "gp_recruit" | "gp_patronize" | "gp_patronize_faith")
            && o.verb.as_deref() == Some("GREAT_PERSON_CLASS_MERCHANT")
    };
    let job = |o: &Order| o.kind == "gp_recruit" && o.pos.is_some() && merchant(o);
    if orders.iter().any(job) {
        let mut reserved = false;
        orders.retain(|o| {
            if !merchant(o) {
                return true;
            }
            if reserved || !job(o) {
                return false;
            }
            reserved = true;
            true
        });
    }
}

pub(super) fn assignment(
    state: &StateSnapshot,
    unit: &StateUnit,
    person: &StateGreatPerson,
) -> Option<Order> {
    let [x, y] = person.corporation_site?;
    if unit.kind != "UNIT_GREAT_MERCHANT"
        || person.class.as_deref() != Some("GREAT_PERSON_CLASS_MERCHANT")
        || !enabled(state)
    {
        return None;
    }
    // Keep the normal Great Person driver off this unit even on a spent
    // frame. The host checks the site again before accepting the build.
    let (verb, pos) = if state.seat.moves_at_turn_start && unit.moves <= 0.0 {
        ("KEEP_GREAT_PERSON", None)
    } else if (unit.x, unit.y) == (x, y) {
        ("IMPROVE:IMPROVEMENT_CORPORATION", Some((x, y)))
    } else {
        ("MOVE_TO", Some((x, y)))
    };
    Some(Order {
        kind: "unit",
        subject: Some(unit.id),
        verb: Some(verb.to_owned()),
        pos,
    })
}

#[cfg(test)]
#[path = "corporation/tests.rs"]
mod tests;
