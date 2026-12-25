//! What the policy cards of each player settle, read once for each time the
//! player is written to.
//!
//! Every reading of a city asks what government its owner has, legacy cards
//! included, and whether the yields kept for the owner still answer. Both
//! walked the owner's cards each time, though cards change every few turns.

use super::{Game, Player};
use crate::rules::Rules;
use std::sync::Arc;

/// By player, under the ruleset they were read from.
#[derive(Default)]
pub(in crate::game) struct DeckFacts {
    rules: Option<Arc<Rules>>,
    seats: Vec<DeckFact>,
}

#[derive(Clone, Copy, Default)]
pub(in crate::game) struct DeckFact {
    /// `Players::seat_full_epoch` when this was read: every write to the player
    /// moves it, and it is never 0.
    written: u64,
    /// See [`Game::own_settings_stamp`].
    settings: u64,
    /// Whether a card of the player's is what a past government left
    /// (`PolicySpec::legacy_effects`).
    pub(in crate::game) holds_legacy: bool,
}

impl Game {
    /// What `pid`'s cards settle now. `pid` must be a player of this game.
    #[inline]
    pub(in crate::game) fn deck_fact(&self, pid: usize) -> DeckFact {
        let written = self.players.seat_full_epoch(pid).unwrap_or(0);
        {
            let kept = self.query_memo.deck_facts.borrow();
            let same_rules = |rules: &Arc<Rules>| Arc::ptr_eq(rules, &self.rules);
            if kept.rules.as_ref().is_some_and(same_rules) {
                if let Some(fact) = kept.seats.get(pid).filter(|fact| fact.written == written) {
                    return *fact;
                }
            }
        }
        self.read_deck_fact(pid, written)
    }

    #[cold]
    #[inline(never)]
    fn read_deck_fact(&self, pid: usize, written: u64) -> DeckFact {
        let player = &self.players[pid];
        let leaves = |card| self.rules.policies.get_interned(card);
        let fact = DeckFact {
            written,
            settings: settings_of(player),
            holds_legacy: player
                .policies
                .iter()
                .any(|&card| leaves(card).is_some_and(|spec| spec.legacy_effects.is_some())),
        };
        let kept = &mut *self.query_memo.deck_facts.borrow_mut();
        if !kept
            .rules
            .as_ref()
            .is_some_and(|rules| Arc::ptr_eq(rules, &self.rules))
        {
            kept.rules = Some(Arc::clone(&self.rules));
            kept.seats.clear();
        }
        if kept.seats.len() <= pid {
            kept.seats
                .resize_with(self.players.len(), DeckFact::default);
        }
        kept.seats[pid] = fact;
        fact
    }

    /// `pid`'s policy deck and food bias, folded to one number; 0 for a player
    /// that is not in this game.
    ///
    /// These are what an agent rearranges in place to ask what-if: the policy
    /// scorer seats a card, reads the empire and unseats it. Both writers call
    /// `board_written`; this is the second lock, so a what-if written tomorrow
    /// against the deck cannot read today's kept yields because somebody forgot
    /// to.
    pub(in crate::game) fn own_settings_stamp(&self, pid: usize) -> u64 {
        if pid < self.players.len() {
            self.deck_fact(pid).settings
        } else {
            0
        }
    }
}

/// FNV-1a over the interned card ids, the bias and the number of directives.
fn settings_of(player: &Player) -> u64 {
    let cards = player.policies.iter().map(|card| u64::from(card.id()));
    let rest = [
        player.policies.len() as u64,
        player.citizen_food_bias.to_bits(),
        player.city_directives.len() as u64,
    ];
    cards
        .chain(rest)
        .fold(0xcbf2_9ce4_8422_2325, |stamp, value| {
            (stamp ^ value).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

#[cfg(test)]
mod tests;
