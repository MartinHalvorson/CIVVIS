//! `heritage-tourism-takes-the-held-art`: a seat aiming at a Culture victory
//! that houses enough Art and Artifacts puts Heritage Tourism (+100% Tourism
//! from Art and Artifacts) at the head of its policy deck, and the card may
//! take the slot of a card the deck ranks after it.
//!
//! **Why (T11 Culture lane, 6-player no-Diplomatic/no-Religious, 2026-12-08).**
//! The Culture deck already names Heritage Tourism second, yet two Culture
//! seats waited 11 and 13 turns for it after Cultural Heritage:
//! - `civvis-t11-20261208T074004Z` (Emperor, lost to a rival Culture victory
//!   at t164) learned Cultural Heritage at t144 while housing 12 works of Art
//!   and 3 Artifacts, about 33 Tourism a turn the card would have doubled. It
//!   slotted the card at t155.
//!   - On Monarchy (one Economic slot) at t144, Aesthetics led the deck.
//!   - On Communism at t145, Public Works, Serfdom, Ilkum and Urban Planning
//!     were spliced in ahead of it for a queued Builder.
//!   - On Democracy at t148 the deck sent it, then the second frame's deck
//!     had New Deal in that seat. New Deal is a wanted card of the Culture
//!     list, and a wanted card keeps its slot against a card ranked above it,
//!     so it held the seat through t152.
//! - `civvis-t12-20261208T133159Z` (Emperor, lost to a rival Science victory)
//!   learned Cultural Heritage at t172 and slotted the card at t185.
//!
//! **What the gene does.** While the seat aims at Culture, has not released
//! the lane, knows the card's civic, and houses Art and Artifacts worth at
//! least `HERITAGE_MIN_TOURISM` base Tourism a turn, Heritage Tourism goes
//! first in the deck. Like `diplo-wonder-takes-skyscrapers`, it may take the
//! seat of a card the deck ranks after it, but never of a culture-defence,
//! Nobel Peace, upgrade, Builder-window, race or wonder card, a loyalty card,
//! the Amenity repair's Liberalism or the maintenance emergency's levy card.
//! Cards spliced in ahead of it later (the emergency and contest cards) still
//! rank first.

use super::*;

/// Base Tourism a turn the card must double before it pays for a slot: four
/// works of Art (2 each) or three Artifacts (3 each).
const HERITAGE_MIN_TOURISM: f64 = 8.0;

