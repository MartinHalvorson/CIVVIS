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
//! race until turn 120 Online, then Science.

use super::*;

/// The smallest table at which a free seat builds first.
const BIG_TABLE: usize = 8;

impl AdvancedAi {
    /// Whether a free seat about to open on `opening` builds first instead, and
    /// has now been told to.
    pub(super) fn builds_first_at_a_big_table(
        &mut self,
        g: &Game,
        pid: usize,
        opening: VictoryTarget,
    ) -> bool {
        let builds = opening == VictoryTarget::Culture
            && g.victory_conditions.science
            && Self::on_level_terms(g)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals + 1 >= BIG_TABLE);
        if builds {
            self.play_industry_first();
        }
        builds
    }
}

#[cfg(test)]
mod tests;
