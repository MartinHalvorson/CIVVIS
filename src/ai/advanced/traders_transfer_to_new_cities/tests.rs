use super::*;

fn setup_young_city_transfer_game() -> (Game, u32, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 910_404, 250, 0, false);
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
    g.turn = 35;
    g.players[0].gold = 120.0;
    g.players[0].gold_per_turn = 12.0;
    g.players[0].civics.insert(crate::name!("foreign_trade"));
    let cap_pos = (5, 6);
    let cap = g.found_city_for(0, cap_pos, Some("Capital".to_string()));
    g.cities.get_mut(&cap).unwrap().pop = 7;
    g.cities.get_mut(&cap).unwrap().loyalty = 100.0;
    g.map.tiles.get_mut(&(6, 6)).unwrap().district = Some(crate::name!("industrial_zone"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), (6, 6));
    g.map.tiles.get_mut(&(5, 7)).unwrap().district = Some(crate::name!("government_plaza"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("government_plaza"), (5, 7));
    let young_pos = (10, 6);
    let young = g.found_city_for(0, young_pos, Some("Outpost".to_string()));
    g.cities.get_mut(&young).unwrap().pop = 1;
    g.cities.get_mut(&young).unwrap().loyalty = 100.0;
    g.cities
        .get_mut(&young)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    let uid = g.spawn_unit("trader", 0, cap_pos);
    (g, cap, young, uid)
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cap, _, uid) = setup_young_city_transfer_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    assert_eq!(
        off.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_traders_transfer_to_new_cities();
    assert_eq!(
        frozen.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );
}

#[test]
fn transfers_idle_trader_to_young_frontier_and_respects_turn_cap() {
    let (mut g, cap, young, uid) = setup_young_city_transfer_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_traders_transfer_to_new_cities();
    assert!(ai.young_city_needs_bootstrap_trader(&g, 0, young, Some(uid)));
    assert_eq!(
        ai.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        Some(young)
    );

    // Late-game turn cap turns off young-city transfers.
    g.turn = 160;
    assert_eq!(
        ai.trader_transfers_to_new_city(&g, 0, uid, cap, GrandStrategy::Expansion),
        None
    );
}
