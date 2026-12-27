//! `late-military-diplo-and-gpp-cards`:
//!
//! Evaluates seven high-impact non-Dark-Age policy cards from
//! `data/policies.json` that are currently absent (`0` hits) from `src/ai/`:
//!
//! 1. **`machiavellianism`** (Diplomatic, `diplomatic_service`): `+50%` Spy
//!    Production and `-25%` Spy mission duration whenever training a Spy or
//!    running `>= 2` Spies.
//! 2. **`third_alternative`** (Military, `totalitarianism`): `+2 Culture, +4 Gold`
//!    per Power Plant, Research Lab, and Military Academy when `>= 3` stand.
//! 3. **`invention`** (Wildcard, `humanism`): `+4` Great Engineer points plus
//!    `+2` per Workshop when `>= 3` Workshops stand (captures Watt, Tesla,
//!    da Vinci, Goddard, Korolev, von Braun).
//! 4. **`finest_hour`** (Wildcard, `suffrage`): `+5` home-territory Combat
//!    Strength when at war with a major civilization.
//! 5. **`martial_law`** (Wildcard, `totalitarianism`): `-25%` war weariness and
//!    `+4` garrison Loyalty while at war with a major with amenity/loyalty
//!    pressure.
//! 6. **`future_counter_diplomatic`** (Wildcard, `information_warfare`):
//!    `+1` Favor/turn and `50%` Favor refund on Diplomatic Victory resolution
//!    when Diplomacy Victory is open and this seat competes in Congress.
//! 7. **`public_transport`** (Economic, `urbanization`): `+3..+4 Food`,
//!    `+1..+2 Prod`, `+1 Gold` per Neighborhood when `>= 2` stand.
//!
//! Opt-in; off by default.

use super::*;

const MIN_WORKSHOPS_FOR_INVENTION: usize = 3;
const MIN_LATE_BUILDINGS_FOR_THIRD_ALT: usize = 3;
const MIN_NEIGHBORHOODS_FOR_PUBLIC_TRANSPORT: usize = 2;

