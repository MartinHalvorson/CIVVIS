//! Movement left for theological combat can coexist with a host zone stop.
//! The observer checks the same two land units and their actual religions on
//! both boards. Diplomacy alone cannot identify an opposing religious unit.

use super::*;
use civvis::mirror::StateRival;

pub(super) fn fighter(unit: &StateUnit) -> bool {
    matches!(unit.kind.as_str(), "UNIT_APOSTLE" | "UNIT_INQUISITOR")
        && unit.formation_count == 1
        && unit.religion.as_deref().is_some_and(|r| !r.is_empty())
}

pub(super) fn possible(now: &StateSnapshot) -> bool {
    now.units.iter().any(|u| u.moves > 0.0 && fighter(u))
        && now
            .rivals
            .iter()
            .any(|r| r.units.iter().any(|u| u.religion.is_some()))
}

/// In a Single Player recording an Apostle with three points left
/// reached (28,13) beside a different faith's Apostle at (27,13).
/// The pathfinder still quoted a further step this turn. Civ VI queued
/// that walk but never took it. Only suppress walks, keep the attack.
pub(super) fn controller(
    game: &Game,
    actor: &Unit,
    owner: usize,
    old: &StateRival,
    rival: &StateRival,
    adjacent: impl Fn(i32, i32) -> bool,
) -> Option<Source> {
    let religion = actor.religion.as_deref()?;
    for seen in &rival.units {
        if !adjacent(seen.x, seen.y)
            || seen.religion.as_deref().is_none_or(str::is_empty)
            || !old.units.iter().any(|was| {
                (was.x, was.y) == (seen.x, seen.y)
                    && was.religion == seen.religion
                    && same_land_unit(was, seen)
            })
        {
            continue;
        }
        // A player can have spreaders of several faiths. Compare the
        // religions of the specific units in the reconstructed game.
        for id in game.units_at(at(seen.x, seen.y)) {
            let other = &game.units[&id];
            if exact_land_unit(game, other, seen, owner)
                && game.rules.units[other.kind].class == "religious"
                && other.religion.as_deref().is_some_and(|r| r != religion)
            {
                return Some(Source::Religious(rival.player, seen.id));
            }
        }
    }
    None
}
