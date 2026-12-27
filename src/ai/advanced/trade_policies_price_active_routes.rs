//! `trade-policies-price-active-routes`:
//!
//! Evaluates three high-yield Trade Route policy cards directly against the
//! empire's active trade network (`g.trade_routes`) across all victory lanes:
//!
//! 1. **`wisselbanken`** (`allied_suzerain_trade_food: +2`,
//!    `allied_suzerain_trade_production: +2`, Diplomatic slot, `diplomatic_service`):
//!    Currently absent from `Science`, `Culture`, `Conquest`, and `Expansion`
//!    portfolios. Because it occupies a Diplomatic slot (never competing with
//!    core Economic Science/Culture multipliers), slotting it whenever the
//!    empire runs `>= 2` active routes to Allies or Suzerained City-States adds
//!    `+4..+20` Food and `+4..+20` Production per turn.
//! 2. **`trade_confederation`** (`international_trade_science: +1`,
//!    `international_trade_culture: +1`, Economic slot, `mercenaries`):
//!    Completely absent from `policies/deck.rs`. Whenever `>= 3` active
//!    international trade routes are running before `market_economy` unlocks,
//!    adds `+3..+10` Science and `+3..+10` Culture per turn.
//! 3. **`triangular_trade`** (`trade_gold: +4`, `trade_faith: +1`, Economic
//!    slot, `mercantilism`): When `>= 4` total active routes run before
//!    `ecommerce`/`market_economy` and either Gold income is modest or the
//!    empire values Faith (`Culture`/`Religion`), adds `+16+` Gold and `+4+`
//!    Faith per turn.
//!
//! Opt-in; off by default.

use super::*;

const MIN_WISSELBANKEN_ROUTES: usize = 2;
const MIN_TRADE_CONFEDERATION_ROUTES: usize = 3;
const MIN_TRIANGULAR_TRADE_ROUTES: usize = 4;

impl AdvancedAi {
    /// Count `(allied_or_suzerain, international, total)` active outgoing trade
    /// routes owned by `pid`.
    fn active_trade_route_profile(g: &Game, pid: usize) -> (usize, usize, usize) {
        let mut allied_or_suzerain = 0usize;
        let mut international = 0usize;
        let mut total = 0usize;
        for route in &g.trade_routes {
            if route.owner != pid {
                continue;
            }
            let Some(dest_city) = g.cities.get(&route.dest) else {
                continue;
            };
            total += 1;
            let dest_owner = dest_city.owner;
            if dest_owner != pid {
                international += 1;
                let allied = g.alliance_with(pid, dest_owner).is_some();
                let suzerained_cs = g
                    .players
                    .get(dest_owner)
                    .is_some_and(|p| p.is_city_state() && g.suzerain_of(dest_owner) == Some(pid));
                if allied || suzerained_cs {
                    allied_or_suzerain += 1;
                }
            }
        }
        (allied_or_suzerain, international, total)
    }

