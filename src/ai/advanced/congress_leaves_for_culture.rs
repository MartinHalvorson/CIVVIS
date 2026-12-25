//! A seat assigned Diplomacy plays Culture instead in a duel with Religion
//! closed, unless it leads in Diplomatic points (2026-12-25). SwingVote is the
//! strategy this is for.
//!
//! There the rival plays Culture and wins around turn 146 of an Online game, some
//! 16 turns before the World Congress is won. A seat that stayed won 14 of 164
//! duels at Prince and Immortal. One that leaves from [`FROM_PERCENT`] to
//! [`UNTIL_PERCENT`] of the clock, turns 75 to 125, on the first turn it does not
//! hold more points than the rival, won 69 of 155, 24 of them by Diplomacy.
//!
//! Leaving at turn 50 whatever the points won 97 of 161, and would have left no
//! strategy that plays Diplomacy there. `docs/VICTORY_GENES.md`, section 12, has
//! the table.
//!
//! The same duels a stalled conquest leaves for Culture
//! ([`AdvancedAi::stalled_duel_lane`]), at every difficulty. With Religion open, at
//! larger tables, in teams and on a live board nothing changes.

use super::science_leaves_for_culture::{FROM_PERCENT, UNTIL_PERCENT};
use super::*;

impl AdvancedAi {
    pub(super) fn leave_a_trailing_congress_race(&mut self, g: &Game, pid: usize) {
        if self.victory_target != Some(VictoryTarget::Diplomacy)
            || self.chose_its_lane
            // ProdMaxxer names its victory at turn 120 and keeps it.
            || self.plays_industry_first
            || self.stalled_duel_lane(g, pid) != Some(VictoryTarget::Culture)
        {
            return;
        }
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT * clock..=UNTIL_PERCENT * clock).contains(&(100 * g.turn)) {
            return;
        }
        let ours = g.players[pid].dvp;
        let theirs = g
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major())
            .map(|other| other.dvp)
            .max()
            .unwrap_or(0);
        if ours > theirs {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Leaving the race for the World Congress for Culture";
               "turn {}: {ours} Diplomatic points against {theirs}", g.turn);
        self.retarget(VictoryTarget::Culture);
    }
}

#[cfg(test)]
mod tests;
