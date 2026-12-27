use super::*;

fn coal_plant_board(seed: u64) -> (Game, u32, u32, u32) {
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
    let c1 = g.found_city_for(0, crate::hex::offset_to_axial(5, 8), None);
    let c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
    let c3 = g.found_city_for(0, crate::hex::offset_to_axial(15, 8), None);
    g.players[0].techs.insert(crate::name!("industrialization"));
    g.players[0].techs.insert(crate::name!("electricity"));
    g.players[0].techs.insert(crate::name!("refining"));
    g.players[0].techs.insert(crate::name!("nuclear_fission"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 20.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 20.0);

    // Place a high-adjacency Industrial Zone in c1 surrounded by 2 Aqueducts/Dams
    // or 6 Hills+Mines -> +6 adjacency Production.
    let iz_pos = g.nbrs(g.cities[&c1].pos)[0];
    if !g.cities[&c1].owned_tiles.contains(&iz_pos) {
        g.cities.get_mut(&c1).unwrap().owned_tiles.push(iz_pos);
    }
    g.cities
        .get_mut(&c1)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz_pos);
    if let Some(tile) = g.map.tiles.get_mut(&iz_pos) {
        tile.owner_city = Some(c1);
        tile.district = Some(crate::name!("industrial_zone"));
    }
    let mut placed_aqueduct = false;
    for npos in g.nbrs(iz_pos) {
        if npos == g.cities[&c1].pos {
            continue;
        }
        if !g.cities[&c1].owned_tiles.contains(&npos) {
            g.cities.get_mut(&c1).unwrap().owned_tiles.push(npos);
        }
        if !placed_aqueduct {
            placed_aqueduct = true;
            g.cities
                .get_mut(&c1)
                .unwrap()
                .districts
                .insert(crate::name!("aqueduct"), npos);
            if let Some(tile) = g.map.tiles.get_mut(&npos) {
                tile.owner_city = Some(c1);
                tile.district = Some(crate::name!("aqueduct"));
            }
        } else if let Some(tile) = g.map.tiles.get_mut(&npos) {
            tile.owner_city = Some(c1);
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    g.cities
        .get_mut(&c1)
        .unwrap()
        .buildings
        .extend([crate::name!("workshop"), crate::name!("factory")]);
    g.cities.get_mut(&c1).unwrap().pop = 8;
    g.board_written();
    (g, c1, c2, c3)
}

#[test]
fn coal_plants_price_zone_adjacency_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.coal_plants_price_zone_adjacency);
    ai.enable_coal_plants_price_zone_adjacency();
    assert!(ai.coal_plants_price_zone_adjacency);
    ai.disable_coal_plants_price_zone_adjacency();
    assert!(!ai.coal_plants_price_zone_adjacency);
}

#[test]
fn grid_plant_choice_prefers_coal_in_high_adjacency_zone_over_oil() {
    let (g, c1, _c2, _c3) = coal_plant_board(89_001);
    let city = &g.cities[&c1];
    let coal_spec = &g.rules.buildings[&crate::name!("coal_power_plant")];
    let oil_spec = &g.rules.buildings[&crate::name!("oil_power_plant")];
    let switched = Yields {
        production: 3.0,
        ..Yields::default()
    };

    let off = AdvancedAi::new();
    assert_eq!(
        off.grid_plant_choice_score(&g, city, coal_spec, switched),
        off.grid_plant_choice_score(&g, city, oil_spec, switched),
        "With gene off, equal grid yields score identically"
    );

    let mut on = AdvancedAi::new();
    on.enable_coal_plants_price_zone_adjacency();
    let coal_score = on.grid_plant_choice_score(&g, city, coal_spec, switched);
    let oil_score = on.grid_plant_choice_score(&g, city, oil_spec, switched);
    assert!(
        coal_score > oil_score + 4.0,
        "High-adjacency IZ Coal Power Plant must outscore Oil Power Plant ({coal_score} vs {oil_score})"
    );
}

#[test]
fn high_adjacency_coal_plant_claims_even_when_grid_is_already_powered() {
    let (mut g, c1, c2, _c3) = coal_plant_board(89_002);
    // Power c1 via a standing Hydroelectric Dam or Oil Power Plant in c2 so
    // regional unpowered demand is 0.
    let iz2 = g.nbrs(g.cities[&c2].pos)[0];
    if !g.cities[&c2].owned_tiles.contains(&iz2) {
        g.cities.get_mut(&c2).unwrap().owned_tiles.push(iz2);
    }
    g.cities
        .get_mut(&c2)
        .unwrap()
        .districts
        .insert(crate::name!("industrial_zone"), iz2);
    if let Some(tile) = g.map.tiles.get_mut(&iz2) {
        tile.owner_city = Some(c2);
        tile.district = Some(crate::name!("industrial_zone"));
    }
    g.cities.get_mut(&c2).unwrap().buildings.extend([
        crate::name!("workshop"),
        crate::name!("factory"),
        crate::name!("oil_power_plant"),
    ]);
    g.board_written();

    let off = AdvancedAi::new();
    assert_eq!(off.high_adjacency_coal_plant_claim(&g, 0, c1), None);

    let mut on = AdvancedAi::new();
    on.enable_coal_plants_price_zone_adjacency();
    let claim = on.high_adjacency_coal_plant_claim(&g, 0, c1);
    assert!(
        matches!(
            claim,
            Some((Item::Building { building }, reach))
                if building == "coal_power_plant" && reach >= 3
        ),
        "Expected high-adjacency Coal Power Plant claim, got {claim:?}"
    );
}
