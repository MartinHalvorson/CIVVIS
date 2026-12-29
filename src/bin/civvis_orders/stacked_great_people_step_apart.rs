//! `stacked-great-people-step-apart` on the live bridge: when two or more of
//! our Great People share a tile whose open Great Work slot one of them could
//! fill, one stays and the others step off, so the host lets the one left
//! behind activate. And a person with no use for its tile steps off one that
//! another is on the way to ([`free_the_slot`]). The gene's reasoning lives in
//! `src/ai/advanced/stacked_great_people_step_apart.rs`.
//!
//! Read each person's `can_activate`, the host's own `activation_plots`
//! with their `slot_open`, and the ground under our cities' districts.
//! A person the stock pass already ordered is never touched.

use civvis::mirror::{Snapshot, StateGreatPerson, StateSnapshot, StateUnit};

use super::Order;

/// How far a person steps off when it has no open slot of its own to walk
/// to: a district tile of ours within this many tiles of the stack.
pub(super) const STEP: i32 = 3;

/// Whether `person` stands on a tile the host says has a matching empty slot.
fn on_an_open_slot(person: &StateGreatPerson) -> bool {
    person
        .activation_plots
        .iter()
        .any(|plot| plot.distance == 0 && plot.slot_open == Some(true))
}

/// The open slots `person` could walk to off its own tile.
fn open_elsewhere(person: &StateGreatPerson) -> usize {
    person
        .activation_plots
        .iter()
        .filter(|plot| plot.distance > 0 && plot.slot_open == Some(true))
        .count()
}

/// Which person keeps a shared slot on a tie: Music has the fewest slots
/// before Radio (the Palace and three wonders), then art, then Writing.
fn class_rank(person: &StateGreatPerson) -> u8 {
    match person.class.as_deref() {
        Some("GREAT_PERSON_CLASS_MUSICIAN") => 0,
        Some("GREAT_PERSON_CLASS_ARTIST") => 1,
        Some("GREAT_PERSON_CLASS_WRITER") => 2,
        _ => 3,
    }
}

/// District tiles a land civilian can stand on: Harbors and their uniques
/// and the water parks sit on water.
fn land_district(kind: &str) -> bool {
    !["HARBOR", "DOCKYARD", "COTHON", "WATER"]
        .iter()
        .any(|water| kind.contains(water))
}

fn offset_distance(a: (i32, i32), b: (i32, i32)) -> i32 {
    civvis::hex::distance(
        civvis::hex::offset_to_axial(a.0, a.1),
        civvis::hex::offset_to_axial(b.0, b.1),
    )
}

/// Where a person leaving `tile` goes: its nearest other open slot, or else
/// the nearest unoccupied land district tile of ours within [`STEP`].
fn step_to(
    state: &StateSnapshot,
    board: &Snapshot,
    unit: &StateUnit,
    person: &StateGreatPerson,
    tile: (i32, i32),
    taken: &std::collections::BTreeSet<(i32, i32)>,
) -> Option<(i32, i32)> {
    if let Some(plot) = person
        .activation_plots
        .iter()
        .filter(|plot| plot.distance > 0 && plot.slot_open == Some(true))
        .min_by_key(|plot| (plot.distance, plot.y, plot.x))
    {
        return Some((plot.x, plot.y));
    }
    let occupied = |pos: (i32, i32)| {
        taken.contains(&pos) || state.units.iter().any(|other| (other.x, other.y) == pos)
    };
    state
        .cities
        .iter()
        .flat_map(|city| city.districts.iter())
        .filter(|district| land_district(&district.kind))
        .map(|district| (district.x, district.y))
        .filter(|&pos| pos != tile && pos != (unit.x, unit.y) && !occupied(pos))
        .map(|pos| (offset_distance(pos, tile), pos))
        .filter(|&(distance, _)| distance <= STEP)
        // Pasargadae's nearest empty district was Machu Picchu. A Prophet
        // sent to clear the Palace for a Musician tried the mountain three
        // turns running. Trust the host over the district's generic name.
        .filter(|&(_, pos)| {
            !(board.is_current(pos) && board.plot(pos).is_some_and(|plot| plot.vis && plot.i))
        })
        .min_by_key(|&(distance, (x, y))| (distance, y, x))
        .map(|(_, pos)| pos)
}

