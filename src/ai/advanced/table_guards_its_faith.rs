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
//! That answer waits until the faith is one civilization from winning. Against
//! a computer with a higher level's bonuses it comes too late: at King one such
//! Religion seat beat three of ours in 49 of 80 games, around turn 109, and at
//! Deity in 53 of 60, around turn 80. Its Missionaries are among us from turn 25
//! and by then we have signed a friendship with it, which keeps our soldiers
//! from removing them. So with three or four civilizations a founder with more
//! bonuses than ours gets no friendship, the war opens at the first city that
//! turns, and there is a soldier at home for each city while its spreaders are
//! near. On level terms that costs more than it saves and nothing changes.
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

    /// Whether `rival` is met before its faith is close to winning: it plays
    /// with more bonuses than we do, and we are not alone against it. In a duel
    /// the early war won no more games.
    pub(super) fn meets_the_converter_early(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.guards_its_faith
            && g.handicap_yield_pct(rival).production > g.handicap_yield_pct(pid).production
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
    }

    /// Whether `faith`, which `rival` founded, has begun to turn the table and
    /// has not turned us: a city of ours leans to it, or a third civilization
    /// follows it.
    pub(super) fn conversion_has_begun(g: &Game, pid: usize, rival: usize, faith: &str) -> bool {
        !g.civ_follows_religion(pid, faith)
            && (Self::our_cities_on_the_faith(g, pid, faith) > 0
                || g.players.iter().any(|other| {
                    other.alive
                        && other.is_major()
                        && other.id != pid
                        && other.id != rival
                        && g.civ_follows_religion(other.id, faith)
                }))
    }
}

#[cfg(test)]
mod tests;
