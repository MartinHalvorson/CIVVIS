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
//! - An Unfriendly rival at war with another person is asked too, as often. No
//!   such ask was sent before Series 5 Game 9, so the answer is unknown. The mod
//!   half is `FriendshipAsksEmbattled` (`civ6_play.build_config`).
//! - Any other Neutral rival is asked every [`COLD_RETRY`] turns from
//!   [`NEUTRAL_ANSWERS_FROM`] on. Single-seat games against older RHAI v5
//!   builds took 184 of 271 asks from then on and 3 of 50 before.
//!
//! - A rival whose war with us ended this turn or the turn before is asked at
//!   once, before anybody else.
//!
//! - A rival at war with another person is asked before one that is not.
//!
//! Every other gate of `friendship_block` stands.
//!
//! ## How long the war has run
//!
//! Every ask of a rival that read Neutral in Series 5 Games 7 to 9 (Game 9 to turn
//! 70), by the turns that rival had been at war with another of our seats:
//!
//! | Turns at war | Accepted |
//! | --- | ---: |
//! | no such war | 3 of 57 |
//! | 1 | 0 of 3 |
//! | 2 to 5 | 1 of 2 |
//! | 6 or more | 10 of 14 |
//!
//! Counted by spells instead (five turns or more into such a war, the rival still
//! Neutral or Unfriendly): of 15 Neutral spells with an ask 10 ended in a declared
//! friendship or an alliance, of 17 without one none did. 51 of 52 Unfriendly
//! spells went without an ask; 16 of those ended with the rival denouncing us and
//! 6 with its war on us. These wars often end within ten turns, so the ten turns an
//! Unfriendly rival used to wait after an ask on the war's first turn let most of
//! the spell pass. It now waits [`EMBATTLED_RETRY`] turns like a Neutral one.
//!
//! Replayed frame by frame on Games 7 and 8 and Game 9 to turn 76, with the rule
//! `friendship-spares-the-converter` off as it is at this table, 27 of 54
//! Unfriendly spells get an ask, from 17.
//!
//! ## At the peace
//!
//! A rival at war with us is under that same strategy until its next turn, and
//! peace is signed on ours. In Series 5 Games 7 and 8 the rival read Unfriendly
//! on the first board after 40 of 44 such peaces. By its own next turn 22 had
//! denounced us and 4 had declared war again (Better Balanced Game cuts the
//! shipped ten turns of peace to one), and neither can be asked. Half of those
//! wars came back within six turns. So the turn of the peace is the one chance.
//!
//! Replayed frame by frame on Game 7 (turns 20 to 164, 1,796 boards), the seats ask
//! after 27 of 42 peaces, from 13. The rest had denounced us by then or stand
//! behind another gate, mostly `culture_leader_bars_pact`.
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

/// Turns between two asks of a rival at war with another person: the mod's own
/// clock on friendship asks (`PeaceRetryTurns`).
const EMBATTLED_RETRY: u32 = 5;

/// Turns between two asks of a Neutral rival at peace with every other person.
const COLD_RETRY: u32 = 10;

/// The first turn a Neutral rival at peace with the others is asked that often.
/// Every logged game was at Online speed.
const NEUTRAL_ANSWERS_FROM: u32 = 45;

/// Turns after the last one of a war in which the peace is new. The next turn
/// counts: some peaces are first seen then.
const NEW_PEACE: u32 = 1;

impl AdvancedAi {
    /// Remember who is at war with us, for [`Self::peace_is_new`].
    pub(super) fn note_wars_for_friendship(&self, g: &Game, pid: usize) {
        if !self.friendship_asks_the_embattled {
            return;
        }
        let mut seen = self.last_seen_at_war.borrow_mut();
        for other in g.players.iter().filter(|other| other.is_major()) {
            if other.id != pid && g.is_at_war(pid, other.id) {
                seen.insert(other.id, g.turn);
            }
        }
    }

    /// Whether the gene is on and a computer player's war with us ended this
    /// turn or the turn before.
    pub(super) fn peace_is_new(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.friendship_asks_the_embattled
            && !g.is_at_war(pid, other)
            && !Self::person_plays(g, other)
            && self
                .last_seen_at_war
                .borrow()
                .get(&other)
                .is_some_and(|last| g.turn.saturating_sub(*last) <= NEW_PEACE)
    }

    /// Whether the board says a person plays `other`: named so by the export,
    /// without the computer players' bonuses, or a measured seat of a simulated
    /// table.
    pub(super) fn person_plays(g: &Game, other: usize) -> bool {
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
        if self.peace_is_new(g, pid, other) {
            // Once for this peace, whatever was asked before the war.
            Some(NEW_PEACE + 1)
        } else if self.fights_another_person(g, pid, other) {
            Some(EMBATTLED_RETRY)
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
