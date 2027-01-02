//! `plan-cards-earn-their-seats`: in a league game a seated card of the plan gives way to one
//! that measures clearly better, when all that both of them do can be measured.
//!
//! `measured.rs` lets a seated card the plan does not name keep its seat against a claim of
//! the plan's while it is worth more. The other way round nothing was compared: a card the
//! plan names is protected, and once seated it stays whatever the others are worth. In 30
//! seats of six filmed ten-player games two swaps between measurable cards were worth 1.0%
//! of the empire's output at turns 50 to 74, 1.8% at turns 75 to 99 and 2.6% at turns 100
//! to 124. Most often the card left outside is Liberalism, an Amenity in every city with a
//! district: one Amenity more in each city was worth 2.8% of output from turn 75 on.
//!
//! Test, 360 maps of the ten-player table with the pass mark set before the games: the chance
//! to win of the four seats it touches rose by 0.87 +-0.22 (3.22 before), in both halves, and
//! CIVVIS won 52.8 of 100 games against 47.8 (+-2.6). A first version that also changed a
//! Religion plan's cards had gained nothing.
//!
//! Only cards whose whole effect is a yield or an Amenity take part. What a card does for
//! Builders, units, wonders, Great People, Spies, religion or Tourism is not in the price, so
//! those keep the seats the plan gives them.
//!
//! On a live board Civ VI itself says what a Trade Route pays, and that amount stands still
//! when a card is tried: Collectivization, E-Commerce and seven more route cards measured as
//! nothing in every filmed review.
//! Here both decks are read on routes the model pays, as in `route_policy.rs`.

use super::deck::{Deck, Outlook};
use super::*;

/// A better card must add this much, in the units of the card prices,
const LEAST_GAIN: f64 = 5.0;
/// and this share of what the seated one is worth.
const LEAST_SHARE: f64 = 0.2;
/// How many seats one review may change hands.
const SWAPS: usize = 2;

/// Whether everything `card` does shows in the yields of a turn.
fn measurable(card: Name) -> bool {
    matches!(
        card.as_str(),
        "aesthetics"
            | "caravansaries"
            | "civil_prestige"
            | "collective_activism"
            | "collectivization"
            | "colonial_taxes"
            | "craftsmen"
            | "ecommerce"
            | "economic_union"
            | "empirical_method"
            | "five_year_plan"
            | "free_market"
            | "grand_opera"
            | "international_space_agency"
            | "kolkhoz"
            | "liberalism"
            | "market_economy"
            | "master_artisans"
            | "medina_quarter"
            | "merchant_confederation"
            | "natural_philosophy"
            | "naval_infrastructure"
            | "public_transport"
            | "raj"
            | "rationalism"
            | "robber_barons"
            | "scripture"
            | "simultaneum"
            | "sports_media"
            | "town_charters"
            | "trade_confederation"
            | "triangular_trade"
            | "urban_planning"
            | "wisselbanken"
    )
}

/// Whether `held` still fits the seats of the government with `incoming` in place of `outgoing`.
fn fits(g: &Game, pid: usize, held: &[Name], outgoing: Name, incoming: Name) -> bool {
    let seats = g.gov_slots(pid);
    let slot = |card: Name| g.rules.policies[card].slot.as_str();
    let after = || {
        (held.iter().copied())
            .filter(move |card| *card != outgoing)
            .chain([incoming])
    };
    let in_wildcards: i64 = [
        ("military", seats.military),
        ("economic", seats.economic),
        ("diplomatic", seats.diplomatic),
        ("wildcard", 0),
    ]
    .into_iter()
    .map(|(kind, own)| (after().filter(|card| slot(*card) == kind).count() as i64 - own).max(0))
    .sum();
    in_wildcards <= seats.wildcard
}

