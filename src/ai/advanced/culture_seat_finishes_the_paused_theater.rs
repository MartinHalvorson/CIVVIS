//! `culture-seat-finishes-the-paused-theater`: on a seat aiming at a Culture
//! victory, at peace with every major, `paused-district-finishes` returns a
//! paused Theater Square foundation to the head of its city's queue up to
//! [`CULTURE_PAUSED_THEATER_TURNS`] host turns from done, not only two. A
//! Settler, Walls, a wonder or a project at the head keeps it past two.
//!
//! **Why (T11/T12 6P Culture seats, 2026-12-08/09, 7 games).** Drama and
//! Poetry landed at t30-41, but the first Theater Squares took a median 20
//! turns from queued to done and sat off the head a median 12.5 turns while
//! building; 7 of the first 12 sat paused 10 or more turns. The Science
//! seats' first Campuses (116 in 65 games) took a median 6 turns, 0 paused,
//! 8 of 116 paused 10 or more. Over the 7 games a started Theater sat paused
//! at full health and at peace on 174 city-turns with the host quoting 8 or
//! fewer turns, 47 at 4 or fewer, and only 13 within the stock two; per game
//! that is about four times the Campus's (386 city-turns in 65 games).
//! - civvis-t11-20261208T074004Z (Emperor): Râ-Kedet placed its Theater at
//!   t49 and banked 39 of 70; the host quoted 3 turns from t52. The Granary
//!   claim took the head at t51, then the early Settler floor, three
//!   deterrent chariots, an Aqueduct, the backlog Builder and a Trader; it
//!   came back at t75 under the stock two-turn rule and stood at t77.
//! - civvis-t11-20261209T033004Z (Emperor): Constantinople held a two-turn
//!   Theater under a Heavy Chariot; Nicaea's sat 59 turns and never stood.
//!
//! Each claim that took those heads yields to `culture-seat-theater-first`'s
//! claim of a new Theater, but nothing brings back one already started: it
//! leaves the queue, and only an empty queue or the two-turn rule resumes it.
//!
//! **What the gene does.** In
//! [`AdvancedAi::paused_district_finish_item`], a Theater Square foundation
//! of a Culture seat at peace with every major is taken up to
//! [`CULTURE_PAUSED_THEATER_TURNS`] host turns from done. Past the stock two
//! turns, a Settler, Walls, a wonder or a project at the head keeps its
//! place. Every other guard of `paused-district-finishes` holds: full city
//! and wall health, no attack in reach, and a head the host finishes this
//! turn keeps its turn. The journal line is `paused-district-finishes`'s.
//! It rides `paused-district-finishes`: with that off, nothing runs. Off,
//! nothing changes.

use super::paused_district_finish::PAUSED_DISTRICT_FINISH_TURNS;
use super::{AdvancedAi, VictoryTarget};
use crate::game::{Game, Item};
use crate::name::Name;

/// Host turns within which a Culture seat's paused Theater Square goes back
/// to the head: the median first-Theater build on these seats.
pub(super) const CULTURE_PAUSED_THEATER_TURNS: f64 = 6.0;

impl AdvancedAi {
    /// The longest host quote at which a paused foundation of `district` in
    /// a city of `pid` goes back to the head of its queue: the stock two
    /// turns, or [`CULTURE_PAUSED_THEATER_TURNS`] for a Culture seat's
    /// Theater Square at peace with every major. See the module.
    pub(super) fn paused_district_window(&self, g: &Game, pid: usize, district: Name) -> f64 {
        if self.culture_paused_theater_reach(g, pid, district) {
            CULTURE_PAUSED_THEATER_TURNS
        } else {
            PAUSED_DISTRICT_FINISH_TURNS
        }
    }

    /// Whether the wider window applies to `district`. Always false with the
    /// gene off.
    fn culture_paused_theater_reach(&self, g: &Game, pid: usize, district: Name) -> bool {
        self.culture_seat_finishes_the_paused_theater
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && g.district_family(district) == "theater_square"
            && !g.players.iter().any(|other| {
                other.id != pid
                    && other.alive
                    && !other.is_barbarian
                    && !other.is_minor
                    && g.is_at_war(pid, other.id)
            })
    }

    /// Whether `head` keeps its queue against a paused Theater the host
    /// quotes past the stock two turns: a Settler, Walls, a wonder or a
    /// project.
    pub(super) fn head_outranks_the_paused_theater(g: &Game, head: &Item) -> bool {
        match head {
            Item::Unit { unit } => *unit == "settler",
            Item::Building { building } => {
                matches!(
                    building.as_str(),
                    "walls" | "medieval_walls" | "renaissance_walls"
                ) || g
                    .rules
                    .buildings
                    .get(building)
                    .is_some_and(|spec| spec.wonder)
            }
            Item::Wonder { .. } | Item::Project { .. } => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
