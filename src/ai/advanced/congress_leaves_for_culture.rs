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
//!
//! **A rival of the Workshop mod with two or three others plays Culture from its
//! first turn** (2026-12-29,
//! [`AdvancedAi::the_congress_is_late_at_a_small_table`]), where another CIVVIS
//! rival plays too, and so does the mod's one rival in a duel with Religion closed.
//! A Culture victory needs more visitors than the most cultured of all the others
//! keeps at home, and here there are few others.
//! `docs/CIV6_WORKSHOP.md`, "With two to four players SwingVote plays for
//! Culture", has the games.

use super::science_leaves_for_culture::{FROM_PERCENT, UNTIL_PERCENT};
use super::*;

/// How many rivals a Diplomacy seat of the Workshop mod may have to play Culture
/// instead. With four it won no more that way and the person did.
const SMALL_TABLE_RIVALS: std::ops::RangeInclusive<usize> = 2..=3;

impl AdvancedAi {
    /// Whether this seat of the Workshop mod sits where Culture is won sooner than
    /// the World Congress: beside another CIVVIS rival at a table of three or four,
    /// or alone against one opponent with Religion closed. All of it is on the
    /// setup screen.
    fn the_congress_is_late_at_a_small_table(&self, g: &Game, pid: usize) -> bool {
        let duel = !g.victory_conditions.religious && self.table_seats.len() == 1;
        self.plays_as_a_live_seat(g, pid)
            && g.victory_conditions.culture
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| {
                rivals == 1 && duel
                    || self.table_seats.len() > 1 && SMALL_TABLE_RIVALS.contains(&rivals)
            })
    }

    pub(super) fn leave_a_congress_race(&mut self, g: &Game, pid: usize) {
        if self.victory_target != Some(VictoryTarget::Diplomacy)
            || self.chose_its_lane
            // ProdMaxxer names its victory at turn 120 and keeps it.
            || self.plays_industry_first
        {
            return;
        }
        if self.the_congress_is_late_at_a_small_table(g, pid) {
            think!(self.journal(), Strategy, Strategy,
                   "Playing for Culture instead of the World Congress";
                   "turn {}: with so few players it is won first", g.turn);
            // `diplomat-founds-for-the-mahabodhi` must not pull it back.
            self.diplomacy_taken = true;
            self.retarget(VictoryTarget::Culture);
            return;
        }
        if self.stalled_duel_lane(g, pid) != Some(VictoryTarget::Culture) {
            return;
        }
        let clock = g.game_speed.turn_limit();
        if !(FROM_PERCENT * clock..=UNTIL_PERCENT * clock).contains(&(100 * g.turn)) {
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
