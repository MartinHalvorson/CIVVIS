//! A person who leads the race to space is fought long before the launch.
//!
//! The answers we had came too late or did nothing. A denial starts at the first
//! project in space, and pillaging the Spaceport by Spy cost a person no win at all:
//! with it, without it and with every rule for Spies on, the same games ended on the
//! same turns (2026-12-30). What feeds the race is peace: Research Agreements,
//! alliances, trade routes and an army nobody makes them keep.
//!
//! So a person who knows the most technologies gets no new friendship or alliance
//! from our seats once they know [`PACT_AT_PERCENT`] of the whole tree, and war from
//! [`WAR_AT_PERCENT`]. It is the war of `culture_leader_war.rs`, opened, kept and ended by
//! the same rules: no siege is sent, and a seat fights one such war at a time.
//!
//! **At tables of three and four.** Among six our Religion seat wins most games against a
//! strong person, and this war kept it from 37 of 200.
//!
//! Only a person: among named players nobody runs away like that, and the same war on
//! whoever led the technologies cost our own seat 16 of 160 games. Not in a duel, not
//! among teams, and not by a seat of a live Civilization VI game.
//! `docs/VICTORY_GENES.md`, section 12, has the tables.

use super::adaptive_early_victory::CRUSADE_MAJORS;
use super::*;

/// Percent of all technologies from which the leader gets no new pact.
const PACT_AT_PERCENT: usize = 30;

/// Percent of all technologies from which we go to war with the leader.
const WAR_AT_PERCENT: usize = 50;

impl AdvancedAi {
    /// Percent of all technologies that `rival` knows, if it is a person whose race to
    /// space we answer and nobody knows more.
    fn a_persons_space_race(&self, g: &Game, pid: usize, rival: usize) -> Option<usize> {
        let techs = |seat: usize| {
            let seen = g.observed_public_empire_stats.get(&seat);
            seen.and_then(|stats| stats.techs)
                .unwrap_or(g.players[seat].techs.len())
        };
        let answers = self.adaptive_early_victory
            && self.plays_planning_rules()
            && g.victory_conditions.science
            && g.is_human_seat(rival)
            && !g.is_human_seat(pid)
            && g.players[rival].alive
            && g.has_met(pid, rival)
            && !self.plays_as_a_live_seat(g, pid)
            && Self::rivals_without_teams(g, pid)
                .is_some_and(|rivals| (2..CRUSADE_MAJORS).contains(&rivals))
            && g.players
                .iter()
                .filter(|other| other.alive && other.is_major())
                .all(|other| techs(rival) >= techs(other.id));
        answers.then(|| 100 * techs(rival) / g.rules.techs.len().max(1))
    }

    /// Whether `rival` gets no friendship or alliance from us for its race to space.
    pub(super) fn space_race_bars_pact(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.a_persons_space_race(g, pid, rival)
            .is_some_and(|percent| percent >= PACT_AT_PERCENT)
    }

    /// Percent of all technologies of a person far enough along to be at war with us
    /// over it.
    pub(super) fn space_race_to_fight(&self, g: &Game, pid: usize, rival: usize) -> Option<i64> {
        self.a_persons_space_race(g, pid, rival)
            .filter(|&percent| percent >= WAR_AT_PERCENT)
            .map(|percent| percent as i64)
    }
}

#[cfg(test)]
mod tests;
