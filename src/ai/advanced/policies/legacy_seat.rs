//! `republican-legacy-claims-its-seat`: Republican Legacy takes the seat of any card worth
//! less to the empire, and keeps it against the plan's own cards that are worth less.
//!
//! The card is what an empire keeps of Classical Republic under a later government: +1
//! Amenity and +1 Housing in each city with a specialty district, for a wildcard seat. The
//! base review prices it with every other card. Then the plan's list is seated by name, and
//! the card is on no list: any listed card takes its seat, and it may take back only
//! Liberalism's or Insulae's.
//!
//! Ten filmed Hot Seat games to 2026-12-26 (Prince, Online, six players, 30 of our seats):
//!
//! - The card was on offer on 3,137 turns and in the deck on 439. Sixteen of the 30 seats
//!   never held it.
//! - The game recounts every yield as a deck changes, so each of the 1,029 changes shows what
//!   its cards were worth. From turn 130 Republican Legacy was worth 6.4% of a seat's Science,
//!   Culture and Production together (z 11), and 3.1% on turns 60 to 130 (z 6). Public Works,
//!   Skyscrapers and Force Modernization were worth 1.4 to 1.6%, Integrated Space Cell and
//!   Robber Barons nothing.
//! - Game 5's Science seat gave it up for Robber Barons on turn 151: Science 441 to 399,
//!   Culture 168 to 149 and 37 Gold a turn, the same turn.
//!
//! The comparison is the review's own measure (`measured_worth`) with the plan's yield
//! counted double. A card that answers a danger, a race or an unpaid army keeps its seat.

use super::deck::{Deck, Outlook};
use super::*;

const LEGACY: &str = "gov_classical_republic";

impl AdvancedAi {
    /// Measures Republican Legacy, every seated card and every card that asks for a seat.
    pub(super) fn measure_the_legacy(&self, g: &mut Game, now: &Outlook, deck: &mut Deck) {
        if !self.republican_legacy_claims_its_seat {
            return;
        }
        let legacy = Name::new(LEGACY);
        let available = g.available_policies(now.pid);
        let mut cards: Vec<Name> = g.players[now.pid].policies.iter().copied().collect();
        if !cards.contains(&legacy) && !available.contains(&legacy) {
            return;
        }
        let asking = deck.cards.iter().map(|card| Name::new(card));
        cards.extend(asking.filter(|card| available.contains(card)));
        cards.push(legacy);
        cards.sort();
        cards.dedup();
        deck.beside_the_legacy = self.worth_beside_the_deck(g, now, &cards);
    }

    /// Whether Republican Legacy takes the seat of `current`: it is worth more, and
    /// `current` answers nothing that cannot wait. `None` when nothing was measured.
    pub(super) fn legacy_takes_the_seat(deck: &Deck, current: &str) -> Option<bool> {
        let worth = deck.beside_the_legacy.get(&Name::new(LEGACY))?;
        let seated = Name::new(current);
        Some(
            !deck.is_spoken_for(current)
                && !deck.answers_an_emergency(current)
                && !deck.leads_out_of_the_drain(current)
                && !deck.kept_for_the_army.contains_key(&seated)
                && *worth > deck.worth_beside_the_legacy(&seated),
        )
    }

    /// Orders the cards that would give way to Republican Legacy: the least worth first.
    pub(super) fn least_worth_first(deck: &Deck, replaceable: &mut [Name]) {
        replaceable.sort_by_shared(|first, second| {
            deck.worth_beside_the_legacy(first)
                .total_cmp(&deck.worth_beside_the_legacy(second))
                .then_with(|| first.cmp(second))
        });
    }
}

impl Deck {
    fn worth_beside_the_legacy(&self, card: &Name) -> f64 {
        self.beside_the_legacy.get(card).copied().unwrap_or(0.0)
    }

    /// What was measured for the seat of `current`: Republican Legacy's own comparison when
    /// it was made, else the league's.
    pub(super) fn measured_for(&self, current: Name) -> &BTreeMap<Name, f64> {
        if current == LEGACY && !self.beside_the_legacy.is_empty() {
            &self.beside_the_legacy
        } else {
            &self.measured
        }
    }
}

#[cfg(test)]
mod tests;
