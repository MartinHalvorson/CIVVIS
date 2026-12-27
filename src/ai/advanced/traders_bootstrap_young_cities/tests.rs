use super::*;

fn two_city_trade_board(seed: u64) -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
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
    g.turn = 30;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let cap = g.found_city_for(0, crate::hex::offset_to_axial(5, 8), None);
    let young = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
    // Give the capital districts so domestic routes into it yield strong Food & Production.
    crate::game::install_test_district(&mut g, cap, "government_plaza");
    crate::game::install_test_district(&mut g, cap, "campus");
    crate::game::install_test_district(&mut g, cap, "industrial_zone");
    g.cities.get_mut(&cap).unwrap().pop = 8;
    g.cities.get_mut(&young).unwrap().pop = 2;
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cap,
        crate::rules::Yields {
            production: 14.0,
            ..Default::default()
        },
    );
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        young,
        crate::rules::Yields {
            production: 1.0,
            ..Default::default()
        },
    );
    g.board_written();
    (g, cap, young)
}

#[test]
fn traders_bootstrap_young_cities_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.traders_bootstrap_young_cities);
    ai.enable_traders_bootstrap_young_cities();
    assert!(ai.traders_bootstrap_young_cities);
    ai.disable_traders_bootstrap_young_cities();
    assert!(!ai.traders_bootstrap_young_cities);
}

#[test]
fn idle_trader_in_capital_transfers_to_young_city_for_domestic_snowball() {
    let (mut g, cap, young) = two_city_trade_board(75_001);
    let trader = g.spawn_unit("trader", 0, g.cities[&cap].pos);

    let off = AdvancedAi::new();
    assert_eq!(
        off.trader_transfers_to_young_city(&g, 0, trader, cap, GrandStrategy::Expansion),
        None
    );

    let mut on = AdvancedAi::new();
    on.enable_traders_bootstrap_young_cities();
    let dest_cap = &g.cities[&cap];
    let yields = g.trade_route_yields_from(0, young, cap);
    let premium = on.young_city_internal_route_premium(&g, 0, Some(young), dest_cap, yields);
    assert!(
        premium >= 20.0,
        "Young low-Production city should earn a strong internal bootstrap premium (got {premium})"
    );
    assert_eq!(
        on.trader_transfers_to_young_city(&g, 0, trader, cap, GrandStrategy::Expansion),
        Some(young),
        "Idle Trader in Capital should transfer to young low-Production city"
    );
}

#[test]
fn frozen_rival_preserves_zero_bootstrap_behavior() {
    let (mut g, cap, _young) = two_city_trade_board(75_002);
    let trader = g.spawn_unit("trader", 0, g.cities[&cap].pos);
    let mut frozen = AdvancedAi::new();
    frozen.enable_traders_bootstrap_young_cities();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.trader_transfers_to_young_city(&g, 0, trader, cap, GrandStrategy::Expansion),
        None
    );
}
