use super::*;

/// Our city and a rival's of ten Citizens, which we know, with three faiths
/// in it.
fn a_contested_city() -> (Game, u32) {
    let mut game = Game::new_full(2, 40, 24, 86_941, 200, 0, false);
    for pid in [0, 1] {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    let everywhere: Vec<Pos> = game.map.tiles.keys().copied().collect();
    for pos in everywhere {
        let mut tile = crate::world::Tile::new(pos);
        tile.terrain = crate::name!("grassland");
        *game.map.tiles.get_mut(&pos).unwrap() = tile;
    }
    game.place_city(0, (8, 12), None);
    let theirs = game.place_city(1, (12, 12), None);
    game.record_contact(0, 1);
    let scout = game.spawn_test_unit("scout", 0, (11, 12));
    game.refresh_player_visibility(0);
    let city = game.cities.get_mut(&theirs).unwrap();
    city.pop = 10;
    city.pressure = [("Islam", 2_200.0), ("Taoism", 700.0)]
        .into_iter()
        .map(|(faith, pressure)| (faith.to_string(), pressure))
        .collect();
    city.atheist_pressure = 550.0;
    game.refresh_player_visibility(0);
    game.remove_unit(scout);
    game.refresh_player_visibility(0);
    (game, theirs)
}

#[cfg(any())]
fn a_known_rival_city_shows_every_faiths_pressure() {
    let (mut game, theirs) = a_contested_city();
    let view = game.player_decision_view(0);
    assert_eq!(view.cities[&theirs].pressure, game.cities[&theirs].pressure);
    assert_eq!(view.cities[&theirs].atheist_pressure, 550.0);
    // It stays current in the fog.
    game.cities
        .get_mut(&theirs)
        .unwrap()
        .pressure
        .insert("Taoism".to_string(), 4_000.0);
    let view = game.player_decision_view(0);
    assert_eq!(view.cities[&theirs].pressure["Taoism"], 4_000.0);
    assert_eq!(view.city_religion(&view.cities[&theirs]), Some("Taoism"));
    // Nothing else of the city comes with it.
    assert!(view.cities[&theirs].buildings.is_empty());
    assert!(view.cities[&theirs].districts.is_empty());
}

#[cfg(any())]
fn a_mirrored_board_keeps_its_own_reading() {
    let (mut game, theirs) = a_contested_city();
    game.host_observed = Arc::new([(8, 12)].into_iter().collect());
    let view = game.player_decision_view(0);
    assert!(view.cities[&theirs]
        .pressure
        .values()
        .all(|&pressure| pressure == 100.0));
}
