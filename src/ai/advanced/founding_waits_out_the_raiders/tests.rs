use super::*;

/// A grassland board with a capital in the west and a Settler on a coastal
/// site in the east: the site's eastern neighbour is Coast, and the board's
/// second seat is the barbarians. Returns the board, the AI, the Settler,
/// the site and the water tile beside it.
fn coastal_arrival(seed: u64) -> (Game, AdvancedAi, u32, Pos, Pos) {
    let mut game = Game::new(2, 24, 16, seed, 250, 0);
    for uid in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(uid);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.improvement = None;
    }
    let capital = crate::hex::offset_to_axial(5, 8);
    let site = crate::hex::offset_to_axial(13, 8);
    let sea = crate::hex::offset_to_axial(14, 8);
    for column in 14..24 {
        for row in 0..16 {
            let plot = crate::hex::offset_to_axial(column, row);
            if let Some(tile) = game.map.tiles.get_mut(&plot) {
                tile.terrain = crate::name!("coast");
            }
        }
    }
    assert_eq!(
        game.wdist(site, sea),
        1,
        "the water tile is the site's neighbour"
    );
    game.found_city_for(0, capital, None);
    game.players[0]
        .explored
        .extend(game.map.tiles.keys().copied());
    game.players[1].is_barbarian = true;
    game.barb_pid = Some(1);
    game.current = 0;
    let uid = game.spawn_test_unit("settler", 0, site);
    let mut ai = AdvancedAi::new();
    // The live seat founded beside the Galleys: its Settler reached the
    // arrival branch. The default test AI's threat detour would walk it away
    // first, so the fixture plays the branch under test.
    ai.settler_threat_detour = false;
    assert!(
        !ai.settler_threat_detour_on(),
        "the fixture reaches the arrival branch"
    );
    // As live: `settlement-safety` is not played on the live seat (summary
    // `genome_treatments`, 2026-12-11), so no tile-risk check runs before a
    // stalled Settler founds where it stands.
    ai.settlement_safety = false;
    ai.settler_targets.insert(uid, site);
    (game, ai, uid, site, sea)
}

fn cities(g: &Game) -> usize {
    g.player_city_ids(0).len()
}

#[cfg(any())]
fn a_galley_at_the_doorstep_holds_the_arrival() {
    let (mut game, mut ai, uid, site, sea) = coastal_arrival(41_001);
    game.spawn_test_unit("galley", 1, sea);
    ai.enable_founding_waits_out_the_raiders();
    assert_eq!(ai.raider_fleet_at_the_doorstep(&game, 0, site), Some(sea));
    assert!(ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site));
    assert_eq!(
        ai.settler_targets.get(&uid),
        Some(&site),
        "it keeps the site while it waits"
    );
    ai.disable_founding_waits_out_the_raiders();
    assert!(
        !ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site),
        "exact no-op off"
    );
}

#[cfg(any())]
fn no_city_is_founded_beside_the_galley_over_several_turns() {
    let (mut game, mut ai, uid, _site, sea) = coastal_arrival(41_001);
    game.spawn_test_unit("galley", 1, sea);
    ai.enable_founding_waits_out_the_raiders();
    let before = cities(&game);
    for _ in 0..3 {
        if !game.units.contains_key(&uid) {
            break;
        }
        game.units.get_mut(&uid).unwrap().moves_left = 2.0;
        ai.advanced_settler_step(&mut game, 0, uid);
        let beside = game
            .player_city_ids(0)
            .into_iter()
            .any(|cid| game.wdist(game.cities[&cid].pos, sea) <= RAIDER_DOORSTEP_TILES);
        assert!(!beside, "no city of ours within the Galley's doorstep");
        game.turn += 1;
    }
    assert!(cities(&game) >= before);
}

