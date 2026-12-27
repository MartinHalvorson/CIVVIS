//! `gold-buys-the-trade-building`: every lane buys the Market of a standing
//! Commercial Hub or the Lighthouse of a standing Harbor with Gold once the
//! treasury clears its defense and upgrade floors, and claims standing
//! Markets/Lighthouses in safe cities when Gold is not yet on hand.
//!
//! **Why (Series 3 Games 1 & 2 live evidence).**
//! - In Series 3 Game 1 (t159), an 11-city Culture empire held 3 Commercial
//!   Hubs yet only 1 Market (`2/2` trade routes) while carrying 448 Gold; a
//!   9-city Science empire held 2 Harbors and 0 Lighthouses through t140
//!   (`3/3` trade routes).
//! - A Market or Lighthouse unlocks +1 permanent Trade Route capacity (worth
//!   +10 to +22 Gold/turn internationally, or +4 Food/+4 Production
//!   domestically, plus +25% Tourism multiplier on Culture and +2 Housing /
//!   +1 Food on Coast tiles for a Lighthouse). At Online/Quick speed
//!   (240-320 Gold), Gold-buying a Market or Lighthouse in a low-Production
//!   expansion city saves 15-35 turns of hand-building and pays back its Gold
//!   cost within ~15-20 turns while compounding for the rest of the game.
//!
//! **What the gene does.**
//! 1. In the peacetime purchase phase (`empire_turn.rs`, after city-saving
//!    defense, breakers, opening Builder, and `science-gold-buys-the-library`,
//!    ahead of generic production tiles and backlog Builders), while no city
//!    is threatened, checks every safe city (not attacked within 4 turns) that
//!    holds a standing unpillaged Commercial Hub or Harbor without a
//!    trade-route building.
//! 2. Buys the qualifying Market or Lighthouse (or unique replacement) whose
//!    city would take longest to hand-build (> 2.0 turns left; breaking near
//!    ties in favor of a Lighthouse in a housing-capped city), keeping the
//!    full defense/upgrade Gold floor (`science_library_gold_floor`: deficit
//!    cover, wartime emergency defender, `purchase_upkeep_floor` including
//!    upgrade reserves, threatened-city reserve, and watched-capital
//!    defender reserve). One purchase per turn.
//! 3. Also opens `trade_claim_building` across every lane so standing
//!    Commercial Hubs and Harbors do not sit idle without a Market or
//!    Lighthouse when Gold is committed elsewhere.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// A city attacked within this many turns keeps Gold for defense instead of
/// buying a Market or Lighthouse.
const TRADE_BUILDING_ATTACK_MEMORY: u32 = 4;

/// A Market or Lighthouse finishing within this many turns is left to finish
/// on its own rather than bought with Gold.
const TRADE_BUILDING_MIN_TURNS: f64 = 2.0;

/// Candidate sort key: (housing_capped_lighthouse_priority, -turns*100, price_cents, cid).
type TradeBuildingPick = ((u8, i64, i64, u32), Name, f64, f64);

