//! `first-granary-reserve-2`: reserve housing for growth it can deliver soon.
//!
//! V1 only checks population against housing. V2 compares the next citizen's
//! arrival with and without the housing lift, using the engine's growth rule
//! and the actual build bill. Normal production can still choose a Granary
//! outside this window; this gene decides when it deserves a reservation.

use super::AdvancedAi;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