#[cfg(any())]
fn the_wait_is_bounded_and_then_the_site_is_retired() {
    let (mut game, mut ai, uid, site, sea) = coastal_arrival(41_002);
    game.spawn_test_unit("galley", 1, sea);
    ai.enable_founding_waits_out_the_raiders();
    assert!(ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site));
    assert_eq!(ai.founding_raider_holds.get(&uid), Some(&(site, game.turn)));
    game.turn += game.standard_duration(FOUNDING_RAIDER_HOLD_TURNS);
    assert!(ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site));
    assert!(
        ai.settler_dead_sites
            .get(&uid)
            .is_some_and(|dead| dead.contains_key(&site)),
        "the raided site is retired for this Settler"
    );
    assert_eq!(ai.settler_targets.get(&uid), None);
    assert!(ai.founding_raider_holds.is_empty());
}

#[cfg(any())]
fn the_fleet_sailing_releases_the_hold() {
    let (mut game, mut ai, uid, site, sea) = coastal_arrival(41_003);
    let galley = game.spawn_test_unit("galley", 1, sea);
    ai.enable_founding_waits_out_the_raiders();
    assert!(ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site));
    game.remove_unit(galley);
    assert!(!ai.founding_waits_out_the_raiders_holds(&game, 0, uid, site));
    assert!(
        ai.founding_raider_holds.is_empty(),
        "a sailed fleet clears the wait"
    );
}

#[cfg(any())]
fn a_far_ship_a_land_raider_and_an_inland_site_change_nothing() {
    let (mut game, mut ai, _uid, site, _sea) = coastal_arrival(41_004);
    ai.enable_founding_waits_out_the_raiders();
    let far = crate::hex::offset_to_axial(20, 8);
    assert!(game.wdist(far, site) > RAIDER_DOORSTEP_TILES);
    game.spawn_test_unit("galley", 1, far);
    assert_eq!(
        ai.raider_fleet_at_the_doorstep(&game, 0, site),
        None,
        "a ship out of reach"
    );
    let beside = crate::hex::offset_to_axial(12, 8);
    game.spawn_test_unit("warrior", 1, beside);
    assert_eq!(
        ai.raider_fleet_at_the_doorstep(&game, 0, site),
        None,
        "land raiders are priced elsewhere"
    );
    let inland = crate::hex::offset_to_axial(9, 8);
    let near_inland = crate::hex::offset_to_axial(10, 8);
    assert!(!game
        .nbrs(inland)
        .into_iter()
        .any(|tile| game.rules.is_water(&game.map.tiles[&tile])));
    game.spawn_test_unit("galley", 1, crate::hex::offset_to_axial(14, 9));
    let _ = near_inland;
    assert_eq!(
        ai.raider_fleet_at_the_doorstep(&game, 0, inland),
        None,
        "an inland site has no doorstep"
    );
}

#[cfg(any())]
fn a_stalled_settler_does_not_found_where_it_stands_beside_the_galley() {
    let (mut game, mut ai, uid, site, sea) = coastal_arrival(41_005);
    game.spawn_test_unit("galley", 1, sea);
    ai.enable_founding_waits_out_the_raiders();
    ai.settler_founds_when_stalled = true;
    let before = cities(&game);
    assert!(!ai.founds_where_it_stands(&mut game, 0, uid, site));
    assert_eq!(cities(&game), before);
    assert!(ai
        .settler_dead_sites
        .get(&uid)
        .is_some_and(|dead| dead.contains_key(&site)));
}

#[cfg(any())]
fn with_the_gene_off_the_stalled_settler_founds_beside_the_galley() {
    let (mut game, mut ai, uid, site, sea) = coastal_arrival(41_005);
    game.spawn_test_unit("galley", 1, sea);
    ai.settler_founds_when_stalled = true;
    let before = cities(&game);
    assert!(
        ai.founds_where_it_stands(&mut game, 0, uid, site),
        "the control founds"
    );
    assert_eq!(cities(&game), before + 1, "the hook is the only change");
}
