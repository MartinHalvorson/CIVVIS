//! `racer-spies-steal-while-they-wait`: a Spy that waits in a space racer's city for its
//! Spaceport steals from the city meanwhile, when the odds are good.
//!
//! `racer-keeps-the-spies` posts every Spy to a space racer's cities, where it disrupts the
//! Spaceport when one stands and otherwise plants a Listening Post, the operation that cannot
//! lose it. Ten filmed Hot Seat games to 2026-12-26 (Prince, Online, 30 of our seats):
//!
//! - Of the 944 operations our Spies began abroad, 377 were Listening Posts. On 215 of those
//!   turns the game also offered to steal a technology boost, worth 40% of a technology.
//!   Our Spies stole 21 boosts in the ten games, and no Great Work of the 57 offers.
//! - The game quotes the odds. At 62% to succeed one Spy in ten is lost, at 74% one in 20, at
//!   84% one in 50. An operation takes four turns, as long as the Listening Post, so the Spy is
//!   free for the Spaceport no later. Each success raises its level, and with it the odds of
//!   the disruption it waits for.
//!
//! Under the gene the Spy takes, in this order, a technology boost, a Great Work or the city's
//! Gold, whichever is offered at [`STEAL_ODDS`] or better, and the Listening Post when none is.
//! Disrupt Rocketry still comes before all of them.

use super::{Action, AdvancedAi, Game};
use crate::game::SpyMission;

/// The least chance to succeed worth the Spy: about one in ten is lost at these odds.
#[allow(non_snake_case)]
#[inline(always)]
fn STEAL_ODDS() -> f64 { crate::ai::knobs::f(1676, 0.6) }

/// What a waiting Spy takes, dearest first.
const STEALS: [&str; 3] = ["steal_tech_boost", "great_work_heist", "siphon_funds"];

impl AdvancedAi {
    /// The theft `spy`, waiting in a racer's `city`, is offered at good odds. `None` with the
    /// gene off and wherever Disrupt Rocketry is offered.
    pub(super) fn racer_spy_steal<'a>(
        &self,
        g: &Game,
        spy: u32,
        city: Option<u32>,
        legal: &'a [Action],
    ) -> Option<&'a Action> {
        if !self.racer_spies_steal_while_they_wait {
            return None;
        }
        let city = city?;
        let offered = |wanted: &str| {
            legal.iter().find_map(|action| match action {
                Action::SpyMission {
                    mission, target, ..
                } if mission == wanted => Some((action, *target)),
                _ => None,
            })
        };
        if offered("disrupt_rocketry").is_some() {
            return None;
        }
        STEALS.into_iter().find_map(|kind| {
            let (action, target) = offered(kind)?;
            let theft = SpyMission {
                kind: kind.to_string(),
                city,
                target,
                started: g.turn,
                ends: g.turn,
            };
            (g.spy_success_chance(spy, &theft) >= STEAL_ODDS()).then_some(action)
        })
    }
}

#[cfg(test)]
mod tests;