impl AdvancedAi {
    /// The Market or Lighthouse `gold-buys-the-trade-building` would buy this
    /// turn, with its city, Gold price, and hand-build turns saved.
    pub(super) fn trade_building_purchase_pick(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Name, f64, f64)> {
        if !self.gold_buys_the_trade_building
            || self.base.minor
            || self.base.barb
            || plan.threatened_city.is_some()
        {
            return None;
        }
        let _memo = g.query_memo();
        let budget = g.players[pid].gold - self.science_library_gold_floor(g, pid, plan);
        if budget <= 0.0 {
            return None;
        }
        let mut best: Option<TradeBuildingPick> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.owner != pid
                || (city.last_attacked > 0
                    && g.turn.saturating_sub(city.last_attacked) <= TRADE_BUILDING_ATTACK_MEMORY)
            {
                continue;
            }
            let Some(item) = Self::trade_claim_building(g, pid, cid) else {
                continue;
            };
            let Item::Building { building } = item else {
                continue;
            };
            // Skip pillaged parent districts that cannot legally host a buy.
            let Some(parent_family) = g
                .rules
                .buildings
                .get(building)
                .and_then(|spec| spec.district)
            else {
                continue;
            };
            let parent_healthy = city.districts.iter().any(|(d, pos)| {
                g.district_family(*d) == parent_family
                    && g.map.get(*pos).is_none_or(|tile| !tile.pillaged)
            });
            if !parent_healthy {
                continue;
            }
            let Some(price) = g.building_gold_purchase_cost(pid, cid, building.as_str()) else {
                continue;
            };
            if !price.is_finite() || price <= 0.0 || price > budget + 1e-9 {
                continue;
            }
            let remaining =
                g.item_cost_for_city(pid, cid, &item) - g.item_invested_production(cid, &item);
            let turns = remaining.max(0.0) / g.city_yields(cid).production.max(0.5);
            if turns <= TRADE_BUILDING_MIN_TURNS {
                continue;
            }
            let housing_lighthouse = parent_family == crate::name!("harbor")
                && (city.pop as f64) + 1.0 >= g.city_housing(city);
            // Prefer saving the most Production turns; give a small priority
            // bump to a Lighthouse that also relieves a housing-capped city.
            let effective_turns = turns + if housing_lighthouse { 4.0 } else { 0.0 };
            let key = (
                u8::from(!housing_lighthouse),
                -((effective_turns * 100.0).round() as i64),
                (price * 100.0).round() as i64,
                cid,
            );
            if best.as_ref().is_none_or(|(old, ..)| key < *old) {
                best = Some((key, building, price, turns));
            }
        }
        best.map(|((_, _, _, cid), building, price, turns)| (cid, building, price, turns))
    }

    /// Execute one Market or Lighthouse Gold purchase when
    /// `gold-buys-the-trade-building` is enabled. Exact no-op with the gene
    /// off.
    pub(in crate::ai::advanced) fn trade_building_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        let Some((cid, building, price, turns)) = self.trade_building_purchase_pick(g, pid, plan)
        else {
            return false;
        };
        let bank = g.players[pid].gold;
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city: cid,
                building,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys its {} with Gold", g.cities[&cid].name,
            Self::plain_item(&Item::Building { building });
            "gold-buys-the-trade-building: {price:.0} of {bank:.0} Gold, {:.0} kept; \
             opens +1 trade route immediately (saves {turns:.1} turns of production)",
            g.players[pid].gold);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board_with_commercial_hub(gold: f64) -> (Game, u32, StrategicPlan) {
        let mut g = Game::new_full(2, 32, 20, 61_301, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let cid = g.found_city_for(0, crate::hex::offset_to_axial(6, 6), None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.players[0].techs.insert(crate::name!("currency"));
        g.players[0].civics.insert(crate::name!("foreign_trade"));
        g.players[0].gold = gold;
        g.players[0].gold_per_turn = 20.0;
        crate::game::install_test_district(&mut g, cid, "commercial_hub");
        g.board_written();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        (g, cid, plan)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().gold_buys_the_trade_building);
        assert!(!AdvancedAi::legacy().gold_buys_the_trade_building);
        let mut ai = AdvancedAi::new();
        ai.enable_gold_buys_the_trade_building();
        assert!(ai.gold_buys_the_trade_building);
        ai.disable_gold_buys_the_trade_building();
        assert!(!ai.gold_buys_the_trade_building);
    }

    #[test]
    fn buys_market_in_standing_hub_on_any_lane_when_solvent() {
        let (mut g, cid, plan) = board_with_commercial_hub(800.0);
        let off = AdvancedAi::targeting(VictoryTarget::Culture);
        assert!(
            !off.trade_building_purchase(&mut g, 0, &plan),
            "off: does not buy Market"
        );
        assert!(!g.cities[&cid].buildings.contains(&crate::name!("market")));

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_gold_buys_the_trade_building();
        let cap_before = g.trade_capacity(0);
        assert!(
            on.trade_building_purchase(&mut g, 0, &plan),
            "on: Culture seat buys Market with Gold"
        );
        assert!(g.cities[&cid].buildings.contains(&crate::name!("market")));
        assert_eq!(g.trade_capacity(0), cap_before + 1);
    }

    #[test]
    fn skips_purchase_when_threatened_or_recently_attacked_or_almost_done() {
        let (mut g, cid, mut plan) = board_with_commercial_hub(800.0);
        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_gold_buys_the_trade_building();

        plan.threatened_city = Some(cid);
        assert_eq!(ai.trade_building_purchase_pick(&g, 0, &plan), None);
        plan.threatened_city = None;

        g.turn = 30;
        g.cities.get_mut(&cid).unwrap().last_attacked = 28;
        assert_eq!(ai.trade_building_purchase_pick(&g, 0, &plan), None);
        g.cities.get_mut(&cid).unwrap().last_attacked = 0;

        // If the city is 1 turn away from finishing the Market, save the Gold.
        let item = Item::Building {
            building: crate::name!("market"),
        };
        let cost = g.item_cost_for_city(0, cid, &item);
        g.cities
            .get_mut(&cid)
            .unwrap()
            .production_progress
            .insert(Game::item_progress_key(&item), (cost - 0.5).max(0.0));
        assert_eq!(ai.trade_building_purchase_pick(&g, 0, &plan), None);
    }
}
