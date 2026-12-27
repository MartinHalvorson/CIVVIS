use super::*;

fn setup_shipyard_and_trader_game() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 911_303, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.turn = 60;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    g.players[0]
        .techs
        .insert(crate::name!("celestial_navigation"));
    g.players[0].techs.insert(crate::name!("mass_production"));
    let center = (6, 6);
    let harbor_pos = (7, 6);
    for pos in [harbor_pos, (8, 6), (7, 7), (8, 5)] {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("coast");
        }
    }
    let cid = g.found_city_for(0, center, Some("Port".to_string()));
    g.cities.get_mut(&cid).unwrap().pop = 5;
    g.cities.get_mut(&cid).unwrap().loyalty = 100.0;
    g.map.tiles.get_mut(&harbor_pos).unwrap().district = Some(crate::name!("harbor"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("harbor"), harbor_pos);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("lighthouse"));
    (g, cid)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (mut g, cid) = setup_shipyard_and_trader_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    off.enable_production_first();
    assert!(!off.production_first_prices_shipyards_traders_and_regions);

    // Without the gene, production-first never prices a Trader unit.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    off.claim_production_first_queues(&mut g, 0, &plan);
    assert!(
        !matches!(
            g.cities[&cid].queue.first(),
            Some(Item::Unit { unit }) if *unit == "trader"
        ),
        "stock production-first should not queue a Trader"
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_production_first();
    frozen.enable_production_first_prices_shipyards_traders_and_regions();
    assert!(!frozen.plays_planning_rules());
}

#[test]
fn prices_open_slot_trader_and_shipyard_harbor_adjacency() {
    let (mut g, cid) = setup_shipyard_and_trader_game();
    // Shipyard gets real Production from Harbor adjacency (+2 beside City Center).
    let shipyard_spec = &g.rules.buildings[&crate::name!("shipyard")];
    let extra = coastal_building_extra_yields(&g, cid, shipyard_spec);
    assert!(
        extra.production >= 2.0,
        "expected Shipyard Production from Harbor adjacency, got {extra:?}"
    );
    assert!(has_open_trade_route_slot(&g, 0, cid));

    // With the gene enabled, production-first picks the fast-payback open-slot Trader.
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_production_first();
    ai.enable_production_first_prices_shipyards_traders_and_regions();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    ai.claim_production_first_queues(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::Unit {
            unit: crate::name!("trader"),
        })
    );
}
