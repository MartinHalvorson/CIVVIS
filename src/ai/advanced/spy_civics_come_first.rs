//! `spy-civics-come-first`: a Science aim researches the civics that add a
//! Spy slot (Nationalism, Ideology, Cold War) sooner, with their direct
//! prerequisites at half the weight.
//!
//! At Deity the one win of the Korea science lane (live 122513Z, 2026-11-05)
//! came from the Spies: 14 stolen Eurekas closed a nine-tech gap, and 17
//! Disrupts held Mali at two space projects and Scotland and England at three
//! while we launched. It fielded three Spies on the map from turn 140 to 180
//! with four slots; the median Deity game that day fielded one with two.
//! Spy slots come from the Intelligence Agency and from civics: one each at
//! Diplomatic Service, Nationalism, Ideology and Cold War. The win reached
//! its third slot at turn 119 and its fourth at 152; 125414Z at 158 and 174,
//! 105753Z at 131 and 173. Diplomatic Service is already brought forward by
//! `spies-steal-the-lead` (with Guilds); this gene does not touch either.
//!
//! On, under a Science aim, [`SPY_CIVIC_VALUE`] is added to Nationalism,
//! Ideology and Cold War, and half of it to The Enlightenment, Mass Media and
//! Mobilization (their prerequisites), in `civic_value`. `Kind::OptIn`; off,
//! the civic order is unchanged.

use super::*;

/// The weight a Science aim adds to a civic that opens a Spy slot (half to
/// its direct prerequisites): `spies-steal-the-lead`'s for Diplomatic
/// Service.
pub(crate) const SPY_CIVIC_VALUE: f64 = super::research::STEAL_CIVIC_VALUE;

impl AdvancedAi {}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::{AdvancedAi, GrandStrategy, VictoryTarget};
    use crate::game::Game;

    fn value(ai: &AdvancedAi, g: &Game, civic: &str, strategy: GrandStrategy) -> f64 {
        ai.civic_value(g, 0, civic, strategy)
    }
}
