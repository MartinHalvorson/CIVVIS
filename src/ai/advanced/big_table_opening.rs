//! What a free seat opens on at a big table (2026-12-30).
//!
//! A seat without a victory of its own opened on Culture at any table of five or
//! more on level terms. Among ten that is one of the weakest races: its leader
//! must out-draw the best of nine others, and all of them can answer it.
//!
//! **Among ten or more it races for Science** from the first turn, and stays on it
//! however it stands ([`AdvancedAi::the_space_race_decides`]). Building first and
//! naming a victory at turn 120 won more than Culture too, and less than this.
//!
//! **Among eight or nine it builds first** ([`AdvancedAi::play_industry_first`])
//! where neither Religion nor the World Congress can end the game, and names
//! Science at turn 120. With either open, eight gained nothing by it (10.8% to
//! 12.2%, z 0.6) and open as before.
//!
//! A seat that its place or the line-up gives Diplomacy or Religion keeps that
//! race: beside named players at a standard table of ten Diplomacy won it 24.5% of
//! its seats and building first 16.2% of the same ones. `docs/VICTORY_GENES.md`,
//! section 12, has the tables. A level with a bonus, a start after the Classical
//! era, teams and a live board open as before.

use super::adaptive_early_victory::MEDIEVAL;
use super::*;

/// How many players make a table at which a free seat builds first, where neither
/// Religion nor the World Congress can end the game.
const BIG_TABLE: usize = 8;

impl AdvancedAi {
    /// Whether a free seat about to open on Culture plays for Science instead,
    /// and stays on it ([`AdvancedAi::the_space_race_decides`]).
    pub(super) fn races_for_space_at_a_big_table(
        g: &Game,
        pid: usize,
        opening: VictoryTarget,
    ) -> bool {
        opening == VictoryTarget::Culture
            && g.world_era < MEDIEVAL
            && Self::the_space_race_decides(g, pid)
    }

    /// Whether a free seat about to open on Culture builds first instead, and has
    /// now been told to.
    pub(super) fn builds_first_at_a_big_table(
        &mut self,
        g: &Game,
        pid: usize,
        opening: VictoryTarget,
    ) -> bool {
        let rules = &g.victory_conditions;
        let builds = opening == VictoryTarget::Culture
            && rules.science
            && !(rules.religious || rules.diplomatic)
            && g.world_era < MEDIEVAL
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