impl AdvancedAi {
    /// Whether the plan may give up `card`'s seat on its price alone.
    fn stands_on_its_price(&self, now: &Outlook, deck: &Deck, card: Name) -> bool {
        let name = card.as_str();
        measurable(card)
            && !deck.is_spoken_for(name)
            && !deck.answers_an_emergency(name)
            && !deck.leads_out_of_the_drain(name)
            && !deck.kept_for_the_army.contains_key(&card)
            && !(name == "liberalism" && deck.liberalism_repairs)
            && !(name == "economic_union" && deck.wartime_income.is_some())
            // Theater Squares also bring the Culture plan its Great Works and visitors.
            && !(now.objective == GrandStrategy::Culture
                && matches!(name, "aesthetics" | "grand_opera" | "sports_media"))
    }

    /// Gives a measurable card's seat to one that is worth clearly more.
    pub(super) fn seat_what_earns_more(&self, g: &mut Game, now: &Outlook, deck: &Deck) {
        if !self.plan_cards_earn_their_seats || !g.base_ruleset.uses_bbg() {
            return;
        }
        let pid = now.pid;
        if g.players[pid].pending_government.is_some() || g.in_anarchy(pid) {
            return;
        }
        // A Religion plan wins by Missionaries and Apostles, which no yield here counts.
        if now.objective == GrandStrategy::Religion
            || self.active_victory_target(g) == Some(VictoryTarget::Religion)
        {
            return;
        }
        for _ in 0..SWAPS {
            let held: Vec<Name> = g.players[pid].policies.iter().copied().collect();
            let seated: Vec<Name> = (held.iter().copied())
                .filter(|card| self.stands_on_its_price(now, deck, *card))
                .collect();
            let menu = g.host_policy_choices.get(&pid);
            let outside: Vec<Name> = (g.available_policies(pid).into_iter())
                .filter(|card| menu.is_none_or(|menu| menu.contains(card)))
                .filter(|card| measurable(*card) && !held.contains(card))
                .filter(|card| seated.iter().any(|out| fits(g, pid, &held, *out, *card)))
                .collect();
            if seated.is_empty() || outside.is_empty() {
                return;
            }
            let cards = [seated.as_slice(), outside.as_slice()].concat();
            let worths = if g.observed_route_yields.is_empty() {
                self.worth_beside_the_deck(g, now, &cards)
            } else {
                let mut board = g.speculative_clone();
                // A route ordered this turn is still only a proposal.
                (board.routes)
                    .retain(|r| g.observed_route_yields.contains_key(&(r.origin, r.dest)));
                board.observed_route_yields = Default::default();
                board.board_written();
                self.worth_beside_the_deck(&mut board, now, &cards)
            };
            let worth = |card: Name| worths.get(card).unwrap_or(0.0);
            let mut best: Option<(f64, Name, Name)> = None;
            for &incoming in &outside {
                for &outgoing in &seated {
                    let gain = worth(incoming) - worth(outgoing);
                    if gain >= LEAST_GAIN.max(LEAST_SHARE * worth(outgoing))
                        && best.is_none_or(|(most, ..)| gain > most)
                        && fits(g, pid, &held, outgoing, incoming)
                    {
                        best = Some((gain, outgoing, incoming));
                    }
                }
            }
            let Some((gain, outgoing, incoming)) = best else {
                return;
            };
            let remove = Action::UnslotPolicy { policy: outgoing };
            if g.apply(pid, &remove).is_err() {
                return;
            }
            if g.apply(pid, &Action::SlotPolicy { policy: incoming })
                .is_err()
            {
                let _ = g.apply(pid, &Action::SlotPolicy { policy: outgoing });
                return;
            }
            think!(self.journal(), Policies, Decision,
                   "Slotted {} over {}", plain(&incoming), plain(&outgoing);
                   "it measures {:.0} against {:.0}, {gain:+.0} a turn in weighed yields",
                   worth(incoming), worth(outgoing));
        }
    }
}

#[cfg(test)]
mod tests;
