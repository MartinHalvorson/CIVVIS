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
//!
//! So does one that drives the victory itself, which the measure cannot see: it counts no
//! Tourism and no Production toward launches. Game 9's Culture seat, asked again on turn 155,
//! gave Heritage Tourism's seat to Republican Legacy; in 120 simulated games to the end,
//! Culture seats ended with 12 fewer foreign tourists of 130 (z -2.0).

use super::deck::{Deck, Outlook};
use super::*;

const LEGACY: &str = "gov_classical_republic";

impl AdvancedAi {
    /// Measures Republican Legacy, every seated card and every card that asks for a seat.
    /// Returns what was measured, before the cards that need not compare are set apart.
    pub(super) fn measure_the_legacy(
        &self,
        g: &mut Game,
        now: &Outlook,
        deck: &mut Deck,
    ) -> BTreeMap<Name, f64> {
        if !self.republican_legacy_claims_its_seat {
            return BTreeMap::new();
        }
        let legacy = Name::new(LEGACY);
        let available = g.available_policies(now.pid);
        let mut cards: Vec<Name> = g.players[now.pid].policies.iter().copied().collect();
        if !cards.contains(&legacy) && !available.contains(&legacy) {
            return BTreeMap::new();
        }
        let asking = deck.cards.iter().map(|card| Name::new(card));
        cards.extend(asking.filter(|card| available.contains(card)));
        cards.push(legacy);
        cards.sort();
        cards.dedup();
        let measured = self.worth_beside_the_deck(g, now, &cards);
        let mut beside = measured.clone();
        let planning = self.plays_planning_rules();
        for (card, worth) in &mut beside {
            if self.drives_the_victory(g, now, card, planning)
                || (planning && Self::active_unmeasured_card(g, now, deck, card.as_str()))
            {
                *worth = f64::INFINITY;
            }
        }
        deck.beside_the_legacy = beside;
        measured
    }

    /// Whether `card` is an active timed production, Builder-charge, or combat
    /// card whose effect is invisible to per-turn `city_yields` diffs
    /// (`measured_worth` reads it as `0.0`), so Republican Legacy must not
    /// evict it while it is actively earning its slot.
    fn active_unmeasured_card(g: &Game, now: &Outlook, deck: &Deck, card: &str) -> bool {
        if !deck.wants(card) || deck.without_yield.contains(card) {
            return false;
        }
        let training = |kind: &str| {
            now.cities.iter().any(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == kind
                )
            })
        };
        match card {
            "serfdom" | "public_works" | "ilkum" => {
                deck.builder == Some(card) || training("builder")
            }
            "colonization" | "expropriation" => training("settler"),
            "corvee" | "gothic_architecture" | "skyscrapers" => {
                deck.wonder == Some(card)
                    || now
                        .cities
                        .iter()
                        .any(|cid| matches!(g.cities[cid].queue.first(), Some(Item::Wonder { .. })))
            }
            "limes" => {
                deck.limes.is_some()
                    || now.cities.iter().any(|cid| {
                        matches!(
                            g.cities[cid].queue.first(),
                            Some(Item::Building { building }) if g.rules.is_wall(*building)
                        )
                    })
            }
            "wars_of_religion" | "gov_oligarchy" | "gov_fascism" | "twilight_valor" => {
                now.at_major_war
            }
            "religious_orders" | "inquisition" => {
                now.objective == GrandStrategy::Religion || g.players[now.pid].religion.is_some()
            }
            _ => false,
        }
    }

    /// Whether `card` speeds up the plan's victory in a way no city-yield diff
    /// shows: Tourism (or Hells Bells Rock Band promotions) for Culture,
    /// Space Race launch production or Spaceport Aluminum (Lagrange Lasers)
    /// for Science, major Diplomatic Favor for Diplomacy, and enemy-territory
    /// movement / Giant Death Robot production for Conquest.
    fn drives_the_victory(&self, g: &Game, now: &Outlook, card: &Name, planning: bool) -> bool {
        let Some(policy) = g.rules.policies.get(card) else {
            return false;
        };
        let raises = |kind: &str| {
            let mut effects = policy.effects.iter();
            effects.any(|(name, value)| name.ends_with(kind) && *value > 0.0)
        };
        let target = planning.then(|| self.active_victory_target(g)).flatten();
        let culture =
            now.objective == GrandStrategy::Culture || target == Some(VictoryTarget::Culture);
        let science =
            now.objective == GrandStrategy::Science || target == Some(VictoryTarget::Science);
        let diplomacy =
            now.objective == GrandStrategy::Diplomacy || target == Some(VictoryTarget::Diplomacy);
        let religion =
            now.objective == GrandStrategy::Religion || target == Some(VictoryTarget::Religion);
        let conquest =
            now.objective == GrandStrategy::Conquest || target == Some(VictoryTarget::Domination);
        if culture && (raises("tourism_pct") || (planning && raises("rock_band_any_promotion"))) {
            return true;
        }
        if science
            && ((raises("space_project_production_pct")
                && (Self::builds_a_launch(g, now.pid)
                    || (planning && Self::has_a_spaceport(g, now.pid))))
                || (planning && raises("spaceport_aluminum") && Self::has_a_spaceport(g, now.pid)))
        {
            return true;
        }
        if planning
            && religion
            && g.players[now.pid].religion.is_some()
            && (raises("holy_site_building_faith_pct")
                || raises("holy_site_adjacency_pct")
                || raises("religious_strength"))
        {
            return true;
        }
        if planning
            && diplomacy
            && policy
                .effects
                .iter()
                .any(|(name, value)| name.as_str() == "diplomatic_favor_per_turn" && *value >= 2.0)
        {
            return true;
        }
        planning && conquest && (raises("enemy_start_movement") || raises("gdr_production_pct"))
    }

    fn has_a_spaceport(g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid)
            .iter()
            .any(|city| g.city_has_district_family(&g.cities[city], crate::name!("spaceport")))
    }

    fn builds_a_launch(g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid).iter().any(|city| {
            matches!(
                g.cities[city].queue.first(),
                Some(Item::Project { project })
                    if g.rules.projects[project].district == Some(Name::new("spaceport"))
            )
        })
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
