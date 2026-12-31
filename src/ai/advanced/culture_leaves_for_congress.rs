//! A seat assigned Culture plays Diplomacy instead in a duel the World Congress
//! decides, unless it makes more culture than the rival (2026-12-25). TouristTrap
//! is the strategy this is for.
//!
//! At Prince with every victory open the rival wins such a duel by Diplomacy more
//! often than by anything else. The seat leaves from [`FROM_PERCENT`] to
//! [`UNTIL_PERCENT`] of the clock, turns 75 to 125 of an Online game, on the first
//! turn it does not make more culture. Of the duels in which it was behind at turn 75
//! it won 45 of 98 that way and 24 of 111 when it stayed. Ahead at turn 75 both won
//! as often. `docs/VICTORY_GENES.md`, section 12, has the table.
//!
//! The duels a stalled conquest leaves for Diplomacy
//! ([`AdvancedAi::stalled_duel_lane`]). With Religion or Diplomacy closed, against
//! a bonus, at larger tables, in teams and on a live board nothing changes.

use super::science_leaves_for_culture::{FROM_PERCENT, UNTIL_PERCENT};
use super::*;

impl AdvancedAi {
    pub(super) fn leave_a_trailing_culture_race(&mut self, g: &Game, pid: usize) {
        if self.victory_target != Some(VictoryTarget::Culture)
            || self.chose_its_lane
            // ProdMaxxer names its victory itself and keeps it.
            || self.plays_industry_first
            || self.stalled_duel_lane(g, pid) != Some(VictoryTarget::Diplomacy)
        {
            return;
        }
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT * clock..=UNTIL_PERCENT * clock).contains(&(100 * g.turn)) {
            return;
        }
        let ours = Self::empire_culture(g, pid);
        let theirs = g
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major())
            .map(|other| Self::empire_culture(g, other.id))
            .fold(0.0, f64::max);
        if ours > theirs {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Leaving the Culture race for the World Congress";
               "turn {}: {ours:.0} culture a turn against {theirs:.0}", g.turn);
        self.retarget(VictoryTarget::Diplomacy);
    }

    /// Culture a turn as `g` shows it. A seat plans on its own view, which leaves
    /// out a rival's unseen cities and holds what they make in
    /// `Game::yield_correction`: without that a rival reads too low.
    fn empire_culture(g: &Game, pid: usize) -> f64 {
        if let Some(told) = g.told_yields(pid).and_then(|told| told.culture) {
            return told;
        }
        let _memo = g.query_memo();
        g.player_city_ids(pid)
            .into_iter()
            .map(|cid| g.city_yields(cid).culture)
            .sum::<f64>()
            + g.player_yield_extras(pid).culture
            + g.yield_correction(pid)
                .map_or(0.0, |adjustment| adjustment.culture)
    }
}

#[cfg(test)]
mod tests;
