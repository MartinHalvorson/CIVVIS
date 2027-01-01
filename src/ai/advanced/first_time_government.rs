//! On a real board a government the seat has had before is out of reach.
//!
//! Going back costs Anarchy, and the guard between planner and host never lets
//! such an order through (`guard_government_orders` in `tools/civ6_brain.py`,
//! and the same guard in the Steam mod). `strategic_government` would pay that
//! price for more policy slots. On a real board it then asked for the same
//! government at every free change, was refused, and never looked at the next
//! one on its list.
//!
//! That is how a rival in the Steam mod got stuck. Civ VI's own AI changes the
//! government of a seat it holds when the World Congress passes World Ideology
//! for the government the seat is in. In four lab games from the Industrial
//! Era it did so all fourteen times one of our rivals was in that government.
//! Eight ended in Autocracy or the Classical Republic, with four slots for six,
//! and stayed there, although Monarchy or Theocracy was free.
//!
//! So here the first government on the list that the seat has not had counts
//! instead, or none when it already runs the best of those. Boards without a
//! host keep their choice: there the price is paid and the return happens.

use super::battle_planner::mirrored_board;
use crate::game::Game;

/// `choice`, or on a real board the best of `priorities` the seat can change
/// to without Anarchy. `None` when it should stay where it is.
pub(super) fn within_reach(
    g: &Game,
    pid: usize,
    priorities: &[&str],
    unlocked: impl Fn(&str) -> bool,
    choice: Option<String>,
) -> Option<String> {
    let player = &g.players[pid];
    let current = player.government.as_deref();
    let had = |government: &str| {
        current != Some(government) && player.past_governments.contains(government)
    };
    if !mirrored_board(g, pid) || !choice.as_deref().is_some_and(had) {
        return choice;
    }
    priorities
        .iter()
        .copied()
        .find(|government| unlocked(government) && !had(government))
        .map(str::to_string)
}

#[cfg(test)]
mod tests;
