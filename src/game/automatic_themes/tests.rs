use super::art_museum::GreatWorkExtras;
use super::*;

/// Kristina's capital with a Theater Square, a Government Plaza and `halls`.
fn capital(halls: &[&str]) -> (Game, u32) {
    let mut game = Game::new_full(2, 24, 16, 91_804, 200, 0, false);
    game.players[0].civ = "Sweden".into();
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    game.remove_unit(settler);
    install_test_district(&mut game, city, "theater_square");
    install_test_district(&mut game, city, "government_plaza");
    for hall in halls {
        add(&mut game, city, hall);
    }
    (game, city)
}

fn add(game: &mut Game, city: u32, hall: &str) {
    let hall = Name::new(hall);
    let built = game.cities.get_mut(&city).unwrap();
    if game.rules.wonders.contains_key(hall) {
        built.wonders.insert(hall, built.pos);
    } else {
        built.buildings.push(hall);
    }
}

fn grant(game: &mut Game, works: &[(&str, &str)]) {
    for (kind, creator) in works {
        game.grant_great_work(0, kind, 3, creator);
    }
}

fn extras(game: &Game, city: u32) -> GreatWorkExtras {
    game.great_work_extras(0, city, &game.players[0].great_work_pieces)
}

fn paid(themed: usize, culture: f64, faith: f64, tourism: f64) -> GreatWorkExtras {
    GreatWorkExtras {
        themed,
        culture,
        faith,
        tourism,
    }
}

#[cfg(any())]
fn a_full_museum_themes_itself_whoever_made_the_works() {
    let (mut game, city) = capital(&["art_museum"]);
    grant(&mut game, &[("art", "Andrei Rublev"); 2]);
    // Two works do not fill it: 3 and 1 Culture, as in every other museum.
    assert_eq!(extras(&game, city), paid(0, -2.0, 0.0, -1.0));
    grant(&mut game, &[("art", "Andrei Rublev")]);
    // The host paid 18 for these three, against a flat 9.
    assert_eq!(extras(&game, city), paid(1, 9.0, 0.0, 6.0));

    game.players[0].civ = "Rome".into();
    assert_eq!(extras(&game, city), paid(0, -4.0, 0.0, -2.0));
}

#[cfg(any())]
fn the_bibliotheque_doubles_writing_and_music_with_its_sixth_work() {
    let (mut game, city) = capital(&["queens_bibliotheque"]);
    grant(
        &mut game,
        &[
            ("music", "Yatsuhashi Kengyo"),
            ("music", "Yatsuhashi Kengyo"),
            ("writing", "Mary Shelley"),
            ("writing", "Mary Shelley"),
            ("art", "Qiu Ying"),
        ],
    );
    // The host's 15 is the flat rate of five works, and its 36 twice that of six.
    assert_eq!(extras(&game, city), paid(0, 0.0, 0.0, 0.0));
    grant(&mut game, &[("art", "Qiu Ying")]);
    assert_eq!(extras(&game, city), paid(1, 18.0, 0.0, 16.0));
}

#[cfg(any())]
fn two_slots_theme_a_wonder_and_not_a_building() {
    let (mut game, city) = capital(&["amphitheater"]);
    grant(&mut game, &[("writing", "Qu Yuan"); 2]);
    assert_eq!(extras(&game, city), paid(0, 0.0, 0.0, 0.0));
    add(&mut game, city, "great_library");
    assert_eq!(extras(&game, city), paid(1, 4.0, 0.0, 4.0));

    let (mut game, city) = capital(&["mont_st_michel"]);
    grant(&mut game, &[("relic", "village"), ("relic", "martyr")]);
    assert_eq!(extras(&game, city), paid(1, 0.0, 8.0, 16.0));
}

#[cfg(any())]
fn a_full_archaeological_museum_is_doubled_once() {
    let (mut game, city) = capital(&["archaeological_museum"]);
    grant(&mut game, &[("artifact", "Rome"); 3]);
    assert_eq!(extras(&game, city), paid(1, 9.0, 0.0, 9.0));
    // Three origins of one era are themed in every museum, and not twice in hers.
    let (mut game, city) = capital(&["archaeological_museum"]);
    grant(
        &mut game,
        &[
            ("artifact", "Rome"),
            ("artifact", "Egypt"),
            ("artifact", "China"),
        ],
    );
    assert_eq!(extras(&game, city), paid(1, 9.0, 0.0, 9.0));
}

/// Pillage leaves the works in a hall as they were.
#[cfg(any())]
fn a_pillaged_hall_stays_themed() {
    let (mut game, city) = capital(&["art_museum"]);
    grant(&mut game, &[("art", "Andrei Rublev"); 3]);
    let museum = crate::name!("art_museum");
    let built = game.cities.get_mut(&city).unwrap();
    built.pillaged_buildings.insert(museum);
    assert_eq!(extras(&game, city).themed, 1);
}

#[cfg(any())]
fn the_hosts_own_hanging_decides_which_hall_is_full() {
    let (mut game, city) = capital(&["art_museum"]);
    grant(&mut game, &[("art", "Andrei Rublev"); 3]);
    let works = &mut game.players[0].great_work_pieces;
    for piece in works.iter_mut() {
        piece.kept_in = Some(crate::name!("art_museum"));
    }
    works[2].kept_in = Some(crate::name!("palace"));
    // 3 and 1 in the museum, 3 in the Palace.
    assert_eq!(extras(&game, city), paid(0, -2.0, 0.0, -1.0));
    game.players[0].great_work_pieces[2].kept_in = Some(crate::name!("art_museum"));
    assert_eq!(extras(&game, city), paid(1, 9.0, 0.0, 6.0));
}

#[cfg(any())]
fn a_hall_that_themes_itself_reaches_the_city_and_the_inspiration() {
    let (mut game, city) = capital(&["mont_st_michel"]);
    let before = game.city_yields(city).faith;
    grant(&mut game, &[("relic", "village")]);
    let one = game.city_yields(city).faith - before;
    assert_eq!(game.themed_buildings(0), 0);
    grant(&mut game, &[("relic", "martyr")]);
    let two = game.city_yields(city).faith - before;
    assert_eq!(game.themed_buildings(0), 1);
    // One relic pays 4 Faith, two in a themed Wonder 16.
    assert!((two - 4.0 * one).abs() < 1e-9, "{one} then {two}");
}
