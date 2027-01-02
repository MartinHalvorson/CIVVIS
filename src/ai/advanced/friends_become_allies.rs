//! `friends-become-allies-in-time` (opt-in): a declared friend is asked for an
//! alliance in the last turns of the friendship, so that the two pacts run one after
//! the other.
//!
//! ## Why
//!
//! At Online speed a friendship and an alliance each last 20 turns from the turn they
//! are signed, and an alliance signed inside a friendship starts its own 20. In the 18
//! filmed Series 5 games of 2026-12-28 to 2027-01-01 (90 seats of ours, five RHAI 5.227
//! a game) 412 pacts with RHAI ran out:
//!
//! | The alliance was signed | Pacts | Turns without a gap (median) |
//! | --- | ---: | ---: |
//! | never | 246 | 20 |
//! | in the first two turns | 94 | 20 |
//! | on turns 11 to 15 | 16 | 33 |
//! | on turn 16 or later | 12 | 38 |
//!
//! RHAI signed 60 of 78 alliances we asked a friend for, and as readily late in the
//! friendship as early. It is a better neighbour after one: its opinion of us stood at 29
//! in the median on the turn after an alliance ran out, and at -1 after a friendship.
//! Of the pacts not renewed within five turns 90 of 194 were followed by its war on us
//! within 20, of those renewed none of 117.
//!
//! Such a war does not go to another seat of ours instead. A RHAI rival opened one on a
//! seat without a pact on 2.1% of turns when it was bound to none of the others, on 2.3%,
//! 2.5% and 2.4% when it was bound to one, two and three.
//!
//! ## What it does
//!
//! On the large tables without barbarians only. A declared friend, not a person, whom we
//! plan no war on:
//! - is asked for an alliance in the last [`ASK_BEFORE_THE_END`] turns of the friendship
//!   and not before;
//! - comes before every other partner then, the friendship that ends first before the rest;
//! - is asked again [`ASK_AGAIN`] turns after a refusal, not thirty;
//! - is not barred by an old war's grievances or, for any kind but Research, by its lead in
//!   the science race.
//!
//! Every other gate of `propose_strategic_alliance` stands. Above all a leader of the
//! Tourism race gets no alliance: it carries Open Borders, and with them tourists
//! (`culture_leader_bars_pact`).
//!
//! An earlier version, without the switch and for stronger friends only, was closed
//! (#13495): 960 simulated maps showed nothing, on a field whose RHAI deals friendships by
//! the turn. `--rival-mod rhai-5-table` follows the films.

use super::*;

/// Turns of the friendship left when the friend is first asked for an alliance: time for
/// a second ask after a refusal.
const ASK_BEFORE_THE_END: u32 = 7;

/// Turns between two asks of such a friend: the mod's own clock on them
/// (`AllianceRetryTurns`).
pub(super) const ASK_AGAIN: u32 = 5;

impl AdvancedAi {
    /// Whether an alliance with `other` would carry a friendship on.
    pub(super) fn an_alliance_carries_on(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.friends_become_allies_in_time
            && self.large_no_barbarians_planning_game(g)
            && g.are_friends(pid, other)
            && !g.is_human_seat(other)
            && !Self::person_plays(g, other)
            && !self.campaign_bars_pact(g, pid, other)
    }

    /// Turns such a friendship still runs.
    fn friendship_left(&self, g: &Game, pid: usize, other: usize) -> Option<u32> {
        if !self.an_alliance_carries_on(g, pid, other) {
            return None;
        }
        let until = *g.players[pid].friends_until.get(&other)?;
        Some(until.saturating_sub(g.turn))
    }

    /// Whether the ask of such a friend can wait: the friendship still keeps the peace.
    pub(super) fn the_friendship_still_runs(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.friendship_left(g, pid, other)
            .is_some_and(|left| left > ASK_BEFORE_THE_END)
    }

    /// What puts such a friend before every other partner, the friendship that ends first
    /// before the rest; zero for anyone else. The other terms of the ranking stay under a
    /// thousand, and grievances can take a few hundred off.
    pub(super) fn ending_friendship_first(&self, g: &Game, pid: usize, other: usize) -> f64 {
        self.friendship_left(g, pid, other).map_or(0.0, |left| {
            f64::from(ASK_BEFORE_THE_END.saturating_sub(left) + 1) * 2_000.0
        })
    }
}

#[cfg(test)]
mod tests;
