//! Beside a person the computer seats leave Religion to the one that plays for
//! it (2026-12-27).
//!
//! The lobby deals one computer seat Diplomacy, one Religion and the rest
//! Culture ([`AdvancedAi::split_opening`]). The Culture and Diplomacy seats still
//! raced for a Prophet, for the beliefs, and founded a religion in 60 to 80 games
//! of 100. The Religion seat leaves its race once a rival it has met holds to a
//! faith of its own. So the table spoiled its own crusade: in six-player games it
//! was still played for at the end in 84 of 520, and won 6.
//!
//! With the rule the other seats found no religion, and the Religion seat plays
//! its race to the end. A strong person was stood in for by a seat with King's
//! bonuses that nobody else had. With every victory open and six players it won
//! 61 of 120 games without the rule and 15 with it, on the same maps.
//! `docs/VICTORY_GENES.md`, section 12, has the table.
//!
//! With only one founder of their own the seats turn sooner to the person's
//! faith: a strong Religion player won 12 of 24 games, 10 before. So they answer
//! that faith as they do a stronger founder's (`table_guards_its_faith`): no
//! friendship with the person, soldiers at home against the Missionaries, and
//! war at the first city that turns. With that it was 2.
//!
//! Up to four players the other seats still fought that crusade: a small table
//! answered every founder, and the last of our own seats went to war with ours.
//! Since 2026-12-31 they leave it alone there too, as larger tables did
//! ([`AdvancedAi::is_our_tables_faith`]). A strong person won 187 of 300 games
//! before and 128 with it.
//!
//! It holds beside two people too, where computers outnumber them: with six
//! players two such seats won 94 of 120 games without the rule and 77 with it.
//! With four they won 98 and 104, so there it is off.
//!
//! In a game among computers a seat that founds nothing hands the game to
//! another, so there it is off. With Religion closed, in teams, where no computer
//! seat is dealt Religion and on a live Civilization VI board nothing changes,
//! unless the seats are told that they are all ours (`a_race_each.rs`). A seat
//! with a religion already keeps it.

use super::adaptive_early_victory::CRUSADE_MAJORS;
use super::*;

impl AdvancedAi {
    /// Whether people are at the table, more computers than people are, and one
    /// of the computer seats was dealt Religion. Asked once, when the seats open.
    pub(super) fn a_computer_plays_for_religion(g: &Game, pid: usize) -> bool {
        let majors = || g.players.iter().filter(|p| p.is_major());
        let people = majors().filter(|p| g.is_human_seat(p.id)).count();
        g.victory_conditions.religious
            && !g.is_human_seat(pid)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
            && !super::battle_planner::mirrored_board(g, pid)
            && (1..=(majors().count() - 1) / 2).contains(&people)
            && majors()
                .filter(|p| p.alive && !g.is_human_seat(p.id))
                .any(|p| {
                    Self::split_opening(g, p.id, majors().count()) == Some(VictoryTarget::Religion)
                })
    }

    /// Whether this seat leaves the Great Prophets to the seat that plays for
    /// Religion.
    pub(super) fn leaves_the_prophets(&self, g: &Game, pid: usize) -> bool {
        self.table_has_one_faith
            && g.players[pid].religion.is_none()
            && self.victory_target != Some(VictoryTarget::Religion)
    }

    /// TRIAL, not for merging. Whether this seat races for a Great Prophet only to keep it
    /// from the person: a held Prophet fills a religion's place, and this seat founds none.
    /// Only where our seats can fill every place, and until the person has one.
    pub(super) fn takes_a_prophet_from_the_person(&self, g: &Game, pid: usize) -> bool {
        let majors = || g.players.iter().filter(|p| p.is_major() && p.alive);
        let ours = majors().filter(|p| !g.is_human_seat(p.id)).count();
        self.plays_planning_rules()
            && self.leaves_the_prophets(g, pid)
            && !g.players[pid].prophet_pending
            && majors().count() <= CRUSADE_MAJORS
            && ours >= g.max_religions()
            && majors()
                .filter(|p| g.is_human_seat(p.id))
                .all(|p| p.religion.is_none() && !p.prophet_pending)
    }

    /// Whether a religion `rival` founded is the one our own table plays for: this
    /// seat was told its table, one at it plays for Religion, and every computer
    /// seat is of that table. Where Civilization VI plays some of the rivals itself
    /// a founder may be one of those, so there it is nobody's. Our own games tell
    /// no seat its table; see [`Self::is_a_free_seat_beside_a_person`].
    pub(super) fn is_our_tables_faith(&self, g: &Game, rival: usize) -> bool {
        if !self.table_has_one_faith || g.is_human_seat(rival) {
            return false;
        }
        let told = self.table_seats.len();
        if told < 2 {
            return self.is_a_free_seat_beside_a_person(g, rival);
        }
        let majors = || g.players.iter().filter(|p| p.is_major());
        let people = majors().filter(|p| g.is_human_seat(p.id)).count();
        // A person is known for one only once met, and there is always one.
        majors().count() - people.max(1) <= told
    }

    /// Whether a person plays among four or fewer and `rival` is one of the free
    /// computer seats beside them. The line-up says who is free; a game with a person
    /// in it announces nobody, and every computer seat there is a free one. Larger
    /// tables answer no founder of their own anyway (`table_guards_its_faith.rs`), and
    /// with six the rest of it won nothing: a strong person had 19 of 100 games and 21.
    fn is_a_free_seat_beside_a_person(&self, g: &Game, rival: usize) -> bool {
        let is_free = |seat: usize| self.line_up.get(seat) == Some(&SeatPlan::Free);
        self.plays_planning_rules()
            && !g.human_seats.is_empty()
            && g.players.iter().filter(|p| p.is_major()).count() <= CRUSADE_MAJORS
            && (self.line_up.is_empty() || is_free(rival))
    }

    /// The same as [`Self::is_our_tables_faith`], asked of a religion by its name.
    pub(super) fn our_table_plays_for(&self, g: &Game, faith: &str) -> bool {
        let founded = |p: &&crate::game::Player| p.religion.as_deref() == Some(faith);
        self.table_has_one_faith
            && g.players
                .iter()
                .find(founded)
                .is_some_and(|founder| self.is_our_tables_faith(g, founder.id))
    }

    /// Whether `rival` is the person beside such a table and has founded a
    /// religion. The seats answer it as they do a stronger founder's
    /// ([`AdvancedAi::meets_the_converter_early`]).
    pub(super) fn is_the_persons_faith(&self, g: &Game, rival: usize) -> bool {
        self.table_has_one_faith && g.is_human_seat(rival) && g.players[rival].religion.is_some()
    }

    pub(super) fn has_met_the_persons_faith(&self, g: &Game, pid: usize) -> bool {
        g.human_seats
            .iter()
            .any(|&rival| g.has_met(pid, rival) && self.is_the_persons_faith(g, rival))
    }
}

#[cfg(test)]
mod tests;
