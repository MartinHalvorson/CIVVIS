//! EXPERIMENT: the Trade Routes go to an ally once Wisselbanken pays for it.
//!
//! The league's players run their routes at home until Diplomatic Service, then take
//! Wisselbanken and send every Trader to their ally. Our deck prices the card by the routes
//! already on the road, and those stay at home because the card is not in: 72 of 100 Science
//! seats hold Merchant Confederation at turn 80 and 10 hold Wisselbanken. The price of a
//! destination also left out every card and the government. Dealt by the coin `exp_allied`.

use super::*;

impl AdvancedAi {
    /// Whether the seat with the coin has no ally yet, and so asks each turn it may.
    pub(super) fn exp_seeks_an_ally(g: &Game, pid: usize) -> bool {
        let player = &g.players[pid];
        player.counters.contains_key("exp_allied")
            && !(player.alliances.values()).any(|alliance| alliance.ends > g.turn)
    }

    /// Whether Wisselbanken would bring more than Merchant Confederation does, if each Trader
    /// on the road chose anew with the card in.
    pub(super) fn exp_wisselbanken_pays(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
    ) -> bool {
        let card = crate::name!("wisselbanken");
        let player = &g.players[pid];
        if !player.counters.contains_key("exp_allied") {
            return false;
        }
        let held = player.policies.contains(&card);
        if !held && !g.policy_available(pid, card) {
            return false;
        }
        let Some(spec) = g.rules.policies.get(&card) else {
            return false;
        };
        let effect = |name: &str| spec.effects.get(name).copied().unwrap_or(0.0);
        let each = self.yield_value(
            Yields {
                food: effect("allied_suzerain_trade_food"),
                production: effect("allied_suzerain_trade_production"),
                ..Yields::default()
            },
            strategy,
        );
        let _memo = g.query_memo();
        let mut more = 0.0;
        for route in g.routes.iter().filter(|route| route.owner == pid) {
            // The best a partner's city and any other city pay this origin without the card.
            let (mut partner, mut other) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            let anew = native_route_offers::destinations(g, pid, route.origin).map(|city| city.id);
            for dest in anew.chain([route.dest]) {
                let paid = g.exp_offered_route_yields(pid, route.origin, dest);
                let worth = self.yield_value(paid, strategy);
                if g.exp_partner_route(pid, dest) {
                    partner = partner.max(worth - if held { each } else { 0.0 });
                } else {
                    other = other.max(worth);
                }
            }
            if partner.is_finite() {
                more += (partner + each - partner.max(other)).max(0.0);
            }
        }
        let rival = g
            .rules
            .policies
            .get(&crate::name!("merchant_confederation"));
        let per_envoy = rival
            .and_then(|spec| spec.effects.get("gold_per_envoy").copied())
            .unwrap_or(0.0);
        let envoys: i64 = player.envoys.iter().map(|(_, count)| *count).sum();
        let gold = Yields {
            gold: per_envoy * envoys as f64,
            ..Yields::default()
        };
        more > self.yield_value(gold, strategy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two cities of player 0 and one of player 1 on open grass, all in reach of each other.
    fn three_cities() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_252_001, 150, 0, false);
        for unit in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(unit);
        }
        g.map.clear_rivers();
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let home = g.found_city_for(0, (5, 4), None);
        let second = g.found_city_for(0, (5, 9), None);
        let abroad = g.found_city_for(1, (10, 4), None);
        for (one, other) in [(0, 1), (1, 0)] {
            g.players[one].met.insert(other);
        }
        g.at_war.clear();
        g.current = 0;
        (g, home, second, abroad)
    }

    fn ally(g: &mut Game) {
        let alliance = crate::game::AllianceState {
            kind: "research".to_string(),
            points: 0.0,
            level: 1,
            ends: g.turn + 60,
        };
        g.players[0].alliances.insert(1, alliance.clone());
        g.players[1].alliances.insert(0, alliance);
    }

    #[test]
    fn the_quote_is_what_the_route_pays_once_it_runs() {
        let (mut g, home, _, abroad) = three_cities();
        ally(&mut g);
        g.players[0].policies = [crate::name!("wisselbanken")].into_iter().collect();
        let quote = g.exp_offered_route_yields(0, home, abroad);
        let short = g.trade_route_yields_from(0, home, abroad);
        assert_eq!(quote.food - short.food, 2.0);
        assert_eq!(quote.production - short.production, 2.0);
        assert_eq!(quote.science - short.science, 2.0);
        let before = g.city_yields(home);
        g.routes.push(crate::game::TradeRoute {
            origin: home,
            dest: abroad,
            owner: 0,
            ends: g.turn + 30,
        });
        let after = g.city_yields(home);
        assert_eq!(after.food - before.food, quote.food);
        assert_eq!(after.production - before.production, quote.production);
    }

    #[test]
    fn the_card_is_wanted_once_the_traders_could_go_to_an_ally() {
        let (mut g, home, second, _) = three_cities();
        let ai = AdvancedAi::targeting(VictoryTarget::Science);
        let wants = |g: &Game| ai.exp_wisselbanken_pays(g, 0, GrandStrategy::Science);
        g.players[0]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.routes.push(crate::game::TradeRoute {
            origin: home,
            dest: second,
            owner: 0,
            ends: g.turn + 30,
        });
        ally(&mut g);
        assert!(!wants(&g), "only by the coin");
        (g.players[0].counters).insert("exp_allied".to_string(), 1);
        assert!(!AdvancedAi::exp_seeks_an_ally(&g, 0));
        assert!(wants(&g));
        g.players[0].alliances.clear();
        g.players[1].alliances.clear();
        assert!(!wants(&g), "nobody to send them to");
        assert!(AdvancedAi::exp_seeks_an_ally(&g, 0));
    }
}
