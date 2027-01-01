//! A declared friend stronger than we are becomes our ally before the friendship runs
//! out, whatever race it leads.
//!
//! ## Why
//!
//! A friendship lasts 20 turns at Online speed. Series 5 Games 9 to 12 (20 filmed seats
//! of ours, RHAI 5.227 on five others) saw 62 wars opened on our seats by turn 125. By how
//! the rival stood the turn before: a friend or ally opened 5 in 2,710 rival-turns, a
//! Neutral one 13 in 984, an Unfriendly one 17 in 1,053, one that had denounced us 24 in
//! 858. About 20 came within eight turns of the end of a friendship.
//!
//! An alliance, open from Civil Service, is the one way to carry the peace past that end:
//! the host renews no friendship while it stands, and a lapsed one leaves the rival
//! Neutral or Unfriendly as a rule. In the same games:
//!
//! | A friendship with Civil Service known | Friendships | War within 12 turns of its end |
//! | --- | ---: | ---: |
//! | we asked for an alliance and got it | 22 | 0 |
//! | we asked and were refused | 9 | 3 |
//! | we never asked | 72 | 15 |
//!
//! The host offered at least one kind of alliance in 70 of those 81 lapsed friendships, on
//! 12 of their 20 turns in the median. Today's decider, asked about one such turn of 67 of
//! them, says why it did not ask: the friend was ahead of us in technology (46), drew
//! tourists (34), had wronged us in an earlier war (23) or led the Culture race (14). Those
//! bars keep yields from a rival and keep a war on it legal, and they leave us without a
//! pact when the friendship ends. With this rule the last ten turns hold an ask of that
//! very friend in 38 of the 70, where 4 of the 67 had no bar at all before.
//!
//! What a seat gains by being left alone, on 240 simulated maps of the Series 5 table:
//! 72 CIVVIS wins of 100 where nobody may open a Surprise War on our five seats, 42 where
//! they may.
//!
//! ## What it does
//!
//! On the large tables without barbarians only. A declared friend, not a person, whose
//! army is stronger than ours and whom we plan no war on:
//! - passes the bars above; a Research Alliance is still kept from a science threat;
//! - is asked in the last [`ASK_BEFORE_THE_END`] turns of the friendship, so that the two
//!   pacts run one after the other;
//! - comes before every other partner, the friendship that ends first before the rest;
//! - is asked again [`SHIELD_RETRY`] turns after a refusal, not thirty.
//!
//! Every other gate of `propose_strategic_alliance` stands: a rival about to win, the
//! target of a campaign, a faith that threatens our veto, one alliance of each kind.

use super::*;

/// Turns of the friendship left when a stronger friend is asked for an alliance.
const ASK_BEFORE_THE_END: u32 = 10;

/// Turns between two asks of a stronger friend: the mod's own clock on them
/// (`AllianceRetryTurns`).
pub(super) const SHIELD_RETRY: u32 = 5;

impl AdvancedAi {
    /// Whether an alliance with `other` is worth its price for the peace alone: a declared
    /// friend stronger than we are, whom we plan no war on. A person who runs away with the
    /// game is answered as before (`culture_leader_bars_pact`).
    pub(super) fn an_ally_would_shield_us(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.large_no_barbarians_planning_game(g)
            && g.are_friends(pid, other)
            && !g.is_human_seat(other)
            && !Self::person_plays(g, other)
            && g.military_power(other) > g.military_power(pid)
            && !self.campaign_bars_pact(g, pid, other)
    }

    /// Turns the friendship with such a friend still keeps the peace.
    fn shielded_turns(&self, g: &Game, pid: usize, other: usize) -> Option<u32> {
        if !self.an_ally_would_shield_us(g, pid, other) {
            return None;
        }
        let until = *g.players[pid].friends_until.get(&other)?;
        Some(until.saturating_sub(g.turn))
    }

    /// Whether the ask of such a friend can wait: the friendship still keeps the peace.
    pub(super) fn the_friendship_still_holds(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.shielded_turns(g, pid, other)
            .is_some_and(|left| left > ASK_BEFORE_THE_END)
    }

    /// What puts such a friend before every other partner, the friendship that ends first
    /// before the rest; zero for anyone else. The other terms of the ranking stay under a
    /// thousand, and grievances can take a few hundred off.
    pub(super) fn shield_urgency(&self, g: &Game, pid: usize, other: usize) -> f64 {
        self.shielded_turns(g, pid, other).map_or(0.0, |left| {
            f64::from(ASK_BEFORE_THE_END.saturating_sub(left) + 1) * 2_000.0
        })
    }
}

#[cfg(test)]
mod tests;
