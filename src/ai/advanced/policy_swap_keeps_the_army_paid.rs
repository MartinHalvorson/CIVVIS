//! Keep army maintenance relief when a new policy deck would empty the treasury.
//!
//! Domination seats use this safeguard for one previously held military
//! upkeep card when losing it would exhaust the cash before an affordable
//! policy review. The model can review again next turn. A confirmed native
//! free window can close until a civic completes, so allow three turns there.
//! Mapuche's native Monarchy confirmation on turn 95 replaced Conscription
//! with Professional Army at 12 Gold. The host's upkeep rose from 19 to
//! 39 in that transition and the subsequent deck omitted the discount.
//! The army lost about 60% of its recorded strength a turn later after
//! both policy loss and disband orders. The broad opt-in rule below still
//! prices general policy changes even without an imminent bankruptcy.
//!
//! **Why (live Deity Gran Colombia Domination `civvis-20261112T075931Z`,
//! 4-player Tiny Pangaea, Online).** Turn 192 opened a free policy window at
//! +40.8 Gold a turn with 420 Gold and a deck of Levée en Masse, Lightning
//! Warfare, Military First, Ecommerce, Economic Union, Five-Year Plan, Music
//! Censorship and Liberalism. The base deck review (`revise_policy_deck`,
//! forced on a free window) re-seated the whole deck before the strategic
//! pass ran, so Levée en Masse and Economic Union were already gone when
//! `strategic_policies` read the deck, and the pass's own swaps never named
//! them. The host read -29.8 a turn the next frame, 0 Gold from turn 193 and
//! -106 by turn 195; the unit bill went from 108 to 187 and the host
//! disbanded Modern Armor, Rocket Artillery, Spec Ops and a Destroyer.
//! Military power fell from 1,179 (t190) to 579 (t200) while a rival was 15
//! turns from a Science victory. `solvent-or-hold` guards a card only while
//! income is already not positive, so the swap that made it negative passed.
//!
//! **The rule.** Income is projected against the deck the turn began with
//! (`AdvancedAi::turn_start_policies`, the deck the host's income was
//! earned with): the turn's income, less what every card given up since then
//! paid, plus what every card slotted since then pays. A card pays its unit
//! maintenance discount on our paying army (`upkeep_card_value`) plus its
//! estimated Gold (`card_gold_estimate`; Economic Union at the pass's wartime
//! marginal when the pass prices it). Because the projection reads the whole
//! deck, it counts the base review's drops, a government change's pruning
//! and the pass's own earlier swaps together.
//!
//! - Before the swaps, while the projection is at or below zero, the cards
//!   the turn began with that the deck has given up are wanted back, most
//!   valuable first, until it is positive. They take only a free slot or an
//!   unwanted card's, as every wanted card does.
//! - A swap that would give up a card for one paying less keeps the card when
//!   the projected income after it is at or below zero.
//!
//! Journalled as "Keeping X while income is not positive", the detail
//! starting with the tag, for each card still held after the pass. With the
//! gene off, only a Domination seat's imminent military-upkeep loss is guarded.

use super::*;
use crate::shared_sort::SharedSort;

/// What each card pays and the deck the turn began with: the projection the
/// policy pass keeps above zero.
pub(super) struct ArmyPay {
    /// The host's income this turn, earned with `turn_start`.
    gold_per_turn: f64,
    /// The deck the turn began with.
    turn_start: BTreeSet<Name>,
    /// The default emergency protects just this previously held upkeep card.
    /// The opt-in path protects any paying card and leaves this unset.
    emergency_upkeep: Option<Name>,
    /// Each priced card's upkeep relief and Gold, in Gold a turn.
    paid: BTreeMap<Name, (f64, f64)>,
}

impl ArmyPay {
    /// Gold a turn `card` adds to income: its upkeep relief plus its Gold.
    pub(super) fn income(&self, card: &str) -> f64 {
        self.paid
            .get(&Name::new(card))
            .map_or(0.0, |(upkeep, gold)| upkeep + gold)
    }

