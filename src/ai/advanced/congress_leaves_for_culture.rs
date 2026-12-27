//! A seat assigned Diplomacy plays Culture instead in a duel with Religion
//! closed (2026-12-26). SwingVote is the strategy this is for.
//!
//! There the rival plays Culture and wins around turn 146 of an Online game, some
//! 16 turns before the World Congress is won. From 2026-12-25 the seat left unless
//! it led in Diplomatic points, but that lead does not win the duel either. On the
//! same maps a seat that always leaves at [`FROM_PERCENT`] of the clock, turn 75,
//! won 133 of 300 duels at Prince against 96, and 55 of 200 at Emperor against 40.
//! No strategy plays Diplomacy there any more. `docs/VICTORY_GENES.md`, section 12,
//! has the tables.
//!
//! The same duels a stalled conquest leaves for Culture
//! ([`AdvancedAi::stalled_duel_lane`]), at every difficulty. With Religion open, at
//! larger tables, in teams and on a live board nothing changes.

use super::science_leaves_for_culture::{FROM_PERCENT, UNTIL_PERCENT};
use super::*;

impl AdvancedAi {
    pub(super) fn leave_a_congress_race(&mut self, g: &Game, pid: usize) {
        if self.victory_target != Some(VictoryTarget::Diplomacy)
            || self.chose_its_lane
            // ProdMaxxer names its victory at turn 120 and keeps it.
            || self.plays_industry_first
            || self.stalled_duel_lane(g, pid) != Some(VictoryTarget::Culture)
        {
            return;
        }
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT() * clock..=UNTIL_PERCENT() * clock).contains(&(100 * g.turn)) {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Leaving the race for the World Congress for Culture";
               "turn {}: in a duel without Religion it is won first", g.turn);
        self.retarget(VictoryTarget::Culture);
    }
}

#[cfg(test)]
mod tests;
