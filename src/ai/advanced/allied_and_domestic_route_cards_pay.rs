//! `allied-and-domestic-route-cards-pay`: promote `wisselbanken` and
//! `collectivization` across every victory lane when active Trade Routes make
//! them high-yield empire multipliers.
//!
//! `wisselbanken` (Diplomatic Service, **Diplomatic** slot: +2 Food and +2
//! Production to every Allied and Suzerained City-State Trade Route, plus
//! +0.25 Alliance points/turn) was previously omitted from the `Science`,
//! `Culture`, `Conquest`, and `Expansion` decks, while `collectivization`
//! (Class Struggle under Communism: +4 Food and +2 Production to every
//! domestic Trade Route) was omitted from `Science`, `Culture`, `Diplomacy`,
//! and `Conquest`.
//!
//! With this opt-in gene on:
//! - Promotes `wisselbanken` (using a Diplomatic slot rather than competing
//!   for Economic slots) whenever at least two active routes run to Allies or
//!   Suzerained City-States, or at least one active route feeds an Alliance
//!   below level 3.
//! - Promotes `collectivization` (when available under Communism) whenever at
//!   least two active domestic Trade Routes are running.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::AdvancedAi;
use crate::game::Game;

const WISSELBANKEN_MIN_ROUTES: usize = 2;
const COLLECTIVIZATION_MIN_DOMESTIC: usize = 2;

impl AdvancedAi {
    /// Trade-route production/food cards warranted by active Allied, Suzerain,
    /// and domestic routes. Returns empty when the opt-in gene is off.
    pub(super) fn allied_and_domestic_route_cards_for_deck(
        &self,
        g: &Game,
        pid: usize,
    ) -> Vec<&'static str> {
        if !self.allied_and_domestic_route_cards_pay
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return Vec::new();
        }
        let offered_or_held = |card: crate::name::Name| {
            g.players[pid].policies.contains(&card) || g.policy_available(pid, card)
        };

        let mut allied_or_suzerain = 0usize;
        let mut leveling_alliance = false;
        let mut domestic = 0usize;
        for route in &g.routes {
            if route.owner != pid || route.ends <= g.turn {
                continue;
            }
            let Some(dest_owner) = g.cities.get(&route.dest).map(|city| city.owner) else {
                continue;
            };
            if dest_owner == pid {
                domestic += 1;
                continue;
            }
            if let Some(alliance) = g.alliance_with(pid, dest_owner) {
                allied_or_suzerain += 1;
                if alliance.level < 3 {
                    leveling_alliance = true;
                }
            } else if g
                .players
                .get(dest_owner)
                .is_some_and(|minor| minor.is_minor && !minor.is_barbarian)
                && g.suzerain_of(dest_owner) == Some(pid)
            {
                allied_or_suzerain += 1;
            }
        }

        let mut cards = Vec::new();
        if (allied_or_suzerain >= WISSELBANKEN_MIN_ROUTES || leveling_alliance)
            && offered_or_held(crate::name!("wisselbanken"))
        {
            cards.push("wisselbanken");
        }
        if domestic >= COLLECTIVIZATION_MIN_DOMESTIC
            && offered_or_held(crate::name!("collectivization"))
        {
            cards.push("collectivization");
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::{Game, TradeRoute};

    fn route_board() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 2911, 200, 1, false);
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
        let minor = g
            .players
            .iter()
            .find(|p| p.is_minor && !p.is_barbarian)
            .unwrap()
            .id;
        let minor_cid = g
            .cities
            .values()
            .find(|c| c.owner == minor)
            .map(|c| c.id)
            .unwrap_or_else(|| {
                let mp = g
                    .nbrs(p1)
                    .into_iter()
                    .find(|n| !g.rules.is_water(&g.map.tiles[n]))
                    .unwrap_or(p1);
                g.found_city_for(minor, mp, None)
            });
        g.players[0].envoys.clear();
        g.players[0].envoys.push((minor, 6));
        g.players[0].civics.extend([
            crate::name!("diplomatic_service"),
            crate::name!("class_struggle"),
        ]);
        g.players[0].government = Some("communism".to_string());
        g.routes.push(TradeRoute {
            origin: c0,
            dest: minor_cid,
            owner: 0,
            ends: g.turn + 20,
        });
        g.routes.push(TradeRoute {
            origin: c1,
            dest: minor_cid,
            owner: 0,
            ends: g.turn + 20,
        });
        g.routes.push(TradeRoute {
            origin: c0,
            dest: c1,
            owner: 0,
            ends: g.turn + 20,
        });
        g.routes.push(TradeRoute {
            origin: c1,
            dest: c0,
            owner: 0,
            ends: g.turn + 20,
        });
        g.board_written();
        (g, c0, c1, minor_cid)
    }

    #[test]
    fn allied_and_domestic_route_cards_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("allied-and-domestic-route-cards-pay", |ai| {
            ai.allied_and_domestic_route_cards_pay
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.allied_and_domestic_route_cards_pay);
    }

    #[test]
    fn promotes_wisselbanken_and_collectivization_for_science_routes() {
        let (g, _, _, _) = route_board();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert!(off
            .allied_and_domestic_route_cards_for_deck(&g, 0)
            .is_empty());

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_allied_and_domestic_route_cards_pay();
        assert_eq!(
            on.allied_and_domestic_route_cards_for_deck(&g, 0),
            vec!["wisselbanken", "collectivization"]
        );
    }

    #[test]
    fn skips_cards_when_routes_below_threshold() {
        let (mut g, _, _, _) = route_board();
        g.routes.clear();
        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_allied_and_domestic_route_cards_pay();
        assert!(on
            .allied_and_domestic_route_cards_for_deck(&g, 0)
            .is_empty());
    }
}
