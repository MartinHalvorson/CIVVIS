//! A seat at war goes on giving its Governor titles to the governors that pay.
//!
//! In a war a plan turns to Recovery or Conquest, and both of those name Victor first. At
//! a table of ten nearly every seat is at war with somebody after turn 60, so on film (100
//! seats) a seat had put 1.7 of its 10 titles into Victor by turn 100 and 2.5 of 12 by turn
//! 120. His titles pay no yield under Better Balanced Game 7.5.1. The ones that waited do:
//! the title that pays 3 Science for a Library, 5 for a University and 7 for a Laboratory in
//! Pingala's city stood in 21 of 100 seats on turn 100, Magnus's Workshop and Factory title
//! in 5. And cities that could not fall won no more games for a seat without a religion.
//!
//! With the gene on, at such a table, the titles follow the order of the victory the seat
//! plays for whatever its plan says; a seat with none, or on Domination, uses the Science
//! order. Victor then comes near the end of the list. A Victor already seated stays.

use super::*;

impl AdvancedAi {
    /// The plan that orders the titles of a seat at war, or `None` where the ordinary order
    /// holds.
    pub(super) fn title_plan_through_war(
        &self,
        g: &Game,
        strategy: GrandStrategy,
    ) -> Option<GrandStrategy> {
        let at_war = matches!(strategy, GrandStrategy::Recovery | GrandStrategy::Conquest);
        if !self.titles_follow_the_plan_through_war
            || !at_war
            || !g.base_ruleset.uses_bbg()
            || !self.large_no_barbarians_planning_game(g)
        {
            return None;
        }
        Some(match self.active_victory_target(g) {
            Some(VictoryTarget::Religion) => GrandStrategy::Religion,
            Some(VictoryTarget::Culture) => GrandStrategy::Culture,
            Some(VictoryTarget::Diplomacy) => GrandStrategy::Diplomacy,
            _ => GrandStrategy::Science,
        })
    }
}

#[cfg(test)]
mod tests;
