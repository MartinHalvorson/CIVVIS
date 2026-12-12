//! `culture-deck-seats-the-great-person-cards`: a seat aiming at a Culture
//! victory wants Literary Tradition (+2 Great Writer points a turn, Drama and
//! Poetry) and Frescoes (+2 Great Artist points a turn and +2 more for every
//! Art Museum, Humanism) in its wildcard slots.
//!
//! **Why (live Deity, 6-player Continents, Online, the 30 Culture-seat games
//! of 2026-11-18/19 that reached turn 150).** Visitors come from Great Works,
//! and Great Works come from Great Writers, Artists and Musicians, which the
//! Deity rivals race us for. The seats that got close (Pericles and Lady Six
//! Sky won, Gorgo reached 532 of 556) earned 3,200-6,300 Writer, Artist and
//! Musician points by t175 and held 20-38 works; the weak ones earned
//! 600-2,200 and held 1-11, and by t150 had taken 0-3 Great Writers while
//! the rivals took 15-24. Neither card was slotted on
//! any turn of any of the 30 games, though the host offered Literary
//! Tradition from Drama and Poetry (t28-46) and Frescoes from Humanism
//! (t73-115): every wildcard went to Urban Planning, Liberalism,
//! Colonization, Serfdom or Rationalism. The two cards were worth a median
//! 276 and 360 points by t175 at the seats' own Art Museum counts, about a
//! fifth of the gap between the strong seats and the weak ones.
//!
//! **Why the deck never took them.** The Culture portfolio in
//! `strategic_policies` names neither card, and the ordinary deck
//! (`policy_deck::empire_reading`) prices yields, strength, influence and
//! upkeep: a Great Person point card reads exactly zero there and loses every
//! wildcard to any card worth a rounding error of Production.
//!
//! **The gene.** While the active victory target is Culture and the lane is
//! not released, both cards join the deck right behind Aesthetics (or at its
//! head), so `desired_set` keeps them once slotted. Frescoes leads once the
//! empire holds an Art Museum (four points against Literary Tradition's two),
//! Literary Tradition before that. They are wildcard-only cards, so they take
//! only a wildcard seat from a card the plan does not want, the oldest first;
//! the timed Settler and Builder cards, the contest and emergency cards and
//! every other wanted card keep theirs, and so does a held production card
//! that boosts a city's queue head this turn (`deck_queue`'s queue-card
//! signature: Colonization under a queued Settler, Agoge under a Spearman).
//!
//! In self-play the claim needs space for all of the person's works and
//! consumes the entire point bank. Once the bank covers an offer that cannot
//! be activated, lend the wildcard to the rest of the deck until space opens
//! or the next offer needs more points. A host can recruit a physical unit
//! before its slots are ready. Only its own exhausted-class list ends that
//! reservation. Off, nothing changes.
//!
//! **Replays.** On 60 live policy windows of six Culture games (three weak,
//! Gorgo and the two wins), Drama and Poetry to t160, the on arm of the first
//! build changed the deck on 43 and nothing else: Literary Tradition 38
//! times, Frescoes 13, over Raj, Colonization, Civil Prestige, Scripture,
//! Agoge and Natural Philosophy. Chiefdom (no wildcard) read the same. Ten of
//! those swaps took Colonization under a queued Settler or Agoge under a
//! queued early soldier; the queue-card spare above was added after them so
//! those two keep their seats.
//!
//! Grep the journal for `culture-deck-seats-the-great-person-cards:`.

use super::*;

impl AdvancedAi {
    /// The Great Person cards a Culture seat wants, in the order it wants
    /// them. Empty with the gene off, off the Culture lane or once it is lost.
    pub(super) fn culture_great_person_cards(
        &self,
        g: &Game,
        pid: usize,
        city_ids: &[u32],
    ) -> Vec<&'static str> {
        if !self.culture_deck_seats_the_great_person_cards
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
        {
            return Vec::new();
        }
        let museums = Self::art_museums(g, city_ids);
        let mut order = [("literary_tradition", "writer"), ("frescoes", "artist")];
        if museums > 0 {
            order.reverse();
        }
        let cards: Vec<_> = order
            .into_iter()
            .filter_map(|(card, kind)| Self::creator_card_can_help(g, pid, kind).then_some(card))
            .collect();
        think!(self.journal(), Policies, Detail,
        "Great Person cards for the Culture deck";
        "culture-deck-seats-the-great-person-cards: {} wanted with {museums} Art Museums",
        if cards.is_empty() {
            "neither card".to_owned()
        } else {
            cards.iter().map(|card| plain(card)).collect::<Vec<_>>().join(" then ")
        });
        cards
    }

    fn creator_card_can_help(g: &Game, pid: usize, kind: &str) -> bool {
        let player = &g.players[pid];
        if let Some(exhausted) = &player.live_great_person_exhausted {
            return !exhausted.contains(kind);
        }
        if player.live_great_person_offers.is_some() || player.live_open_great_work_slots.is_some()
        {
            // An older host may omit exhaustion. A gap between offers does
            // not end a class, and CIVVIS's local offer can be a different one.
            return true;
        }
        g.great_person_class_earnable(pid, kind)
            && (player.gpp.get(kind).copied().unwrap_or_default() < g.gp_cost(pid, kind)
                || g.can_activate_current_great_person(pid, kind))
    }

    /// Art Museums (or a civilization's replacement) standing in our cities.
    fn art_museums(g: &Game, city_ids: &[u32]) -> usize {
        city_ids
            .iter()
            .filter_map(|city| g.cities.get(city))
            .map(|city| {
                city.buildings
                    .iter()
                    .filter(|building| {
                        g.building_is_family(*building, crate::name!("art_museum"))
                            && !city.pillaged_buildings.contains(*building)
                    })
                    .count()
            })
            .sum()
    }
}

#[cfg(test)]
mod tests;
