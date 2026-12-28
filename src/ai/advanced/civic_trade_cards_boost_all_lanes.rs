//! `civic-trade-cards-boost-all-lanes`: promotes `trade_confederation` (+1
//! Culture, +1 Science per international Trade Route), its upgrade
//! `market_economy` (+2 Culture, +2 Science, +1 Gold per destination luxury
//! and strategic resource), and Fascism's `third_alternative` (+2 Culture, +4
//! Gold per Research Lab, Military Academy, and Power Plant in a Military
//! slot) across every victory lane when empire holdings make them high-yield.
//!
//! **Why.** In Series 3 Games 5 and 6, non-Culture CIVVIS seats beat rivals
//! in Science and Production yet lagged 8-10 Civics behind by turns 150-200,
//! delaying Tier-2/3 governments, Civil Engineering, Nationalism, Cold War,
//! and Global Warming Mitigation. Stock `policies/deck.rs::plan_cards` never
//! includes `trade_confederation` or `third_alternative` for any strategy and
//! omits `market_economy` from Diplomacy, Culture, Religion, and Conquest.
//!
//! **What the gene does.** Off by default (`Kind::OptIn`). On planning seats:
//! - Promotes `market_economy` (if available) or `trade_confederation` when
//!   at least 3 active international Trade Routes are running.
//! - Promotes `third_alternative` in a Military slot when under `fascism` and
//!   at least 2 active late buildings (`research_lab`, `military_academy`,
//!   `coal_power_plant`, `oil_power_plant`, `nuclear_power_plant`) stand
//!   outside `GrandStrategy::Recovery`.

use super::*;

const TRADE_CULTURE_MIN_INTL_ROUTES: usize = 3;
const THIRD_ALTERNATIVE_MIN_BUILDINGS: usize = 2;

const THIRD_ALTERNATIVE_BUILDINGS: [&str; 5] = [
    "research_lab",
    "military_academy",
    "coal_power_plant",
    "oil_power_plant",
    "nuclear_power_plant",
];

impl AdvancedAi {
    fn active_international_trade_routes(g: &Game, pid: usize) -> usize {
        g.routes
            .iter()
            .filter(|route| {
                route.ends > g.turn
                    && route.owner == pid
                    && g.cities
                        .get(&route.dest)
                        .is_some_and(|dest| dest.owner != pid)
            })
            .count()
    }

    fn third_alternative_building_count(g: &Game, pid: usize) -> usize {
        g.player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                g.cities[&cid]
                    .buildings
                    .iter()
                    .filter(|b| {
                        THIRD_ALTERNATIVE_BUILDINGS
                            .iter()
                            .any(|target| g.building_is_family(**b, Name::new(target)))
                    })
                    .count()
            })
            .sum()
    }

    /// See the module: returns high-yield civic/science trade and Fascism
    /// military-slot Culture cards to promote in `policies/deck.rs`. Empty
    /// while the gene is off.
    pub(super) fn civic_trade_cards_for_deck(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
    ) -> Vec<&'static str> {
        if !self.civic_trade_cards_boost_all_lanes
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return Vec::new();
        }
        let player = &g.players[pid];
        let usable = |card: &str| {
            let name = Name::new(card);
            player.policies.contains(&name) || g.policy_available(pid, name)
        };
        let mut cards = Vec::new();
        if Self::active_international_trade_routes(g, pid) >= TRADE_CULTURE_MIN_INTL_ROUTES {
            if usable("market_economy") {
                cards.push("market_economy");
            } else if usable("trade_confederation") {
                cards.push("trade_confederation");
            }
        }
        if objective != GrandStrategy::Recovery
            && player.government.as_deref() == Some("fascism")
            && usable("third_alternative")
            && Self::third_alternative_building_count(g, pid) >= THIRD_ALTERNATIVE_MIN_BUILDINGS
        {
            cards.push("third_alternative");
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;
    use crate::game::TradeRoute;

    fn trade_board() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 95_001, 300, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let c0 = g.found_city_for(0, g.units[&s0].pos, None);
        let s1 = g
            .player_unit_ids(1)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let c1 = g.found_city_for(1, g.units[&s1].pos, None);
        g.players[0].civics.insert(crate::name!("mercenaries"));
        for _ in 0..3 {
            g.routes.push(TradeRoute {
                origin: c0,
                dest: c1,
                owner: 0,
                ends: g.turn + 20,
            });
        }
        g.board_written();
        (g, c0, c1)
    }

    #[test]
    fn civic_trade_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("civic-trade-cards-boost-all-lanes", |ai| {
            ai.civic_trade_cards_boost_all_lanes
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.civic_trade_cards_boost_all_lanes);
    }

    #[test]
    fn promotes_trade_confederation_then_market_economy_and_third_alternative() {
        let (mut g, c0, _) = trade_board();

        let off = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        assert!(off
            .civic_trade_cards_for_deck(&g, 0, GrandStrategy::Diplomacy)
            .is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        on.enable_civic_trade_cards_boost_all_lanes();
        assert_eq!(
            on.civic_trade_cards_for_deck(&g, 0, GrandStrategy::Diplomacy),
            vec!["trade_confederation"]
        );

        // Once Capitalism unlocks Market Economy, upgrade cleanly.
        g.players[0].civics.insert(crate::name!("capitalism"));
        assert_eq!(
            on.civic_trade_cards_for_deck(&g, 0, GrandStrategy::Diplomacy),
            vec!["market_economy"]
        );

        // Under Fascism with >= 2 qualifying late buildings, also promote Third Alternative.
        g.players[0].government = Some("fascism".to_string());
        g.players[0].civics.insert(crate::name!("totalitarianism"));
        g.cities.get_mut(&c0).unwrap().buildings.extend([
            crate::name!("research_lab"),
            crate::name!("coal_power_plant"),
        ]);
        assert_eq!(
            on.civic_trade_cards_for_deck(&g, 0, GrandStrategy::Science),
            vec!["market_economy", "third_alternative"]
        );
    }

    #[test]
    fn skips_trade_cards_below_three_international_routes() {
        let (mut g, _, _) = trade_board();
        g.routes.truncate(2);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_civic_trade_cards_boost_all_lanes();
        assert!(on
            .civic_trade_cards_for_deck(&g, 0, GrandStrategy::Science)
            .is_empty());
    }
}