/// Adds a `MOVE_TO` for every unordered Great Person sharing a tile with a
/// stalled one that could fill the slot there, keeping exactly one behind;
/// returns how many people were sent off.
pub(super) fn step_apart(
    state: &StateSnapshot,
    board: &Snapshot,
    orders: &mut Vec<Order>,
) -> usize {
    let ordered = |id: i64| {
        orders
            .iter()
            .any(|order| order.kind == "unit" && order.subject == Some(id))
    };
    let mut stacks: std::collections::BTreeMap<(i32, i32), Vec<(&StateUnit, &StateGreatPerson)>> =
        std::collections::BTreeMap::new();
    for unit in &state.units {
        if let Some(person) = &unit.great_person {
            stacks
                .entry((unit.x, unit.y))
                .or_default()
                .push((unit, person));
        }
    }
    let mut added = Vec::new();
    let mut taken = std::collections::BTreeSet::new();
    for (tile, people) in stacks {
        if people.len() < 2 || people.iter().any(|(_, person)| person.can_activate) {
            continue;
        }
        // The one left behind: a stalled person on an open slot, the one
        // with the fewest other open slots first, then a Musician before an
        // Artist before a Writer, then the lowest id.
        let Some(keeper) = people
            .iter()
            .filter(|(unit, person)| on_an_open_slot(person) && !ordered(unit.id))
            .min_by_key(|(unit, person)| (open_elsewhere(person), class_rank(person), unit.id))
            .map(|(unit, _)| unit.id)
        else {
            continue;
        };
        for (unit, person) in &people {
            if unit.id == keeper || ordered(unit.id) {
                continue;
            }
            if let Some(pos) = step_to(state, board, unit, person, tile, &taken) {
                taken.insert(pos);
                added.push(Order {
                    kind: "unit",
                    subject: Some(unit.id),
                    verb: Some("MOVE_TO".to_string()),
                    pos: Some(pos),
                });
            }
        }
    }
    let count = added.len();
    orders.extend(added);
    count
}

/// Whether `person` may still fill a slot where it stands: the host lists the
/// tile and does not say that every matching slot there is full.
fn may_serve_here(person: &StateGreatPerson) -> bool {
    person.can_activate
        || person
            .activation_plots
            .iter()
            .any(|plot| plot.distance == 0 && plot.slot_open != Some(false))
}

/// Adds a `MOVE_TO` for every unordered Great Person that has no use for its
/// tile while another one is ordered onto it; returns how many were sent off.
///
/// Two of our Great People cannot share a tile, so
/// `defer_great_person_plot_conflicts` drops the second one's move every
/// turn, and the first has no reason to leave.
pub(super) fn free_the_slot(
    state: &StateSnapshot,
    board: &Snapshot,
    orders: &mut Vec<Order>,
) -> usize {
    let people: Vec<(&StateUnit, &StateGreatPerson)> = state
        .units
        .iter()
        .filter_map(|unit| unit.great_person.as_ref().map(|person| (unit, person)))
        .collect();
    let ordered: std::collections::BTreeSet<i64> = orders
        .iter()
        .filter(|order| order.kind == "unit")
        .filter_map(|order| order.subject)
        .collect();
    let bound_for = |tile: (i32, i32)| {
        orders.iter().any(|order| {
            order.kind == "unit"
                && order.verb.as_deref() == Some("MOVE_TO")
                && order.pos == Some(tile)
                && people
                    .iter()
                    .any(|(unit, _)| order.subject == Some(unit.id))
        })
    };
    // Never onto a tile somebody is on the way to, or one with an open slot.
    let mut taken: std::collections::BTreeSet<(i32, i32)> = orders
        .iter()
        .filter(|order| order.kind == "unit")
        .filter_map(|order| order.pos)
        .chain(people.iter().flat_map(|(_, person)| {
            person
                .activation_plots
                .iter()
                .filter(|plot| plot.slot_open != Some(false))
                .map(|plot| (plot.x, plot.y))
        }))
        .collect();
    let mut added = Vec::new();
    for (unit, person) in &people {
        let tile = (unit.x, unit.y);
        if ordered.contains(&unit.id)
            || may_serve_here(person)
            || (state.seat.moves_at_turn_start && unit.moves <= 0.0)
            || !bound_for(tile)
        {
            continue;
        }
        if let Some(pos) = step_to(state, board, unit, person, tile, &taken) {
            taken.insert(pos);
            added.push(Order {
                kind: "unit",
                subject: Some(unit.id),
                verb: Some("MOVE_TO".to_string()),
                pos: Some(pos),
            });
        }
    }
    let count = added.len();
    orders.extend(added);
    count
}

#[cfg(test)]
#[path = "stacked_great_people_step_apart/tests.rs"]
mod tests;
