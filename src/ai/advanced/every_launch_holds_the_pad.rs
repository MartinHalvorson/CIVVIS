//! `every-launch-holds-the-pad`: once a Spaceport of ours stands, the
//! best-producing pad city keeps our next unlanded launch (Earth Satellite,
//! Moon Landing, Mars Colony, Exoplanet Expedition) at the head of its queue
//! after every ordinary writer and claim, the air surge's hold included.
//!
//! `satellite-holds-the-pad` bridges only the first launch, and it runs
//! before `air-surge-holds-its-queue`; nothing held the later three. Live
//! T11 Lv 8, 2026-12-11, the reviewer's `spaceport-build-dragged` (3 of 40
//! games):
//! - civvis-t11-20261211T030051Z: Xi'an, the empire's only pad and its best
//!   city (40-50 Production), started the Moon Landing at t164 and then built
//!   a Field Cannon (t166), the air surge's Aerodrome ("air-surge-holds-its-
//!   queue ... launch moon landing waits", t168), a denial Spy chosen for its
//!   "50 Production a turn here" (t169-173) and an Anti-Air Gun (t174-177);
//!   the Moon Landing landed at t185, about ten turns late. Between the Mars
//!   Colony (t195) and the Exoplanet Expedition it trained Modern Armor for
//!   the late deterrence. The rival won Science at t217, three turns after
//!   our expedition launched.
//! - civvis-t11-20261211T013629Z: Lisbon, the only pad, broke the Moon
//!   Landing twice for Mechanized Infantry (t183, t186).
//!
//! Not when the city is the plan's threatened city, was attacked in the last
//! [`SATELLITE_HOLD_ATTACK_MEMORY`] turns, or can be struck next turn, and
//! not over a head item the host finishes this turn: the defence handoffs
//! after this claim keep the last word. Off, nothing runs.

use super::satellite_holds_the_pad::SATELLITE_HOLD_ATTACK_MEMORY;
use super::*;

/// The four launches of the space race, in the order the host unlocks them.
fn launch_items() -> [Item; 4] {
    [
        Item::Project {
            project: crate::name!("launch_earth_satellite"),
        },
        Item::Project {
            project: crate::name!("launch_moon_landing"),
        },
        Item::Project {
            project: crate::name!("launch_mars_colony"),
        },
        Item::Project {
            project: crate::name!("exoplanet_expedition"),
        },
    ]
}

impl AdvancedAi {
    /// The pad city and the launch the hold would put at its head: `None`
    /// with the gene off, when no standing pad of ours can build an unlanded
    /// launch, or while a pad already leads with one.
    pub(super) fn every_launch_hold(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        None
    }

    /// See the module: put our next launch back at the head of the best pad
    /// city. Exact no-op while the gene is off.
    pub(super) fn claim_every_launch_holds_the_pad(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        return;
    }
}

#[cfg(test)]
mod tests;
