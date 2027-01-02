//! `friends-host-our-embassy` (opt-in): the one diplomatic mission a turn goes to a
//! rival that can take it, friends and allies among them, whatever an old war left us
//! to hold against them.
//!
//! ## Why
//!
//! A Delegation is worth 3 points of a computer rival's opinion and an Embassy 5, for
//! a few turns' Gold. In the 18 filmed Series 5 games of 2026-12-28 to
//! 2027-01-01 (90 seats of ours, five RHAI 5.227 a game) half of all rival-turns at
//! peace had neither, and so had a quarter of the turns of a friendship or an alliance
//! (2,856 of 10,454). Of the pacts that ran out on turns 40 to 145:
//!
//! | Our mission there | Pacts | Renewed within 5 turns | Its war on us within 20 |
//! | --- | ---: | ---: | ---: |
//! | Embassy | 223 | 54% | 14% |
//! | Delegation | 77 | 31% | 13% |
//! | none | 83 | 24% | 35% |
//!
//! Part of that gap is the friends being better ones. Why the missions were missing:
//!
//! - On 1,637 of the 2,856 turns `send_a_mission` held it back because **we** held 50
//!   grievances or more against the friend, from a war that was over.
//! - Of 205 mission orders with one possible target 54 went to another person at the
//!   table. None of them landed: no person is asked through the bridge. Only one
//!   mission goes out a turn.
//! - The host did not offer 127 of 650 missions on the turn of the order (a Delegation
//!   needs a known way to the capital, `RequiresCapitalPath`), and the planner then
//!   waited eleven turns to ask that rival again.
//!
//! ## What it does
//!
//! On the large tables without barbarians only:
//! - our grievances hold no mission back from a rival that would take it: a friend, an
//!   ally, or one the host reads as Friendly or Neutral;
//! - a person no ask of ours reaches gets none;
//! - a Neutral rival comes first, since it may be Unfriendly next turn, then a Friendly
//!   one, then the friend whose pact ends first, then the best opinion as before;
//! - a friend or a Friendly rival still without one is asked again after [`ASK_AGAIN`]
//!   turns, and an ask the rules refuse starts no wait.

use super::*;

/// Turns between two asks of a rival that stands well with us: the mod's own clock on
/// them (`PeaceRetryTurns`).
pub(super) const ASK_AGAIN: u32 = 5;

impl AdvancedAi {
    fn places_embassies_well(&self, g: &Game) -> bool {
        self.friends_host_our_embassy && self.large_no_barbarians_planning_game(g)
    }

    /// The turn our pact with `other` ends, or `None` without one.
    fn pact_ends(g: &Game, pid: usize, other: usize) -> Option<u32> {
        let us = &g.players[pid];
        let friendship = us.friends_until.get(&other).copied();
        let alliance = us.alliances.get(&other).map(|alliance| alliance.ends);
        friendship.max(alliance).filter(|ends| *ends > g.turn)
    }

    /// The place of `other` in the queue for our mission: a Neutral rival, a Friendly
    /// one, a friend or an ally, anyone else. All alike with the gene off.
    fn mission_rank(&self, g: &Game, pid: usize, other: usize) -> u32 {
        if !self.places_embassies_well(g) {
            return 0;
        }
        let state = g.players[other].observed_diplomatic_state.get(&pid);
        match state.map(String::as_str) {
            Some("NEUTRAL") => 3,
            Some("FRIENDLY") => 2,
            _ => u32::from(Self::pact_ends(g, pid, other).is_some()),
        }
    }

    /// Whether `other` takes a mission of ours whatever grievances we hold.
    pub(super) fn takes_our_mission(&self, g: &Game, pid: usize, other: usize) -> bool {
        self.mission_rank(g, pid, other) > 0
    }

    /// Whether no mission of ours lands at `other`: a person plays it, and the live
    /// table carries no ask to a person.
    pub(super) fn no_mission_lands_at(&self, g: &Game, other: usize) -> bool {
        self.places_embassies_well(g) && self.friendship_goes_unheard(other)
    }

    /// The order among rivals that take one, before their opinion of us: the higher
    /// the sooner.
    pub(super) fn mission_order(&self, g: &Game, pid: usize, other: usize) -> (u32, u32) {
        let rank = self.mission_rank(g, pid, other);
        let ends = (rank == 1)
            .then(|| Self::pact_ends(g, pid, other))
            .flatten();
        (rank, ends.map_or(0, |ends| u32::MAX - ends))
    }

    /// Turns before a rival that stands well with us is asked again, or `None` for the
    /// wait of everyone else.
    pub(super) fn mission_asks_again(&self, g: &Game, pid: usize, other: usize) -> Option<u32> {
        matches!(self.mission_rank(g, pid, other), 1 | 2).then_some(ASK_AGAIN)
    }

    /// Whether an ask the rules refused is forgotten.
    pub(super) fn forgets_a_refused_mission(&self, g: &Game) -> bool {
        self.places_embassies_well(g)
    }
}

#[cfg(test)]
mod tests;
