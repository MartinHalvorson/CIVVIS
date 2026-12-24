use super::*;

fn city_with_a_marsh() -> (Game, u32, Pos) {
    let seed = crate::rng::fixture_seed("STAMPMARSH", 41_207);
    let mut game = Game::new_full(1, 24, 16, seed, 120, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .expect("the opening roster includes a Settler");
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    let held = &game.cities[&city];
    let marsh = *held
        .owned_tiles
        .iter()
        .find(|&&p| p != held.pos && !game.map.tiles[&p].terrain.as_str().contains("coast"))
        .expect("a land plot beside the city");
    {
        let tile = game.map.tiles.get_mut(&marsh).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.feature = Some(crate::name!("marsh"));
        tile.resource = None;
        tile.improvement = None;
    }
    game.board_written();
    (game, city, marsh)
}

#[cfg(any())]
fn a_clone_and_its_game_never_stamp_a_seat_alike() {
    let (mut game, _, _) = city_with_a_marsh();
    let mut ahead = game.clone();
    assert_eq!(ahead.players.seat_epoch(0), game.players.seat_epoch(0));
    ahead.players[0].gold += 1.0;
    game.players[0].gold += 1.0;
    assert_ne!(ahead.players.seat_epoch(0), game.players.seat_epoch(0));
    assert_ne!(
        ahead.players.seat_full_epoch(0),
        game.players.seat_full_epoch(0)
    );
    assert_ne!(
        ahead.players.epoch_beyond_sight(),
        game.players.epoch_beyond_sight()
    );
    let fresh: Players = Vec::from(game.players.clone()).into();
    let other: Players = Vec::from(game.players.clone()).into();
    assert_ne!(fresh.seat_epoch(0), other.seat_epoch(0));
}

/// What the city's citizens are offered on `pos`: the per-city path, which
/// computes the seat's plot bonuses for the worked-tile query.
fn city_plot_yields(game: &Game, city: u32, pos: Pos) -> Yields {
    let tables = crate::game::city::worked_yield_tables(&game.rules);
    game.workable_tile_yields_for_city_with_memo(
        &game.cities[&city],
        pos,
        game.map.tiles.index_of(pos),
        &game.map.tiles[&pos],
        tables,
        &mut None,
        None,
        false,
        None,
    )
}

#[cfg(any())]
fn a_look_ahead_pantheon_is_not_paid_to_the_game() {
    // A seat prices a pantheon on a clone, then writes itself for real.
    // The game's plots must not keep the pantheon the clone tried on.
    let (mut game, city, marsh) = city_with_a_marsh();
    let before = city_plot_yields(&game, city, marsh);
    let mut ahead = game.clone();
    ahead.players[0].pantheon = Some("lady_of_the_reeds_and_marshes".to_string());
    let priced = city_plot_yields(&ahead, city, marsh);
    assert!(
        priced.production > before.production,
        "the clone pays the pantheon: {before:?} then {priced:?}"
    );
    game.players[0].gold += 1.0;
    assert_eq!(city_plot_yields(&game, city, marsh), before);
}
