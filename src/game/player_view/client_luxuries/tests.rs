use super::*;

/// Two majors and a city-state on open grassland. The city-state works a
/// silk plantation beside its center; seat 0 has met everyone and one city.
fn a_silk_client() -> (Game, u32, usize, Pos) {
    let mut game = Game::new_full(2, 40, 24, 774_261, 250, 1, false);
    let minor = game.players.iter().find(|p| p.is_city_state()).unwrap().id;
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let host = game.player_city_ids(minor)[0];
    let center = game.cities[&host].pos;
    let far = (0..40)
        .flat_map(|x| (0..24).map(move |y| (x, y)))
        .filter(|at| game.map.tiles.contains_key(at))
        .max_by_key(|at| game.wdist(*at, center))
        .unwrap();
    let home = game.found_city_for(0, far, None);
    game.cities.get_mut(&home).unwrap().pop = 9;
    game.record_contact(0, minor);
    let plot = game.nbrs(center)[0];
    let tile = game.map.tiles.get_mut(&plot).unwrap();
    tile.owner_city = Some(host);
    tile.resource = Some(crate::name!("silk"));
    tile.improvement = Some(crate::name!("plantation"));
    let owned = &mut game.cities.get_mut(&host).unwrap().owned_tiles;
    if !owned.contains(&plot) {
        owned.push(plot);
    }
    game.board_written();
    (game, home, minor, plot)
}

/// Make `pid` the city-state's Suzerain. Whoever met it first already has an
/// envoy there.
fn lead(game: &mut Game, pid: usize, minor: usize) {
    game.players[pid].envoys.retain(|(at, _)| *at != minor);
    game.players[pid].envoys.push((minor, 3));
    game.board_written();
    assert_eq!(game.suzerain_of(minor), Some(pid));
}

fn check(game: &Game, home: u32) -> Game {
    let view = game.player_decision_view(0);
    assert_eq!(view.empire_luxury_names(0), game.empire_luxury_names(0));
    assert_eq!(
        view.city_amenity_surplus(&view.cities[&home]),
        game.city_amenity_surplus(&game.cities[&home])
    );
    assert_eq!(view.city_yields(home), game.city_yields(home));
    view
}

#[cfg(any())]
fn a_suzerain_plans_with_its_client_luxuries() {
    let (mut game, home, minor, plot) = a_silk_client();
    let silk = crate::name!("silk");
    let alone = check(&game, home);
    assert!(alone.client_luxuries.is_none(), "leads no city-state");
    let before = game.city_amenity_surplus(&game.cities[&home]);

    lead(&mut game, 0, minor);
    let view = check(&game, home);
    assert!(view.empire_luxury_names(0).contains(&silk));
    assert_eq!(
        view.city_amenity_surplus(&view.cities[&home]),
        before + 1,
        "the silk reaches the city"
    );
    let host = game.map.tiles[&plot].owner_city.unwrap();
    assert!(
        !view.cities[&host].owned_tiles.contains(&plot),
        "the client's own land stays off the view"
    );

    game.map.tiles.get_mut(&plot).unwrap().pillaged = true;
    game.board_written();
    assert!(check(&game, home).client_luxuries.is_none(), "pillaged");
}

#[cfg(any())]
fn a_view_never_tells_a_seat_what_another_leads() {
    let (mut game, _, minor, _) = a_silk_client();
    game.record_contact(1, minor);
    game.record_contact(0, 1);
    lead(&mut game, 1, minor);
    let view = game.player_decision_view(0);
    assert!(view.client_luxuries.is_none());
    assert!(!view.empire_luxury_names(1).contains(&crate::name!("silk")));
}

/// The host counts the client's copy, and the view has no tile for it: the seat
/// lost a luxury from its own plans when both were subtracted there.
#[cfg(any())]
fn the_hosts_count_and_a_clients_copy_agree_on_the_view() {
    let (mut game, home, minor, _) = a_silk_client();
    let silk = crate::name!("silk");
    let center = game.cities[&home].pos;
    game.map.tiles.get_mut(&center).unwrap().resource = Some(silk);
    lead(&mut game, 0, minor);
    assert_eq!(game.resource_access_count(0, "silk"), 2);
    game.observe_luxuries(0, &BTreeMap::from([(silk, 1)]));
    game.board_written();
    assert_eq!(game.resource_access_count(0, "silk"), 1);
    let view = check(&game, home);
    assert!(view.empire_luxury_names(0).contains(&silk));
}

/// A Great Merchant sends home a luxury the seat lacks. The view knows of its
/// client's by name alone, and lacks them no more than the board does.
#[cfg(any())]
fn a_great_merchant_passes_over_what_a_client_gives() {
    let (mut game, home, minor, plot) = a_silk_client();
    lead(&mut game, 0, minor);
    let center = game.cities[&home].pos;
    let away = |at: &Pos| game.wdist(*at, center);
    let beside = game.nbrs(plot).into_iter();
    let farther = beside.max_by_key(away).unwrap();
    assert!(away(&farther) > away(&plot));
    let tile = game.map.tiles.get_mut(&farther).unwrap();
    tile.resource = Some(crate::name!("wine"));
    game.players[0].explored.extend([plot, farther]);
    game.board_written();
    let view = game.player_decision_view(0);
    assert_eq!(
        view.map.tiles[&farther].resource,
        Some(crate::name!("wine"))
    );
    for board in [&game, &view] {
        assert_eq!(board.luxury_to_send_home(0), Some(crate::name!("wine")));
    }
}