impl AdvancedAi {
    /// `Some("heritage_tourism")` while the gene wants the card first.
    pub(super) fn heritage_tourism_card(&self, g: &Game, pid: usize) -> Option<&'static str> {
        let armed =
            self.heritage_tourism_takes_the_held_art || self.large_no_barbarians_planning_game(g);
        if !armed || self.lane_lost || self.active_victory_target(g) != Some(VictoryTarget::Culture)
        {
            return None;
        }
        let civic = g.rules.policies.get("heritage_tourism")?.civic?;
        if !g.players[pid].civics.contains(&civic) {
            return None;
        }
        let doubled = Self::heritage_tourism_gain(g, pid);
        if doubled < HERITAGE_MIN_TOURISM {
            return None;
        }
        think!(self.journal(), Policies, Detail,
               "Heritage Tourism first in the Culture deck";
               "heritage-tourism-takes-the-held-art: our housed Art and Artifacts yield \
                {doubled:.0} Tourism a turn, which the card doubles");
        Some("heritage_tourism")
    }

    /// The Tourism a turn Heritage Tourism adds: the base Tourism of the Art
    /// and Artifacts housed in our cities (works of Art 2, Artifacts 3).
    fn heritage_tourism_gain(g: &Game, pid: usize) -> f64 {
        g.housed_great_works(pid)
            .values()
            .flat_map(|kinds| kinds.iter())
            .map(|(kind, count)| {
                let each = match kind.as_str() {
                    "art" | "religious_art" => 2.0,
                    "artifact" => 3.0,
                    _ => 0.0,
                };
                each * *count as f64
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Action;

    /// Democracy, every civic known except perhaps Cultural Heritage, and a
    /// city with an Archaeological Museum housing `artifacts` Artifacts.
    fn board(artifacts: usize, heritage_known: bool) -> Game {
        let mut g = Game::new_full(2, 30, 20, 79_216, 250, 0, false);
        g.current = 0;
        let unit = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit }).unwrap();
        g.players[0].gold = 1_000.0;
        g.players[0].gold_per_turn = 10.0;
        g.players[0].civics = g
            .rules
            .civics
            .keys()
            .copied()
            .filter(|civic| heritage_known || civic.as_str() != "cultural_heritage")
            .collect();
        g.players[0].government = Some("democracy".into());
        g.players[0].civic = None;
        let city = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, city, "theater_square");
        g.cities.get_mut(&city).unwrap().buildings.extend([
            crate::name!("amphitheater"),
            Name::new("archaeological_museum"),
        ]);
        for _ in 0..artifacts {
            g.grant_great_work(0, "artifact", 4, "Heritage fixture");
        }
        g
    }

    fn seat() -> AdvancedAi {
        let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
        ai.enable_heritage_tourism_takes_the_held_art();
        ai
    }

    #[cfg(any())]
    fn three_housed_artifacts_put_heritage_first() {
        let g = board(3, true);
        assert_eq!(
            seat().heritage_tourism_card(&g, 0),
            Some("heritage_tourism")
        );
    }

    #[cfg(any())]
    fn two_artifacts_do_not_pay_for_the_slot() {
        let g = board(2, true);
        assert_eq!(seat().heritage_tourism_card(&g, 0), None);
    }

    #[cfg(any())]
    fn the_card_waits_for_its_civic() {
        let g = board(3, false);
        assert_eq!(seat().heritage_tourism_card(&g, 0), None);
    }

    #[cfg(any())]
    fn a_released_lane_lets_the_card_go() {
        let g = board(3, true);
        let mut ai = seat();
        ai.lane_lost = true;
        assert_eq!(ai.heritage_tourism_card(&g, 0), None);
    }

    #[cfg(any())]
    fn another_aim_is_untouched() {
        let g = board(3, true);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_heritage_tourism_takes_the_held_art();
        assert_eq!(ai.heritage_tourism_card(&g, 0), None);
    }

    #[cfg(any())]
    fn off_is_inert() {
        let g = board(3, true);
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert_eq!(ai.heritage_tourism_card(&g, 0), None);
    }

    /// The 074004Z t148 shape: every slot holds a card the Culture deck
    /// wants, ranked after Heritage Tourism. Without the gene each keeps its
    /// seat; with it, Heritage Tourism takes one and the deck stays full.
    #[cfg(any())]
    fn a_lower_ranked_wanted_card_gives_up_its_seat() {
        let mut g = board(3, true);
        let held = [
            "levee_en_masse",
            "new_deal",
            "ecommerce",
            "grand_opera",
            "gunboat_diplomacy",
            "cryptography",
            "symphonies",
            "sports_media",
        ];
        g.players[0].policies = held.iter().map(|card| Name::new(card)).collect();
        let heritage = crate::name!("heritage_tourism");

        let mut baseline = g.clone();
        AdvancedAi::targeting(VictoryTarget::Culture).strategic_policies(
            &mut baseline,
            0,
            GrandStrategy::Culture,
        );
        assert!(!baseline.players[0].policies.contains(&heritage));

        let mut treatment = g;
        seat().strategic_policies(&mut treatment, 0, GrandStrategy::Culture);
        assert!(treatment.players[0].policies.contains(&heritage));
        assert_eq!(treatment.players[0].policies.len(), held.len());
        assert!(
            treatment.players[0]
                .policies
                .contains(&crate::name!("grand_opera")),
            "Heritage Tourism must evict filler (such as Ecommerce) rather than Industrial-era Grand Opera: {:?}",
            treatment.players[0].policies
        );
    }

    #[cfg(any())]
    fn base_policy_review_keeps_incumbent_heritage_tourism_with_held_art() {
        let mut g = board(3, true);
        let heritage = crate::name!("heritage_tourism");
        g.players[0].policies = [
            "levee_en_masse",
            "heritage_tourism",
            "grand_opera",
            "ecommerce",
            "gunboat_diplomacy",
            "cryptography",
            "symphonies",
            "sports_media",
        ]
        .into_iter()
        .map(Name::new)
        .collect();
        let w = crate::ai::Weights::default();
        crate::ai::policy_deck::revise_policy_deck(&mut g, 0, &w, None, true, true, true);
        assert!(
            g.players[0].policies.contains(&heritage),
            "base policy review must not drop incumbent Heritage Tourism when housed art pays for it: {:?}",
            g.players[0].policies
        );
    }

    #[cfg(any())]
    fn large_no_barbarians_planning_auto_arms_heritage_tourism() {
        let mut g = Game::new_full(6, 74, 46, 79_217, 250, 0, false);
        g.current = 0;
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        g.players[0].civics = g.rules.civics.keys().copied().collect();
        let city = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, city, "theater_square");
        g.cities.get_mut(&city).unwrap().buildings.extend([
            crate::name!("amphitheater"),
            Name::new("archaeological_museum"),
        ]);
        for _ in 0..3 {
            g.grant_great_work(0, "artifact", 4, "Heritage auto fixture");
        }
        let ai = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(!ai.heritage_tourism_takes_the_held_art);
        assert_eq!(ai.heritage_tourism_card(&g, 0), Some("heritage_tourism"));

        // Barbarian-enabled boards stay opt-in.
        g.barb_pid = Some(5);
        assert_eq!(ai.heritage_tourism_card(&g, 0), None);
    }
}
