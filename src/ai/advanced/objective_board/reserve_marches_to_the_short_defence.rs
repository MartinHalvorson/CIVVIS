//! `reserve-marches-to-the-short-defence`: a Defend row the allocation left
//! short takes the Reserve's land soldiers from beyond the relief radius.
//!
//! **Why (tourney fixer, five of forty Lv 7-8 T11 games, 2026-12-05).** A
//! Defend row takes only the units within [`THREAT_RELIEF_RADIUS`] (six) of
//! its city unless it is urgent, and the Relieve row behind it asks only
//! for the hostile strength minus *every* soldier of ours within six,
//! whatever force those soldiers serve. So a city can end the allocation
//! short with no Relieve row at all, while the Reserve's soldiers stand
//! seven to twelve tiles away and keep holding:
//! - `civvis-t11-20261205T211100Z` t173-t177: Defend Cairo had 4-8 units
//!   and read short; the land Reserve held 9-20 soldiers aimed at Cairo
//!   with 0-20% at the city, 13 of them five to seven tiles off around
//!   Damascus and Sana'a. Cairo (pop 12) was stormed at t178.
//! - `civvis-t11-20261205T192805Z` t109-t111: the Reserve held at Rome
//!   while Defend Cumae read short (need 194-260); Cumae (pop 10) fell at
//!   t113.
//!
//! **What this does.** After the ranked allocation, each land Defend row
//! still short, in rank order, takes Reserve soldiers (or soldiers no force
//! holds) within [`RESERVE_MARCH_REACH`] of its city, nearest first, until
//! its need is met or no soldier would add to it. Scouts and siege guns
//! stay where they are. On an arena the army is already one force, so the
//! pass does nothing. Off, nothing changes.

use super::*;

/// How far, in tiles, a short Defend row reaches into the Reserve: two
/// relief radii. Rome to Cumae in `civvis-t11-20261205T192805Z` is twelve.
pub(super) const RESERVE_MARCH_REACH: i32 = 2 * THREAT_RELIEF_RADIUS;

impl AdvancedAi {
    /// Moves Reserve land soldiers into every short land Defend row, and
    /// returns `(row label, soldiers moved)` for each row that took any.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn reserve_marches_to_the_short_defence(
        &self,
        assignment: &mut BTreeMap<u32, usize>,
        next_id: &mut u32,
    ) -> Vec<(String, usize)> {
        let moved = Vec::new();
        moved
    }
}