    /// Hook in `src/ai/advanced/policies/deck.rs`: promote `wisselbanken`
    /// (Diplomatic slot) and at most one early/mid Economic trade card
    /// (`trade_confederation` > `triangular_trade`) based on live active routes.
    pub(super) fn apply_active_trade_route_cards(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        timely: &mut Vec<&'static str>,
    ) {
        if !self.trade_policies_price_active_routes || !self.plays_planning_rules() {
            return;
        }
        let (allied_or_suzerain, international, total) = Self::active_trade_route_profile(g, pid);
        if total < MIN_WISSELBANKEN_ROUTES {
            return;
        }
        let available = g.available_policies(pid);
        let offered = |card: &str| available.contains(&Name::new(card));

        // Diplomatic slot: Wisselbanken (+2 Food, +2 Prod per Allied/CS route).
        if allied_or_suzerain >= MIN_WISSELBANKEN_ROUTES
            && offered("wisselbanken")
            && !timely.contains(&"wisselbanken")
        {
            timely.push("wisselbanken");
        }

        // Economic slot (at most one, only before Market Economy / Ecommerce):
        if offered("market_economy") || offered("ecommerce") {
            return;
        }
        if international >= MIN_TRADE_CONFEDERATION_ROUTES && offered("trade_confederation") {
            if !timely.contains(&"trade_confederation") {
                timely.push("trade_confederation");
            }
            return;
        }
        let wants_gold_or_faith = g.players[pid].gold_per_turn < 45.0
            || matches!(objective, GrandStrategy::Culture | GrandStrategy::Religion);
        if total >= MIN_TRIANGULAR_TRADE_ROUTES
            && wants_gold_or_faith
            && offered("triangular_trade")
            && !timely.contains(&"triangular_trade")
        {
            timely.push("triangular_trade");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trade_policy_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(3, 24, 16, 42_994, 240, 0, false);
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
        let c0 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c1 = g.found_city_for(1, crate::hex::offset_to_axial(12, 8), None);
        let _c2 = g.found_city_for(2, crate::hex::offset_to_axial(18, 8), None);
        g.board_written();
        (g, c0, c1)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, c0, c1) = trade_policy_fixture();
        g.players[0].civics.insert(crate::name!("mercenaries"));
        for _ in 0..3 {
            g.trade_routes.push(crate::game::TradeRoute {
                origin: c0,
                dest: c1,
                owner: 0,
                ends: 100,
            });
        }
        let ai = AdvancedAi::new();
        assert!(!ai.trade_policies_price_active_routes);
        assert!(!AdvancedAi::legacy().trade_policies_price_active_routes);
        let mut timely = Vec::new();
        ai.apply_active_trade_route_cards(&g, 0, GrandStrategy::Science, &mut timely);
        assert!(timely.is_empty());
    }

    #[test]
    fn science_empire_with_allied_routes_slots_wisselbanken_and_trade_confederation() {
        let (mut g, c0, c1) = trade_policy_fixture();
        g.turn = 100;
        g.players[0]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.players[0].civics.insert(crate::name!("mercenaries"));
        g.players[0].alliances.insert(
            1,
            crate::game::AllianceState {
                kind: "research".to_string(),
                level: 1,
                points: 0.0,
                ends: 130,
            },
        );
        for _ in 0..3 {
            g.trade_routes.push(crate::game::TradeRoute {
                origin: c0,
                dest: c1,
                owner: 0,
                ends: 130,
            });
        }

        let mut ai = AdvancedAi::new();
        ai.enable_trade_policies_price_active_routes();
        let mut timely = Vec::new();
        ai.apply_active_trade_route_cards(&g, 0, GrandStrategy::Science, &mut timely);
        assert!(
            timely.contains(&"wisselbanken"),
            "Science empire with 3 Allied routes should slot wisselbanken, got {timely:?}"
        );
        assert!(
            timely.contains(&"trade_confederation"),
            "3 international routes before market_economy should slot trade_confederation, got {timely:?}"
        );
    }

    #[test]
    fn domestic_only_routes_do_not_slot_wisselbanken_or_trade_confederation() {
        let (mut g, c0, _c1) = trade_policy_fixture();
        let c0b = g.found_city_for(0, crate::hex::offset_to_axial(6, 12), None);
        g.turn = 100;
        g.players[0]
            .civics
            .insert(crate::name!("diplomatic_service"));
        g.players[0].civics.insert(crate::name!("mercenaries"));
        for _ in 0..3 {
            g.trade_routes.push(crate::game::TradeRoute {
                origin: c0,
                dest: c0b,
                owner: 0,
                ends: 130,
            });
        }

        let mut ai = AdvancedAi::new();
        ai.enable_trade_policies_price_active_routes();
        let mut timely = Vec::new();
        ai.apply_active_trade_route_cards(&g, 0, GrandStrategy::Science, &mut timely);
        assert!(
            timely.is_empty(),
            "Domestic-only routes must not trigger wisselbanken or trade_confederation, got {timely:?}"
        );
    }
}
