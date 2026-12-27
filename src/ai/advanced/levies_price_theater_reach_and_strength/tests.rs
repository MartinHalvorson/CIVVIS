use super::*;

fn levy_board(seed: u64) -> (Game, usize, usize, u32, u32) {
    let mut g = Game::new_full(2, 40, 20, seed, 200, 2, false);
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
    let home = g.found_city_for(0, crate::hex::offset_to_axial(5, 10), None);
    let enemy_city = g.found_city_for(1, crate::hex::offset_to_axial(12, 10), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    let enemy_pos = g.cities[&enemy_city].pos;
    g.players[0].explored.insert(enemy_pos);

    let minors: Vec<usize> = g
        .players
        .iter()
        .filter(|p| p.alive && p.is_city_state())
        .map(|p| p.id)
        .collect();
    assert_eq!(minors.len(), 2);
    let near_cs = minors[0];
    let far_cs = minors[1];

    // Move near_cs city close to enemy_city, and far_cs city far away.
    for cid in g.player_city_ids(near_cs) {
        g.cities.remove(&cid);
    }
    for cid in g.player_city_ids(far_cs) {
        g.cities.remove(&cid);
    }
    let near_pos = crate::hex::offset_to_axial(14, 10);
    let far_pos = crate::hex::offset_to_axial(35, 10);
    let _ = g.found_city_for(near_cs, near_pos, None);
    let _ = g.found_city_for(far_cs, far_pos, None);

    for &m in &minors {
        g.record_contact(0, m);
        g.players[0].envoys.push((m, 3));
    }
    g.players[0].gold = 2_000.0;
    g.board_written();
    (g, near_cs, far_cs, home, enemy_city)
}

#[test]
fn levies_price_theater_reach_and_strength_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.levies_price_theater_reach_and_strength);
    ai.enable_levies_price_theater_reach_and_strength();
    assert!(ai.levies_price_theater_reach_and_strength);
    ai.disable_levies_price_theater_reach_and_strength();
    assert!(!ai.levies_price_theater_reach_and_strength);
}

#[test]
fn skips_remote_city_state_and_levies_frontline_ally() {
    let (mut g, near_cs, far_cs, _home, _enemy) = levy_board(97_001);
    let near_pos = g.cities[&g.player_city_ids(near_cs)[0]].pos;
    let far_pos = g.cities[&g.player_city_ids(far_cs)[0]].pos;

    // Give far_cs 3 swordsmen (slightly stronger raw ratio) and near_cs 2 swordsmen.
    for pos in g.nbrs(far_pos).into_iter().take(3) {
        g.spawn_unit("swordsman", far_cs, pos);
    }
    for pos in g.nbrs(near_pos).into_iter().take(2) {
        g.spawn_unit("swordsman", near_cs, pos);
    }
    g.board_written();

    let mut on = AdvancedAi::new();
    on.enable_levies_price_theater_reach_and_strength();
    let plan = on.assess(&g, 0);

    // Far CS is > 20 tiles from the war theater -> rejected.
    assert_eq!(
        on.theater_levy_score(&g, 0, far_cs, &plan, &[1], 1_500.0),
        None,
        "Remote City-State > 20 tiles from the war should not be levied"
    );
    // Near CS is 2 tiles from the explored enemy city -> levied!
    assert!(on.levy_theater_city_state_military(&mut g, 0, &plan, 0.0));
    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.levied_from == Some(near_cs)),
        "Frontline City-State military should be levied"
    );
    assert!(
        !g.units
            .values()
            .any(|u| u.owner == 0 && u.levied_from == Some(far_cs)),
        "Remote City-State military must not be levied"
    );
}

#[test]
fn skips_obsolete_ancient_warriors_when_we_field_modern_armor() {
    let (mut g, near_cs, _far_cs, home, _enemy) = levy_board(97_002);
    let home_pos = g.cities[&home].pos;
    let near_pos = g.cities[&g.player_city_ids(near_cs)[0]].pos;
    g.spawn_unit("modern_armor", 0, home_pos);
    for pos in g.nbrs(near_pos).into_iter().take(3) {
        g.spawn_unit("warrior", near_cs, pos);
    }
    g.board_written();

    let mut on = AdvancedAi::new();
    on.enable_levies_price_theater_reach_and_strength();
    let plan = on.assess(&g, 0);
    assert_eq!(
        on.theater_levy_score(&g, 0, near_cs, &plan, &[1], 1_500.0),
        None,
        "Obsolete Warriors should not be levied when we field Modern Armor"
    );
}
