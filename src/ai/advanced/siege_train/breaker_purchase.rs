//! `breaker-bought-for-the-siege`: a siege held outside a walled city for
//! want of a wall-breaker (`siege-needs-a-breaker`'s `siege_breaker_waits`),
//! with no breaker on its way (`waiting_for_a_breaker`) and our land army
//! within [`MUSTER_BREACH_FAR`] covering the city's bill, buys one: a
//! Battering Ram or Siege Tower that works on these walls while melee of ours
//! stand there to swing beside it, else the strongest land siege gun on sale.
//! It is bought for Gold, above the purchase upkeep floor, in the city of ours
//! nearest the siege within [`BREAKER_PURCHASE_REACH`]. One purchase a turn,
//! and none for the same city again within [`BREAKER_PURCHASE_COOLDOWN`]
//! standard turns.
//!
//! **Why (live Emperor, 62 games on 047945067).** 1,653 siege-turns read
//! "nothing to open the walls, so the train holds outside the city's reach";
//! on 1,009 of them, in 52 games, no breaker was coming. The breaker the
//! production side asks for lands in whichever city is nearest, often one
//! that is new. Lyon (civvis-20261018T011334Z) stood behind Ancient Walls
//! (100) from turn 44 with 11 of our units staged against a bill of 66, and
//! its Rams were queued in Guayaquil (3 Production, then paused for a
//! Spearman) and Maracaibo (1 Production). The first arrived at turn 79,
//! while the capital built six Spearmen and the treasury held about 150
//! Gold. A Ram works on Ancient Walls and a Tower on Medieval. With either
//! one, the melee already standing there opens the city.
//!
//! Called in the purchase phase after the city-saving purchases. Off,
//! nothing runs.

use super::*;
use crate::name::Name;

/// The farthest a buying city may stand from the besieged city: a breaker
/// bought further out walks past the war it was bought for.
pub(in crate::ai::advanced) const BREAKER_PURCHASE_REACH: i32 = 12;

/// Standard turns before a second breaker is bought for the same city.
pub(in crate::ai::advanced) const BREAKER_PURCHASE_COOLDOWN: u32 = 8;

/// A breaker on sale: support (a Ram or Tower) before a gun, then the
/// nearer city, the stronger gun, the cheaper price, the lower ids.
type BreakerOffer = (bool, i32, i64, i64, u32, Name, u32);

impl AdvancedAi {}
