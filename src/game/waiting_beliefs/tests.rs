//! Against 990 logged games: of the turns a city taken from somebody else had a Shrine under
//! Choral Music, 202 came after the followers of that religion had changed and all were paid,
//! and 15 before and none was.

use super::*;

/// Two seats at war. Seat 1 founded Taoism, with `beliefs`, and both of its cities follow it.
/// The second has 6 people and is about to fall to seat 0.
fn board(beliefs: &[&str]) -> (Game, u32) {
    let mut game = Game::new_full(2, 26, 16, 914_358_101, 300, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    game.victory_conditions.religious = false;
    game.place_city(0, (4, 8), None);
    let holy = game.place_city(1, (20, 8), None);
    let city = game.place_city(1, (12, 8), None);
    game.at_war.insert(pair(0, 1));
    let player = &mut game.players[1];
    player.religion = Some("Taoism".to_string());
    player.holy_city = Some(holy);
    player.religion_beliefs = beliefs.iter().map(|belief| Name::new(belief)).collect();
    for cid in [holy, city] {
        let city = game.cities.get_mut(&cid).unwrap();
        city.pop = 6;
        city.pressure = [("Taoism".to_string(), 1_000.0)].into_iter().collect();
        city.atheist_pressure = 0.0;
    }
    (game, city)
}

/// A Holy Site beside a mountain, and a Shrine in it.
fn worship(game: &mut Game, city: u32) {
    let at = install_test_district(game, city, "holy_site");
    let beside = (game.nbrs(at).into_iter())
        .find(|pos| game.map.tiles[pos].district.is_none() && *pos != game.cities[&city].pos)
        .unwrap();
    game.map.tiles.get_mut(&beside).unwrap().terrain = crate::name!("mountain");
    let shrine = crate::name!("shrine");
    let city = game.cities.get_mut(&city).unwrap();
    city.buildings.push(shrine);
    city.loyalty = 100.0;
    game.board_written();
}

/// What the religion's beliefs pay in `city`: its Culture and Production over those of the
/// same city under a religion without beliefs.
fn paid(game: &Game, city: u32) -> (f64, f64) {
    let mut plain = game.clone();
    plain.players[1].religion_beliefs.clear();
    plain.board_written();
    let (with, without) = (game.city_yields(city), plain.city_yields(city));
    (
        with.culture - without.culture,
        with.production - without.production,
    )
}

/// Seat 0 takes `city` and keeps six people in it.
fn take(game: &mut Game, city: u32) {
    game.transfer_city(city, 0, false);
    let taken = game.cities.get_mut(&city).unwrap();
    taken.loyalty = 100.0;
    game.board_written();
}

fn grow(game: &mut Game, city: u32) {
    game.cities.get_mut(&city).unwrap().pop += 1;
    game.board_written();
}

#[cfg(any())]
fn a_taken_city_waits_until_the_followers_of_its_religion_change() {
    let (mut game, city) = board(&["choral_music"]);
    worship(&mut game, city);
    let before = paid(&game, city).0;
    assert!(before > 1.0, "{before}");

    take(&mut game, city);
    assert_eq!(paid(&game, city).0, 0.0);
    for _ in 0..3 {
        game.process_pressure(0);
        game.board_written();
        assert_eq!(paid(&game, city).0, 0.0, "nobody turned");
    }

    grow(&mut game, city);
    assert!(paid(&game, city).0 > 1.0, "a seventh follower");
    // They stay awake when the number is the old one again.
    game.process_pressure(0);
    game.cities.get_mut(&city).unwrap().pop -= 1;
    game.board_written();
    assert!(paid(&game, city).0 > 1.0, "six again");
}

/// La Venta grew by a Zoroastrian and its Buddhist Shrine still paid nothing.
#[cfg(any())]
fn somebody_of_another_religion_wakes_nothing() {
    let (mut game, city) = board(&["choral_music"]);
    worship(&mut game, city);
    take(&mut game, city);
    let taken = game.cities.get_mut(&city).unwrap();
    // 6 of 7 follow Taoism.
    taken.pressure.insert("Islam".to_string(), 170.0);
    grow(&mut game, city);
    assert_eq!(
        game.religious_followers_in_city(&game.cities[&city], "Taoism"),
        6.0
    );
    game.process_pressure(0);
    game.board_written();
    assert_eq!(paid(&game, city).0, 0.0);
}

/// Caracas, Rapa Nui and Yaroslavl paid Work Ethic from the turn their Holy Site was
/// finished, with the same followers as on the day they came.
#[cfg(any())]
fn a_holy_site_finished_later_has_its_work_ethic_at_once() {
    let (mut game, city) = board(&["work_ethic"]);
    let mut standing = game.clone();
    worship(&mut standing, city);
    assert!(paid(&standing, city).1 > 0.5);
    take(&mut standing, city);
    assert_eq!(paid(&standing, city).1, 0.0);

    take(&mut game, city);
    let at = game.nbrs(game.cities[&city].pos)[0];
    let beyond = (game.nbrs(at).into_iter())
        .find(|pos| game.wdist(*pos, game.cities[&city].pos) == 2)
        .unwrap();
    game.map.tiles.get_mut(&beyond).unwrap().terrain = crate::name!("mountain");
    let site = Item::District {
        district: crate::name!("holy_site"),
        pos: at,
    };
    game.complete_item(0, city, &site);
    game.board_written();
    assert!(paid(&game, city).1 > 0.5);
    let kept = &game.cities[&city].keepsakes;
    assert!(kept.came_following.is_some(), "nobody turned");
}

#[cfg(any())]
fn what_a_city_waits_for_survives_a_save() {
    let (mut game, city) = board(&["choral_music"]);
    take(&mut game, city);
    let kept = game.cities[&city].keepsakes;
    assert_eq!(kept.came_following, Some((Name::new("Taoism"), 6)));
    let saved = crate::protocol::save_value(&game).unwrap();
    let back = crate::protocol::game_from_save(saved).unwrap();
    assert_eq!(back.cities[&city].keepsakes, kept);
}