impl AdvancedAi {
    /// Hook in `src/ai/advanced/policies/deck.rs` (`wanted_cards`): promote
    /// high-value Military, Diplomatic, Wildcard, and Neighborhood cards when
    /// the live board genuinely pays for them.
    pub(super) fn apply_late_military_diplo_and_gpp_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.late_military_diplo_and_gpp_cards || !self.plays_planning_rules() {
            return;
        }
        let available = g.available_policies(pid);
        let offered = |card: &str| available.contains(&Name::new(card));
        let mut push_unique = |card: &'static str| {
            if !timely.contains(&card) {
                timely.push(card);
            }
        };

        let cids = g.player_city_ids(pid);
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });

        // 1. Diplomatic slot: Machiavellianism (+50% Spy prod, -25% mission time).
        if offered("machiavellianism") {
            let training_spy = cids.iter().any(|cid| {
                matches!(
                    g.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == crate::name!("spy")
                )
            });
            let active_spies = g
                .units
                .values()
                .filter(|u| u.owner == pid && u.kind == crate::name!("spy"))
                .count();
            if training_spy || active_spies >= 2 {
                push_unique("machiavellianism");
            }
        }

        // 2. Military slot: Third Alternative (+2 Cul, +4 Gold per late building).
        if offered("third_alternative") {
            let late_buildings: usize = cids
                .iter()
                .map(|cid| {
                    g.cities[cid]
                        .buildings
                        .iter()
                        .filter(|b| {
                            matches!(
                                b.as_str(),
                                "coal_power_plant"
                                    | "oil_power_plant"
                                    | "nuclear_power_plant"
                                    | "research_lab"
                                    | "military_academy"
                            )
                        })
                        .count()
                })
                .sum();
            if late_buildings >= MIN_LATE_BUILDINGS_FOR_THIRD_ALT {
                push_unique("third_alternative");
            }
        }

        // 3. Wildcard: Finest Hour (+5 home combat) & Martial Law during major wars.
        if at_major_war {
            if offered("finest_hour") {
                push_unique("finest_hour");
            }
            if offered("martial_law") {
                let pressed_cities = cids
                    .iter()
                    .filter(|cid| {
                        let c = &g.cities[*cid];
                        c.original_owner != pid || g.city_amenity_surplus(c) < 0
                    })
                    .count();
                if pressed_cities >= 2 {
                    push_unique("martial_law");
                }
            }
        }

        // 4. Wildcard: Future Counter-Diplomatic (Favor + 50% DVP ballot refund).
        if offered("future_counter_diplomatic")
            && g.victory_conditions.is_enabled("diplomacy")
            && (matches!(objective, GrandStrategy::Diplomacy) || g.players[pid].dvp >= 10)
        {
            push_unique("future_counter_diplomatic");
        }

        // 5. Wildcard: Invention (+4 + 2/Workshop Great Engineer points).
        if offered("invention")
            && matches!(
                objective,
                GrandStrategy::Science | GrandStrategy::Culture | GrandStrategy::Expansion
            )
            && g.great_person_class_earnable(pid, "engineer")
        {
            let workshops = cids
                .iter()
                .filter(|cid| g.cities[cid].buildings.contains(&crate::name!("workshop")))
                .count();
            if workshops >= MIN_WORKSHOPS_FOR_INVENTION {
                push_unique("invention");
            }
        }

        // 6. Economic: Public Transport (+3..4 Food, +1..2 Prod, +1 Gold per Neighborhood).
        if offered("public_transport") {
            let neighborhoods: usize = cids
                .iter()
                .map(|cid| {
                    g.cities[cid]
                        .districts
                        .keys()
                        .filter(|d| g.district_family(**d) == crate::name!("neighborhood"))
                        .count()
                })
                .sum();
            if neighborhoods >= MIN_NEIGHBORHOODS_FOR_PUBLIC_TRANSPORT {
                push_unique("public_transport");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy_fixture() -> (Game, Vec<u32>) {
        let mut g = Game::new_full(2, 24, 16, 43_007, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
        let c3 = g.found_city_for(0, crate::hex::offset_to_axial(14, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        g.board_written();
        (g, vec![c1, c2, c3])
    }

    #[test]
    fn off_is_silent() {
        let (mut g, cids) = policy_fixture();
        g.players[0]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.cities.get_mut(&cids[0]).unwrap().queue.push(Item::Unit {
            unit: crate::name!("spy"),
        });
        let ai = AdvancedAi::new();
        assert!(!ai.late_military_diplo_and_gpp_cards);
        assert!(!AdvancedAi::legacy().late_military_diplo_and_gpp_cards);
        let mut timely = Vec::new();
        ai.apply_late_military_diplo_and_gpp_cards(&g, 0, GrandStrategy::Science, &mut timely);
        assert!(timely.is_empty());
    }

    #[test]
    fn slots_machiavellianism_third_alternative_and_invention_when_board_pays() {
        let (mut g, cids) = policy_fixture();
        g.players[0]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.players[0].civics.insert(crate::name!("totalitarianism"));
        g.players[0].civics.insert(crate::name!("humanism"));
        g.cities.get_mut(&cids[0]).unwrap().queue.push(Item::Unit {
            unit: crate::name!("spy"),
        });
        for &cid in &cids {
            let city = g.cities.get_mut(&cid).unwrap();
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("research_lab"));
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_late_military_diplo_and_gpp_cards();
        let mut timely = Vec::new();
        ai.apply_late_military_diplo_and_gpp_cards(&g, 0, GrandStrategy::Science, &mut timely);
        assert!(
            timely.contains(&"machiavellianism"),
            "Training a Spy should slot machiavellianism, got {timely:?}"
        );
        assert!(
            timely.contains(&"third_alternative"),
            "3 Research Labs should slot third_alternative, got {timely:?}"
        );
        assert!(
            timely.contains(&"invention"),
            "3 Workshops in Science lane should slot invention, got {timely:?}"
        );
    }
}
