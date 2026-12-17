//! `housing-research-2`: buy a usable housing unlock for a capped empire.
//!
//! V1 considers only two district names and their printed technology prices.
//! That misses Pottery's Granary and Sanitation's Sewer, and pursues Engineering
//! even when none of the capped cities has an Aqueduct site. V2 keeps the same
//! empire-wide trigger and research priority, but checks the construction the
//! missing research would actually enable. Known housing is production's job.

use super::AdvancedAi;

impl AdvancedAi {}

#[cfg(test)]
mod tests;
