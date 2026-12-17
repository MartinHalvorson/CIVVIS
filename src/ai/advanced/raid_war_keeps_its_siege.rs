//! `raid-war-keeps-its-siege` (opt-in): a raid past its course does not sue
//! for peace while a siege of ours stands on one of the target's cities and
//! our military is still at least [`RAID_SIEGE_EDGE`] times the target's.
//!
//! ## Why
//!
//! The raid (`advanced/opportunistic_war.rs`) offers peace once nothing
//! survivable is left in reach, or after `RAID_MAX_TURNS` in any case. It
//! leaves a war that turned into a campaign to the elective machinery only
//! when the plan reads Conquest on the raid's target *and*
//! `last_campaign_progress` moved after the declaration. That clock moves
//! when a unit of ours stands within two tiles of an enemy city (or, under
//! `siege-is-progress-3`, damages it) or when we gain a city. A siege train
//! that holds at the muster line on purpose, waiting for its wall-breaker
//! (`breaker hold`), never moves it.
//!
//! Live Lv 8 duel civvis-t11-20261211T010236Z (Russia against Deity
//! Phoenicia; bench review `raid-peace-ends-a-winning-war`):
//!
//! - t102 the edge raid declared at 602 power against 378;
//! - t118-t124 "Siege of Tyre: the mustered train holds", 131-188 strength
//!   against a bill of 148-155, "Holding the capture of Tyre for a
//!   wall-breaker on its way", every unit 9-10 tiles out;
//! - t125 the first frame read Recovery, and the raid offered peace: "the
//!   raid that opened the war on turn 102 has run its course", at 599 power
//!   against 494. Phoenicia accepted the same turn;
//! - in 67 turns of peace Phoenicia went from 494 to 2,321 power (production
//!   407 against our 180 at t150), and when we declared again at t192 at
//!   1,655 it took Moscow, Novgorod and Kazan and won by conquest at t222.
//!
//! ## What the gene does
//!
//! At the raid's peace offer, after the raid's own reasons to keep the war
//! (a prize left, the campaign's progress) have said no: if a siege record
//! of ours stands on a city the target owns, and our military is at least
//! [`RAID_SIEGE_EDGE`] times the target's, the raid keeps its war and logs
//! why. Each turn reads it again: once the siege stands down (its own abort
//! patience, `futile-siege-stands-down`, `outclassed-siege-stands-down`) or
//! the target's army closes on ours, the raid's peace offer goes out as
//! before. Off, nothing reads it.
//!
//! [`RAID_SIEGE_EDGE`] is the raid's own declaration edge
//! (`RAID_POWER_RATIO`), held the other way round: the raid declared only on
//! a neighbour no more than 1.1 times our power; the siege keeps the war only
//! while we hold 1.1 times its.
//!
//! Journal: "raid-war-keeps-its-siege:".

use super::opportunistic_war::RAID_POWER_RATIO;
use super::AdvancedAi;

/// Our military, as a multiple of the raid target's, at which a standing
/// siege keeps the raid's war: the raid's declaration edge, `RAID_POWER_RATIO`.
pub(crate) const RAID_SIEGE_EDGE: f64 = RAID_POWER_RATIO;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
