//! `deity-culture-lane-takes-science`: at Deity a Culture-target seat with
//! Science enabled takes the Science lane on its first turn, wherever its
//! neighbours stand.
//!
//! **Why.** Every live vanilla Deity game on a Small map in the ledger (T11,
//! 2026-12-05..16, 223 games): the Culture lane won 0 of 53 and was
//! eliminated in 13, every day the lane was drawn. The Science lane won 26 of
//! 131 (19 Diplomatic victories in 41 games with Diplomacy on, 7 Science
//! victories in 90 with it off) and was eliminated in 11.
//!
//! The retarget is permanent, as `religion-lane-hands-over`'s is. Below Deity,
//! or with the gene off, only the next rule applies.
//!
//! **At a large table whose rivals hold a bonus it goes too, with no gene**
//! (2026-12-29, [`AdvancedAi::culture_is_hopeless_at_a_large_table`]). A Culture
//! victory needs more visitors than the most cultured player keeps at home, and
//! eight or more players with a bonus raise that bar faster than one seat can
//! climb. `docs/eval/2026-12-29-large-table-lanes.md` has the games.
//! So does a Culture seat of the Workshop mod at such a table, at every level and
//! with Barbarians, where another CIVVIS rival plays too (`docs/CIV6_WORKSHOP.md`,
//! "At a large table CultureShock plays for Science").
//!
//! A narrower rule, `culture-lane-hands-over-to-a-near-rival`, made the same
//! change at every level when a rival's city stood within ten tiles of our
//! capital in the opening. It left the code on 2026-12-24: no live list ever
//! armed it, and over the newest 203,351 self-play games it lost wins
//! (z -5.2).

use super::*;

/// How many players make a table where the Culture lane is left at once.
const LARGE_TABLE_PLAYERS: usize = 8;

impl AdvancedAi {
    /// Whether a Culture victory is out of reach here from the start: a
    /// free-for-all of [`LARGE_TABLE_PLAYERS`] or more, either among several
    /// CIVVIS rivals in Civilization VI or without Barbarians at a level that
    /// gives the rivals a bonus. All of it is on the setup screen.
    fn culture_is_hopeless_at_a_large_table(&self, g: &Game, pid: usize) -> bool {
        let table_of_ours = self.table_seats.len() > 1 && self.plays_as_a_live_seat(g, pid);
        (table_of_ours || self.large_no_barbarians_planning_game(g) && !Self::on_level_terms(g))
            && Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| rivals + 1 >= LARGE_TABLE_PLAYERS)
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    /// A no-op on any other target or without Science, and below Deity or with
    /// the gene off unless the table is large.
    pub(super) fn hand_over_the_deity_culture_lane(&mut self, g: &Game, pid: usize) {
        let at_deity = self.deity_culture_lane_takes_science && g.difficulty == "deity";
        if self.victory_target != Some(VictoryTarget::Culture)
            || !(at_deity || self.culture_is_hopeless_at_a_large_table(g, pid))
            || !g
                .victory_conditions
                .is_enabled(VictoryTarget::Science.as_str())
            || (!self.culture_is_hopeless_at_a_large_table(g, pid)
                && self.culture_clock_holds_deity_lane(g, pid))
        {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
               "Handing the Culture lane to Science";
               "{}: turn {}",
               if at_deity {
                   "deity-culture-lane-takes-science: at Deity the Culture lane won 0 of 53 live games"
               } else {
                   "a large table: the Culture lane wins almost none of its games"
               },
               g.turn);
        self.retarget(VictoryTarget::Science);
    }
}

#[cfg(test)]
mod tests;
