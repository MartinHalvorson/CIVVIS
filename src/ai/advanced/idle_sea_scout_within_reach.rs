//! `idle-sea-scout-within-reach`: the idle-queue naval eye
//! (`AdvancedAi::reserve_idle_naval_recon`) takes a city only when that
//! city launches the sea scout within [`IDLE_SEA_SCOUT_MAX_TURNS`].
//!
//! **Why (live T11, 2026-12-04..05).** The reservation fills an empty queue
//! with the fastest naval recon hull the empire can build and has no limit
//! on how long that takes: "Divodurum starts caravel as a sea scout |
//! unexplored water still needs a naval eye; this is the fastest viable
//! launch (60.0 turns)" (`civvis-t11-20261205T101801Z` t117, a pop-4 city at
//! 1.8-2 Production; the next turn its head read an Ironclad quoted at 104
//! turns).
//! - Over the T11 journals of 2026-12-04..05, 186 such starts: 54 quoted
//!   over 15 turns, 31 over 25 and 14 over 40.
//! - Of the 26 starts quoted over 25 turns that a later state row covers, 11
//!   still had a naval head ten turns later, and the naval build held the
//!   city for up to 56 turns (Coba, `civvis-t11-20261204T234201Z`, a Caravel
//!   that became an Ironclad at 4.5 Production); Handan 42, Edessa 32,
//!   Pyongyang 29, Cenabum 26 at 0.9 Production.
//! - A scout that sails 30-60 turns after the gap was read charts the sea
//!   after the contacts it was for, while the city builds nothing else.
//!
//! **What it does.** With the gene on, the reservation still picks the
//! city that launches the hull soonest, and leaves every idle queue to the
//! land eye and the ordinary governors that run after it when even that
//! city needs more than [`IDLE_SEA_SCOUT_MAX_TURNS`]. `sea-scout-claims-the-queue`,
//! which reads its own build times, is untouched.
//!
//! Off, nothing changes. Journal: "idle-sea-scout-within-reach:".

use super::*;

/// The longest launch, in turns, the idle-queue naval eye accepts.
pub(super) const IDLE_SEA_SCOUT_MAX_TURNS: f64 = 15.0;

impl AdvancedAi {
    /// Whether the gene declines a sea scout `turns` away in `city`, with
    /// the journal line. False with the gene off.
    pub(super) fn idle_sea_scout_out_of_reach(
        &self,
        g: &Game,
        city: u32,
        item: &Item,
        turns: f64,
    ) -> bool {
        if !self.idle_sea_scout_within_reach || turns <= IDLE_SEA_SCOUT_MAX_TURNS {
            return false;
        }
        think!(self.journal(), Economy, Detail,
            "No sea scout from an idle queue";
            "idle-sea-scout-within-reach: the fastest launch is {} in {} at {turns:.1} turns, \
             over {IDLE_SEA_SCOUT_MAX_TURNS:.0}; the idle queues stay with the governors",
            Self::plain_item(item), g.cities[&city].name);
        true
    }
}

#[cfg(test)]
mod tests;
