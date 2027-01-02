//! `friendship-asks-the-neutral` (opt-in, live only): a rival the host reads
//! as Neutral is asked for a declared friendship too, once, on the turn we
//! meet it.
//!
//! ## Why
//!
//! 68 live six-player games against RHAI v5, 2026-12-20 to 12-21, read from
//! the `state` rows of their ledger runs:
//! - 23 of the 25 Lv 8 Deity games lost a city, half of them by turn 71, to
//!   rivals at four to eight times our military. The one win was never
//!   attacked.
//! - 22 of the 88 rivals that were ever a declared friend went to war with
//!   us, against 144 of the 225 that never were.
//! - 266 of 308 first contacts ended their turn Neutral, and most read
//!   Unfriendly the turn after. At an opinion of -5 or better 45% turned
//!   Friendly; at -6 or worse 1% did (the shipped `DiplomaticStateTransitions`
//!   lets Neutral rise to Friendly only from -5). At Deity 12 of 95 contacts
//!   stood at -5 or better. An Unfriendly rival under +5 almost never warms.
//!
//! So a Deity rival is within reach for one turn, and on that turn nothing
//! asks it: `friendship_block` and the agent mod both hold an ask to a rival
//! that is not Friendly. Both rest on the shipped worth of the action
//! (`DiplomaticStateActions`: 15 from Friendly, -10 from Neutral, -40 from
//! Unfriendly), which is one term of the leader's answer. No ask to a Neutral
//! rival was ever sent, so what it answers is unknown; this gene finds out.
//!
//! ## What the gene does
//!
//! Inert with the flag off, and on a native board, which carries no host
//! reading (`Player::observed_diplomatic_state`).
//! - `friendship_block` lets a Neutral rival through. Every other gate stands
//!   (war, denouncement, the racer, the converter, a pending deal).
//! - The ask does not wait for the three-turn cadence, and a Neutral rival is
//!   asked before a Friendly one, which can be asked next turn as well.
//! - Our Delegation goes first: it is worth +3 opinion for certain, and an
//!   ask that shared its frame with one was accepted 3 times in 32
//!   (`tribute-and-friendship-land`). The friendship is asked on a later
//!   frame, or at once when no mission can be sent.
//!   The mod opens that frame itself (reason `contact`): 49 of 298 Neutral
//!   contacts of 2026-12-20 to 22 fell on the turn's last frame, and Immortal
//!   civvis-t12-20261222T090359Z lost the Inca that way at t117.
//! - A Neutral rival is asked once in [`NEUTRAL_FRIENDSHIP_RETRY`] standard
//!   turns. The mod keeps that ask on its own clock, so a refusal does not
//!   hold back the ask of a rival that turns Friendly the next turn.
//!
//! The mod half is `FriendshipAsksNeutral` (`civ6_play.build_config`); its
//! ledger reason is `friendship_asked_neutral`, beside `friendship_asked`.
//! `Kind::OptIn`.

use super::*;
use crate::game::{DELEGATION_GOLD, EMBASSY_GOLD};

/// Standard turns before the same rival, still or again Neutral, is asked
/// again.
pub(super) const NEUTRAL_FRIENDSHIP_RETRY: u32 = 30;

/// Turns before the same rival is sent another Gold gift; the mod's
/// `TributeRetryTurns` default.
const FRIEND_GIFT_RETRY: u32 = 30;

impl AdvancedAi {
    /// Whether the host reads `other` as Neutral toward us and the gene is on.
    /// `friendship-asks-the-embattled` adds an Unfriendly rival at war with
    /// another person, or whose war with us has just ended.
    pub(super) fn neutral_rival_may_be_asked(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.friendship_asks_the_neutral
            && g.players[other]
                .observed_diplomatic_state
                .get(&pid)
                .is_some_and(|state| {
                    state == "NEUTRAL"
                        || state == "UNFRIENDLY"
                            && (self.fights_another_person(g, pid, other)
                                || self.peace_is_new(g, pid, other))
                })
    }

    /// Why a Neutral rival waits this frame, or `None` when it may be asked.
    pub(super) fn neutral_friendship_wait(
        &self,
        g: &Game,
        pid: usize,
        other: usize,
        pact_just_ended: bool,
    ) -> Option<&'static str> {
        let retry = self
            .embattled_friendship_retry(g, pid, other)
            .unwrap_or_else(|| g.standard_duration(NEUTRAL_FRIENDSHIP_RETRY));
        if self
            .neutral_friendships_asked
            .borrow()
            .get(&other)
            .is_some_and(|asked| g.turn.saturating_sub(*asked) < retry)
        {
            return Some("friendship-asks-the-neutral: this Neutral rival was asked already");
        }
        if self.friend_gift_expected.get() == Some(other) {
            return Some("friendship-asks-the-neutral: our Gold gift goes first");
        }
        // A new peace does not last until the frame after our Delegation.
        // Nor does a pact that has just run out: of 16 partners in the 18 filmed
        // Series 5 games that waited for our Delegation then, none was asked in
        // the next five turns and nine were at war with us within twenty.
        if pact_just_ended || self.peace_is_new(g, pid, other) {
            return None;
        }
        // The friendship step runs before the mission step of the same pass,
        // and `mission_partner_open` reads false once a mission stands or was
        // asked, so this holds the ask for the one frame that sends it.
        self.mission_goes_first(g, pid, other)
            .then_some("friendship-asks-the-neutral: our Delegation goes first")
    }

    /// Let a mission we can pay for go before the gift or friendship ask.
    /// On Online speed the host charges 10 Gold for a Delegation. With 16
    /// Gold in hand at turn 25 of Series 5 Game 4, the Science seat sent one
    /// and had 6 left. Diplomatic Service replaces it with an Embassy.
    pub fn mission_goes_first(&self, g: &Game, pid: usize, other: usize) -> bool {
        let standard = if g.players[pid]
            .civics
            .contains(&crate::name!("diplomatic_service"))
        {
            EMBASSY_GOLD
        } else {
            DELEGATION_GOLD
        };
        g.players[pid].gold >= g.diplomatic_mission_gold(standard)
            && self.mission_cadence_due(g, pid)
            && self.mission_partner_open(g, pid, other)
    }
}

/// The live bridge's Gold gifts (`civvis_orders::friend_price`).
impl AdvancedAi {
    /// The Neutral seat this frame's gift is meant for, or none.
    pub fn expect_friend_gift(&self, seat: Option<usize>) {
        self.friend_gift_expected.set(seat);
    }

    /// Whether that gift grants our Open Borders too
    /// (`friend-gift-grants-borders`).
    pub fn friend_gift_grants_borders_enabled(&self) -> bool {
        self.friend_gift_grants_borders
    }

    /// Whether host player `player` was sent a gift inside the retry window.
    pub fn friend_gift_sent_lately(&self, player: usize, turn: u32) -> bool {
        self.friend_gifts_sent
            .borrow()
            .get(&player)
            .is_some_and(|sent| turn.saturating_sub(*sent) < FRIEND_GIFT_RETRY)
    }

    /// Remember the gift, sent or refused: it is ordered once.
    pub fn note_friend_gift(&self, player: usize, turn: u32) {
        self.friend_gifts_sent.borrow_mut().insert(player, turn);
    }
}

#[cfg(test)]
mod tests;
