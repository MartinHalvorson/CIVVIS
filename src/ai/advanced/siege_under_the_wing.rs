//! `siege-moves-under-the-wing`: a Domination siege whose objective stands
//! behind walls our land guns cannot breach, beyond the Bomber wing's reach,
//! moves to another city of the same rival that the wing can hit.
//!
//! Post-reboot live Immortal games of October 27-28 that reached turn 160
//! with Bombers fielded spent 385 of 668 siege-turns (58%) on an objective
//! more than ten tiles from every city of ours. On 120 of those turns another
//! city of the same owner stood within that reach.
//! - `civvis-20261027T233902Z` held its siege on Pewen Mapu and Wente Mapu,
//!   14-18 tiles out, from turn 150 to 193, with "the walls hold the ask"
//!   (our best gun hit 5-8 a shot against 114-125). Ina Pire Mapu stood at
//!   the wing's reach the whole time and was taken up only at turn 199.
//! - `civvis-20261028T060959Z` besieged Quảng Trị (400 walls, our guns hit
//!   about 6) for 40 turns at 2.5-3 times Vietnam's power, 22 tiles from
//!   home. Its Bombers spent 21 strikes on a city-state four tiles out, and
//!   it lost on Diplomacy with no capture.
//!
//! A captured city is a base, so each capture moves the wing's reach forward.

use super::*;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
