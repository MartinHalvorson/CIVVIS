use super::*;
use crate::game::border_growth_tests::controlled_game;
use crate::game::Item;

/// The Culture of a city whose Industrial Zone has an Electronics Factory, over
/// what it has without the building.
fn factory_culture(game: &Game, city: u32) -> f64 {
    let mut without = game.clone();
    let bare = without.cities.get_mut(&city).unwrap();
    bare.buildings
        .retain(|building| *building != "electronics_factory");
    without.board_written();
    game.city_yields(city).culture - without.city_yields(city).culture
}

fn factory() -> (Game, u32) {
    let (mut game, city, _) = controlled_game(41);
    crate::game::install_test_district(&mut game, city, "industrial_zone");
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("workshop"));
    home.buildings.push(crate::name!("electronics_factory"));
    game.board_written();
    (game, city)
}

fn repair(game: &mut Game, city: u32) {
    let pos = game.cities[&city].pos;
    let repaired = Item::Repair {
        repair: crate::name!("electronics_factory"),
        pos,
    };
    assert!(game.complete_item(0, city, &repaired));
    game.board_written();
}

#[cfg(any())]
fn every_repair_of_an_electronics_factory_adds_its_culture_again() {
    let (mut game, city) = factory();
    // Before Electricity there is nothing to leave behind.
    game.pillage_buildings(city, [crate::name!("electronics_factory")]);
    repair(&mut game, city);
    assert_eq!(factory_culture(&game, city), 0.0);
    game.players[0].techs.insert(crate::name!("electricity"));
    game.board_written();
    let first = factory_culture(&game, city);
    assert!(first >= 4.0);
    for times in 2..=4 {
        game.pillage_buildings(city, [crate::name!("electronics_factory")]);
        // What is pillaged already is not pillaged again.
        game.pillage_buildings(city, [crate::name!("electronics_factory")]);
        game.board_written();
        assert_eq!(factory_culture(&game, city), 0.0);
        repair(&mut game, city);
        let paid = factory_culture(&game, city);
        assert!(
            (paid - first * f64::from(times)).abs() < 1e-9,
            "{paid} after {times} beginnings of {first}"
        );
    }
}

#[cfg(any())]
fn a_new_owner_starts_over() {
    let mut game = Game::new_full(2, 26, 16, 7_405, 300, 0, false);
    let settler = game
        .player_unit_ids(0)
        .into_iter()
        .find(|unit| game.units[unit].kind == "settler")
        .unwrap();
    let city = game.found_city_for(0, game.units[&settler].pos, None);
    let home = game.cities.get_mut(&city).unwrap();
    home.buildings.push(crate::name!("electronics_factory"));
    game.players[0].techs.insert(crate::name!("electricity"));
    game.pillage_buildings(city, [crate::name!("electronics_factory")]);
    assert_eq!(game.cities[&city].keepsakes.electronics_left, 1);
    game.transfer_city(city, 1, true);
    assert_eq!(game.cities[&city].keepsakes.electronics_left, 0);
}
