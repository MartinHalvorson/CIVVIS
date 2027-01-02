//! `refused-friendship-waits` (opt-in): a major whose last friendship ask
//! the host refused is not asked again for [`REFUSED_FRIENDSHIP_WAIT_TURNS`]
//! turns. The other majors are asked meanwhile, as before.
//!
//! **Why (self-play duel `selfplay-duel-20261127T0654Z`, 2026-11-27, two
//! CIVVIS seats on one hotseat table).** Seat p1 (`score-seat-keeps-friends`,
//! which asks every turn) asked seat p0 for a friendship on every turn from
//! 51 to 89, two or three times a turn: 105 journal offers. None landed:
//! the mod refused 32 at once (`friendship_not_offered`) and the order
//! channel read 33 `not_friends` verdicts, on turns 51-53, 63-65, 75-77 and
//! 87-89. The bridge's refused-order rule (three identical failures withhold
//! an order for ten turns) only spaced those bursts, and the seat asked
//! nobody else in between: the refused major stayed its first choice and
//! the withheld order went nowhere. A friendship the host refused does not become likelier the next
//! turn: the host's leaders befriend only from Friendly, a human seat never
//! answers in the turn it is asked, and the mod's own window refuses a
//! repeat for five turns.
//!
//! **The rule.** The live bridge hands the seat, each frame, the turn of each
//! major's latest refused friendship ask (the order channel's own verdicts,
//! `HostOrderRefusals::failed_on`, mapped to this board's seats). While fewer
//! than [`REFUSED_FRIENDSHIP_WAIT_TURNS`] turns have passed since it,
//! `friendship_block` names this gene and the major is no candidate; the
//! rest of the choice (`befriend-the-strongest`, `score-seat-keeps-friends`,
//! `friendship-keeps-the-peace`'s renewal) is unchanged. A verified ask clears
//! the channel's record and so the wait. A refusal given while Neutral does not
//! hold back a rival that reads Friendly now (`friendship_refusals.rs`): the
//! host turns most of them Friendly the turn after a friendship runs out.
//! A native board is handed nothing.
//!
//! **A computer player that still reads Friendly waits half as long**
//! (2026-12-31, [`FRIENDLY_REFUSAL_WAIT_TURNS`]). It answers each ask anew: in the
//! filmed games against RHAI of that month 29 of 67 took our friendship on an ask that
//! followed a refusal they gave while Friendly. The warmth passes, though. In the
//! ten-player games of 12-28 to 12-31 65 of them refused; 85% still read Friendly on the
//! fifth turn after, and by the tenth one in nine was at war with us. Nothing changes for
//! a person or a colder leader.
//! Off, nothing is read. Grep the journal for `refused-friendship-waits:`.

use super::*;

/// Turns after a refused friendship ask in which that major is not asked
/// again: the order channel's own cooldown (`ORDER_REFUSAL_COOLDOWN_TURNS`),
/// which keeps the refusal on record exactly as long.
pub(crate) const REFUSED_FRIENDSHIP_WAIT_TURNS: u32 = 10;

/// The same for a computer player that reads Friendly now: the mod's own clock on
/// friendship asks (`PeaceRetryTurns`), so no earlier ask would cross.
pub(crate) const FRIENDLY_REFUSAL_WAIT_TURNS: u32 = 5;

impl AdvancedAi {
    /// `refused-friendship-waits`: the turn of each major's latest refused
    /// friendship ask, by this board's seat. The live bridge sets it every
    /// frame; nothing else does.
    pub fn set_refused_friendships(&mut self, refused: BTreeMap<usize, u32>) {
        self.refused_friendships = refused;
    }

    /// The majors whose friendship ask never leaves the bridge, by this board's
    /// seat: at a Hot Seat table a person's seat cannot ask another person for
    /// one. The planner asks one major a turn, the nearest first, so without this
    /// it spent that ask on a seat of ours and asked no rival. In Series 5 Games
    /// 13 to 17 a RHAI rival stood Friendly without a pact on 574 rival-turns; on
    /// 159 of them the seat asked only other seats of ours, and in Game 17
    /// CultureShock did so from turn 127 to 132 while Australia, the strongest
    /// rival, stood Friendly. The live bridge sets it every frame.
    pub fn set_unheard_friendships(&mut self, unheard: BTreeSet<usize>) {
        self.unheard_friendships = unheard;
    }

    /// Whether the bridge would drop a friendship ask to `other`.
    pub(super) fn friendship_goes_unheard(&self, other: usize) -> bool {
        self.unheard_friendships.contains(&other)
    }

    /// Whether `refused-friendship-waits` keeps `other` out of this turn's
    /// friendship ask. False with the gene off.
    pub(super) fn refused_friendship_waits_for(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.refused_friendship_waits {
            return false;
        }
        let Some(&refused) = self.refused_friendships.get(&other) else {
            return false;
        };
        let friendly = g.players[other]
            .observed_diplomatic_state
            .get(&pid)
            .is_some_and(|state| state == "FRIENDLY");
        let wait = if friendly && !Self::person_plays(g, other) {
            FRIENDLY_REFUSAL_WAIT_TURNS
        } else {
            REFUSED_FRIENDSHIP_WAIT_TURNS
        };
        refused <= g.turn && g.turn - refused < wait
    }
}

#[cfg(test)]
mod tests;
