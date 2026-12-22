//! A production player changes its policy cards when Civilization VI would let
//! it, not on every turn.
//!
//! The host opens the deck when a civic was completed this turn or a slot
//! stands empty, and closes it once a change is confirmed
//! (`GovernmentScreen.lua:842-852`, `IsAbleToChangePolicies`). The live bridge
//! has carried that window since 2026-11-04 (`Game::host_policy_windows`), and
//! every pass that writes a card reads it. A native board named none, so the
//! simulated seat could swap any card on any turn, at no price, as often as it
//! planned: the base deck reseated the cards by yield and the strategic pass
//! put its own back, every turn and again on every replan frame. In one
//! standard game (2026-12-22, six seats) that was 3,566 card orders for a net
//! change of 826, on turns the live seat may not touch its deck.
//!
//! [`open`] names the window on the board the frame is planned from, so the
//! native seat plans under the rule its live twin plays. The paid unlock
//! (`GetCostToUnlockPolicies`) is not modelled, on either board.

use crate::game::{Game, HostPolicyWindow};
use crate::name::Name;
use std::collections::BTreeSet;

/// What a seat needs to tell a civic finished "this turn" from an older one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PolicyWindow {
    /// Civics held when the window was last read. `None` before the first
    /// read: a seat taken up mid-game is given the turn it starts on.
    civics: Option<usize>,
    /// The turn a civic was last seen to be new.
    completed: Option<u32>,
    /// The turn a card change was last carried to the board.
    changed: Option<u32>,
}

impl PolicyWindow {
    /// Name this turn's window for `pid` on the authoritative board.
    pub(super) fn open(&mut self, game: &mut Game, pid: usize) {
        if !seats_a_deck(game, pid) {
            return;
        }
        let (turn, civics) = (game.turn, game.players[pid].civics.len());
        if self.civics != Some(civics) {
            self.civics = Some(civics);
            self.completed = Some(turn);
        }
        let open = self.changed != Some(turn)
            && (self.completed == Some(turn) || has_an_empty_slot(game, pid));
        game.host_policy_windows
            .insert(pid, HostPolicyWindow { turn, open });
    }

    /// The host closes the deck once a change is confirmed, so the frames that
    /// follow one plan with the cards it left. A change is a card dealt: a deck
    /// that ends the frame as it began confirmed nothing, and a card the rules
    /// retired by themselves (Revelation, once a Prophet is claimed) leaves an
    /// empty slot, which holds the deck open.
    pub(super) fn note(&mut self, game: &Game, pid: usize, before: &BTreeSet<Name>) {
        if !game.players[pid].policies.is_subset(before) {
            self.changed = Some(game.turn);
        }
    }
}

/// City-states and Barbarians hold no cards.
pub(super) fn seats_a_deck(game: &Game, pid: usize) -> bool {
    !game.players[pid].is_minor && !game.players[pid].is_barbarian
}

/// `GetNumPolicySlotsOpen() > 0`.
fn has_an_empty_slot(game: &Game, pid: usize) -> bool {
    let slots = game.gov_slots(pid);
    let total = slots.military + slots.economic + slots.diplomatic + slots.wildcard;
    (game.players[pid].policies.len() as i64) < total
}
