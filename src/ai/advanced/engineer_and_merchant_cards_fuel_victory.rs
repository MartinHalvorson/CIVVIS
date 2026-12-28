//! `engineer-and-merchant-cards-fuel-victory`: slot `invention` and
//! `laissez_faire` across all victory lanes when empire buildings and active
//! Great Person pools make them high-value Wildcard multipliers.
//!
//! `invention` (Humanism: +4 Great Engineer points/turn plus +2 per Workshop)
//! and `laissez_faire` (Capitalism: +2 Great Merchant points per Bank, +4 per
//! Stock Exchange, +2 Great Admiral points per Shipyard, +4 per Seaport) are
//! both fully implemented in the rules engine (`data/policies.json`,
//! `src/game/great_people.rs`) yet were absent from every lane's policy deck.
//! Great Engineers (Korolev, von Braun, Goddard, Eiffel, Tesla, Watt) and
//! Great Merchants (Kwolek, Adam Smith, Melitta Bentz, Sarah Breedlove) are
//! among the strongest victory accelerators in Gathering Storm.
//!
//! With this opt-in gene on, whenever the government holds at least one
//! Wildcard slot, the card is available or held, the target Great Person class
//! is still earnable (`Game::great_person_class_earnable`), and standing active
//! empire buildings clear a concrete payoff bar, the card is promoted into the
//! policy deck above generic filler cards while staying behind survival,
//! defense, builder-window, upgrade, and upkeep emergencies.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{AdvancedAi, GrandStrategy};
use crate::game::Game;

const INVENTION_MIN_WORKSHOPS: usize = 2;
const LAISSEZ_FAIRE_MIN_GPP: usize = 6;

impl AdvancedAi {
    /// Great Engineer and Great Merchant/Admiral Wildcard multiplier cards
    /// warranted by the empire's active infrastructure and open Great Person
    /// pools. Returns empty when the opt-in gene is off.
    pub(super) fn engineer_and_merchant_cards_for_deck(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Vec<&'static str> {
        if !self.engineer_and_merchant_cards_fuel_victory
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.gov_slots(pid).wildcard < 1
        {
            return Vec::new();
        }
        let offered_or_held = |card: crate::name::Name| {
            g.players[pid].policies.contains(&card) || g.policy_available(pid, card)
        };

        let mut workshops = 0usize;
        let mut banks = 0usize;
        let mut stock_exchanges = 0usize;
        let mut shipyards = 0usize;
        let mut seaports = 0usize;
        let has_active = |city: &crate::game::City, family: crate::name::Name| {
            city.buildings.iter().any(|building| {
                !city.pillaged_buildings.contains(building)
                    && g.building_is_family(*building, family)
            })
        };
        for city in g.cities.values().filter(|city| city.owner == pid) {
            if has_active(city, crate::name!("workshop")) {
                workshops += 1;
            }
            if has_active(city, crate::name!("bank")) {
                banks += 1;
            }
            if has_active(city, crate::name!("stock_exchange")) {
                stock_exchanges += 1;
            }
            if has_active(city, crate::name!("shipyard")) {
                shipyards += 1;
            }
            if has_active(city, crate::name!("seaport")) {
                seaports += 1;
            }
        }

        let mut cards = Vec::new();
        let invention_wanted = workshops >= INVENTION_MIN_WORKSHOPS
            || (workshops >= 1
                && g.world_era >= 4
                && matches!(
                    objective,
                    GrandStrategy::Science
                        | GrandStrategy::Diplomacy
                        | GrandStrategy::Conquest
                        | GrandStrategy::Expansion
                ));
        if invention_wanted
            && g.great_person_class_earnable(pid, "engineer")
            && offered_or_held(crate::name!("invention"))
        {
            cards.push("invention");
        }

        let merchant_gpp = if g.great_person_class_earnable(pid, "merchant") {
            banks * 2 + stock_exchanges * 4
        } else {
            0
        };
        let admiral_gpp = if g.great_person_class_earnable(pid, "admiral") {
            shipyards * 2 + seaports * 4
        } else {
            0
        };
        if merchant_gpp + admiral_gpp >= LAISSEZ_FAIRE_MIN_GPP
            && offered_or_held(crate::name!("laissez_faire"))
        {
            cards.push("laissez_faire");
        }

        cards
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::Game;

    fn industrial_board() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 2821, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let p0 = g.units[&s0].pos;
        let c0 = g.found_city_for(0, p0, None);
        let p1 = g
            .wdisk(p0, 6)
            .into_iter()
            .find(|p| g.wdist(p0, *p) >= 4 && !g.rules.is_water(&g.map.tiles[p]))
            .unwrap();
        let c1 = g.found_city_for(0, p1, None);
        g.players[0].government = Some("merchant_republic".to_string());
        g.players[0].civics.insert(crate::name!("humanism"));
        g.players[0].civics.insert(crate::name!("capitalism"));
        let iz0 = g
            .nbrs(p0)
            .into_iter()
            .find(|n| !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        let ch0 = g
            .nbrs(p0)
            .into_iter()
            .find(|n| *n != iz0 && !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        let iz1 = g
            .nbrs(p1)
            .into_iter()
            .find(|n| !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        let ch1 = g
            .nbrs(p1)
            .into_iter()
            .find(|n| *n != iz1 && !g.rules.is_water(&g.map.tiles[n]))
            .unwrap();
        {
            let city0 = g.cities.get_mut(&c0).unwrap();
            city0.districts.insert(crate::name!("industrial_zone"), iz0);
            city0.districts.insert(crate::name!("commercial_hub"), ch0);
            city0.buildings.extend([
                crate::name!("workshop"),
                crate::name!("bank"),
                crate::name!("stock_exchange"),
            ]);
            let city1 = g.cities.get_mut(&c1).unwrap();
            city1.districts.insert(crate::name!("industrial_zone"), iz1);
            city1.districts.insert(crate::name!("commercial_hub"), ch1);
            city1
                .buildings
                .extend([crate::name!("workshop"), crate::name!("bank")]);
        }
        g.board_written();
        (g, c0, c1)
    }

    #[test]
    fn engineer_and_merchant_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("engineer-and-merchant-cards-fuel-victory", |ai| {
            ai.engineer_and_merchant_cards_fuel_victory
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.engineer_and_merchant_cards_fuel_victory);
    }

    #[test]
    fn promotes_invention_and_laissez_faire_when_buildings_and_pools_qualify() {
        let (g, _, _) = industrial_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off
            .engineer_and_merchant_cards_for_deck(&g, 0, GrandStrategy::Science)
            .is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_engineer_and_merchant_cards_fuel_victory();
        assert_eq!(
            on.engineer_and_merchant_cards_for_deck(&g, 0, GrandStrategy::Science),
            vec!["invention", "laissez_faire"]
        );
    }

    #[test]
    fn skips_cards_when_buildings_or_wildcard_slots_missing() {
        let (mut g, c0, c1) = industrial_board();
        g.cities.get_mut(&c0).unwrap().buildings.clear();
        g.cities.get_mut(&c1).unwrap().buildings.clear();
        g.board_written();
        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_engineer_and_merchant_cards_fuel_victory();
        assert!(on
            .engineer_and_merchant_cards_for_deck(&g, 0, GrandStrategy::Diplomacy)
            .is_empty());
    }
}