    /// Projected income with `deck` slotted: the turn's income, less what
    /// every card given up since the turn began paid, plus what every card
    /// slotted since then pays.
    pub(super) fn projected(&self, deck: &BTreeSet<Name>) -> f64 {
        let lost: f64 = self
            .turn_start
            .iter()
            .filter(|card| !deck.contains(*card))
            .map(|card| self.income(card.as_str()))
            .sum();
        let gained: f64 = deck
            .iter()
            .filter(|card| !self.turn_start.contains(*card))
            .map(|card| self.income(card.as_str()))
            .sum();
        self.gold_per_turn - lost + gained
    }

    /// The projected income if `incoming` took `current`'s slot in `deck`,
    /// when that keeps `current`: `current` pays more than `incoming` and
    /// the projection would be at or below zero.
    pub(super) fn keeps(
        &self,
        deck: &BTreeSet<Name>,
        current: &str,
        incoming: &str,
    ) -> Option<f64> {
        if self
            .emergency_upkeep
            .is_some_and(|protected| protected.as_str() != current)
        {
            return None;
        }
        let (lost, gained) = (self.income(current), self.income(incoming));
        if lost <= gained + 1e-9 {
            return None;
        }
        let after = self.projected(deck) - lost + gained;
        (after <= 0.0).then_some(after)
    }

