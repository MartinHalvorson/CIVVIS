//! With four civilizations or fewer the computer defends its cities against
//! conversion.
//!
//! A Religious Victory needs every other civilization to follow the faith. The
//! fewer there are, the sooner that is done: a player who kept to Religion won 28
//! of 89 games against three default seats, 17 of 54 against two and 108 of 177
//! duels. With this it wins 3 of 67, 7 of 59 and 89 of 177.
//!
//! `faith-war-at-match-point-2` is the answer that already existed: hunt the
//! spreaders at our cities, open a defensive war when they are about to turn
//! our majority, keep two soldiers at home for it. It is off by default because
//! the screen that sets defaults seats six, where one rival's faith rarely
//! decides a game. This turns it on for the whole of a small one, unless it is
//! played in teams. `docs/VICTORY_GENES.md`, section 12, has the tables.
//!
//! Part of `adaptive-early-victory`. A live Civilization VI seat keeps the
//! genes it was given.
use super::*;

/// The most civilizations, ourselves included, one faith soon converts.
const SMALL_TABLE: usize = 4;

impl AdvancedAi {
    /// Read once a turn: the defence is asked for in places that do not see the
    /// board.
    pub(super) fn reads_the_table(&mut self, g: &Game, pid: usize) {
        self.guards_its_faith = self.adaptive_early_victory
            && g.victory_conditions.religious
            && Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| (1..SMALL_TABLE).contains(&rivals))
            && !super::battle_planner::mirrored_board(g, pid);
    }

    /// Whether this seat plays `faith-war-at-match-point-2`: with the gene, or
    /// at a small table.
    pub(super) fn fights_the_converter(&self) -> bool {
        self.faith_war_at_match_point_2 || self.guards_its_faith
    }
}

#[cfg(test)]
mod tests;
