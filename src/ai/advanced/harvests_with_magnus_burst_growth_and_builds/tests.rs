use super::*;

fn harvest_board() -> (Game, u32, Pos, u32) {
    let mut g = Game::new_full(2, 24, 16, 906_001, 250, 0, false);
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
    g.turn = 40;
    g.players[0].techs.insert(crate::name!("irrigation"));
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].techs.insert(crate::name!("bronze_working"));
    let cid = g.found_city_for(0, (8, 8), Some("Harvester".into()));
    g.cities.get_mut(&cid).unwrap().pop = 3;
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("granary"));
    let marsh = (9, 8);
    assert!(g.cities[&cid].owned_tiles.contains(&marsh));
    g.map.tiles.get_mut(&marsh).unwrap().feature = Some(crate::name!("marsh"));
    let builder = g.spawn_test_unit("builder", 0, marsh);
    (g, cid, marsh, builder)
}

#[test]
fn gene_ships_off_registers_and_toggles() {
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "harvests-with-magnus-burst-growth-and-builds",
        |ai| ai.harvests_with_magnus_burst_growth_and_builds,
    );
}

#[test]
fn clears_marsh_at_pop_three_breakpoint_and_spares_hill_forests() {
    let (g, _cid, marsh, builder) = harvest_board();

    let mut off = AdvancedAi::targeting(VictoryTarget::Science);
    let mut g_off = g.clone();
    assert_eq!(
        off.magnus_harvest_burst_step(&mut g_off, 0, builder),
        None,
        "exact no-op when off"
    );

    let mut on = off;
    on.enable_harvests_with_magnus_burst_growth_and_builds();
    let mut g_on = g.clone();
    assert_eq!(
        on.magnus_harvest_burst_step(&mut g_on, 0, builder),
        Some(true),
        "clears Marsh at pop 3 with abundant Housing to burst toward pop 4"
    );
    assert!(
        g_on.map.tiles[&marsh].feature.is_none(),
        "Marsh should be cleared"
    );

    let mut frozen = on.clone();
    frozen.set_rival_rules_frozen();
    let mut g_frozen = g.clone();
    assert_eq!(
        frozen.magnus_harvest_burst_step(&mut g_frozen, 0, builder),
        None,
        "frozen rival chair stays bit-identical"
    );

    // Hill-Forest is always spared even with Magnus established and a Wonder in queue.
    let mut g_hill = g;
    g_hill.map.tiles.get_mut(&marsh).unwrap().feature = Some(crate::name!("forest"));
    g_hill.map.tiles.get_mut(&marsh).unwrap().hills = true;
    let cid = g_hill.player_city_ids(0)[0];
    g_hill.players[0].governor_roster.insert(
        "magnus".to_string(),
        crate::game::GovernorState {
            city: Some(cid),
            assigned_turn: 10,
            disabled_until: 0,
            promotions: BTreeSet::new(),
        },
    );
    g_hill.cities.get_mut(&cid).unwrap().queue = vec![Item::Unit {
        unit: crate::name!("settler"),
    }];
    assert_eq!(
        on.magnus_harvest_burst_step(&mut g_hill, 0, builder),
        None,
        "Hill-Forest must be spared to keep permanent Hill-Mine / Lumber Mill yields"
    );
}