    /// The cards the turn began with that `deck` has given up and
    /// `slottable` allows, most valuable first, while the projection is at or
    /// below zero, each with the projection without it.
    pub(super) fn restores(
        &self,
        deck: &BTreeSet<Name>,
        slottable: impl Fn(&Name) -> bool,
    ) -> Vec<(Name, f64)> {
        let mut projected = self.projected(deck);
        let mut given_up: Vec<(Name, f64)> = self
            .turn_start
            .iter()
            .filter(|card| {
                self.emergency_upkeep
                    .is_none_or(|protected| protected == **card)
                    && !deck.contains(*card)
                    && slottable(card)
            })
            .map(|card| (*card, self.income(card.as_str())))
            .filter(|(_, income)| *income > 0.0)
            .collect();
        given_up.sort_by_shared(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut back = Vec::new();
        for (card, income) in given_up {
            if projected > 0.0 {
                break;
            }
            back.push((card, projected));
            projected += income;
        }
        back
    }

    /// The journal detail for keeping `card` at a projection of `after`;
    /// `incoming` is the card that would have taken its slot, `None` when
    /// the deck review had already given it up.
    pub(super) fn detail(&self, card: &str, after: f64, incoming: Option<&str>) -> String {
        let (upkeep, gold) = self
            .paid
            .get(&Name::new(card))
            .copied()
            .unwrap_or((0.0, 0.0));
        let pays = match (upkeep > 0.0, gold > 0.0) {
            (true, true) => format!("{upkeep:.0} upkeep and {gold:.0} Gold"),
            (true, false) => format!("{upkeep:.0} upkeep"),
            _ => format!("{gold:.0} Gold"),
        };
        let why = match incoming {
            Some(incoming) => format!("{} would have taken its slot", plain(incoming)),
            None => "the deck review had already given its slot away".to_string(),
        };
        format!(
            "policy-swap-keeps-the-army-paid: {:+.1} Gold a turn would fall to {after:+.1} \
             without its {pays}; {why}",
            self.gold_per_turn
        )
    }
}

impl AdvancedAi {
    /// The held military discount that is already funding next turn. Do not
    /// reserve a card from a harmless deficit or a unit with no upkeep to
    /// save. A genuinely obsolete card is never requested back.
    fn domination_imminent_upkeep_loss(&self, g: &Game, pid: usize) -> Option<(Name, f64)> {
        if self.active_victory_target(g) != Some(VictoryTarget::Domination) || g.is_arena() {
            return None;
        }
        let player = &g.players[pid];
        // After a native government confirmation, paying to reopen its
        // policy screen can cost far more than the remaining treasury. Three
        // turns covers the observed Scythia t89--92 loss of Conscription.
        // Modeled policy choice is available again on the next turn.
        let window = if g.host_policy_change_window(pid) == Some(true) {
            3.0
        } else {
            1.0
        };
        let income_to_empty = player.gold_per_turn + player.gold / window;
        if !income_to_empty.is_finite() {
            return None;
        }
        let discounts: Vec<(Name, f64)> = self
            .turn_start_policies
            .iter()
            .copied()
            .filter(|card| matches!(card.as_str(), "conscription" | "levee_en_masse"))
            .filter_map(|card| {
                let discount = g
                    .rules
                    .policies
                    .get(&card)?
                    .effects
                    .get("unit_maintenance_discount")?;
                (*discount > 0.0).then_some((card, *discount))
            })
            .collect();
        let max_discount = discounts
            .iter()
            .map(|(_, discount)| *discount)
            .fold(0.0, f64::max);
        if max_discount == 0.0 {
            return None;
        }
        let units = g.player_unit_ids(pid);
        if income_to_empty > max_discount * units.len() as f64 {
            return None;
        }
        let bills: Vec<f64> = units
            .into_iter()
            .filter_map(|uid| {
                let unit = &g.units[&uid];
                let spec = &g.rules.units[unit.kind];
                if spec.class != "military" {
                    return None;
                }
                let formation = match unit.formation {
                    1 => 1.5,
                    2.. => 2.0,
                    _ => 1.0,
                };
                // The native quote already includes formation. Per-unit
                // relief is capped by this gross bill in both engines.
                let gross = g
                    .host_unit_facts
                    .get(&uid)
                    .and_then(|facts| facts.maintenance)
                    .unwrap_or(spec.maintenance * formation);
                (gross.is_finite() && gross > 0.0).then_some(gross)
            })
            .collect();
        discounts
            .into_iter()
            .filter_map(|(card, discount)| {
                let savings: f64 = bills.iter().map(|gross| discount.min(*gross)).sum();
                (savings >= 3.0
                    && player.gold_per_turn < savings
                    && income_to_empty <= savings
                    && (player.policies.contains(&card)
                        || g.available_policies(pid).contains(&card)))
                .then_some((card, savings))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }

    /// `policy-swap-keeps-the-army-paid`: the pass's projection, pricing the
    /// cards the turn began with, the cards held now and `wanted`.
    /// `wartime_union` is Economic Union's wartime marginal when the pass
    /// prices it. With the gene off, price only an imminent Domination emergency.
    pub(super) fn army_pay(
        &self,
        g: &Game,
        pid: usize,
        wanted: &[&str],
        wartime_union: Option<f64>,
    ) -> Option<ArmyPay> {
        let emergency = if self.policy_swap_keeps_the_army_paid {
            None
        } else {
            Some(self.domination_imminent_upkeep_loss(g, pid)?)
        };
        let mut paid = BTreeMap::new();
        let cards = self
            .turn_start_policies
            .iter()
            .chain(g.players[pid].policies.iter())
            .copied()
            .chain(wanted.iter().map(|&card| Name::new(card)));
        for card in cards {
            paid.entry(card).or_insert_with(|| {
                let upkeep = emergency
                    .filter(|(protected, _)| *protected == card)
                    .map_or_else(
                        || Self::upkeep_card_value(g, pid, card.as_str()),
                        |(_, savings)| savings,
                    );
                let gold = match wartime_union {
                    Some(marginal) if card == "economic_union" => marginal,
                    _ => Self::card_gold_estimate(g, pid, card.as_str()),
                };
                (upkeep, gold)
            });
        }
        Some(ArmyPay {
            gold_per_turn: g.players[pid].gold_per_turn,
            turn_start: self.turn_start_policies.clone(),
            emergency_upkeep: emergency.map(|(card, _)| card),
            paid,
        })
    }
}

#[cfg(test)]
mod tests;
