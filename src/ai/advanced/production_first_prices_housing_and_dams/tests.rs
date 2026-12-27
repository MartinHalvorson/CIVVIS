use super::*;

fn prod_first_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 903_001, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.riverside = false;
        tile.river_edges = [false; 6];
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
        tile.resource = None;
    }
    let cid = g.found_city_for(0, (8, 8), Some("Forge".into()));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    (g, cid)
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "production-first-prices-housing-and-dams",
        |ai| ai.production_first_prices_housing_and_dams,
    );
}

#[test]
fn adaptive_citizens_release_small_growing_cities_and_lean_capped_cities() {
    let (mut g, cid) = prod_first_board();
    g.turn = 20;
    // Small pop-2 city with plenty of housing headroom (add Granary + river).
    g.cities.get_mut(&cid).unwrap().pop = 2;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    // Second city: pop 6, housing-capped.
    let capped = g.found_city_for(0, (14, 8), Some("Capped".into()));
    let cap_h = g.city_housing(&g.cities[&capped]).ceil() as i32;
    g.cities.get_mut(&capped).unwrap().pop = cap_h.max(4);
    assert!(g.city_housing_headroom(&g.cities[&cid]) >= 2.0);
    assert!(g.city_housing_headroom(&g.cities[&capped]) <= 1.0);

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    off.enable_production_first();
    let mut g_off = g.clone();
    off.production_first_citizens(&mut g_off, 0);
    assert!(
        g_off.players[0].city_directives.contains_key(&cid),
        "off: flat lean applies even to small growing cities"
    );

    let mut on = off.clone();
    on.enable_production_first_prices_housing_and_dams();
    let mut g_on = g.clone();
    on.production_first_citizens(&mut g_on, 0);
    assert!(
        !g_on.players[0].city_directives.contains_key(&cid),
        "on: small city with abundant housing releases production lean to grow"
    );
    assert_eq!(
        g_on.players[0]
            .city_directives
            .get(&capped)
            .map(|d| d.emphasis.production),
        Some(CAPPED_CITIZENS_LEAN),
        "on: housing-capped city boosts production lean to convert wasted Food"
    );

    // Past opening (turn 200): capped city still keeps production lean when on.
    let mut g_late = g;
    g_late.turn = 200;
    on.production_first_citizens(&mut g_late, 0);
    assert_eq!(
        g_late.players[0]
            .city_directives
            .get(&capped)
            .map(|d| d.emphasis.production),
        Some(CAPPED_CITIZENS_LEAN),
        "on: housing-capped city keeps production lean even after opening closes"
    );
}

#[test]
fn iz_adjacency_helper_prices_craftsmen_and_coal_plant() {
    let (mut g, cid) = prod_first_board();
    let iz_pos = (9, 8);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
    g.map.tiles.get_mut(&iz_pos).unwrap().owner_city = Some(cid);
    let adj_pos = (10, 8);
    assert_eq!(adjacent_iz_production_gain(&g, 0, adj_pos, 2.0), 2.0);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("coal_power_plant"));
    assert_eq!(adjacent_iz_production_gain(&g, 0, adj_pos, 2.0), 4.0);
}
