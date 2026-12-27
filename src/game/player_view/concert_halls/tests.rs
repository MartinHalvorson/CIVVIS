use super::*;

/// Two majors on open grassland. The rival holds a Theater Square with an
/// Amphitheater beside its city; our Rock Band stands at home and has a
/// promotion that names no venue of its own.
fn a_rival_theater() -> (Game, u32, u32, Pos) {
    let mut game = Game::new_full(2, 40, 24, 774_261, 250, 0, false);
    for pid in [0, 1] {
        for uid in game.player_unit_ids(pid) {
            game.remove_unit(uid);
        }
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.improvement = None;
    }
    game.found_city_for(0, (4, 10), None);
    let host = game.found_city_for(1, (18, 10), None);
    game.record_contact(0, 1);
    let theater = crate::name!("theater_square");
    let stage = (19, 10);
    let tile = game.map.tiles.get_mut(&stage).unwrap();
    tile.owner_city = Some(host);
    tile.district = Some(theater);
    let city = game.cities.get_mut(&host).unwrap();
    city.districts.insert(theater, stage);
    city.buildings.push(crate::name!("amphitheater"));
    let band = game.spawn_test_unit("rock_band", 0, (5, 10));
    game.units
        .get_mut(&band)
        .unwrap()
        .promotions
        .insert(crate::name!("roadies"));
    (game, host, band, stage)
}

/// Show the seat the stage, then take the eye away again.
fn reveal(game: &mut Game, stage: Pos) {
    let eye = game.spawn_test_unit("scout", 0, (20, 10));
    game.refresh_player_visibility(0);
    assert!(game.player_can_see(0, stage));
    game.remove_unit(eye);
    game.refresh_player_visibility(0);
    assert!(!game.player_can_see(0, stage));
}

#[cfg(any())]
fn a_band_reads_the_stage_in_a_revealed_rival_district() {
    let (mut game, host, band, stage) = a_rival_theater();
    let hidden = game.player_decision_view(0);
    assert!(hidden.concert_halls.is_empty(), "never revealed");
    assert_eq!(hidden.rock_concert_ai_value(0, band, stage), None);

    reveal(&mut game, stage);
    let view = game.player_decision_view(0);
    assert!(view.cities[&host].buildings.is_empty(), "still not listed");
    let value = view.rock_concert_ai_value(0, band, stage);
    assert!(value.is_some());
    assert_eq!(value, game.rock_concert_ai_value(0, band, stage));
}

#[cfg(any())]
fn a_stage_that_cannot_be_played_is_not_offered() {
    let (mut game, host, band, stage) = a_rival_theater();
    reveal(&mut game, stage);
    let city = game.cities.get_mut(&host).unwrap();
    city.pillaged_buildings.insert(crate::name!("amphitheater"));
    let view = game.player_decision_view(0);
    assert_eq!(view.rock_concert_ai_value(0, band, stage), None, "pillaged");
    let city = game.cities.get_mut(&host).unwrap();
    city.pillaged_buildings.clear();
    // A war closes no stage.
    let peace = game.player_decision_view(0);
    game.at_war.insert((0, 1));
    let war = game.player_decision_view(0);
    let value = |view: &Game| view.rock_concert_ai_value(0, band, stage);
    assert!(value(&war).is_some());
    assert_eq!(value(&war), value(&peace));
}

#[cfg(any())]
fn a_seat_with_no_band_to_send_reads_no_stages() {
    let (mut game, _, band, stage) = a_rival_theater();
    reveal(&mut game, stage);
    game.remove_unit(band);
    assert!(game.player_decision_view(0).concert_halls.is_empty());
    game.players[0].civics.insert(crate::name!("cold_war"));
    let halls = game.player_decision_view(0).concert_halls;
    assert_eq!(halls.keys().copied().collect::<Vec<_>>(), vec![stage]);
}

#[cfg(any())]
fn a_band_knows_whose_land_is_closed_once_it_knows_a_stage_there() {
    let (mut game, _, band, stage) = a_rival_theater();
    game.players[1]
        .policies
        .insert(crate::name!("music_censorship"));
    assert!(game.bars_foreign_rock_bands(1, 0));
    let hidden = game.player_decision_view(0);
    assert!(!hidden.bars_foreign_rock_bands(1, 0), "no stage is known");

    reveal(&mut game, stage);
    let view = game.player_decision_view(0);
    assert!(view.bars_foreign_rock_bands(1, 0));
    assert!(view.players[1].policies.is_empty(), "still not shown");
    assert!(!view.bars_foreign_rock_bands(0, 1));

    game.players[1].policies.clear();
    let view = game.player_decision_view(0);
    assert!(!view.bars_foreign_rock_bands(1, 0), "the card was dropped");

    game.players[1]
        .policies
        .insert(crate::name!("music_censorship"));
    game.remove_unit(band);
    game.players[0].civics.insert(crate::name!("cold_war"));
    let view = game.player_decision_view(0);
    assert!(!view.bars_foreign_rock_bands(1, 0), "no band to ask with");
}

#[cfg(any())]
fn a_known_wonder_shows_that_its_land_is_closed() {
    let (mut game, host, _, stage) = a_rival_theater();
    let city = game.cities.get_mut(&host).unwrap();
    city.buildings.retain(|name| *name != "amphitheater");
    city.wonders.insert(crate::name!("great_library"), (18, 11));
    game.map.tiles.get_mut(&(18, 11)).unwrap().wonder = Some(crate::name!("great_library"));
    game.players[1]
        .policies
        .insert(crate::name!("music_censorship"));
    assert!(!game.player_decision_view(0).bars_foreign_rock_bands(1, 0));
    reveal(&mut game, stage);
    assert!(game.player_decision_view(0).bars_foreign_rock_bands(1, 0));
}
