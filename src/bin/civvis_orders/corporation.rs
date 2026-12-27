//! Finish the planner's Corporation purchase with the Merchant it recruited.
//! Civ VI may put that Merchant several turns away from the Industry.

use super::Order;
use civvis::mirror::{StateGreatPerson, StateSnapshot, StateUnit};

pub(super) fn enabled(state: &StateSnapshot) -> bool {
    state.seat.modes.iter().any(|m| m == "GAMEMODE_MONOPOLIES")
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
