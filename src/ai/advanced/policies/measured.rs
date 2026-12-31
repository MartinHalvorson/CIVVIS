//! In a league game, a card the plan does not name keeps its seat while it is worth more
//! than the one that asks for it.
//!
//! The base review (`policy_deck.rs`) measures what every card would add to the empire and
//! seats the best. Then the plan goes down a list of names (`deck::plan_cards`) and an
//! unnamed card gives way to any of them. The lists were written for the cards of the game
//! itself. The league has fourteen more, and has changed what 38 others are worth: in six
//! games between computer players Empirical Method measured better than the weakest Economic
//! card in 135 of the 235 decks that could hold it and was in 14, and Kolkhoz in all 33 and
//! in none. Logistics and Cryptography, which add nothing that can be measured, took seats
//! from cards worth 40 points a turn and more.
//!
//! 72 fresh 4v4 maps on the league's lobby settings, each played from both sides: at turn
//! 180 a team with this has 4% more Science, 11% more Culture, 5% more Production and 14%
//! more Gold than one without (z 2.8, 5.7, 3.3 and 6.9). It won 72 of the 144.

use super::deck::{plan_cards, Deck, Outlook};
use super::*;
use crate::ai::{CardPrices, DECK_GROWTH_FOOD_SHARE};
use std::cell::RefCell;

/// The plan's own yield counts double, and what a treasury holds for less.
const OWN_YIELD: f64 = 2.0;
const GOLD: f64 = 0.5;
const FAITH: f64 = 0.4;
/// A point of Influence a turn, in yields. The base review leaves it at nothing, which
/// would let any yield at all outdo Gunboat Diplomacy.
const INFLUENCE: f64 = 1.5;

/// What some cards are worth beside the deck held when they were listed. A review lists
/// some fourteen and compares six, so each is priced when it is first compared.
#[derive(Default)]
pub(super) struct Worths {
    known: RefCell<BTreeMap<Name, f64>>,
    prices: Option<Box<RefCell<CardPrices>>>,
}

impl Worths {
    /// `None` for a card that was not listed.
    pub(super) fn get(&self, card: Name) -> Option<f64> {
        if let Some(worth) = self.known.borrow().get(&card) {
            return Some(*worth);
        }
        let worth = self.prices.as_ref()?.borrow_mut().price(card)?;
        self.known.borrow_mut().insert(card, worth);
        Some(worth)
    }

    /// Says what `card` is worth, whatever it would be priced at.
    pub(super) fn set(&mut self, card: Name, worth: f64) {
        self.known.get_mut().insert(card, worth);
    }

    /// Whether no card was listed.
    pub(super) fn is_empty(&self) -> bool {
        self.prices.is_none()
    }
}

impl AdvancedAi {
    /// Measures the cards that `outearns_the_claim` compares.
    pub(super) fn measure_the_league_deck(&self, g: &mut Game, now: &Outlook, deck: &mut Deck) {
        if !g.base_ruleset.uses_bbg() {
            return;
        }
        let mut cards: Vec<Name> = g.players[now.pid]
            .policies
            .iter()
            .copied()
            .filter(|card| !deck.protected.contains(card.as_str()))
            .collect();
        if cards.is_empty() {
            return;
        }
        let available = g.available_policies(now.pid);
        let asking = deck.cards.iter().map(|card| Name::new(card));
        cards.extend(asking.filter(|card| available.contains(card)));
        deck.measured = self.worth_beside_the_deck(g, now, &cards);
    }

    /// What each of `cards` is worth beside the deck held now, the plan's own yield counted
    /// double.
    pub(super) fn worth_beside_the_deck(
        &self,
        g: &mut Game,
        now: &Outlook,
        cards: &[Name],
    ) -> Worths {
        let mut worth = self.base.w.clone();
        if self.base.deck_prices_growth {
            worth.pol_growth = worth.pol_food * DECK_GROWTH_FOOD_SHARE;
        }
        worth.pol_gold *= GOLD;
        worth.pol_influence += INFLUENCE;
        match now.objective {
            GrandStrategy::Religion => worth.pol_faith *= OWN_YIELD,
            objective => {
                worth.pol_faith *= FAITH;
                match objective {
                    GrandStrategy::Science => worth.pol_science *= OWN_YIELD,
                    GrandStrategy::Culture => worth.pol_culture *= OWN_YIELD,
                    _ => {}
                }
            }
        }
        // Upkeep counts, or a discount on it would measure as nothing.
        let player_income = self.base.deck_reads_player_income;
        let prices = CardPrices::of(g, now.pid, worth, true, player_income, cards);
        Worths {
            known: RefCell::default(),
            prices: Some(Box::new(RefCell::new(prices))),
        }
    }

    /// Whether the seated card is worth more than the plan's card that asks for its seat. A
    /// card that answers a danger, a race or a closing window does not have to compare, nor
    /// does one that serves only the victory itself.
    pub(super) fn outearns_the_claim(
        now: &Outlook,
        deck: &Deck,
        card: &str,
        current: Name,
    ) -> bool {
        let measured = deck.measured_for(current);
        let legacy_claim = current == "gov_classical_republic" && deck.wants(card);
        if measured.is_empty()
            || deck.protected.contains(current.as_str())
            || (!legacy_claim && !plan_cards(now.objective).contains(&card))
            || card.starts_with("future_")
            || card == "integrated_space_cell"
            || deck.is_spoken_for(card)
            || deck.answers_an_emergency(card)
            || deck.leads_out_of_the_drain(card)
            || deck.kept_for_the_army.contains_key(&Name::new(card))
            || (card == "economic_union" && deck.wartime_income.is_some())
        {
            return false;
        }
        let Some(worth) = measured.get(current) else {
            return false;
        };
        worth > measured.get(Name::new(card)).unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests;
