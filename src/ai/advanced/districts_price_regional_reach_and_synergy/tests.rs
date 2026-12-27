use super::*;

fn regional_empire_board(seed: u64) -> (Game, u32, Pos, Pos) {
    let mut g = Game::new_full(2, 28, 18, seed, 200, 0, false);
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
        tile.river_edges = [false; 6];
    }
    // Central hub city at (10, 8), two neighbor cities to the east at (16, 8) and (15, 11).
    let hub = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
    let _east1 = g.found_city_for(0, crate::hex::offset_to_axial(16, 8), None);
    let _east2 = g.found_city_for(0, crate::hex::offset_to_axial(15, 11), None);
    let inner_site = crate::hex::offset_to_axial(11, 8);
    let outer_site = crate::hex::offset_to_axial(9, 8);
    for pos in [inner_site, outer_site] {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.owner_city = Some(hub);
        }
        let city = g.cities.get_mut(&hub).unwrap();
        if !city.owned_tiles.contains(&pos) {
            city.owned_tiles.push(pos);
        }
    }
    g.board_written();
    (g, hub, inner_site, outer_site)
}

#[test]
fn districts_price_regional_reach_and_synergy_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.districts_price_regional_reach_and_synergy);
    ai.enable_districts_price_regional_reach_and_synergy();
    assert!(ai.districts_price_regional_reach_and_synergy);
    ai.disable_districts_price_regional_reach_and_synergy();
    assert!(!ai.districts_price_regional_reach_and_synergy);
}

#[test]
fn industrial_zone_and_entertainment_prefer_inner_plot_covering_more_cities() {
    let (g, hub, inner_site, outer_site) = regional_empire_board(77_001);

    let off = AdvancedAi::new();
    assert_eq!(
        off.district_regional_reach_and_synergy_bonus(
            &g,
            0,
            hub,
            crate::name!("industrial_zone"),
            "industrial_zone",
            inner_site,
        ),
        0.0
    );

    let mut on = AdvancedAi::new();
    on.enable_districts_price_regional_reach_and_synergy();
    let iz_inner = on.district_regional_reach_and_synergy_bonus(
        &g,
        0,
        hub,
        crate::name!("industrial_zone"),
        "industrial_zone",
        inner_site,
    );
    let iz_outer = on.district_regional_reach_and_synergy_bonus(
        &g,
        0,
        hub,
        crate::name!("industrial_zone"),
        "industrial_zone",
        outer_site,
    );
    assert!(
        iz_inner > iz_outer + 30.0,
        "Inner Industrial Zone reaching 2 east cities should beat outer site ({iz_inner} vs {iz_outer})"
    );

    let ec_inner = on.district_regional_reach_and_synergy_bonus(
        &g,
        0,
        hub,
        crate::name!("entertainment_complex"),
        "entertainment_complex",
        inner_site,
    );
    let ec_outer = on.district_regional_reach_and_synergy_bonus(
        &g,
        0,
        hub,
        crate::name!("entertainment_complex"),
        "entertainment_complex",
        outer_site,
    );
    assert!(
        ec_inner > ec_outer + 30.0,
        "Inner Entertainment Complex reaching 2 east cities should beat outer site ({ec_inner} vs {ec_outer})"
    );

    // Frozen rival stays zero.
    let mut frozen = on;
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.district_regional_reach_and_synergy_bonus(
            &g,
            0,
            hub,
            crate::name!("industrial_zone"),
            "industrial_zone",
            inner_site,
        ),
        0.0
    );
}
