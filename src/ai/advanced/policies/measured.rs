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
use crate::ai::{measured_worth, DECK_GROWTH_FOOD_SHARE};
use crate::setup::BaseRuleset;

/// The plan's own yield counts double, and what a treasury holds for less.
const OWN_YIELD: f64 = 2.0;
const GOLD: f64 = 0.5;
const FAITH: f64 = 0.4;
/// A point of Influence a turn, in yields. The base review leaves it at nothing, which
/// would let any yield at all outdo Gunboat Diplomacy.
const INFLUENCE: f64 = 1.5;

impl AdvancedAi {
    /// Measures the cards that `outearns_the_claim` (and, under
    /// `policy-eviction-prices-the-board`, `least_missed_first`) compares.
    pub(super) fn measure_the_league_deck(&self, g: &mut Game, now: &Outlook, deck: &mut Deck) {
        if g.base_ruleset != BaseRuleset::Bbg && !self.policy_eviction_prices_the_board {
            return;
        }
        let mut cards: Vec<Name> = g.players[now.pid]
            .policies
            .iter()
            .copied()
            .filter(|card| {
                self.policy_eviction_prices_the_board || !deck.protected.contains(card.as_str())
            })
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
    ) -> BTreeMap<Name, f64> {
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
        // Upkeep counts, or a discount on it would measure as nothing. Under
        // `policy-eviction-prices-the-board`, player-level income (Merchant
        // Confederation, Raj) also counts so high-income Envoy cards are seen.
        let player_income =
            self.base.deck_reads_player_income || self.policy_eviction_prices_the_board;
        measured_worth(g, now.pid, &worth, true, player_income, cards)
            .into_iter()
            .collect()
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
        let Some(worth) = measured.get(&current) else {
            return false;
        };
        if deck.protected.contains(current.as_str())
            || !plan_cards(now.objective).contains(&card)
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
        let asking = measured.get(&Name::new(card)).copied();
        *worth > asking.unwrap_or(0.0)
    }

    /// Guard used by `gives_way`: under `policy-eviction-prices-the-board`,
    /// exempt non-yield Tourism/Religious/Victory cards so they can always
    /// claim an unwanted seat; off, delegates unchanged to `outearns_the_claim`.
    pub(super) fn card_outearns_claim(
        &self,
        now: &Outlook,
        deck: &Deck,
        card: &str,
        current: Name,
    ) -> bool {
        if self.policy_eviction_prices_the_board && Self::board_eviction_exempt_claim(card) {
            return false;
        }
        Self::outearns_the_claim(now, deck, card, current)
    }

    /// Re-order `replaceable` by lowest board worth (`deck.measured`, filled on
    /// demand for any unmeasured candidate) instead of oldest era, preserving
    /// slot-kind match, zero-yield priority, and core-Science protections.
    pub(super) fn price_replaceable_for_eviction(
        &self,
        g: &mut Game,
        now: &Outlook,
        deck: &Deck,
        card: &'static str,
        replaceable: &mut [Name],
    ) {
        use crate::shared_sort::SharedSort;
        if !self.policy_eviction_prices_the_board || replaceable.len() < 2 {
            return;
        }
        let missing: Vec<Name> = replaceable
            .iter()
            .copied()
            .filter(|candidate| !deck.measured.contains_key(candidate))
            .collect();
        let extra = if missing.is_empty() {
            BTreeMap::new()
        } else {
            self.worth_beside_the_deck(g, now, &missing)
        };
        let worth_of = |candidate: &Name| -> f64 {
            deck.measured
                .get(candidate)
                .or_else(|| extra.get(candidate))
                .copied()
                .unwrap_or(0.0)
        };
        let for_core_science =
            deck.science_core && matches!(card, "five_year_plan" | "rationalism");
        PolicyRulesTable::with_rules(&g.rules, |tbl| {
            let slot = tbl.slot_of(Name::new(card), &g.rules);
            let outer_key = |current: &Name| {
                let name = current.as_str();
                let science = for_core_science.then(|| {
                    let does_some_good = matches!(
                        name,
                        "natural_philosophy"
                            | "urban_planning"
                            | "conscription"
                            | "levee_en_masse"
                            | "new_deal"
                            | "liberalism"
                            | "civil_prestige"
                            | "retainers"
                            | "gov_classical_republic"
                            | "medina_quarter"
                            | "insulae"
                    );
                    let rank = deck.cards.iter().position(|wanted| *wanted == name);
                    (
                        does_some_good,
                        std::cmp::Reverse(rank.unwrap_or(usize::MAX)),
                    )
                });
                (
                    tbl.slot_of(*current, &g.rules) != slot,
                    !deck.without_yield.contains(name),
                    science,
                )
            };
            replaceable.sort_by_shared(|first, second| {
                outer_key(first)
                    .cmp(&outer_key(second))
                    .then_with(|| {
                        let a = worth_of(first);
                        let b = worth_of(second);
                        if (a - b).abs() <= 1e-6 {
                            std::cmp::Ordering::Equal
                        } else {
                            a.total_cmp(&b)
                        }
                    })
                    .then_with(|| {
                        tbl.era_of(*first, &g.rules)
                            .cmp(&tbl.era_of(*second, &g.rules))
                    })
                    .then_with(|| first.cmp(second))
            });
        });
    }
}

#[cfg(test)]
mod tests;
