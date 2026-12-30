//! `friendship-asks-the-embattled` (opt-in, live only): a rival that is not
//! our friend is asked for a declared friendship every few turns while it is at
//! war with another person at the table, and more often than before late in the
//! game.
//!
//! ## Why
//!
//! RHAI turns on a strategy while it is at war with any person
//! (`RH_MICRO_AT_WAR_DIPLO_PUSH`, `RH_WarDiploPush.sql`): `Declare Friendship`
//! gains 130 points with everybody else, against a cost of 50 from Neutral and
//! 100 from Unfriendly (`RH_Diplomacy.xml`). In a ten-player table with five
//! CIVVIS seats each of us is a person, so a rival attacking one seat wants the
//! other four as friends.
//!
//! Series 5 Game 7 (`rhai5-ffa-20261230T043713Z`, RHAI 5.227), our asks to a
//! rival that read Neutral:
//!
//! | The rival | Accepted |
//! | --- | ---: |
//! | at war with another of our seats | 10 of 17 |
//! | not | 0 of 22 |
//!
//! `friendship-asks-the-neutral` asks once in 30 standard turns, about 20 at
//! Online speed, so those rivals were asked twice or three times a game. Our
//! seats saw a Neutral rival at war with another person on 70 rival-turns and an
//! Unfriendly one on 310. No declared friend opened a war on us while the
//! friendship stood: over 205 logged games 0.1 wars per 1,000 rival-turns, where
//! an Unfriendly rival opens 10.4 and one that has denounced us 27.2.
//!
//! A refusal does not cool the rival: in the same games a Neutral rival at -12
//! turned Unfriendly the next turn after 85% of refused asks and 81% of turns
//! without one, and a rival refused once took the next ask as often as a new one.
//!
//! ## What the gene does
//!
//! Inert with the flag off, without `friendship-asks-the-neutral`, and on a board
//! without the host's reading (`Player::observed_diplomatic_state`).
//! - A Neutral rival at war with another person is asked every
//!   [`EMBATTLED_RETRY`] turns, and `refused-friendship-waits` does not hold it.
//! - An Unfriendly rival at war with another person is asked too, every
//!   [`COLD_RETRY`] turns. No such ask was ever sent, so the answer is unknown.
//!   The mod half is `FriendshipAsksEmbattled` (`civ6_play.build_config`).
//! - Any other Neutral rival is asked every [`COLD_RETRY`] turns from
//!   [`NEUTRAL_ANSWERS_FROM`] on. Single-seat games against older RHAI v5
//!   builds took 184 of 271 asks from then on and 3 of 50 before.
//!
//! Every other gate of `friendship_block` stands.
//!
//! ## What it does to the games on record
//!
//! Replayed on the five CIVVIS seats' turns 20 to 164 of Game 7, the asks go
//! from 39 to 91: 13 to a Neutral rival at war with another of our seats, from
//! 6, and 29 to an Unfriendly one. The simulator's moods (`--rival-mod
//! rhai-5-moods`) let no Unfriendly rival accept and do not know of the wars, so
//! they price only the shorter wait: 48 ten-player maps, 26 changed, 73.4
//! rival-turns of friendship a seat from 70.3, 1.78 cities lost a seat from 1.88
//! (z -1.5), 10 wins from 7. Only a live game shows what the Unfriendly answer.

use super::*;

/// Turns between two asks of a Neutral rival at war with another person: the
/// mod's own clock on friendship asks (`PeaceRetryTurns`).
const EMBATTLED_RETRY: u32 = 5;

/// Turns between two asks of an Unfriendly rival at war with another person, or
/// of a Neutral one at peace with every other person.
const COLD_RETRY: u32 = 10;

/// The first turn a Neutral rival at peace with the others is asked that often.
/// Every logged game was at Online speed.
const NEUTRAL_ANSWERS_FROM: u32 = 45;

impl AdvancedAi {
    /// Whether the board says a person plays `other`: named so by the export,
    /// without the computer players' bonuses, or a measured seat of a simulated
    /// table.
    fn person_plays(g: &Game, other: usize) -> bool {
        g.observed_person_rivals.contains(&other)
            || g.observed_fellow_seats.contains(&other)
            || g.handicap_exempt.contains(&other)
            || (g.seat_cheat_levels.get(&other) == Some(&0)
                && g.players[other].observed_bonus_difficulty.is_none())
    }

    /// Whether the gene is on and `other`, a computer player, is at war with a
    /// person other than us.
    pub(super) fn fights_another_person(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.friendship_asks_the_embattled
            && !Self::person_plays(g, other)
            && g.players.iter().any(|person| {
                person.id != pid
                    && person.id != other
                    && person.alive
                    && person.is_major()
                    && Self::person_plays(g, person.id)
                    && g.rivals_at_war(other, person.id)
            })
    }

    /// Turns to leave between two asks of this rival, or `None` where
    /// `friendship-asks-the-neutral` keeps its own.
    pub(super) fn embattled_friendship_retry(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
    ) -> Option<u32> {
        if !self.friendship_asks_the_embattled || Self::person_plays(g, other) {
            return None;
        }
        let neutral = g.players[other]
            .observed_diplomatic_state
            .get(&pid)
            .is_some_and(|state| state == "NEUTRAL");
        if self.fights_another_person(g, pid, other) {
            Some(if neutral { EMBATTLED_RETRY } else { COLD_RETRY })
        } else {
            (neutral && g.turn >= NEUTRAL_ANSWERS_FROM).then_some(COLD_RETRY)
        }
    }

    /// Whether this rival is asked on this gene's clock, whatever it answered
    /// last (`refused-friendship-waits`).
    pub(super) fn asks_past_a_refusal(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.neutral_rival_may_be_asked(g, pid, other)
            && self.embattled_friendship_retry(g, pid, other).is_some()
    }
}

#[cfg(test)]
mod tests;
