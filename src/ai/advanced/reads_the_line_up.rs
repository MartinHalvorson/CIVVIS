//! A free player reads the line-up (2026-12-28).
//!
//! A seat without a victory of its own splits the scarce races with the other
//! seats by its place in the lobby ([`AdvancedAi::split_opening`]). That is right
//! for a table of nothing but free seats, as a person finds one. A watched game
//! and a rating table seat named players, and most of those play for one victory:
//! SwingVote for Diplomacy, HolyRoller for Religion. The split did not count them.
//! With both at a table of six JackOfAllTrades won 8 of 91 games.
//!
//! The lobby shows who sits where, so the seats are told
//! ([`Ai::read_the_line_up`]). Where a named player already runs a scarce race,
//! the free seats leave that place to it and share out the others, from the last
//! seat on. Among five players or more a second seat on Diplomacy comes third: in
//! 30,000 tournament games one won 18% beside a first and one on Religion, a free
//! seat 12%.
//!
//! **Beside any named player nobody free plays for Culture** (2026-12-30). The named
//! ones go to war with whoever leads that race (`culture_leader_war.rs`), and a free
//! seat on it lost what they saved. It plays for Diplomacy instead, whoever else
//! does, and for Science where Diplomacy is closed. A table of free seats splits the
//! races as before.
//!
//! **Beside a person at a table of five or more** the seats of ours play for Science
//! too where Diplomacy and Religion are closed (2026-12-30). All on Culture they
//! finished after a person who went to space, and nobody was in that race with them.
//! With four players Culture comes first, and a person on Science won more games that
//! way. With Religion open our Religion seat decides such a game.
//!
//! **In a person's chair** a free seat plays for Diplomacy. The others there are
//! computers with the level's bonuses, and the split dealt it a race by the number
//! of them that sat behind it. The World Congress is the race in which their
//! yields count least. In rating tables beside one strong rival SwingVote won 189
//! of 701 games of four from Emperor up, and JackOfAllTrades 78 of 679. On a live
//! Civilization VI board nothing changes.

use super::adaptive_early_victory::CRUSADE_MAJORS;
use super::*;

/// What the lobby says of one seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatPlan {
    /// One of ours without a victory of its own.
    Free,
    /// A player known to go for this victory.
    PlaysFor(VictoryTarget),
    /// Anybody else: a person, a scripted player, one that names its victory late.
    Unknown,
}

impl AdvancedAi {
    /// Whether another seat is known to play for `lane`.
    fn is_played_for(&self, pid: usize, lane: VictoryTarget) -> bool {
        let mut seats = self.line_up.iter().enumerate();
        seats.any(|(seat, plan)| seat != pid && *plan == SeatPlan::PlaysFor(lane))
    }

    /// The race a free seat opens on because of who else is at the table.
    /// `None` where that says nothing, and the seats split the races as ever.
    pub(super) fn opening_from_the_line_up(
        &self,
        g: &Game,
        pid: usize,
        majors: usize,
    ) -> Option<VictoryTarget> {
        use VictoryTarget::{Culture, Diplomacy, Religion, Science};
        let rules = &g.victory_conditions;
        if !rules.diplomatic {
            return (rules.science
                && !g.is_human_seat(pid)
                && (self.leaves_the_culture_race(pid)
                    || majors > CRUSADE_MAJORS
                        && !rules.religious
                        && self.a_person_plays_unannounced(g))
                && Self::split_opening(g, pid, majors) == Some(Culture))
            .then_some(Science);
        }
        if g.is_human_seat(pid) {
            return (!self.is_played_for(pid, Diplomacy)).then_some(Diplomacy);
        }
        let mut races = Self::scarce_races(g, majors).to_vec();
        if majors > CRUSADE_MAJORS && races.len() == 2 {
            races.push(Diplomacy);
        }
        let open = races.len();
        for lane in [Diplomacy, Religion] {
            if self.is_played_for(pid, lane) {
                if let Some(place) = races.iter().position(|race| *race == lane) {
                    races.remove(place);
                }
            }
        }
        if races.len() == open {
            return (Self::split_opening(g, pid, majors) == Some(Culture)
                && self.leaves_the_culture_race(pid))
            .then_some(Diplomacy);
        }
        races.retain(|race| rules.is_enabled(race.as_str()));
        let free_after = self
            .line_up
            .iter()
            .skip(pid + 1)
            .filter(|plan| **plan == SeatPlan::Free)
            .count();
        races
            .get(free_after)
            .copied()
            .filter(|race| *race != Religion || Self::may_found(g, pid, majors))
            .or(if self.leaves_the_culture_race(pid) {
                Some(Diplomacy)
            } else {
                rules.culture.then_some(Culture)
            })
    }

    /// Whether this is a game with a person in it, where nobody said who sits where.
    /// All the others are free seats of ours.
    fn a_person_plays_unannounced(&self, g: &Game) -> bool {
        self.plays_planning_rules() && self.line_up.is_empty() && !g.human_seats.is_empty()
    }

    /// Whether a named player is at the table. It fights whoever leads the Culture
    /// race ([`AdvancedAi::answers_an_ordinary_leader`]), a free seat too.
    fn leaves_the_culture_race(&self, pid: usize) -> bool {
        let mut seats = self.line_up.iter().enumerate();
        self.plays_planning_rules()
            && seats.any(|(seat, plan)| seat != pid && matches!(plan, SeatPlan::PlaysFor(_)))
    }
}

#[cfg(test)]
mod tests;
