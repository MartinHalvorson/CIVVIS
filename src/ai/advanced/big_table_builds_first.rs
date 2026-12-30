//! At a big table a free seat builds first and names its victory late
//! (2026-12-30).
//!
//! A seat without a victory of its own opened on Culture at any table of five or
//! more on level terms. Among ten it is one of the weakest races. The victories
//! there are dealt at random, so the rows already played are the experiment: at
//! the league's ten-seat table a free seat won 65 of 1,144, a seat told to build
//! first and choose late ([`AdvancedAi::play_industry_first`]) 265 of 1,132. The
//! 10,000-game batch of 2026-12-30, with random genomes, says the same: 10.8% of
//! 8,769 and 22.5% of 8,612.
//!
//! So where the opening would be Culture, such a seat plays that plan instead: no
//! race until turn 120 Online, then Science. It does so too where the lobby shows
//! named players and, with Diplomacy closed, the line-up sends the seat to Science
//! (`reads_the_line_up.rs`). One that the line-up gives Diplomacy or Religion plays
//! for that: at a standard table of ten Diplomacy won it 24.5% of its seats and
//! this plan 16.2% of the same ones.
//!
//! Games won by free seats, the same maps with and without the rule:
//!
//! | Table | Before | With it | z |
//! |---|---:|---:|---:|
//! | League, 10 players, goals dealt evenly | 4.6% | 20.3% | 6.2 |
//! | League, 10 players, three in four of them free | 6.3% | 10.2% | 7.0 |
//! | Standard, 12 players | 6.2% | 16.0% | 4.5 |
//! | Standard, 10 players, no Religion or Diplomacy | 4.5% | 15.6% | 3.9 |
//! | Standard, 8 players, no Religion or Diplomacy | 5.0% | 20.5% | 5.0 |
//! | Standard, 8 players | 10.8% | 12.2% | 0.6 |
//!
//! The last is why it starts at ten where the World Congress can end the game. In
//! the second the strangers fell from 20.7% to 9.4%, so our own computers do not
//! get in each other's way.

use super::adaptive_early_victory::MEDIEVAL;
use super::*;

/// How many players make a big table.
const BIG_TABLE: usize = 10;
/// The same where neither Religion nor the World Congress can end the game.
const BIG_TABLE_WITHOUT_THEM: usize = 8;

impl AdvancedAi {
    /// Whether a free seat about to open on `opening` builds first instead, and
    /// has now been told to.
    pub(super) fn builds_first_at_a_big_table(
        &mut self,
        g: &Game,
        pid: usize,
        opening: VictoryTarget,
    ) -> bool {
        let Some(rivals) = Self::rivals_without_teams(g, pid) else {
            return false;
        };
        let majors = rivals + 1;
        let rules = &g.victory_conditions;
        let big = if rules.religious || rules.diplomatic {
            BIG_TABLE
        } else {
            BIG_TABLE_WITHOUT_THEM
        };
        let builds = majors >= big
            && rules.science
            && g.world_era < MEDIEVAL
            && Self::on_level_terms(g)
            && (opening == VictoryTarget::Culture
                || self.was_sent_to_science(g, pid, majors, opening));
        if builds {
            self.play_industry_first();
        }
        builds
    }

    /// Whether this seat's place deals it Culture and the line-up sent it to Science.
    fn was_sent_to_science(
        &self,
        g: &Game,
        pid: usize,
        majors: usize,
        opening: VictoryTarget,
    ) -> bool {
        opening == VictoryTarget::Science
            && !self.line_up.is_empty()
            && !g.is_human_seat(pid)
            && Self::split_opening(g, pid, majors) == Some(VictoryTarget::Culture)
    }
}

#[cfg(test)]
mod tests;
