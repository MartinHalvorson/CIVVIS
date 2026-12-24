//! In a duel the computer defends its cities against conversion.
//!
//! A Religious Victory needs every other civilization to follow the faith. In a
//! duel that is one civilization, so a rival who plays for Religion has won as
//! soon as our own majority turns. The default player won 42% of its duels
//! against such a rival (143 of 344) and wins 56% of them with this
//! (187 of 334); a seat assigned another victory gains more, 23% to 56%.
//!
//! `faith-war-at-match-point-2` is the answer that already existed: hunt the
//! spreaders at our cities, open a defensive war when they are about to turn
//! our majority, keep two soldiers at home for it. It is off by default because
//! the screen that sets defaults seats six, where one rival's faith rarely
//! decides a game. This turns it on for the whole of a duel.
//!
//! Part of `adaptive-early-victory`. A live Civilization VI seat keeps the
//! genes it was given.
use super::*;

impl AdvancedAi {
    /// Read once a turn: the defence is asked for in places that do not see the
    /// board.
    pub(super) fn reads_the_duel(&mut self, g: &Game, pid: usize) {
        self.duel_guards_its_faith = self.adaptive_early_victory
            && g.victory_conditions.religious
            && g.players.iter().filter(|player| player.is_major()).count() == 2
            && !super::battle_planner::mirrored_board(g, pid);
    }

    /// Whether this seat plays `faith-war-at-match-point-2`: with the gene, or
    /// in a duel.
    pub(super) fn fights_the_converter(&self) -> bool {
        self.faith_war_at_match_point_2 || self.duel_guards_its_faith
    }
}

#[cfg(test)]
mod tests;
