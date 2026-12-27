use super::*;

fn gdr_war_plan(target_city: Option<u32>, threatened_city: Option<u32>) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city,
        threatened_city,
        desired_cities: 6,
        assessed_turn: 0,
    }
}

#[test]
fn gdr_jumps_to_frontline_targets_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.gdr_jumps_to_frontline_targets);
    ai.enable_gdr_jumps_to_frontline_targets();
    assert!(ai.gdr_jumps_to_frontline_targets);
    ai.disable_gdr_jumps_to_frontline_targets();
    assert!(!ai.gdr_jumps_to_frontline_targets);
}

#[test]
fn enhanced_mobility_gdr_jumps_toward_enemy_city_across_mountains() {
    let mut g = Game::new_full(2, 24, 16, 73_001, 250, 0, false);
    g.current = 0;
    for pos in g.map.tiles.keys().copied().collect::<Vec<_>>() {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
        }
    }
    let c0 = g.found_city_for(0, (4, 8), None);
    let c1 = g.found_city_for(1, (10, 8), None);
    let _ = c0;
    // Place a mountain wall between the GDR at (6, 8) and enemy city at (10, 8).
    for y in 6..=10 {
        if let Some(tile) = g.map.tiles.get_mut(&(7, y)) {
            tile.terrain = crate::name!("mountain");
        }
    }
    g.players[0].techs.insert(crate::name!("cybernetics"));
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();

    let uid = g.spawn_test_unit("giant_death_robot", 0, (6, 8));
    let full = g.unit_max_moves(uid);
    g.units.get_mut(&uid).unwrap().moves_left = full;
    // Place a friendly scout beyond the mountain ridge so the landing tiles and
    // enemy city are legitimately visible without fog cheating.
    let _spotter = g.spawn_test_unit("scout", 0, (9, 7));
    g.board_written();
    assert!(
        !g.jump_destinations(0, uid).is_empty(),
        "Enhanced Mobility GDR should have legal jump destinations over the mountain wall"
    );

    let plan = gdr_war_plan(Some(c1), None);
    let mut off = AdvancedAi::new();
    assert!(off
        .jump_frontline_gdrs(&mut g, 0, &plan, &BTreeSet::new())
        .is_empty());
    assert_eq!(g.units[&uid].pos, (6, 8));

    let mut on = AdvancedAi::new();
    on.enable_gdr_jumps_to_frontline_targets();
    let jumped = on.jump_frontline_gdrs(&mut g, 0, &plan, &BTreeSet::new());
    assert!(
        jumped.contains(&uid),
        "GDR should jump over the mountain wall"
    );
    assert!(
        g.wdist(g.units[&uid].pos, (10, 8)) < g.wdist((6, 8), (10, 8)),
        "GDR jump should land closer to the target city"
    );
}
