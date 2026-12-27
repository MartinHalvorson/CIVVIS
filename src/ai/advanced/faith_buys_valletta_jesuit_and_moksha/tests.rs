use super::*;

fn faith_infra_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 1, false);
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
        tile.coastal_lowland = 0;
    }
    let home = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
    g.board_written();
    (g, home)
}

#[test]
fn faith_buys_valletta_jesuit_and_moksha_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.faith_buys_valletta_jesuit_and_moksha);
    ai.enable_faith_buys_valletta_jesuit_and_moksha();
    assert!(ai.faith_buys_valletta_jesuit_and_moksha);
    ai.disable_faith_buys_valletta_jesuit_and_moksha();
    assert!(!ai.faith_buys_valletta_jesuit_and_moksha);
}

#[test]
fn valletta_buys_flood_barrier_with_faith_when_coastal_tiles_threatened() {
    let (mut g, home) = faith_infra_board(94_001);
    let cs = g
        .players
        .iter()
        .find(|p| p.alive && p.is_city_state())
        .map(|p| p.id)
        .unwrap();
    g.players[cs].civ = "Valletta".to_string();
    g.record_contact(0, cs);
    g.players[0].envoys.retain(|&(m, _)| m != cs);
    g.players[0].envoys.push((cs, 3));
    assert_eq!(g.suzerain_of(cs), Some(0));
    g.players[0].techs.insert(crate::name!("computers"));
    g.players[0].faith = 1_500.0;
    g.climate_phase = 2;
    g.turn = 140;
    let lowland_pos = g.nbrs(g.cities[&home].pos)[0];
    if !g.cities[&home].owned_tiles.contains(&lowland_pos) {
        g.cities
            .get_mut(&home)
            .unwrap()
            .owned_tiles
            .push(lowland_pos);
    }
    if let Some(tile) = g.map.tiles.get_mut(&lowland_pos) {
        tile.owner_city = Some(home);
        tile.coastal_lowland = 1;
    }
    g.board_written();

    let off = AdvancedAi::new();
    let plan = off.assess(&g, 0);
    assert!(!off.faith_buy_valletta_jesuit_and_moksha(&mut g, 0, &plan));
    assert!(!g.cities[&home]
        .buildings
        .contains(&crate::name!("flood_barrier")));

    let mut on = AdvancedAi::new();
    on.enable_faith_buys_valletta_jesuit_and_moksha();
    let plan = on.assess(&g, 0);
    assert!(on.faith_buy_valletta_jesuit_and_moksha(&mut g, 0, &plan));
    assert!(
        g.cities[&home]
            .buildings
            .contains(&crate::name!("flood_barrier")),
        "Valletta suzerain should Faith-buy Flood Barrier for threatened coastal city"
    );
}

#[test]
fn moksha_divine_architect_buys_spaceport_with_faith() {
    let (mut g, home) = faith_infra_board(94_002);
    g.players[0].techs.insert(crate::name!("rocketry"));
    g.players[0].faith = 12_000.0;
    g.cities.get_mut(&home).unwrap().pop = 10;
    // Give city enough base tiles / production so Spaceport is desirable.
    for pos in g.nbrs(g.cities[&home].pos) {
        if !g.cities[&home].owned_tiles.contains(&pos) {
            g.cities.get_mut(&home).unwrap().owned_tiles.push(pos);
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.owner_city = Some(home);
            tile.hills = false;
            tile.terrain = crate::name!("grassland");
        }
    }
    g.players[0].governor_roster.insert(
        "moksha".to_string(),
        crate::game::GovernorState {
            city: Some(home),
            assigned_turn: 1,
            disabled_until: 0,
            promotions: BTreeSet::from(["divine_architect".to_string()]),
        },
    );
    g.players[0].governors = vec![home];
    g.turn = 120;
    g.board_written();

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_faith_buys_valletta_jesuit_and_moksha();
    let plan = on.assess(&g, 0);
    let bought = on.faith_buy_valletta_jesuit_and_moksha(&mut g, 0, &plan);
    assert!(
        bought,
        "Moksha divine_architect should purchase Spaceport with Faith"
    );
    assert!(
        g.city_has_district_family(&g.cities[&home], crate::name!("spaceport")),
        "Spaceport should now stand in the Moksha city"
    );
}
